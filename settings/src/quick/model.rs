//! What the quick panel shows, worked out from what the tray said: no windows, so it can be tested.

use gpui_kit::ScrollDelta;
use seam::config::Config;
use seam::display::vcp::VCP_COLOR_TEMP;
use seam::display::{BrightnessView, How, ScreenView};
use serde_json::Value;

/// How far one notch of the mouse wheel moves a slider.
const WHEEL_STEP: i32 = 2;
/// How many pixels of a smooth scroll (a touchpad) make one notch.
const PIXELS_PER_NOTCH: f32 = 40.;
/// The Windows wheel delta of one notch.
const UNITS_PER_NOTCH: f32 = 120.;
/// The lines one notch is, as Windows has it unless the user changed it.
const LINES_PER_NOTCH: f32 = 3.;

/// A screen with something to show: its brightness, the controls chosen for it, or an input pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenRow {
    pub id: String,
    pub number: u32,
    pub name: String,
    /// The slider's value, for a screen with brightness.
    pub brightness: Option<u32>,
    /// The chosen controls the screen still lists, in the order Monitor controls shows them.
    pub codes: Vec<u8>,
    /// The screen has two inputs to go between.
    pub pair: bool,
    /// The screen lists the power value that wakes it from standby.
    pub wake: bool,
}

impl ScreenRow {
    /// "Screen 1, PG32UCDM": the number and name the screen chips write.
    pub fn label(&self) -> String {
        format!("Screen {}, {}", self.number, self.name)
    }
}

/// The screens in use that have something to show, in screen-number order. A screen that is off, or
/// that nothing can be set on, has no row.
pub fn screen_rows(screens: &[ScreenView], brightness: &[BrightnessView], config: &Config) -> Vec<ScreenRow> {
    let mut rows: Vec<ScreenRow> = screens
        .iter()
        .filter(|s| s.active)
        .filter_map(|s| {
            let prefs = config.screens.get(&s.key);
            let blocked = prefs.is_some_and(|p| p.blocked);
            let level = brightness.iter().find(|b| b.id == s.id).filter(|b| b.how != How::None);
            let row = ScreenRow {
                id: s.id.clone(),
                number: s.number,
                name: s.name.clone(),
                brightness: level.map(|b| b.level.unwrap_or(100)),
                codes: prefs.filter(|_| !blocked).map(|p| p.quick_shown()).unwrap_or_default(),
                pair: !blocked && prefs.is_some_and(|p| p.inputs.is_some()),
                wake: prefs.is_some_and(|p| p.can_wake()),
            };
            (row.brightness.is_some() || !row.codes.is_empty() || row.pair || row.wake).then_some(row)
        })
        .collect();
    rows.sort_by_key(|r| r.number);
    rows
}

/// The All screens slider: with two screens or more that have brightness, where it starts, which is
/// their average, rounded.
pub fn all_screens_level(rows: &[ScreenRow]) -> Option<u32> {
    let levels: Vec<u32> = rows.iter().filter_map(|r| r.brightness).collect();
    let count = u32::try_from(levels.len()).ok().filter(|n| *n >= 2)?;
    Some((levels.iter().sum::<u32>() + count / 2) / count)
}

/// Where each screen goes when the All screens slider moves from `from` to `to` with the screens linked: by
/// the same amount, so each keeps its offset from the others, stopping at 0 and 100. `levels` are the
/// screens' own levels when the drag began, by id, so a screen that stopped at an end comes back to its offset.
pub fn linked_levels(levels: &[(String, u32)], from: u32, to: u32) -> Vec<(String, u32)> {
    let by = i64::from(to) - i64::from(from);
    levels.iter().map(|(id, now)| (id.clone(), (i64::from(*now) + by).clamp(0, 100) as u32)).collect()
}

/// The wheel's turns added up: a notch is 120 units, the Windows wheel delta. A free-spinning or
/// high-resolution wheel sends less than a notch at a time, so what is left over waits for the next event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel(f32);

