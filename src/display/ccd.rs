//! Reading the display configuration (CCD) and what Windows keeps beside it: the scale and HDR.

use super::modes::{gdi_modes, gdi_name, native_mode};
use super::{ModeNow, ScreenView, hdr_from_color, hdr_from_color2, identity, rotation_degrees, scale_view};
use crate::desk::Mon;
use crate::monitors::target_info;
use crate::state::InactiveScreen;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, LUID};
use windows::Win32::Graphics::Gdi::DISPLAYCONFIG_PATH_ACTIVE;

// DisplayConfigGetDeviceInfo requests. The negative one (scale) is undocumented, but it is what
// Windows' own Settings page asks.
const GET_COLOR_INFO: i32 = 9;
const GET_COLOR_INFO_2: i32 = 15;
pub(super) const GET_DPI_SCALE: i32 = -3;

#[repr(C)]
pub(super) struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    pub(super) min: i32,
    pub(super) cur: i32,
    pub(super) max: i32,
}

#[repr(C)]
struct ColorInfo {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    bits: u32,
    encoding: u32,
    bpc: u32,
}

#[repr(C)]
struct ColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    bits: u32,
    encoding: u32,
    bpc: u32,
    mode: u32,
}

/// The display configuration: its paths and modes.
#[derive(Clone, Default)]
pub(super) struct Config {
    pub(super) paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    pub(super) modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

/// Every info struct starts with the header: fill it in, then ask.
pub(super) fn info<T>(kind: i32, adapter: LUID, id: u32) -> Option<T> {
    let mut v: T = unsafe { std::mem::zeroed() };
    let h = &mut v as *mut T as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER;
    unsafe {
        *h = header::<T>(kind, adapter, id);
        (DisplayConfigGetDeviceInfo(h) == 0).then_some(v)
    }
}

pub(super) fn header<T>(kind: i32, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

/// The display configuration now: every possible path (`all`, screens that are off included,
/// hundreds behind a dock) or only the active ones.
pub(super) fn query(all: bool) -> Result<Config, String> {
    let flags = if all { QDC_ALL_PATHS } else { QDC_ONLY_ACTIVE_PATHS };
    // A few tries only: under a burst of changes an error is better.
    for _ in 0..5 {
        let (mut np, mut nm) = (0u32, 0u32);
        unsafe { GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) }.ok().map_err(|e| e.message())?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let r = unsafe { QueryDisplayConfig(flags, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) };
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue; // A screen appeared between the two calls.
        }
        r.ok().map_err(|e| e.message())?;
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        return Ok(Config { paths, modes });
    }
    Err("The display configuration keeps changing".into())
}

pub(super) fn is_active(p: &DISPLAYCONFIG_PATH_INFO) -> bool {
    p.flags & DISPLAYCONFIG_PATH_ACTIVE != 0
}

pub(super) fn src_idx(p: &DISPLAYCONFIG_PATH_INFO) -> u32 {
    unsafe { p.sourceInfo.Anonymous.modeInfoIdx }
}

pub(super) fn tgt_idx(p: &DISPLAYCONFIG_PATH_INFO) -> u32 {
    unsafe { p.targetInfo.Anonymous.modeInfoIdx }
}

