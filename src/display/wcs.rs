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
use crate::log;
use crate::monitors::{target_info, wstr};
use std::io::Read;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, HLOCAL, LUID, LocalFree};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_MULTI_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::UI::ColorSystem::*;
use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

const USER: WCS_PROFILE_MANAGEMENT_SCOPE = WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER;
const SYSTEM: WCS_PROFILE_MANAGEMENT_SCOPE = WCS_PROFILE_MANAGEMENT_SCOPE_SYSTEM_WIDE;
/// The device class of a monitor, `mntr`.
const MONITOR: u32 = 0x6D6E_7472;
/// `GetDriveTypeW` answers for a removable and for a fixed drive.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// A screen as Windows' color system knows it.
#[derive(Clone)]
pub struct Target {
    /// Seam's id for the screen.
    pub id: String,
    /// The monitor's device id (`MONITOR\AUS32F2\{class}\0003`), zero-terminated, which the classic calls take.
    device: Vec<u16>,
    adapter: LUID,
    source: u32,
    /// The screen can be in advanced color (HDR), so it has an HDR profile.
    pub hdr_capable: bool,
}

impl Target {
    /// Where Windows keeps the screen's associations in the registry: `{class}\0003`.
    fn registry_id(&self) -> String {
        let id = String::from_utf16_lossy(&self.device[..self.device.len() - 1]);
        id.split('\\').skip(2).collect::<Vec<_>>().join("\\")
    }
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

/// Monitor `i` of a GDI source: its interface path, which is Seam's id, and its device id, which the
/// color system takes. The two come from the same call with and without the interface flag.
fn monitor(gdi: &[u16], i: u32) -> Option<(String, Vec<u16>)> {
    let ask = |flags| {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        unsafe { EnumDisplayDevicesW(PCWSTR(gdi.as_ptr()), i, &mut d, flags) }.as_bool().then_some(d)
    };
    let path = ask(EDD_GET_DEVICE_INTERFACE_NAME)?;
    let device = ask(0)?;
    // Not active: still listed, and not the one asked for.
    let path = if path.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) { wstr(&path.DeviceID) } else { String::new() };
    let mut id = wstr(&device.DeviceID).encode_utf16().collect::<Vec<u16>>();
    id.push(0);
    Some((path, id))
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
    let bytes = read_capped(&path).ok();
    bytes.and_then(|b| icc::name_of(&b, file).ok()).unwrap_or_else(stem)
}

/// A file's bytes, never more than the cap and one more: a bigger file is refused by `icc`.
fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(icc::MAX_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A profile file picked in the panel: on a local drive, a regular file, read once. A network path
/// or a device could block the worker for good.
pub fn read_local(path: &Path) -> Result<Vec<u8>, String> {
    let text = path.to_str().ok_or("Seam can't read that file")?;
    let drive = text.as_bytes();
    if drive.len() < 3 || !drive[0].is_ascii_alphabetic() || drive[1] != b':' || drive[2] != b'\\' {
        return Err("Choose a file on a drive in this PC".into());
    }
    let root = HSTRING::from(&text[..3]);
    let kind = unsafe { GetDriveTypeW(&root) };
    if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
        return Err("Choose a file on a drive in this PC".into());
    }
    let size = std::fs::metadata(path).map_err(|_| "Seam couldn't read that file".to_string())?;
    if !size.is_file() {
        return Err("That isn't a color profile file".into());
    }
    read_capped(path).map_err(|_| "Seam couldn't read that file".to_string())
}

/// The refusal for a failed call, which says so when Windows needs administrator rights.
fn failed(what: &str, e: &windows::core::Error) -> String {
    if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
        format!("Windows needs administrator rights to {what}")
    } else {
        format!("Windows couldn't {what}: {}", e.message())
    }
}

/// A call that found nothing, which isn't a failure: file not found, or element not found.
fn nothing(e: &windows::core::Error) -> bool {
    matches!(e.code().0 as u32 & 0xFFFF, 2 | 1168)
}

/// The error of a failed read, logged.
fn unread(what: &str, e: &windows::core::Error) -> String {
    log::info!("color: couldn't read {what}: {}", e.message());
    format!("Windows couldn't read the {what}: {}", e.message())
}

