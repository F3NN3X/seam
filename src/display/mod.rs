//! What Windows has set on each screen: its mode, rotation, scale and HDR, and changing them. Also
//! each screen's brightness and DDC/CI controls.
//!
//! The types are shared with the settings window. Reading and writing them is Windows only.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[cfg(windows)]
pub mod brightness;
#[cfg(windows)]
mod ccd;
pub mod color;
#[cfg(windows)]
pub mod ddc;
pub mod edid;
pub mod history;
pub mod icc;
pub mod identity;
pub mod marker;
#[cfg(windows)]
mod modes;
pub mod nightlight;
#[cfg(windows)]
pub mod nightlight_reg;
#[cfg(windows)]
pub mod power;
mod prefs;
mod rules;
pub mod schedule;
pub mod screen_off;
pub mod theme;
#[cfg(windows)]
pub mod theme_reg;
pub mod vcp;
#[cfg(windows)]
pub mod veil;
#[cfg(windows)]
pub mod wcs;
#[cfg(windows)]
mod wmi;
#[cfg(windows)]
mod write;

#[cfg(windows)]
pub use ccd::screens;
#[cfg(windows)]
pub use modes::forget_modes;
pub use prefs::{PrefsChange, ScreenPrefs, next_input};
pub use rules::turned_size;
pub use schedule::Schedule;
pub use vcp::{
    BrightnessState, BrightnessView, CapsView, ControlView, Group, How, Range, ValuesView, code_name, known_name,
    known_value_name, value_name,
};
#[cfg(windows)]
pub use write::{
    Applied, Snapshot, apply, apply_as, hdr_now, persist, restore, restore_saved, restore_saved_unlocked, snapshot,
};

/// How long a risky change waits to be kept before the tray puts the screens back.
pub const REVERT_AFTER: Duration = Duration::from_secs(15);

/// The scales Windows offers, as percentages. A screen offers the first few.
pub const DPI_STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// A screen as `display.state` reports it, keyed by the screen's id in `monitors::enumerate`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenView {
    pub id: String,
    /// What the screen's own settings are kept under: its model and serial number, or its id when
    /// it has no serial number.
    pub key: String,
    /// Line Up number, from 1. A screen that is off is numbered after those in use.
    pub number: u32,
    pub name: String,
    pub primary: bool,
    /// False: connected but not in use.
    pub active: bool,
    /// `None` when not active.
    pub mode: Option<ModeNow>,
    /// Biggest first.
    pub resolutions: Vec<Resolution>,
    pub recommended: Option<(u32, u32)>,
    /// 0, 90, 180 or 270.
    pub rotation: u32,
    /// `None` when Windows won't say.
    pub scale: Option<ScaleView>,
    /// `None`: not supported.
    pub hdr: Option<bool>,
    /// What the screen reports in its EDID. `None` when it can't be read.
    #[serde(default)]
    pub edid: Option<edid::EdidView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeNow {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
    /// High to low.
    pub rates: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleView {
    pub current: u32,
    pub recommended: u32,
    pub offered: Vec<u32>,
}

/// One change to one screen, as `display.set` asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Mode {
        width: u32,
        height: u32,
        hz: u32,
    },
    /// 0, 90, 180 or 270.
    Rotation(u32),
    Scale(u32),
    Hdr(bool),
    /// Turn the screen on or off.
    Active(bool),
    /// Make it the main screen.
    Primary,
}

impl Change {
    /// What saves the change after it is kept, the same family of calls that applied it.
    pub fn saved_by(self) -> Saved {
        match self {
            Change::Mode { .. } | Change::Rotation(_) => Saved::Gdi,
            Change::Active(_) => Saved::Ccd,
            Change::Hdr(_) | Change::Scale(_) | Change::Primary => Saved::Already,
        }
    }

    /// A change that can leave a screen black or hard to use, so it waits to be kept and goes back
    /// on its own.
    pub fn risky(self) -> bool {
        matches!(self, Change::Mode { .. } | Change::Rotation(_) | Change::Hdr(_) | Change::Active(_))
    }
}

/// How a change that waited is saved once it is kept: the way it was applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// Through GDI: the mode is issued again to be saved.
    Gdi,
    /// Through the display configuration: it is saved to Windows' database.
    Ccd,
    /// Windows saved it itself when it was made.
    Already,
}

/// A risky change waiting to be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingView {
    pub seconds_left: u32,
}

