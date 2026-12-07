//! What the quick panel shows, worked out from what the tray said: no windows, so it can be tested.

use seam::config::Config;
use seam::display::{BrightnessView, How, ScreenView};
use serde_json::Value;

/// How far one notch of the mouse wheel moves a slider.
const WHEEL_STEP: f32 = 2.;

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
            };
            (row.brightness.is_some() || !row.codes.is_empty() || row.pair).then_some(row)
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

/// Where a slider at `current` goes when the wheel turns `lines` notches, up being positive.
pub fn wheel_level(current: u32, lines: f32) -> u32 {
    let to = current as i32 + (lines * WHEEL_STEP).round() as i32;
    to.clamp(0, 100) as u32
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
    }
    if !rows.is_empty() {
        height += brightness + GROUP_GAP;
    }
    if night {
        height += LABEL + SLIDER + CHOICE + GROUP_GAP;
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
        ScreenRow, active_workspace, all_screens_level, estimate_height, screen_rows, wheel_level, workspaces,
    };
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
        }
    }

    fn level(number: u32, how: How, level: Option<u32>) -> BrightnessView {
        BrightnessView { id: format!("id{number}"), level, how }
    }

    fn row(number: u32, brightness: Option<u32>) -> ScreenRow {
        ScreenRow { id: format!("id{number}"), number, name: "X".into(), brightness, codes: vec![], pair: false }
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
    fn the_wheel_moves_a_slider_by_two_a_notch_and_stops_at_its_ends() {
        assert_eq!((wheel_level(50, 1.), wheel_level(50, -1.), wheel_level(50, 3.)), (52, 48, 56));
        assert_eq!(
            (wheel_level(99, 1.), wheel_level(1, -2.), wheel_level(100, 5.), wheel_level(0, -1.)),
            (100, 0, 100, 0)
        );
        assert_eq!(wheel_level(50, 0.), 50);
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
}
