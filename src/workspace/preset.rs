//! Display presets: a desk's named sets of the screens' display settings, which are applied on
//! their own, without switching workspaces. A preset keeps exactly what a workspace's display
//! settings keep, and is applied by the same code. Like them it stays on this PC.

use super::display::{DisplaySettings, Item, Keep, Report, SavedScreen};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most presets a desk keeps: each can have a shortcut, and the tray has 64 ids for them.
pub const MAX_PRESETS: usize = 64;

/// What a preset saves: every line of the checklist but the monitor controls, which are slow to
/// read and write over DDC/CI.
pub const PRESET_KEEPS: [Keep; 7] =
    [Keep::Primary, Keep::Mode, Keep::Rotation, Keep::Scale, Keep::Hdr, Keep::ColorProfile, Keep::Brightness];

/// One preset of a desk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayPreset {
    pub id: String,
    pub name: String,
    pub settings: DisplaySettings,
    /// Its shortcut, bound like a workspace's. None by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
}

impl DisplayPreset {
    /// The settings an apply puts on the screens: what the preset saved, switched on, the way a
    /// switch to a workspace that sets its screens has them. Never "when these screens connect".
    pub fn to_apply(&self) -> DisplaySettings {
        DisplaySettings { on: true, on_connect: false, ..self.settings.clone() }
    }
}

/// A new preset with an id and a name of its own among `list`.
pub fn new_preset(list: &[DisplayPreset], name: &str, settings: DisplaySettings) -> DisplayPreset {
    let ids: Vec<String> = list.iter().map(|p| p.id.clone()).collect();
    let names: Vec<String> = list.iter().map(|p| p.name.clone()).collect();
    DisplayPreset { id: super::new_id(&ids), name: super::unique_name(name, &names), settings, hotkey: None }
}

/// `list` with the preset `id` changed by `change`, or `None` when it has no such preset.
pub fn changed(
    list: &[DisplayPreset],
    id: &str,
    change: impl FnOnce(&mut DisplayPreset),
) -> Option<Vec<DisplayPreset>> {
    let at = list.iter().position(|p| p.id == id)?;
    let mut next = list.to_vec();
    change(&mut next[at]);
    Some(next)
}

/// `list` with the preset `id` read again: what was captured replaces what was saved for those
/// screens, screens that aren't connected stay, and the checklist is `PRESET_KEEPS`. `None` when
/// it has no such preset.
pub fn updated(
    list: &[DisplayPreset],
    id: &str,
    screens: &BTreeMap<String, SavedScreen>,
    saved_at: u64,
) -> Option<Vec<DisplayPreset>> {
    changed(list, id, |p| {
        p.settings.keeps = PRESET_KEEPS.to_vec();
        p.settings.screens.extend(screens.clone());
        p.settings.saved_at = saved_at;
    })
}

/// A preset the screens read could not set at all: the job was refused (a change waiting to be
/// kept, a busy worker, Seam quitting), which its report has as its one skipped item with no
/// screen and no key. The reason, or `None` for a report of an apply that ran.
pub fn refusal(report: &Report) -> Option<String> {
    match report.skipped.as_slice() {
        [only]
            if report.set.is_empty() && report.pending.is_empty() && only.screen.is_none() && only.key.is_empty() =>
        {
            Some(only.why.clone().unwrap_or_else(|| "Windows didn't say why".into()))
        }
        _ => None,
    }
}

/// The name `id` takes when renamed to `name`: one not in use by another preset.
pub fn renamed_to(list: &[DisplayPreset], id: &str, name: &str) -> String {
    let others: Vec<String> = list.iter().filter(|p| p.id != id).map(|p| p.name.clone()).collect();
    super::unique_name(name, &others)
}

/// `list` without the preset `id`.
pub fn without(list: &[DisplayPreset], id: &str) -> Vec<DisplayPreset> {
    list.iter().filter(|p| p.id != id).cloned().collect()
}

/// What a checklist line is called in a preset's second line.
fn word(keep: Keep) -> &'static str {
    match keep {
        Keep::Primary => "main screen",
        Keep::Mode => "mode",
        Keep::Rotation => "orientation",
        Keep::Scale => "scale",
        Keep::Hdr => "HDR",
        Keep::ColorProfile => "profile",
        Keep::Brightness => "brightness",
        Keep::Controls => "controls",
    }
}

/// Whether a saved screen holds something for this line of the checklist.
fn holds(keep: Keep, screen: &SavedScreen) -> bool {
    match keep {
        Keep::Primary => screen.primary.is_some(),
        Keep::Mode => screen.width.is_some(),
        Keep::Rotation => screen.rotation.is_some(),
        Keep::Scale => screen.scale.is_some(),
        Keep::Hdr => screen.hdr.is_some(),
        Keep::ColorProfile => screen.color_profile.is_some(),
        Keep::Brightness => screen.brightness.is_some(),
        Keep::Controls => !screen.vcp.is_empty(),
    }
}

