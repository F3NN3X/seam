//! Windows' light or dark mode by time of day, or with Night light. Only the decisions and the way a change
//! is made and checked are here; the tray thread's minute tick asks them, and `theme_reg` holds the registry.

use serde::{Deserialize, Serialize};

/// Minutes in a day.
const DAY: u32 = 1440;

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Light,
    Dark,
}

/// What decides the look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Off,
    /// Light from one time, dark from another.
    AtTimes,
    /// Dark while Night light is on.
    NightLight,
}

/// Which of Windows' two settings change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    #[default]
    Both,
    Apps,
    System,
}

/// One of Windows' two settings: "Choose your default app mode" and "Choose your default Windows mode".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Apps,
    System,
}

impl Change {
    fn parts(self) -> &'static [Part] {
        match self {
            Change::Both => &[Part::Apps, Part::System],
            Change::Apps => &[Part::Apps],
            Change::System => &[Part::System],
        }
    }
}

/// `theme_schedule` in `config.json`. Left out of the file while it is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSchedule {
    pub mode: Mode,
    pub change: Change,
    /// Minutes since midnight, for `Mode::AtTimes`.
    pub light_from: u32,
    pub dark_from: u32,
}

impl Default for ThemeSchedule {
    fn default() -> Self {
        ThemeSchedule { mode: Mode::Off, change: Change::Both, light_from: 7 * 60, dark_from: 19 * 60 }
    }
}

/// When the next switch is, and to what: `state.get`'s `theme.next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Next {
    pub minute: u32,
    pub look: Look,
}

/// `state.get`'s `theme`: what Windows has now, and the next switch. Left out while the schedule is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeState {
    /// `None`: Windows doesn't say.
    pub apps: Option<Look>,
    pub system: Option<Look>,
    /// A contrast theme is on, so Seam changes nothing.
    pub contrast: bool,
    /// Only for `Mode::AtTimes`.
    pub next: Option<Next>,
}

impl Look {
    fn of(light: bool) -> Look {
        if light { Look::Light } else { Look::Dark }
    }
}

impl ThemeSchedule {
    /// For `skip_serializing_if`.
    pub fn is_default(&self) -> bool {
        *self == ThemeSchedule::default()
    }

    /// Whether a change of config from `self` to `now` needs the look set at once: the schedule is on, and it
    /// isn't what it was.
    pub fn needs_apply(&self, now: &ThemeSchedule) -> bool {
        self != now && now.mode != Mode::Off
    }

    /// Times inside the day.
    pub fn checked(self) -> Self {
        ThemeSchedule { light_from: self.light_from % DAY, dark_from: self.dark_from % DAY, ..self }
    }

    /// What the look should be at `minute`, given whether Night light is on (`None`: it isn't set up or can't
    /// be read). `None` when the schedule has no say.
    pub fn wanted(&self, night_on: Option<bool>, minute: u32) -> Option<Look> {
        match self.mode {
            Mode::Off => None,
            Mode::NightLight => night_on.map(|on| if on { Look::Dark } else { Look::Light }),
            Mode::AtTimes if self.light_from == self.dark_from => None,
            Mode::AtTimes => {
                // Light runs from `light_from` up to `dark_from`, through midnight when it is the later one.
                let into = (minute % DAY + DAY - self.light_from) % DAY;
                let light_for = (self.dark_from + DAY - self.light_from) % DAY;
                Some(if into < light_for { Look::Light } else { Look::Dark })
            }
        }
    }

    /// The next switch after `minute`, for `Mode::AtTimes`.
    pub fn next(&self, minute: u32) -> Option<Next> {
        if self.mode != Mode::AtTimes || self.light_from == self.dark_from {
            return None;
        }
        let away = |at: u32| (at + DAY - minute % DAY - 1) % DAY;
        let (light, dark) = (away(self.light_from), away(self.dark_from));
        Some(if light < dark {
            Next { minute: self.light_from, look: Look::Light }
        } else {
            Next { minute: self.dark_from, look: Look::Dark }
        })
    }
}

