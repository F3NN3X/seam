//! Windows Color System: the profiles tied to a screen, and changing them. A screen is known to
//! it by its monitor's device key (`EnumDisplayDevicesW`, as `ddc.rs` finds the monitor) for the
//! classic calls, and by its adapter and source for the advanced color (HDR) ones.
//!
//! Every write is for the signed-in account. Windows applies a change to the association by
//! itself: there is no call to make for it to show without signing out.

use super::ccd;
use super::color::Raw;
use super::icc;
use super::modes::gdi_name;
use crate::monitors::{target_info, wstr};
use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HLOCAL, LUID, LocalFree};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::UI::ColorSystem::*;
use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

const USER: WCS_PROFILE_MANAGEMENT_SCOPE = WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER;
const SYSTEM: WCS_PROFILE_MANAGEMENT_SCOPE = WCS_PROFILE_MANAGEMENT_SCOPE_SYSTEM_WIDE;
/// The device class of a monitor, `mntr`.
const MONITOR: u32 = 0x6D6E_7472;

/// A screen as Windows' color system knows it.
#[derive(Clone)]
pub struct Target {
    /// Seam's id for the screen.
    pub id: String,
    /// The monitor's device key, zero-terminated.
    device: Vec<u16>,
    adapter: LUID,
    source: u32,
    /// The screen can be in advanced color (HDR), so it has an HDR profile.
    pub hdr_capable: bool,
}

/// The screens in use, with what the color system calls each.
pub fn targets() -> Vec<Target> {
    let Ok(cfg) = ccd::query(false) else { return Vec::new() };
    cfg.paths
        .iter()
        .filter(|p| ccd::is_active(p))
        .filter_map(|p| {
            let (t, s) = (&p.targetInfo, &p.sourceInfo);
            let (id, _) = target_info(t.adapterId, t.id)?;
            let gdi = gdi_name(s.adapterId, s.id)?;
            let device = (0..).map_while(|i| monitor(&gdi, i)).find(|(path, _)| path.eq_ignore_ascii_case(&id))?.1;
            let hdr = ccd::hdr_info(t.adapterId, t.id).is_some();
            Some(Target { id, device, adapter: s.adapterId, source: s.id, hdr_capable: hdr })
        })
        .collect()
}

/// Monitor `i` of a GDI source: its device path, and its device key, which the color system takes.
fn monitor(gdi: &[u16], i: u32) -> Option<(String, Vec<u16>)> {
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    if !unsafe { EnumDisplayDevicesW(PCWSTR(gdi.as_ptr()), i, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() {
        return None;
    }
    // Not active: still listed, and not the one asked for.
    let path = if d.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) { wstr(&d.DeviceID) } else { String::new() };
    let mut key = wstr(&d.DeviceKey).encode_utf16().collect::<Vec<u16>>();
    key.push(0);
    Some((path, key))
}

/// Windows' color folder.
pub fn directory() -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let mut bytes = (buf.len() * 2) as u32;
    unsafe { GetColorDirectoryW(PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut bytes) }
        .as_bool()
        .then(|| wstr(&buf).into())
}

/// A profile's name, read from its file in the color folder; the file name if that can't be read.
pub fn name_of(file: &str) -> String {
    let stem = || file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_string();
    let Some(path) = directory().map(|d| d.join(file)) else { return stem() };
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= icc::MAX_BYTES);
    let bytes = if small { std::fs::read(&path).ok() } else { None };
    bytes.and_then(|b| icc::name_of(&b, file).ok()).unwrap_or_else(stem)
}

/// The refusal for a failed call, which says so when Windows needs administrator rights.
fn failed(what: &str, e: &windows::core::Error) -> String {
    if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
        format!("Windows needs administrator rights to {what}")
    } else {
        format!("Windows couldn't {what}: {}", e.message())
    }
}

