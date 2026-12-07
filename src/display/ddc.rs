//! DDC/CI: asking an external screen for its settings, and setting them, over its cable.
//!
//! A call takes 50 to 200 ms and listing a screen's codes takes seconds, so none of this is for the
//! tray thread. One worker makes every call, and `BUS` lets only one go at a time.

use super::ccd::query;
use super::modes::gdi_name;
use super::prefs::ScreenPrefs;
use super::vcp::{Vcp, parse_caps, percent, read_codes};
use super::wmi;
use crate::log;
use crate::monitors::{target_info, wstr};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;
use windows::core::{BOOL, PCWSTR};

/// One exchange with the screens at a time. It also keeps each code's largest value, screen by
/// screen (see `slot`).
static BUS: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

pub(super) fn bus() -> MutexGuard<'static, BTreeMap<String, u32>> {
    BUS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The key of a code's largest value for a screen, in `BUS`.
fn slot(id: &str, code: u8) -> String {
    format!("{id}|{code:02x}")
}

/// A screen in use: its id, the start of its WMI instance name when it is a built-in screen, and
/// its Windows monitor.
#[derive(Clone)]
pub struct Target {
    pub id: String,
    pub wmi: Option<String>,
    monitor: HMONITOR,
}

fn is_internal(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> bool {
    matches!(
        t,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
    )
}

unsafe extern "system" fn each_monitor(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(h, &mut mi as *mut _ as *mut MONITORINFO) }.as_bool() {
        unsafe { (*(out.0 as *mut HashMap<String, HMONITOR>)).insert(wstr(&mi.szDevice), h) };
    }
    true.into()
}

/// The screens in use with their Windows monitor, in the order of their physical handles: screens
/// that show the same picture share a monitor, and `with_ddc` pairs them in that order.
pub fn targets() -> Result<Vec<Target>, String> {
    let mut gdi: HashMap<String, HMONITOR> = HashMap::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each_monitor), LPARAM(&mut gdi as *mut _ as isize)) };
    let cfg = query(false)?;
    let mut kids: HashMap<Vec<u16>, Vec<String>> = HashMap::new();
    let mut out: Vec<(Target, usize)> = cfg
        .paths
        .iter()
        .filter_map(|p| {
            let (t, s) = (&p.targetInfo, &p.sourceInfo);
            let name = gdi_name(s.adapterId, s.id)?;
            let monitor = gdi.get(&wstr(&name)).copied()?;
            let (path, _) = target_info(t.adapterId, t.id)?;
            let wmi = is_internal(t.outputTechnology).then(|| wmi::instance(&path));
            let rank =
                kids.entry(name).or_insert_with_key(|n| children(n)).iter().position(|c| c.eq_ignore_ascii_case(&path));
            Some((Target { id: path, wmi, monitor }, rank.unwrap_or(usize::MAX)))
        })
        .collect();
    out.sort_by_key(|o| o.1);
    Ok(out.into_iter().map(|o| o.0).collect())
}

/// The active screens of a Windows monitor (`\\.\DISPLAY1`): several when it is duplicated. dxva2
/// gives their physical handles in this order, which isn't the display config's.
fn children(gdi: &[u16]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR(gdi.as_ptr()), i, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() {
            return out;
        }
        if d.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
            out.push(wstr(&d.DeviceID));
        }
    }
    out
}

/// Call `f` for each active external screen that isn't blocked, with its DDC/CI handle.
fn with_ddc(
    targets: &[Target],
    blocked: &dyn Fn(&str) -> bool,
    mut f: impl FnMut(&mut BTreeMap<String, u32>, &str, HANDLE),
) {
    for (i, t) in targets.iter().enumerate() {
        if targets.iter().position(|o| o.monitor == t.monitor) != Some(i) {
            continue; // its monitor is done already
        }
        let mut n = 0;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(t.monitor, &mut n) }.is_err() || n == 0 {
            continue;
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); n as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(t.monitor, &mut phys) }.is_err() {
            continue;
        }
        for (target, p) in targets.iter().filter(|o| o.monitor == t.monitor).zip(&phys) {
            if target.wmi.is_none() && !blocked(&target.id) {
                f(&mut bus(), &target.id, p.hPhysicalMonitor);
            }
        }
        let _ = unsafe { DestroyPhysicalMonitors(&phys) };
    }
}

/// Why an exchange failed. The text is made where it is shown: the code decides on the kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdcError {
    /// No DDC/CI handle: the screen is off, or has DDC/CI turned off in its menu.
    Unreachable,
    /// Blocked for this screen.
    Blocked,
    /// The screen doesn't answer for this code.
    NoReply,
    /// The screen refused the value.
    Refused,
    /// The screen sent no list of its codes.
    NoCaps,
}

impl std::fmt::Display for DdcError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            DdcError::Unreachable => "This screen doesn't answer over DDC/CI",
            DdcError::Blocked => "DDC/CI is blocked for this screen",
            DdcError::NoReply => "The screen doesn't answer for this setting",
            DdcError::Refused => "The screen didn't accept the setting",
            DdcError::NoCaps => "The screen didn't list its controls",
        })
    }
}

/// At the edge, an error is its text, so `?` is enough.
impl From<DdcError> for String {
    fn from(e: DdcError) -> String {
        e.to_string()
    }
}

pub type Ddc<T> = Result<T, DdcError>;

