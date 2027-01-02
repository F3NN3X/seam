//! Which rows differ from their default, for "Show changed settings".

use crate::panel::Page;
use seam::config::Config;
use seam::display::theme::ThemeSchedule;
use seam::display::{Range, Schedule, ScreenPrefs};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

/// A row by page and title, and the config values it shows, as JSON pointers into the config.
/// A row with no line here (layouts, app rules, a workspace's own rows) can't say it changed.
const ROWS: &[(Page, &str, &[&str])] = &[
    (Page::Displays, "Remap pointer at borders", &["/enabled"]),
    (Page::Displays, "Also align Windows arrangement", &["/align_arrangement"]),
    (Page::Displays, "Type measurements in Line Up", &["/lineup_measure"]),
    (Page::Displays, "Edge resistance", &["/pointer/edge_resistance_px"]),
    (Page::Displays, "Glued edge push", &["/pointer/glue_push_px"]),
    (Page::Displays, "Find the pointer", &["/hotkeys/locate"]),
    (Page::Displays, "Show on shake", &["/locate/shake"]),
    (Page::Displays, "Shake sensitivity", &["/locate/sensitivity"]),
    (Page::Displays, "Show after a jump", &["/locate/after_jump"]),
    (Page::Displays, "Locator look", &["/locate/look"]),
    (Page::Displays, "Locator size", &["/locate/size"]),
    (Page::Displays, "Locator time", &["/locate/time"]),
    (Page::Displays, "Locator colour", &["/locate/color"]),
    (Page::Displays, "Show in recordings and streams", &["/locate/show_in_recordings"]),
    (Page::Displays, "Show a ripple at clicks", &["/locate/ripple"]),
    (Page::Displays, "Left click colour", &["/locate/ripple_left_color"]),
    (Page::Displays, "Right click colour", &["/locate/ripple_right_color"]),
    (Page::Displays, "Wrap the pointer at the edges of the desk", &["/pointer/wrap/on"]),
    (Page::Displays, "Wrap", &["/pointer/wrap/ways"]),
    (Page::Displays, "Only while holding", &["/pointer/wrap/hold"]),
    (Page::Displays, "Turn pointer wrap on or off", &["/hotkeys/pointer_wrap"]),
    (Page::Displays, "Jump to a screen", &["/hotkeys/jump"]),
    (Page::Displays, "Preview width", &["/jump/preview_width_px"]),
    (Page::Displays, "Preview height", &["/jump/preview_height_px"]),
    (Page::Displays, "Show screens", &["/jump/layout"]),
    (Page::Displays, "Preview style", &["/jump/style"]),
    (Page::Displays, "Free a game's pointer", &["/jump/free_game_pointer"]),
    (Page::Displays, "Background", &["/jump/custom/background"]),
    (Page::Displays, "Border", &["/jump/custom/border_px"]),
    (Page::Displays, "Border colour", &["/jump/custom/border_color"]),
    (Page::Displays, "Border depth", &["/jump/custom/border_depth"]),
    (Page::Displays, "Padding", &["/jump/custom/padding_px"]),
    (Page::Displays, "Bezel", &["/jump/custom/bezel_px"]),
    (Page::Displays, "Bezel colour", &["/jump/custom/bezel_color"]),
    (Page::Displays, "Bezel depth", &["/jump/custom/bezel_depth"]),
    (Page::Displays, "Screen margin", &["/jump/custom/margin_px"]),
    (Page::Displays, "Screen colour", &["/jump/custom/screen_color"]),
    (Page::Zones, "Zones on", &["/zones/enabled"]),
    (Page::Zones, "Show zones while dragging", &["/zones/show_key", "/zones/pause_to_snap"]),
    (Page::Zones, "Span zones", &["/zones/span_key"]),
    (Page::Zones, "Gap between zones", &["/zones/gap"]),
    (Page::Zones, "Keep windows in their zones", &["/zones/refit"]),
    (Page::Zones, "Restore size when dragged out", &["/zones/restore_size"]),
    (Page::Zones, "Resize neighbours with a window", &["/zones/resize_neighbours"]),
    (Page::Zones, "Handles between snapped windows", &["/zones/divider_handles"]),
    (Page::Zones, "Swap with the window already in a zone", &["/zones/swap_on_drop"]),
    (Page::Windows, "Glide tiled windows into place", &["/zones/tiling_glide"]),
    (Page::Windows, "Put windows back when Seam quits", &["/zones/tiling_free_on_quit"]),
    (Page::Zones, "Snap beside a window", &["/zones/snap_beside"]),
    (Page::Zones, "Show keys while dragging", &["/zones/drag_hints"]),
    (Page::Windows, "Focus border", &["/windows/focus_border", "/windows/focus_color"]),
    (Page::Windows, "Pin border", &["/windows/pin_color"]),
    (Page::Windows, "Tell me when a pinned window closes", &["/windows/notify_pinned_close"]),
    (Page::Windows, "Pinned windows stay when I switch workspaces", &["/windows/pins_stay_on_switch"]),
    (Page::Windows, "Cycle windows of other workspaces", &["/windows/cycle_other_workspaces"]),
    (Page::Windows, "Include minimized windows", &["/windows/cycle_minimized"]),
    (Page::Windows, "Move and resize from anywhere in a window", &["/windows/alt_drag"]),
    (Page::Windows, "Open the overview from a corner", &["/windows/corner_overview"]),
    (Page::Windows, "When a window moves to another screen", &["/window_size_on_move"]),
    (Page::Windows, "Also when I drag a window to another screen", &["/window_size_on_drag"]),
    (Page::Windows, "Another window manager handles my windows", &["/windows/other_wm"]),
    (Page::Workspaces, "Put apps in place when they open", &["/auto_apply"]),
    (Page::Workspaces, "Offer to restore after screens change", &["/workspaces_offer_restore"]),
    (Page::Workspaces, "Put windows back when screens return", &["/workspaces_restore_on_return"]),
    (Page::Workspaces, "Show the workspace name when I switch", &["/workspaces_switch_label"]),
    (Page::Workspaces, "Apps that aren't open", &["/workspaces_update_closed"]),
    (Page::Shortcuts, "Line up screens", &["/hotkeys/line_up"]),
    (Page::Shortcuts, "Pause or resume pointer remap", &["/hotkeys/pause"]),
    (Page::Shortcuts, "Pause Seam", &["/hotkeys/pause_seam"]),
    (Page::Shortcuts, "Raise brightness", &["/hotkeys/brightness_up"]),
    (Page::Shortcuts, "Lower brightness", &["/hotkeys/brightness_down"]),
    (Page::Shortcuts, "Turn displays off", &["/hotkeys/displays_off"]),
    (Page::Shortcuts, "Turn Night light on or off", &["/hotkeys/night_light"]),
    (Page::Shortcuts, "Reset screens", &["/hotkeys/reset_screens"]),
    (Page::Shortcuts, "Jump to a screen", &["/hotkeys/jump"]),
    (Page::Shortcuts, "Find the pointer", &["/hotkeys/locate"]),
    (Page::Shortcuts, "Turn pointer wrap on or off", &["/hotkeys/pointer_wrap"]),
    (Page::Shortcuts, "Show Seam's shortcuts", &["/hotkeys/show_shortcuts"]),
    (Page::Shortcuts, "Brightness step", &["/brightness_step"]),
    (Page::Shortcuts, "Move window left", &["/hotkeys/move_left"]),
    (Page::Shortcuts, "Move window right", &["/hotkeys/move_right"]),
    (Page::Shortcuts, "Move window up", &["/hotkeys/move_up"]),
    (Page::Shortcuts, "Move window down", &["/hotkeys/move_down"]),
    (Page::Shortcuts, "Focus window to the left", &["/hotkeys/focus_left"]),
    (Page::Shortcuts, "Focus window to the right", &["/hotkeys/focus_right"]),
    (Page::Shortcuts, "Focus window above", &["/hotkeys/focus_up"]),
    (Page::Shortcuts, "Focus window below", &["/hotkeys/focus_down"]),
    (Page::Shortcuts, "Swap with window to the left", &["/hotkeys/swap_left"]),
    (Page::Shortcuts, "Swap with window to the right", &["/hotkeys/swap_right"]),
    (Page::Shortcuts, "Swap with window above", &["/hotkeys/swap_up"]),
    (Page::Shortcuts, "Swap with window below", &["/hotkeys/swap_down"]),
    (Page::Shortcuts, "Focus on this window", &["/hotkeys/focus_only"]),
    (Page::Shortcuts, "Spotlight", &["/hotkeys/spotlight"]),
    (Page::Shortcuts, "Grow window into its neighbour", &["/hotkeys/grow"]),
    (Page::Shortcuts, "Shrink window", &["/hotkeys/shrink"]),
    (Page::Shortcuts, "Give window two thirds of its group", &["/hotkeys/priority"]),
    (Page::Shortcuts, "Tile this screen's windows", &["/hotkeys/tile_screen"]),
    (Page::Shortcuts, "Quick layout", &["/hotkeys/quick_layout"]),
    (Page::Shortcuts, "Size menu", &["/hotkeys/divider_menu"]),
    (Page::Shortcuts, "Fit group to screen", &["/hotkeys/fit_group"]),
    (Page::Shortcuts, "Next window in stack", &["/hotkeys/stack_next"]),
    (Page::Shortcuts, "Previous window in stack", &["/hotkeys/stack_prev"]),
    (Page::Shortcuts, "Next window of this app", &["/hotkeys/cycle_next"]),
    (Page::Shortcuts, "Previous window of this app", &["/hotkeys/cycle_prev"]),
    (Page::Shortcuts, "Float or tile this window", &["/hotkeys/float_tile"]),
    (Page::Shortcuts, "Free all windows", &["/hotkeys/free_tiling"]),
    (Page::Shortcuts, "Next layout", &["/hotkeys/next_layout"]),
    (Page::Shortcuts, "Fill the screen with this window", &["/hotkeys/fill_screen"]),
    (Page::Shortcuts, "Show overview", &["/hotkeys/overview"]),
    (Page::Shortcuts, "Rotate windows", &["/hotkeys/rotate"]),
    (Page::Shortcuts, "Rotate windows across screens", &["/hotkeys/rotate_screens"]),
    (Page::Shortcuts, "Reset sizes", &["/hotkeys/reset_sizes"]),
    (Page::Shortcuts, "Scroll left", &["/hotkeys/scroll_left"]),
    (Page::Shortcuts, "Scroll right", &["/hotkeys/scroll_right"]),
    (Page::Shortcuts, "Move column left", &["/hotkeys/column_left"]),
    (Page::Shortcuts, "Move column right", &["/hotkeys/column_right"]),
    (Page::Shortcuts, "Column width", &["/hotkeys/column_width"]),
    (Page::Shortcuts, "Pin window on top", &["/hotkeys/pin_top"]),
    (Page::Shortcuts, "Keep window out of workspace switches", &["/hotkeys/pin_sticky"]),
    (Page::Shortcuts, "Release pinned windows", &["/hotkeys/release_all"]),
    (Page::Shortcuts, "Move window to next zone", &["/hotkeys/next_zone"]),
    (Page::Shortcuts, "Move window to previous zone", &["/hotkeys/prev_zone"]),
    (Page::Shortcuts, "Capture current windows", &["/hotkeys/capture_workspace"]),
    (Page::Shortcuts, "Switch back to the previous workspace", &["/hotkeys/switch_back"]),
    (Page::Shortcuts, "Snap back to this workspace", &["/hotkeys/snap_back"]),
    (Page::Shortcuts, "Save windows to the active workspace", &["/hotkeys/quick_save"]),
    (Page::Shortcuts, "Minimize this workspace", &["/hotkeys/minimize_workspace"]),
    (Page::Shortcuts, "Close this workspace", &["/hotkeys/close_workspace"]),
    (Page::Shortcuts, "Switch to next workspace", &["/hotkeys/workspace_next"]),
    (Page::Shortcuts, "Switch to previous workspace", &["/hotkeys/workspace_prev"]),
    (Page::Shortcuts, "Move window to next workspace", &["/hotkeys/add_to_next"]),
    (Page::Shortcuts, "Move window to previous workspace", &["/hotkeys/add_to_prev"]),
    (Page::NightAndTiming, "Brightness by time of day", &["/brightness_schedule/on", "/brightness_schedule/steps"]),
    (Page::NightAndTiming, "Smooth transition", &["/brightness_schedule/smooth"]),
    (Page::NightAndTiming, "Light and dark mode", &["/theme_schedule/mode"]),
    (Page::NightAndTiming, "Light from", &["/theme_schedule/light_from"]),
    (Page::NightAndTiming, "Dark from", &["/theme_schedule/dark_from"]),
    (Page::NightAndTiming, "What to change", &["/theme_schedule/change"]),
    (Page::General, "Offer to line up new screens", &["/ask_new_desks"]),
    (Page::General, "Who reopens the apps", &["/restore_apps"]),
    (Page::General, "Clicking the tray icon", &["/tray_click"]),
    (Page::General, "Scroll on the tray icon changes brightness", &["/tray_wheel_brightness"]),
    (Page::MonitorControls, "Keep each screen's offset", &["/linked_brightness"]),
    (Page::Windows, "Step aside for games and full-screen apps", &["/step_aside_fullscreen"]),
    (Page::General, "Let other apps control Seam", &["/api/enabled"]),
    (Page::General, "Let assistants use Seam (MCP)", &["/api/mcp"]),
    (Page::General, "Let assistants change workspaces", &["/api/assistants_edit"]),
    (Page::General, "Debug log", &["/debug_log"]),
    (Page::About, "Check for updates every day", &["/updates/auto_check"]),
    (Page::About, "Install updates on their own", &["/updates/auto_install"]),
    (Page::About, "Include pre-releases", &["/updates/prerelease"]),
];

