//! The programs Windows starts at sign-in for this user: the Run keys and the Startup folders,
//! minus what Task Manager's Startup tab turned off. Only the programs' file names are kept,
//! because that is all a switch needs to know that an app is about to start by itself.

use std::collections::HashSet;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegEnumValueW,
    RegOpenKeyExW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonStartup, FOLDERID_Startup, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, Interface, PCWSTR, PWSTR};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Programs that start another one: their name says nothing about which app runs.
const HOSTS: [&str; 11] = [
    "rundll32.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wscript.exe",
    "cscript.exe",
    "explorer.exe",
    "conhost.exe",
    "mshta.exe",
    "msiexec.exe",
    "start.exe",
];

/// The file names (lower case) of the programs Windows starts at sign-in, read now.
pub fn read() -> HashSet<String> {
    let mut names = HashSet::new();
    // Each Run key has its StartupApproved twin: `Run`, or `Run32` for the 32-bit view.
    let keys =
        [(HKEY_CURRENT_USER, RUN, "Run"), (HKEY_LOCAL_MACHINE, RUN, "Run"), (HKEY_LOCAL_MACHINE, RUN_32, "Run32")];
    for (root, path, twin) in keys {
        let off = disabled(twin);
        for (name, kind, data) in values(root, path) {
            if (kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0) && !off.contains(&name.to_lowercase()) {
                names.extend(exe_names(&text(&data)));
            }
        }
    }
    let off = disabled("StartupFolder");
    for folder in [&FOLDERID_Startup, &FOLDERID_CommonStartup] {
        let Some(dir) = known_folder(folder) else { continue };
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if file.ends_with(".lnk") && !off.contains(&file) {
                names.extend(link_command(&entry.path()).iter().flat_map(|c| exe_names(c)));
            }
        }
    }
    names
}

/// Every `.exe` file name in a command line, lower case: `"C:\x\Update.exe" --processStart
/// Discord.exe` holds `update.exe` and `discord.exe`. Programs that only start another, like
/// `rundll32.exe` or `cmd.exe`, are left out. A path inside quotes may hold spaces;
/// outside them a name ends at the first one. Variables like `%LOCALAPPDATA%` stay as they are.
pub fn exe_names(command: &str) -> Vec<String> {
    // ASCII lower case keeps every byte offset of `command`.
    let lower = command.to_ascii_lowercase();
    let mut found = Vec::new();
    for (at, _) in lower.match_indices(".exe") {
        let end = at + 4;
        let ends_here = command[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || "_.-".contains(c)));
        if !ends_here {
            continue;
        }
        let before = &command[..at];
        let quoted = before.matches('"').count() % 2 == 1;
        let start = before
            .rfind(|c: char| matches!(c, '\\' | '/' | '"') || (!quoted && (c.is_whitespace() || c == '=')))
            .map_or(0, |i| i + 1);
        let name = command[start..end].to_lowercase();
        if start < at && !HOSTS.contains(&name.as_str()) {
            found.push(name);
        }
    }
    found
}

/// Whether a `StartupApproved` value leaves the entry on. Its first byte is a flag: even (02, 06)
/// is on and odd (03, 07) is off, which Task Manager's Startup tab sets. The rest is the time it
/// was turned off. A value with no data turns nothing off.
pub fn approved(data: &[u8]) -> bool {
    data.first().is_none_or(|flag| flag % 2 == 0)
}

/// The names (lower case) a `StartupApproved\<twin>` key turns off, for the user and for everyone.
fn disabled(twin: &str) -> HashSet<String> {
    let path = format!(r"{APPROVED}\{twin}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .flat_map(|root| values(root, &path))
        .filter(|(_, _, data)| !approved(data))
        .map(|(name, _, _)| name.to_lowercase())
        .collect()
}

/// A registry string: UTF-16 up to the first nul.
fn text(data: &[u8]) -> String {
    let wide: Vec<u16> =
        data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&wide)
}

