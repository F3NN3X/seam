//! The last display changes Seam made, so one can be looked at and put back. Each is a screen's
//! mode, orientation, scale, HDR, whether it is in use, which one is main, or its color profile, with the value before
//! and after. It lives beside the marker, in the local app data folder, which doesn't roam: it
//! names this PC's screens.
//!
//! A screen's default color profile is in it too. Brightness isn't: a slider or a glide makes a
//! write for each step.

use super::{Change, ScreenView, marker};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Changes kept, the newest of them.
pub const KEEP: usize = 20;

pub const NOT_CONNECTED: &str = "That screen isn't connected";
pub const NOT_IN_USE: &str = "That screen isn't in use";
pub const ALREADY: &str = "Already as it was";
pub const NO_PROFILE: &str = "That color profile isn't on this screen any more";

/// What one change sets on a screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Value {
    Mode {
        width: u32,
        height: u32,
        hz: u32,
    },
    Rotation {
        degrees: u32,
    },
    Scale {
        percent: u32,
    },
    Hdr {
        on: bool,
    },
    /// The screen is in use, or off.
    Active {
        on: bool,
    },
    /// The main screen, by id.
    Main {
        id: String,
    },
    /// The screen's default color profile, by file name. Empty: it had none.
    Profile {
        file: String,
    },
}

/// What made the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The Screens page.
    Screens,
    /// A workspace's display settings, on a switch.
    Workspace,
    /// A desk's screens were plugged in.
    Desk,
    /// A display preset was applied.
    Preset,
    /// Undo, for a change that didn't wait to be kept.
    Undo,
    Reset,
    /// A change that waited was put back: by Undo changes, or when its 15 s were up.
    Revert,
    /// A change put back from this list.
    History,
}

/// A change as a write reports it, before it has a time and a place in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// The screen's id. For a new main screen, that screen.
    pub screen: String,
    pub before: Value,
    pub after: Value,
}

impl Draft {
    /// The change that undoes this one.
    pub fn undone(&self) -> Draft {
        Draft { screen: self.screen.clone(), before: self.after.clone(), after: self.before.clone() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Tells it from the others for a revert: one more than the newest before it.
    pub id: u64,
    /// Unix seconds.
    pub at: u64,
    pub screen: String,
    /// The screen's number then, from 1, and its name.
    pub number: u32,
    pub name: String,
    pub source: Source,
    pub before: Value,
    pub after: Value,
}

/// What puts `value` back on a screen: the screen it is for, if not the entry's own, and the change.
/// `None` for a color profile, which isn't a display change.
pub fn change_of(value: &Value) -> Option<(Option<&str>, Change)> {
    Some(match value {
        Value::Mode { width, height, hz } => (None, Change::Mode { width: *width, height: *height, hz: *hz }),
        Value::Rotation { degrees } => (None, Change::Rotation(*degrees)),
        Value::Scale { percent } => (None, Change::Scale(*percent)),
        Value::Hdr { on } => (None, Change::Hdr(*on)),
        Value::Active { on } => (None, Change::Active(*on)),
        Value::Main { id } => (Some(id), Change::Primary),
        Value::Profile { .. } => return None,
    })
}

/// The screen has this value now.
fn is_now(value: &Value, screen: &ScreenView) -> bool {
    match value {
        Value::Mode { width, height, hz } => {
            screen.mode.is_some_and(|m| (m.width, m.height, m.hz) == (*width, *height, *hz))
        }
        Value::Rotation { degrees } => screen.rotation == *degrees,
        Value::Scale { percent } => screen.scale.as_ref().is_some_and(|s| s.current == *percent),
        Value::Hdr { on } => screen.hdr == Some(*on),
        Value::Active { on } => screen.active == *on,
        Value::Main { .. } => screen.primary,
        Value::Profile { .. } => false,
    }
}

/// What a revert of `entry` does on the screens as they are: the screen and the change, or why not.
/// Not while a screen is gone, and not for a value that is already back.
pub fn plan(entry: &Entry, screens: &[ScreenView]) -> Result<(String, Change), &'static str> {
    let find = |id: &str| screens.iter().find(|s| s.id.eq_ignore_ascii_case(id));
    // A color profile goes back through `profile_plan`.
    let (other, change) = change_of(&entry.before).ok_or(NO_PROFILE)?;
    let own = find(&entry.screen).ok_or(NOT_CONNECTED)?;
    let target = match other {
        Some(id) => find(id).ok_or(NOT_CONNECTED)?,
        None => own,
    };
    // A screen that is off takes nothing but to be turned on.
    if !target.active && !matches!(entry.before, Value::Active { .. }) {
        return Err(NOT_IN_USE);
    }
    if is_now(&entry.before, target) {
        return Err(ALREADY);
    }
    Ok((target.id.clone(), change))
}

/// What a revert of a color profile entry does: the file to make the default again, or why not.
/// `default_now` is the screen's default (None: it has none), and `listed` the profiles it has.
pub fn profile_plan(
    entry: &Entry,
    connected: bool,
    default_now: Option<&str>,
    listed: &[String],
) -> Result<String, &'static str> {
    let Value::Profile { file } = &entry.before else { return Err(NO_PROFILE) };
    if !connected {
        return Err(NOT_CONNECTED);
    }
    if default_now.is_some_and(|now| now.eq_ignore_ascii_case(file)) {
        return Err(ALREADY);
    }
    // A screen that had none can't be given none back, and a profile taken off it is gone.
    if file.is_empty() || !listed.iter().any(|l| l.eq_ignore_ascii_case(file)) {
        return Err(NO_PROFILE);
    }
    Ok(file.clone())
}

