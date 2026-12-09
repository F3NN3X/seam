//! Changing what Windows has set on a screen: its mode, rotation, scale, HDR, whether it is in
//! use and which one is main. One write at a time, and each can be undone from a `Snapshot`.

use super::ccd::{Config, DpiGet, GET_DPI_SCALE, hdr_info, header, info, is_active, query, scale_info, source_mode};
use super::history::{Draft, Value};
use super::modes::{devmode, gdi_modes, gdi_name};
use super::rules::{
    Back, after_main, as_listed, can_turn_off, change_error, config_error, pick_rate, turned_size, way_back,
};
use super::{Change, Saved, forget_modes, scale_step};
use crate::monitors::target_info;
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LUID, POINTL};
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

// DisplayConfigSetDeviceInfo requests. Both are undocumented, but they are what Windows' own
// Settings page sends. HDR has two: the newer one is Windows 11 24H2's, the older one is "advanced
// color", which was HDR before that.
const SET_COLOR_STATE: i32 = 10;
const SET_HDR_STATE: i32 = 16;
const SET_DPI_SCALE: i32 = -4;

const INVALID: u32 = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
/// The flags to apply a configuration with. Windows keeps what is saved to its database across
/// a restart, so a change that waits to be kept isn't saved until it is.
fn apply_flags(save: bool) -> SET_DISPLAY_CONFIG_FLAGS {
    let save = if save { SDC_SAVE_TO_DATABASE.0 } else { 0 };
    SET_DISPLAY_CONFIG_FLAGS(SDC_APPLY.0 | SDC_USE_SUPPLIED_DISPLAY_CONFIG.0 | SDC_ALLOW_CHANGES.0 | save)
}
const NOT_IN_USE: &str = "That screen isn't in use";

/// One display write at a time: the API, a revert and a plugged-in screen can all act at once.
static WRITE: Mutex<()> = Mutex::new(());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A single-field packet for `DisplayConfigSetDeviceInfo` (scale, HDR).
#[repr(C)]
struct SetValue {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: i32,
}

/// A connected screen, by adapter and target.
type Target = ((i32, u32), u32);

/// The screens as they are, to put back: the display configuration with each screen's scale and
/// HDR, which live beside it. Kept in memory only, so adapter ids in it stay good.
#[derive(Clone)]
pub struct Snapshot {
    cfg: Config,
    scales: Vec<(String, u32)>,
    hdr: Vec<(String, bool)>,
    /// The screens connected then, on or off. `None` when Windows wouldn't say.
    connected: Option<Vec<Target>>,
}

impl Snapshot {
    /// The scale the screen had.
    pub fn scale_of(&self, id: &str) -> Option<u32> {
        self.scales.iter().find(|(key, _)| key.eq_ignore_ascii_case(id)).map(|(_, pct)| *pct)
    }

    /// The same, with a change that isn't put back taken in, so a revert of the changes made with
    /// it leaves this one as it is: a scale, or which screen is main if it was in use.
    pub fn keep(&mut self, id: &str, change: Change) {
        match change {
            Change::Scale(pct) => match self.scales.iter_mut().find(|(key, _)| key.eq_ignore_ascii_case(id)) {
                Some(slot) => slot.1 = pct,
                None => self.scales.push((id.to_string(), pct)),
            },
            Change::Primary => {
                let at = self.cfg.paths.iter().find(|p| is_screen(id, p)).and_then(|p| source_mode(&self.cfg, p));
                if let Some(at) = at.map(|m| m.position) {
                    self.keep_main_at((at.x, at.y));
                }
            }
            _ => {}
        }
    }

    /// The screen whose source sits at `at` is main in the snapshot.
    fn keep_main_at(&mut self, at: (i32, i32)) {
        move_origin(&mut self.cfg, at);
    }

    /// The screen that was main: the one whose source sits at 0,0.
    pub fn main_id(&self) -> Option<String> {
        let at_origin = |p: &&DISPLAYCONFIG_PATH_INFO| {
            source_mode(&self.cfg, p).is_some_and(|m| (m.position.x, m.position.y) == (0, 0))
        };
        self.cfg.paths.iter().filter(at_origin).find_map(path_id)
    }
}

fn luid_key(l: LUID) -> (i32, u32) {
    (l.HighPart, l.LowPart)
}

