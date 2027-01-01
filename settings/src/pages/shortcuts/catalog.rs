//! Every shortcut the page lists, with its place on the page and in "Not set yet".

use crate::pages::{screens, workspaces};
use crate::panel::Panel;
use seam::config::Hotkeys;
pub use seam::shortcut_names::Section;
use seam::shortcut_names::{self as names, input_title};

/// Slots of the screens' input rows, past the other Displays rows.
const INPUT_SLOT: usize = 2000;
/// Slots of the display presets' rows, past the screens' input rows.
const PRESET_SLOT: usize = 3000;

/// The title of a shortcut with a fixed place, from the table the tray's sheet reads too.
fn title(action: &str) -> &'static str {
    let found = names::title(action);
    debug_assert!(found.is_some(), "{action} has no title");
    found.unwrap_or_default()
}

/// The keys "Use suggested keys" tries first for an action, before any free one.
const PREFERRED: &[(&str, &str)] = &[
    ("pause_seam", "Ctrl+Shift+Alt+Space"),
    ("next_zone", "Ctrl+Shift+Alt+PageDown"),
    ("prev_zone", "Ctrl+Shift+Alt+PageUp"),
    ("swap_left", "Ctrl+Win+Alt+Left"),
    ("swap_right", "Ctrl+Win+Alt+Right"),
    ("swap_up", "Ctrl+Win+Alt+Up"),
    ("swap_down", "Ctrl+Win+Alt+Down"),
    ("focus_only", "Ctrl+Shift+Alt+F"),
    ("spotlight", "Ctrl+Shift+Alt+S"),
    ("tile_screen", "Ctrl+Shift+Alt+T"),
    ("quick_layout", "Ctrl+Shift+Alt+Q"),
    ("rotate", "Ctrl+Shift+Alt+R"),
    ("overview", "Ctrl+Shift+Alt+O"),
    ("capture_workspace", "Ctrl+Shift+Alt+C"),
    ("snap_back", "Ctrl+Shift+Alt+B"),
    ("quick_save", "Ctrl+Shift+Alt+W"),
    ("jump", "Win+Shift+D"),
    ("locate", "Ctrl+Shift+Alt+G"),
    ("pointer_wrap", "Ctrl+Shift+Alt+E"),
    ("cycle_next", "Ctrl+Shift+Alt+N"),
    ("cycle_prev", "Ctrl+Shift+Alt+M"),
    ("show_shortcuts", "Ctrl+Shift+Alt+K"),
];

/// The groups "Not set yet" folds its shortcuts into.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Displays,
    SwapAndFocus,
    Zones,
    Sizes,
    Stacks,
    Scrolling,
    Pins,
    Workspaces,
}

impl Group {
    pub const ALL: [Group; 8] = [
        Group::Displays,
        Group::SwapAndFocus,
        Group::Zones,
        Group::Sizes,
        Group::Stacks,
        Group::Scrolling,
        Group::Pins,
        Group::Workspaces,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Displays => "Displays",
            Group::SwapAndFocus => "Swap and focus",
            Group::Zones => "Zones",
            Group::Sizes => "Sizes and tiling",
            Group::Stacks => "Stacks and overview",
            Group::Scrolling => "Scrolling screens",
            Group::Pins => "Pins",
            Group::Workspaces => "Workspaces",
        }
    }

    /// What's inside, for the line under the group's name.
    pub fn names(self) -> &'static str {
        match self {
            Group::Displays => {
                "Pause Seam, Raise brightness, Lower brightness, Turn displays off, Turn Night light on or off, Switch input"
            }
            Group::SwapAndFocus => {
                "Swap with the window to the left, right, above or below, Focus on this window, Spotlight"
            }
            Group::Zones => "Move window to next zone, Move window to previous zone",
            Group::Sizes => "Grow, Shrink, Tile this screen's windows, Quick layout, Rotate windows and 9 more",
            Group::Stacks => "Next and previous window in stack, Show overview, Show Seam's shortcuts",
            Group::Scrolling => "Scroll left and right, Move column left and right, Column width",
            Group::Pins => "Pin window on top, Keep window out of workspace switches, Release pinned windows",
            Group::Workspaces => {
                "Switch to each workspace, Capture current windows, Add window to workspace 1 to 9 and 5 more"
            }
        }
    }
}

