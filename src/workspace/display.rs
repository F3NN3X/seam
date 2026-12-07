//! What a workspace keeps of the screens' own settings, and what a switch changes to put them back.
//! Each screen is saved under its identity key (`display::identity`), so the settings find their
//! screen on whatever port or dock it is plugged into. Pure, so the tray's capture and apply and
//! the panel's summary agree.

use crate::display::{Change, Resolution, ScreenView, turned_size};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// One line of the checklist: a kind of setting a workspace keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Screens on and off.
    Active,
    /// Which screen is main.
    Primary,
    /// Resolution and refresh rate.
    Mode,
    Rotation,
    Scale,
    Hdr,
    ColorProfile,
    Brightness,
    /// The monitor controls the screen's settings list (DDC/CI).
    Controls,
}

/// The checklist in the order the panel shows it.
pub const ALL_KEEPS: [Keep; 9] = [
    Keep::Active,
    Keep::Primary,
    Keep::Mode,
    Keep::Rotation,
    Keep::Scale,
    Keep::Hdr,
    Keep::ColorProfile,
    Keep::Brightness,
    Keep::Controls,
];

/// What a workspace keeps until its checklist is changed.
pub const DEFAULT_KEEPS: [Keep; 6] =
    [Keep::Active, Keep::Primary, Keep::Mode, Keep::Hdr, Keep::ColorProfile, Keep::Brightness];

/// A workspace's `display` block. It stays on this PC: the settings folder never carries it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// "Set screens when switching".
    pub on: bool,
    /// "Also when these screens connect", for the desk's default workspace.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on_connect: bool,
    /// What a capture keeps and a switch sets. One this build doesn't know is dropped.
    #[serde(deserialize_with = "lenient_keeps")]
    pub keeps: Vec<Keep>,
    /// Identity key -> what was saved of that screen.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub screens: BTreeMap<String, SavedScreen>,
    /// Unix seconds of the last capture, 0 before one.
    #[serde(skip_serializing_if = "is_zero")]
    pub saved_at: u64,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        DisplaySettings {
            on: false,
            on_connect: false,
            keeps: DEFAULT_KEEPS.to_vec(),
            screens: BTreeMap::new(),
            saved_at: 0,
        }
    }
}

impl DisplaySettings {
    pub fn keeps(&self, what: Keep) -> bool {
        self.keeps.contains(&what)
    }
}

/// A workspace's block after an edit: the old one when the edit has none (`omitted`), else the
/// edit's switches and checklist with the screens and time the last capture saved.
pub fn edited(old: Option<&DisplaySettings>, sent: Option<DisplaySettings>, omitted: bool) -> Option<DisplaySettings> {
    if omitted {
        return old.cloned();
    }
    let sent = sent?;
    let (screens, saved_at) = old.map(|o| (o.screens.clone(), o.saved_at)).unwrap_or_default();
    Some(DisplaySettings { screens, saved_at, ..sent })
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn lenient_keeps<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Keep>, D::Error> {
    let list = Option::<Vec<Value>>::deserialize(d)?.unwrap_or_default();
    let mut keeps: Vec<Keep> = Vec::new();
    for keep in list.into_iter().filter_map(|v| serde_json::from_value(v).ok()) {
        if !keeps.contains(&keep) {
            keeps.push(keep);
        }
    }
    Ok(keeps)
}

/// What a capture saved of one screen: only what the checklist ticked and what could be read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedScreen {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh: Option<u32>,
    /// 0, 90, 180 or 270.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<u32>,
    /// In %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hdr: Option<bool>,
    /// The file name of the screen's default profile in Windows' color folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_profile: Option<String>,
    /// The slider's value, 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u32>,
    /// Monitor control code -> its value: one the screen lists for a setting with a list, else a %.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vcp: BTreeMap<u8, u32>,
}

/// What the brightness and color workers read of a screen. `None` where the read failed or
/// wasn't asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerRead {
    pub brightness: Option<u32>,
    pub color_profile: Option<String>,
    pub vcp: BTreeMap<u8, u32>,
}