/// The id of the screen a path leads to, as `display.state` gives it.
fn path_id(p: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    target_info(p.targetInfo.adapterId, p.targetInfo.id).map(|(id, _)| id)
}

fn is_screen(id: &str, p: &DISPLAYCONFIG_PATH_INFO) -> bool {
    path_id(p).is_some_and(|found| found.eq_ignore_ascii_case(id))
}

/// Each screen connected, on or off, from every path there is: one per path to it.
fn connected(all: &Config) -> Vec<Target> {
    let ids = all.paths.iter().filter(|p| p.targetInfo.targetAvailable.as_bool());
    ids.map(|p| (luid_key(p.targetInfo.adapterId), p.targetInfo.id)).collect()
}

/// A screen in use, and the display configuration it was found in.
fn in_use(id: &str) -> Result<(Config, DISPLAYCONFIG_PATH_INFO), String> {
    let cfg = query(false)?;
    let path = cfg.paths.iter().find(|p| is_screen(id, p)).copied().ok_or(NOT_IN_USE)?;
    Ok((cfg, path))
}

fn set_value(kind: i32, adapter: LUID, id: u32, value: i32) -> Result<(), String> {
    let v = SetValue { header: header::<SetValue>(kind, adapter, id), value };
    match unsafe { DisplayConfigSetDeviceInfo(&v as *const SetValue as *const DISPLAYCONFIG_DEVICE_INFO_HEADER) } {
        0 => Ok(()),
        e => Err(config_error(e as u32)),
    }
}

/// Apply a display configuration, and save it unless `save` is false. A refusal from Windows
/// becomes words.
fn apply_config(cfg: &Config, save: bool) -> Result<(), String> {
    let flags = apply_flags(save);
    let modes = (!cfg.modes.is_empty()).then_some(cfg.modes.as_slice());
    match unsafe { SetDisplayConfig(Some(&cfg.paths), modes, flags) } {
        0 => Ok(()),
        e => Err(config_error(e as u32)),
    }
}

/// Apply a configuration as it is, then one where Windows chooses the timings, then one where it
/// chooses the modes too.
fn put_config(cfg: &Config, save: bool) -> Result<(), String> {
    let mut cfg = cfg.clone();
    apply_config(&cfg, save)
        .or_else(|_| {
            strip(&mut cfg, false);
            apply_config(&cfg, save)
        })
        .or_else(|_| {
            strip(&mut cfg, true);
            apply_config(&cfg, save)
        })
}

/// Apply the configuration Windows has saved for the screens connected now.
fn apply_saved() -> Result<(), String> {
    let flags = SET_DISPLAY_CONFIG_FLAGS(SDC_APPLY.0 | SDC_USE_DATABASE_CURRENT.0);
    match unsafe { SetDisplayConfig(None, None, flags) } {
        0 => Ok(()),
        e => Err(config_error(e as u32)),
    }
}

/// Move every screen so the one at `origin` sits at 0,0.
fn move_origin(cfg: &mut Config, origin: (i32, i32)) {
    for m in cfg.modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
        let s = unsafe { &mut m.Anonymous.sourceMode };
        (s.position.x, s.position.y) = after_main((s.position.x, s.position.y), origin);
    }
}

/// Windows takes the screen at 0,0 as main, so one always has to be there.
fn ensure_main(cfg: &mut Config) {
    let at: Vec<POINTL> = cfg.paths.iter().filter_map(|p| source_mode(cfg, p)).map(|m| m.position).collect();
    if let Some(first) = at.first().copied()
        && !at.iter().any(|p| p.x == 0 && p.y == 0)
    {
        move_origin(cfg, (first.x, first.y));
    }
}

/// Keep only the modes the remaining paths point at, and renumber.
fn compact_modes(cfg: &mut Config) {
    let Config { paths, modes: old } = cfg;
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut modes = Vec::new();
    for p in paths.iter_mut() {
        let idxs = unsafe { [&mut p.sourceInfo.Anonymous.modeInfoIdx, &mut p.targetInfo.Anonymous.modeInfoIdx] };
        for idx in idxs {
            if *idx == INVALID {
                continue;
            }
            *idx = match (map.entry(*idx), old.get(*idx as usize)) {
                (Entry::Occupied(e), _) => *e.get(),
                (Entry::Vacant(e), Some(m)) => {
                    modes.push(*m);
                    *e.insert(modes.len() as u32 - 1)
                }
                (Entry::Vacant(_), None) => INVALID,
            };
        }
    }
    cfg.modes = modes;
}