/// One shortcut: what it's called, which setting holds it, and where it sits.
#[derive(Clone)]
pub struct Item {
    pub title: String,
    /// The key of `hotkeys` in the config, or `workspace:` and the workspace's id, or `preset:` and
    /// the display preset's id, or `input:` and the key of the screen whose inputs it switches.
    pub action: String,
    pub combo: Option<String>,
    /// Numbers the row, so its buttons get ids of their own.
    pub slot: usize,
    pub section: Section,
    pub group: Group,
    /// The keys "Use suggested keys" tries first.
    pub preferred: Option<String>,
}

impl Item {
    /// Whether its name holds `query`, or every word of it names one of its keys ("alt l").
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() || self.title.to_lowercase().contains(&query) {
            return true;
        }
        let mut keys: Vec<String> = self.combo.iter().flat_map(|c| c.split('+')).map(str::to_lowercase).collect();
        // A mouse button is found by the words the page shows for it too.
        let names: Vec<String> = keys.iter().map(|k| seam::hotkey::key_name(k).to_lowercase()).collect();
        keys.extend(names.iter().flat_map(|n| n.split(' ')).map(String::from));
        let words: Vec<&str> = query.split(|c: char| c.is_whitespace() || c == '+').filter(|w| !w.is_empty()).collect();
        !keys.is_empty() && !words.is_empty() && words.iter().all(|w| keys.iter().any(|k| k == w))
    }
}