/// Every value of a key: its name, type and data. A key that isn't there has none.
fn values(root: HKEY, path: &str) -> Vec<(String, u32, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(wide.as_ptr()), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut list = Vec::new();
    // A value name is at most 16383 characters.
    let (mut name, mut data) = (vec![0u16; 16384], vec![0u8; 32 * 1024]);
    for index in 0.. {
        let (mut name_len, mut data_len, mut kind) = (name.len() as u32, data.len() as u32, 0u32);
        let read = unsafe {
            RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if read == ERROR_NO_MORE_ITEMS {
            break;
        }
        // A value too big for the buffer is no command line worth reading.
        if read == ERROR_MORE_DATA {
            continue;
        }
        if read != ERROR_SUCCESS {
            break;
        }
        let value = String::from_utf16_lossy(&name[..name_len as usize]);
        list.push((value, kind, data[..data_len as usize].to_vec()));
    }
    unsafe {
        let _ = RegCloseKey(key);
    }
    list
}

fn known_folder(id: &GUID) -> Option<std::path::PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        folder.map(Into::into)
    }
}

/// What a shortcut starts, as a command line: its target and arguments. Needs COM on this thread.
fn link_command(file: &std::path::Path) -> Option<String> {
    let wide: Vec<u16> = file.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let (mut target, mut args) = ([0u16; 1024], [0u16; 2048]);
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
        link.GetArguments(&mut args).ok()?;
        let nul = |buf: &[u16]| buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let (target, args) = (&target[..nul(&target)], &args[..nul(&args)]);
        Some(format!("\"{}\" {}", String::from_utf16_lossy(target), String::from_utf16_lossy(args)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_path_gives_its_file_name() {
        assert_eq!(exe_names(r#""C:\Program Files\Elgato\StreamDeck\StreamDeck.exe" --runinbk"#), ["streamdeck.exe"]);
    }

    #[test]
    fn an_unquoted_path_gives_its_file_name() {
        assert_eq!(exe_names(r"C:\Tools\Wave.EXE -minimized"), ["wave.exe"]);
    }

    #[test]
    fn an_argument_naming_a_program_is_one_too() {
        let command = r#""C:\Users\me\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#;
        assert_eq!(exe_names(command), ["update.exe", "discord.exe"]);
    }

    #[test]
    fn spaces_inside_quotes_stay_in_the_name() {
        assert_eq!(exe_names(r#""C:\Apps\My App.exe""#), ["my app.exe"]);
        assert_eq!(exe_names(r#""My App.exe" /s"#), ["my app.exe"]);
    }

    #[test]
    fn variables_are_left_as_they_are() {
        assert_eq!(exe_names(r"%LOCALAPPDATA%\Foo\foo.exe --x"), ["foo.exe"]);
        assert_eq!(exe_names("--path=%APPDATA%\\bar.exe"), ["bar.exe"]);
    }

    #[test]
    fn longer_extensions_and_empty_names_give_nothing() {
        assert!(exe_names(r"C:\x\app.exe.config").is_empty());
        assert!(exe_names(r"C:\x\.exe").is_empty());
        assert!(exe_names("cmd /c start").is_empty());
        assert!(exe_names("").is_empty());
    }

    #[test]
    fn a_host_program_adds_nothing() {
        assert!(exe_names(r"C:\Windows\System32\rundll32.exe shell32.dll,Control_RunDLL").is_empty());
        assert_eq!(exe_names(r#"cmd.exe /c "C:\Tools\Tray.exe""#), ["tray.exe"]);
        assert_eq!(exe_names(r"powershell.exe -File x.ps1 Wave.exe"), ["wave.exe"]);
    }

    #[test]
    fn an_odd_first_byte_turns_the_entry_off() {
        assert!(approved(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(approved(&[0x06, 0, 0, 0]));
        assert!(!approved(&[0x03, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]));
        assert!(!approved(&[0x07]));
        assert!(approved(&[]));
    }
}
