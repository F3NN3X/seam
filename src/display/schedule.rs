//! Brightness by time of day: one schedule for every screen, a few steps a day, either a level at each
//! step or a glide from one to the next. Only the decisions are here; the tray thread's minute tick
//! asks them, and the DDC worker reads and writes the screens.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Minutes in a day.
const DAY: u32 = 1440;

/// A screen whose level is more than this away from the last one sent was changed with its own buttons.
const HAND_CHANGE: u32 = 2;

/// One step of the day: from `minute` (since midnight) the level is `level`, in %.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub minute: u32,
    pub level: u32,
}

/// What the schedule does at one minute tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// Nothing: the schedule is off, or it is a steps one between two steps.
    Idle,
    /// A step begins: every screen goes to this level, a hand change or not.
    Follow(u32),
    /// Between two steps of a smooth schedule: the screens glide to this level, except any a hand held.
    Glide(u32),
}

/// `brightness_schedule` in `config.json`. Left out of the file while it is the default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub on: bool,
    /// A linear glide from one step to the next, instead of a level at each step.
    pub smooth: bool,
    /// Sorted by minute, one a minute, at most `Schedule::MAX_STEPS`. A step on file that lacks a field or has
    /// a value out of range is dropped, not the config.
    #[serde(deserialize_with = "lenient_steps")]
    pub steps: Vec<Step>,
}

fn lenient_steps<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Step>, D::Error> {
    // Null is no steps; anything else that isn't a list is too.
    let raw = match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(list) => list,
        _ => Vec::new(),
    };
    let steps = raw.into_iter().filter_map(|v| serde_json::from_value::<Step>(v).ok());
    // The level is clamped, as `checked` does; a minute out of the day is dropped.
    Ok(steps.filter(|s| s.minute < DAY).map(|s| Step { level: s.level.min(100), ..s }).collect())
}

impl Schedule {
    pub const MAX_STEPS: usize = 12;

    /// For `skip_serializing_if`.
    pub fn is_default(&self) -> bool {
        *self == Schedule::default()
    }

    /// Steps inside their bounds, sorted, one for each minute, and no more than `MAX_STEPS`.
    pub fn checked(mut self) -> Self {
        self.steps.retain(|s| s.minute < DAY);
        for s in &mut self.steps {
            s.level = s.level.min(100);
        }
        self.steps.sort_by_key(|s| s.minute);
        self.steps.dedup_by_key(|s| s.minute);
        self.steps.truncate(Self::MAX_STEPS);
        self
    }

    /// The level at `minute` since midnight. Steps: that of the last step passed, the evening's before
    /// the first. Smooth: between the last step passed and the next, wrapping midnight.
    pub fn target(&self, minute: u32) -> Option<u32> {
        let (first, last) = (self.steps.first()?, self.steps.last()?);
        let at = self.steps.iter().rposition(|s| s.minute <= minute);
        let cur = at.map_or(last, |i| &self.steps[i]);
        if !self.smooth || self.steps.len() < 2 {
            return Some(cur.level);
        }
        let next = at.and_then(|i| self.steps.get(i + 1)).unwrap_or(first);
        // Spans are modulo a day: the evening's step reaches the morning's through midnight.
        let span = f64::from((next.minute + DAY - cur.minute) % DAY).max(1.0);
        let done = f64::from((minute + DAY - cur.minute) % DAY);
        let (a, b) = (f64::from(cur.level), f64::from(next.level));
        Some((a + (b - a) * done / span).round() as u32)
    }

    /// What to do at `minute`, given the minute last looked at the same day (`prev`).
    pub fn run(&self, prev: Option<i32>, minute: u32) -> Run {
        let Some(level) = self.target(minute).filter(|_| self.on) else { return Run::Idle };
        if self.steps.iter().any(|s| due(prev, minute, s.minute)) {
            Run::Follow(level)
        } else if self.smooth {
            Run::Glide(level)
        } else {
            Run::Idle
        }
    }
}

/// Whether a step at `at` begins now. `prev` is the last minute looked at the same day. A tick a
/// minute or two late catches the step it skipped; after a sleep nothing is caught up.
pub fn due(prev: Option<i32>, minute: u32, at: u32) -> bool {
    match prev {
        Some(p) if p < minute as i32 && minute as i32 - p <= 2 => p < at as i32 && at <= minute,
        _ => at == minute,
    }
}

/// The last minute the tick looked at, as (day of the month, minute since midnight).
#[derive(Debug, Default)]
pub struct Ticks {
    last: Option<(u32, u32)>,
}

impl Ticks {
    pub const fn new() -> Self {
        Ticks { last: None }
    }