/// The page's shortcuts in the order it lists them, workspaces last.
pub fn items(panel: &Panel) -> Vec<Item> {
    let keys = &panel.config.hotkeys;
    let mut out = Vec::new();
    let mut add =
        |title: &str, action: &str, combo: Option<&String>, slot: usize, (section, group): (Section, Group)| {
            // The sheet the tray shows sorts by the same sections.
            let section = names::section(action).unwrap_or(section);
            let preferred = PREFERRED.iter().find(|(a, _)| *a == action).map(|(_, combo)| combo.to_string());
            out.push(Item {
                title: title.to_string(),
                action: action.to_string(),
                combo: combo.cloned(),
                slot,
                section,
                group,
                preferred,
            });
        };
    let displays = (Section::Displays, Group::Displays);
    add(title("line_up"), "line_up", keys.line_up.as_ref(), 0, displays);
    add(title("pause"), "pause", keys.pause.as_ref(), 1, displays);
    add(title("pause_seam"), "pause_seam", keys.pause_seam.as_ref(), 950, displays);
    add(title("brightness_up"), "brightness_up", keys.brightness_up.as_ref(), 951, displays);
    add(title("brightness_down"), "brightness_down", keys.brightness_down.as_ref(), 952, displays);
    add(title("displays_off"), "displays_off", keys.displays_off.as_ref(), 953, displays);
    add(title("night_light"), "night_light", keys.night_light.as_ref(), 954, displays);
    add(title("reset_screens"), "reset_screens", keys.reset_screens.as_ref(), 955, displays);
    add(title("jump"), "jump", keys.jump.as_ref(), 956, displays);
    add(title("locate"), "locate", keys.locate.as_ref(), 957, displays);
    add(title("pointer_wrap"), "pointer_wrap", keys.pointer_wrap.as_ref(), 958, displays);
    // One for each connected screen that keeps a pair of inputs, set on Monitor controls too.
    let paired = panel.display.iter().filter(|s| s.active);
    let paired = paired.filter_map(|s| Some((s, panel.config.screens.get(&s.key).filter(|p| p.inputs.is_some())?)));
    for (n, (screen, prefs)) in paired.enumerate() {
        let title = input_title(screen.number);
        add(&title, &format!("input:{}", screen.key), prefs.input_hotkey.as_ref(), INPUT_SLOT + n, displays);
    }
    // One for each display preset on this desk, with no key until one is set.
    for (n, preset) in screens::presets::on_desk(panel).iter().enumerate() {
        let title = screens::presets::shortcut_title(&preset.name);
        add(&title, &format!("preset:{}", preset.id), preset.hotkey.as_ref(), PRESET_SLOT + n, displays);
    }
    windows(keys, &mut add);
    let zones = (Section::Zones, Group::Zones);
    add(title("next_zone"), "next_zone", keys.next_zone.as_ref(), 2, zones);
    add(title("prev_zone"), "prev_zone", keys.prev_zone.as_ref(), 3, zones);
    // One row for each workspace on this desk, then the capture shortcut.
    let on_desk = workspaces::on_desk(panel);
    let section = (Section::Workspaces, Group::Workspaces);
    for (i, ws) in on_desk.iter().enumerate() {
        add(&ws.name, &format!("workspace:{}", ws.id), ws.hotkey.as_ref(), 20 + i, section);
    }
    add(title("capture_workspace"), "capture_workspace", keys.capture_workspace.as_ref(), 4, section);
    // Slots past the other workspace rows, which stop before 100.
    for (n, combo) in keys.add_to_workspace().into_iter().enumerate() {
        let action = format!("add_to_{}", n + 1);
        add(title(&action), &action, combo, 1000 + n, section);
    }
    add(title("snap_back"), "snap_back", keys.snap_back.as_ref(), 20 + on_desk.len(), section);
    add(title("quick_save"), "quick_save", keys.quick_save.as_ref(), 21 + on_desk.len(), section);
    add(title("switch_back"), "switch_back", keys.switch_back.as_ref(), 22 + on_desk.len(), section);
    add(
        title("minimize_workspace"),
        "minimize_workspace",
        keys.minimize_workspace.as_ref(),
        23 + on_desk.len(),
        section,
    );
    add(title("close_workspace"), "close_workspace", keys.close_workspace.as_ref(), 24 + on_desk.len(), section);
    add(title("workspace_next"), "workspace_next", keys.workspace_next.as_ref(), 1010, section);
    add(title("workspace_prev"), "workspace_prev", keys.workspace_prev.as_ref(), 1011, section);
    add(title("add_to_next"), "add_to_next", keys.add_to_next.as_ref(), 1012, section);
    add(title("add_to_prev"), "add_to_prev", keys.add_to_prev.as_ref(), 1013, section);
    suggest_numbered(&mut out);
    out
}

/// Workspaces and "Add window to workspace" are numbered, so their suggested keys are too.
/// Next and previous, switching or moving, have none.
fn suggest_numbered(out: &mut [Item]) {
    for (n, item) in out.iter_mut().filter(|i| i.action.starts_with("workspace:")).enumerate() {
        item.preferred = (n < 9).then(|| format!("Ctrl+Shift+Alt+{}", n + 1));
    }
    for item in out {
        if let Some(n) = item.action.strip_prefix("add_to_").filter(|n| n.chars().all(|c| c.is_ascii_digit())) {
            item.preferred = Some(format!("Shift+Win+Alt+{n}"));
        }
    }
}