/// Drop the target modes (`all` false), or every mode, to let Windows choose them.
fn strip(cfg: &mut Config, all: bool) {
    for p in cfg.paths.iter_mut() {
        p.targetInfo.Anonymous.modeInfoIdx = INVALID;
        if all {
            p.sourceInfo.Anonymous.modeInfoIdx = INVALID;
        }
    }
    compact_modes(cfg);
}

/// What `ChangeDisplaySettingsEx` returned, as an error unless it worked.
fn check(r: DISP_CHANGE) -> Result<(), String> {
    if r == DISP_CHANGE_SUCCESSFUL { Ok(()) } else { Err(change_error(r.0)) }
}

/// Change a screen through GDI. If its size changes the screens beside it follow: the edge that
/// faces the main screen stays put and what lies beyond it moves.
fn change(
    (cfg, p): &(Config, DISPLAYCONFIG_PATH_INFO),
    gdi: &[u16],
    before: DEVMODEW,
    save: bool,
    edit: impl FnOnce(&mut DEVMODEW),
) -> Result<(), String> {
    let me = source_mode(cfg, p).ok_or(NOT_IN_USE)?;
    let mut dm = before;
    let (ow, oh) = (dm.dmPelsWidth as i32, dm.dmPelsHeight as i32);
    edit(&mut dm);
    let (dw, dh) = (dm.dmPelsWidth as i32 - ow, dm.dmPelsHeight as i32 - oh);
    let (mx, my) = (me.position.x, me.position.y);
    // Entirely left of or above the main screen: its right or bottom edge is the one that stays.
    let left = mx + ow <= 0;
    let above = my + oh <= 0;
    let moved = |x: i32, y: i32, w: i32, h: i32| -> (i32, i32) {
        let nx = match (left, dw) {
            (_, 0) => x,
            (true, _) if x + w <= mx => x - dw,
            (false, _) if x >= mx + ow => x + dw,
            _ => x,
        };
        let ny = match (above, dh) {
            (_, 0) => y,
            (true, _) if y + h <= my => y - dh,
            (false, _) if y >= my + oh => y + dh,
            _ => y,
        };
        (nx, ny)
    };
    if left || above {
        let pos = unsafe { &mut dm.Anonymous1.Anonymous2.dmPosition };
        pos.x = if left { mx - dw } else { mx };
        pos.y = if above { my - dh } else { my };
        dm.dmFields |= DM_POSITION;
    }
    // Saved, a change is staged for all the screens and then applied at once. Not saved, each
    // screen takes its mode as it is staged, and it lasts until the next mode change or restart.
    let flags = if save { CDS_UPDATEREGISTRY | CDS_NORESET } else { CDS_TYPE(0) };
    // Each screen staged, with the mode it had. If anything fails the originals go back: saved
    // staging would otherwise stay in the registry and apply at the next display change, from
    // whatever it comes.
    let mut staged: Vec<(Vec<u16>, DEVMODEW)> = Vec::new();
    let stage = |staged: &mut Vec<(Vec<u16>, DEVMODEW)>, g: &[u16], orig: DEVMODEW, new: &DEVMODEW| {
        check(unsafe { ChangeDisplaySettingsExW(PCWSTR(g.as_ptr()), Some(new), None, flags, None) })?;
        staged.push((g.to_vec(), orig));
        Ok::<(), String>(())
    };
    let r = (|| {
        stage(&mut staged, gdi, before, &dm)?;
        if dw != 0 || dh != 0 {
            let mut done = HashSet::from([(luid_key(p.sourceInfo.adapterId), p.sourceInfo.id)]);
            for q in &cfg.paths {
                let s = q.sourceInfo;
                let Some(sm) = source_mode(cfg, q) else { continue };
                if !done.insert((luid_key(s.adapterId), s.id)) {
                    continue;
                }
                let (x, y) = (sm.position.x, sm.position.y);
                let (nx, ny) = moved(x, y, sm.width as i32, sm.height as i32);
                if (nx, ny) == (x, y) {
                    continue;
                }
                let Some(g) = gdi_name(s.adapterId, s.id) else { continue };
                let Some(orig) = devmode(&g, ENUM_CURRENT_SETTINGS.0) else { continue };
                let mut d = orig;
                d.Anonymous1.Anonymous2 =
                    DEVMODEW_0_1 { dmPosition: POINTL { x: nx, y: ny }, ..unsafe { d.Anonymous1.Anonymous2 } };
                d.dmFields = DM_POSITION;
                stage(&mut staged, &g, orig, &d)?;
            }
        }
        if save {
            check(unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) })?;
        }
        Ok(())
    })();
    if r.is_err() && !staged.is_empty() {
        let mut back = true;
        for (g, orig) in staged.iter().rev() {
            back &= unsafe { ChangeDisplaySettingsExW(PCWSTR(g.as_ptr()), Some(orig), None, flags, None) }
                == DISP_CHANGE_SUCCESSFUL;
        }
        if save {
            back &= unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) }
                == DISP_CHANGE_SUCCESSFUL;
        }
        // A screen that didn't take its mode back would stay changed, with nothing waiting to put
        // it back: the whole configuration from before goes back instead.
        if !back {
            crate::log::info!("display: a change failed part way and a screen didn't go back, putting them all back");
            if let Err(why) = put_config(cfg, save) {
                crate::log::info!("display: couldn't put the screens back: {why}");
            }
        }
    }
    r
}

