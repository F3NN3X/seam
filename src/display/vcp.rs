//! What a screen's DDC/CI controls are: the brightness range, the codes a screen lists (MCCS), and
//! the names the settings window shows for them. Nothing here talks to a screen.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VCP_BRIGHTNESS: u8 = 0x10;
pub const VCP_INPUT: u8 = 0x60;
pub const VCP_MUTE: u8 = 0x8D;
pub const VCP_POWER: u8 = 0xD6;
/// The color temperature the quick panel shows for every screen that lists it.
pub const VCP_COLOR_TEMP: u8 = 0x0C;
/// The power value that wakes a screen from standby.
pub const POWER_ON: u32 = 1;

/// The codes that can be a screen's brightness, in the order Seam tries them.
pub const BRIGHTNESS_CODES: [u8; 3] = [0x10, 0x13, 0x6B];

/// Codes never offered as controls: commands (reset), read-only values and codes internal to the
/// protocol. `ddc.set` refuses them too.
pub const SYSTEM_CODES: [u8; 23] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x08, 0x0a, 0x0b, 0x1e, 0x1f, 0x52, 0xac, 0xae, 0xb0, 0xb2, 0xb6, 0xc0, 0xc6,
    0xc8, 0xc9, 0xca, 0xdf,
];

/// The part of a slider's travel a screen really uses, in %. The slider runs from 0 to 100, the
/// screen from `lo` to `hi`, which evens out screens that don't light up alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range(pub u32, pub u32);

impl Default for Range {
    fn default() -> Self {
        Range::FULL
    }
}

impl Range {
    pub const FULL: Range = Range(0, 100);

    /// A range that can't be used (a hand-edited file) is the full one: a brightness calculation never panics.
    fn sane(self) -> Range {
        if self.valid() { self } else { Range::FULL }
    }

    /// The slider's value, as the level to send the screen, in %.
    pub fn to_hw(self, pct: u32) -> u32 {
        let Range(lo, hi) = self.sane();
        lo + (pct.min(100) * (hi - lo) + 50) / 100
    }

    /// The level read from the screen, as the slider's value.
    pub fn to_slider(self, hw: u32) -> u32 {
        let Range(lo, hi) = self.sane();
        ((hw.clamp(lo, hi) - lo) * 100 + (hi - lo) / 2) / (hi - lo)
    }

    pub fn valid(self) -> bool {
        self.0 < self.1 && self.1 <= 100
    }
}

/// A code's current value and its maximum, as the screen answers. For a code with a list of values
/// the maximum means nothing: an input can be 0x0F with a maximum of 3.
pub type Vcp = (u32, u32);

/// A continuous setting's value in % of its maximum.
pub fn percent((cur, max): Vcp) -> Option<u32> {
    (max > 0).then(|| ((cur * 100 + max / 2) / max).min(100))
}

/// How a screen's brightness is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The screen's own, over DDC/CI.
    Ddc,
    /// A laptop's built-in screen, through Windows.
    Builtin,
    /// A dark veil over a screen that answers neither.
    Software,
    /// Nothing to set: the screen is off.
    None,
}

/// One screen's brightness, in `brightness.get`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrightnessView {
    pub id: String,
    /// The slider's value, 0 to 100. `None` when it isn't known.
    pub level: Option<u32>,
    pub how: How,
}

/// `brightness.get`, `brightness.set` and `brightness.step`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrightnessState {
    pub screens: Vec<BrightnessView>,
}

/// The codes a screen lists, in `ddc.caps`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapsView {
    pub id: String,
    /// False: the screen doesn't answer over DDC/CI, or DDC/CI is blocked for it.
    pub answers: bool,
    /// Each code the screen lists, with the values it allows for a setting that has a list.
    pub caps: BTreeMap<u8, Vec<u8>>,
}

/// One code's value, in `ddc.values`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlView {
    pub code: u8,
    /// `None`: the screen didn't answer for this code.
    pub current: Option<u32>,
    pub max: Option<u32>,
    /// The values a setting with a list allows. Empty for a continuous one.
    pub values: Vec<u8>,
}

/// `ddc.values`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValuesView {
    pub id: String,
    pub values: Vec<ControlView>,
}

/// How dark the veil is for a software brightness, 0 to 255. Never opaque: the screen stays
/// readable at 0%.
pub fn veil_alpha(pct: u32) -> u8 {
    ((100 - pct.min(100)) * 217 / 100) as u8
}

