//! What Seam keeps for one screen: how to talk to it over DDC/CI, and what it said it can do.

use super::vcp::{
    BRIGHTNESS_CODES, POWER_ON, Range, SYSTEM_CODES, VCP_COLOR_TEMP, VCP_INPUT, VCP_POWER, brightness_code, shown_codes,
};
use crate::hotkey;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A screen's own settings in `config.json`, under the screen's key (see `identity`). Every field
/// has a default, so a file from before them loads as it was and a screen with nothing set has no entry.
///
/// Keep it a plain derived struct, with no `flatten` or `alias`: `config::lenient` reads its field
/// names from serde to find the keys a newer Seam added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenPrefs {
    /// No DDC/CI at all, for a screen that slows down when asked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blocked: bool,
    /// The code that sets the brightness, when it isn't the default one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness_code: Option<u8>,
    /// The part of the brightness slider's travel the screen uses, in %.
    #[serde(skip_serializing_if = "is_full")]
    pub range: Range,
    /// The codes the screen listed when it was last asked, with the values each one allows. Reading
    /// them takes seconds, so they are kept until "Read controls again".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub caps: BTreeMap<u8, Vec<u8>>,
    /// Codes added by hand, which the screen didn't list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_codes: Vec<u8>,
    /// Two values of the input code (0x60) that one shortcut switches the screen between.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<(u8, u8)>,
    /// The shortcut that switches between `inputs`, in the config's form. Kept with the pair.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_hotkey: Option<String>,
    /// The codes the quick panel shows for this screen, besides its brightness.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub quick_codes: Vec<u8>,
}

fn is_full(range: &Range) -> bool {
    *range == Range::FULL
}

/// The input to switch to: the second of the pair when the screen shows the first, else the first,
/// which is also where an unreadable input goes. A screen can answer with a high byte set.
pub fn next_input((a, b): (u8, u8), current: Option<u32>) -> u8 {
    if current.map(|c| c & 0xFF) == Some(u32::from(a)) { b } else { a }
}

impl ScreenPrefs {
    /// The code that sets this screen's brightness.
    pub fn brightness_code(&self) -> u8 {
        brightness_code(self.brightness_code, &self.caps)
    }

    /// A setting with a list of values (input, color preset): the screen lists them. The others
    /// are continuous and take a %.
    pub fn discrete(&self, code: u8) -> bool {
        self.caps.get(&code).is_some_and(|v| !v.is_empty())
    }

    /// A value that can be sent for a setting with a list: one the screen lists.
    pub fn allows(&self, code: u8, value: u32) -> bool {
        self.caps.get(&code).is_some_and(|list| list.iter().any(|&v| u32::from(v) == value))
    }

    /// The controls the quick panel shows: the codes chosen that the screen still lists, and its color
    /// temperature when it lists that, in the order Monitor controls shows them.
    pub fn quick_shown(&self) -> Vec<u8> {
        let listed = shown_codes(&self.caps, &self.extra_codes, self.brightness_code(), false);
        listed.into_iter().filter(|c| *c == VCP_COLOR_TEMP || self.quick_codes.contains(c)).collect()
    }

    /// The screen lists power with a value that wakes it, so Seam can wake it from standby by hand.
    pub fn can_wake(&self) -> bool {
        !self.blocked && self.allows(VCP_POWER, POWER_ON)
    }