    /// A tick at `minute` of `day`: `None` when that minute was already looked at, else the previous
    /// minute for `due`. Across midnight it is negative (23:59 is -1), so a tick that lands at 00:01 still
    /// catches a step at 00:00.
    pub fn next(&mut self, day: u32, minute: u32) -> Option<Option<i32>> {
        let prev = match self.last.replace((day, minute)) {
            Some((d, m)) if d == day && m == minute => return None,
            Some((d, m)) if d == day && m < minute => Some(m as i32),
            Some((d, m)) if d != day => Some(m as i32 - 1440),
            _ => None,
        };
        Some(prev)
    }
}

/// "07:30".
pub fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60 % 24, minute % 60)
}

/// What the schedule last sent to each screen, and the screens a hand changed since: the worker's.
#[derive(Debug, Default)]
pub struct Holds {
    sent: BTreeMap<String, u32>,
    held: BTreeSet<String>,
    /// The level every screen last reached, so a glide that has nowhere new to go reads nothing.
    reached: Option<u32>,
}

impl Holds {
    /// Seam changed this screen outside the schedule (a slider, a shortcut, the API, a workspace).
    pub fn hold(&mut self, id: &str) {
        self.held.insert(id.to_string());
    }

    /// A step begins: every screen follows again.
    pub fn follow(&mut self) {
        self.held.clear();
        self.reached = None;
    }

    /// Every screen is at `target`: a glide to the same level has nothing to do.
    pub fn reached(&mut self, target: u32) {
        self.reached = Some(target);
    }

    /// Whether every screen is where the schedule wants it, judged from what was read: nothing failed and
    /// every screen that isn't held returned a level (one already at the target counts as taken, a held
    /// one as left alone on purpose). A screen that was asleep, or plugged in late, keeps it false.
    pub fn plateau(&self, ids: &[String], levels: &[(String, u32)], failed: bool) -> bool {
        let read = |id: &String| levels.iter().any(|(l, _)| l == id);
        !failed && !ids.is_empty() && ids.iter().all(|id| self.held.contains(id) || read(id))
    }

    /// Whether a glide to `target` has anything to do.
    pub fn moving(&self, target: u32) -> bool {
        self.reached != Some(target)
    }

    /// The schedule set this screen to `level`.
    pub fn sent(&mut self, id: &str, level: u32) {
        self.sent.insert(id.to_string(), level);
    }