/// `...vcp(02 10 12 14(05 08 0B) 60(0F 11) D6(01 05))...` becomes {0x02: [], 0x14: [5, 8, 11], ...}.
/// Some screens run the codes together (`vcp(101214)`), so they are read in pairs.
pub fn parse_caps(s: &str) -> BTreeMap<u8, Vec<u8>> {
    let mut out: BTreeMap<u8, Vec<u8>> = BTreeMap::new();
    let Some(i) = s.to_ascii_lowercase().find("vcp(") else { return out };
    let (mut depth, mut last, mut tok) = (1, None, String::new());
    let mut flush = |tok: &mut String, depth: i32| {
        if let Ok(v) = u8::from_str_radix(tok, 16) {
            match (depth, last) {
                (1, _) => {
                    out.entry(v).or_default();
                    last = Some(v);
                }
                (2, Some(l)) => out.entry(l).or_default().push(v),
                _ => {}
            }
        }
        tok.clear();
    };
    for c in s[i + 4..].chars() {
        if c.is_ascii_hexdigit() {
            tok.push(c);
            if tok.len() == 2 {
                flush(&mut tok, depth);
            }
            continue;
        }
        flush(&mut tok, depth);
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    // Mute has only two values, which a screen doesn't always list.
    if let Some(v) = out.get_mut(&VCP_MUTE).filter(|v| v.is_empty()) {
        *v = vec![1, 2];
    }
    out
}

/// Read a run of codes with `read`. Some screens (BenQ EW3270U) answer a code they can't read with
/// the previous answer, so an answer equal to the one before is checked: the code is read again
/// after a witness code (the brightness), and if the second reading copies the witness, the code
/// doesn't really answer.
pub fn read_codes(codes: &[u8], mut read: impl FnMut(u8) -> Option<Vcp>) -> Vec<(u8, Option<Vcp>)> {
    let mut last = None;
    let mut out = Vec::new();
    for &c in codes {
        let mut r = read(c);
        let suspect = r.is_some() && r == last && c != VCP_BRIGHTNESS;
        last = r;
        if suspect {
            let witness = read(VCP_BRIGHTNESS);
            last = witness;
            if witness.is_some() && witness != r {
                let again = read(c);
                last = again;
                r = again.filter(|v| Some(*v) != witness);
            }
        }
        out.push((c, r));
    }
    out
}

/// What a code is called on the Monitor controls page, when it has a name.
pub fn known_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x0c => "Color temperature",
        0x10 => "Brightness",
        0x12 => "Contrast",
        0x13 => "Backlight",
        0x14 => "Color preset",
        0x16 => "Red gain",
        0x18 => "Green gain",
        0x1a => "Blue gain",
        0x60 => "Input",
        0x62 => "Volume",
        0x6b => "White backlight",
        0x6c => "Red black level",
        0x6e => "Green black level",
        0x70 => "Blue black level",
        0x72 => "Gamma",
        0x86 => "Image scaling",
        0x87 => "Sharpness",
        0x8a => "Saturation",
        0x8d => "Mute",
        0x90 => "Hue",
        0xcc => "Menu language",
        0xd6 => "Power",
        0xdc => "Display mode",
        _ => return None,
    })
}

/// What a code is called, or `Code 0x99` when it has no name.
pub fn code_name(code: u8) -> String {
    known_name(code).map_or_else(|| format!("Code {}", hex(code)), String::from)
}

/// `0x0F`.
pub fn hex(code: u8) -> String {
    format!("0x{code:02X}")
}

/// What one value of a code with a list is called, when it has a name.
pub fn known_value_name(code: u8, v: u8) -> Option<String> {
    let named = match (code, v) {
        (0x60, 0x01) => "VGA 1",
        (0x60, 0x02) => "VGA 2",
        (0x60, 0x03) => "DVI 1",
        (0x60, 0x04) => "DVI 2",
        (0x60, 0x05) => "Composite 1",
        (0x60, 0x06) => "Composite 2",
        (0x60, 0x07) => "S-Video 1",
        (0x60, 0x08) => "S-Video 2",
        (0x60, 0x0c) => "Component 1",
        (0x60, 0x0d) => "Component 2",
        (0x60, 0x0e) => "Component 3",
        (0x60, 0x0f) => "DisplayPort 1",
        (0x60, 0x10) => "DisplayPort 2",
        (0x60, 0x11) => "HDMI 1",
        (0x60, 0x12) => "HDMI 2",
        (0x60, 0x1b) => "USB-C",
        (0x14, 0x01) => "sRGB",
        (0x14, 0x02) => "Native",
        (0x14, 0x03) => "4000 K",
        (0x14, 0x04) => "5000 K",
        (0x14, 0x05) => "6500 K",
        (0x14, 0x06) => "7500 K",
        (0x14, 0x07) => "8200 K",
        (0x14, 0x08) => "9300 K",
        (0x14, 0x09) => "10000 K",
        (0x14, 0x0a) => "11500 K",
        (0x14, 0x0b) => "Custom 1",
        (0x14, 0x0c) => "Custom 2",
        (0x14, 0x0d) => "Custom 3",
        (0x86, 0x01) => "1:1",
        (0x86, 0x02) => "Aspect ratio",
        (0x86, 0x03) => "Full height",
        (0x86, 0x04) => "Full width",
        (0x86, 0x05) => "Full screen",
        (0x8d, 0x01) => "Muted",
        (0x8d, 0x02) => "Sound on",
        (0xcc, 0x01) => "Traditional Chinese",
        (0xcc, 0x02) => "English",
        (0xcc, 0x03) => "French",
        (0xcc, 0x04) => "German",
        (0xcc, 0x05) => "Italian",
        (0xcc, 0x06) => "Japanese",
        (0xcc, 0x07) => "Korean",
        (0xcc, 0x08) => "Portuguese",
        (0xcc, 0x09) => "Russian",
        (0xcc, 0x0a) => "Spanish",
        (0xcc, 0x0b) => "Swedish",
        (0xcc, 0x0c) => "Turkish",
        (0xcc, 0x0d) => "Simplified Chinese",
        (0xcc, 0x0e) => "Portuguese (Brazil)",
        (0xdc, 0x00) => "Standard",
        (0xdc, 0x01) => "Productivity",
        (0xdc, 0x02) => "Mixed",
        (0xdc, 0x03) => "Movie",
        (0xdc, 0x04) => "Custom",
        (0xdc, 0x05) => "Games",
        (0xdc, 0x06) => "Sport",
        (0xdc, 0x07) => "Professional",
        // MCCS gamma is (v + 100) / 100, from 1.0 to 3.55.
        (0x72, v) => return Some(format!("{}", f64::from(u32::from(v) + 100) / 100.0)),
        _ => return None,
    };
    Some(named.into())
}