/// The screen's GDI name and the mode it has now.
fn gdi_now(path: &DISPLAYCONFIG_PATH_INFO) -> Result<(Vec<u16>, DEVMODEW), String> {
    let gdi = gdi_name(path.sourceInfo.adapterId, path.sourceInfo.id).ok_or(NOT_IN_USE)?;
    let now = devmode(&gdi, ENUM_CURRENT_SETTINGS.0).ok_or(NOT_IN_USE)?;
    Ok((gdi, now))
}

/// The resolution and refresh rate of a screen. A rate the resolution doesn't offer becomes the
/// highest it does.
fn set_mode(id: &str, (width, height, hz): (u32, u32, u32), save: bool) -> Result<bool, String> {
    let at = in_use(id)?;
    let (gdi, now) = gdi_now(&at.1)?;
    let (list, _) = gdi_modes(id, &gdi, (now.dmPelsWidth, now.dmPelsHeight));
    let (width, height) = as_listed((width, height), |(w, h)| list.iter().any(|r| (r.width, r.height) == (w, h)));
    let rates = list.iter().find(|r| (r.width, r.height) == (width, height)).map(|r| r.rates.as_slice());
    let hz = pick_rate(hz, rates.unwrap_or_default());
    if (now.dmPelsWidth, now.dmPelsHeight, now.dmDisplayFrequency) == (width, height, hz) {
        return Ok(false);
    }
    change(&at, &gdi, now, save, |dm| {
        dm.dmPelsWidth = width;
        dm.dmPelsHeight = height;
        dm.dmDisplayFrequency = hz;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    })
    .map(|()| true)
}

/// The orientation, 0, 90, 180 or 270 degrees. Width and height swap between landscape and portrait.
fn set_rotation(id: &str, degrees: u32, save: bool) -> Result<bool, String> {
    let at = in_use(id)?;
    let (gdi, now) = gdi_now(&at.1)?;
    if unsafe { now.Anonymous1.Anonymous2.dmDisplayOrientation.0 } * 90 == degrees {
        return Ok(false);
    }
    change(&at, &gdi, now, save, |dm| unsafe {
        let o = &mut dm.Anonymous1.Anonymous2.dmDisplayOrientation;
        let new = (degrees / 90) % 4;
        (dm.dmPelsWidth, dm.dmPelsHeight) = turned_size(o.0 * 90, new * 90, (dm.dmPelsWidth, dm.dmPelsHeight));
        *o = DEVMODE_DISPLAY_ORIENTATION(new);
        dm.dmFields = DM_DISPLAYORIENTATION | DM_PELSWIDTH | DM_PELSHEIGHT;
    })
    .map(|()| true)
}