/// The look the last tick wanted. A change is made when the wanted look differs from it, so a look
/// changed by hand stays until the next time, and a PC that slept through a time catches up at once.
#[derive(Debug, Default)]
pub struct Switch {
    last: Option<Look>,
}

impl Switch {
    pub const fn new() -> Self {
        Switch { last: None }
    }

    /// A tick that wants `want`: the look to set, when it is not the one wanted last.
    pub fn due(&mut self, want: Option<Look>) -> Option<Look> {
        let want = want?;
        (self.last.replace(want) != Some(want)).then_some(want)
    }

    /// The look an earlier run applied, read back at the start: a look changed by hand since stays unless the
    /// wanted one has changed too.
    pub fn restore(&mut self, last: Option<Look>) {
        self.last = last;
    }

    /// The look wasn't set: the next tick wanting it tries again.
    pub fn forget(&mut self) {
        self.last = None;
    }

    /// The schedule was turned on or changed: the look to set, whatever a hand changed.
    pub fn now(&mut self, want: Option<Look>) -> Option<Look> {
        want.inspect(|look| self.last = Some(*look))
    }
}

/// Where the two values are kept. The tests have their own, and never the real registry.
pub trait Store {
    /// Whether the part is light, or `None` where Windows has no value.
    fn light(&self, part: Part) -> Option<bool>;
    fn set_light(&self, part: Part, light: bool) -> Result<(), String>;
    /// Tell the system and running apps the colours changed, as Windows' own switch does.
    fn announce(&self);
}

/// What `apply` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// Both were right already: nothing was written.
    Already,
    Changed,
}

/// Set the parts `change` names to `look`, writing only what isn't right, then tell Windows and read each back.
pub fn apply(store: &dyn Store, change: Change, look: Look) -> Result<Applied, String> {
    let light = look == Look::Light;
    let wrong: Vec<Part> = change.parts().iter().copied().filter(|p| store.light(*p) != Some(light)).collect();
    if wrong.is_empty() {
        return Ok(Applied::Already);
    }
    for part in &wrong {
        store.set_light(*part, light)?;
    }
    store.announce();
    match wrong.iter().all(|p| store.light(*p) == Some(light)) {
        true => Ok(Applied::Changed),
        false => Err("Windows didn't keep the light or dark mode".into()),
    }
}