/// What one value of a code with a list is called: `0x99` when it has no name.
pub fn value_name(code: u8, v: u8) -> String {
    known_value_name(code, v).unwrap_or_else(|| hex(v))
}

/// Where the Monitor controls page puts a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Picture,
    Sound,
    Input,
    Other,
}

impl Group {
    /// The group of a code, and its place in it.
    pub fn of(code: u8) -> (Group, usize) {
        const PICTURE: [u8; 7] = [0x12, 0x14, VCP_COLOR_TEMP, 0x87, 0x16, 0x18, 0x1a];
        const SOUND: [u8; 2] = [0x62, VCP_MUTE];
        if let Some(at) = PICTURE.iter().position(|c| *c == code) {
            (Group::Picture, at)
        } else if let Some(at) = SOUND.iter().position(|c| *c == code) {
            (Group::Sound, at)
        } else if code == VCP_INPUT {
            (Group::Input, 0)
        } else {
            (Group::Other, usize::from(code))
        }
    }
}

/// The brightness code of a screen: the one chosen, else 0x10, else 0x13 or 0x6B when the screen
/// lists only those. A screen whose codes aren't known yet gets 0x10.
pub fn brightness_code(chosen: Option<u8>, caps: &BTreeMap<u8, Vec<u8>>) -> u8 {
    let has = |c: &u8| caps.contains_key(c);
    chosen.unwrap_or_else(|| match caps.is_empty() || has(&VCP_BRIGHTNESS) {
        true => VCP_BRIGHTNESS,
        false => [0x13, 0x6B].into_iter().find(has).unwrap_or(VCP_BRIGHTNESS),
    })
}

