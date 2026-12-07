//! The Step list of Brightness by time of day: the rules for its rows, apart from drawing them. Rows keep
//! their place while the page is open, so a row never moves under the pointer.

use seam::display::schedule::{Schedule, Step, clock};
use serde_json::{Value, json};

/// The grid the time Selects offer, in minutes.
pub const GRID: u32 = 15;
const DAY: u32 = 1440;

/// What turning the schedule on starts with: 70% at 07:30 and 25% at 22:30.
pub const FIRST_STEPS: [Step; 2] = [Step { minute: 450, level: 70 }, Step { minute: 1350, level: 25 }];

/// Every time of the grid, "00:00" to "23:45".
pub fn grid() -> impl Iterator<Item = u32> {
    (0..DAY).step_by(GRID as usize)
}

/// The steps in the order the rows show them: the order kept so far, then any step it doesn't know, as the config has them (sorted).
pub fn in_order(order: &[u32], steps: &[Step]) -> Vec<Step> {
    let mut seen = Vec::new();
    let known = order.iter().filter(move |m| {
        let first = !seen.contains(*m);
        seen.push(**m);
        first
    });
    let known: Vec<Step> = known.filter_map(|m| steps.iter().find(|s| s.minute == *m).copied()).collect();
    let rest = steps.iter().filter(|s| !order.contains(&s.minute)).copied();
    known.into_iter().chain(rest).collect()
}

/// The step "Add a step" makes: an hour after the last row, at its level, or the next free time of the grid
/// when that one is taken. `None` at the most steps.
pub fn added(steps: &[Step], last: Option<Step>) -> Option<Step> {
    if steps.len() >= Schedule::MAX_STEPS {
        return None;
    }
    let last = last.or_else(|| steps.last().copied()).unwrap_or(FIRST_STEPS[0]);
    let mut minute = (last.minute + 60) % DAY;
    while steps.iter().any(|s| s.minute == minute) {
        minute = (minute + GRID) % DAY;
    }
    Some(Step { minute, ..last })
}

/// `steps` with the one at `minute` moved to `to`. A time another step has is refused.
pub fn retimed(steps: &[Step], minute: u32, to: u32) -> Option<Vec<Step>> {
    if to >= DAY || (to != minute && steps.iter().any(|s| s.minute == to)) {
        return None;
    }
    Some(steps.iter().map(|s| if s.minute == minute { Step { minute: to, ..*s } } else { *s }).collect())
}

/// `steps` with the one at `minute` set to `level`.
pub fn releveled(steps: &[Step], minute: u32, level: u32) -> Vec<Step> {
    steps.iter().map(|s| if s.minute == minute { Step { level: level.min(100), ..*s } } else { *s }).collect()
}

/// `steps` without the one at `minute`, unless it is the last one left.
pub fn removed(steps: &[Step], minute: u32) -> Vec<Step> {
    if steps.len() <= 1 {
        return steps.to_vec();
    }
    steps.iter().filter(|s| s.minute != minute).copied().collect()
}

/// The row order after the step at `from` moved to `to`: in the same place.
pub fn moved_in(order: &[u32], from: u32, to: u32) -> Vec<u32> {
    order.iter().map(|m| if *m == from { to } else { *m }).collect()
}

/// The patch that sets the schedule's steps. The tray sorts them and drops doubles.
pub fn patch(steps: &[Step]) -> Value {
    json!({ "brightness_schedule": { "steps": steps } })
}

