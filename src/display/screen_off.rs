//! The screen timeout: how long Windows waits before it turns the screens off, plugged in and on
//! battery. The values and their names are here; reading and writing the power plan is in `power`.

use serde::{Deserialize, Serialize};

/// What Windows writes for a timeout of "never": some PCs keep this instead of 0.
const WINDOWS_NEVER: u32 = 0x7FFF_FFFF;

/// The timeouts Seam offers, in seconds, from a minute up; 0 is never and goes last.
pub const TIMEOUTS: [u32; 16] =
    [60, 120, 180, 300, 600, 900, 1200, 1500, 1800, 2700, 3600, 7200, 10_800, 14_400, 18_000, 0];

/// `power.screen_off`: the timeouts of the active power plan, in seconds, 0 for never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenOffView {
    /// The PC has a battery, so it has an on battery timeout too.
    pub battery: bool,
    pub plugged_in: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_battery: Option<u32>,
}

/// A timeout as the plan keeps it, as seconds with 0 for never.
pub fn from_plan(raw: u32) -> u32 {
    if raw == WINDOWS_NEVER { 0 } else { raw }
}

/// "5 min", "1 h", "Never".
pub fn label(seconds: u32) -> String {
    match seconds {
        0 => "Never".into(),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// One choice of the Select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub seconds: u32,
    pub label: String,
    /// False for the current value when Seam doesn't offer it.
    pub listed: bool,
}

/// The choices, with `current` as one of its own when the list doesn't have it, between the values on
/// either side of it and before Never.
pub fn choices(current: u32) -> Vec<Choice> {
    let choice = |seconds| Choice { seconds, label: label(seconds), listed: TIMEOUTS.contains(&seconds) };
    let mut all: Vec<u32> = TIMEOUTS.to_vec();
    if !all.contains(&current) {
        let at = all.iter().position(|&s| s == 0 || s > current).unwrap_or(all.len());
        all.insert(at, current);
    }
    all.into_iter().map(choice).collect()
}

/// A timeout Seam may write: one of the list.
pub fn check(seconds: u32) -> Result<(), &'static str> {
    TIMEOUTS.contains(&seconds).then_some(()).ok_or("Pick a time from the list")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_runs_from_a_minute_to_five_hours_and_ends_with_never() {
        let names: Vec<String> = TIMEOUTS.iter().map(|&s| label(s)).collect();
        assert_eq!(
            names,
            [
                "1 min", "2 min", "3 min", "5 min", "10 min", "15 min", "20 min", "25 min", "30 min", "45 min", "1 h",
                "2 h", "3 h", "4 h", "5 h", "Never"
            ]
        );
    }

    #[test]
    fn windows_never_reads_as_never() {
        assert_eq!((from_plan(0), from_plan(0x7FFF_FFFF), from_plan(300)), (0, 0, 300));
    }

    #[test]
    fn a_value_off_the_list_is_its_own_choice_in_order() {
        let got = choices(7 * 60);
        let at = got.iter().position(|c| !c.listed).unwrap();
        assert_eq!((got[at].seconds, got[at].label.as_str()), (420, "7 min"));
        assert_eq!((got[at - 1].seconds, got[at + 1].seconds), (300, 600));
        assert_eq!(got.len(), TIMEOUTS.len() + 1);
        // Past the last hour it still comes before Never.
        let late = choices(6 * 3600);
        assert_eq!((late[late.len() - 2].label.as_str(), late.last().unwrap().seconds), ("6 h", 0));
        assert_eq!(choices(45).first().map(|c| (c.seconds, c.listed)), Some((45, false)));
        assert_eq!(label(45), "45 s");
    }

    #[test]
    fn a_value_on_the_list_adds_nothing() {
        assert!(choices(900).iter().all(|c| c.listed) && choices(0).len() == TIMEOUTS.len());
    }

    #[test]
    fn only_listed_values_are_written() {
        assert!(check(300).is_ok() && check(0).is_ok());
        assert!(check(299).is_err() && check(0x7FFF_FFFF).is_err());
    }
}
