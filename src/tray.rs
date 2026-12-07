//! How the settings panel and the tray app find each other.

use crate::process;
use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

pub const CLASS: PCWSTR = w!("SeamTray");
pub const WM_APP_LINEUP: u32 = WM_APP + 3;
/// Wakes the main thread to drain the API command queue.
pub const WM_APP_API: u32 = WM_APP + 5;
/// Seam pinned, unpinned or placed a window, so the last session is worth saving again.
pub const WM_APP_WINDOWS_CHANGED: u32 = WM_APP + 23;
pub const PANEL_TITLE: &str = "Seam";

/// One panel at a time. Returns true after raising a panel that's already open.
pub fn raise_open_panel() -> bool {
    unsafe {
        // The mutex stays held until this process exits.
        let _ = CreateMutexW(None, true, w!("Local\\Seam.Settings"));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        if let Ok(panel) = FindWindowW(None, w!("Seam")) {
            let _ = ShowWindow(panel, SW_RESTORE);
            let _ = SetForegroundWindow(panel);
        }
        true
    }
}

/// What `panel_visible` is looking for.
struct Looking {
    /// `seam-settings.exe` from the folder this one runs from, lower case.
    image: String,
    found: bool,
}

unsafe extern "system" fn is_panel(window: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let looking = &mut *(data.0 as *mut Looking);
        let mut title = [0u16; 8];
        let len = GetWindowTextW(window, &mut title).max(0) as usize;
        if String::from_utf16_lossy(&title[..len]) != PANEL_TITLE || !IsWindowVisible(window).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        // A folder called "seam" in Explorer has the same title, so the window's program has to be Seam's.
        let ours = process::image_path(pid).is_some_and(|p| p.to_string_lossy().to_lowercase() == looking.image);
        if ours && !IsIconic(window).as_bool() {
            looking.found = true;
            return BOOL(0);
        }
        BOOL(1)
    }
}

/// Whether the Seam window is on screen: not minimized or hidden, and one of Seam's own, not another
/// program's window of the same title.
pub fn panel_visible() -> bool {
    let dir: Option<PathBuf> = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.to_path_buf()));
    let Some(dir) = dir else { return false };
    let image = dir.join("seam-settings.exe").to_string_lossy().to_lowercase();
    let mut looking = Looking { image, found: false };
    unsafe {
        let _ = EnumWindows(Some(is_panel), LPARAM(&mut looking as *mut Looking as isize));
    }
    looking.found
}

/// Whether the Seam window can be left to say it: it is connected, and someone can see it.
pub fn panel_shows(connected: bool, visible: bool) -> bool {
    connected && visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connected_window_that_cant_be_seen_leaves_it_to_the_tray() {
        assert!(panel_shows(true, true));
        assert!(!panel_shows(true, false));
        assert!(!panel_shows(false, true));
        assert!(!panel_shows(false, false));
    }
}