/// The second line of the switch while the schedule is on: "70% at 07:30, 25% at 22:30", and for more than
/// three steps the first three, then "and 2 more".
pub fn summary(steps: &[Step]) -> String {
    let each: Vec<String> = steps.iter().take(3).map(|s| format!("{}% at {}", s.level, clock(s.minute))).collect();
    let text = each.join(", ");
    match steps.len().saturating_sub(3) {
        0 => text,
        more => format!("{text} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(minute: u32, level: u32) -> Step {
        Step { minute, level }
    }

    fn many(count: u32) -> Vec<Step> {
        (0..count).map(|i| step(i * 60, 50)).collect()
    }

    #[test]
    fn the_grid_is_every_quarter_hour_of_the_day() {
        let all: Vec<u32> = grid().collect();
        assert_eq!((all.len(), all[0], all[1], all[95]), (96, 0, 15, 1425));
    }

    #[test]
    fn turning_it_on_starts_with_two_steps() {
        assert_eq!(summary(&FIRST_STEPS), "70% at 07:30, 25% at 22:30");
    }

    #[test]
    fn the_summary_names_three_steps_then_counts_the_rest() {
        assert_eq!(summary(&many(3)), "50% at 00:00, 50% at 01:00, 50% at 02:00");
        assert_eq!(summary(&many(5)), "50% at 00:00, 50% at 01:00, 50% at 02:00 and 2 more");
        assert!(summary(&many(4)).ends_with("and 1 more"));
    }

    #[test]
    fn rows_keep_their_order_and_new_steps_come_after_in_the_config_order() {
        let steps = [step(30, 4), step(60, 1), step(120, 2), step(600, 3)];
        let got: Vec<u32> = in_order(&[600, 60], &steps).iter().map(|s| s.minute).collect();
        assert_eq!(got, [600, 60, 30, 120]);
    }

    #[test]
    fn a_minute_twice_in_the_order_is_drawn_once() {
        let got: Vec<u32> = in_order(&[60, 60], &[step(60, 1)]).iter().map(|s| s.minute).collect();
        assert_eq!(got, [60]);
    }

    #[test]
    fn a_row_that_is_gone_from_the_config_is_dropped_from_the_order() {
        let got: Vec<u32> = in_order(&[999, 60], &[step(60, 1)]).iter().map(|s| s.minute).collect();
        assert_eq!(got, [60]);
    }

    #[test]
    fn a_new_step_is_an_hour_after_the_last_row_at_its_level() {
        let steps = [step(450, 70), step(1350, 25)];
        assert_eq!(added(&steps, Some(step(1350, 25))), Some(step(1410, 25)));
        // Past midnight.
        assert_eq!(added(&steps, Some(step(1380, 40))), Some(step(0, 40)));
    }

    #[test]
    fn a_taken_time_moves_to_the_next_free_one_of_the_grid() {
        let steps = [step(450, 70), step(510, 20), step(525, 20)];
        assert_eq!(added(&steps, Some(step(450, 70))), Some(step(540, 70)));
        let steps = [step(450, 70), step(510, 20), step(525, 20), step(540, 20)];
        assert_eq!(added(&steps, Some(step(450, 70))), Some(step(555, 70)));
        // Wraps from the end of the day.
        let steps = [step(1380, 30), step(0, 1), step(15, 1)];
        assert_eq!(added(&steps, Some(step(1380, 30))), Some(step(30, 30)));
    }

    #[test]
    fn nothing_is_added_at_twelve_steps() {
        assert!(added(&many(12), None).is_none());
        assert!(added(&many(11), None).is_some());
    }

    #[test]
    fn a_time_another_step_has_is_refused() {
        let steps = [step(450, 70), step(1350, 25)];
        assert_eq!(retimed(&steps, 450, 1350), None);
        assert_eq!(retimed(&steps, 450, 1440), None);
        assert_eq!(retimed(&steps, 450, 480), Some(vec![step(480, 70), step(1350, 25)]));
        assert_eq!(retimed(&steps, 450, 450), Some(steps.to_vec()));
    }

    #[test]
    fn the_last_step_cant_be_removed() {
        assert_eq!(removed(&[step(450, 70), step(600, 20)], 450), vec![step(600, 20)]);
        assert_eq!(removed(&[step(450, 70)], 450), vec![step(450, 70)]);
    }

    #[test]
    fn a_level_is_set_on_its_own_step_and_stays_in_range() {
        let steps = [step(450, 70), step(1350, 25)];
        assert_eq!(releveled(&steps, 1350, 40), vec![step(450, 70), step(1350, 40)]);
        assert_eq!(releveled(&steps, 1350, 400)[1].level, 100);
    }

    #[test]
    fn a_row_keeps_its_place_when_its_time_changes() {
        assert_eq!(moved_in(&[450, 600, 1350], 600, 15), [450, 15, 1350]);
    }

    #[test]
    fn the_patch_holds_the_steps_only() {
        let got = patch(&[step(450, 70)]);
        assert_eq!(got, json!({ "brightness_schedule": { "steps": [{ "minute": 450, "level": 70 }] } }));
    }
}
