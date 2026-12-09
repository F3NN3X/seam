//! Which screen is which across ports and docks: the key a screen's own settings are kept under.
//! It is the EDID's model and serial number, so a screen keeps them wherever it is plugged in.

use std::collections::BTreeMap;

/// The model in a monitor's device path: `\\?\DISPLAY#GBT3214#5&9d93ce2&1&UID274#{...}` is `GBT3214`.
pub fn model_of(path: &str) -> String {
    path.split('#').nth(1).unwrap_or_default().to_uppercase()
}

/// The serial number in an EDID: the one written out in the text descriptor (FF), else the numeric
/// one, unless it is 0 or 0x01010101, which many makers put there to fill the place.
pub fn serial_of(edid: &[u8]) -> String {
    if edid.len() < 128 {
        return String::new();
    }
    for o in [54, 72, 90, 108] {
        if edid[o..o + 2] == [0, 0] && edid[o + 3] == 0xFF {
            let text: String = edid[o + 5..o + 18].iter().take_while(|&&b| b != b'\n').map(|&b| b as char).collect();
            let text: String = text.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
            if !text.is_empty() {
                return text;
            }
        }
    }
    match u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]) {
        0 | 0x0101_0101 => String::new(),
        n => n.to_string(),
    }
}

/// A screen as the key is made from it.
pub struct Seen {
    /// The monitor device path, which is Seam's id for the screen.
    pub id: String,
    pub model: String,
    pub serial: String,
}

/// The key of each screen: `GBT3214/24440B002199`, or its id when it has no serial number. Two
/// screens that would share one are numbered in the order of their ids (`GBT3214/1:2`), so each
/// keeps its number whichever is on and whichever list it is read from.
pub fn keys(seen: &[Seen]) -> BTreeMap<String, String> {
    let base = |x: &Seen| match (x.model.is_empty(), x.serial.is_empty()) {
        (false, false) => format!("{}/{}", x.model, x.serial),
        _ => x.id.clone(),
    };
    seen.iter()
        .map(|x| {
            let key = base(x);
            let mut twins: Vec<&Seen> = seen.iter().filter(|y| base(y) == key).collect();
            twins.sort_by_key(|y| y.id.to_lowercase());
            let key = match twins.iter().position(|y| y.id == x.id) {
                Some(i) if twins.len() > 1 => format!("{key}:{}", i + 1),
                _ => key,
            };
            (x.id.clone(), key)
        })
        .collect()
}

/// A screen's EDID, which Windows keeps under its PnP instance.
#[cfg(windows)]
pub(super) fn edid(path: &str) -> Vec<u8> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::{HSTRING, w};
    let [_, model, instance, ..] = path.split('#').collect::<Vec<_>>()[..] else { return Vec::new() };
    let key = HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{instance}\Device Parameters"));
    let mut buf = vec![0u8; 1024];
    let mut size = buf.len() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            w!("EDID"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    buf.truncate(if read.is_ok() { size as usize } else { 0 });
    buf
}

/// The key of each of these screens, by id.
#[cfg(windows)]
pub fn keys_of<'a>(ids: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, String> {
    let seen: Vec<Seen> = ids
        .into_iter()
        .map(|id| Seen { id: id.to_string(), model: model_of(id), serial: serial_of(&edid(id)) })
        .collect();
    keys(&seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_come_from_the_device_path() {
        assert_eq!(
            model_of(r"\\?\DISPLAY#GBT3214#5&9d93ce2&1&UID274#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"),
            "GBT3214"
        );
        assert_eq!(model_of(r"\\?\display#bnq7950#5&9d93ce2&1&UID273#{e6f07b5f}"), "BNQ7950");
        assert_eq!(model_of(""), "");
    }

    #[test]
    fn serials_come_from_the_edid() {
        let mut e = vec![0u8; 128];
        e[12..16].copy_from_slice(&0x0101_0101u32.to_le_bytes());
        assert_eq!(serial_of(&e), "", "a placeholder value");
        e[12..16].copy_from_slice(&21573u32.to_le_bytes());
        assert_eq!(serial_of(&e), "21573");
        // The HP 324ph's descriptor FF: the number written out wins.
        e[90..95].copy_from_slice(&[0, 0, 0, 0xFF, 0]);
        e[95..108].copy_from_slice(b"6CM5400YMP\n  ");
        assert_eq!(serial_of(&e), "6CM5400YMP");
        assert_eq!(serial_of(&e[..100]), "", "a cut-off EDID");
    }

    fn seen(id: &str, serial: &str) -> Seen {
        Seen { id: id.into(), model: model_of(id), serial: serial.into() }
    }

    #[test]
    fn a_screen_is_known_by_model_and_serial_or_else_by_its_id() {
        let a = r"\\?\DISPLAY#GBT3214#5&1&UID1#{g}";
        let b = r"\\?\DISPLAY#BNQ7950#5&2&UID2#{g}";
        let keys = keys(&[seen(a, "24440B"), seen(b, "")]);
        assert_eq!(keys[a], "GBT3214/24440B");
        assert_eq!(keys[b], b);
    }

    #[test]
    fn twin_screens_get_their_number() {
        let a = r"\\?\DISPLAY#HPN3B03#5&1&UID1#{g}";
        let b = r"\\?\DISPLAY#HPN3B03#5&2&UID2#{g}";
        let keys = keys(&[seen(a, "X1"), seen(b, "X1")]);
        assert_eq!((keys[a].as_str(), keys[b].as_str()), ("HPN3B03/X1:1", "HPN3B03/X1:2"));
        // The one that is off comes last in a screen list, and each keeps its number.
        let swapped = super::keys(&[seen(b, "X1"), seen(a, "X1")]);
        assert_eq!((swapped[a].as_str(), swapped[b].as_str()), ("HPN3B03/X1:1", "HPN3B03/X1:2"));
    }
}
