//! What Seam keeps for one screen: how to talk to it over DDC/CI, and what it said it can do.

use super::vcp::{BRIGHTNESS_CODES, Range, SYSTEM_CODES, brightness_code};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A screen's own settings in `config.json`, under the screen's key (see `identity`). Every field
/// has a default, so a file from before them loads as it was and a screen with nothing set has no entry.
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
}

fn is_full(range: &Range) -> bool {
    *range == Range::FULL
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

    /// What a hand edit can't leave: a range that can't be used, a brightness code other than the
    /// three, or system codes and repeats among the codes added.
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
}
