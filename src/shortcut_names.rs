//! What each shortcut is called and which section of the Shortcuts page holds it, for the
//! page and for the cheat sheet the tray shows, so a title is written once.

/// The four sections of the Shortcuts page, which "In use" and "All" both list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Displays,
    Windows,
    Zones,
    Workspaces,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Displays, Section::Windows, Section::Zones, Section::Workspaces];

    pub fn title(self) -> &'static str {
        match self {
            Section::Displays => "Displays",
            Section::Windows => "Windows",
            Section::Zones => "Zones",
            Section::Workspaces => "Workspaces",
        }
    }
}

use Section::{Displays, Windows, Workspaces, Zones};

/// Every shortcut with a fixed place: its key in `hotkeys`, its title and its section. A
/// workspace's, a screen's input and a display preset's are named by what they act on.
const NAMED: &[(&str, &str, Section)] = &[
    ("line_up", "Line up screens", Displays),
    ("pause", "Pause or resume pointer remap", Displays),
    ("pause_seam", "Pause Seam", Displays),
    ("brightness_up", "Raise brightness", Displays),
    ("brightness_down", "Lower brightness", Displays),
    ("displays_off", "Turn displays off", Displays),
    ("night_light", "Turn Night light on or off", Displays),
    ("reset_screens", "Reset screens", Displays),
    ("jump", "Jump to a screen", Displays),
    ("locate", "Find the pointer", Displays),
    ("pointer_wrap", "Turn pointer wrap on or off", Displays),
    ("move_left", "Move window left", Windows),
    ("move_right", "Move window right", Windows),
    ("move_up", "Move window up", Windows),
    ("move_down", "Move window down", Windows),
    ("focus_left", "Focus window to the left", Windows),
    ("focus_right", "Focus window to the right", Windows),
    ("focus_up", "Focus window above", Windows),
    ("focus_down", "Focus window below", Windows),
    ("swap_left", "Swap with window to the left", Windows),
    ("swap_right", "Swap with window to the right", Windows),
    ("swap_up", "Swap with window above", Windows),
    ("swap_down", "Swap with window below", Windows),
    ("focus_only", "Focus on this window", Windows),
    ("spotlight", "Spotlight", Windows),
    ("grow", "Grow window into its neighbour", Windows),
    ("shrink", "Shrink window", Windows),
    ("priority", "Give window two thirds of its group", Windows),
    ("tile_screen", "Tile this screen's windows", Windows),
    ("quick_layout", "Quick layout", Windows),
    ("divider_menu", "Size menu", Windows),
    ("fit_group", "Fit group to screen", Windows),
    ("stack_next", "Next window in stack", Windows),
    ("stack_prev", "Previous window in stack", Windows),
    ("cycle_next", "Next window of this app", Windows),
    ("cycle_prev", "Previous window of this app", Windows),
    ("float_tile", "Float or tile this window", Windows),
    ("free_tiling", "Free all windows", Windows),
    ("next_layout", "Next layout", Windows),
    ("fill_screen", "Fill the screen with this window", Windows),
    ("overview", "Show overview", Windows),
    ("show_shortcuts", "Show Seam's shortcuts", Windows),
    ("rotate", "Rotate windows", Windows),
    ("rotate_screens", "Rotate windows across screens", Windows),
    ("reset_sizes", "Reset sizes", Windows),
    ("scroll_left", "Scroll left", Windows),
    ("scroll_right", "Scroll right", Windows),
    ("column_left", "Move column left", Windows),
    ("column_right", "Move column right", Windows),
    ("column_width", "Column width", Windows),
    ("pin_top", "Pin window on top", Windows),
    ("pin_sticky", "Keep window out of workspace switches", Windows),
    ("release_all", "Release pinned windows", Windows),
    ("next_zone", "Move window to next zone", Zones),
    ("prev_zone", "Move window to previous zone", Zones),
    ("capture_workspace", "Capture current windows", Workspaces),
    ("add_to_1", "Add window to workspace 1", Workspaces),
    ("add_to_2", "Add window to workspace 2", Workspaces),
    ("add_to_3", "Add window to workspace 3", Workspaces),
    ("add_to_4", "Add window to workspace 4", Workspaces),
    ("add_to_5", "Add window to workspace 5", Workspaces),
    ("add_to_6", "Add window to workspace 6", Workspaces),
    ("add_to_7", "Add window to workspace 7", Workspaces),
    ("add_to_8", "Add window to workspace 8", Workspaces),
    ("add_to_9", "Add window to workspace 9", Workspaces),
    ("snap_back", "Snap back to this workspace", Workspaces),
    ("quick_save", "Save windows to the active workspace", Workspaces),
    ("switch_back", "Switch back to the previous workspace", Workspaces),
    ("minimize_workspace", "Minimize this workspace", Workspaces),
    ("close_workspace", "Close this workspace", Workspaces),
    ("workspace_next", "Switch to next workspace", Workspaces),
    ("workspace_prev", "Switch to previous workspace", Workspaces),
    ("add_to_next", "Move window to next workspace", Workspaces),
    ("add_to_prev", "Move window to previous workspace", Workspaces),
];

