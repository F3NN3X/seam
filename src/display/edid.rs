//! What a screen reports about itself in its EDID: the base block and the CTA-861 extension's HDR
//! static metadata. Reading the bytes is in `identity`; this only makes sense of them.

use super::identity::serial_of;
use serde::{Deserialize, Serialize};

const HEADER: [u8; 8] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];
/// The base block's four 18-byte descriptors.
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];

/// The first detailed timing, which is the preferred mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Native {
    pub width: u32,
    pub height: u32,
    /// `None` for an interlaced mode.
    pub hz: Option<u32>,
}

/// How much of sRGB and of DCI-P3 the screen's primaries cover, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gamut {
    pub srgb: u32,
    pub p3: u32,
}

/// What `display.state` gives for a screen whose EDID could be read. A field the screen doesn't
/// report is `None`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdidView {
    /// The three-letter maker code, such as `DEL`.
    pub maker: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub week: Option<u32>,
    pub year: Option<u32>,
    /// The year is the model year, not when this one was made.
    pub model_year: bool,
    /// `1.4`.
    pub version: String,
    pub size_mm: Option<(u32, u32)>,
    pub native: Option<Native>,
    /// Vertical refresh the screen takes, lowest and highest, in Hz.
    pub refresh_hz: Option<(u32, u32)>,
    /// cd/m².
    pub max_nits: Option<u32>,
    pub avg_nits: Option<u32>,
    /// In hundredths of a cd/m².
    pub black_centinits: Option<u32>,
    pub gamut: Option<Gamut>,
    pub digital: bool,
    pub bits: Option<u32>,
}

/// The fields of an EDID. `None` when the bytes aren't one.
pub fn parse(edid: &[u8]) -> Option<EdidView> {
    if edid.len() < 128 || edid[..8] != HEADER {
        return None;
    }
    let digital = edid[20] & 0x80 != 0;
    let (max_nits, avg_nits, black_centinits) = hdr(edid);
    let serial = serial_of(edid);
    // Digital: bits 6 to 4 of the input byte hold the depth.
    let depth = [None, Some(6), Some(8), Some(10), Some(12), Some(14), Some(16), None];
    Some(EdidView {
        maker: maker(edid),
        model: text_descriptor(edid, 0xFC),
        serial: (!serial.is_empty()).then_some(serial),
        week: Some(edid[16] as u32).filter(|w| (1..=54).contains(w)),
        model_year: edid[16] == 0xFF,
        year: (edid[17] > 0).then_some(edid[17] as u32 + 1990),
        version: format!("{}.{}", edid[18], edid[19]),
        size_mm: size_mm(edid),
        native: native(edid),
        refresh_hz: refresh_range(edid),
        max_nits,
        avg_nits,
        black_centinits,
        gamut: gamut(edid),
        digital,
        bits: if digital { depth[(edid[20] as usize >> 4) & 7] } else { None },
    })
}

fn maker(edid: &[u8]) -> String {
    let id = u16::from_be_bytes([edid[8], edid[9]]);
    [10, 5, 0].iter().map(|s| (((id >> s) & 0x1F) as u8 + b'@') as char).collect()
}

/// A descriptor's text, such as the model name (FC).
fn text_descriptor(edid: &[u8], tag: u8) -> Option<String> {
    DESCRIPTORS.iter().filter(|&&o| edid[o..o + 3] == [0, 0, 0] && edid[o + 3] == tag).find_map(|&o| {
        let text: String = edid[o + 5..o + 18].iter().take_while(|&&b| b != b'\n').map(|&b| b as char).collect();
        Some(text.trim().to_string()).filter(|t| !t.is_empty())
    })
}

/// The image size in mm: the first timing's, which has the millimetre, else the base block's cm.
fn size_mm(edid: &[u8]) -> Option<(u32, u32)> {
    let d = &edid[54..72];
    let (w, h) = (d[12] as u32 | (d[14] as u32 & 0xF0) << 4, d[13] as u32 | (d[14] as u32 & 0x0F) << 8);
    if edid[54..56] != [0, 0] && w > 0 && h > 0 {
        return Some((w, h));
    }
    (edid[21] > 0 && edid[22] > 0).then(|| (edid[21] as u32 * 10, edid[22] as u32 * 10))
}

