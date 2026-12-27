//! The cheat sheet of Seam's own shortcuts: which are set, in the Shortcuts page's sections,
//! each as a title and its keys, and how they flow into columns to fit a screen. The
//! window that draws it is `sheet_win`'s.

use crate::shortcut_names::Section;

/// What the window is called, for a screen reader.
pub const NAME: &str = "Seam shortcuts";

/// What it says when no shortcut is set.
pub const EMPTY: &str = "No shortcuts are set. Set them on the Shortcuts page";

/// What it says when shortcuts are set but none is registered now: Seam is paused or stepping
/// aside, or other apps hold the keys.
pub const IDLE: &str = "None of Seam's shortcuts are on right now";

/// How long it takes to fade in, with Animation effects on.
pub const FADE_MS: u32 = 150;

/// One shortcut that is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    /// Its keys one by one, "Ctrl", "Shift", "K".
    pub keys: Vec<String>,
}

/// A section's shortcuts that are set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub section: Section,
    pub rows: Vec<Row>,
}

/// One shortcut as Seam registers it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub section: Section,
    /// Where the Shortcuts page puts it, from `shortcut_names::rank`.
    pub rank: usize,
    /// Its action, which tells two shortcuts apart whatever they are called.
    pub action: String,
    pub title: String,
    pub combo: Option<String>,
}

/// The shortcuts that are set, in the sections' order and each section's as the page lists
/// them. One with no combo is left out, and so is a second registration of an action.
pub fn groups(set: &[Entry]) -> Vec<Group> {
    let mut sorted: Vec<&Entry> = set.iter().collect();
    sorted.sort_by_key(|e| e.rank);
    let mut seen: Vec<&str> = Vec::new();
    Section::ALL
        .into_iter()
        .filter_map(|section| {
            let rows: Vec<Row> = sorted
                .iter()
                .filter(|e| e.section == section)
                .filter_map(|e| {
                    let keys: Vec<String> = (e.combo.as_deref()?.split('+'))
                        .map(str::trim)
                        .filter(|k| !k.is_empty())
                        .map(|k| crate::hotkey::key_name(k).to_string())
                        .collect();
                    let new = !seen.contains(&e.action.as_str());
                    seen.push(&e.action);
                    (new && !keys.is_empty()).then(|| Row { title: e.title.clone(), keys })
                })
                .collect();
            (!rows.is_empty()).then_some(Group { section, rows })
        })
        .collect()
}

/// The width of a column: what its widest row needs, never more than `room`, so the sheet
/// fits the screen however long a title is.
pub fn column_width(natural: i32, room: i32) -> i32 {
    natural.min(room).max(1)
}

/// What a row's title gets of a column of `column` pixels, once its keys and the gap after
/// the title are placed. The title gives way first, down to nothing; keys wider than the whole column still overrun it.
pub fn title_room(column: i32, keys: i32, gap: i32) -> i32 {
    (column - keys - gap).max(0)
}

/// What a column holds, from `heights` of the blocks in order and whether each is a section's
/// heading: indexes, a column at most `limit` tall unless one block is taller itself. A
/// heading never ends a column, so it always sits over its first row.
pub fn columns(heights: &[(i32, bool)], limit: i32) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0;
    for (i, &(h, heading)) in heights.iter().enumerate() {
        // A heading and the row under it go together.
        let need = if heading { h + heights.get(i + 1).map_or(0, |next| next.0) } else { h };
        let column = out.last_mut().expect("a column always exists");
        if !column.is_empty() && used + need > limit {
            out.push(Vec::new());
            used = 0;
        }
        used += h;
        out.last_mut().expect("a column always exists").push(i);
    }
    out
}

