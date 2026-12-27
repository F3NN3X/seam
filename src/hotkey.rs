//! Global shortcuts in their config form, "Ctrl+Shift+Alt+L", or with a mouse button, "Ctrl+Alt+Mouse4".

const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;
const MOD_WIN: u32 = 0x8;
const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    /// `RegisterHotKey` modifier flags.
    pub mods: u32,
    /// Virtual-key code.
    pub vk: u32,
}

/// The mouse buttons a shortcut can have: the config's name, the virtual key and the name people see.
/// Left and right are never among them.
const BUTTONS: [(&str, u32, &str); 3] =
    [("MiddleMouse", 0x04, "Middle mouse"), ("Mouse4", 0x05, "Mouse 4"), ("Mouse5", 0x06, "Mouse 5")];

impl Combo {
    /// Its key is a mouse button, which `RegisterHotKey` can't take.
    pub fn is_mouse(self) -> bool {
        BUTTONS.iter().any(|(_, vk, _)| *vk == self.vk)
    }
}

/// What a key of a combo is called where people read it: "Mouse4" reads "Mouse 4", and the rest as they are.
pub fn key_name(key: &str) -> &str {
    BUTTONS.iter().find(|(name, ..)| name.eq_ignore_ascii_case(key.trim())).map_or(key, |(.., shown)| shown)
}

/// A combo as people read it in a line of text, "Ctrl+Alt+Mouse 4".
pub fn shown(combo: &str) -> String {
    combo.split('+').map(key_name).collect::<Vec<_>>().join("+")
}

fn key_code(key: &str) -> Option<u32> {
    if let Some((_, vk, _)) = BUTTONS.iter().find(|(name, ..)| name.eq_ignore_ascii_case(key)) {
        return Some(*vk);
    }
    let upper = key.to_ascii_uppercase();
    if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = upper.as_bytes() {
        return Some(*c as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    Some(match upper.as_str() {
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "ENTER" => 0x0D,
        "ESC" => 0x1B,
        "BACKSPACE" => 0x08,
        "DELETE" => 0x2E,
        "INSERT" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        _ => return None,
    })
}

/// A combo needs at least one of Ctrl, Alt or Win plus exactly one key or mouse button.
pub fn parse(text: &str) -> Option<Combo> {
    let (mods, key) = text.rsplit_once('+')?;
    let mut flags = 0;
    for part in mods.split('+') {
        flags |= match part.trim().to_ascii_uppercase().as_str() {
            "CTRL" => MOD_CONTROL,
            "SHIFT" => MOD_SHIFT,
            "ALT" => MOD_ALT,
            "WIN" => MOD_WIN,
            _ => return None,
        };
    }
    if flags & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return None;
    }
    Some(Combo { mods: flags | MOD_NOREPEAT, vk: key_code(key.trim())? })
}

/// The combo with Shift added before its key, which is how Rotate windows goes the other
/// way. None when it holds Shift already, as the one key can't mean both.
pub fn with_shift(combo: &str) -> Option<String> {
    let (mods, key) = combo.rsplit_once('+')?;
    if mods.split('+').any(|part| part.trim().eq_ignore_ascii_case("shift")) {
        return None;
    }
    Some(format!("{mods}+Shift+{key}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_is_added_before_the_key_unless_it_is_there() {
        assert_eq!(with_shift("Ctrl+Alt+R").as_deref(), Some("Ctrl+Alt+Shift+R"));
        assert_eq!(with_shift("Win+Left").as_deref(), Some("Win+Shift+Left"));
        assert_eq!(with_shift("Ctrl+Shift+R"), None);
        assert_eq!(with_shift("ctrl+SHIFT+alt+r"), None);
        assert_eq!(with_shift("R"), None);
        assert!(with_shift("Ctrl + Alt + R").and_then(|c| parse(&c)).is_some());
        let shifted = with_shift("Ctrl+Alt+R").and_then(|c| parse(&c)).unwrap();
        assert_eq!(shifted.mods & MOD_SHIFT, MOD_SHIFT);
        assert_eq!(shifted.vk, parse("Ctrl+Alt+R").unwrap().vk);
    }

    #[test]
    fn a_side_or_middle_button_is_a_key_with_a_modifier_held() {
        for (combo, vk) in [("Ctrl+Alt+Mouse4", 0x05), ("Win+Mouse5", 0x06), ("Alt+Shift+MiddleMouse", 0x04)] {
            let parsed = parse(combo).unwrap();
            assert_eq!(parsed.vk, vk, "{combo}");
            assert!(parsed.is_mouse(), "{combo}");
        }
        assert_eq!(parse("ctrl + mouse4"), parse("Ctrl+Mouse4"));
        assert_ne!(parse("Ctrl+Mouse4"), parse("Ctrl+Mouse5"));
        assert_ne!(parse("Ctrl+Mouse4"), parse("Ctrl+4"));
        assert!(!parse("Ctrl+Alt+L").unwrap().is_mouse());
        assert_eq!(with_shift("Ctrl+Alt+Mouse4").as_deref(), Some("Ctrl+Alt+Shift+Mouse4"));
    }

    #[test]
    fn a_button_alone_or_with_shift_and_the_left_and_right_ones_are_refused() {
        for combo in ["Mouse4", "Mouse5", "MiddleMouse", "Shift+Mouse4", "Shift+MiddleMouse"] {
            assert_eq!(parse(combo), None, "{combo}");
        }
        for key in ["LeftMouse", "RightMouse", "Mouse1", "Mouse2", "Mouse3", "Mouse6", "LButton", "RButton"] {
            assert_eq!(parse(&format!("Ctrl+Alt+{key}")), None, "{key}");
        }
    }

    #[test]
    fn buttons_are_named_for_people_and_keys_stay() {
        assert_eq!(shown("Ctrl+Alt+Mouse4"), "Ctrl+Alt+Mouse 4");
        assert_eq!(shown("Win+mouse5"), "Win+Mouse 5");
        assert_eq!(shown("Alt+MiddleMouse"), "Alt+Middle mouse");
        assert_eq!(shown("Ctrl+Shift+Alt+PageUp"), "Ctrl+Shift+Alt+PageUp");
    }
}
