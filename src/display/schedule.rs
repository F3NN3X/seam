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
    /// Sorted by minute, one a minute, at most `Schedule::MAX_STEPS`.
    pub steps: Vec<Step>,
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
    pub fn run(&self, prev: Option<u32>, minute: u32) -> Run {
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
pub fn due(prev: Option<u32>, minute: u32, at: u32) -> bool {
    match prev {
        Some(p) if p < minute && minute - p <= 2 => p < at && at <= minute,
        _ => at == minute,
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
}

impl Holds {
    /// Seam changed this screen outside the schedule (a slider, a shortcut, the API, a workspace).
    pub fn hold(&mut self, id: &str) {
        self.held.insert(id.to_string());
    }

    /// A step begins: every screen follows again.
    pub fn follow(&mut self) {
        self.held.clear();
    }

    /// The schedule set this screen to `level`.
    pub fn sent(&mut self, id: &str, level: u32) {
        self.sent.insert(id.to_string(), level);
    }

    /// Between two steps: given each screen's level now, the ones to write `target` to. A screen
    /// more than 2 away from what was last sent was changed on the monitor, and is held until the
    /// next step. A screen is written only when its level moves by at least 1.
    pub fn glide(&mut self, target: u32, levels: &[(String, u32)]) -> Vec<String> {
        for (id, level) in levels {
            if self.sent.get(id).is_some_and(|sent| level.abs_diff(*sent) > HAND_CHANGE) {
                self.held.insert(id.clone());
            }
        }
        let moves = |(id, level): &&(String, u32)| {
            let last = self.sent.get(id).copied().unwrap_or(*level);
            !self.held.contains(id) && last != target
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
    fn a_screen_changed_on_the_monitor_is_held_until_the_next_step() {
        let mut holds = Holds::default();
        holds.sent("a", 50);
        holds.sent("b", 50);
        // The schedule's own level, or a change of 2, is not a hand's.
        assert_eq!(holds.glide(52, &levels(&[("a", 50), ("b", 52)])), ["a", "b"]);
        holds.sent("a", 52);
        holds.sent("b", 52);
        // b was turned to 80 on the monitor: held, and left alone from now on.
        assert_eq!(holds.glide(53, &levels(&[("a", 52), ("b", 80)])), ["a"]);
        holds.sent("a", 53);
        assert_eq!(holds.glide(54, &levels(&[("a", 53), ("b", 80)])), ["a"]);
        // The next step: every screen follows, and the hold clears.
        holds.follow();
        holds.sent("a", 20);
        holds.sent("b", 20);
        assert_eq!(holds.glide(21, &levels(&[("a", 20), ("b", 20)])), ["a", "b"]);
    }

    #[test]
    fn a_screen_is_written_only_when_its_level_moves() {
        let mut holds = Holds::default();
        holds.sent("a", 40);
        assert!(holds.glide(40, &levels(&[("a", 40)])).is_empty());
        // Never sent to: judged by its own level.
        assert!(holds.glide(40, &levels(&[("b", 40)])).is_empty());
        assert_eq!(holds.glide(41, &levels(&[("b", 40)])), ["b"]);
    }

    #[test]
    fn a_change_made_in_seam_holds_the_screen() {
        let mut holds = Holds::default();
        holds.sent("a", 30);
        holds.hold("a");
        assert!(holds.glide(31, &levels(&[("a", 30)])).is_empty());
        holds.follow();
        assert_eq!(holds.glide(31, &levels(&[("a", 30)])), ["a"]);
    }

    #[test]
    fn the_schedule_reads_leniently() {
        let s: Schedule = serde_json::from_str(r#"{"on":true}"#).unwrap();
        assert_eq!(s, Schedule { on: true, smooth: false, steps: vec![] });
        let s: Schedule = serde_json::from_str(r#"{"smooth":true,"steps":[{"minute":450,"level":70}]}"#).unwrap();
        assert_eq!(s.steps, steps(&[(450, 70)]));
    }
}