/// The Windows section's rows. Slots far past the workspace rows, which count up from 20.
fn windows(keys: &Hotkeys, add: &mut impl FnMut(&str, &str, Option<&String>, usize, (Section, Group))) {
    let at = |group| (Section::Windows, group);
    for (i, (verb, dir, combo)) in keys.directional().into_iter().enumerate() {
        let action = format!("{verb}_{dir}");
        add(title(&action), &action, combo, 5 + i, at(Group::SwapAndFocus));
    }
    add(title("focus_only"), "focus_only", keys.focus_only.as_ref(), 910, at(Group::SwapAndFocus));
    add(title("spotlight"), "spotlight", keys.spotlight.as_ref(), 911, at(Group::SwapAndFocus));
    let sizes = at(Group::Sizes);
    add(title("grow"), "grow", keys.grow.as_ref(), 900, sizes);
    add(title("shrink"), "shrink", keys.shrink.as_ref(), 901, sizes);
    add(title("priority"), "priority", keys.priority.as_ref(), 902, sizes);
    add(title("tile_screen"), "tile_screen", keys.tile_screen.as_ref(), 920, sizes);
    add(title("quick_layout"), "quick_layout", keys.quick_layout.as_ref(), 930, sizes);
    add(title("divider_menu"), "divider_menu", keys.divider_menu.as_ref(), 940, sizes);
    add(title("fit_group"), "fit_group", keys.fit_group.as_ref(), 960, sizes);
    let stacks = at(Group::Stacks);
    add(title("stack_next"), "stack_next", keys.stack_next.as_ref(), 970, stacks);
    add(title("stack_prev"), "stack_prev", keys.stack_prev.as_ref(), 971, stacks);
    add(title("cycle_next"), "cycle_next", keys.cycle_next.as_ref(), 972, stacks);
    add(title("cycle_prev"), "cycle_prev", keys.cycle_prev.as_ref(), 973, stacks);
    add(title("float_tile"), "float_tile", keys.float_tile.as_ref(), 980, sizes);
    add(title("free_tiling"), "free_tiling", keys.free_tiling.as_ref(), 981, sizes);
    add(title("next_layout"), "next_layout", keys.next_layout.as_ref(), 982, sizes);
    add(title("fill_screen"), "fill_screen", keys.fill_screen.as_ref(), 983, sizes);
    add(title("overview"), "overview", keys.overview.as_ref(), 990, stacks);
    add(title("show_shortcuts"), "show_shortcuts", keys.show_shortcuts.as_ref(), 999, stacks);
    add(title("rotate"), "rotate", keys.rotate.as_ref(), 991, sizes);
    add(title("rotate_screens"), "rotate_screens", keys.rotate_screens.as_ref(), 998, sizes);
    add(title("reset_sizes"), "reset_sizes", keys.reset_sizes.as_ref(), 992, sizes);
    let scrolling = at(Group::Scrolling);
    add(title("scroll_left"), "scroll_left", keys.scroll_left.as_ref(), 993, scrolling);
    add(title("scroll_right"), "scroll_right", keys.scroll_right.as_ref(), 994, scrolling);
    add(title("column_left"), "column_left", keys.column_left.as_ref(), 995, scrolling);
    add(title("column_right"), "column_right", keys.column_right.as_ref(), 996, scrolling);
    add(title("column_width"), "column_width", keys.column_width.as_ref(), 997, scrolling);
    let pins = at(Group::Pins);
    add(title("pin_top"), "pin_top", keys.pin_top.as_ref(), 17, pins);
    add(title("pin_sticky"), "pin_sticky", keys.pin_sticky.as_ref(), 18, pins);
    add(title("release_all"), "release_all", keys.release_all.as_ref(), 19, pins);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, combo: Option<&str>) -> Item {
        Item {
            title: title.into(),
            action: "x".into(),
            combo: combo.map(String::from),
            slot: 0,
            section: Section::Windows,
            group: Group::Sizes,
            preferred: None,
        }
    }

    #[test]
    fn a_filter_matches_the_name_or_the_key_names() {
        let it = item("Spotlight", Some("Ctrl+Shift+Alt+L"));
        assert!(it.matches("spot"));
        assert!(it.matches("alt l"));
        assert!(it.matches("  CTRL+shift "));
        assert!(!it.matches("alt k"));
        assert!(!item("Spotlight", None).matches("alt"));
        assert!(it.matches(""));
    }

    #[test]
    fn a_mouse_button_is_found_as_the_page_shows_it() {
        let it = item("Spotlight", Some("Ctrl+Alt+Mouse4"));
        assert!(it.matches("mouse 4"));
        assert!(it.matches("ctrl+mouse4"));
        assert!(!it.matches("mouse 5"));
        assert!(item("Spotlight", Some("Alt+MiddleMouse")).matches("middle mouse"));
    }

    #[test]
    fn next_and_previous_have_no_suggested_key() {
        let mut items: Vec<Item> = ["add_to_3", "workspace_next", "workspace_prev", "add_to_next", "add_to_prev"]
            .into_iter()
            .map(|action| Item { action: action.into(), ..item("Row", None) })
            .collect();
        suggest_numbered(&mut items);
        assert_eq!(items[0].preferred.as_deref(), Some("Shift+Win+Alt+3"));
        assert!(items[1..].iter().all(|i| i.preferred.is_none()));
    }

    #[test]
    fn no_suggested_key_is_a_default_key_or_another_suggested_key() {
        let defaults = serde_json::to_value(seam::config::Hotkeys::default()).unwrap();
        let defaults: Vec<_> =
            defaults.as_object().unwrap().values().filter_map(|v| seam::hotkey::parse(v.as_str()?)).collect();
        let suggested: Vec<_> = PREFERRED.iter().map(|(_, keys)| seam::hotkey::parse(keys).unwrap()).collect();
        for (i, keys) in suggested.iter().enumerate() {
            assert!(!defaults.contains(keys), "{} is a default key", PREFERRED[i].1);
            assert_eq!(suggested.iter().filter(|k| *k == keys).count(), 1, "{} is suggested twice", PREFERRED[i].1);
        }
    }

    #[test]
    fn locate_has_a_suggested_key_that_is_a_key_seam_reads() {
        let keys = PREFERRED.iter().find(|(action, _)| *action == "locate").map(|(_, keys)| *keys);
        assert!(keys.and_then(seam::hotkey::parse).is_some());
    }

    #[test]
    fn every_suggested_key_is_a_key_seam_reads_for_an_action_with_a_title() {
        for (action, keys) in PREFERRED {
            assert!(seam::hotkey::parse(keys).is_some(), "{action}");
            assert!(names::title(action).is_some(), "{action}");
        }
    }

    #[test]
    fn pointer_wrap_suggests_a_key_no_default_or_other_suggestion_holds() {
        let wrap =
            PREFERRED.iter().find(|(action, _)| *action == "pointer_wrap").and_then(|(_, k)| seam::hotkey::parse(k));
        assert!(wrap.is_some());
        let others = PREFERRED.iter().filter(|(action, _)| *action != "pointer_wrap").map(|(_, k)| *k);
        let defaults = serde_json::to_value(Hotkeys::default()).unwrap();
        let defaults = defaults.as_object().unwrap().values().filter_map(|v| v.as_str()).collect::<Vec<_>>();
        for keys in others.chain(defaults) {
            assert_ne!(seam::hotkey::parse(keys), wrap, "{keys}");
        }
        assert!(super::super::clash::conflict("Ctrl+Shift+Alt+E", "pointer_wrap", &[]).is_none());
    }

    #[test]
    fn the_cycle_keys_have_suggested_keys_of_their_own_that_seam_reads() {
        let of = |name: &str| PREFERRED.iter().find(|(action, _)| *action == name).map(|(_, keys)| *keys);
        let (next, prev) = (of("cycle_next"), of("cycle_prev"));
        assert!(next.and_then(seam::hotkey::parse).is_some() && prev.and_then(seam::hotkey::parse).is_some());
        assert_ne!(next, prev);
        assert_eq!(PREFERRED.iter().filter(|(_, keys)| Some(*keys) == next || Some(*keys) == prev).count(), 2);
    }

    #[test]
    fn a_key_name_has_to_match_whole() {
        assert!(!item("Move", Some("Win+Left")).matches("lef"));
        assert!(item("Move", Some("Win+Left")).matches("win left"));
    }
}
