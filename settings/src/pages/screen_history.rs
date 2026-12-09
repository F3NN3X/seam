//! Screens › Recent changes: the last display changes Seam made, and a way to put one back. The
//! tray keeps the list and says which of them can be put back now.

use super::screens;
use crate::panel::{Panel, error_text, refusal};
use crate::theme::palette;
use crate::theme::tokens;
use crate::ui::{self, Row};
use gpui_kit::component::WindowExt;
use gpui_kit::*;
use seam::display::ScreenView;
use seam::display::history::{Entry, Source, Value};
use serde_json::{Value as Json, json};
use std::time::{SystemTime, UNIX_EPOCH};

/// The row that opens the list, and its key.
pub const TITLE: &str = "Recent changes";

/// The line under the open list: a slider or a schedule step makes a write for each move.
const BRIGHTNESS_NOT_LISTED: &str = "Brightness changes aren't listed";

/// A change in the list, and whether it can be put back now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub entry: Entry,
    pub revert: bool,
}

/// What `display.history` answered, newest first. An entry this version can't read is left out.
fn parse(answer: &Json) -> Vec<Change> {
    let list = answer["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
    let entry = |v: &Json| {
        let revert = v["revert"].as_bool().unwrap_or(false);
        serde_json::from_value::<Entry>(v.clone()).ok().map(|entry| Change { entry, revert })
    };
    list.iter().filter_map(entry).collect()
}

/// Load the list from the tray, which reads the screens to say what can be put back.
pub fn refresh(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.history", json!({}), window, cx, |panel, result, _, cx| {
        let Some(changes) = result.ok().map(|v| parse(&v)) else { return };
        if panel.display_history != changes {
            panel.display_history = changes;
            cx.notify();
        }
    });
}

fn size(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

/// "screen 2", for the screen with this id, or "another screen" when it isn't one now.
fn screen_named(id: &str, screens: &[ScreenView]) -> String {
    match screens.iter().find(|s| s.id.eq_ignore_ascii_case(id)) {
        Some(s) => format!("screen {}", s.number),
        None => "another screen".to_string(),
    }
}

fn shown_file(file: &str) -> &str {
    if file.is_empty() { "Windows default" } else { file }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// What a value is, for the end of a line.
fn shown(value: &Value, screens: &[ScreenView]) -> String {
    match value {
        Value::Mode { width, height, hz } => format!("{} at {hz} Hz", size(*width, *height)),
        Value::Rotation { degrees } => screens::orientation(*degrees).to_string(),
        Value::Scale { percent } => format!("{percent}%"),
        Value::Hdr { on } | Value::Active { on } => on_off(*on).to_string(),
        Value::Main { id } => screen_named(id, screens),
        Value::Profile { file } if file.is_empty() => "Windows default".to_string(),
        Value::Profile { file } => file.clone(),
    }
}

/// The change, with the value before and after: "Resolution 2560 × 1440 → 3840 × 2160".
pub fn describe(entry: &Entry, screens: &[ScreenView]) -> String {
    match (&entry.before, &entry.after) {
        (Value::Mode { width: w, height: h, hz: r }, Value::Mode { width, height, hz }) => {
            if (w, h) == (width, height) {
                format!("Refresh rate {r} Hz → {hz} Hz")
            } else if r == hz {
                format!("Resolution {} → {}", size(*w, *h), size(*width, *height))
            } else {
                format!("Resolution {} at {r} Hz → {} at {hz} Hz", size(*w, *h), size(*width, *height))
            }
        }
        (Value::Active { on }, _) => format!("Screen turned {}", on_off(!*on)),
        (_, Value::Main { id }) => format!("Main screen moved to {}", screen_named(id, screens)),
        (before, after) => {
            let name = match after {
                Value::Rotation { .. } => "Orientation",
                Value::Scale { .. } => "Scale",
                Value::Hdr { .. } => "HDR",
                Value::Main { .. } => "Main screen",
                Value::Profile { .. } => "Color profile",
                Value::Mode { .. } | Value::Active { .. } => "Change",
            };
            format!("{name} {} → {}", shown(before, screens), shown(after, screens))
        }
    }
}

/// "2 min ago".
fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "just now".to_string(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86_400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}

/// What the closed row says: "Last: Scale 125% on screen 1, 2 min ago".
pub fn last_line(entry: &Entry, now: u64) -> String {
    let when = ago(now.saturating_sub(entry.at));
    let screen = format!("screen {}", entry.number);
    let what = match (&entry.before, &entry.after) {
        (Value::Mode { width: w, height: h, .. }, Value::Mode { width, height, hz }) if (w, h) == (width, height) => {
            format!("Refresh rate {hz} Hz on {screen}")
        }
        (_, Value::Mode { width, height, .. }) => format!("Resolution {} on {screen}", size(*width, *height)),
        (_, Value::Rotation { degrees }) => format!("Orientation {} on {screen}", screens::orientation(*degrees)),
        (_, Value::Scale { percent }) => format!("Scale {percent}% on {screen}"),
        (_, Value::Hdr { on }) => format!("HDR {} on {screen}", on_off(*on)),
        (_, Value::Active { on }) => format!("{} turned {}", capital(&screen), on_off(*on)),
        (_, Value::Main { .. }) => format!("{} made main", capital(&screen)),
        (_, Value::Profile { file }) => format!("Color profile {} on {screen}", shown_file(file)),
    };
    format!("Last: {what}, {when}")
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Where it happened: "screen 1, from Screens, 21:04".
fn source_name(source: Source) -> &'static str {
    match source {
        Source::Screens => "Screens",
        Source::Workspace => "a workspace",
        Source::Desk => "a desk connecting",
        Source::Preset => "a preset",
        Source::Undo => "Undo",
        Source::Reset => "Reset screens",
        Source::Revert => "Undo changes",
        Source::History => "Recent changes",
    }
}

/// "Screen 1, from Screens, 21:04". Another day than today has its date before the time.
pub fn where_line(entry: &Entry, now: u64) -> String {
    let screen = match entry.number {
        0 => "A screen".to_string(),
        n => format!("Screen {n}"),
    };
    let time = match (seam::winutil::local_clock(entry.at), seam::winutil::local_date(entry.at)) {
        (Some((hour, minute)), date) => {
            let clock = format!("{hour:02}:{minute:02}");
            match date.filter(|d| seam::winutil::local_date(now).is_some_and(|today| today != *d)) {
                Some(date) => format!("{}, {clock}", seam::locale::month_day_local(date)),
                None => clock,
            }
        }
        _ => String::new(),
    };
    format!("{screen}, from {}, {time}", source_name(entry.source))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Ask the tray to put an entry's before value back. A risky one waits in the Keep dialog.
fn revert(panel: &Panel, id: u64, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.history.revert", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Screen not changed", &error_text(&e)), cx);
        }
        screens::refresh(panel, window, cx);
    });
}