/// What Windows has for `part`, as a look.
pub fn read(store: &dyn Store, part: Part) -> Option<Look> {
    store.light(part).map(Look::of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::cell::{Cell, RefCell};

    fn at_times(light_from: u32, dark_from: u32) -> ThemeSchedule {
        ThemeSchedule { mode: Mode::AtTimes, light_from, dark_from, ..ThemeSchedule::default() }
    }

    #[test]
    fn at_times_the_day_is_light_between_the_two() {
        let s = at_times(7 * 60, 19 * 60);
        assert_eq!(s.wanted(None, 6 * 60 + 59), Some(Look::Dark));
        assert_eq!(s.wanted(None, 7 * 60), Some(Look::Light));
        assert_eq!(s.wanted(None, 18 * 60 + 59), Some(Look::Light));
        assert_eq!(s.wanted(None, 19 * 60), Some(Look::Dark));
        assert_eq!(s.wanted(None, 0), Some(Look::Dark));
    }

    #[test]
    fn a_light_stretch_can_run_through_midnight() {
        // Light from 22:00 to 06:00, as a night shift would have it.
        let s = at_times(22 * 60, 6 * 60);
        assert_eq!(s.wanted(None, 23 * 60), Some(Look::Light));
        assert_eq!(s.wanted(None, 0), Some(Look::Light));
        assert_eq!(s.wanted(None, 5 * 60 + 59), Some(Look::Light));
        assert_eq!(s.wanted(None, 6 * 60), Some(Look::Dark));
        assert_eq!(s.wanted(None, 12 * 60), Some(Look::Dark));
    }

    #[test]
    fn the_same_time_twice_and_off_have_no_say() {
        assert_eq!(at_times(600, 600).wanted(None, 600), None);
        assert_eq!(at_times(600, 600).next(0), None);
        assert_eq!(ThemeSchedule::default().wanted(Some(true), 600), None);
        assert_eq!(ThemeSchedule::default().next(0), None);
    }

    #[test]
    fn night_light_is_dark_while_on_and_says_nothing_when_unreadable() {
        let s = ThemeSchedule { mode: Mode::NightLight, ..ThemeSchedule::default() };
        assert_eq!(s.wanted(Some(true), 600), Some(Look::Dark));
        assert_eq!(s.wanted(Some(false), 600), Some(Look::Light));
        assert_eq!(s.wanted(None, 600), None);
        assert_eq!(s.next(600), None);
    }

    #[test]
    fn the_next_switch_is_the_nearer_time_ahead_through_midnight() {
        let s = at_times(7 * 60, 19 * 60);
        assert_eq!(s.next(6 * 60), Some(Next { minute: 7 * 60, look: Look::Light }));
        assert_eq!(s.next(7 * 60), Some(Next { minute: 19 * 60, look: Look::Dark }));
        assert_eq!(s.next(20 * 60), Some(Next { minute: 7 * 60, look: Look::Light }));
        assert_eq!(s.next(19 * 60 - 1), Some(Next { minute: 19 * 60, look: Look::Dark }));
    }

    #[test]
    fn times_are_kept_inside_the_day() {
        let s = at_times(1500, 2000).checked();
        assert_eq!((s.light_from, s.dark_from), (60, 560));
    }

    #[test]
    fn a_change_is_made_once_and_a_hand_change_stays_until_the_next_time() {
        let s = at_times(7 * 60, 19 * 60);
        let mut sw = Switch::new();
        assert_eq!(sw.due(s.wanted(None, 7 * 60)), Some(Look::Light));
        // The same minute again, or any minute of the same stretch: nothing.
        assert_eq!(sw.due(s.wanted(None, 7 * 60)), None);
        assert_eq!(sw.due(s.wanted(None, 12 * 60)), None);
        assert_eq!(sw.due(s.wanted(None, 19 * 60)), Some(Look::Dark));
        // No say: nothing, and the last look is kept.
        assert_eq!(sw.due(None), None);
        assert_eq!(sw.due(s.wanted(None, 20 * 60)), None);
    }

    #[test]
    fn turning_it_on_or_waking_sets_the_look_whatever_a_hand_changed() {
        let s = at_times(7 * 60, 19 * 60);
        let mut sw = Switch::new();
        assert_eq!(sw.now(s.wanted(None, 12 * 60)), Some(Look::Light));
        assert_eq!(sw.now(s.wanted(None, 12 * 60)), Some(Look::Light));
        assert_eq!(sw.due(s.wanted(None, 12 * 60 + 1)), None);
        assert_eq!(sw.now(None), None);
    }

    #[test]
    fn a_pc_that_slept_through_a_time_catches_up_at_the_next_tick() {
        let s = at_times(7 * 60, 19 * 60);
        let mut sw = Switch::new();
        assert_eq!(sw.due(s.wanted(None, 18 * 60)), Some(Look::Light));
        // Asleep from 18:00 to 23:30: one tick, one change.
        assert_eq!(sw.due(s.wanted(None, 23 * 60 + 30)), Some(Look::Dark));
    }

    #[test]
    fn a_look_that_failed_is_tried_again_and_one_restored_is_not_set_again() {
        let s = at_times(7 * 60, 19 * 60);
        let mut sw = Switch::new();
        assert_eq!(sw.due(s.wanted(None, 8 * 60)), Some(Look::Light));
        sw.forget();
        assert_eq!(sw.due(s.wanted(None, 8 * 60 + 1)), Some(Look::Light));
        // A start that finds the look it applied before leaves a hand change alone, until the wanted look changes.
        let mut sw = Switch::new();
        sw.restore(Some(Look::Light));
        assert_eq!(sw.due(s.wanted(None, 9 * 60)), None);
        assert_eq!(sw.due(s.wanted(None, 19 * 60)), Some(Look::Dark));
    }

    #[test]
    fn a_change_of_config_needs_the_look_only_while_on_and_different() {
        let off = ThemeSchedule::default();
        let on = at_times(60, 120);
        assert!(off.needs_apply(&on) && on.needs_apply(&ThemeSchedule { change: Change::Apps, ..on }));
        assert!(!on.needs_apply(&on) && !on.needs_apply(&off));
    }

    #[test]
    fn the_state_is_left_out_while_the_schedule_is_off() {
        let mut state = crate::state::State::default();
        assert!(serde_json::to_value(&state).unwrap().get("theme").is_none());
        state.theme = Some(ThemeState {
            apps: Some(Look::Dark),
            next: Some(Next { minute: 60, look: Look::Light }),
            ..ThemeState::default()
        });
        let v = serde_json::to_value(&state).unwrap();
        assert_eq!(v["theme"]["apps"], "dark");
        assert_eq!(v["theme"]["next"], serde_json::json!({ "minute": 60, "look": "light" }));
    }

    #[test]
    fn night_light_following_changes_when_it_does() {
        let s = ThemeSchedule { mode: Mode::NightLight, ..ThemeSchedule::default() };
        let mut sw = Switch::new();
        assert_eq!(sw.due(s.wanted(Some(false), 600)), Some(Look::Light));
        assert_eq!(sw.due(s.wanted(Some(false), 601)), None);
        assert_eq!(sw.due(s.wanted(Some(true), 602)), Some(Look::Dark));
        // Unreadable for a minute: no change, and no change back when it is read again.
        assert_eq!(sw.due(s.wanted(None, 603)), None);
        assert_eq!(sw.due(s.wanted(Some(true), 604)), None);
    }

    proptest! {
        /// The look wanted is light on exactly the minutes from `light_from` up to `dark_from`, wrapping.
        #[test]
        fn a_minute_is_light_exactly_inside_the_light_stretch(a in 0u32..1440, b in 0u32..1440, m in 0u32..1440) {
            prop_assume!(a != b);
            let want = at_times(a, b).wanted(None, m);
            let inside = if a < b { a <= m && m < b } else { m >= a || m < b };
            prop_assert_eq!(want, Some(if inside { Look::Light } else { Look::Dark }));
        }

        /// The next switch is the first minute after `m` whose look differs, and it is `wanted` there.
        #[test]
        fn the_next_switch_is_where_the_look_next_changes(a in 0u32..1440, b in 0u32..1440, m in 0u32..1440) {
            prop_assume!(a != b);
            let s = at_times(a, b);
            let next = s.next(m).unwrap();
            prop_assert_eq!(s.wanted(None, next.minute), Some(next.look));
            let before = (next.minute + DAY - 1) % DAY;
            prop_assert_ne!(s.wanted(None, before), Some(next.look));
            // Nothing between `m` and it differs from now.
            let now = s.wanted(None, m);
            let mut at = (m + 1) % DAY;
            while at != next.minute {
                prop_assert_eq!(s.wanted(None, at), now);
                at = (at + 1) % DAY;
            }
        }

        /// Ticks at any minutes, with gaps for sleep and across midnight: the last change set is what is wanted
        /// at the last tick, and a change is made only where the wanted look changed.
        #[test]
        fn ticks_with_gaps_end_on_the_look_wanted(
            a in 0u32..1440, b in 0u32..1440, start in 0u32..1440, gaps in proptest::collection::vec(1u32..900, 1..40),
        ) {
            prop_assume!(a != b);
            let s = at_times(a, b);
            let mut sw = Switch::new();
            let (mut minute, mut set, mut prev) = (start, None, None);
            for gap in gaps {
                let want = s.wanted(None, minute);
                if let Some(look) = sw.due(want) {
                    set = Some(look);
                }
                if want != prev {
                    prop_assert_eq!(set, want);
                }
                prev = want;
                minute = (minute + gap) % DAY;
            }
            prop_assert_eq!(set, prev);
        }
    }

    /// A registry that is a pair of cells.
    struct Fake {
        apps: Cell<Option<bool>>,
        system: Cell<Option<bool>>,
        writes: RefCell<Vec<(Part, bool)>>,
        announced: Cell<u32>,
        /// A part that ignores writes.
        stubborn: Option<Part>,
    }

    impl Fake {
        fn new(apps: bool, system: bool) -> Fake {
            Fake {
                apps: Cell::new(Some(apps)),
                system: Cell::new(Some(system)),
                writes: RefCell::default(),
                announced: Cell::new(0),
                stubborn: None,
            }
        }
    }

    impl Store for Fake {
        fn light(&self, part: Part) -> Option<bool> {
            match part {
                Part::Apps => self.apps.get(),
                Part::System => self.system.get(),
            }
        }

        fn set_light(&self, part: Part, light: bool) -> Result<(), String> {
            self.writes.borrow_mut().push((part, light));
            if self.stubborn != Some(part) {
                match part {
                    Part::Apps => self.apps.set(Some(light)),
                    Part::System => self.system.set(Some(light)),
                }
            }
            Ok(())
        }

        fn announce(&self) {
            self.announced.set(self.announced.get() + 1);
        }
    }

    #[test]
    fn nothing_is_written_when_the_value_is_right() {
        let fake = Fake::new(false, false);
        assert_eq!(apply(&fake, Change::Both, Look::Dark), Ok(Applied::Already));
        assert!(fake.writes.borrow().is_empty() && fake.announced.get() == 0);
    }

    #[test]
    fn only_the_part_that_is_wrong_is_written_and_windows_is_told_once() {
        let fake = Fake::new(true, false);
        assert_eq!(apply(&fake, Change::Both, Look::Dark), Ok(Applied::Changed));
        assert_eq!(*fake.writes.borrow(), [(Part::Apps, false)]);
        assert_eq!(fake.announced.get(), 1);
        assert_eq!(read(&fake, Part::Apps), Some(Look::Dark));
    }

    #[test]
    fn apps_alone_or_system_alone_leave_the_other_as_it_is() {
        let fake = Fake::new(true, true);
        assert_eq!(apply(&fake, Change::Apps, Look::Dark), Ok(Applied::Changed));
        assert_eq!((fake.apps.get(), fake.system.get()), (Some(false), Some(true)));
        assert_eq!(apply(&fake, Change::System, Look::Dark), Ok(Applied::Changed));
        assert_eq!((fake.apps.get(), fake.system.get()), (Some(false), Some(false)));
    }

    #[test]
    fn a_value_windows_does_not_keep_is_an_error() {
        let fake = Fake { stubborn: Some(Part::System), ..Fake::new(true, true) };
        assert!(apply(&fake, Change::Both, Look::Dark).is_err());
    }

    #[test]
    fn a_missing_value_is_written() {
        let fake = Fake::new(true, true);
        fake.apps.set(None);
        assert_eq!(apply(&fake, Change::Apps, Look::Light), Ok(Applied::Changed));
        assert_eq!(*fake.writes.borrow(), [(Part::Apps, true)]);
    }

    #[test]
    fn the_schedule_reads_leniently_and_is_left_out_while_default() {
        let s: ThemeSchedule = serde_json::from_str(r#"{"mode":"at_times"}"#).unwrap();
        assert_eq!(s, ThemeSchedule { mode: Mode::AtTimes, ..ThemeSchedule::default() });
        assert!(ThemeSchedule::default().is_default() && !s.is_default());
        let night: ThemeSchedule = serde_json::from_str(r#"{"mode":"night_light","change":"apps"}"#).unwrap();
        assert_eq!((night.mode, night.change), (Mode::NightLight, Change::Apps));
    }
}