    /// Whether `pair` can be kept: two different inputs, both in the list the screen gave.
    pub fn check_inputs(&self, (a, b): (u8, u8)) -> Result<(), &'static str> {
        if a == b {
            return Err("Pick two different inputs");
        }
        if ![a, b].iter().all(|v| self.allows(VCP_INPUT, u32::from(*v))) {
            return Err("That screen doesn't list that input");
        }
        Ok(())
    }

    /// What a hand edit can't leave: a range that can't be used, a brightness code other than the
    /// three, system codes and repeats among the codes added or chosen for the quick panel, a pair of
    /// one input, and a shortcut with no pair or no keys Seam can register.
    pub fn repair(&mut self) {
        if !self.range.valid() {
            self.range = Range::FULL;
        }
        self.brightness_code = self.brightness_code.filter(|c| BRIGHTNESS_CODES.contains(c));
        let mut kept: Vec<u8> = Vec::new();
        for code in std::mem::take(&mut self.extra_codes) {
            if !SYSTEM_CODES.contains(&code) && !kept.contains(&code) {
                kept.push(code);
            }
        }
        self.extra_codes = kept;
        let mut quick: Vec<u8> = Vec::new();
        for code in std::mem::take(&mut self.quick_codes) {
            if !SYSTEM_CODES.contains(&code) && !quick.contains(&code) {
                quick.push(code);
            }
        }
        self.quick_codes = quick;
        self.inputs = self.inputs.filter(|(a, b)| a != b);
        self.input_hotkey = self.input_hotkey.take().filter(|c| self.inputs.is_some() && hotkey::parse(c).is_some());
    }

    /// Nothing set: the screen needs no entry.
    pub fn is_default(&self) -> bool {
        *self == ScreenPrefs::default()
    }
}

/// A change to a screen's settings, as `screen.prefs` asks for it: only what is given is changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefsChange {
    pub blocked: Option<bool>,
    /// `Some(None)` goes back to the default code.
    pub brightness_code: Option<Option<u8>>,
    pub range: Option<Range>,
    pub extra_codes: Option<Vec<u8>>,
    /// `Some(None)` clears the pair, and with it the shortcut.
    pub inputs: Option<Option<(u8, u8)>>,
    /// `Some(None)` clears the shortcut.
    pub input_hotkey: Option<Option<String>>,
    pub quick_codes: Option<Vec<u8>>,
}

impl PrefsChange {
    pub fn is_empty(&self) -> bool {
        *self == PrefsChange::default()
    }