/// The rows at the bottom of Screens: "Recent changes", and under it the list while it is open.
pub fn rows(panel: &mut Panel, view: &Entity<Panel>, window: &mut Window, cx: &mut Context<Panel>) -> Vec<Row> {
    let p = palette(cx);
    let open = panel.disclosure_open(TITLE, &[]);
    let now = unix_now();
    let about = match panel.display_history.first() {
        Some(last) => last_line(&last.entry, now),
        None => "Nothing has changed yet".to_string(),
    };
    let toggle = {
        let view = view.clone();
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| {
                panel.toggle_disclosure(TITLE);
                cx.notify();
            })
        }
    };
    let mut rows = vec![ui::disclosure_row("recent-changes", TITLE, about, open, window, cx, toggle)];
    if !open {
        return rows;
    }
    for change in &panel.display_history {
        let entry = &change.entry;
        let control = match change.revert {
            true => {
                let (view, id) = (view.clone(), entry.id);
                ui::secondary(format!("history-revert-{id}"), "Revert", cx)
                    .on_click(move |_, window, cx| view.update(cx, |panel, cx| revert(panel, id, window, cx)))
                    .into_any_element()
            }
            false => div().into_any_element(),
        };
        let title = describe(entry, &panel.display);
        rows.push(ui::row(title, Some(where_line(entry, now).into()), control, p));
    }
    let caption =
        div().px(px(tokens::SPACE_16)).py(px(tokens::SPACE_8)).child(ui::description(BRIGHTNESS_NOT_LISTED, p));
    rows.push(caption.into_any_element().into());
    rows
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring the UI kit's `test` macro over the standard one.
    use super::{Json, ago, describe, last_line, parse, where_line};
    use seam::display::history::{Entry, Source, Value};
    use seam::display::{ModeNow, ScaleView, ScreenView};
    use serde_json::json;

    fn entry(before: Value, after: Value) -> Entry {
        Entry {
            id: 1,
            at: 1_000,
            screen: "a".into(),
            number: 1,
            name: "A".into(),
            source: Source::Screens,
            before,
            after,
        }
    }

    fn screen(number: u32, id: &str) -> ScreenView {
        ScreenView {
            edid: None,
            id: id.into(),
            key: id.into(),
            number,
            name: "A".into(),
            primary: false,
            active: true,
            mode: Some(ModeNow { width: 1, height: 1, hz: 60 }),
            resolutions: Vec::new(),
            recommended: None,
            rotation: 0,
            scale: Some(ScaleView { current: 100, recommended: 100, offered: vec![100] }),
            hdr: None,
        }
    }

    #[test]
    fn a_change_is_said_with_what_it_was_and_what_it_became() {
        let mode = |w, h, hz| Value::Mode { width: w, height: h, hz };
        let size = entry(mode(2560, 1440, 60), mode(3840, 2160, 60));
        assert_eq!(describe(&size, &[]), "Resolution 2560 × 1440 → 3840 × 2160");
        let rate = entry(mode(2560, 1440, 60), mode(2560, 1440, 144));
        assert_eq!(describe(&rate, &[]), "Refresh rate 60 Hz → 144 Hz");
        let both = entry(mode(2560, 1440, 60), mode(3840, 2160, 144));
        assert_eq!(describe(&both, &[]), "Resolution 2560 × 1440 at 60 Hz → 3840 × 2160 at 144 Hz");
    }

    #[test]
    fn a_change_that_isnt_a_mode_is_said_the_same_way() {
        let scale = entry(Value::Scale { percent: 100 }, Value::Scale { percent: 125 });
        assert_eq!(describe(&scale, &[]), "Scale 100% → 125%");
        let hdr = entry(Value::Hdr { on: false }, Value::Hdr { on: true });
        assert_eq!(describe(&hdr, &[]), "HDR off → on");
        let turn = entry(Value::Rotation { degrees: 0 }, Value::Rotation { degrees: 90 });
        assert_eq!(describe(&turn, &[]), "Orientation Landscape → Portrait");
        let off = entry(Value::Active { on: true }, Value::Active { on: false });
        assert_eq!(describe(&off, &[]), "Screen turned off");
    }

    #[test]
    fn a_new_main_screen_is_named_by_its_number() {
        let main = entry(Value::Main { id: "b".into() }, Value::Main { id: "a".into() });
        assert_eq!(describe(&main, &[screen(1, "a"), screen(2, "b")]), "Main screen moved to screen 1");
        assert_eq!(describe(&main, &[]), "Main screen moved to another screen");
        let profile = entry(Value::Profile { file: String::new() }, Value::Profile { file: "B.icc".into() });
        assert_eq!(describe(&profile, &[]), "Color profile Windows default → B.icc");
        assert_eq!(last_line(&profile, 1_030), "Last: Color profile B.icc on screen 1, just now");
    }

    #[test]
    fn the_closed_row_says_the_last_change_and_how_long_ago() {
        let scale = entry(Value::Scale { percent: 100 }, Value::Scale { percent: 125 });
        assert_eq!(last_line(&scale, 1_000 + 130), "Last: Scale 125% on screen 1, 2 min ago");
        let off = entry(Value::Active { on: true }, Value::Active { on: false });
        assert_eq!(last_line(&off, 1_030), "Last: Screen 1 turned off, just now");
        let main = entry(Value::Main { id: "b".into() }, Value::Main { id: "a".into() });
        assert_eq!(last_line(&main, 1_000 + 7_300), "Last: Screen 1 made main, 2 h ago");
    }

    #[test]
    fn time_since_is_said_in_the_largest_whole_unit() {
        assert_eq!(ago(0), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1 min ago");
        assert_eq!(ago(3_599), "59 min ago");
        assert_eq!(ago(3_600), "1 h ago");
        assert_eq!(ago(86_400 * 3), "3 d ago");
    }

    #[test]
    fn the_second_line_names_the_screen_and_where_it_came_from() {
        let mut e = entry(Value::Scale { percent: 100 }, Value::Scale { percent: 125 });
        // The time depends on the zone the test runs in; the rest doesn't.
        let line = where_line(&e, e.at);
        assert!(line.starts_with("Screen 1, from Screens, "), "{line}");
        e.number = 0;
        e.source = Source::Desk;
        assert!(where_line(&e, e.at).starts_with("A screen, from a desk connecting, "));
    }

    #[test]
    fn what_the_tray_answers_is_read_and_what_it_cant_be_is_left_out() {
        let good: Json = serde_json::from_str(
            r#"{"id":2,"at":5,"screen":"a","number":1,"name":"A","source":"screens","revert":true,
                "before":{"kind":"scale","percent":100},"after":{"kind":"scale","percent":125}}"#,
        )
        .unwrap();
        let newer: Json = serde_json::from_str(r#"{"id":3,"source":"a source this version lacks"}"#).unwrap();
        let list = parse(&json!({ "entries": [good, newer] }));
        assert_eq!(list.len(), 1);
        assert!(list[0].revert);
        assert_eq!(list[0].entry.after, Value::Scale { percent: 125 });
        assert!(parse(&json!({})).is_empty());
    }
}