type Differs = fn(&ScreenPrefs) -> bool;

/// A screen's own settings on Monitor controls, and what makes each differ. The config keeps them under each
/// screen's key, so a row is marked when any screen's differs.
const SCREEN_ROWS: &[(&str, Differs)] = &[
    ("Lowest brightness", |p| p.range != Range::FULL),
    ("Highest brightness", |p| p.range != Range::FULL),
    ("Brightness code", |p| p.brightness_code.is_some()),
    ("Block DDC/CI on this screen", |p| p.blocked),
    ("Add a control by code", |p| !p.extra_codes.is_empty()),
    ("Switch input with a shortcut", |p| p.inputs.is_some()),
    ("Show in the quick panel", |p| !p.quick_codes.is_empty()),
];

/// `config` as JSON, with the choices that have an effective value written out: an
/// unset `workspaces_update_closed` reads as what the older flag says, so a file that
/// never set it and one that sets Keep compare equal. A switch that is left out of the file
/// while it's off is written out as false, and one that is left out while on as true. A key
/// that is left out while unset is written out as null.
fn normalised(config: &Config) -> Value {
    let config = Config { workspaces_update_closed: Some(config.closed_apps()), ..config.clone() };
    let mut value = serde_json::to_value(config).unwrap_or_default();
    if let Some(fields) = value.as_object_mut() {
        fields.entry("workspaces_offer_restore").or_insert(Value::Bool(false));
        fields.entry("workspaces_restore_on_return").or_insert(Value::Bool(true));
        fields.entry("workspaces_switch_label").or_insert(Value::Bool(true));
        // The schedule is left out of the file while it is the default.
        fields
            .entry("brightness_schedule")
            .or_insert_with(|| serde_json::to_value(Schedule::default()).unwrap_or_default());
        fields
            .entry("theme_schedule")
            .or_insert_with(|| serde_json::to_value(ThemeSchedule::default()).unwrap_or_default());
        // Keys with no default are left out of the file while unset.
        if let Some(keys) = fields.get_mut("hotkeys").and_then(Value::as_object_mut) {
            for key in [
                "workspace_next",
                "workspace_prev",
                "add_to_next",
                "add_to_prev",
                "brightness_up",
                "brightness_down",
                "displays_off",
                "night_light",
                "jump",
                "locate",
                "pointer_wrap",
                "rotate_screens",
                "next_layout",
                "fill_screen",
                "cycle_next",
                "cycle_prev",
                "show_shortcuts",
            ] {
                keys.entry(key).or_insert(Value::Null);
            }
        }
    }
    value
}