/// The preset row's second line: how many screens and what it sets on them, like
/// "4 screens: mode, scale, HDR, profile, brightness".
pub fn summary(settings: &DisplaySettings) -> String {
    let count = settings.screens.len();
    let screens = match count {
        0 => return "No screens saved".into(),
        1 => "1 screen".to_string(),
        n => format!("{n} screens"),
    };
    let sets: Vec<&str> = super::display::ALL_KEEPS
        .into_iter()
        .filter(|k| settings.keeps(*k) && settings.screens.values().any(|s| holds(*k, s)))
        .map(word)
        .collect();
    if sets.is_empty() { screens } else { format!("{screens}: {}", sets.join(", ")) }
}

/// The first of `items` in words, and how many more there are: "Mode of screen 2: why, and 1 more".
fn first_of(items: &[Item]) -> Option<String> {
    let first = items.first()?;
    let mut what = first.what.chars();
    let what: String = what.next().map(|c| c.to_uppercase().chain(what).collect()).unwrap_or_default();
    let on = first.screen.map(|n| format!(" of screen {n}")).unwrap_or_default();
    let why = first.why.as_deref().unwrap_or("Windows didn't say why");
    let more = match items.len() - 1 {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    Some(format!("{what}{on}: {why}{more}"))
}

/// The notice for an apply: "Applied «Name»", and under it what was set, what waits to be kept and
/// what was skipped, with the first thing skipped and why.
pub fn applied(name: &str, report: &Report) -> (String, String) {
    let title = format!("Applied «{name}»");
    let counts =
        [(report.set.len(), "set"), (report.pending.len(), "waiting to be kept"), (report.skipped.len(), "skipped")];
    let counts: Vec<String> = counts.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
    let mut body = if counts.is_empty() { "Nothing needed changing".to_string() } else { counts.join(", ") };
    if let Some(problem) = first_of(&report.skipped) {
        body.push('\n');
        body.push_str(&problem);
    }
    (title, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn saved(f: impl FnOnce(&mut SavedScreen)) -> SavedScreen {
        let mut screen = SavedScreen::default();
        f(&mut screen);
        screen
    }

    fn settings(screens: &[SavedScreen]) -> DisplaySettings {
        let screens: BTreeMap<String, SavedScreen> =
            screens.iter().enumerate().map(|(i, s)| (format!("M{i}/1"), s.clone())).collect();
        DisplaySettings {
            keeps: vec![Keep::Mode, Keep::Scale, Keep::Hdr, Keep::ColorProfile, Keep::Brightness],
            screens,
            ..DisplaySettings::default()
        }
    }

    fn preset(id: &str, name: &str) -> DisplayPreset {
        DisplayPreset { id: id.into(), name: name.into(), ..DisplayPreset::default() }
    }

    #[test]
    fn the_second_line_counts_the_screens_and_names_what_they_set() {
        let full = saved(|s| {
            s.width = Some(2560);
            s.scale = Some(100);
            s.hdr = Some(true);
            s.color_profile = Some("a.icm".into());
            s.brightness = Some(40);
        });
        let four = settings(&[full.clone(), full.clone(), full.clone(), full]);
        assert_eq!(summary(&four), "4 screens: mode, scale, HDR, profile, brightness");
        // What no screen saved isn't claimed, and one screen is singular.
        let one = settings(&[saved(|s| s.hdr = Some(false))]);
        assert_eq!(summary(&one), "1 screen: HDR");
        // A line the checklist doesn't tick isn't claimed either.
        let mut unticked = settings(&[saved(|s| s.rotation = Some(90))]);
        unticked.keeps = vec![Keep::Mode];
        assert_eq!(summary(&unticked), "1 screen");
        assert_eq!(summary(&DisplaySettings::default()), "No screens saved");
    }

    #[test]
    fn an_apply_puts_on_what_the_preset_saved_and_never_on_connect() {
        let mut p = preset("ws_1", "Desk");
        p.settings = settings(&[saved(|s| s.hdr = Some(true))]);
        p.settings.on_connect = true;
        let set = p.to_apply();
        assert!(set.on && !set.on_connect);
        assert_eq!((set.keeps, set.screens), (p.settings.keeps, p.settings.screens));
    }

    #[test]
    fn a_new_preset_has_an_id_and_a_name_of_its_own_and_no_key() {
        let list = vec![preset("ws_0001", "Work")];
        let made = new_preset(&list, "work", DisplaySettings::default());
        assert_ne!(made.id, "ws_0001");
        assert_eq!(made.name, "work 2");
        assert!(made.hotkey.is_none());
    }

    #[test]
    fn edits_leave_the_other_presets_and_a_missing_id_changes_nothing() {
        let list = vec![preset("a", "One"), preset("b", "Two")];
        let keyed = changed(&list, "b", |p| p.hotkey = Some("Ctrl+1".into())).unwrap();
        assert_eq!((keyed[0].hotkey.clone(), keyed[1].hotkey.clone()), (None, Some("Ctrl+1".to_string())));
        assert!(changed(&list, "c", |p| p.name.clear()).is_none());
        assert_eq!(without(&list, "a"), vec![preset("b", "Two")]);
        // Renaming to its own name is fine, to another's gets a number.
        assert_eq!(renamed_to(&list, "a", "one"), "one");
        assert_eq!(renamed_to(&list, "a", "two"), "two 2");
    }

    fn item(screen: Option<u32>, what: &str, why: Option<&str>) -> Item {
        Item { screen, key: String::new(), what: what.into(), why: why.map(Into::into) }
    }

    #[test]
    fn a_preset_saves_everything_but_the_monitor_controls() {
        assert!(!PRESET_KEEPS.contains(&Keep::Controls));
        assert!(super::super::display::ALL_KEEPS.iter().all(|k| *k == Keep::Controls || PRESET_KEEPS.contains(k)));
        // Orientation is saved, and it waits to be kept like the mode does.
        assert!(PRESET_KEEPS.contains(&Keep::Rotation) && crate::display::Change::Rotation(90).risky());
    }

    #[test]
    fn an_update_merges_into_the_preset_and_keeps_screens_that_are_away() {
        let away = saved(|s| s.hdr = Some(true));
        let mut old = preset("a", "One");
        old.settings.keeps = vec![Keep::Mode];
        old.settings.screens.insert("AWAY/1".into(), away.clone());
        old.settings.screens.insert("HERE/1".into(), saved(|s| s.hdr = Some(false)));
        let list = vec![old, preset("b", "Two")];
        let read = BTreeMap::from([("HERE/1".to_string(), saved(|s| s.scale = Some(150)))]);
        let next = updated(&list, "a", &read, 77).unwrap();
        assert_eq!(next[0].settings.keeps, PRESET_KEEPS.to_vec());
        assert_eq!(next[0].settings.screens["AWAY/1"], away);
        assert_eq!(next[0].settings.screens["HERE/1"].scale, Some(150));
        assert_eq!((next[0].settings.saved_at, &next[1]), (77, &list[1]));
        assert!(updated(&list, "c", &read, 77).is_none());
    }

    #[test]
    fn a_refused_job_is_told_from_an_apply_that_ran() {
        let stopped = item(None, "screens", Some("Keep or undo the last change first"));
        let report = Report { skipped: vec![stopped.clone()], ..Report::default() };
        assert_eq!(refusal(&report).as_deref(), Some("Keep or undo the last change first"));
        // A screen that isn't connected has a key, so an apply that skipped only it did run.
        let away = Item { key: "M/1".into(), ..item(None, "screen", Some("That screen isn't connected")) };
        assert_eq!(refusal(&Report { skipped: vec![away], ..Report::default() }), None);
        // Something set, or a second skipped item, means it ran.
        let set = Report { set: vec![item(Some(1), "HDR", None)], skipped: vec![stopped.clone()], ..Report::default() };
        assert_eq!(refusal(&set), None);
        assert_eq!(refusal(&Report { skipped: vec![stopped.clone(), stopped], ..Report::default() }), None);
        assert_eq!(refusal(&Report::default()), None);
    }

    #[test]
    fn the_notice_counts_what_was_done_and_names_the_first_thing_skipped() {
        let report = Report {
            set: vec![item(Some(1), "HDR", None)],
            pending: vec![item(Some(1), "resolution and refresh rate", None)],
            skipped: vec![
                item(Some(2), "scale", Some("No")),
                item(None, "screen", Some("That screen isn't connected")),
            ],
        };
        let (title, body) = applied("Night", &report);
        assert_eq!(title, "Applied «Night»");
        assert_eq!(body, "1 set, 1 waiting to be kept, 2 skipped\nScale of screen 2: No, and 1 more");
        assert_eq!(applied("A", &Report::default()).1, "Nothing needed changing");
    }

    #[test]
    fn the_hotkey_is_left_out_while_none_and_an_older_preset_reads() {
        let p = preset("a", "One");
        assert!(serde_json::to_value(&p).unwrap().get("hotkey").is_none());
        let read: DisplayPreset = serde_json::from_value(json!({ "id": "a", "name": "One" })).unwrap();
        assert_eq!(read.settings, DisplaySettings::default());
    }
}
