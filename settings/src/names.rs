//! Real app names for the workspace list: the FileDescription in an exe's version info, read
//! once per exe off the UI thread. Until it is read, or when there is none, the name comes from
//! the exe's file name.

use crate::panel::Panel;
use gpui_kit::*;
use seam::workspace::Rule;
use std::collections::HashMap;
use std::sync::Mutex;

/// What was read for one exe. Loading and "has none" both fall back to the file name.
enum Slot {
    Loading,
    Read(Option<String>),
}

/// Descriptions by lower-case exe path, kept for the life of the panel.
static BY_EXE: Mutex<Option<HashMap<String, Slot>>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut HashMap<String, Slot>) -> T) -> T {
    let mut cache = BY_EXE.lock().unwrap_or_else(|e| e.into_inner());
    f(cache.get_or_insert_with(HashMap::new))
}

/// The exe's description when it has been read and has one.
pub fn description(exe: &str) -> Option<String> {
    with_cache(|cache| match cache.get(&exe.to_lowercase()) {
        Some(Slot::Read(description)) => description.clone(),
        _ => None,
    })
}

/// Starts reading the description of every exe in `rules` that hasn't been asked for yet.
pub fn request(rules: &[Rule], cx: &mut Context<Panel>) {
    for rule in rules.iter().filter(|r| !r.exe.is_empty()) {
        let key = rule.exe.to_lowercase();
        let new = with_cache(|cache| match cache.contains_key(&key) {
            true => false,
            false => cache.insert(key.clone(), Slot::Loading).is_none(),
        });
        if !new {
            continue;
        }
        let exe = rule.exe.clone();
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move { seam::winutil::file_description(&exe) }).await;
            with_cache(|cache| cache.insert(key, Slot::Read(read)));
            let _ = this.update(cx, |_, cx| {
                cx.notify();
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

/// The description when it says more than the file name does, else `fallback`: the name made
/// from the file name. A description that is the file name in other letters adds nothing.
pub fn pick(description: Option<String>, exe: &str, fallback: String) -> String {
    let stem = exe.rsplit('\\').next().unwrap_or(exe);
    let stem = stem.rsplit_once('.').map_or(stem, |(name, _)| name);
    match description.map(|d| d.trim().to_string()) {
        Some(d) if !d.is_empty() && !d.eq_ignore_ascii_case(stem) => d,
        _ => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::pick;

    const CHROME: &str = r"C:\Apps\imput\Helium\Application\chrome.exe";

    #[test]
    fn a_description_names_the_app() {
        assert_eq!(pick(Some("Helium".into()), CHROME, "Chrome".into()), "Helium");
        assert_eq!(pick(Some("  Helium ".into()), CHROME, "Chrome".into()), "Helium");
    }

    #[test]
    fn no_description_falls_back_to_the_file_name() {
        assert_eq!(pick(None, CHROME, "Chrome".into()), "Chrome");
        assert_eq!(pick(Some("  ".into()), CHROME, "Chrome".into()), "Chrome");
    }

    #[test]
    fn a_description_that_is_the_file_name_in_other_case_is_ignored() {
        assert_eq!(pick(Some("chrome".into()), CHROME, "Chrome".into()), "Chrome");
        assert_eq!(pick(Some("CHROME".into()), r"C:\x\Chrome.EXE", "Chrome".into()), "Chrome");
    }

    #[test]
    fn a_name_with_spaces_is_kept() {
        let exe = r"C:\Apps\WindowsTerminal.exe";
        assert_eq!(pick(Some("Windows Terminal".into()), exe, "Windows Terminal".into()), "Windows Terminal");
    }
}