impl Wheel {
    /// Add an event. The whole notches it completes, up being positive.
    pub fn turn(&mut self, delta: ScrollDelta) -> i32 {
        let units = match delta {
            // 3 lines is a notch, which is Windows' setting by default.
            ScrollDelta::Lines(by) => by.y * UNITS_PER_NOTCH / LINES_PER_NOTCH,
            ScrollDelta::Pixels(by) => f32::from(by.y) * UNITS_PER_NOTCH / PIXELS_PER_NOTCH,
        };
        // Turning back starts again.
        if units != 0. && self.0 != 0. && units.signum() != self.0.signum() {
            self.0 = 0.;
        }
        self.0 += units;
        let notches = (self.0 / UNITS_PER_NOTCH).trunc();
        self.0 -= notches * UNITS_PER_NOTCH;
        notches as i32
    }
}

/// Where a slider at `current` goes when the wheel turns `notches`, up being positive.
pub fn wheel_level(current: u32, notches: i32) -> u32 {
    (current as i32 + notches * WHEEL_STEP).clamp(0, 100) as u32
}

/// A workspace of this desk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub active: bool,
}

/// This desk's workspaces from `workspaces.list`.
pub fn workspaces(list: &Value) -> Vec<Workspace> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            Some(Workspace {
                id: w["id"].as_str()?.to_string(),
                name: w["name"].as_str()?.to_string(),
                active: w["active"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// A guess at how tall the card is, in logical pixels, for the window it opens in. The panel measures what it
/// draws and corrects the window to it after the first frame.
pub fn estimate_height(rows: &[ScreenRow], night: bool, workspaces: bool) -> f32 {
    const PAD: f32 = 24.;
    const LABEL: f32 = 28.;
    const GROUP_GAP: f32 = 16.;
    const SLIDER: f32 = 52.;
    const CHOICE: f32 = 44.;
    const BUTTON: f32 = 44.;
    const FOOTER: f32 = 56.;
    let mut height = PAD + FOOTER;
    let mut brightness = LABEL;
    if all_screens_level(rows).is_some() {
        brightness += SLIDER;
    }
    for row in rows {
        brightness += if row.brightness.is_some() { SLIDER } else { LABEL };
        brightness += row.codes.len() as f32 * CHOICE;
        if row.pair {
            brightness += BUTTON;
        }
        if row.wake {
            brightness += BUTTON;
        }
    }
    if !rows.is_empty() {
        height += brightness + GROUP_GAP;
    }
    if night {
        height += LABEL + SLIDER + CHOICE + GROUP_GAP;
        // The caption about color temperature.
        if rows.iter().any(|r| r.codes.contains(&VCP_COLOR_TEMP)) {
            height += LABEL;
        }
    }
    if workspaces {
        height += LABEL + CHOICE + GROUP_GAP;
    }
    height
}

/// The id of the workspace in use, if one is.
pub fn active_workspace(list: &[Workspace]) -> Option<&str> {
    list.iter().find(|w| w.active).map(|w| w.id.as_str())
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::{
        ScreenRow, Wheel, active_workspace, all_screens_level, estimate_height, linked_levels, screen_rows,
        wheel_level, workspaces,
    };
    use gpui_kit::{ScrollDelta, point, px};
    use seam::config::Config;
    use seam::display::{BrightnessView, How, ScreenPrefs, ScreenView};
    use serde_json::json;
    use std::collections::BTreeMap;

    fn screen(number: u32, name: &str, active: bool) -> ScreenView {
        ScreenView {
            id: format!("id{number}"),
            key: format!("key{number}"),
            number,
            name: name.into(),
            primary: number == 1,
            active,
            mode: None,
            resolutions: Vec::new(),
            recommended: None,
            rotation: 0,
            scale: None,
            hdr: None,
            edid: None,
        }
    }

    fn level(number: u32, how: How, level: Option<u32>) -> BrightnessView {
        BrightnessView { id: format!("id{number}"), level, how }
    }

    fn row(number: u32, brightness: Option<u32>) -> ScreenRow {
        ScreenRow {
            id: format!("id{number}"),
            number,
            name: "X".into(),
            brightness,
            codes: vec![],
            pair: false,
            wake: false,
        }
    }

    #[test]
    fn all_screens_starts_at_the_average_of_the_screens_with_brightness_rounded() {
        assert_eq!(all_screens_level(&[row(1, Some(40)), row(2, Some(61))]), Some(51));
        assert_eq!(all_screens_level(&[row(1, Some(40)), row(2, Some(60)), row(3, Some(100))]), Some(67));
        assert_eq!(all_screens_level(&[row(1, Some(0)), row(2, Some(1))]), Some(1));
        // A screen with no brightness isn't one of them.
        assert_eq!(all_screens_level(&[row(1, Some(40)), row(2, None), row(3, Some(50))]), Some(45));
        // One screen, or none, has no All screens slider.
        assert_eq!(all_screens_level(&[row(1, Some(40)), row(2, None)]), None);
        assert_eq!(all_screens_level(&[]), None);
    }

    #[test]
    fn linked_screens_move_by_the_same_amount_and_stop_at_the_ends() {
        let levels = [("a".to_string(), 20), ("b".to_string(), 50), ("c".to_string(), 90)];
        let at = |from, to| linked_levels(&levels, from, to).into_iter().map(|(_, l)| l).collect::<Vec<_>>();
        assert_eq!(at(50, 60), [30, 60, 100]);
        assert_eq!(at(50, 30), [0, 30, 70]);
        assert_eq!(at(50, 50), [20, 50, 90]);
        assert!(linked_levels(&[], 10, 20).is_empty());
        // Worked from where the drag began, a trip up and back restores every offset.
        let up = linked_levels(&levels, 50, 80);
        assert_eq!(up.iter().map(|(_, l)| *l).collect::<Vec<_>>(), [50, 80, 100]);
        assert_eq!(linked_levels(&levels, 50, 50), levels);
    }

    #[test]
    fn a_screen_that_can_be_woken_has_a_row_even_with_nothing_else_to_show() {
        let screens = [screen(1, "A", true)];
        let mut config = Config::default();
        config.screens.insert(
            "key1".into(),
            ScreenPrefs { caps: BTreeMap::from([(0xD6, vec![1, 4])]), ..ScreenPrefs::default() },
        );
        let rows = screen_rows(&screens, &[], &config);
        assert_eq!(rows.iter().map(|r| (r.number, r.wake)).collect::<Vec<_>>(), [(1, true)]);
        // Blocked, it has none.
        config.screens.get_mut("key1").unwrap().blocked = true;
        assert!(screen_rows(&screens, &[], &config).is_empty());
    }

    #[test]
    fn the_wheel_moves_a_slider_by_two_a_notch_and_stops_at_its_ends() {
        assert_eq!((wheel_level(50, 1), wheel_level(50, -1), wheel_level(50, 3)), (52, 48, 56));
        assert_eq!((wheel_level(99, 1), wheel_level(1, -2), wheel_level(100, 5), wheel_level(0, -1)), (100, 0, 100, 0));
        assert_eq!(wheel_level(50, 0), 50);
    }

    #[test]
    fn screens_are_rows_by_number_and_only_those_with_something_to_show() {
        let screens =
            [screen(2, "LG TV", true), screen(1, "PG32UCDM", true), screen(3, "HDMI", true), screen(4, "Off", false)];
        let brightness = [level(1, How::Ddc, Some(70)), level(2, How::None, None), level(3, How::Software, None)];
        let rows = screen_rows(&screens, &brightness, &Config::default());
        // Screen 2 has no brightness and nothing chosen, and screen 4 is off.
        let shown: Vec<(u32, Option<u32>)> = rows.iter().map(|r| (r.number, r.brightness)).collect();
        assert_eq!(shown, vec![(1, Some(70)), (3, Some(100))]);
        assert_eq!(rows[0].label(), "Screen 1, PG32UCDM");
    }

    #[test]
    fn a_screen_without_brightness_shows_for_its_chosen_controls_and_input_pair() {
        let screens = [screen(1, "A", true), screen(2, "B", true), screen(3, "HDMI", true)];
        let brightness = [level(1, How::Ddc, Some(30))];
        let mut config = Config::default();
        let listed = BTreeMap::from([(0x12, vec![]), (0x60, vec![0x0F, 0x11])]);
        config.screens.insert(
            "key2".into(),
            ScreenPrefs { caps: listed.clone(), quick_codes: vec![0x12, 0x14], ..ScreenPrefs::default() },
        );
        config.screens.insert("key3".into(), ScreenPrefs { inputs: Some((0x0F, 0x11)), ..ScreenPrefs::default() });
        // A blocked screen answers nothing, so its choices don't show.
        config.screens.insert(
            "key1".into(),
            ScreenPrefs { blocked: true, caps: listed, quick_codes: vec![0x12], ..ScreenPrefs::default() },
        );
        let rows = screen_rows(&screens, &brightness, &config);
        let shown: Vec<(u32, Vec<u8>, bool)> = rows.iter().map(|r| (r.number, r.codes.clone(), r.pair)).collect();
        assert_eq!(shown, vec![(1, vec![], false), (2, vec![0x12], false), (3, vec![], true)]);
        assert_eq!(rows[1].brightness, None);
    }

    #[test]
    fn the_workspaces_of_the_desk_and_the_one_in_use() {
        let list = json!([
            { "id": "a", "name": "Work", "active": false },
            { "id": "b", "name": "Play", "active": true },
            { "name": "No id" },
        ]);
        let found = workspaces(&list);
        assert_eq!(found.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Work", "Play"]);
        assert_eq!(active_workspace(&found), Some("b"));
        assert_eq!(active_workspace(&found[..1]), None);
        assert!(workspaces(&json!(null)).is_empty());
    }

    #[test]
    fn the_first_guess_at_the_height_grows_with_what_is_shown() {
        let one = [row(1, Some(40))];
        let two = [row(1, Some(40)), row(2, Some(60))];
        let base = estimate_height(&one, false, false);
        assert!(estimate_height(&two, false, false) > base);
        assert!(estimate_height(&one, true, false) > base);
        assert!(estimate_height(&one, false, true) > base);
        // With nothing to show but the footer it is still a card.
        assert!(estimate_height(&[], false, false) > 0.);
    }

    fn lines(by: f32) -> ScrollDelta {
        ScrollDelta::Lines(point(0., by))
    }

    #[test]
    fn a_notch_is_three_lines_and_moves_a_slider_by_two() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel_level(50, wheel.turn(lines(3.))), 52);
        assert_eq!(wheel_level(50, wheel.turn(lines(-3.))), 48);
        // Three notches at once.
        assert_eq!(wheel.turn(lines(9.)), 3);
        assert_eq!(wheel.turn(ScrollDelta::Lines(point(3., 0.))), 0);
    }

    #[test]
    fn a_wheel_that_turns_a_part_of_a_notch_at_a_time_adds_up() {
        // A high-resolution wheel: a notch in three events of a line, or twelve of a quarter.
        let mut wheel = Wheel::default();
        assert_eq!([wheel.turn(lines(1.)), wheel.turn(lines(1.)), wheel.turn(lines(1.))], [0, 0, 1]);
        let moved: i32 = (0..12).map(|_| wheel.turn(lines(0.75))).sum();
        assert_eq!(moved, 3);
        // What is left over waits: 2 lines then 2 lines is a notch and a third.
        assert_eq!([wheel.turn(lines(2.)), wheel.turn(lines(2.)), wheel.turn(lines(2.))], [0, 1, 1]);
    }

    #[test]
    fn turning_back_starts_again_and_pixels_count_by_forty() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turn(lines(2.)), 0);
        // Two lines up don't make the next notch down come early.
        assert_eq!([wheel.turn(lines(-2.)), wheel.turn(lines(-1.))], [0, -1]);
        assert_eq!(wheel.turn(ScrollDelta::Pixels(point(px(0.), px(40.)))), 1);
        assert_eq!(wheel.turn(ScrollDelta::Pixels(point(px(0.), px(-20.)))), 0);
        assert_eq!(wheel.turn(ScrollDelta::Pixels(point(px(0.), px(-20.)))), -1);
    }
}