/// The codes the Monitor controls page can show for a screen: those it lists and those added by
/// hand, without the system codes, the brightness code and power (which turns the screen off), in
/// the order the page shows them. A code with no name is left out unless it was added by hand or
/// `unnamed` asks for it.
pub fn shown_codes(caps: &BTreeMap<u8, Vec<u8>>, extra: &[u8], brightness: u8, unnamed: bool) -> Vec<u8> {
    let mut codes: Vec<u8> = caps
        .keys()
        .copied()
        .chain(extra.iter().copied())
        .filter(|c| !SYSTEM_CODES.contains(c) && *c != brightness && *c != VCP_POWER)
        .filter(|c| unnamed || known_name(*c).is_some() || extra.contains(c))
        .collect();
    codes.sort_by_key(|c| {
        let (group, at) = Group::of(*c);
        (group as u8, at, *c)
    });
    codes.dedup();
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_ranges_never_panic() {
        let r = Range(80, 20);
        assert_eq!((r.to_hw(30), r.to_slider(30)), (30, 30));
        assert_eq!(Range(50, 50).to_slider(70), 70);
        assert_eq!(Range(0, 400).to_hw(100), 100);
    }

    #[test]
    fn ranges_round_trip() {
        let r = Range(20, 80);
        assert_eq!((r.to_hw(0), r.to_hw(100), r.to_hw(50)), (20, 80, 50));
        // 60 levels for 100 positions of the slider: to within one.
        for p in 0..=100 {
            assert!(r.to_slider(r.to_hw(p)).abs_diff(p) <= 1, "{p}");
        }
        assert_eq!((r.to_slider(5), r.to_slider(95)), (0, 100));
        assert_eq!(Range::FULL.to_hw(42), 42);
        assert!(!Range(50, 50).valid() && !Range(0, 101).valid() && Range(0, 100).valid());
        assert_eq!(
            (percent((50, 100)), percent((32, 64)), percent((15, 3)), percent((1, 0))),
            (Some(50), Some(50), Some(100), None)
        );
    }

    #[test]
    fn the_veil_never_hides_the_screen() {
        assert_eq!(veil_alpha(100), 0);
        assert_eq!(veil_alpha(50), 108);
        assert_eq!(veil_alpha(0), 217);
        assert_eq!(veil_alpha(250), 0);
    }

    #[test]
    fn caps_are_parsed() {
        let s = "(prot(monitor)type(LCD)model(AORUS)cmds(01 02 03)vcp(02 10 12 14(05 08 0B) 60( 0F 11 12) 62 D6(01 05) DF)mccs_ver(2.1))";
        let c = parse_caps(s);
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), [0x02, 0x10, 0x12, 0x14, 0x60, 0x62, 0xD6, 0xDF]);
        assert_eq!(c[&0x14], [5, 8, 11]);
        assert_eq!(c[&0x60], [0x0F, 0x11, 0x12]);
        assert!(c[&0x12].is_empty());
        // Run together, upper case, nested values ignored.
        assert_eq!(parse_caps("vcp(10 8D)")[&0x8D], [1, 2]);
        let c = parse_caps("VCP(101214(0102)62)");
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), [0x10, 0x12, 0x14, 0x62]);
        assert_eq!(c[&0x14], [1, 2]);
        assert!(parse_caps("(prot(monitor))").is_empty());
    }

    #[test]
    fn echoed_replies_are_dropped() {
        // A screen that copies the previous answer for 0xE2 (BenQ EW3270U).
        let screen = |c: u8, last: Option<Vcp>| match c {
            0x10 => Some((55, 100)),
            0x12 => Some((45, 100)),
            0x16 | 0x18 => Some((100, 100)),
            _ => last,
        };
        let mut last = None;
        let vals = read_codes(&[0x12, 0xE2, 0x16, 0x18], |c| {
            last = screen(c, last);
            last
        });
        assert_eq!(vals, [(0x12, Some((45, 100))), (0xE2, None), (0x16, Some((100, 100))), (0x18, Some((100, 100)))]);
    }

    #[test]
    fn screens_pick_their_brightness_code() {
        let none = BTreeMap::new();
        assert_eq!(brightness_code(None, &none), 0x10);
        let only_backlight = BTreeMap::from([(0x12, vec![]), (0x6B, vec![]), (0x60, vec![0x0F, 0x11])]);
        assert_eq!(brightness_code(None, &only_backlight), 0x6B);
        assert_eq!(brightness_code(Some(0x13), &only_backlight), 0x13);
        let both = BTreeMap::from([(0x10, vec![]), (0x13, vec![])]);
        assert_eq!(brightness_code(None, &both), 0x10);
        let neither = BTreeMap::from([(0x12, vec![])]);
        assert_eq!(brightness_code(None, &neither), 0x10);
    }

    #[test]
    fn the_page_shows_what_a_screen_lists_in_its_order() {
        let caps = parse_caps("vcp(02 10 12 14(05 08) 16 60(0F 11) 62 8D D6(01 05) E2 F0)");
        let shown = shown_codes(&caps, &[0x87, 0x12], 0x10, false);
        // No system code (0x02), no brightness, no power, none without a name; hand-added codes in, once.
        assert_eq!(shown, [0x12, 0x14, 0x87, 0x16, 0x62, 0x8D, 0x60]);
        // With 0x13 as the brightness code, 0x10 is a control like any other.
        assert!(shown_codes(&caps, &[], 0x13, false).contains(&0x10));
        // A code with no name needs adding by hand, or asking for.
        assert_eq!(shown_codes(&caps, &[0xE2], 0x10, false).last(), Some(&0xE2));
        assert_eq!(shown_codes(&caps, &[], 0x10, true)[6..], [0xE2, 0xF0]);
    }

    #[test]
    fn codes_have_names() {
        assert_eq!(
            (code_name(0x12), code_name(0x99), code_name(0xE2)),
            ("Contrast".into(), "Code 0x99".into(), "Code 0xE2".into())
        );
        assert_eq!(
            (value_name(0x60, 0x0F), value_name(0x60, 0x99), value_name(0x72, 20)),
            ("DisplayPort 1".into(), "0x99".into(), "1.2".into())
        );
        assert_eq!(value_name(0x8D, 1), "Muted");
        assert!(known_name(0xE2).is_none() && known_value_name(0x60, 0x99).is_none());
    }
}
