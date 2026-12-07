//! What a color profile file says about itself: whether it is a display profile, and its name.
//! Only the header and the description tag are read, from bytes already in memory.

/// The biggest profile file Seam reads. Real display profiles are a few hundred KB.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

const HEADER: usize = 128;
/// The most of a description Seam reads, in bytes, and of a name it keeps, in characters.
const MAX_TEXT: usize = 512;
const MAX_NAME: usize = 100;

/// A profile file name: bare, no folder, ending in `.icc` or `.icm`.
pub fn is_profile_name(file: &str) -> bool {
    let stem =
        file.rsplit_once('.').filter(|(_, ext)| ext.eq_ignore_ascii_case("icc") || ext.eq_ignore_ascii_case("icm"));
    stem.is_some_and(|(stem, _)| !stem.is_empty())
        && !file.chars().any(|c| c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

fn be32(b: &[u8], at: usize) -> Option<usize> {
    let bytes: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes) as usize)
}

/// The name of a display profile: its description, or the file's name without `.icc`/`.icm` when
/// it has none. `Err` says why the file can't be a display profile.
pub fn name_of(bytes: &[u8], file: &str) -> Result<String, &'static str> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("That file is too big to be a color profile");
    }
    if bytes.len() < HEADER + 4
        || !be32(bytes, 0).is_some_and(|size| (HEADER + 4..=bytes.len()).contains(&size))
        || bytes[36..40] != *b"acsp"
    {
        return Err("That file isn't a color profile");
    }
    // A monitor profile, or a color space profile such as sRGB.
    if bytes[12..16] != *b"mntr" && bytes[12..16] != *b"spac" {
        return Err("That color profile isn't for a screen");
    }
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let clean = |text: String| -> String {
        let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_NAME).collect();
        text.trim().to_string()
    };
    Ok(description(bytes).map(clean).filter(|d| !d.is_empty()).unwrap_or_else(|| stem.to_string()))
}