/// The title of a shortcut with a fixed place, by its key in `hotkeys`.
pub fn title(action: &str) -> Option<&'static str> {
    NAMED.iter().find(|(a, ..)| *a == action).map(|(_, title, _)| *title)
}

/// The section of a shortcut with a fixed place.
pub fn section(action: &str) -> Option<Section> {
    NAMED.iter().find(|(a, ..)| *a == action).map(|(.., section)| *section)
}

/// Where a shortcut sits among all of them, in the order the Shortcuts page lists them: the
/// fixed ones as the table has them, a screen's input then a display preset's after the Jump
/// row, and a workspace's before Capture current windows. Equal for the ones of a kind.
pub fn rank(action: &str) -> usize {
    let at = |a: &str| NAMED.iter().position(|(n, ..)| *n == a).unwrap_or(0) * 4;
    match action.split_once(':') {
        Some(("input", _)) => at("jump") + 1,
        Some(("preset", _)) => at("jump") + 2,
        Some(("workspace", _)) => at("capture_workspace") - 1,
        _ => at(action),
    }
}

/// The title of a screen's input shortcut, by the screen's number.
pub fn input_title(number: impl std::fmt::Display) -> String {
    format!("Switch screen {number}'s input")
}

/// The title of a display preset's shortcut.
pub fn preset_title(name: &str) -> String {
    format!("Apply preset {name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Hotkeys;

    #[test]
    fn no_action_is_named_twice_and_no_title_is_empty() {
        for (i, (action, title, _)) in NAMED.iter().enumerate() {
            assert!(!title.is_empty());
            assert!(NAMED[i + 1..].iter().all(|(other, ..)| other != action), "{action} is named twice");
        }
    }

    #[test]
    fn every_directional_and_numbered_key_has_a_title() {
        let keys = Hotkeys::default();
        for (verb, dir, _) in keys.directional() {
            assert!(title(&format!("{verb}_{dir}")).is_some(), "{verb}_{dir}");
        }
        for n in 1..=keys.add_to_workspace().len() {
            assert!(title(&format!("add_to_{n}")).is_some(), "add_to_{n}");
        }
    }

    #[test]
    fn a_title_comes_with_its_section() {
        assert_eq!(title("next_zone"), Some("Move window to next zone"));
        assert_eq!(section("next_zone"), Some(Section::Zones));
        assert_eq!(section("show_shortcuts"), Some(Section::Windows));
        assert_eq!((title("workspace:1"), section("workspace:1")), (None, None));
    }

    #[test]
    fn the_rank_follows_the_pages_order() {
        assert!(rank("move_left") < rank("focus_left") && rank("focus_left") < rank("spotlight"));
        assert!(
            rank("jump") < rank("input:a")
                && rank("input:a") < rank("preset:b")
                && rank("preset:b") < rank("move_left")
        );
        assert!(rank("workspace:1") < rank("capture_workspace") && rank("next_zone") < rank("workspace:1"));
        assert!(rank("overview") < rank("show_shortcuts") && rank("show_shortcuts") < rank("rotate"));
    }

    #[test]
    fn a_screen_and_a_preset_are_named_by_what_they_act_on() {
        assert_eq!(input_title(2), "Switch screen 2's input");
        assert_eq!(preset_title("Gaming"), "Apply preset Gaming");
    }
}
