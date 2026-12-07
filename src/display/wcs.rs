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
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_NOT_FOUND, ERROR_PATH_NOT_FOUND,
    ERROR_SUCCESS, HANDLE, HLOCAL, LUID, LocalFree,
};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::Storage::FileSystem::{FILE_NAME_NORMALIZED, GetDriveTypeW, GetFinalPathNameByHandleW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_MULTI_SZ, REG_ROUTINE_FLAGS, REG_SZ,
    RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW,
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
    /// The screen is in advanced color now.
    advanced_on: bool,
}

impl Target {
    /// Where Windows keeps the screen's associations in the registry: `{class}\0003`.
    pub fn registry_id(&self) -> String {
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
            let device =
                (0..).map_while(|i| monitor(&gdi, i)).flatten().find(|(path, _)| path.eq_ignore_ascii_case(&id))?.1;
            let hdr = ccd::hdr_info(t.adapterId, t.id);
            let (hdr_capable, advanced_on) = (hdr.is_some(), hdr == Some(true));
            Some(Target { id, device, adapter: s.adapterId, source: s.id, hdr_capable, advanced_on })
        })
        .collect()
}

/// Monitor `i` of a GDI source: its interface path, which is Seam's id, and its device id, which the
/// color system takes. The two come from the same call with and without the interface flag. `None`
/// when there is no monitor `i`, and `Some(None)` for one to skip: the two calls didn't see the same
/// monitor, as when one was plugged in between them.
fn monitor(gdi: &[u16], i: u32) -> Option<Option<(String, Vec<u16>)>> {
    let ask = |flags| {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        unsafe { EnumDisplayDevicesW(PCWSTR(gdi.as_ptr()), i, &mut d, flags) }.as_bool().then_some(d)
    };
    let path = ask(EDD_GET_DEVICE_INTERFACE_NAME)?;
    let Some(device) = ask(0) else { return Some(None) };
    if path.DeviceString != device.DeviceString || path.StateFlags != device.StateFlags {
        return Some(None);
    }
    // Not active: still listed, and not the one asked for.
    let path = if path.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) { wstr(&path.DeviceID) } else { String::new() };
    let mut id = wstr(&device.DeviceID).encode_utf16().collect::<Vec<u16>>();
    id.push(0);
    Some(Some((path, id)))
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

/// Whether a path is on a drive in this PC, a fixed or a removable one: `C:\...`.
fn on_local_drive(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return false;
    }
    let kind = unsafe { GetDriveTypeW(&HSTRING::from(&path[..3])) };
    kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
}

/// Whether the path, or a folder on the way to it, is a symbolic link or a junction. They are looked
/// at one by one from the drive down, none of them followed, so a link to a network share is seen
/// before anything waits for the share.
fn behind_a_link(path: &Path) -> bool {
    let mut so_far = PathBuf::new();
    for part in path.components() {
        so_far.push(part);
        if std::fs::symlink_metadata(&so_far).is_ok_and(|m| m.file_type().is_symlink()) {
            return true;
        }
    }
    false
}