/// The largest id: a client that reads JSON numbers as doubles keeps every digit below 2^53.
const MOST: u64 = (1 << 53) - 1;

/// The id of the next entry: milliseconds since 1970 times 1000 (about 1.7e15 now), and always
/// above `newest`, so ids stay unique and rise even when the file was lost and the list started
/// again. Never above `MOST`.
pub fn next_id(now_ms: u64, newest: u64) -> u64 {
    now_ms.saturating_mul(1000).max(newest + 1).min(MOST)
}

/// The list with `fresh` after it, numbered, and no more than `KEEP` of it, the newest.
pub fn push(mut entries: Vec<Entry>, fresh: Vec<Entry>, now_ms: u64) -> Vec<Entry> {
    for mut entry in fresh {
        entry.id = next_id(now_ms, entries.iter().map(|e| e.id).max().unwrap_or(0));
        entries.push(entry);
    }
    let extra = entries.len().saturating_sub(KEEP);
    entries.drain(..extra);
    entries
}

/// The list in a file's bytes.
pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

/// Where the list lives, beside the marker.
pub fn path() -> PathBuf {
    marker::beside("display-history.json")
}

/// The list on disk, oldest first. A file that can't be read is logged and read as empty.
pub fn read(path: &Path) -> Vec<Entry> {
    match std::fs::read(path) {
        Ok(bytes) => parse(&bytes).unwrap_or_else(|why| {
            crate::log::info!("display: the history of changes can't be read, starting it again: {why}");
            Vec::new()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            crate::log::info!("display: the history of changes can't be read, starting it again: {e}");
            Vec::new()
        }
    }
}

/// One at a time: a reset, a worker and the API can each add.
static FILE: Mutex<()> = Mutex::new(());

/// The changes made, newest first.
pub fn list() -> Vec<Entry> {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut entries = read(&path());
    entries.reverse();
    entries
}

/// The change with this id.
pub fn find(id: u64) -> Option<Entry> {
    list().into_iter().find(|e| e.id == id)
}

/// The number and name of a screen, as Line Up numbers them: those in use, then those that are off.
#[cfg(windows)]
fn label(id: &str) -> (u32, String) {
    let on = crate::monitors::enumerate();
    if let Some(i) = on.iter().position(|m| m.id.eq_ignore_ascii_case(id)) {
        return (i as u32 + 1, on[i].name.clone());
    }
    let off = crate::monitors::inactive();
    match off.iter().position(|(found, _)| found.eq_ignore_ascii_case(id)) {
        Some(i) => ((on.len() + i) as u32 + 1, off[i].1.clone()),
        None => (0, String::new()),
    }
}

/// Note changes made now by `source`, once each. A change that changed nothing isn't one.
#[cfg(windows)]
pub fn record(source: Source, drafts: &[Draft]) {
    let drafts: Vec<&Draft> = drafts.iter().filter(|d| d.before != d.after).collect();
    if drafts.is_empty() {
        return;
    }
    let at = marker::now();
    let fresh = drafts
        .into_iter()
        .map(|d| {
            let (number, name) = label(&d.screen);
            let (screen, before, after) = (d.screen.clone(), d.before.clone(), d.after.clone());
            Entry { id: 0, at, screen, number, name, source, before, after }
        })
        .collect();
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let path = path();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    let kept = push(read(&path), fresh, now_ms);
    match serde_json::to_string(&kept) {
        Ok(text) => {
            if let Err(why) = marker::write_text(&path, &text) {
                crate::log::info!("display: couldn't note the change: {why}");
            }
        }
        Err(why) => crate::log::info!("display: couldn't note the change: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{ModeNow, ScaleView};

    fn entry(id: u64, before: Value, after: Value) -> Entry {
        Entry { id, at: 100, screen: "a".into(), number: 1, name: "A".into(), source: Source::Screens, before, after }
    }

    fn screen(id: &str) -> ScreenView {
        ScreenView {
            edid: None,
            id: id.into(),
            key: id.into(),
            number: 1,
            name: "A".into(),
            primary: false,
            active: true,
            mode: Some(ModeNow { width: 3840, height: 2160, hz: 60 }),
            resolutions: Vec::new(),
            recommended: None,
            rotation: 0,
            scale: Some(ScaleView { current: 150, recommended: 150, offered: vec![100, 150] }),
            hdr: Some(false),
        }
    }

    const MODE: Value = Value::Mode { width: 2560, height: 1440, hz: 60 };

    #[test]
    fn the_list_keeps_the_newest_twenty_numbered_in_order() {
        let new = |n: u64| entry(0, Value::Scale { percent: 100 }, Value::Scale { percent: 100 + n as u32 });
        let mut list = Vec::new();
        for n in 0..25 {
            list = push(list, vec![new(n)], 5);
        }
        assert_eq!(list.len(), KEEP);
        // The same millisecond for all: each is still one above the one before.
        assert_eq!(list.first().map(|e| e.id), Some(5_005));
        assert_eq!(list.last().map(|e| e.id), Some(5_024));
        // Two at once are numbered one after the other.
        let two = push(Vec::new(), vec![new(1), new(2)], 5);
        assert_eq!(two.iter().map(|e| e.id).collect::<Vec<_>>(), [5_000, 5_001]);
    }

    #[test]
    fn ids_stay_unique_after_the_file_is_lost() {
        assert_eq!(next_id(1_700_000_000_000, 0), 1_700_000_000_000_000);
        // Milliseconds are 1.7e12 now, so the id is well under 2^53 (9.0e15).
        assert!(next_id(1_700_000_000_000, 0) < MOST / 4);
        assert_eq!(next_id(u64::MAX, 0), MOST);
        // A clock that went back never repeats or lowers an id.
        assert_eq!(next_id(1, 9_999), 10_000);
        let old = push(Vec::new(), vec![entry(0, MODE, Value::Hdr { on: true })], 1_000);
        let fresh = push(Vec::new(), vec![entry(0, MODE, Value::Hdr { on: true })], 2_000);
        assert_ne!(old[0].id, fresh[0].id);
    }

    #[test]
    fn a_color_profile_goes_back_only_while_the_screen_still_has_it() {
        let profile = |before: &str, after: &str| {
            entry(1, Value::Profile { file: before.into() }, Value::Profile { file: after.into() })
        };
        let listed = ["a.icm".to_string(), "B.icc".to_string()];
        let e = profile("a.icm", "B.icc");
        assert_eq!(profile_plan(&e, true, Some("B.icc"), &listed), Ok("a.icm".to_string()));
        assert_eq!(profile_plan(&e, false, Some("B.icc"), &listed), Err(NOT_CONNECTED));
        assert_eq!(profile_plan(&e, true, Some("A.ICM"), &listed), Err(ALREADY));
        // Taken off the screen or out of Windows since.
        assert_eq!(profile_plan(&e, true, None, &["B.icc".to_string()]), Err(NO_PROFILE));
        // It had none before: there is nothing to put back.
        assert_eq!(profile_plan(&profile("", "B.icc"), true, Some("B.icc"), &listed), Err(NO_PROFILE));
        // Not a profile entry at all.
        assert_eq!(profile_plan(&entry(1, MODE, MODE), true, None, &listed), Err(NO_PROFILE));
        // And the display plan leaves it alone.
        assert_eq!(plan(&e, &[screen("a")]), Err(NO_PROFILE));
    }

    #[test]
    fn a_file_that_cant_be_read_is_an_error_and_a_good_one_round_trips() {
        let list = vec![
            entry(1, MODE, Value::Hdr { on: true }),
            entry(2, Value::Main { id: "b".into() }, Value::Main { id: "a".into() }),
        ];
        let text = serde_json::to_string(&list).unwrap();
        assert_eq!(parse(text.as_bytes()), Ok(list));
        assert!(parse(b"{\"hdr\": [[").is_err());
        assert!(parse(b"").is_err());
    }

    #[test]
    fn the_history_is_read_empty_when_missing_or_damaged() {
        let dir = std::env::temp_dir().join(format!("seam-test-{}-history", std::process::id()));
        let path = dir.join("display-history.json");
        assert!(read(&path).is_empty());
        let list = vec![entry(1, MODE, Value::Hdr { on: true })];
        marker::write_text(&path, &serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(read(&path), list);
        std::fs::write(&path, b"not json").unwrap();
        assert!(read(&path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_revert_puts_the_before_value_back_on_a_screen_that_is_connected() {
        let e = entry(1, MODE, Value::Mode { width: 3840, height: 2160, hz: 60 });
        let now = [screen("a")];
        assert_eq!(plan(&e, &now), Ok(("a".to_string(), Change::Mode { width: 2560, height: 1440, hz: 60 })));
        // Not while the screen is gone.
        assert_eq!(plan(&e, &[screen("b")]), Err(NOT_CONNECTED));
        assert_eq!(plan(&e, &[]), Err(NOT_CONNECTED));
        // Not when it is already as it was.
        let mut back = screen("a");
        back.mode = Some(ModeNow { width: 2560, height: 1440, hz: 60 });
        assert_eq!(plan(&e, &[back]), Err(ALREADY));
    }

    #[test]
    fn each_kind_of_change_is_already_back_by_its_own_value() {
        let mut s = screen("a");
        let scale = entry(1, Value::Scale { percent: 150 }, Value::Scale { percent: 125 });
        assert_eq!(plan(&scale, &[s.clone()]), Err(ALREADY));
        let turn = entry(2, Value::Rotation { degrees: 90 }, Value::Rotation { degrees: 0 });
        assert_eq!(plan(&turn, &[s.clone()]), Ok(("a".into(), Change::Rotation(90))));
        let hdr = entry(3, Value::Hdr { on: false }, Value::Hdr { on: true });
        assert_eq!(plan(&hdr, &[s.clone()]), Err(ALREADY));
        s.hdr = Some(true);
        assert_eq!(plan(&hdr, &[s.clone()]), Ok(("a".into(), Change::Hdr(false))));
        let off = entry(4, Value::Active { on: true }, Value::Active { on: false });
        s.active = false;
        assert_eq!(plan(&off, &[s.clone()]), Ok(("a".into(), Change::Active(true))));
        // A screen that is off takes nothing else.
        assert_eq!(plan(&scale, &[s]), Err(NOT_IN_USE));
    }

    #[test]
    fn a_main_screen_goes_back_to_the_one_that_was_main() {
        let e = entry(1, Value::Main { id: "b".into() }, Value::Main { id: "a".into() });
        let mut b = screen("b");
        assert_eq!(plan(&e, &[screen("a"), b.clone()]), Ok(("b".into(), Change::Primary)));
        // The old main screen is gone, or is main again.
        assert_eq!(plan(&e, &[screen("a")]), Err(NOT_CONNECTED));
        b.primary = true;
        assert_eq!(plan(&e, &[screen("a"), b]), Err(ALREADY));
    }

    #[test]
    fn a_draft_undone_swaps_its_values() {
        let d = Draft { screen: "a".into(), before: MODE, after: Value::Hdr { on: true } };
        let back = d.undone();
        assert_eq!((back.before, back.after), (Value::Hdr { on: true }, MODE));
    }
}