/// `display.state`: the screens, the change waiting to be kept, and whether the last change that
/// didn't wait can be undone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayState {
    pub screens: Vec<ScreenView>,
    pub pending: Option<PendingView>,
    pub can_undo: bool,
}

/// Whole seconds left, counting a part of one as one, so it never shows 0 while there is time.
pub fn seconds_left(left: Duration) -> u32 {
    left.as_millis().div_ceil(1000) as u32
}

/// The refresh rates a driver lists, by resolution.
pub type RawModes = BTreeMap<(u32, u32), Vec<u32>>;

/// Add one of the driver's modes: only 24 bits or more, and a real refresh rate.
pub fn add_mode(map: &mut RawModes, (width, height): (u32, u32), bits: u32, hz: u32) {
    if bits < 24 || hz <= 1 {
        return;
    }
    let rates = map.entry((width, height)).or_default();
    if !rates.contains(&hz) {
        rates.push(hz);
    }
}

/// The driver's modes grouped by resolution, biggest first, each with its rates high to low.
/// Depending on the driver the list follows the native orientation, so it is turned to match
/// `current` when only the turned size is in it.
pub fn resolutions(map: RawModes, current: (u32, u32)) -> Vec<Resolution> {
    let turned = !map.contains_key(&current) && map.contains_key(&(current.1, current.0));
    let mut list: Vec<Resolution> = map
        .into_iter()
        .map(|((w, h), mut rates)| {
            rates.sort_unstable_by(|a, b| b.cmp(a));
            let (width, height) = if turned { (h, w) } else { (w, h) };
            Resolution { width, height, rates }
        })
        .collect();
    list.sort_by_key(|r| std::cmp::Reverse((u64::from(r.width) * u64::from(r.height), r.width)));
    list
}

/// Degrees from the display config's rotation: identity, 90, 180 and 270 are 1 to 4.
pub fn rotation_degrees(code: i32) -> u32 {
    match code {
        2 => 90,
        3 => 180,
        4 => 270,
        _ => 0,
    }
}

/// The scale Windows has, recommends and offers, from the three values it reports. They are
/// steps relative to the recommended scale, and the minimum is always minus the recommended step.
pub fn scale_view(min: i32, cur: i32, max: i32) -> Option<ScaleView> {
    let recommended = -min;
    let (current, max) = (recommended + cur, (recommended + max).min(DPI_STEPS.len() as i32 - 1));
    if recommended < 0 || recommended > max || current < 0 || current > max {
        return None;
    }
    Some(ScaleView {
        current: DPI_STEPS[current as usize],
        recommended: DPI_STEPS[recommended as usize],
        offered: DPI_STEPS[..=max as usize].to_vec(),
    })
}

/// The value to send Windows for `pct`, relative to the recommended scale (`-min`), if the screen
/// offers it: never beyond `max`.
pub fn scale_step(min: i32, max: i32, pct: u32) -> Option<i32> {
    let rel = DPI_STEPS.iter().position(|&s| s == pct)? as i32 + min;
    (rel <= max).then_some(rel)
}

/// HDR from the newer advanced color report: bit 4 is supported, bit 5 is on.
pub fn hdr_from_color2(bits: u32) -> Option<bool> {
    (bits & 1 << 4 != 0).then_some(bits & 1 << 5 != 0)
}

