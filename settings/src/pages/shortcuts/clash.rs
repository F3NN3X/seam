//! Keys that something already holds, and keys Seam can suggest for the shortcuts with none.

use super::catalog::Item;
use seam::hotkey::{self, Combo};

/// Keys Windows keeps for itself, and what for. A shortcut Seam can register may still never
/// reach it, so the page refuses these.
const RESERVED: &[(&str, &str)] = &[
    ("Ctrl+Alt+Delete", "the security screen"),
    ("Ctrl+Alt+Tab", "switching windows"),
    ("Alt+Tab", "switching windows"),
    ("Alt+F4", "closing a window"),
    ("Alt+Space", "the window menu"),
    ("Win+Tab", "Task View"),
    ("Win+Space", "switching the input language"),
    ("Win+Left", "snapping windows"),
    ("Win+Right", "snapping windows"),
    ("Win+Up", "snapping windows"),
    ("Win+Down", "snapping windows"),
    ("Win+Home", "minimising all but the active window"),
    ("Win+Shift+Left", "moving a window to another screen"),
    ("Win+Shift+Right", "moving a window to another screen"),
    ("Win+Ctrl+Left", "switching desktops"),
    ("Win+Ctrl+Right", "switching desktops"),
    ("Win+Ctrl+D", "a new desktop"),
    ("Win+Ctrl+F4", "closing a desktop"),
    ("Win+Shift+S", "Snipping Tool"),
    ("Win+Ctrl+Shift+B", "resetting the graphics driver"),
    ("Win+A", "quick settings"),
    ("Win+B", "the notification area"),
    ("Win+C", "Copilot"),
    ("Win+D", "showing the desktop"),
    ("Win+E", "File Explorer"),
    ("Win+F", "Feedback Hub"),
    ("Win+G", "Game Bar"),
    ("Win+H", "voice typing"),
    ("Win+I", "Settings"),
    ("Win+K", "casting"),
    ("Win+L", "locking the PC"),
    ("Win+M", "minimising all windows"),
    ("Win+N", "notifications"),
    ("Win+O", "locking the screen's orientation"),
    ("Win+P", "projecting to a screen"),
    ("Win+Q", "search"),
    ("Win+R", "Run"),
    ("Win+S", "search"),
    ("Win+T", "the taskbar"),
    ("Win+U", "accessibility settings"),
    ("Win+V", "Clipboard history"),
    ("Win+W", "widgets"),
    ("Win+X", "the Start button menu"),
    ("Win+Z", "snap layouts"),
];

/// What Windows keeps `combo` for, with the keys as they read in a sentence.
fn reserved(combo: Combo) -> Option<(String, &'static str)> {
    RESERVED.iter().find(|(keys, _)| hotkey::parse(keys) == Some(combo)).map(|(keys, what)| {
        let words = keys.split('+').map(|key| match key {
            "Left" => "←",
            "Right" => "→",
            "Up" => "↑",
            "Down" => "↓",
            other => other,
        });
        (words.collect::<Vec<_>>().join(" "), *what)
    })
}

/// Whether a shortcut registers its keys with Shift added too, to go the other way.
fn shifted(action: &str) -> bool {
    matches!(action, "rotate" | "rotate_screens")
}

/// What `combo` clashes with when it's given to `action`, as the line to show under the row.
pub fn conflict(combo: &str, action: &str, items: &[Item]) -> Option<String> {
    let pressed = hotkey::parse(combo)?;
    if let Some((keys, what)) = reserved(pressed) {
        return Some(format!("Windows uses {keys} for {what}. Press other keys"));
    }
    let held_by = |i: &&Item| {
        let held = i.combo.as_deref();
        let own = held.and_then(hotkey::parse) == Some(pressed);
        // Rotate windows, and Rotate windows across screens, also register their keys with Shift added.
        let back =
            shifted(&i.action) && held.and_then(hotkey::with_shift).and_then(|c| hotkey::parse(&c)) == Some(pressed);
        i.action != action && (own || back)
    };
    if let Some(other) = items.iter().find(held_by) {
        return Some(format!("Also used by {}", other.title));
    }
    // The Shift variant of Rotate windows, or of Rotate windows across screens, has to be free too.
    let back = shifted(action).then(|| hotkey::with_shift(combo)).flatten().and_then(|c| hotkey::parse(&c))?;
    let other =
        items.iter().find(|i| i.action != action && i.combo.as_deref().and_then(hotkey::parse) == Some(back))?;
    Some(format!("Its Shift version is used by {}", other.title))
}