/// Put a screen's scale to `pct`, if it offers it. Whether it was another scale.
fn scale_to(p: &DISPLAYCONFIG_PATH_INFO, pct: u32) -> Result<bool, String> {
    let (adapter, source) = (p.sourceInfo.adapterId, p.sourceInfo.id);
    let d: DpiGet = info(GET_DPI_SCALE, adapter, source).ok_or("Windows won't change the scale of this screen")?;
    let rel = scale_step(d.min, d.max, pct).ok_or("This screen doesn't offer that scale")?;
    if rel == d.cur {
        return Ok(false);
    }
    set_value(SET_DPI_SCALE, adapter, source, rel).map(|()| true)
}

fn set_scale(id: &str, pct: u32) -> Result<bool, String> {
    scale_to(&in_use(id)?.1, pct)
}

/// Turn HDR on or off, on a screen that has it.
fn hdr_to(p: &DISPLAYCONFIG_PATH_INFO, on: bool) -> Result<bool, String> {
    let (adapter, target) = (p.targetInfo.adapterId, p.targetInfo.id);
    match hdr_info(adapter, target) {
        None => Err("This screen doesn't support HDR".into()),
        Some(now) if now == on => Ok(false),
        Some(_) => set_value(SET_HDR_STATE, adapter, target, on as i32)
            .or_else(|_| set_value(SET_COLOR_STATE, adapter, target, on as i32))
            .map(|()| true),
    }
}

fn set_hdr(id: &str, on: bool) -> Result<bool, String> {
    hdr_to(&in_use(id)?.1, on)
}

/// Whether HDR is on on a screen in use. `None` when it has none, or isn't in use.
pub fn hdr_now(id: &str) -> Option<bool> {
    let (_, p) = in_use(id).ok()?;
    hdr_info(p.targetInfo.adapterId, p.targetInfo.id)
}

/// Turn a screen on, as another screen's neighbour Windows chooses, or off. Never the last one in use.
fn set_active(id: &str, on: bool, save: bool) -> Result<bool, String> {
    let mut cfg = query(true)?;
    let mut active: Vec<DISPLAYCONFIG_PATH_INFO> = cfg.paths.iter().filter(|p| is_active(p)).copied().collect();
    let is_on = active.iter().any(|p| is_screen(id, p));
    if on == is_on {
        return Ok(false);
    }
    if on {
        let used: HashSet<((i32, u32), u32)> =
            active.iter().map(|p| (luid_key(p.sourceInfo.adapterId), p.sourceInfo.id)).collect();
        // A path to this screen that isn't in use, from a source nothing else has.
        let mut p = *cfg
            .paths
            .iter()
            .find(|p| {
                p.targetInfo.targetAvailable.as_bool()
                    && !used.contains(&(luid_key(p.sourceInfo.adapterId), p.sourceInfo.id))
                    && is_screen(id, p)
            })
            .ok_or("That screen is no longer connected")?;
        p.flags |= DISPLAYCONFIG_PATH_ACTIVE;
        p.sourceInfo.Anonymous.modeInfoIdx = INVALID;
        p.targetInfo.Anonymous.modeInfoIdx = INVALID;
        active.push(p);
    } else {
        can_turn_off(active.len())?;
        active.retain(|p| !is_screen(id, p));
    }
    cfg.paths = active;
    compact_modes(&mut cfg);
    ensure_main(&mut cfg);
    apply_config(&cfg, save).map(|()| true)
}

/// Make a screen the main one: every screen moves so it sits at 0,0.
fn set_primary(id: &str, save: bool) -> Result<bool, String> {
    let (mut cfg, p) = in_use(id)?;
    let at = source_mode(&cfg, &p).ok_or(NOT_IN_USE)?.position;
    if (at.x, at.y) == (0, 0) {
        return Ok(false);
    }
    move_origin(&mut cfg, (at.x, at.y));
    apply_config(&cfg, save).map(|()| true)
}

fn snapshot_now() -> Result<Snapshot, String> {
    let cfg = query(false)?;
    let (mut scales, mut hdr) = (Vec::new(), Vec::new());
    for p in &cfg.paths {
        let Some(id) = path_id(p) else { continue };
        if let Some(scale) = scale_info(p.sourceInfo.adapterId, p.sourceInfo.id) {
            scales.push((id.clone(), scale.current));
        }
        if let Some(on) = hdr_info(p.targetInfo.adapterId, p.targetInfo.id) {
            hdr.push((id, on));
        }
    }
    let connected = query(true).ok().map(|all| connected(&all));
    Ok(Snapshot { cfg, scales, hdr, connected })
}