/// Call `f` with the DDC/CI handle of screen `id`, if it has one. Only the handles of its own
/// Windows monitor are opened, not those of every screen.
pub fn on_screen<T>(id: &str, prefs: &ScreenPrefs, f: impl FnOnce(&mut BTreeMap<String, u32>, HANDLE) -> T) -> Ddc<T> {
    if prefs.blocked {
        return Err(DdcError::Blocked);
    }
    let ts = targets().map_err(|_| DdcError::Unreachable)?;
    let Some(monitor) = ts.iter().find(|t| t.id == id).map(|t| t.monitor) else { return Err(DdcError::Unreachable) };
    let group: Vec<Target> = ts.into_iter().filter(|t| t.monitor == monitor).collect();
    let (mut f, mut out) = (Some(f), None);
    with_ddc(&group, &|_| false, |max, k, h| {
        // Only for the right screen: the first one walked would take it otherwise.
        if k != id {
            return;
        }
        if let Some(f) = f.take() {
            out = Some(f(max, h));
        }
    });
    out.ok_or(DdcError::Unreachable)
}

/// Read a code. The DDC/CI bus fails now and then, mostly when another program asks the screen at
/// the same time, so it is tried once more 50 ms later.
fn read(h: HANDLE, code: u8) -> Option<Vcp> {
    (0..2).find_map(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        let (mut cur, mut max) = (0, 0);
        let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(h, code, None, &mut cur, Some(&mut max)) } != 0;
        // Some screens say 65535 and take only 0 to 100.
        let max = if max == 0xFFFF && cur <= 100 { 100 } else { max };
        ok.then_some((cur, max))
    })
}

/// Set a continuous code to `pct` % of its largest value.
fn set_level(max: &mut BTreeMap<String, u32>, id: &str, h: HANDLE, code: u8, pct: u32) -> Ddc<()> {
    let s = slot(id, code);
    match max.get(&s).copied().or_else(|| read(h, code).map(|x| x.1)).filter(|&m| m > 0) {
        Some(m) if unsafe { SetVCPFeature(h, code, (pct.min(100) * m + 50) / 100) } != 0 => {
            max.insert(s, m);
            Ok(())
        }
        Some(_) => Err(DdcError::Refused),
        None => Err(DdcError::NoReply),
    }
}

/// The brightness of the screens in `wanted` that answer over DDC/CI, as the slider's value, by id.
/// `targets` is every screen in use: screens that share a monitor are paired with its handles by
/// their place among them, so the ones not wanted are left out by a filter, never by the list.
pub fn read_brightness(
    targets: &[Target],
    wanted: &dyn Fn(&str) -> bool,
    prefs: &dyn Fn(&str) -> ScreenPrefs,
) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    with_ddc(targets, &|id| prefs(id).blocked || !wanted(id), |max, id, h| {
        let prefs = prefs(id);
        let code = prefs.brightness_code();
        let r = read(h, code).filter(|x| x.1 > 0);
        if let Some((_, m)) = r {
            max.insert(slot(id, code), m);
        }
        if let Some(pct) = r.and_then(percent) {
            out.insert(id.to_string(), prefs.range.to_slider(pct));
        }
    });
    out
}

/// Set a screen's brightness, as the slider's value.
pub fn set_brightness(id: &str, prefs: &ScreenPrefs, pct: u32) -> Ddc<()> {
    let (code, to) = (prefs.brightness_code(), prefs.range.to_hw(pct));
    let result = on_screen(id, prefs, |max, h| set_level(max, id, h, code, to)).and_then(|r| r);
    log::info!("ddc write: {id} code {code:#04x} to {to}% (slider {pct}%): {result:?}");
    result
}

/// The codes the screen lists in its MCCS capabilities string, with the values each setting with a
/// list allows. Slow: one to three seconds.
pub fn caps(id: &str, prefs: &ScreenPrefs) -> Ddc<BTreeMap<u8, Vec<u8>>> {
    on_screen(id, prefs, |_, h| {
        (0..2).find_map(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(200));
            }
            let mut n = 0;
            if unsafe { GetCapabilitiesStringLength(h, &mut n) } == 0 || n == 0 {
                return None;
            }
            let mut buf = vec![0u8; n as usize];
            (unsafe { CapabilitiesRequestAndCapabilitiesReply(h, &mut buf) } != 0)
                .then(|| parse_caps(&String::from_utf8_lossy(&buf)))
        })
    })?
    .filter(|c| !c.is_empty())
    .ok_or(DdcError::NoCaps)
}

/// The value and largest value of each code, `None` for one that doesn't answer.
pub fn values(id: &str, prefs: &ScreenPrefs, codes: &[u8]) -> Ddc<Vec<(u8, Option<Vcp>)>> {
    on_screen(id, prefs, |max, h| {
        let vals = read_codes(codes, |c| read(h, c));
        for (c, r) in &vals {
            if let Some((_, m)) = r.filter(|x| x.1 > 0) {
                max.insert(slot(id, *c), m);
            }
        }
        vals
    })
}

/// Send a raw value, for a setting with a list of values.
pub fn set_value(id: &str, prefs: &ScreenPrefs, code: u8, value: u32) -> Ddc<()> {
    let result = on_screen(id, prefs, |_, h| unsafe { SetVCPFeature(h, code, value) } != 0)
        .and_then(|sent| sent.then_some(()).ok_or(DdcError::Refused));
    log::info!("ddc write: {id} code {code:#04x} value {value}: {result:?}");
    result
}

/// Set a continuous code to `pct` % of its range.
pub fn set_percent(id: &str, prefs: &ScreenPrefs, code: u8, pct: u32) -> Ddc<()> {
    let result = on_screen(id, prefs, |max, h| set_level(max, id, h, code, pct)).and_then(|r| r);
    log::info!("ddc write: {id} code {code:#04x} to {pct}%: {result:?}");
    result
}