fn native(edid: &[u8]) -> Option<Native> {
    let d = &edid[54..72];
    let clock = u16::from_le_bytes([d[0], d[1]]) as f64 * 10_000.0;
    let (width, hblank) = (d[2] as u32 | (d[4] as u32 & 0xF0) << 4, d[3] as u32 | (d[4] as u32 & 0x0F) << 8);
    let (height, vblank) = (d[5] as u32 | (d[7] as u32 & 0xF0) << 4, d[6] as u32 | (d[7] as u32 & 0x0F) << 8);
    if clock == 0.0 || width == 0 || height == 0 {
        return None;
    }
    let total = (width + hblank) as f64 * (height + vblank) as f64;
    let interlaced = d[17] & 0x80 != 0;
    Some(Native { width, height, hz: (!interlaced).then(|| (clock / total).round() as u32) })
}

/// The vertical rate range of the range limits descriptor (FD).
fn refresh_range(edid: &[u8]) -> Option<(u32, u32)> {
    let o = *DESCRIPTORS.iter().find(|&&o| edid[o..o + 3] == [0, 0, 0] && edid[o + 3] == 0xFD)?;
    let (mut lo, mut hi) = (edid[o + 5] as u32, edid[o + 6] as u32);
    match edid[o + 4] & 3 {
        2 => hi += 255,
        3 => (lo, hi) = (lo + 255, hi + 255),
        _ => {}
    }
    (lo > 0 && hi >= lo).then_some((lo, hi))
}

/// The luminance a code of the HDR static metadata block stands for: 50 * 2^(code / 32) cd/m².
fn nits(code: u8) -> f64 {
    50.0 * 2f64.powf(code as f64 / 32.0)
}

/// Max, frame-average and min luminance from the HDR static metadata block, in cd/m² and (the
/// last) hundredths of one. A code of 0 means the screen doesn't say.
fn hdr(edid: &[u8]) -> (Option<u32>, Option<u32>, Option<u32>) {
    for block in edid[128..].as_chunks::<128>().0.iter().take(edid[126] as usize) {
        if block[0] != 0x02 {
            continue;
        }
        let end = (block[2] as usize).clamp(4, 127);
        let mut at = 4;
        while at < end {
            let (tag, len) = (block[at] >> 5, (block[at] & 0x1F) as usize);
            let data = &block[(at + 1).min(128)..(at + 1 + len).min(128)];
            // Extended tag 6 is the HDR static metadata block.
            if tag == 7 && data.first() == Some(&6) {
                let code = |i: usize| data.get(i).copied().filter(|&c| c > 0);
                let max = code(3).map(nits);
                let avg = code(4).map(nits);
                // The code is a share of the peak, squared: max * (code / 255)^2 / 100.
                let min = code(5).zip(max).map(|(c, max)| max * (c as f64 / 255.0).powi(2) / 100.0);
                return (
                    max.map(|n| n.round() as u32),
                    avg.map(|n| n.round() as u32),
                    min.map(|n| (n * 100.0).round() as u32),
                );
            }
            at += 1 + len;
        }
    }
    (None, None, None)
}

type Point = (f64, f64);

/// The red, green and blue primaries, from bytes 25 to 34.
fn primaries(edid: &[u8]) -> [Point; 3] {
    let xy = |hi: u8, lo: u8| ((hi as u32) << 2 | lo as u32) as f64 / 1024.0;
    let (a, b) = (edid[25], edid[26]);
    [
        (xy(edid[27], a >> 6), xy(edid[28], (a >> 4) & 3)),
        (xy(edid[29], (a >> 2) & 3), xy(edid[30], a & 3)),
        (xy(edid[31], b >> 6), xy(edid[32], (b >> 4) & 3)),
    ]
}

const SRGB: [Point; 3] = [(0.640, 0.330), (0.300, 0.600), (0.150, 0.060)];
const DCI_P3: [Point; 3] = [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060)];