/// The window's opacity 0 to 255, `elapsed` ms into its fade of `FADE_MS`.
pub fn alpha(elapsed: u32) -> u8 {
    (elapsed.min(FADE_MS) * 255 / FADE_MS) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(s: Section, rank: usize, action: &str, title: &str, combo: Option<&str>) -> Entry {
        Entry { section: s, rank, action: action.into(), title: title.into(), combo: combo.map(String::from) }
    }

    #[test]
    fn only_shortcuts_that_are_set_are_listed_in_the_pages_order() {
        let all = [
            set(Section::Workspaces, 9, "capture_workspace", "Capture current windows", Some("Ctrl+Shift+Alt+C")),
            set(Section::Displays, 2, "pause_seam", "Pause Seam", None),
            set(Section::Windows, 6, "spotlight", "Spotlight", Some("Ctrl+Shift+Alt+S")),
            set(Section::Windows, 5, "move_left", "Move window left", Some("Ctrl+Alt+Left")),
            set(Section::Displays, 3, "jump", "Jump to a screen", Some("Win+Shift+D")),
        ];
        let got = groups(&all);
        let sections: Vec<Section> = got.iter().map(|g| g.section).collect();
        assert_eq!(sections, [Section::Displays, Section::Windows, Section::Workspaces]);
        assert_eq!(
            got[0].rows,
            [Row { title: "Jump to a screen".into(), keys: vec!["Win".into(), "Shift".into(), "D".into()] }]
        );
        let titles: Vec<&str> = got[1].rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["Move window left", "Spotlight"]);
    }

    #[test]
    fn a_mouse_button_is_named_as_people_read_it() {
        let got = groups(&[set(Section::Displays, 3, "jump", "Jump to a screen", Some("Ctrl+Alt+Mouse4"))]);
        assert_eq!(got[0].rows[0].keys, ["Ctrl", "Alt", "Mouse 4"]);
    }

    #[test]
    fn none_set_gives_no_groups() {
        assert!(groups(&[]).is_empty());
        assert!(groups(&[set(Section::Zones, 0, "next_zone", "Move window to next zone", None)]).is_empty());
        assert!(groups(&[set(Section::Zones, 0, "next_zone", "Move window to next zone", Some(""))]).is_empty());
    }

    #[test]
    fn rotate_listed_twice_shows_once_but_a_workspace_named_like_a_shortcut_shows() {
        let all = [
            set(Section::Windows, 7, "rotate", "Rotate windows", Some("Ctrl+Alt+R")),
            set(Section::Windows, 7, "rotate", "Rotate windows", Some("Ctrl+Alt+Shift+R")),
            set(Section::Windows, 6, "spotlight", "Spotlight", Some("Ctrl+Alt+S")),
            set(Section::Windows, 8, "workspace:a", "Spotlight", Some("Ctrl+Alt+1")),
        ];
        assert_eq!(groups(&all)[0].rows.len(), 3);
    }

    #[test]
    fn a_long_title_in_a_narrow_screen_gives_way_and_the_keys_stay() {
        // A 1000 px row on a screen with room for 300 px a column.
        let column = column_width(1000, 300);
        assert_eq!(column, 300);
        assert_eq!(title_room(column, 120, 24), 156);
        assert_eq!(title_room(100, 200, 24), 0);
        assert_eq!(column_width(200, 300), 200);
    }

    #[test]
    fn blocks_fill_a_column_and_then_start_the_next() {
        let rows = [(10, false), (10, false), (10, false), (10, false), (10, false)];
        assert_eq!(columns(&rows, 30), [vec![0, 1, 2], vec![3, 4]]);
        assert_eq!(columns(&rows, 100), [vec![0, 1, 2, 3, 4]]);
        assert_eq!(columns(&[], 30), [Vec::<usize>::new()]);
    }

    #[test]
    fn a_heading_never_ends_a_column() {
        let blocks = [(10, false), (10, false), (12, true), (10, false)];
        assert_eq!(columns(&blocks, 30), [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn a_block_taller_than_the_limit_still_gets_a_column() {
        assert_eq!(columns(&[(50, false), (50, false)], 30), [vec![0], vec![1]]);
    }

    #[test]
    fn the_fade_runs_from_clear_to_whole() {
        assert_eq!(alpha(0), 0);
        assert_eq!(alpha(FADE_MS / 2), 127);
        assert_eq!(alpha(FADE_MS), 255);
        assert_eq!(alpha(10_000), 255);
    }
}