/// Each connected screen's saved settings as `keeps` ticks them, by identity key. A screen that
/// is off keeps only that it is off. Screens saved before that aren't connected now stay saved.
pub fn capture(
    keeps: &[Keep],
    old: &BTreeMap<String, SavedScreen>,
    now: &[ScreenView],
    read: &BTreeMap<String, WorkerRead>,
) -> BTreeMap<String, SavedScreen> {
    let mut saved = old.clone();
    for screen in now {
        let empty = WorkerRead::default();
        let read = read.get(&screen.id).unwrap_or(&empty);
        saved.insert(screen.key.clone(), capture_screen(keeps, screen, read));
    }
    saved
}

fn capture_screen(keeps: &[Keep], now: &ScreenView, read: &WorkerRead) -> SavedScreen {
    let kept = |what| keeps.contains(&what);
    let mut saved = SavedScreen { active: kept(Keep::Active).then_some(now.active), ..SavedScreen::default() };
    if !now.active {
        return saved;
    }
    saved.primary = kept(Keep::Primary).then_some(now.primary);
    if let Some(mode) = now.mode.filter(|_| kept(Keep::Mode)) {
        (saved.width, saved.height, saved.refresh) = (Some(mode.width), Some(mode.height), Some(mode.hz));
    }
    saved.rotation = kept(Keep::Rotation).then_some(now.rotation);
    saved.scale = now.scale.as_ref().filter(|_| kept(Keep::Scale)).map(|s| s.current);
    saved.hdr = now.hdr.filter(|_| kept(Keep::Hdr));
    saved.color_profile = read.color_profile.clone().filter(|_| kept(Keep::ColorProfile));
    saved.brightness = read.brightness.filter(|_| kept(Keep::Brightness));
    if kept(Keep::Controls) {
        saved.vcp = read.vcp.clone();
    }
    saved
}

/// A monitor control's value as it is saved and sent: the raw value of a setting with a list,
/// else the % of its range.
pub fn control_value(current: u32, max: Option<u32>, listed: bool) -> u32 {
    match max.filter(|m| *m > 0 && !listed) {
        Some(max) => ((u64::from(current) * 100 + u64::from(max) / 2) / u64::from(max)).min(100) as u32,
        None => current,
    }
}

/// One write a switch makes to put a screen back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    Display(Change),
    ColorProfile(String),
    Brightness(u32),
    Control(u8, u32),
}

impl Write {
    /// What it sets, in words, for the reply and the log.
    pub fn what(&self) -> String {
        match self {
            Write::Display(Change::Active(true)) => "screen on".into(),
            Write::Display(Change::Active(false)) => "screen off".into(),
            Write::Display(Change::Primary) => "main screen".into(),
            Write::Display(Change::Mode { .. }) => "resolution and refresh rate".into(),
            Write::Display(Change::Rotation(_)) => "orientation".into(),
            Write::Display(Change::Scale(_)) => "scale".into(),
            Write::Display(Change::Hdr(_)) => "HDR".into(),
            Write::ColorProfile(_) => "color profile".into(),
            Write::Brightness(_) => "brightness".into(),
            Write::Control(code, _) => format!("monitor control {code:#04X}"),
        }
    }

    /// A change that waits to be kept and goes back on its own.
    pub fn risky(&self) -> bool {
        matches!(self, Write::Display(change) if change.risky())
    }
}

/// One write to one screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The screen's id now, which the write goes to.
    pub id: String,
    pub key: String,
    pub number: u32,
    pub write: Write,
}

impl Step {
    pub fn item(&self, why: Option<String>) -> Item {
        Item { screen: Some(self.number), key: self.key.clone(), what: self.write.what(), why }
    }
}

/// A line of the reply: what was set, skipped or left waiting to be kept, on which screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// The screen's number now, `None` for a saved screen that isn't connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<u32>,
    pub key: String,
    pub what: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// What an apply did, for `workspace.switch` and the log.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub set: Vec<Item>,
    pub skipped: Vec<Item>,
    /// Set, and waiting to be kept: they go back after 15 s unless they are.
    pub pending: Vec<Item>,
}

impl Report {
    pub fn add(&mut self, other: Report) {
        self.set.extend(other.set);
        self.skipped.extend(other.skipped);
        self.pending.extend(other.pending);
    }
}

/// The writes of one part of an apply, in order, and what it refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub skipped: Vec<Item>,
}