/// The screens as they are now, to put back with `restore`.
pub fn snapshot() -> Result<Snapshot, String> {
    let _w = lock(&WRITE);
    snapshot_now()
}

/// What `apply` did: the screens as they were just before, and whether anything changed.
pub struct Applied {
    pub before: Snapshot,
    pub changed: bool,
    /// What it set, from what, when it changed something and the values could be read.
    pub moved: Option<Draft>,
}

/// What a screen has that `change` sets, before it is made. `None` when Windows won't say.
fn value_before(id: &str, change: Change, snap: &Snapshot) -> Option<Value> {
    let mode_now = || {
        let (_, path) = in_use(id).ok()?;
        gdi_now(&path).ok().map(|(_, now)| now)
    };
    match change {
        Change::Mode { .. } => mode_now().map(|now| Value::Mode {
            width: now.dmPelsWidth,
            height: now.dmPelsHeight,
            hz: now.dmDisplayFrequency,
        }),
        Change::Rotation(_) => mode_now()
            .map(|now| Value::Rotation { degrees: unsafe { now.Anonymous1.Anonymous2.dmDisplayOrientation.0 } * 90 }),
        Change::Scale(_) => snap.scale_of(id).map(|percent| Value::Scale { percent }),
        // A write that changed nothing isn't noted, so what it was is what it isn't now.
        Change::Hdr(on) => Some(Value::Hdr { on: !on }),
        Change::Active(on) => Some(Value::Active { on: !on }),
        Change::Primary => snap.main_id().map(|id| Value::Main { id }),
    }
}

/// What `change` set, as the screen has it now: a mode may be another refresh rate than asked.
fn value_after(id: &str, change: Change) -> Value {
    match change {
        Change::Mode { width, height, hz } => in_use(id).ok().and_then(|(_, path)| gdi_now(&path).ok()).map_or(
            Value::Mode { width, height, hz },
            |(_, now)| Value::Mode { width: now.dmPelsWidth, height: now.dmPelsHeight, hz: now.dmDisplayFrequency },
        ),
        Change::Rotation(degrees) => Value::Rotation { degrees },
        Change::Scale(percent) => Value::Scale { percent },
        Change::Hdr(on) => Value::Hdr { on },
        Change::Active(on) => Value::Active { on },
        Change::Primary => Value::Main { id: id.to_string() },
    }
}

/// Make one change to the screen `id`. A change that can blank a screen is not saved by Windows,
/// so a crash or a restart leaves what was saved; `persist` saves it once it is kept.
pub fn apply(id: &str, change: Change) -> Result<Applied, String> {
    apply_as(id, change, !change.risky())
}

/// `apply`, saved by Windows only with `save`: a change made with risky ones isn't saved until
/// they are kept, or saving it would save them too. A scale and HDR are saved by Windows either way.
pub fn apply_as(id: &str, change: Change, save: bool) -> Result<Applied, String> {
    let _w = lock(&WRITE);
    let before = snapshot_now()?;
    forget_modes();
    let was = value_before(id, change, &before);
    let changed = match change {
        Change::Mode { width, height, hz } => set_mode(id, (width, height, hz), save),
        Change::Rotation(degrees) => set_rotation(id, degrees, save),
        Change::Scale(pct) => set_scale(id, pct),
        Change::Hdr(on) => set_hdr(id, on),
        Change::Active(on) => set_active(id, on, save),
        Change::Primary => set_primary(id, save),
    }?;
    forget_modes();
    let moved = was.filter(|_| changed).map(|was| Draft {
        screen: id.to_string(),
        before: was,
        after: value_after(id, change),
    });
    Ok(Applied { before, changed, moved })
}

