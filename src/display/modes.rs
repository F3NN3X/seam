//! The modes a screen's driver lists, and its native one. Both are slow to read and change only
//! when a screen is plugged in or the topology changes, so they are kept until then.

use super::ccd::info;
use super::{RawModes, Resolution, add_mode, resolutions};
use crate::monitors::wstr;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

const GET_SOURCE_NAME: i32 = 1;
const GET_PREFERRED_MODE: i32 = 3;

/// The driver's modes per screen. Listing them takes 50 to 80 ms.
static MODES: Mutex<BTreeMap<String, RawModes>> = Mutex::new(BTreeMap::new());
/// Each screen's native mode. Reading it takes several milliseconds a screen behind a dock.
static NATIVE: Mutex<BTreeMap<String, (u32, u32)>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts the times the modes were forgotten, so a list read before one isn't kept after it.
static FORGOTTEN: AtomicU64 = AtomicU64::new(0);

/// Forget the modes kept, at every display change: the same connector can be another screen.
pub fn forget_modes() {
    FORGOTTEN.fetch_add(1, Ordering::SeqCst);
    lock(&MODES).clear();
    lock(&NATIVE).clear();
}

/// A source's GDI name (`\\.\DISPLAY1`), zero-terminated for the GDI calls.
pub(super) fn gdi_name(adapter: LUID, source: u32) -> Option<Vec<u16>> {
    let n: DISPLAYCONFIG_SOURCE_DEVICE_NAME = info(GET_SOURCE_NAME, adapter, source)?;
    let len = n.viewGdiDeviceName.iter().position(|&c| c == 0)?;
    Some(n.viewGdiDeviceName[..=len].to_vec())
}

/// Mode `i` of a GDI source, or with `ENUM_CURRENT_SETTINGS` its current one.
pub(super) fn devmode(gdi: &[u16], i: u32) -> Option<DEVMODEW> {
    let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(PCWSTR(gdi.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm) }
        .as_bool()
        .then_some(dm)
}

/// The native mode (width, height) of screen `key`, read once. A failed read isn't kept, so the next call tries again.
pub(super) fn native_mode(key: &str, t: &DISPLAYCONFIG_PATH_TARGET_INFO) -> Option<(u32, u32)> {
    if let Some(&n) = lock(&NATIVE).get(key) {
        return Some(n);
    }
    let generation = FORGOTTEN.load(Ordering::SeqCst);
    let preferred: DISPLAYCONFIG_TARGET_PREFERRED_MODE = info(GET_PREFERRED_MODE, t.adapterId, t.id)?;
    let n = (preferred.width, preferred.height);
    let mut native = lock(&NATIVE);
    // Forgotten while it was read: the connector may be another screen, so it isn't kept.
    if FORGOTTEN.load(Ordering::SeqCst) == generation {
        native.insert(key.to_string(), n);
    }
    drop(native);
    Some(n)
}

/// The driver's modes of a source (slow).
fn raw_modes(gdi: &[u16]) -> RawModes {
    let mut map = RawModes::new();
    let mut i = 0;
    while let Some(d) = devmode(gdi, i) {
        i += 1;
        add_mode(&mut map, (d.dmPelsWidth, d.dmPelsHeight), d.dmBitsPerPel, d.dmDisplayFrequency);
    }
    map
}

/// The driver's resolutions with their rates, and the refresh rate now (0 when unknown). `key`
/// is the screen's id, as a GDI name can pass from one screen to another.
pub(super) fn gdi_modes(key: &str, gdi: &[u16], current: (u32, u32)) -> (Vec<Resolution>, u32) {
    let hz = devmode(gdi, ENUM_CURRENT_SETTINGS.0).map_or(0, |d| d.dmDisplayFrequency);
    let slot = format!("{key}|{}", wstr(gdi));
    // Not under the lock: listing the modes is slow, and `forget_modes` waits on it.
    let kept = lock(&MODES).get(&slot).cloned();
    let map = kept.unwrap_or_else(|| {
        let generation = FORGOTTEN.load(Ordering::SeqCst);
        let map = raw_modes(gdi);
        let mut modes = lock(&MODES);
        // Forgotten while it was read: the list may be of another screen, so it isn't kept.
        if FORGOTTEN.load(Ordering::SeqCst) == generation {
            modes.insert(slot, map.clone());
        }
        map
    });
    (resolutions(map, current), hz)
}