/// The area of a polygon, positive when it runs counter-clockwise.
fn area(poly: &[Point]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i].0 * poly[(i + 1) % n].1 - poly[(i + 1) % n].0 * poly[i].1).sum::<f64>() / 2.0
}

/// `subject` cut to what is inside the counter-clockwise convex polygon `clip`.
fn clipped(subject: Vec<Point>, clip: &[Point]) -> Vec<Point> {
    let side = |a: Point, b: Point, p: Point| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let mut out = subject;
    for i in 0..clip.len() {
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            let (sp, sq) = (side(a, b, p), side(a, b, q));
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
            }
            if sq >= 0.0 {
                out.push(q);
            }
        }
    }
    out
}

/// The share of `reference` that the `screen` triangle covers, in percent. Both run counter-clockwise.
fn coverage(screen: &[Point; 3], reference: &[Point; 3]) -> u32 {
    let inside = clipped(screen.to_vec(), reference);
    if inside.len() < 3 {
        return 0;
    }
    (area(&inside).abs() / area(reference).abs() * 100.0).round().min(100.0) as u32
}

fn gamut(edid: &[u8]) -> Option<Gamut> {
    let mut screen = primaries(edid);
    // A triangle with no area is a screen that doesn't report its primaries.
    let turn = area(&screen);
    if turn.abs() < 1e-4 {
        return None;
    }
    if turn < 0.0 {
        screen.swap(1, 2);
    }
    Some(Gamut { srgb: coverage(&screen, &SRGB), p3: coverage(&screen, &DCI_P3) })
}

/// The diagonal of a size in mm, in inches.
fn diagonal_inches((w, h): (u32, u32)) -> f64 {
    (w as f64).hypot(h as f64) / 25.4
}

/// What to show for each field the screen reports, as label and value.
pub fn lines(e: &EdidView) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let model = match &e.model {
        Some(model) => format!("{} {model}", e.maker),
        None => e.maker.clone(),
    };
    out.push(("Model", model));
    out.extend(e.serial.clone().map(|s| ("Serial", s)));
    match (e.week, e.year) {
        (Some(week), Some(year)) => out.push(("Made", format!("Week {week}, {year}"))),
        (None, Some(year)) if e.model_year => out.push(("Model year", year.to_string())),
        (None, Some(year)) => out.push(("Made", year.to_string())),
        _ => {}
    }
    out.push(("EDID version", e.version.clone()));
    if let Some((w, h)) = e.size_mm {
        let (cm_w, cm_h) = (w as f64 / 10.0, h as f64 / 10.0);
        out.push(("Size", format!("{cm_w:.1} × {cm_h:.1} cm, {:.1} inches diagonal", diagonal_inches((w, h)))));
    }
    if let Some(n) = e.native {
        let at = n.hz.map_or(String::new(), |hz| format!(" at {hz} Hz"));
        out.push(("Native mode", format!("{} × {}{at}", n.width, n.height)));
    }
    if let Some((lo, hi)) = e.refresh_hz {
        out.push(("Refresh range", format!("{lo} to {hi} Hz")));
    }
    out.extend(e.max_nits.map(|n| ("Peak brightness", format!("{n} cd/m²"))));
    out.extend(e.avg_nits.map(|n| ("Full-screen brightness", format!("{n} cd/m²"))));
    out.extend(e.black_centinits.map(|n| ("Black level", format!("{:.2} cd/m²", n as f64 / 100.0))));
    out.extend(e.gamut.map(|g| ("Colour", format!("{}% of sRGB, {}% of DCI-P3", g.srgb, g.p3))));
    let input = match (e.digital, e.bits) {
        (true, Some(bits)) => format!("Digital, {bits} bit"),
        (true, None) => "Digital".to_string(),
        (false, _) => "Analog".to_string(),
    };
    out.push(("Input", input));
    out
}