/// A multi-string, as `WcsEnumColorProfiles` gives it.
fn strings(bytes: &[u8]) -> Vec<String> {
    let wide: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    wide.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// The profiles tied to the screen in a scope, in Windows' order.
fn enumerate(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Result<Vec<String>, String> {
    let query = ENUMTYPEW {
        dwSize: size_of::<ENUMTYPEW>() as u32,
        dwVersion: ENUM_TYPE_VERSION,
        dwFields: ET_DEVICENAME,
        pDeviceName: PCWSTR(t.device.as_ptr()),
        ..Default::default()
    };
    let mut bytes = 0u32;
    if let Err(e) = unsafe { WcsEnumColorProfilesSize(scope, &query, &mut bytes) }.ok() {
        return if nothing(&e) { Ok(Vec::new()) } else { Err(unread("list of profiles", &e)) };
    }
    if bytes == 0 {
        return Ok(Vec::new());
    }
    let mut buf = vec![0u8; bytes as usize];
    unsafe { WcsEnumColorProfiles(scope, &query, &mut buf, None) }.ok().map_err(|e| unread("list of profiles", &e))?;
    Ok(strings(&buf))
}

/// The default profile of the screen in a scope, if it has one.
fn default_of(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Result<Option<String>, String> {
    let device = PCWSTR(t.device.as_ptr());
    let mut bytes = 0u32;
    if let Err(e) = unsafe { WcsGetDefaultColorProfileSize(scope, device, CPT_ICC, CPST_NONE, 0, &mut bytes) }.ok() {
        return if nothing(&e) { Ok(None) } else { Err(unread("default profile", &e)) };
    }
    if bytes <= 2 {
        return Ok(None);
    }
    let mut buf = vec![0u16; bytes as usize / 2];
    unsafe { WcsGetDefaultColorProfile(scope, device, CPT_ICC, CPST_NONE, 0, bytes, PWSTR(buf.as_mut_ptr())) }
        .ok()
        .map_err(|e| unread("default profile", &e))?;
    Ok(Some(wstr(&buf)).filter(|name| !name.is_empty()))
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

/// The advanced color (HDR) profiles of the screen, and its default. A screen with none may answer
/// with an error, so a failure here is logged and counts as none.
fn advanced(t: &Target) -> (Vec<String>, Option<String>) {
    let (mut list, mut count) = (std::ptr::null_mut::<PWSTR>(), 0u32);
    let mut names = Vec::new();
    match unsafe { ColorProfileGetDisplayList(USER, t.adapter, t.source, &mut list, &mut count) } {
        Ok(()) if !list.is_null() => {
            names = (0..count as usize).filter_map(|i| unsafe { (*list.add(i)).to_string().ok() }).collect();
            // The names are inside what Windows allocated, which is the one block freed.
            unsafe { LocalFree(Some(HLOCAL(list.cast()))) };
        }
        Ok(()) => {}
        Err(e) => log::info!("color: no HDR profile list for {}: {}", t.id, e.message()),
    }
    let default =
        unsafe { ColorProfileGetDisplayDefault(USER, t.adapter, t.source, CPT_ICC, CPST_EXTENDED_DISPLAY_COLOR_MODE) };
    if let Err(e) = &default {
        log::info!("color: no HDR default for {}: {}", t.id, e.message());
    }
    (names, default.ok().and_then(taken))
}

/// Whether the screen uses the account's own profiles.
pub fn per_user(t: &Target) -> Result<bool, String> {
    let mut on = BOOL(0);
    unsafe { WcsGetUsePerUserProfiles(PCWSTR(t.device.as_ptr()), MONITOR, &mut on) }
        .ok()
        .map_err(|e| unread("setting for this screen", &e))?;
    Ok(on.as_bool())
}

/// What Windows has for the screen.
pub fn read(t: &Target) -> Result<Raw, String> {
    let (hdr, hdr_default) = if t.hdr_capable { advanced(t) } else { (Vec::new(), None) };
    Ok(Raw {
        per_user: per_user(t)?,
        user: enumerate(USER, t)?,
        system: enumerate(SYSTEM, t)?,
        user_default: default_of(USER, t)?,
        system_default: default_of(SYSTEM, t)?,
        hdr,
        hdr_default,
    })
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

/// The name of an installed profile, if it is a profile for a screen.
pub fn installed_name(file: &str) -> Result<String, String> {
    let bytes = read_capped(&installed(file)?).map_err(|_| "Seam couldn't read that color profile".to_string())?;
    icc::name_of(&bytes, file).map_err(String::from)
}

/// Make an installed profile the screen's default. `hdr` sets the HDR profile.
pub fn make_default(t: &Target, file: &str, hdr: bool) -> Result<(), String> {
    installed(file)?;
    let name = HSTRING::from(file);
    if hdr {
        if !t.hdr_capable {
            return Err("That screen has no HDR color profile".into());
        }
        return unsafe { ColorProfileAddDisplayAssociation(USER, &name, t.adapter, t.source, false, true) }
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
            .map_err(|e| failed("set a color profile", &e));
    }
    // A default of the account's own only counts while the screen uses the account's profiles.
    let was = per_user(t)?;
    if !was {
        set_per_user(t, true)?;
    }
    let device = PCWSTR(t.device.as_ptr());
    let tie = unsafe { WcsAssociateColorProfileWithDevice(USER, &name, device) }.ok();
    let set = tie.and_then(|()| unsafe { WcsSetDefaultColorProfile(USER, device, CPT_ICC, CPST_NONE, 0, &name) }.ok());
    set.map_err(|e| {
        // The switch goes back to what it was.
        if !was && let Err(back) = set_per_user(t, false) {
            log::info!("color: couldn't put the per-user switch back: {back}");
        }
        failed("set a color profile", &e)
    })
}

/// Which association `untie` takes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The account's own, for the standard color mode.
    Sdr,
    /// The advanced color (HDR) one.
    Hdr,
    /// Both, whichever the screen has.
    Both,
}

/// Take a profile off the screen, as far as the account's own association goes. A profile that
/// isn't the account's own is set for every account, and only Windows can take it off.
pub fn untie(t: &Target, file: &str, which: Which) -> Result<(), String> {
    let own = if which == Which::Hdr { Vec::new() } else { enumerate(USER, t)? };
    let hdr = if which != Which::Sdr && t.hdr_capable { advanced(t).0 } else { Vec::new() };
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
/// `bytes` are what was read and checked; what Windows copies is compared with them afterwards, and
/// a copy that differs is taken out again. Returns the file's name in the folder.
pub fn add(t: &Target, bytes: &[u8], path: &Path) -> Result<String, String> {
    let file = path.file_name().and_then(|f| f.to_str()).ok_or("That isn't a color profile file")?;
    let folder = directory().ok_or("Windows didn't say where color profiles are kept")?;
    let there = folder.join(file);
    match read_capped(&there) {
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
            if read_capped(&there).ok().as_deref() != Some(bytes) {
                let _ = unsafe { UninstallColorProfileW(PCWSTR::null(), &HSTRING::from(file), true) };
                return Err("That file changed while it was added. Add it again".into());
            }
        }
    }
    let name = HSTRING::from(file);
    unsafe { WcsAssociateColorProfileWithDevice(USER, &name, PCWSTR(t.device.as_ptr())) }.ok().map_err(|e| {
        log::info!("color: {file} is installed but couldn't be tied to the screen: {}", e.message());
        failed("add a color profile", &e)
    })?;
    Ok(file.to_string())
}

const ASSOCIATIONS: PCWSTR = w!(r"Software\Microsoft\Windows NT\CurrentVersion\ICM\ProfileAssociations\Display");
const SYSTEM_ASSOCIATIONS: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM\ProfileAssociations\Display");

/// The names of a key's subkeys.
fn subkeys(key: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let r = unsafe { RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
        if r != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    names
}

/// The monitors, by `{class}\0003`, that Windows has `file` tied to in the registry, for this account
/// or for every account. It sees screens that are unplugged or off, which `targets` doesn't.
pub fn tied_in_registry(file: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (root, base) in [(HKEY_CURRENT_USER, ASSOCIATIONS), (HKEY_LOCAL_MACHINE, SYSTEM_ASSOCIATIONS)] {
        let mut display = HKEY::default();
        if unsafe { RegOpenKeyExW(root, base, None, KEY_READ, &mut display) } != ERROR_SUCCESS {
            continue;
        }
        for class in subkeys(display) {
            let mut class_key = HKEY::default();
            let path = HSTRING::from(class.as_str());
            if unsafe { RegOpenKeyExW(display, &path, None, KEY_READ, &mut class_key) } != ERROR_SUCCESS {
                continue;
            }
            // Monitors are numbered `0000`, `0001`; other keys are not monitors.
            for device in
                subkeys(class_key).into_iter().filter(|d| d.len() == 4 && d.bytes().all(|b| b.is_ascii_digit()))
            {
                let sub = HSTRING::from(device.as_str());
                let mut size = 0u32;
                let probe = unsafe {
                    RegGetValueW(class_key, &sub, w!("ICMProfile"), RRF_RT_REG_MULTI_SZ, None, None, Some(&mut size))
                };
                if probe != ERROR_SUCCESS || size == 0 || size > 1 << 20 {
                    continue;
                }
                let mut buf = vec![0u8; size as usize];
                let read = unsafe {
                    RegGetValueW(
                        class_key,
                        &sub,
                        w!("ICMProfile"),
                        RRF_RT_REG_MULTI_SZ,
                        None,
                        Some(buf.as_mut_ptr().cast()),
                        Some(&mut size),
                    )
                };
                if read == ERROR_SUCCESS && strings(&buf[..size as usize]).iter().any(|f| f.eq_ignore_ascii_case(file))
                {
                    found.push(format!(r"{class}\{device}"));
                }
            }
            let _ = unsafe { RegCloseKey(class_key) };
        }
        let _ = unsafe { RegCloseKey(display) };
    }
    found.sort_by_key(|f| f.to_lowercase());
    found.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    found
}

/// Whether a screen that isn't one of `targets` has the file tied to it.
pub fn used_elsewhere(targets: &[Target], file: &str) -> bool {
    let known: Vec<String> = targets.iter().map(Target::registry_id).collect();
    tied_in_registry(file).iter().any(|id| !known.iter().any(|k| k.eq_ignore_ascii_case(id)))
}

/// Take a profile out of Windows and delete its file.
pub fn uninstall(file: &str) -> Result<(), String> {
    installed(file)?;
    unsafe { UninstallColorProfileW(PCWSTR::null(), &HSTRING::from(file), true) }
        .ok()
        .map_err(|e| failed("remove a color profile", &e))
}
