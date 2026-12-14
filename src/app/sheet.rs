//! The shortcut sheet from the tray's side: which shortcuts are set, opened from the key, the
//! tray menu, the command bar or the API. The sheet itself runs on its own thread (`sheet_win`).

use super::*;
use crate::sheet_win;
use seam::shortcut_names::{self as names, Section};
use seam::shortcuts_sheet::{self, Entry};

/// What a shortcut is called and where it sits, by its action. A workspace's, a screen's input
/// and a display preset's are named by what they act on, and none when it is gone.
fn named(app: &App, action: &str) -> Option<(String, Section)> {
    if let Some(id) = action.strip_prefix("workspace:") {
        let found = workspaces::desk_workspaces(app).into_iter().find(|w| w.id == id);
        return found.map(|w| (w.name, Section::Workspaces));
    }
    if let Some(id) = action.strip_prefix("preset:") {
        let found = workspaces::presets::desk_presets(app).into_iter().find(|p| p.id == id);
        return found.map(|p| (names::preset_title(&p.name), Section::Displays));
    }
    if let Some(key) = action.strip_prefix("input:") {
        let found = ddc::paired_screens(app).into_iter().find(|s| s.key == key);
        return found.map(|s| (names::input_title(s.number), Section::Displays));
    }
    Some((names::title(action)?.to_string(), names::section(action)?))
}

/// Open the sheet. The key closes one that is open; the API leaves it as it is.
pub(super) fn open_sheet(app: &mut App, toggle: bool, from_api: bool) {
    if toggle && sheet_win::close() {
        return;
    }
    if from_api && sheet_win::is_open() {
        return;
    }
    // What is registered now: not a key another app holds, nor any while Seam stands by.
    let live = |action: &str, combo: &str| !app.hotkey_errors.iter().any(|e| e.action == action && e.combo == combo);
    let set: Vec<Entry> = app
        .bound
        .iter()
        // Rotate windows' other ways are the same rows, on keys of their own.
        .filter(|(id, action, combo)| {
            !matches!(*id, HOTKEY_ROTATE_BACK | HOTKEY_ROTATE_SCREENS_BACK)
                && combo.as_deref().is_some_and(|c| live(action, c))
        })
        .filter_map(|(_, action, combo)| {
            let (title, section) = named(app, action)?;
            Some(Entry { section, rank: names::rank(action), action: action.clone(), title, combo: combo.clone() })
        })
        .collect();
    let keys_set = workspaces::wanted_hotkeys(app).iter().any(|(.., combo)| combo.is_some());
    let empty = if keys_set { shortcuts_sheet::IDLE } else { shortcuts_sheet::EMPTY };
    sheet_win::show(sheet_win::Spec { groups: shortcuts_sheet::groups(&set), empty, from_api });
}