/// A multi-string, as `WcsEnumColorProfiles` gives it.
fn strings(bytes: &[u8]) -> Vec<String> {
    let wide: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    wide.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// The profiles tied to the screen in a scope, in Windows' order.
fn enumerate(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Vec<String> {
    let query = ENUMTYPEW {
        dwSize: size_of::<ENUMTYPEW>() as u32,
        dwVersion: ENUM_TYPE_VERSION,
        dwFields: ET_DEVICENAME,
        pDeviceName: PCWSTR(t.device.as_ptr()),
        ..Default::default()
    };
    let mut bytes = 0u32;
    if !unsafe { WcsEnumColorProfilesSize(scope, &query, &mut bytes) }.as_bool() || bytes == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; bytes as usize];
    if !unsafe { WcsEnumColorProfiles(scope, &query, &mut buf, None) }.as_bool() {
        return Vec::new();
    }
    strings(&buf)
}

/// The default profile of the screen in a scope, if it has one.
fn default_of(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Option<String> {
    let device = PCWSTR(t.device.as_ptr());
    let mut bytes = 0u32;
    unsafe { WcsGetDefaultColorProfileSize(scope, device, CPT_ICC, CPST_NONE, 0, &mut bytes) }.ok().ok()?;
    if bytes <= 2 {
        return None;
    }
    let mut buf = vec![0u16; bytes as usize / 2];
    unsafe { WcsGetDefaultColorProfile(scope, device, CPT_ICC, CPST_NONE, 0, bytes, PWSTR(buf.as_mut_ptr())) }
        .ok()
        .ok()?;
    Some(wstr(&buf)).filter(|name| !name.is_empty())
}

/// A string Windows allocated: copied, and freed.
fn taken(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let text = unsafe { p.to_string() }.ok();
    unsafe { LocalFree(Some(HLOCAL(p.0.cast()))) };
    text.filter(|s| !s.is_empty())
}

/// The advanced color (HDR) profiles of the screen, and its default.
fn advanced(t: &Target) -> (Vec<String>, Option<String>) {
    let (mut list, mut count) = (std::ptr::null_mut::<PWSTR>(), 0u32);
    let mut names = Vec::new();
    if unsafe { ColorProfileGetDisplayList(USER, t.adapter, t.source, &mut list, &mut count) }.is_ok()
        && !list.is_null()
    {
        names = (0..count as usize).filter_map(|i| unsafe { (*list.add(i)).to_string().ok() }).collect();
        // The names are inside what Windows allocated, which is the one block freed.
        unsafe { LocalFree(Some(HLOCAL(list.cast()))) };
    }
    let default =
        unsafe { ColorProfileGetDisplayDefault(USER, t.adapter, t.source, CPT_ICC, CPST_EXTENDED_DISPLAY_COLOR_MODE) };
    (names, default.ok().and_then(taken))
}

/// Whether the screen uses the account's own profiles.
pub fn per_user(t: &Target) -> bool {
    let mut on = BOOL(0);
    unsafe { WcsGetUsePerUserProfiles(PCWSTR(t.device.as_ptr()), MONITOR, &mut on) }.as_bool() && on.as_bool()
}

/// What Windows has for the screen.
pub fn read(t: &Target) -> Raw {
    let (hdr, hdr_default) = if t.hdr_capable { advanced(t) } else { (Vec::new(), None) };
    Raw {
        per_user: per_user(t),
        user: enumerate(USER, t),
        system: enumerate(SYSTEM, t),
        user_default: default_of(USER, t),
        system_default: default_of(SYSTEM, t),
        hdr,
        hdr_default,
    }
}

/// Use the account's own profiles on the screen, or the ones Windows picks for every account.
pub fn set_per_user(t: &Target, on: bool) -> Result<(), String> {
    unsafe { WcsSetUsePerUserProfiles(PCWSTR(t.device.as_ptr()), MONITOR, on) }
        .ok()
        .map_err(|e| failed("change that setting", &e))
}

fn installed(file: &str) -> Result<PathBuf, String> {
    let path = directory().map(|d| d.join(file)).filter(|p| p.is_file());
    path.ok_or_else(|| "Windows doesn't have that color profile".to_string())
}

/// Make an installed profile the screen's default. `hdr` sets the HDR profile.
pub fn make_default(t: &Target, file: &str, hdr: bool) -> Result<(), String> {
    installed(file)?;
    let name = HSTRING::from(file);
    if hdr {
        if !t.hdr_capable {
            return Err("That screen has no HDR color profile".into());
        }
        unsafe { ColorProfileAddDisplayAssociation(USER, &name, t.adapter, t.source, false, true) }
            .and_then(|()| unsafe {
                ColorProfileSetDisplayDefaultAssociation(
                    USER,
                    &name,
                    CPT_ICC,
                    CPST_EXTENDED_DISPLAY_COLOR_MODE,
                    t.adapter,
                    t.source,
                )
            })
            .map_err(|e| failed("set a color profile", &e))
    } else {
        // A default of the account's own only counts while the screen uses the account's profiles.
        if !per_user(t) {
            set_per_user(t, true)?;
        }
        let device = PCWSTR(t.device.as_ptr());
        let tie = unsafe { WcsAssociateColorProfileWithDevice(USER, &name, device) }.ok();
        tie.and_then(|()| unsafe { WcsSetDefaultColorProfile(USER, device, CPT_ICC, CPST_NONE, 0, &name) }.ok())
            .map_err(|e| failed("set a color profile", &e))
    }
}

/// Take a profile off the screen, as far as the account's own association goes.
pub fn untie(t: &Target, file: &str) -> Result<(), String> {
    let (own, hdr) = (enumerate(USER, t), if t.hdr_capable { advanced(t).0 } else { Vec::new() });
    let listed = |list: &[String]| list.iter().any(|f| f.eq_ignore_ascii_case(file));
    if !listed(&own) && !listed(&hdr) {
        return Err("That profile is set for every account, and only Windows can take it off".into());
    }
    let name = HSTRING::from(file);
    if listed(&own) {
        unsafe { WcsDisassociateColorProfileFromDevice(USER, &name, PCWSTR(t.device.as_ptr())) }
            .ok()
            .map_err(|e| failed("take a color profile off a screen", &e))?;
    }
    if listed(&hdr) {
        unsafe { ColorProfileRemoveDisplayAssociation(USER, &name, t.adapter, t.source, true) }
            .map_err(|e| failed("take a color profile off a screen", &e))?;
    }
    Ok(())
}

/// Put a profile file into Windows' color folder unless it is there, and tie it to the screen.
/// Returns the file's name in the folder.
pub fn add(t: &Target, bytes: &[u8], path: &std::path::Path) -> Result<String, String> {
    let file = path.file_name().and_then(|f| f.to_str()).ok_or("That isn't a color profile file")?;
    let folder = directory().ok_or("Windows didn't say where color profiles are kept")?;
    let there = folder.join(file);
    match std::fs::read(&there) {
        Ok(kept) if kept != bytes => {
            return Err(
                "Windows has a different color profile with that file name. Rename the file and add it again".into()
            );
        }
        Ok(_) => {}
        Err(_) => {
            let from = HSTRING::from(path.as_os_str());
            unsafe { InstallColorProfileW(PCWSTR::null(), &from) }
                .ok()
                .map_err(|e| failed("add a color profile", &e))?;
        }
    }
    let name = HSTRING::from(file);
    unsafe { WcsAssociateColorProfileWithDevice(USER, &name, PCWSTR(t.device.as_ptr())) }
        .ok()
        .map_err(|e| failed("add a color profile", &e))?;
    Ok(file.to_string())
}

/// Take a profile out of Windows and delete its file.
pub fn uninstall(file: &str) -> Result<(), String> {
    installed(file)?;
    unsafe { UninstallColorProfileW(PCWSTR::null(), &HSTRING::from(file), true) }
        .ok()
        .map_err(|e| failed("remove a color profile", &e))
}