pub const NOT_CONNECTED: &str = "That screen isn't connected";
pub const NOT_LISTED: &str = "The screen doesn't offer that resolution and refresh rate now";
pub const NO_SCALE: &str = "Windows won't change the scale of this screen";
pub const SCALE_NOT_OFFERED: &str = "This screen doesn't offer that scale";
pub const NO_HDR: &str = "This screen doesn't support HDR";
pub const LAST_SCREEN: &str = "That would leave no screen on";
pub const IS_OFF: &str = "That screen is off";

/// Each saved screen that is connected, with the screen it is now, in the order of their numbers.
fn matched<'a>(settings: &'a DisplaySettings, now: &'a [ScreenView]) -> Vec<(&'a SavedScreen, &'a ScreenView)> {
    let mut pairs: Vec<_> = now.iter().filter_map(|s| Some((settings.screens.get(&s.key)?, s))).collect();
    pairs.sort_by_key(|(_, s)| s.number);
    pairs
}

/// The saved screens that aren't connected: they are skipped.
pub fn missing(settings: &DisplaySettings, now: &[ScreenView]) -> Vec<Item> {
    let here = |key: &String| now.iter().any(|s| s.key == *key);
    let keys = settings.screens.keys().filter(|k| !here(k));
    keys.map(|key| Item { screen: None, key: key.clone(), what: "screen".into(), why: Some(NOT_CONNECTED.into()) })
        .collect()
}

fn step(screen: &ScreenView, write: Write) -> Step {
    Step { id: screen.id.clone(), key: screen.key.clone(), number: screen.number, write }
}

fn refused(screen: &ScreenView, write: Write, why: &str) -> Item {
    step(screen, write).item(Some(why.into()))
}

/// First of an apply: the screens it keeps on that are off now.
pub fn screens_on(settings: &DisplaySettings, now: &[ScreenView]) -> Plan {
    let mut plan = Plan::default();
    if !settings.keeps(Keep::Active) {
        return plan;
    }
    for (saved, screen) in matched(settings, now) {
        if saved.active == Some(true) && !screen.active {
            plan.steps.push(step(screen, Write::Display(Change::Active(true))));
        }
    }
    plan
}

/// Whether the screen lists a mode, its size either way round, as `display.set` takes it.
fn lists(resolutions: &[Resolution], (width, height, hz): (u32, u32, u32)) -> bool {
    resolutions.iter().any(|r| {
        ((r.width, r.height) == (width, height) || (r.width, r.height) == (height, width)) && r.rates.contains(&hz)
    })
}

/// Then, with the screens read again after turning them on: each screen's orientation, mode,
/// scale and HDR, then the main screen, then the screens it keeps off. A screen turns before its
/// mode is set, so a portrait mode lands on a portrait screen. Nothing that matches is written.
pub fn the_rest(settings: &DisplaySettings, now: &[ScreenView]) -> Plan {
    let mut plan = Plan::default();
    let pairs = matched(settings, now);
    let kept = |what| settings.keeps(what);
    for &(saved, screen) in &pairs {
        if !screen.active {
            continue;
        }
        let rotation = saved.rotation.filter(|_| kept(Keep::Rotation)).filter(|r| [0, 90, 180, 270].contains(r));
        if let Some(degrees) = rotation.filter(|d| *d != screen.rotation) {
            plan.steps.push(step(screen, Write::Display(Change::Rotation(degrees))));
        }
        if let (Some(width), Some(height), Some(hz), true) =
            (saved.width, saved.height, saved.refresh, kept(Keep::Mode))
        {
            let change = Write::Display(Change::Mode { width, height, hz });
            let turned_to = rotation.unwrap_or(screen.rotation);
            let after = screen.mode.map(|m| {
                let (w, h) = turned_size(screen.rotation, turned_to, (m.width, m.height));
                (w, h, m.hz)
            });
            if after != Some((width, height, hz)) {
                if lists(&screen.resolutions, (width, height, hz)) {
                    plan.steps.push(step(screen, change));
                } else {
                    plan.skipped.push(refused(screen, change, NOT_LISTED));
                }
            }
        }
        if let Some(pct) = saved.scale.filter(|_| kept(Keep::Scale)) {
            let change = Write::Display(Change::Scale(pct));
            match &screen.scale {
                None => plan.skipped.push(refused(screen, change, NO_SCALE)),
                Some(now) if now.current == pct => {}
                Some(now) if !now.offered.contains(&pct) => {
                    plan.skipped.push(refused(screen, change, SCALE_NOT_OFFERED))
                }
                Some(_) => plan.steps.push(step(screen, change)),
            }
        }
        if let Some(on) = saved.hdr.filter(|_| kept(Keep::Hdr)) {
            let change = Write::Display(Change::Hdr(on));
            match screen.hdr {
                None => plan.skipped.push(refused(screen, change, NO_HDR)),
                Some(now) if now == on => {}
                Some(_) => plan.steps.push(step(screen, change)),
            }
        }
    }
    let off = |saved: &SavedScreen| kept(Keep::Active) && saved.active == Some(false);
    if kept(Keep::Primary)
        && let Some(&(_, main)) = pairs.iter().find(|(saved, s)| saved.primary == Some(true) && s.active && !off(saved))
        && !main.primary
    {
        plan.steps.push(step(main, Write::Display(Change::Primary)));
    }
    let mut on = now.iter().filter(|s| s.active).count();
    for &(saved, screen) in &pairs {
        if !(off(saved) && screen.active) {
            continue;
        }
        let change = Write::Display(Change::Active(false));
        if on <= 1 {
            plan.skipped.push(refused(screen, change, LAST_SCREEN));
        } else {
            on -= 1;
            plan.steps.push(step(screen, change));
        }
    }
    plan
}