/// The same lines as plain text, under the screen's name.
pub fn text(name: &str, e: &EdidView) -> String {
    let body: Vec<String> = lines(e).into_iter().map(|(label, value)| format!("{label}: {value}")).collect();
    format!("{name}\n{}", body.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(edid: &mut [u8], at: usize, tag: u8, text: &[u8]) {
        edid[at..at + 5].copy_from_slice(&[0, 0, 0, tag, 0]);
        edid[at + 5..at + 18].fill(b' ');
        edid[at + 5..at + 5 + text.len()].copy_from_slice(text);
        edid[at + 5 + text.len()] = b'\n';
    }

    /// Put the three primaries into bytes 25 to 34.
    fn set_primaries(edid: &mut [u8], of: [Point; 3]) {
        let ten = |v: f64| (v * 1024.0).round() as u16;
        let p = of.map(|(x, y)| (ten(x), ten(y)));
        edid[25] = ((p[0].0 & 3) << 6 | (p[0].1 & 3) << 4 | (p[1].0 & 3) << 2 | (p[1].1 & 3)) as u8;
        edid[26] = ((p[2].0 & 3) << 6 | (p[2].1 & 3) << 4) as u8;
        for (i, (x, y)) in p.iter().enumerate() {
            edid[27 + 2 * i] = (x >> 2) as u8;
            edid[28 + 2 * i] = (y >> 2) as u8;
        }
    }

    /// A synthetic 27-inch 4K screen, made in week 12 of 2023, built from the spec: a 10-bit digital
    /// EDID 1.4 with a model name, a 60 Hz timing, a 48 to 144 Hz range and sRGB primaries.
    fn base() -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&HEADER);
        // D E L: 4, 5, 12.
        e[8..10].copy_from_slice(&((4u16 << 10) | (5 << 5) | 12).to_be_bytes());
        e[16] = 12;
        e[17] = 33;
        e[18..20].copy_from_slice(&[1, 4]);
        e[20] = 0x80 | (3 << 4);
        e[21] = 60;
        e[22] = 34;
        set_primaries(&mut e, SRGB);
        // 3840 x 2160 at 60 Hz: 4400 x 2250 total, 594 MHz, 597 x 336 mm.
        e[54..56].copy_from_slice(&59400u16.to_le_bytes());
        e[56..59].copy_from_slice(&[0x00, 0x30, 0xF2]);
        e[59..62].copy_from_slice(&[0x70, 90, 0x80]);
        e[66..69].copy_from_slice(&[0x55, 0x50, 0x21]);
        descriptor(&mut e, 72, 0xFC, b"TEST 27K");
        e[90..95].copy_from_slice(&[0, 0, 0, 0xFD, 0]);
        e[95..97].copy_from_slice(&[48, 144]);
        e
    }

    /// `base` with a CTA-861 block that carries an HDR static metadata block.
    fn with_hdr(max: u8, avg: u8, min: u8) -> Vec<u8> {
        let mut e = base();
        e[126] = 1;
        let mut cta = vec![0u8; 128];
        cta[0] = 0x02;
        cta[1] = 3;
        // The data blocks end at 15, where the timings would begin.
        cta[2] = 15;
        // An audio block first, then the HDR block: extended tag 6, EOTFs, type 1, three codes.
        cta[4] = (1 << 5) | 3;
        cta[8..15].copy_from_slice(&[(7 << 5) | 6, 6, 0x05, 1, max, avg, min]);
        e.extend(cta);
        e
    }

    #[test]
    fn the_base_block_is_read() {
        let v = parse(&base()).unwrap();
        assert_eq!((v.maker.as_str(), v.model.as_deref()), ("DEL", Some("TEST 27K")));
        assert_eq!((v.week, v.year, v.version.as_str()), (Some(12), Some(2023), "1.4"));
        assert_eq!(v.size_mm, Some((597, 336)));
        assert_eq!(v.native, Some(Native { width: 3840, height: 2160, hz: Some(60) }));
        assert_eq!(v.refresh_hz, Some((48, 144)));
        assert_eq!((v.digital, v.bits), (true, Some(10)));
        assert_eq!(v.serial, None);
        assert_eq!((v.max_nits, v.avg_nits, v.black_centinits), (None, None, None));
    }

    #[test]
    fn a_week_byte_of_ff_makes_the_year_a_model_year() {
        let mut e = base();
        e[16] = 0xFF;
        let v = parse(&e).unwrap();
        assert_eq!((v.week, v.year, v.model_year), (None, Some(2023), true));
        assert!(lines(&v).contains(&("Model year", "2023".to_string())));
        assert!(!lines(&v).iter().any(|(l, _)| *l == "Made"));
        e[16] = 0;
        assert!(lines(&parse(&e).unwrap()).contains(&("Made", "2023".to_string())));
    }

    #[test]
    fn a_refresh_range_adds_255_by_its_offset_flags() {
        let mut e = base();
        // Flag 2: the maximum is 255 more, so 30 and 105 is 30 to 360 Hz.
        e[94] = 2;
        e[95..97].copy_from_slice(&[30, 105]);
        assert_eq!(parse(&e).unwrap().refresh_hz, Some((30, 360)));
        // Flag 3: both are, so 10 and 105 is 265 to 360 Hz.
        e[94] = 3;
        e[95..97].copy_from_slice(&[10, 105]);
        assert_eq!(parse(&e).unwrap().refresh_hz, Some((265, 360)));
        // Flag 0 is as it is, and the horizontal flags in bits 2 and 3 are not the vertical ones.
        e[94] = 0b1100;
        e[95..97].copy_from_slice(&[48, 144]);
        assert_eq!(parse(&e).unwrap().refresh_hz, Some((48, 144)));
    }

    #[test]
    fn published_chromaticity_bytes_decode_to_srgb_and_d65() {
        // Bytes 25 to 34 of a screen with sRGB primaries and a D65 white point.
        let mut e = base();
        e[25..35].copy_from_slice(&[0xEE, 0x91, 0xA3, 0x54, 0x4C, 0x99, 0x26, 0x0F, 0x50, 0x54]);
        let close = |got: Point, want: Point| (got.0 - want.0).abs() < 0.002 && (got.1 - want.1).abs() < 0.002;
        let [r, g, b] = primaries(&e);
        assert!(close(r, (0.640, 0.330)), "{r:?}");
        assert!(close(g, (0.300, 0.600)), "{g:?}");
        assert!(close(b, (0.150, 0.060)), "{b:?}");
        // The white point: low bits of x and y in byte 26 bits 3-2 and 1-0, the rest in 33 and 34.
        let white = (
            ((e[33] as u32) << 2 | (e[26] as u32 >> 2) & 3) as f64 / 1024.0,
            ((e[34] as u32) << 2 | e[26] as u32 & 3) as f64 / 1024.0,
        );
        assert!(close(white, (0.3127, 0.3290)), "{white:?}");
        let gamut = parse(&e).unwrap().gamut.unwrap();
        assert_eq!(gamut.srgb, 100);
        assert!((68..=76).contains(&gamut.p3), "{}", gamut.p3);
    }

    #[test]
    fn a_serial_is_left_out_unless_there_is_one() {
        let mut e = base();
        descriptor(&mut e, 108, 0xFF, b"ABC123");
        assert_eq!(parse(&e).unwrap().serial.as_deref(), Some("ABC123"));
    }

    #[test]
    fn the_size_falls_back_to_the_centimetres_and_the_inches_follow() {
        let mut e = base();
        e[66..69].fill(0);
        let v = parse(&e).unwrap();
        assert_eq!(v.size_mm, Some((600, 340)));
        let size = lines(&v).into_iter().find(|(l, _)| *l == "Size").unwrap().1;
        assert_eq!(size, "60.0 × 34.0 cm, 27.2 inches diagonal");
        e[21] = 0;
        assert_eq!(parse(&e).unwrap().size_mm, None, "a projector reports a ratio, not a size");
    }

    #[test]
    fn the_hdr_block_gives_the_luminance() {
        // Code 128 is 50 * 2^4 = 800; 0 is not said; a min code of 20 of that peak is 0.05.
        let v = parse(&with_hdr(128, 0, 20)).unwrap();
        assert_eq!((v.max_nits, v.avg_nits), (Some(800), None));
        assert_eq!(v.black_centinits, Some(5));
        let v = parse(&with_hdr(96, 64, 0)).unwrap();
        assert_eq!((v.max_nits, v.avg_nits, v.black_centinits), (Some(400), Some(200), None));
    }

    #[test]
    fn an_extension_that_is_not_cta_or_is_cut_short_says_nothing() {
        let mut e = with_hdr(128, 0, 20);
        e[128] = 0x70;
        assert_eq!(parse(&e).unwrap().max_nits, None);
        let mut e = with_hdr(128, 0, 20);
        e[126] = 3;
        assert_eq!(parse(&e).unwrap().max_nits, Some(800), "more extensions counted than there are");
        assert_eq!(parse(&e[..130]).unwrap().max_nits, None, "a block cut short");
    }

    #[test]
    fn srgb_primaries_cover_srgb_and_part_of_p3() {
        let g = parse(&base()).unwrap().gamut.unwrap();
        assert_eq!(g.srgb, 100);
        assert!((68..=76).contains(&g.p3), "{}", g.p3);
    }

    #[test]
    fn p3_primaries_cover_p3_and_nearly_all_of_srgb() {
        let mut e = base();
        set_primaries(&mut e, DCI_P3);
        let g = parse(&e).unwrap().gamut.unwrap();
        assert_eq!(g.p3, 100);
        assert!((96..=100).contains(&g.srgb), "{}", g.srgb);
    }

    #[test]
    fn primaries_that_are_not_given_are_left_out() {
        let mut e = base();
        e[25..35].fill(0);
        assert_eq!(parse(&e).unwrap().gamut, None);
    }

    #[test]
    fn an_analog_screen_has_no_depth_and_an_interlaced_mode_no_rate() {
        let mut e = base();
        e[20] = 0x0F;
        e[71] = 0x80;
        let v = parse(&e).unwrap();
        assert_eq!((v.digital, v.bits), (false, None));
        assert_eq!(v.native.unwrap().hz, None);
        let labels = lines(&v);
        assert!(labels.contains(&("Input", "Analog".to_string())));
        assert!(labels.contains(&("Native mode", "3840 × 2160".to_string())));
    }

    #[test]
    fn the_view_crosses_the_api_as_json() {
        let v = parse(&with_hdr(128, 0, 20)).unwrap();
        let back: EdidView = serde_json::from_value(serde_json::json!(v)).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn what_is_not_an_edid_is_not_read() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[0u8; 128]), None);
        assert_eq!(parse(&base()[..100]), None);
    }

    #[test]
    fn the_lines_and_the_copy_have_the_same_fields() {
        let v = parse(&with_hdr(128, 0, 20)).unwrap();
        let text = text("Screen 1", &v);
        assert!(text.starts_with("Screen 1\nModel: DEL TEST 27K\n"));
        for want in [
            "Made: Week 12, 2023",
            "EDID version: 1.4",
            "Native mode: 3840 × 2160 at 60 Hz",
            "Refresh range: 48 to 144 Hz",
            "Peak brightness: 800 cd/m²",
            "Black level: 0.05 cd/m²",
            "Colour: 100% of sRGB, ",
            "Input: Digital, 10 bit",
        ] {
            assert!(text.contains(want), "{want} in {text}");
        }
        assert!(!text.contains("Serial"));
        assert!(!text.contains("Full-screen"));
    }

    proptest::proptest! {
        #[test]
        fn random_bytes_behind_a_header_never_panic(
            body in proptest::collection::vec(proptest::num::u8::ANY, 0..600),
            count in proptest::num::u8::ANY,
            len in proptest::num::u8::ANY,
        ) {
            let mut e = HEADER.to_vec();
            e.extend(body);
            e.resize(e.len().max(256), 0);
            e[126] = count;
            // Make the block after the base block look like CTA-861 with a chosen block length.
            e[128] = 0x02;
            e[130] = len;
            e[132] = (7 << 5) | (len & 0x1F);
            e[133] = 6;
            let _ = parse(&e);
            let _ = parse(&e[..128 + (len as usize % 100)]);
        }
    }
}