    /// The settings with this change made, and repaired.
    pub fn apply(&self, prefs: &mut ScreenPrefs) {
        if let Some(blocked) = self.blocked {
            prefs.blocked = blocked;
        }
        if let Some(code) = self.brightness_code {
            prefs.brightness_code = code;
        }
        if let Some(range) = self.range {
            prefs.range = range;
        }
        if let Some(codes) = &self.extra_codes {
            prefs.extra_codes.clone_from(codes);
        }
        if let Some(pair) = self.inputs {
            prefs.inputs = pair;
        }
        if let Some(keys) = &self.input_hotkey {
            prefs.input_hotkey.clone_from(keys);
        }
        if let Some(codes) = &self.quick_codes {
            prefs.quick_codes.clone_from(codes);
        }
        prefs.repair();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_entry_loads_with_the_defaults_and_writes_nothing() {
        let prefs: ScreenPrefs = serde_json::from_str("{}").unwrap();
        assert!(prefs.is_default() && !prefs.blocked && prefs.range == Range(0, 100));
        assert_eq!(serde_json::to_string(&prefs).unwrap(), "{}");
    }

    #[test]
    fn a_range_is_a_pair_in_the_file() {
        let prefs: ScreenPrefs = serde_json::from_str(r#"{"range":[20,80],"caps":{"96":[15,17]}}"#).unwrap();
        assert_eq!((prefs.range, prefs.caps[&0x60].clone()), (Range(20, 80), vec![15, 17]));
        let back: ScreenPrefs = serde_json::from_value(serde_json::to_value(&prefs).unwrap()).unwrap();
        assert_eq!(back, prefs);
    }

    #[test]
    fn screens_pick_their_brightness_code() {
        let mut s = ScreenPrefs::default();
        assert_eq!(s.brightness_code(), 0x10);
        s.caps = BTreeMap::from([(0x12, vec![]), (0x6B, vec![]), (0x60, vec![0x0F, 0x11])]);
        assert_eq!(s.brightness_code(), 0x6B);
        assert!(s.discrete(0x60) && !s.discrete(0x12) && !s.discrete(0x99));
        assert!(s.allows(0x60, 0x11) && !s.allows(0x60, 0x12) && !s.allows(0x12, 5));
        s.brightness_code = Some(0x13);
        assert_eq!(s.brightness_code(), 0x13);
    }

    #[test]
    fn a_change_sets_only_what_it_names() {
        let mut s = ScreenPrefs { blocked: true, range: Range(10, 90), ..ScreenPrefs::default() };
        PrefsChange { brightness_code: Some(Some(0x13)), ..PrefsChange::default() }.apply(&mut s);
        assert_eq!((s.blocked, s.range, s.brightness_code), (true, Range(10, 90), Some(0x13)));
        PrefsChange { blocked: Some(false), brightness_code: Some(None), ..PrefsChange::default() }.apply(&mut s);
        assert_eq!((s.blocked, s.brightness_code), (false, None));
        assert!(PrefsChange::default().is_empty());
    }

    #[test]
    fn a_hand_edit_is_repaired() {
        let mut s = ScreenPrefs {
            range: Range(90, 10),
            brightness_code: Some(0x42),
            extra_codes: vec![0x87, 0x02, 0x87, 0xE2],
            ..ScreenPrefs::default()
        };
        s.repair();
        assert_eq!((s.range, s.brightness_code, s.extra_codes), (Range::FULL, None, vec![0x87, 0xE2]));
        assert!(ScreenPrefs { brightness_code: Some(0x6B), ..ScreenPrefs::default() }.brightness_code().eq(&0x6B));
    }

    #[test]
    fn the_input_to_switch_to_is_the_other_of_the_pair() {
        assert_eq!(next_input((0x0F, 0x11), Some(0x0F)), 0x11);
        assert_eq!(next_input((0x0F, 0x11), Some(0x11)), 0x0F);
        // Unreadable, or an input outside the pair: the first.
        assert_eq!(next_input((0x0F, 0x11), None), 0x0F);
        assert_eq!(next_input((0x0F, 0x11), Some(0x03)), 0x0F);
        // Some screens answer with a high byte set.
        assert_eq!(next_input((0x0F, 0x11), Some(0x0F)), next_input((0x0F, 0x11), Some(0x0100_000F)));
    }

    #[test]
    fn a_pair_is_two_different_inputs_the_screen_lists() {
        let s = ScreenPrefs { caps: BTreeMap::from([(0x60, vec![0x0F, 0x11])]), ..ScreenPrefs::default() };
        assert_eq!(s.check_inputs((0x0F, 0x11)), Ok(()));
        assert_eq!(s.check_inputs((0x0F, 0x0F)), Err("Pick two different inputs"));
        assert_eq!(s.check_inputs((0x0F, 0x03)), Err("That screen doesn't list that input"));
        assert_eq!(ScreenPrefs::default().check_inputs((0x0F, 0x11)), Err("That screen doesn't list that input"));
    }

    #[test]
    fn a_pair_and_its_shortcut_go_together() {
        let keys = Some("Ctrl+Alt+I".to_string());
        let mut s = ScreenPrefs { inputs: Some((0x0F, 0x11)), input_hotkey: keys.clone(), ..ScreenPrefs::default() };
        s.repair();
        assert_eq!((s.inputs, s.input_hotkey.clone()), (Some((0x0F, 0x11)), keys.clone()));
        // Turning the pair off clears the shortcut.
        PrefsChange { inputs: Some(None), ..PrefsChange::default() }.apply(&mut s);
        assert_eq!((s.inputs, s.input_hotkey), (None, None));
        // A hand edit: one input twice, keys without a pair, keys Seam can't register.
        let mut s = ScreenPrefs { inputs: Some((3, 3)), input_hotkey: keys, ..ScreenPrefs::default() };
        s.repair();
        assert!(s.is_default());
        let mut s =
            ScreenPrefs { inputs: Some((3, 4)), input_hotkey: Some("nonsense".into()), ..ScreenPrefs::default() };
        s.repair();
        assert_eq!((s.inputs, s.input_hotkey), (Some((3, 4)), None));
    }

    #[test]
    fn an_old_entry_has_no_pair_and_a_pair_is_a_pair_in_the_file() {
        let old: ScreenPrefs = serde_json::from_str(r#"{"blocked":true}"#).unwrap();
        assert_eq!((old.inputs, old.input_hotkey), (None, None));
        let s: ScreenPrefs = serde_json::from_str(r#"{"inputs":[15,17],"input_hotkey":"Ctrl+Alt+I"}"#).unwrap();
        assert_eq!(s.inputs, Some((0x0F, 0x11)));
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"inputs":[15,17],"input_hotkey":"Ctrl+Alt+I"}"#);
    }

    #[test]
    fn an_old_entry_has_no_quick_codes_and_chosen_ones_round_trip() {
        let old: ScreenPrefs = serde_json::from_str(r#"{"blocked":true}"#).unwrap();
        assert!(old.quick_codes.is_empty());
        let s: ScreenPrefs = serde_json::from_str(r#"{"quick_codes":[18,135]}"#).unwrap();
        assert_eq!(s.quick_codes, vec![0x12, 0x87]);
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"quick_codes":[18,135]}"#);
        let back: ScreenPrefs = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        // None chosen writes nothing.
        assert_eq!(serde_json::to_string(&ScreenPrefs::default()).unwrap(), "{}");
    }

    #[test]
    fn the_quick_panel_shows_the_chosen_codes_the_screen_still_lists() {
        let mut s = ScreenPrefs {
            caps: BTreeMap::from([(0x10, vec![]), (0x12, vec![]), (0x60, vec![0x0F, 0x11]), (0x87, vec![])]),
            quick_codes: vec![0x87, 0x12, 0x14, 0x10],
            ..ScreenPrefs::default()
        };
        // 0x14 isn't listed any more and brightness is always there: both are dropped, and the rest
        // come in the order Monitor controls shows them.
        assert_eq!(s.quick_shown(), vec![0x12, 0x87]);
        // A code added by hand counts as listed.
        s.extra_codes = vec![0xE2];
        s.quick_codes.push(0xE2);
        assert_eq!(s.quick_shown(), vec![0x12, 0x87, 0xE2]);
        // A screen whose codes aren't known shows none.
        let unread = ScreenPrefs { quick_codes: vec![0x12], ..ScreenPrefs::default() };
        assert!(unread.quick_shown().is_empty());
    }

    #[test]
    fn a_screen_that_lists_color_temperature_shows_it_without_being_asked() {
        let mut s = ScreenPrefs { caps: BTreeMap::from([(0x0C, vec![]), (0x12, vec![])]), ..ScreenPrefs::default() };
        assert_eq!(s.quick_shown(), vec![0x0C]);
        s.quick_codes = vec![0x12];
        assert_eq!(s.quick_shown(), vec![0x12, 0x0C]);
        // Not listed, not shown.
        assert!(ScreenPrefs { quick_codes: vec![0x0C], ..ScreenPrefs::default() }.quick_shown().is_empty());
    }

    #[test]
    fn a_screen_can_be_woken_only_when_it_lists_power_on_and_isnt_blocked() {
        let power = BTreeMap::from([(0xD6, vec![1, 5])]);
        assert!(ScreenPrefs { caps: power.clone(), ..ScreenPrefs::default() }.can_wake());
        assert!(!ScreenPrefs { caps: power, blocked: true, ..ScreenPrefs::default() }.can_wake());
        assert!(!ScreenPrefs { caps: BTreeMap::from([(0xD6, vec![4, 5])]), ..ScreenPrefs::default() }.can_wake());
        assert!(!ScreenPrefs::default().can_wake());
    }

    #[test]
    fn a_change_sets_the_quick_codes_and_a_hand_edit_is_repaired() {
        let mut s = ScreenPrefs::default();
        PrefsChange { quick_codes: Some(vec![0x12, 0x02, 0x12, 0x87]), ..PrefsChange::default() }.apply(&mut s);
        assert_eq!(s.quick_codes, vec![0x12, 0x87]);
        PrefsChange { quick_codes: Some(vec![]), ..PrefsChange::default() }.apply(&mut s);
        assert!(s.is_default());
    }
}