/// Last, on their workers: each screen's color profile, brightness and monitor controls, on the
/// screens that are on. What was read and matches isn't written; what couldn't be read is.
pub fn on_workers(settings: &DisplaySettings, now: &[ScreenView], read: &BTreeMap<String, WorkerRead>) -> Plan {
    let mut plan = Plan::default();
    let kept = |what| settings.keeps(what);
    let empty = WorkerRead::default();
    for (saved, screen) in matched(settings, now) {
        let read = read.get(&screen.id).unwrap_or(&empty);
        let mut writes = Vec::new();
        if let Some(file) = saved.color_profile.as_ref().filter(|_| kept(Keep::ColorProfile))
            && !read.color_profile.as_ref().is_some_and(|f| f.eq_ignore_ascii_case(file))
        {
            writes.push(Write::ColorProfile(file.clone()));
        }
        if let Some(level) = saved.brightness.filter(|_| kept(Keep::Brightness))
            && read.brightness != Some(level)
        {
            writes.push(Write::Brightness(level));
        }
        if kept(Keep::Controls) {
            for (&code, &value) in &saved.vcp {
                if read.vcp.get(&code) != Some(&value) {
                    writes.push(Write::Control(code, value));
                }
            }
        }
        for write in writes {
            if screen.active {
                plan.steps.push(step(screen, write));
            } else {
                plan.skipped.push(refused(screen, write, IS_OFF));
            }
        }
    }
    plan
}