pub(super) fn source_mode(cfg: &Config, p: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_SOURCE_MODE> {
    cfg.modes
        .get(src_idx(p) as usize)
        .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        .map(|m| unsafe { m.Anonymous.sourceMode })
}

fn target_hz(cfg: &Config, p: &DISPLAYCONFIG_PATH_INFO) -> u32 {
    cfg.modes
        .get(tgt_idx(p) as usize)
        .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
        .map(|m| unsafe { m.Anonymous.targetMode.targetVideoSignalInfo.vSyncFreq })
        .filter(|f| f.Denominator != 0)
        .map_or(0, |f| (f.Numerator as f64 / f.Denominator as f64).round() as u32)
}

/// The scale a source has, recommends and offers, as Windows' Settings page shows it.
pub(super) fn scale_info(adapter: LUID, source: u32) -> Option<super::ScaleView> {
    let d: DpiGet = info(GET_DPI_SCALE, adapter, source)?;
    scale_view(d.min, d.cur, d.max)
}

/// HDR of a target: `None` when it isn't supported, else on or off.
pub(super) fn hdr_info(adapter: LUID, target: u32) -> Option<bool> {
    if let Some(c) = info::<ColorInfo2>(GET_COLOR_INFO_2, adapter, target) {
        return hdr_from_color2(c.bits);
    }
    let c: ColorInfo = info(GET_COLOR_INFO, adapter, target)?;
    hdr_from_color(c.bits)
}

/// A screen in use, from its active path.
fn active_screen(cfg: &Config, number: u32, mon: &Mon, p: &DISPLAYCONFIG_PATH_INFO) -> ScreenView {
    let (t, s) = (&p.targetInfo, &p.sourceInfo);
    let now = source_mode(cfg, p).map(|m| (m.width, m.height));
    let (resolutions, gdi_hz) =
        gdi_name(s.adapterId, s.id).map(|gdi| gdi_modes(&mon.id, &gdi, now.unwrap_or_default())).unwrap_or_default();
    let hz = if gdi_hz > 0 { gdi_hz } else { target_hz(cfg, p) };
    ScreenView {
        mode: now.map(|(width, height)| ModeNow { width, height, hz }),
        resolutions,
        recommended: native_mode(&mon.id, t),
        rotation: rotation_degrees(t.rotation.0),
        scale: scale_info(s.adapterId, s.id),
        hdr: hdr_info(t.adapterId, t.id),
        ..bare(number, &mon.id, &mon.name, mon.primary, true)
    }
}

/// A screen with nothing read from Windows.
fn bare(number: u32, id: &str, name: &str, primary: bool, active: bool) -> ScreenView {
    ScreenView {
        id: id.to_string(),
        key: id.to_string(),
        number,
        name: name.to_string(),
        primary,
        active,
        mode: None,
        resolutions: Vec::new(),
        recommended: None,
        rotation: 0,
        scale: None,
        hdr: None,
        edid: None,
    }
}

/// Whether this is the first time this run that the screen's EDID is dumped.
#[cfg(debug_assertions)]
fn first_dump(id: &str) -> bool {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static DONE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    DONE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string())
}

/// What Windows has set on each screen: those in use, numbered as Line Up has them, then the
/// connected ones that are off. A screen Windows has no active path for says only that it is in use.
pub fn screens(mons: &[Mon], inactive: &[InactiveScreen]) -> Vec<ScreenView> {
    let cfg = query(false).unwrap_or_default();
    let paths: Vec<(String, &DISPLAYCONFIG_PATH_INFO)> = cfg
        .paths
        .iter()
        .filter(|p| is_active(p))
        .filter_map(|p| target_info(p.targetInfo.adapterId, p.targetInfo.id).map(|(id, _)| (id, p)))
        .collect();
    let on = mons.iter().enumerate().map(|(i, m)| {
        let number = i as u32 + 1;
        match paths.iter().find(|(id, _)| id.eq_ignore_ascii_case(&m.id)) {
            Some((_, p)) => active_screen(&cfg, number, m, p),
            None => bare(number, &m.id, &m.name, m.primary, true),
        }
    });
    let off = inactive.iter().enumerate().map(|(i, s)| {
        let name = if s.name.is_empty() { format!("Display {}", mons.len() + i + 1) } else { s.name.clone() };
        bare((mons.len() + i) as u32 + 1, &s.id, &name, false, false)
    });
    let mut list: Vec<ScreenView> = on.chain(off).collect();
    let keys = identity::keys_of(list.iter().map(|s| s.id.as_str()));
    for screen in &mut list {
        let bytes = identity::edid(&screen.id);
        // Debug builds with SEAM_DUMP_EDID=1 and SEAM_LOG=1 write each screen's EDID to seam.log, for
        // making test fixtures. It has the serial number: keep it out of the repo.
        #[cfg(debug_assertions)]
        if std::env::var_os("SEAM_DUMP_EDID").is_some_and(|v| v == "1") && first_dump(&screen.id) {
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            crate::log::info!("edid {}: {hex}", screen.id);
        }
        screen.edid = super::edid::parse(&bytes);
        if let Some(key) = keys.get(&screen.id) {
            screen.key.clone_from(key);
        }
    }
    list
}
