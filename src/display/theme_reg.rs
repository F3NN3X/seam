//! The registry behind Windows' light and dark mode: the two per-user values of Settings > Personalization >
//! Colors, and the broadcast Windows' own switch sends. What a change means is in `theme`.

use super::theme::{Part, Store};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

/// How long a window that doesn't answer the broadcast holds it up.
const BROADCAST_WAIT: Duration = Duration::from_millis(200);

/// The current user's registry.
pub struct Real;

fn name(part: Part) -> PCWSTR {
    match part {
        Part::Apps => w!("AppsUseLightTheme"),
        Part::System => w!("SystemUsesLightTheme"),
    }
}

impl Store for Real {
    fn light(&self, part: Part) -> Option<bool> {
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                name(part),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut value as *mut u32).cast()),
                Some(&mut size),
            )
        };
        (read == ERROR_SUCCESS).then_some(value != 0)
    }

    fn set_light(&self, part: Part, light: bool) -> Result<(), String> {
        let mut open = HKEY::default();
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, KEY, None, KEY_SET_VALUE, &mut open) };
        opened.ok().map_err(|e| e.message())?;
        let data = u32::from(light).to_le_bytes();
        let set = unsafe { RegSetValueExW(open, name(part), None, REG_DWORD, Some(&data)) };
        let _ = unsafe { RegCloseKey(open) };
        set.ok().map_err(|e| e.message())
    }

    /// Windows' own switch broadcasts `ImmersiveColorSet`, which the shell and running apps restyle on.
    fn announce(&self) {
        let what = HSTRING::from("ImmersiveColorSet");
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(what.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                BROADCAST_WAIT.as_millis() as u32,
                None,
            );
        }
    }
}