/// HDR from the older advanced color report, before Windows 11 24H2, where advanced color is
/// HDR: bit 0 is supported, bit 1 is on, and bit 3 says the screen is only wide color.
pub fn hdr_from_color(bits: u32) -> Option<bool> {
    (bits & 1 != 0 && bits & 1 << 3 == 0).then_some(bits & 1 << 1 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_that_can_blank_a_screen_is_risky() {
        let mode = Change::Mode { width: 1920, height: 1080, hz: 60 };
        assert!([mode, Change::Rotation(90), Change::Active(false), Change::Active(true)].iter().all(|c| c.risky()));
        assert!([Change::Hdr(true), Change::Hdr(false)].iter().all(|c| c.risky()));
        assert!(![Change::Scale(150), Change::Primary].iter().any(|c| c.risky()));
    }

    #[test]
    fn a_kept_change_is_saved_the_way_it_was_made() {
        let mode = Change::Mode { width: 1920, height: 1080, hz: 60 };
        assert_eq!([mode.saved_by(), Change::Rotation(90).saved_by()], [Saved::Gdi, Saved::Gdi]);
        assert_eq!([Change::Active(true).saved_by(), Change::Active(false).saved_by()], [Saved::Ccd, Saved::Ccd]);
        assert_eq!(Change::Hdr(true).saved_by(), Saved::Already);
        // Every change that waits to be kept has a way to be saved, and none that is saved at once needs one.
        assert!([Change::Scale(150), Change::Primary].iter().all(|c| !c.risky() && c.saved_by() == Saved::Already));
    }

    #[test]
    fn a_part_of_a_second_counts_as_a_second() {
        assert_eq!(seconds_left(REVERT_AFTER), 15);
        assert_eq!(seconds_left(Duration::from_millis(14_001)), 15);
        assert_eq!(seconds_left(Duration::from_millis(1)), 1);
        assert_eq!(seconds_left(Duration::ZERO), 0);
    }

    #[test]
    fn scales_stay_among_those_offered() {
        // Recommended 150% (min = -2), at most 250% (max = 4).
        assert_eq!(
            (scale_step(-2, 4, 100), scale_step(-2, 4, 150), scale_step(-2, 4, 250)),
            (Some(-2), Some(0), Some(4))
        );
        // 300%: saved on a 4K screen, refused on this one.
        assert_eq!(scale_step(-2, 4, 300), None);
        assert_eq!(scale_step(-2, 4, 110), None);
    }

    #[test]
    fn scale_view_reads_steps_relative_to_the_recommended_scale() {
        let view = scale_view(-2, 0, 4).unwrap();
        assert_eq!((view.current, view.recommended), (150, 150));
        assert_eq!(view.offered, vec![100, 125, 150, 175, 200, 225, 250]);
        assert_eq!(scale_view(-2, 2, 4).unwrap().current, 200);
        // Never more than the table has.
        assert_eq!(scale_view(0, 0, 40).unwrap().offered.len(), DPI_STEPS.len());
        // A current scale outside what is offered is not believed.
        assert_eq!(scale_view(-2, 5, 4), None);
        assert_eq!(scale_view(-2, -3, 4), None);
        assert_eq!(scale_view(1, 0, 4), None);
    }

    #[test]
    fn modes_group_by_resolution_biggest_first_with_rates_high_to_low() {
        let mut map = RawModes::new();
        for (size, bits, hz) in [
            ((1920, 1080), 32, 60),
            ((3840, 2160), 32, 60),
            ((3840, 2160), 32, 240),
            ((3840, 2160), 32, 240),
            ((3840, 2160), 32, 144),
            ((1280, 720), 16, 60),
            ((1280, 720), 32, 1),
        ] {
            add_mode(&mut map, size, bits, hz);
        }
        let list = resolutions(map, (3840, 2160));
        let sizes: Vec<_> = list.iter().map(|r| (r.width, r.height)).collect();
        assert_eq!(sizes, vec![(3840, 2160), (1920, 1080)]);
        assert_eq!(list[0].rates, vec![240, 144, 60]);
    }

    #[test]
    fn a_list_in_the_native_orientation_is_turned_to_the_current_one() {
        let mut map = RawModes::new();
        add_mode(&mut map, (1920, 1080), 32, 60);
        add_mode(&mut map, (1080, 1920), 32, 60);
        let same = resolutions(map.clone(), (1080, 1920));
        assert_eq!(same.len(), 2);
        let mut landscape = RawModes::new();
        add_mode(&mut landscape, (1920, 1080), 32, 60);
        let turned = resolutions(landscape, (1080, 1920));
        assert_eq!((turned[0].width, turned[0].height), (1080, 1920));
    }

    #[test]
    fn rotation_codes_become_degrees() {
        assert_eq!([1, 2, 3, 4, 0, 9].map(rotation_degrees), [0, 90, 180, 270, 0, 0]);
    }

    #[test]
    fn hdr_reads_supported_and_on() {
        assert_eq!(hdr_from_color2(0), None);
        assert_eq!(hdr_from_color2(1 << 4), Some(false));
        assert_eq!(hdr_from_color2(1 << 4 | 1 << 5), Some(true));
        assert_eq!(hdr_from_color(0), None);
        assert_eq!(hdr_from_color(1), Some(false));
        assert_eq!(hdr_from_color(1 | 1 << 1), Some(true));
        // Wide color only is not HDR.
        assert_eq!(hdr_from_color(1 | 1 << 1 | 1 << 3), None);
    }
}