/// Keys to try after a shortcut's own preference. Ctrl+Shift+Alt only: Win with letters has
/// meanings Windows may add, and Ctrl+Alt alone is AltGr on many layouts.
fn pool() -> impl Iterator<Item = String> {
    let letters = ('A'..='Z').map(String::from);
    let digits = ('0'..='9').map(String::from);
    let functions = (1..=12).map(|n| format!("F{n}"));
    letters.chain(digits).chain(functions).map(|key| format!("Ctrl+Shift+Alt+{key}"))
}

/// Keys for every shortcut with none, as (action, keys). None clashes with Windows, with a
/// shortcut that is set, or with another suggestion.
pub fn suggest(items: &[Item]) -> Vec<(String, String)> {
    let mut taken: Vec<Combo> = items.iter().filter_map(|i| i.combo.as_deref().and_then(hotkey::parse)).collect();
    // Rotate windows, and Rotate windows across screens, register their keys with Shift added too.
    let back = |keys: &str| hotkey::with_shift(keys).and_then(|c| hotkey::parse(&c));
    taken.extend(items.iter().filter(|i| shifted(&i.action)).filter_map(|i| back(i.combo.as_deref()?)));
    let mut chosen = Vec::new();
    // A screen's input switch, a display preset and Night light have no suggested keys: they are the
    // owner's to pick.
    let own = |action: &str| action.starts_with("input:") || action.starts_with("preset:") || action == "night_light";
    for item in items.iter().filter(|i| i.combo.is_none() && !own(&i.action)) {
        let rotate = shifted(&item.action);
        let mut free = |keys: &String| {
            let combo = hotkey::parse(keys)?;
            let shifted = if rotate { Some(back(keys)?) } else { None };
            let usable = !taken.contains(&combo)
                && reserved(combo).is_none()
                && shifted.is_none_or(|s| !taken.contains(&s) && reserved(s).is_none());
            if usable {
                taken.push(combo);
                taken.extend(shifted);
            }
            usable.then_some(())
        };
        let pick = item.preferred.iter().cloned().chain(pool()).find(|keys| free(keys).is_some());
        if let Some(keys) = pick {
            chosen.push((item.action.clone(), keys));
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::shortcuts::catalog::{Group, Section};

    fn item(action: &str, combo: Option<&str>, preferred: Option<&str>) -> Item {
        Item {
            title: action.to_uppercase(),
            action: action.into(),
            combo: combo.map(String::from),
            slot: 0,
            section: Section::Windows,
            group: Group::Sizes,
            preferred: preferred.map(String::from),
        }
    }

    #[test]
    fn windows_keys_are_refused_in_any_order() {
        let said = conflict("Shift+Win+S", "grow", &[]).unwrap();
        assert_eq!(said, "Windows uses Win Shift S for Snipping Tool. Press other keys");
        assert!(conflict("Win+Left", "grow", &[]).unwrap().starts_with("Windows uses Win ← for"));
        assert!(conflict("Ctrl+Shift+Alt+S", "grow", &[]).is_none());
    }

    #[test]
    fn reset_screens_keys_are_free_of_windows_and_of_the_suggestions() {
        assert!(conflict("Ctrl+Win+Shift+R", "reset_screens", &[]).is_none());
        let items = [item("reset_screens", Some("Ctrl+Win+Shift+R"), None), item("grow", None, None)];
        assert!(suggest(&items).iter().all(|(_, keys)| keys != "Ctrl+Win+Shift+R"));
    }

    #[test]
    fn another_shortcut_of_seam_is_named_but_not_the_one_being_set() {
        let items = [item("grow", Some("Ctrl+Alt+Shift+G"), None), item("shrink", None, None)];
        assert_eq!(conflict("Ctrl+Shift+Alt+G", "shrink", &items).as_deref(), Some("Also used by GROW"));
        assert!(conflict("Ctrl+Shift+Alt+G", "grow", &items).is_none());
    }

    #[test]
    fn a_mouse_button_clashes_like_a_key() {
        let items = [item("grow", Some("Ctrl+Alt+Mouse4"), None), item("rotate", Some("Win+Mouse5"), None)];
        assert_eq!(conflict("Alt+Ctrl+Mouse4", "shrink", &items).as_deref(), Some("Also used by GROW"));
        assert_eq!(conflict("Win+Shift+Mouse5", "shrink", &items).as_deref(), Some("Also used by ROTATE"));
        assert!(conflict("Ctrl+Alt+Mouse5", "shrink", &items).is_none());
        assert!(conflict("Ctrl+Alt+Mouse4", "grow", &items).is_none());
    }

    #[test]
    fn suggestions_fill_only_the_unset_and_never_repeat_or_clash() {
        let items = [
            item("a", Some("Ctrl+Shift+Alt+A"), None),
            item("b", None, Some("Ctrl+Shift+Alt+A")),
            item("c", None, Some("Win+S")),
            item("d", None, Some("Ctrl+Shift+Alt+Z")),
            item("e", None, Some("Ctrl+Shift+Alt+Z")),
        ];
        let picked = suggest(&items);
        assert_eq!(picked.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["b", "c", "d", "e"]);
        let combos: Vec<Combo> = picked.iter().filter_map(|(_, k)| hotkey::parse(k)).collect();
        assert_eq!(combos.len(), 4);
        for (i, combo) in combos.iter().enumerate() {
            assert!(!combos[..i].contains(combo));
            assert!(reserved(*combo).is_none());
            assert_ne!(Some(*combo), hotkey::parse("Ctrl+Shift+Alt+A"));
        }
        assert_eq!(picked[2].1, "Ctrl+Shift+Alt+Z");
    }

    #[test]
    fn the_step_shortcuts_clash_with_the_others_like_any_row() {
        let items = [
            item("switch_back", Some("Ctrl+Shift+Alt+B"), None),
            item("workspace_next", None, None),
            item("add_to_prev", Some("Ctrl+Shift+Alt+M"), None),
        ];
        assert_eq!(conflict("Ctrl+Shift+Alt+B", "workspace_next", &items).as_deref(), Some("Also used by SWITCH_BACK"));
        assert_eq!(conflict("Ctrl+Shift+Alt+M", "add_to_next", &items).as_deref(), Some("Also used by ADD_TO_PREV"));
        assert!(conflict("Ctrl+Shift+Alt+M", "add_to_prev", &items).is_none());
    }

    #[test]
    fn a_screens_input_switch_gets_no_suggestion_but_clashes_like_any_row() {
        let items = [item("input:GBT3214/1", None, Some("Ctrl+Shift+Alt+I")), item("grow", None, None)];
        assert_eq!(suggest(&items).iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["grow"]);
        let items = [item("input:GBT3214/1", Some("Ctrl+Shift+Alt+I"), None), item("grow", None, None)];
        assert_eq!(conflict("Ctrl+Shift+Alt+I", "grow", &items).as_deref(), Some("Also used by INPUT:GBT3214/1"));
    }

    #[test]
    fn a_display_preset_gets_no_suggestion_but_clashes_like_any_row() {
        let items = [item("preset:ws_1", None, Some("Ctrl+Shift+Alt+P")), item("grow", None, None)];
        assert_eq!(suggest(&items).iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["grow"]);
        let items = [item("preset:ws_1", Some("Ctrl+Shift+Alt+P"), None), item("grow", None, None)];
        assert_eq!(conflict("Ctrl+Shift+Alt+P", "grow", &items).as_deref(), Some("Also used by PRESET:WS_1"));
    }

    #[test]
    fn night_light_gets_no_suggestion_but_clashes_like_any_row() {
        let items = [item("night_light", None, Some("Ctrl+Shift+Alt+N")), item("grow", None, None)];
        assert_eq!(suggest(&items).iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["grow"]);
        let items = [item("night_light", Some("Ctrl+Shift+Alt+N"), None), item("grow", None, None)];
        assert_eq!(conflict("Ctrl+Shift+Alt+N", "grow", &items).as_deref(), Some("Also used by NIGHT_LIGHT"));
    }

    #[test]
    fn rotate_keeps_its_shift_variant_free() {
        let items = [item("rotate", Some("Ctrl+Alt+R"), None), item("grow", None, Some("Ctrl+Alt+Shift+R"))];
        assert_eq!(conflict("Ctrl+Alt+Shift+R", "grow", &items).as_deref(), Some("Also used by ROTATE"));
        let picked = suggest(&items);
        assert_ne!(picked[0].1, "Ctrl+Alt+Shift+R");
        let items = [item("rotate", None, Some("Ctrl+Shift+Alt+R")), item("grow", None, None)];
        let picked = suggest(&items);
        assert_ne!(picked[0].1, "Ctrl+Shift+Alt+R");
    }

    #[test]
    fn every_reserved_key_can_be_pressed() {
        for (keys, _) in RESERVED {
            assert!(hotkey::parse(keys).is_some(), "{keys}");
        }
    }
}