/// Save a change that waited to be kept, the way it was made: a mode through GDI, which saves
/// it to the registry, and a screen turned on or off through the display configuration.
pub fn persist(id: &str, how: Saved) -> Result<(), String> {
    let _w = lock(&WRITE);
    match how {
        Saved::Already => Ok(()),
        Saved::Ccd => apply_config(&query(false)?, true),
        Saved::Gdi => {
            let (_, path) = in_use(id)?;
            let (gdi, now) = gdi_now(&path)?;
            // Saved without setting the mode again: it is the one the screen has.
            let flags = CDS_UPDATEREGISTRY | CDS_NORESET;
            check(unsafe { ChangeDisplaySettingsExW(PCWSTR(gdi.as_ptr()), Some(&now), None, flags, None) })?;
            // The screens beside it may have moved with it, and the database has their places.
            if let Err(why) = query(false).and_then(|cfg| apply_config(&cfg, true)) {
                crate::log::info!("display: couldn't save the arrangement: {why}");
            }
            Ok(())
        }
    }
}

/// The configuration with only the paths to screens still connected, its modes renumbered and one
/// screen at 0,0.
fn still_connected(cfg: &Config, now: &[Target]) -> Config {
    let mut cfg = cfg.clone();
    cfg.paths.retain(|p| now.contains(&(luid_key(p.targetInfo.adapterId), p.targetInfo.id)));
    compact_modes(&mut cfg);
    ensure_main(&mut cfg);
    cfg
}

/// Put the screens back as a snapshot has them, saved or not. If a screen was plugged in or taken
/// out since it was taken, they go back as Windows has them saved instead: the change that waits
/// wasn't saved, and the snapshot would turn the new screen off. If Windows won't, the snapshot
/// goes back for the screens still connected: a new screen left off beats one left black.
pub fn restore(s: &Snapshot, save: bool) -> Result<(), String> {
    let _w = lock(&WRITE);
    forget_modes();
    let now = query(true).ok().map(|all| connected(&all));
    match way_back(s.connected.as_deref(), now.as_deref()) {
        Back::Captured => {
            crate::log::info!("display: putting the screens back as they were");
            put_config(&s.cfg, save)?;
        }
        Back::Saved => {
            crate::log::info!("display: a screen came or went since the change, putting back what Windows saved");
            if let Err(why) = apply_saved() {
                crate::log::info!("display: couldn't put back what Windows saved: {why}");
                crate::log::info!("display: putting the screens still connected back as they were");
                let cfg = still_connected(&s.cfg, now.as_deref().unwrap_or_default());
                if cfg.paths.is_empty() {
                    return Err(why);
                }
                put_config(&cfg, save).inspect_err(|why| {
                    crate::log::info!("display: couldn't put them back as they were either: {why}");
                })?;
            }
        }
    }
    forget_modes();
    put_beside(&s.scales, &s.hdr);
    Ok(())
}

/// Put the screens back as Windows has them saved, and HDR, which Windows saves as soon as it is
/// set, as `hdr` has it: what a Seam that stopped under a change that waited leaves to its next
/// start. HDR goes back even when the rest can't, and the error is the rest's.
pub fn restore_saved(hdr: &[(String, bool)]) -> Result<(), String> {
    let _w = lock(&WRITE);
    forget_modes();
    let done = apply_saved();
    forget_modes();
    put_beside(&[], hdr);
    done
}

/// `restore_saved` for a reset while a write may be stuck: it doesn't wait for the lock that write
/// holds, and leaves HDR as it is.
pub fn restore_saved_unlocked() -> Result<(), String> {
    forget_modes();
    let done = apply_saved();
    forget_modes();
    done
}