static DEFAULT: LazyLock<Value> = LazyLock::new(|| normalised(&Config::default()));

/// The titles of `page`'s rows whose value in `config` isn't the default.
pub fn titles(page: Page, config: &Config) -> HashSet<&'static str> {
    let mut titles = differing(page, &normalised(config), &DEFAULT);
    if page == Page::MonitorControls {
        let changed = |(_, differs): &&(&str, Differs)| config.screens.values().any(differs);
        titles.extend(SCREEN_ROWS.iter().filter(changed).map(|(title, _)| *title));
    }
    titles
}

fn differing(page: Page, now: &Value, default: &Value) -> HashSet<&'static str> {
    ROWS.iter()
        .filter(|(p, _, pointers)| *p == page && pointers.iter().any(|at| now.pointer(at) != default.pointer(at)))
        .map(|(_, title, _)| *title)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::ENTRIES;

    #[test]
    fn a_default_config_has_nothing_changed() {
        for page in
            [Page::Displays, Page::Zones, Page::Windows, Page::Workspaces, Page::Shortcuts, Page::General, Page::About]
        {
            assert!(titles(page, &Config::default()).is_empty());
        }
    }

    #[test]
    fn a_changed_value_names_its_row_on_its_page_only() {
        let mut config = Config::default();
        config.zones.gap += 2;
        config.hotkeys.line_up = None;
        assert_eq!(titles(Page::Zones, &config), HashSet::from(["Gap between zones"]));
        assert_eq!(titles(Page::Shortcuts, &config), HashSet::from(["Line up screens"]));
        assert!(titles(Page::Displays, &config).is_empty());
    }

    #[test]
    fn apps_that_arent_open_marks_turn_off_and_remove_only() {
        use seam::config::ClosedApps;
        let marked = |config: &Config| titles(Page::Workspaces, config).contains("Apps that aren't open");
        let with = |choice: ClosedApps| Config::default().patched(&choice.patch()).unwrap();
        assert!(marked(&with(ClosedApps::TurnOff)));
        assert!(marked(&with(ClosedApps::Remove)));
        assert!(!marked(&with(ClosedApps::Keep)));
        assert!(!marked(&Config::default()));
        // A file from before the choice, with the old flag on.
        let old = Config { workspaces_update_removes_closed: true, ..Config::default() };
        assert!(marked(&old));
    }

    #[test]
    fn every_row_is_a_search_entry_of_its_page() {
        for (page, title, _) in ROWS {
            let found = ENTRIES.iter().any(|e| e.page == *page && e.title == *title);
            assert!(found, "{} {title} isn't a search entry", page.title());
        }
    }

    #[test]
    fn a_schedule_and_a_screens_own_settings_name_their_rows() {
        let mut config = Config::default();
        assert!(titles(Page::NightAndTiming, &config).is_empty());
        assert!(titles(Page::MonitorControls, &config).is_empty());
        config.brightness_schedule.smooth = !config.brightness_schedule.smooth;
        assert_eq!(titles(Page::NightAndTiming, &config), HashSet::from(["Smooth transition"]));
        let blocked = ScreenPrefs { blocked: true, range: Range(10, 90), ..ScreenPrefs::default() };
        config.screens.insert("screen".into(), blocked);
        assert_eq!(
            titles(Page::MonitorControls, &config),
            HashSet::from(["Block DDC/CI on this screen", "Lowest brightness", "Highest brightness"])
        );
        assert!(titles(Page::Screens, &config).is_empty());
    }

    #[test]
    fn a_theme_schedule_names_its_rows() {
        let mut config = Config::default();
        config.theme_schedule.mode = seam::display::theme::Mode::AtTimes;
        config.theme_schedule.dark_from += 60;
        assert_eq!(titles(Page::NightAndTiming, &config), HashSet::from(["Light and dark mode", "Dark from"]));
    }

    #[test]
    fn every_screen_row_is_a_search_entry_of_monitor_controls() {
        for (title, _) in SCREEN_ROWS {
            let found = ENTRIES.iter().any(|e| e.page == Page::MonitorControls && e.title == *title);
            assert!(found, "{title} isn't a search entry");
        }
    }

    #[test]
    fn every_pointer_reaches_a_value() {
        let default = normalised(&Config::default());
        for (page, title, pointers) in ROWS {
            for at in *pointers {
                assert!(default.pointer(at).is_some(), "{} {title}: {at}", page.title());
            }
        }
    }
}
