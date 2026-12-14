//! Windows' "Hide pointer while typing" setting, under Mouse settings, Additional
//! mouse settings, Pointer Options. Windows holds the value, so Seam keeps no copy
//! of its own: it reads the setting each time and writes it both ways.

use std::ffi::c_void;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

/// On or off, or `None` if Windows wouldn't say.
pub fn read() -> Option<bool> {
    let mut value = BOOL(0);
    let got = unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSEVANISH,
            0,
            Some((&mut value as *mut BOOL).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    interpret(got.is_ok(), value.0)
}

/// What a read means: the value if Windows answered, else nothing.
fn interpret(answered: bool, value: i32) -> Option<bool> {
    answered.then_some(value != 0)
}

/// Set the setting, saved to the user's profile and applied at once, then read it again.
/// Windows is told to broadcast the change by `announce`, which runs off the tray's thread.
pub fn set(on: bool) -> Result<(), String> {
    let wrote = unsafe {
        SystemParametersInfoW(SPI_SETMOUSEVANISH, 0, Some(usize::from(on) as *mut c_void), SPIF_UPDATEINIFILE)
    };
    if let Err(e) = wrote {
        return Err(format!("Windows didn't save the setting ({e})"));
    }
    // Something may have put it back, so read it again.
    if read() == Some(on) {
        Ok(())
    } else {
        Err(format!("Windows didn't keep Hide pointer while typing {}", if on { "on" } else { "off" }))
    }
}

/// Tell other apps the setting changed, as the Mouse settings do. The broadcast can
/// wait on other apps' windows, so this runs off the tray's thread.
pub fn announce() {
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(SPI_SETMOUSEVANISH.0 as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            1000,
            Some(&mut result),
        )
    };
    crate::log::info!("hide pointer while typing: WM_SETTINGCHANGE sent {}", sent.0 != 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_means_the_value_only_if_windows_answered() {
        assert_eq!(interpret(true, 1), Some(true));
        assert_eq!(interpret(true, 0), Some(false));
        assert_eq!(interpret(false, 1), None);
        assert_eq!(interpret(false, 0), None);
    }
}