    /// Between two steps: given each screen's level now, the ones to write `target` to. A screen
    /// more than 2 away from what was last sent was changed on the monitor, and is held until the
    /// next step. A screen is written only when its level moves by at least 1.
    /// `round` is the level a screen reads back after `target` was sent to it, which a narrow
    /// brightness range makes differ.
    pub fn glide(&mut self, target: u32, levels: &[(String, u32)], round: impl Fn(&str, u32) -> u32) -> Vec<String> {
        for (id, level) in levels {
            if self.sent.get(id).is_some_and(|sent| level.abs_diff(*sent) > HAND_CHANGE) {
                self.held.insert(id.clone());
            }
        }
        let moves = |(id, level): &&(String, u32)| {
            let last = self.sent.get(id).copied().unwrap_or(*level);
            !self.held.contains(id) && last != round(id, target)
        };
        levels.iter().filter(moves).map(|(id, _)| id.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(list: &[(u32, u32)]) -> Vec<Step> {
        list.iter().map(|&(minute, level)| Step { minute, level }).collect()
    }

    fn day(smooth: bool) -> Schedule {
        Schedule { on: true, smooth, steps: steps(&[(8 * 60, 80), (22 * 60, 20)]) }
    }

    fn same(_: &str, level: u32) -> u32 {
        level
    }

    fn levels(list: &[(&str, u32)]) -> Vec<(String, u32)> {
        list.iter().map(|&(id, level)| (id.to_string(), level)).collect()
    }

    #[test]
    fn a_steps_schedule_gives_the_level_of_the_last_step_passed() {
        let s = day(false);
        // Before the first step it is still the evening's.
        assert_eq!(s.target(7 * 60), Some(20));
        assert_eq!(s.target(8 * 60), Some(80));
        assert_eq!(s.target(21 * 60 + 59), Some(80));
        assert_eq!(s.target(23 * 60), Some(20));
        assert_eq!(Schedule::default().target(600), None);
    }

    #[test]
    fn a_smooth_schedule_glides_from_step_to_step() {
        let s = day(true);
        assert_eq!(s.target(8 * 60), Some(80));
        // Half way between 8:00 and 22:00.
        assert_eq!(s.target(15 * 60), Some(50));
        assert_eq!(s.target(22 * 60), Some(20));
    }

    #[test]
    fn a_glide_wraps_midnight() {
        let s = day(true);
        // Half way from 22:00 to 8:00 is 3:00.
        assert_eq!(s.target(3 * 60), Some(50));
        // Midnight is 2 h into the 10 h from 22:00 to 8:00, and 22:30 is 30 min in.
        assert_eq!(s.target(0), Some(32));
        assert_eq!(s.target(22 * 60 + 30), Some(23));
    }

    #[test]
    fn one_step_is_that_level_all_day() {
        for smooth in [false, true] {
            let s = Schedule { on: true, smooth, steps: steps(&[(600, 40)]) };
            assert!([0, 599, 600, 1439].iter().all(|m| s.target(*m) == Some(40)), "{smooth}");
        }
    }

    #[test]
    fn steps_are_checked() {
        let s =
            Schedule { on: true, smooth: true, steps: steps(&[(1300, 250), (60, 10), (60, 90), (2000, 5)]) }.checked();
        assert_eq!(s.steps, steps(&[(60, 10), (1300, 100)]));
        let many =
            Schedule { steps: (0..30).map(|i| Step { minute: i * 10, level: 50 }).collect(), ..Schedule::default() };
        assert_eq!(many.checked().steps.len(), Schedule::MAX_STEPS);
    }

    #[test]
    fn a_step_fires_once_and_a_late_tick_catches_it() {
        assert!(due(Some(599), 600, 600));
        assert!(!due(Some(600), 601, 600));
        // A tick a minute late: the skipped step is caught.
        assert!(due(Some(599), 601, 600));
        // After a sleep, or at the first tick, only the exact minute counts.
        assert!(!due(Some(300), 700, 600));
        assert!(due(None, 600, 600) && !due(None, 601, 600));
        assert_eq!(clock(22 * 60 + 5), "22:05");
    }

    #[test]
    fn the_tick_follows_at_a_step_and_glides_between() {
        let steps_only = day(false);
        assert_eq!(steps_only.run(Some(479), 480), Run::Follow(80));
        assert_eq!(steps_only.run(Some(480), 481), Run::Idle);
        let smooth = day(true);
        assert_eq!(smooth.run(Some(479), 480), Run::Follow(80));
        assert_eq!(smooth.run(Some(900), 901), Run::Glide(smooth.target(901).unwrap()));
        let off = Schedule { on: false, ..day(true) };
        assert_eq!(off.run(Some(479), 480), Run::Idle);
        assert_eq!(Schedule { on: true, ..Schedule::default() }.run(None, 0), Run::Idle);
    }

    #[test]
    fn a_step_across_midnight_fires_at_0000() {
        let s = Schedule { on: true, smooth: false, steps: steps(&[(0, 10), (720, 90)]) };
        // A new day has no previous minute, and a tick from the day before still lands on it.
        assert_eq!(s.run(None, 0), Run::Follow(10));
        assert_eq!(s.run(Some(1439), 0), Run::Follow(10));
    }

    #[test]
    fn a_tick_remembers_its_minute_and_carries_it_across_midnight() {
        let mut ticks = Ticks::new();
        assert_eq!(ticks.next(5, 600), Some(None));
        assert_eq!(ticks.next(5, 600), None);
        assert_eq!(ticks.next(5, 601), Some(Some(600)));
        assert_eq!(ticks.next(5, 1439), Some(Some(601)));
        // The first tick of the next day lands at 00:01: 23:59 is -1, so a step at 00:00 is caught.
        let prev = ticks.next(6, 1).unwrap();
        assert_eq!(prev, Some(1439 - 1440));
        let s = Schedule { on: true, smooth: false, steps: steps(&[(0, 10), (720, 90)]) };
        assert_eq!(s.run(prev, 1), Run::Follow(s.target(1).unwrap()));
        // A tick the minute after it was handled sees nothing new.
        assert_eq!(s.run(Some(1), 2), Run::Idle);
    }

    #[test]
    fn a_glide_that_has_reached_its_level_has_nothing_to_do_until_it_moves() {
        let mut holds = Holds::default();
        assert!(holds.moving(50));
        holds.reached(50);
        assert!(!holds.moving(50) && holds.moving(51));
        holds.follow();
        assert!(holds.moving(50));
    }

    #[test]
    fn a_narrow_range_does_not_look_like_a_hand_change() {
        // A 0-10 range: 55 is sent as 6 and reads back as 60.
        let round = |_: &str, l: u32| (l * 10 + 50) / 100 * 10;
        let mut holds = Holds::default();
        holds.sent("a", round("a", 55));
        assert!(holds.glide(55, &levels(&[("a", 60)]), round).is_empty());
        assert_eq!(holds.glide(75, &levels(&[("a", 60)]), round), ["a"]);
    }

    #[test]
    fn a_screen_changed_on_the_monitor_is_held_until_the_next_step() {
        let mut holds = Holds::default();
        holds.sent("a", 50);
        holds.sent("b", 50);
        // The schedule's own level, or a change of 2, is not a hand's.
        assert_eq!(holds.glide(52, &levels(&[("a", 50), ("b", 52)]), same), ["a", "b"]);
        holds.sent("a", 52);
        holds.sent("b", 52);
        // b was turned to 80 on the monitor: held, and left alone from now on.
        assert_eq!(holds.glide(53, &levels(&[("a", 52), ("b", 80)]), same), ["a"]);
        holds.sent("a", 53);
        assert_eq!(holds.glide(54, &levels(&[("a", 53), ("b", 80)]), same), ["a"]);
        // The next step: every screen follows, and the hold clears.
        holds.follow();
        holds.sent("a", 20);
        holds.sent("b", 20);
        assert_eq!(holds.glide(21, &levels(&[("a", 20), ("b", 20)]), same), ["a", "b"]);
    }

    #[test]
    fn a_screen_is_written_only_when_its_level_moves() {
        let mut holds = Holds::default();
        holds.sent("a", 40);
        assert!(holds.glide(40, &levels(&[("a", 40)]), same).is_empty());
        // Never sent to: judged by its own level.
        assert!(holds.glide(40, &levels(&[("b", 40)]), same).is_empty());
        assert_eq!(holds.glide(41, &levels(&[("b", 40)]), same), ["b"]);
    }

    #[test]
    fn a_change_made_in_seam_holds_the_screen() {
        let mut holds = Holds::default();
        holds.sent("a", 30);
        holds.hold("a");
        assert!(holds.glide(31, &levels(&[("a", 30)]), same).is_empty());
        holds.follow();
        assert_eq!(holds.glide(31, &levels(&[("a", 30)]), same), ["a"]);
    }

    #[test]
    fn a_second_try_at_a_step_sets_only_the_screen_that_missed_it_and_keeps_a_hand_change() {
        // 22:00, a step to 20: a took it, b was asleep and still has the morning's 80.
        let mut holds = Holds::default();
        holds.sent("b", 80);
        holds.follow();
        holds.sent("a", 20);
        // Then a's slider went to 40.
        holds.hold("a");
        assert_eq!(holds.glide(20, &levels(&[("a", 40), ("b", 80)]), same), ["b"]);
    }

    #[test]
    fn a_step_that_is_incomplete_or_out_of_range_is_dropped_and_the_rest_kept() {
        let json = r#"{"on":true,"steps":[{"minute":450},{"level":70},{"minute":-5,"level":10},{"minute":1500,"level":10},{"minute":600,"level":101},{"minute":480,"level":60},"x"]}"#;
        let s: Schedule = serde_json::from_str(json).unwrap();
        assert!(s.on);
        assert_eq!(s.steps, steps(&[(600, 100), (480, 60)]));
        let none: Schedule = serde_json::from_str(r#"{"on":true,"steps":null}"#).unwrap();
        assert!(none.on && none.steps.is_empty());
    }

    #[test]
    fn a_flat_stretch_is_reached_when_every_screen_not_held_was_read() {
        let ids: Vec<String> = ["a", "b"].map(String::from).into();
        let mut holds = Holds::default();
        // Both read, one already at the target: reached.
        assert!(holds.plateau(&ids, &levels(&[("a", 50), ("b", 40)]), false));
        // One asleep (no level): not yet, so it is set when it wakes.
        assert!(!holds.plateau(&ids, &levels(&[("a", 50)]), false));
        // Nothing read at all, or a failed write: not reached.
        assert!(!holds.plateau(&ids, &[], false));
        assert!(!holds.plateau(&ids, &levels(&[("a", 50), ("b", 40)]), true));
        // A held screen is left alone on purpose, even with no level.
        holds.hold("b");
        assert!(holds.plateau(&ids, &levels(&[("a", 50)]), false));
        // The retry of a failed step: the second try reads both and reaches.
        holds.follow();
        assert!(!holds.plateau(&ids, &levels(&[("a", 50)]), true));
        assert!(holds.plateau(&ids, &levels(&[("a", 50), ("b", 50)]), false));
        assert!(!holds.plateau(&[], &[], false));
    }

    #[test]
    fn the_schedule_reads_leniently() {
        let s: Schedule = serde_json::from_str(r#"{"on":true}"#).unwrap();
        assert_eq!(s, Schedule { on: true, smooth: false, steps: vec![] });
        let s: Schedule = serde_json::from_str(r#"{"smooth":true,"steps":[{"minute":450,"level":70}]}"#).unwrap();
        assert_eq!(s.steps, steps(&[(450, 70)]));
    }
}