/// Each screen's scale and HDR as they were. They sit beside the configuration, so a failure here
/// leaves the rest put back.
fn put_beside(scales: &[(String, u32)], hdr: &[(String, bool)]) {
    let now = match query(false) {
        Ok(now) => now,
        Err(why) => {
            crate::log::info!("display: couldn't read the screens to put the scale and HDR back: {why}");
            return;
        }
    };
    for p in &now.paths {
        let Some(id) = path_id(p) else { continue };
        if let Some((_, pct)) = scales.iter().find(|(key, _)| key.eq_ignore_ascii_case(&id))
            && let Err(why) = scale_to(p, *pct)
        {
            crate::log::info!("display: couldn't put the scale back: {why}");
        }
        if let Some((_, on)) = hdr.iter().find(|(key, _)| key.eq_ignore_ascii_case(&id))
            && let Err(why) = hdr_to(p, *on)
        {
            crate::log::info!("display: couldn't put HDR back: {why}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(source: u32, target: u32) -> DISPLAYCONFIG_PATH_INFO {
        let mut p = DISPLAYCONFIG_PATH_INFO::default();
        p.sourceInfo.Anonymous.modeInfoIdx = source;
        p.targetInfo.Anonymous.modeInfoIdx = target;
        p
    }

    fn source(x: i32, y: i32) -> DISPLAYCONFIG_MODE_INFO {
        let mut m = DISPLAYCONFIG_MODE_INFO { infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, ..Default::default() };
        m.Anonymous.sourceMode.position = POINTL { x, y };
        m
    }

    fn at(m: &DISPLAYCONFIG_MODE_INFO) -> (i32, i32) {
        let p = unsafe { m.Anonymous.sourceMode.position };
        (p.x, p.y)
    }

    #[test]
    fn modes_the_paths_dropped_are_dropped_and_the_rest_renumbered() {
        let mut cfg =
            Config { paths: vec![path(2, INVALID), path(4, INVALID)], modes: (0..5).map(|i| source(i, 0)).collect() };
        compact_modes(&mut cfg);
        assert_eq!(cfg.modes.iter().map(at).collect::<Vec<_>>(), vec![(2, 0), (4, 0)]);
        assert_eq!(
            unsafe { (cfg.paths[0].sourceInfo.Anonymous.modeInfoIdx, cfg.paths[1].sourceInfo.Anonymous.modeInfoIdx) },
            (0, 1)
        );
    }

    #[test]
    fn making_a_screen_main_moves_every_screen_by_the_same_amount() {
        let mut cfg =
            Config { paths: vec![path(0, INVALID), path(1, INVALID)], modes: vec![source(0, 0), source(1920, -300)] };
        move_origin(&mut cfg, (1920, -300));
        assert_eq!(cfg.modes.iter().map(at).collect::<Vec<_>>(), vec![(-1920, 300), (0, 0)]);
    }

    #[test]
    fn a_change_that_stays_is_taken_into_the_snapshot_a_revert_puts_back() {
        let cfg =
            Config { paths: vec![path(0, INVALID), path(1, INVALID)], modes: vec![source(0, 0), source(1920, 0)] };
        let mut snap = Snapshot { cfg, scales: vec![("a".into(), 100)], hdr: Vec::new(), connected: None };
        snap.keep("A", Change::Scale(150));
        snap.keep("b", Change::Scale(125));
        assert_eq!((snap.scale_of("a"), snap.scale_of("b")), (Some(150), Some(125)));
        // The screen made main sits at 0,0, and the others move with it.
        snap.keep_main_at((1920, 0));
        assert_eq!(snap.cfg.modes.iter().map(at).collect::<Vec<_>>(), vec![(-1920, 0), (0, 0)]);
        // A risky change isn't taken in: it goes back.
        snap.keep("a", Change::Hdr(true));
        assert!(snap.hdr.is_empty());
    }

    #[test]
    fn a_revert_falls_back_to_the_screens_still_connected() {
        let mut gone = path(0, INVALID);
        gone.targetInfo.id = 1;
        let mut here = path(1, INVALID);
        here.targetInfo.id = 2;
        let cfg = Config { paths: vec![gone, here], modes: vec![source(0, 0), source(1920, 0)] };
        let left = still_connected(&cfg, &[((0, 0), 2), ((0, 0), 3)]);
        assert_eq!(left.paths.len(), 1);
        assert_eq!(left.paths[0].targetInfo.id, 2);
        // Its mode is renumbered, and with the main screen gone it becomes main.
        assert_eq!(left.modes.iter().map(at).collect::<Vec<_>>(), vec![(0, 0)]);
        assert!(still_connected(&cfg, &[]).paths.is_empty());
    }

    #[test]
    fn some_screen_always_sits_at_the_origin() {
        let mut cfg = Config {
            paths: vec![path(0, INVALID), path(1, INVALID)],
            modes: vec![source(1920, 100), source(3840, 100)],
        };
        ensure_main(&mut cfg);
        assert_eq!(cfg.modes.iter().map(at).collect::<Vec<_>>(), vec![(0, 0), (1920, 0)]);
    }
}