/// The `desc` tag's text: an ICC v2 `desc` or a v4 `mluc`.
fn description(b: &[u8]) -> Option<String> {
    let count = be32(b, HEADER)?;
    let tag = (0..count.min(256)).find_map(|i| {
        let at = HEADER + 4 + i * 12;
        if b.get(at..at + 4)? != b"desc" {
            return None;
        }
        Some((be32(b, at + 4)?, be32(b, at + 8)?))
    })?;
    let data = b.get(tag.0..tag.0.checked_add(tag.1)?)?;
    match data.get(..4)? {
        b"desc" => {
            let len = be32(data, 8)?.min(MAX_TEXT);
            let text = data.get(12..12usize.checked_add(len)?)?;
            Some(String::from_utf8_lossy(text).trim_end_matches('\0').trim().to_string())
        }
        b"mluc" => {
            let records = be32(data, 8)?;
            let size = be32(data, 12)?;
            let record = |i: usize| -> Option<(bool, String)> {
                let at = 16usize.checked_add(i.checked_mul(size)?)?;
                let rec = data.get(at..at.checked_add(12)?)?;
                let (len, from) = (be32(rec, 4)?.min(MAX_TEXT), be32(rec, 8)?);
                let utf16: Vec<u16> = data
                    .get(from..from.checked_add(len)?)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                Some((rec[..2] == *b"en", String::from_utf16_lossy(&utf16).trim_end_matches('\0').trim().to_string()))
            };
            let all: Vec<(bool, String)> = (0..records.min(64)).filter_map(record).collect();
            all.iter().find(|(en, text)| *en && !text.is_empty()).or_else(|| all.first()).map(|(_, text)| text.clone())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut Vec<u8>, n: u32) {
        b.extend(n.to_be_bytes());
    }

    /// A profile of `class` with one `desc` tag holding `tag`, and a header that says its true size.
    fn profile(class: &[u8; 4], tag: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[12..16].copy_from_slice(class);
        b[16..20].copy_from_slice(b"RGB ");
        b[36..40].copy_from_slice(b"acsp");
        put(&mut b, 1);
        b.extend(b"desc");
        put(&mut b, 144);
        put(&mut b, tag.len() as u32);
        b.extend(tag);
        let len = b.len() as u32;
        b[..4].copy_from_slice(&len.to_be_bytes());
        b
    }

    fn v2(text: &str) -> Vec<u8> {
        let mut t = b"desc".to_vec();
        put(&mut t, 0);
        put(&mut t, text.len() as u32 + 1);
        t.extend(text.as_bytes());
        t.push(0);
        t
    }

    fn v4(records: &[(&[u8; 2], &str)]) -> Vec<u8> {
        let mut t = b"mluc".to_vec();
        put(&mut t, 0);
        put(&mut t, records.len() as u32);
        put(&mut t, 12);
        let mut from = 16 + 12 * records.len();
        let mut texts = Vec::new();
        for (lang, text) in records {
            let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
            t.extend(*lang);
            t.extend(b"US");
            put(&mut t, utf16.len() as u32);
            put(&mut t, from as u32);
            from += utf16.len();
            texts.extend(utf16);
        }
        t.extend(texts);
        t
    }

    #[test]
    fn a_v2_description_is_the_name() {
        let b = profile(b"mntr", &v2("PG32UCDM calibrated"));
        assert_eq!(name_of(&b, "pg32.icm").as_deref(), Ok("PG32UCDM calibrated"));
    }

    #[test]
    fn a_v4_description_takes_the_english_record_else_the_first() {
        let both = profile(b"mntr", &v4(&[(b"nb", "Kalibrert"), (b"en", "Calibrated")]));
        assert_eq!(name_of(&both, "a.icc").as_deref(), Ok("Calibrated"));
        let one = profile(b"mntr", &v4(&[(b"nb", "Kalibrert"), (b"de", "Kalibriert")]));
        assert_eq!(name_of(&one, "a.icc").as_deref(), Ok("Kalibrert"));
    }

    #[test]
    fn the_file_name_stands_in_for_a_missing_description() {
        let empty = profile(b"mntr", &v2(""));
        assert_eq!(name_of(&empty, "my profile.icm").as_deref(), Ok("my profile"));
        // A tag that points outside the file.
        let mut cut = profile(b"mntr", &v2("x"));
        cut[140..144].copy_from_slice(&900u32.to_be_bytes());
        assert_eq!(name_of(&cut, "cut.icc").as_deref(), Ok("cut"));
        // No tag at all.
        let mut none = profile(b"mntr", &v2("x"));
        none[132..136].copy_from_slice(b"wtpt");
        assert_eq!(name_of(&none, "plain.icc").as_deref(), Ok("plain"));
    }

    #[test]
    fn only_a_whole_screen_profile_is_accepted() {
        let good = profile(b"mntr", &v2("x"));
        assert!(name_of(&good, "a.icc").is_ok());
        assert!(name_of(&profile(b"spac", &v2("x")), "a.icc").is_ok());
        assert!(name_of(&profile(b"prtr", &v2("x")), "a.icc").is_err(), "a printer profile");
        let mut padded = good.clone();
        padded.push(0);
        assert!(name_of(&padded, "a.icc").is_ok(), "trailing bytes after the size the header gives");
        assert!(name_of(&good[..good.len() - 1], "a.icc").is_err(), "cut short of the size the header gives");
        assert!(name_of(&good[..100], "a.icc").is_err(), "cut off in the header");
        let mut sig = good.clone();
        sig[36..40].copy_from_slice(b"nope");
        assert!(name_of(&sig, "a.icc").is_err());
        assert!(name_of(&[], "a.icc").is_err());
    }

    #[test]
    fn a_long_description_is_cut_and_its_control_characters_go() {
        let long = profile(b"mntr", &v2(&"x".repeat(400)));
        assert_eq!(name_of(&long, "a.icc").unwrap().len(), 100);
        let lines = profile(
            b"mntr",
            &v2("one
two"),
        );
        assert_eq!(name_of(&lines, "a.icc").as_deref(), Ok("one two"));
    }

    #[test]
    fn a_file_over_the_cap_is_refused_without_being_read() {
        let big = vec![0u8; MAX_BYTES as usize + 1];
        assert_eq!(name_of(&big, "a.icc"), Err("That file is too big to be a color profile"));
    }

    #[test]
    fn a_profile_name_is_bare_and_ends_in_icc_or_icm() {
        for ok in ["a.icc", "sRGB Color Space Profile.icm", "X.ICC", "pg32_cal.Icm"] {
            assert!(is_profile_name(ok), "{ok}");
        }
        for bad in ["", ".icc", "a.png", "a", r"C:\a.icc", r"..\a.icc", "dir/a.icc", "a.icc.exe", "a:b.icc", "a\0.icc"]
        {
            assert!(!is_profile_name(bad), "{bad}");
        }
    }
}