/// Whether the workers have anything to read or write for these settings.
pub fn needs_workers(settings: &DisplaySettings) -> bool {
    [Keep::ColorProfile, Keep::Brightness, Keep::Controls].iter().any(|k| settings.keeps(*k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{ModeNow, ScaleView};
    use serde_json::json;

    fn screen(number: u32, key: &str, active: bool) -> ScreenView {
        ScreenView {
            id: format!("id{number}"),
            key: key.into(),
            number,
            name: format!("Screen {number}"),
            primary: number == 1,
            active,
            mode: active.then_some(ModeNow { width: 3840, height: 2160, hz: 60 }),
            resolutions: vec![
                Resolution { width: 3840, height: 2160, rates: vec![240, 144, 60] },
                Resolution { width: 1920, height: 1080, rates: vec![60] },
            ],
            recommended: Some((3840, 2160)),
            rotation: 0,
            scale: active.then(|| ScaleView { current: 150, recommended: 150, offered: vec![100, 125, 150, 175] }),
            hdr: active.then_some(false),
        }
    }

    fn all_kept(screens: &[(&str, SavedScreen)]) -> DisplaySettings {
        DisplaySettings {
            on: true,
            keeps: ALL_KEEPS.to_vec(),
            screens: screens.iter().map(|(k, s)| ((*k).to_string(), s.clone())).collect(),
            ..DisplaySettings::default()
        }
    }

    fn whats(plan: &Plan) -> Vec<(u32, String)> {
        plan.steps.iter().map(|s| (s.number, s.write.what())).collect()
    }

    #[test]
    fn an_old_workspace_loads_without_a_block_and_a_new_one_defaults_its_checklist() {
        let block: DisplaySettings = serde_json::from_value(json!({ "on": true })).unwrap();
        assert_eq!(block.keeps, DEFAULT_KEEPS.to_vec());
        assert!(!block.on_connect && block.screens.is_empty());
        // A kind of setting a newer Seam keeps is dropped, not the whole block.
        let newer: DisplaySettings =
            serde_json::from_value(json!({ "on": true, "keeps": ["hdr", "night_light", "hdr"] })).unwrap();
        assert_eq!(newer.keeps, vec![Keep::Hdr]);
        // An empty checklist stays empty.
        let none = serde_json::to_value(DisplaySettings { keeps: vec![], ..DisplaySettings::default() }).unwrap();
        assert_eq!(serde_json::from_value::<DisplaySettings>(none).unwrap().keeps, vec![]);
    }

    #[test]
    fn an_edit_changes_the_switches_and_checklist_but_never_what_was_saved() {
        let saved = SavedScreen { hdr: Some(true), ..SavedScreen::default() };
        let old = DisplaySettings {
            screens: BTreeMap::from([("A/1".into(), saved)]),
            saved_at: 9,
            ..DisplaySettings::default()
        };
        let sent = DisplaySettings { on: true, keeps: vec![Keep::Hdr], saved_at: 1, ..DisplaySettings::default() };
        let after = edited(Some(&old), Some(sent), false).unwrap();
        assert!(after.on && after.keeps == vec![Keep::Hdr]);
        assert_eq!((after.screens, after.saved_at), (old.screens.clone(), 9));
        // A client that doesn't know the block leaves it as it was, and one that sends none takes it away.
        assert_eq!(edited(Some(&old), None, true), Some(old.clone()));
        assert_eq!(edited(Some(&old), None, false), None);
    }

    #[test]
    fn monitor_controls_are_kept_by_code() {
        let saved = SavedScreen { vcp: BTreeMap::from([(0x10, 70), (0x60, 15)]), ..SavedScreen::default() };
        let value = serde_json::to_value(&saved).unwrap();
        assert_eq!(value, json!({ "vcp": { "16": 70, "96": 15 } }));
        assert_eq!(serde_json::from_value::<SavedScreen>(value).unwrap(), saved);
    }

    #[test]
    fn a_capture_keeps_only_what_is_ticked_and_what_was_read() {
        let mut on = screen(1, "A/1", true);
        on.hdr = Some(true);
        let off = screen(2, "B/2", false);
        let read = BTreeMap::from([(
            "id1".to_string(),
            WorkerRead { brightness: Some(80), color_profile: None, vcp: BTreeMap::from([(0x12, 50)]) },
        )]);
        let old = BTreeMap::from([("C/3".to_string(), SavedScreen { active: Some(true), ..SavedScreen::default() })]);
        let saved = capture(&DEFAULT_KEEPS, &old, &[on, off], &read);
        let a = &saved["A/1"];
        assert_eq!(
            (a.active, a.primary, a.width, a.height, a.refresh),
            (Some(true), Some(true), Some(3840), Some(2160), Some(60))
        );
        assert_eq!((a.hdr, a.brightness), (Some(true), Some(80)));
        // Not ticked, or not read.
        assert_eq!((a.rotation, a.scale, a.color_profile.as_ref()), (None, None, None));
        assert!(a.vcp.is_empty());
        // A screen that is off keeps only that.
        assert_eq!(saved["B/2"], SavedScreen { active: Some(false), ..SavedScreen::default() });
        // One saved before that isn't here now stays.
        assert!(saved.contains_key("C/3"));
    }

    #[test]
    fn continuous_controls_are_kept_as_a_percent_and_listed_ones_as_their_value() {
        assert_eq!(control_value(50, Some(200), false), 25);
        assert_eq!(control_value(0x11, Some(0x12), true), 0x11);
        assert_eq!(control_value(30, None, false), 30);
        assert_eq!(control_value(500, Some(100), false), 100);
    }

    #[test]
    fn saved_screens_find_theirs_by_key_whatever_their_number_and_the_missing_are_skipped() {
        let mut moved = screen(2, "A/1", true);
        moved.hdr = Some(false);
        let saved = SavedScreen { hdr: Some(true), ..SavedScreen::default() };
        let settings = all_kept(&[("A/1", saved), ("GONE/9", SavedScreen::default())]);
        let now = [screen(1, "B/2", true), moved];
        assert_eq!(whats(&the_rest(&settings, &now)), vec![(2, "HDR".to_string())]);
        let missing = missing(&settings, &now);
        assert_eq!(missing.len(), 1);
        assert_eq!((missing[0].screen, missing[0].key.as_str()), (None, "GONE/9"));
    }

    #[test]
    fn nothing_that_already_matches_is_written() {
        let now = [screen(1, "A/1", true)];
        let same = SavedScreen {
            active: Some(true),
            primary: Some(true),
            width: Some(3840),
            height: Some(2160),
            refresh: Some(60),
            rotation: Some(0),
            scale: Some(150),
            hdr: Some(false),
            color_profile: Some("ROG.icm".into()),
            brightness: Some(70),
            vcp: BTreeMap::from([(0x12, 40)]),
        };
        let settings = all_kept(&[("A/1", same)]);
        assert_eq!(screens_on(&settings, &now), Plan::default());
        assert_eq!(the_rest(&settings, &now), Plan::default());
        let read = BTreeMap::from([(
            "id1".to_string(),
            WorkerRead {
                brightness: Some(70),
                color_profile: Some("rog.ICM".into()),
                vcp: BTreeMap::from([(0x12, 40)]),
            },
        )]);
        assert_eq!(on_workers(&settings, &now, &read), Plan::default());
        // What couldn't be read is written.
        assert_eq!(on_workers(&settings, &now, &BTreeMap::new()).steps.len(), 3);
    }

    #[test]
    fn an_unticked_setting_is_left_alone() {
        let saved = SavedScreen { hdr: Some(true), brightness: Some(10), ..SavedScreen::default() };
        let mut settings = all_kept(&[("A/1", saved)]);
        settings.keeps = vec![Keep::Mode];
        let now = [screen(1, "A/1", true)];
        assert_eq!(the_rest(&settings, &now), Plan::default());
        assert_eq!(on_workers(&settings, &now, &BTreeMap::new()), Plan::default());
    }

    #[test]
    fn screens_go_on_first_and_off_last_with_the_main_screen_between() {
        let a = SavedScreen { active: Some(false), ..SavedScreen::default() };
        let b = SavedScreen { active: Some(true), primary: Some(true), hdr: Some(true), ..SavedScreen::default() };
        let c = SavedScreen { active: Some(true), ..SavedScreen::default() };
        let settings = all_kept(&[("A/1", a), ("B/2", b), ("C/3", c)]);
        let before = [screen(1, "A/1", true), screen(2, "B/2", true), screen(3, "C/3", false)];
        assert_eq!(whats(&screens_on(&settings, &before)), vec![(3, "screen on".to_string())]);
        // Read again once screen 3 is on.
        let after = [screen(1, "A/1", true), screen(2, "B/2", true), screen(3, "C/3", true)];
        assert_eq!(
            whats(&the_rest(&settings, &after)),
            vec![(2, "HDR".to_string()), (2, "main screen".to_string()), (1, "screen off".to_string())]
        );
    }

    #[test]
    fn a_set_that_would_leave_no_screen_on_is_refused() {
        let off = SavedScreen { active: Some(false), ..SavedScreen::default() };
        let settings = all_kept(&[("A/1", off.clone()), ("B/2", off)]);
        let now = [screen(1, "A/1", true), screen(2, "B/2", true)];
        let plan = the_rest(&settings, &now);
        assert_eq!(whats(&plan), vec![(1, "screen off".to_string())]);
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!((plan.skipped[0].screen, plan.skipped[0].why.as_deref()), (Some(2), Some(LAST_SCREEN)));
    }

    #[test]
    fn a_main_screen_kept_off_is_not_made_main() {
        let a = SavedScreen { active: Some(false), primary: Some(true), ..SavedScreen::default() };
        let settings = all_kept(&[("A/1", a)]);
        let mut second = screen(1, "A/1", true);
        second.primary = false;
        let now = [second, screen(2, "B/2", true)];
        assert_eq!(whats(&the_rest(&settings, &now)), vec![(1, "screen off".to_string())]);
    }

    #[test]
    fn a_mode_the_screen_doesnt_offer_now_is_refused() {
        let saved = SavedScreen { width: Some(5120), height: Some(1440), refresh: Some(240), ..SavedScreen::default() };
        let settings = all_kept(&[("A/1", saved)]);
        let plan = the_rest(&settings, &[screen(1, "A/1", true)]);
        assert!(plan.steps.is_empty());
        assert_eq!(plan.skipped[0].why.as_deref(), Some(NOT_LISTED));
        // A rate the resolution has is set.
        let fast = SavedScreen { width: Some(3840), height: Some(2160), refresh: Some(240), ..SavedScreen::default() };
        let plan = the_rest(&all_kept(&[("A/1", fast)]), &[screen(1, "A/1", true)]);
        assert_eq!(plan.steps[0].write, Write::Display(Change::Mode { width: 3840, height: 2160, hz: 240 }));
    }

    #[test]
    fn a_screen_turns_before_its_mode_and_a_turned_mode_that_matches_isnt_set_again() {
        let portrait = SavedScreen {
            rotation: Some(90),
            width: Some(2160),
            height: Some(3840),
            refresh: Some(60),
            ..SavedScreen::default()
        };
        let plan = the_rest(&all_kept(&[("A/1", portrait.clone())]), &[screen(1, "A/1", true)]);
        // Turning gives it 2160 × 3840 at 60 Hz, which is what was saved.
        assert_eq!(
            plan.steps.iter().map(|s| s.write.clone()).collect::<Vec<_>>(),
            vec![Write::Display(Change::Rotation(90))]
        );
        let faster = SavedScreen { refresh: Some(144), ..portrait };
        let plan = the_rest(&all_kept(&[("A/1", faster)]), &[screen(1, "A/1", true)]);
        assert_eq!(
            plan.steps.iter().map(|s| s.write.clone()).collect::<Vec<_>>(),
            vec![
                Write::Display(Change::Rotation(90)),
                Write::Display(Change::Mode { width: 2160, height: 3840, hz: 144 })
            ]
        );
    }

    #[test]
    fn a_scale_or_hdr_the_screen_cant_take_is_refused() {
        let saved = SavedScreen { scale: Some(300), hdr: Some(true), ..SavedScreen::default() };
        let mut no_hdr = screen(1, "A/1", true);
        no_hdr.hdr = None;
        let plan = the_rest(&all_kept(&[("A/1", saved)]), &[no_hdr]);
        let why: Vec<_> = plan.skipped.iter().map(|i| i.why.as_deref().unwrap_or_default()).collect();
        assert_eq!(why, vec![SCALE_NOT_OFFERED, NO_HDR]);
    }

    #[test]
    fn a_screen_that_stays_off_gets_nothing_on_its_workers() {
        let saved = SavedScreen { brightness: Some(50), ..SavedScreen::default() };
        let plan = on_workers(&all_kept(&[("A/1", saved)]), &[screen(1, "A/1", false)], &BTreeMap::new());
        assert!(plan.steps.is_empty());
        assert_eq!(plan.skipped[0].why.as_deref(), Some(IS_OFF));
    }

    #[test]
    fn only_display_changes_that_can_blank_a_screen_wait_to_be_kept() {
        let mode = Write::Display(Change::Mode { width: 1, height: 1, hz: 1 });
        assert!(mode.risky() && Write::Display(Change::Active(false)).risky());
        assert!(!Write::Display(Change::Scale(100)).risky() && !Write::Display(Change::Primary).risky());
        assert!(!Write::Brightness(10).risky() && !Write::ColorProfile("a.icm".into()).risky());
    }
}