/// A profile file picked in the panel: on a local drive, a regular file, read once. A network path
/// or a device could block the worker for good, so what is opened is checked, not what was typed:
/// a link to one is followed to where it really is.
pub fn read_local(path: &Path) -> Result<Vec<u8>, String> {
    let elsewhere = || "Choose a file on a drive in this PC".to_string();
    if !path.to_str().is_some_and(on_local_drive) {
        return Err(elsewhere());
    }
    if behind_a_link(path) {
        return Err("Choose the file itself, not a link to it".into());
    }
    let mut file = std::fs::File::open(path).map_err(|_| "Seam couldn't read that file".to_string())?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("That isn't a color profile file".into());
    }
    let mut buf = [0u16; 1024];
    let len =
        unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, FILE_NAME_NORMALIZED) } as usize;
    let real = String::from_utf16_lossy(buf.get(..len).unwrap_or_default());
    if !on_local_drive(real.strip_prefix(r"\\?\").unwrap_or(&real)) {
        return Err(elsewhere());
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(icc::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Seam couldn't read that file".to_string())?;
    Ok(bytes)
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
    [ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND].iter().any(|code| e.code() == code.to_hresult())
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

/// The profiles the display API (`ColorProfile*`, by adapter and source) lists for the screen.
fn display_list(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> windows::core::Result<Vec<String>> {
    let (mut list, mut count) = (std::ptr::null_mut::<PWSTR>(), 0u32);
    unsafe { ColorProfileGetDisplayList(scope, t.adapter, t.source, &mut list, &mut count) }?;
    if list.is_null() {
        return Ok(Vec::new());
    }
    let names = (0..count as usize).filter_map(|i| unsafe { (*list.add(i)).to_string().ok() }).collect();
    // The names are inside what Windows allocated, which is the one block freed.
    unsafe { LocalFree(Some(HLOCAL(list.cast()))) };
    Ok(names)
}

/// The default the display API has for the screen, for a color mode.
fn display_default(
    scope: WCS_PROFILE_MANAGEMENT_SCOPE,
    t: &Target,
    mode: COLORPROFILESUBTYPE,
) -> windows::core::Result<Option<String>> {
    unsafe { ColorProfileGetDisplayDefault(scope, t.adapter, t.source, CPT_ICC, mode) }.map(taken)
}

/// The advanced color (HDR) profiles of the screen, and its default. A screen with none may answer
/// with an error, so a failure here is logged and counts as none.
fn advanced(t: &Target) -> (Vec<String>, Option<String>) {
    let names: Vec<String> = display_list(USER, t)
        .unwrap_or_else(|e| {
            log::info!("color: no HDR profile list for {}: {}", t.id, e.message());
            Vec::new()
        })
        .into_iter()
        .filter(|n| icc::is_profile_name(n))
        .collect();
    let default = display_default(USER, t, CPST_EXTENDED_DISPLAY_COLOR_MODE)
        .unwrap_or_else(|e| {
            log::info!("color: no HDR default for {}: {}", t.id, e.message());
            None
        })
        .filter(|n| icc::is_profile_name(n));
    (names, default)
}

/// Whether the screen uses the account's own profiles.
pub fn per_user(t: &Target) -> Result<bool, String> {
    let mut on = BOOL(0);
    unsafe { WcsGetUsePerUserProfiles(PCWSTR(t.device.as_ptr()), MONITOR, &mut on) }
        .ok()
        .map_err(|e| unread("setting for this screen", &e))?;
    Ok(on.as_bool())
}

/// The union of what several ways of asking say, the first first and no name twice. It fails only
/// when every way does: Windows says different things through different calls for the same screen.
fn union(sources: Vec<Result<Vec<String>, String>>) -> Result<Vec<String>, String> {
    if sources.iter().all(Result::is_err) {
        return sources.into_iter().next().unwrap_or(Ok(Vec::new()));
    }
    let mut out: Vec<String> = Vec::new();
    // A name is a bare profile file name whichever way it came, so it can't point outside the color folder.
    for name in sources.into_iter().flatten().flatten().filter(|n| icc::is_profile_name(n)) {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    Ok(out)
}

/// The profiles the screen has in a scope for the standard color mode. The registry holds the
/// account's list, which on some screens neither the color system nor the display API lists. The
/// display API's list follows the color mode, so it is left out while the screen is in advanced color.
fn sdr_list(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Result<Vec<String>, String> {
    let (root, base) =
        if scope == USER { (HKEY_CURRENT_USER, ASSOCIATIONS) } else { (HKEY_LOCAL_MACHINE, SYSTEM_ASSOCIATIONS) };
    let shown = match display_list(scope, t) {
        _ if t.advanced_on => Ok(Vec::new()),
        Err(e) if nothing(&e) => Ok(Vec::new()),
        other => other.map_err(|e| unread("list of profiles", &e)),
    };
    // While the screen doesn't use the account's profiles, the calls answer the system list for it.
    if scope == USER && !per_user(t)? {
        return registry_list(root, base, t);
    }
    union(vec![registry_list(root, base, t), shown, enumerate(scope, t)])
}

/// The screen's default in a scope for the standard color mode: the display API's, else the color system's.
fn sdr_default(scope: WCS_PROFILE_MANAGEMENT_SCOPE, t: &Target) -> Result<Option<String>, String> {
    match display_default(scope, t, CPST_STANDARD_DISPLAY_COLOR_MODE) {
        Ok(Some(name)) => return Ok(Some(name)),
        Ok(None) => {}
        Err(e) if nothing(&e) => {}
        Err(e) => log::info!("color: the display API has no default for {}: {}", t.id, e.message()),
    }
    if let Some(name) = default_of(scope, t)? {
        return Ok(Some(name));
    }
    // The list Windows keeps has its default last.
    let (root, base) =
        if scope == USER { (HKEY_CURRENT_USER, ASSOCIATIONS) } else { (HKEY_LOCAL_MACHINE, SYSTEM_ASSOCIATIONS) };
    Ok(registry_list(root, base, t)?.pop())
}

/// What Windows has for the screen.
pub fn read(t: &Target) -> Result<Raw, String> {
    let (hdr, hdr_default) = if t.hdr_capable { advanced(t) } else { (Vec::new(), None) };
    Ok(Raw {
        per_user: per_user(t)?,
        user: sdr_list(USER, t)?,
        system: sdr_list(SYSTEM, t)?,
        user_default: sdr_default(USER, t)?,
        system_default: sdr_default(SYSTEM, t)?,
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

/// Whether the account's list for the screen has the file now.
fn listed(t: &Target, file: &str) -> Result<bool, String> {
    Ok(sdr_list(USER, t)?.iter().any(|f| f.eq_ignore_ascii_case(file)))
}

/// Whether the file is the account's default for the screen now.
fn is_default(t: &Target, file: &str) -> Result<bool, String> {
    Ok(sdr_default(USER, t)?.is_some_and(|f| f.eq_ignore_ascii_case(file)))
}

/// Tie an installed profile to the screen for the account, through the display API, which is what
/// Windows' Settings uses, and else the color system. The screen is read again after: a call that
/// said it worked and changed nothing goes to the other one. `hdr` ties it for advanced color.
pub fn tie(t: &Target, file: &str, hdr: bool) -> Result<(), String> {
    let name = HSTRING::from(file);
    let shown = unsafe { ColorProfileAddDisplayAssociation(USER, &name, t.adapter, t.source, false, hdr) };
    if hdr {
        return shown.map_err(|e| failed("set a color profile", &e));
    }
    match shown {
        Ok(()) if listed(t, file)? => return Ok(()),
        Ok(()) => log::info!("color: the display API said it tied {file} to {} and the screen doesn't list it", t.id),
        Err(e) => log::info!("color: the display API wouldn't tie {file} to {}: {}", t.id, e.message()),
    }
    unsafe { WcsAssociateColorProfileWithDevice(USER, &name, PCWSTR(t.device.as_ptr())) }
        .ok()
        .map_err(|e| failed("set a color profile", &e))?;
    if listed(t, file)? { Ok(()) } else { Err("Windows didn't keep that color profile for the screen".into()) }
}

/// Make an installed profile the screen's default. `hdr` sets the HDR profile.
pub fn make_default(t: &Target, file: &str, hdr: bool) -> Result<(), String> {
    installed(file)?;
    let name = HSTRING::from(file);
    if hdr {
        if !t.hdr_capable {
            return Err("That screen has no HDR color profile".into());
        }
        return tie(t, file, true).and_then(|()| {
            let mode = CPST_EXTENDED_DISPLAY_COLOR_MODE;
            unsafe { ColorProfileSetDisplayDefaultAssociation(USER, &name, CPT_ICC, mode, t.adapter, t.source) }
                .map_err(|e| failed("set a color profile", &e))?;
            match display_default(USER, t, mode) {
                Ok(Some(now)) if now.eq_ignore_ascii_case(file) => Ok(()),
                _ => Err("Windows didn't keep that HDR color profile for the screen".into()),
            }
        });
    }
    // A default of the account's own only counts while the screen uses the account's profiles.
    let was = per_user(t)?;
    if !was {
        set_per_user(t, true)?;
    }
    let set = tie(t, file, false).and_then(|()| {
        let mode = CPST_STANDARD_DISPLAY_COLOR_MODE;
        let shown =
            unsafe { ColorProfileSetDisplayDefaultAssociation(USER, &name, CPT_ICC, mode, t.adapter, t.source) };
        match shown {
            Ok(()) if is_default(t, file)? => return Ok(()),
            Ok(()) => log::info!("color: the display API said it set {file} as the default of {} and it isn't", t.id),
            Err(e) => {
                log::info!("color: the display API wouldn't set {file} as the default of {}: {}", t.id, e.message())
            }
        }
        let device = PCWSTR(t.device.as_ptr());
        unsafe { WcsSetDefaultColorProfile(USER, device, CPT_ICC, CPST_NONE, 0, &name) }
            .ok()
            .map_err(|e| failed("set a color profile", &e))?;
        if is_default(t, file)? { Ok(()) } else { Err("Windows didn't keep that color profile as the default".into()) }
    });
    set.inspect_err(|_| {
        // The switch goes back to what it was.
        if !was && let Err(back) = set_per_user(t, false) {
            log::info!("color: couldn't put the per-user switch back: {back}");
        }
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
/// isn't the account's own is set for every account, and only Windows can take it off. The screen is
/// read again after: a call that said it worked and changed nothing goes to the other one, and a half
/// that is done is put back when the other half fails.
pub fn untie(t: &Target, file: &str, which: Which) -> Result<(), String> {
    let own = if which == Which::Hdr { Vec::new() } else { sdr_list(USER, t)? };
    let hdr = if which != Which::Sdr && t.hdr_capable { advanced(t).0 } else { Vec::new() };
    let has = |list: &[String]| list.iter().any(|f| f.eq_ignore_ascii_case(file));
    if !has(&own) && !has(&hdr) {
        return Err("That profile is set for every account, and only Windows can take it off".into());
    }
    let name = HSTRING::from(file);
    let what = "take a color profile off a screen";
    let put_back = |why: String| {
        if has(&own)
            && let Err(back) = tie(t, file, false)
        {
            log::info!("color: couldn't put {file} back on {}: {back}", t.id);
        }
        why
    };
    if has(&own) {
        let shown = unsafe { ColorProfileRemoveDisplayAssociation(USER, &name, t.adapter, t.source, false) };
        if let Err(e) = &shown {
            log::info!("color: the display API wouldn't take {file} off {}: {}", t.id, e.message());
        }
        if shown.is_err() || listed(t, file)? {
            if shown.is_ok() {
                log::info!("color: the display API said it took {file} off {} and the screen still lists it", t.id);
            }
            unsafe { WcsDisassociateColorProfileFromDevice(USER, &name, PCWSTR(t.device.as_ptr())) }
                .ok()
                .map_err(|e| failed(what, &e))?;
            if listed(t, file)? {
                return Err("Windows didn't take that color profile off the screen".into());
            }
        }
    }
    if has(&hdr) {
        unsafe { ColorProfileRemoveDisplayAssociation(USER, &name, t.adapter, t.source, true) }
            .map_err(|e| put_back(failed(what, &e)))?;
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
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let from = HSTRING::from(path.as_os_str());
            unsafe { InstallColorProfileW(PCWSTR::null(), &from) }
                .ok()
                .map_err(|e| failed("add a color profile", &e))?;
            // A copy that can't be read at once may only be held by a scanner: look again before judging.
            let copied = read_capped(&there).or_else(|_| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                read_capped(&there)
            });
            if copied.ok().as_deref() != Some(bytes) {
                // The file wasn't there before, so the copy is Seam's own.
                let _ = unsafe { UninstallColorProfileW(PCWSTR::null(), &HSTRING::from(file), true) };
                return Err("That file changed while it was added. Add it again".into());
            }
        }
        Err(_) => return Err("Windows has a color profile with that name that Seam can't read".into()),
    }
    tie(t, file, false).inspect_err(|why| log::info!("color: {file} is installed but not tied to {}: {why}", t.id))?;
    Ok(file.to_string())
}

const ASSOCIATIONS: PCWSTR = w!(r"Software\Microsoft\Windows NT\CurrentVersion\ICM\ProfileAssociations\Display");
const SYSTEM_ASSOCIATIONS: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM\ProfileAssociations\Display");

/// The names of a key's subkeys.
fn subkeys(key: HKEY) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let r = unsafe { RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
        if r == ERROR_NO_MORE_ITEMS {
            break;
        }
        if r != ERROR_SUCCESS {
            return Err("Windows didn't let Seam read where it keeps color profiles".into());
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    Ok(names)
}

/// A registry value as text: a string or a multi-string. `Ok(None)` when it isn't there.
fn registry_strings(
    key: HKEY,
    sub: &HSTRING,
    name: PCWSTR,
    kind: REG_ROUTINE_FLAGS,
) -> Result<Option<Vec<String>>, String> {
    let mut size = 0u32;
    let probe = unsafe { RegGetValueW(key, sub, name, kind, None, None, Some(&mut size)) };
    if probe == ERROR_FILE_NOT_FOUND || probe == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if probe != ERROR_SUCCESS || size > 1 << 20 {
        return Err("Windows didn't let Seam read where it keeps color profiles".into());
    }
    let mut buf = vec![0u8; size as usize];
    let read = unsafe { RegGetValueW(key, sub, name, kind, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
    if read != ERROR_SUCCESS {
        return Err("Windows didn't let Seam read where it keeps color profiles".into());
    }
    Ok(Some(strings(&buf[..size as usize])))
}

/// What Windows keeps in the registry for a screen's profiles, in a scope: its `ICMProfile` list, the
/// default last. The display API leaves the standard list out while a screen is in advanced color.
fn registry_list(root: HKEY, base: PCWSTR, t: &Target) -> Result<Vec<String>, String> {
    let mut display = HKEY::default();
    let opened = unsafe { RegOpenKeyExW(root, base, None, KEY_READ, &mut display) };
    if opened == ERROR_FILE_NOT_FOUND {
        return Ok(Vec::new());
    }
    if opened != ERROR_SUCCESS {
        return Err("Windows didn't let Seam read where it keeps color profiles".into());
    }
    let list = registry_strings(display, &HSTRING::from(t.registry_id()), w!("ICMProfile"), RRF_RT_REG_MULTI_SZ);
    let _ = unsafe { RegCloseKey(display) };
    // Only names a profile can have: a value with a folder in it would reach outside the color folder.
    list.map(|names| names.unwrap_or_default().into_iter().filter(|f| icc::is_profile_name(f)).collect())
}

/// Whether any string value under a key, or under its subkeys, names `file`.
fn names_file(key: HKEY, file: &str, depth: u32) -> Result<bool, String> {
    let unreadable = || "Windows didn't let Seam read where it keeps color profiles".to_string();
    for i in 0.. {
        let mut name = [0u16; 256];
        let (mut len, mut kind) = (name.len() as u32, 0u32);
        let r = unsafe {
            RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, Some(&mut kind), None, None)
        };
        if r == ERROR_NO_MORE_ITEMS {
            break;
        }
        if r != ERROR_SUCCESS {
            return Err(unreadable());
        }
        let wanted = [REG_SZ.0, REG_MULTI_SZ.0].contains(&kind);
        let flags = if kind == REG_SZ.0 { RRF_RT_REG_SZ } else { RRF_RT_REG_MULTI_SZ };
        if wanted {
            let value = HSTRING::from(String::from_utf16_lossy(&name[..len as usize]));
            let found = registry_strings(key, &HSTRING::new(), PCWSTR(value.as_ptr()), flags)?;
            if found.is_some_and(|list| list.iter().any(|f| f.eq_ignore_ascii_case(file))) {
                return Ok(true);
            }
        }
    }
    if depth == 0 {
        return Ok(false);
    }
    for sub in subkeys(key)? {
        let mut inner = HKEY::default();
        if unsafe { RegOpenKeyExW(key, &HSTRING::from(sub), None, KEY_READ, &mut inner) } != ERROR_SUCCESS {
            return Err(unreadable());
        }
        let found = names_file(inner, file, depth - 1);
        let _ = unsafe { RegCloseKey(inner) };
        if found? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A monitor, by `{class}\0003`, that has a file tied to it, and whether that is for every account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub system: bool,
}

/// The monitors, by `{class}\0003`, that Windows has `file` tied to in the registry, for this account
/// or for every account, in any value, so the HDR ones too. It sees screens that
/// are unplugged or off, which `targets` doesn't. A key it can't read is an error, not "not tied".
pub fn tied_in_registry(file: &str) -> Result<Vec<Hit>, String> {
    let mut found = Vec::new();
    for (root, base) in [(HKEY_CURRENT_USER, ASSOCIATIONS), (HKEY_LOCAL_MACHINE, SYSTEM_ASSOCIATIONS)] {
        let mut display = HKEY::default();
        match unsafe { RegOpenKeyExW(root, base, None, KEY_READ, &mut display) } {
            ERROR_FILE_NOT_FOUND => continue,
            ERROR_SUCCESS => {}
            _ => return Err("Windows didn't let Seam read where it keeps color profiles".into()),
        }
        let scanned = (|| -> Result<(), String> {
            for class in subkeys(display)? {
                let mut class_key = HKEY::default();
                if unsafe { RegOpenKeyExW(display, &HSTRING::from(class.as_str()), None, KEY_READ, &mut class_key) }
                    != ERROR_SUCCESS
                {
                    return Err("Windows didn't let Seam read where it keeps color profiles".into());
                }
                let devices = subkeys(class_key).and_then(|devices| {
                    // Monitors are numbered `0000`, `0001`; other keys are not monitors.
                    let monitors =
                        devices.into_iter().filter(|d| d.len() == 4 && d.bytes().all(|b| b.is_ascii_digit()));
                    let mut tied = Vec::new();
                    for device in monitors {
                        let mut key = HKEY::default();
                        if unsafe {
                            RegOpenKeyExW(class_key, &HSTRING::from(device.as_str()), None, KEY_READ, &mut key)
                        } != ERROR_SUCCESS
                        {
                            return Err("Windows didn't let Seam read where it keeps color profiles".into());
                        }
                        let named = names_file(key, file, 2);
                        let _ = unsafe { RegCloseKey(key) };
                        if named? {
                            tied.push(Hit { id: format!(r"{class}\{device}"), system: root == HKEY_LOCAL_MACHINE });
                        }
                    }
                    Ok(tied)
                });
                let _ = unsafe { RegCloseKey(class_key) };
                found.extend(devices?);
            }
            Ok(())
        })();
        let _ = unsafe { RegCloseKey(display) };
        scanned?;
    }
    Ok(found)
}

/// Take a profile out of Windows and delete its file.
pub fn uninstall(file: &str) -> Result<(), String> {
    installed(file)?;
    unsafe { UninstallColorProfileW(PCWSTR::null(), &HSTRING::from(file), true) }
        .ok()
        .map_err(|e| failed("remove a color profile", &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_several_calls_say_is_joined_and_fails_only_when_all_fail() {
        let list = |names: &[&str]| Ok(names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        let joined = union(vec![list(&["a.icm", "B.icm"]), Err("x".into()), list(&["b.icm", "c.icm"])]);
        assert_eq!(joined, list(&["a.icm", "B.icm", "c.icm"]));
        assert_eq!(union(vec![Err("first".into()), Err("second".into())]), Err("first".into()));
        assert_eq!(union(Vec::new()), Ok(Vec::new()));
    }

    #[test]
    fn only_a_drive_letter_path_is_local() {
        assert!(on_local_drive(r"C:\Users\me\cal.icm"));
        for path in [r"\\host\share\cal.icm", r"\\.\pipe\cal.icc", r"\\?\C:\cal.icc", r"C:cal.icc", "cal.icc", ""] {
            assert!(!on_local_drive(path), "{path}");
        }
    }

    /// Reads, never writes: what each way of asking says every active screen has.
    /// `cargo test -p seam -q live_color_list -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this PC's screens and color settings"]
    fn live_color_list() {
        fn say<T: std::fmt::Debug, E: std::fmt::Display>(what: &str, r: Result<T, E>) {
            match r {
                Ok(v) => println!("  {what}: {v:?}"),
                Err(e) => println!("  {what}: error {e}"),
            }
        }
        let win = |e: windows::core::Error| format!("{:#x} {}", e.code().0, e.message());
        for t in targets() {
            println!("{} (hdr capable {}) device {}", t.id, t.hdr_capable, String::from_utf16_lossy(&t.device));
            println!("  registry id {}", t.registry_id());
            for (scope, name) in [(USER, "user"), (SYSTEM, "system")] {
                say(&format!("WCS list {name}"), enumerate(scope, &t));
                say(&format!("ColorProfile list {name}"), display_list(scope, &t).map_err(win));
                for (mode, label) in [
                    (CPST_NONE, "none"),
                    (CPST_STANDARD_DISPLAY_COLOR_MODE, "standard"),
                    (CPST_EXTENDED_DISPLAY_COLOR_MODE, "extended"),
                ] {
                    say(&format!("ColorProfile default {name} {label}"), display_default(scope, &t, mode).map_err(win));
                }
                say(&format!("WCS default {name}"), default_of(scope, &t));
            }
            println!("  per user {:?}, advanced color on {}", per_user(&t), t.advanced_on);
            say("registry user", registry_list(HKEY_CURRENT_USER, ASSOCIATIONS, &t));
            say("registry system", registry_list(HKEY_LOCAL_MACHINE, SYSTEM_ASSOCIATIONS, &t));
            say("engine read", read(&t));
        }
    }
}
