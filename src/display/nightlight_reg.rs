//! The registry behind Night light: the two CloudStore `Data` values. Reading and writing only; what the
//! bytes mean is in `nightlight`.

use super::nightlight::{Key, Registry};
use std::time::Duration;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, w};

const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\";
const STATE: &str = r"default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
const SETTINGS: &str = r"default$windows.data.bluelightreduction.settings\windows.data.bluelightreduction.settings";

/// How long Windows has to apply a write, and to write it again, before it is read back.
const SETTLE: Duration = Duration::from_millis(400);

/// The current user's registry.
pub struct Real;

fn path(key: Key) -> HSTRING {
    let sub = match key {
        Key::State => STATE,
        Key::Settings => SETTINGS,
    };
    HSTRING::from(format!("{ROOT}{sub}"))
}

impl Registry for Real {
    fn read(&self, key: Key) -> Option<Vec<u8>> {
        let path = path(key);
        let mut size = 0u32;
        let found = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &path, w!("Data"), RRF_RT_REG_BINARY, None, None, Some(&mut size))
        };
        if found != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &path,
                w!("Data"),
                RRF_RT_REG_BINARY,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        buf.truncate(size as usize);
        (read == ERROR_SUCCESS).then_some(buf)
    }

    /// Opens the key, so one that isn't there stays absent.
    fn write(&self, key: Key, data: &[u8]) -> Result<(), String> {
        let mut open = HKEY::default();
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &path(key), None, KEY_SET_VALUE, &mut open) };
        opened.ok().map_err(|e| e.message())?;
        let set = unsafe { RegSetValueExW(open, w!("Data"), None, REG_BINARY, Some(data)) };
        let _ = unsafe { RegCloseKey(open) };
        set.ok().map_err(|e| e.message())
    }

    fn settle(&self) {
        std::thread::sleep(SETTLE);
    }
}
