//! Windows' Night light (Settings > System > Display). Seam changes Windows' own setting, not a
//! filter laid over it. Windows has no API for it: it keeps two binary registry values (CloudStore),
//! the state (on or off) and the settings (strength, schedule), and applies them as they change.
//!
//! Format: an envelope (a stamp in Unix seconds, which has to advance on every write or Windows puts
//! the old value back) around a compact Bond struct, numbered fields in ascending order, defaults left
//! out. Only the fields meant to change are rewritten; the rest stay byte for byte. The format was
//! captured on Windows 25H2 and is described by the sem-reg crate (Enyium, MIT or Apache 2.0), whose
//! code isn't used: a few functions do, with no new dependency. This is the port from DisplayKit.
//!
//! The values aren't Seam's to create or to guess at. A write is read back, and when Windows didn't take
//! it the original bytes go back. A value that doesn't parse is left alone.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Why a change was refused when Windows has no Night light values.
pub const NOT_SET_UP: &str = "Night light isn't set up yet. Open it once in Windows Settings, then try again";

/// Why a change was refused when a value didn't parse, or Windows didn't keep what was written.
pub const DIDNT_TAKE: &str = "Windows didn't take the Night light change. Set it in Windows Settings";

const MAGIC: [u8; 4] = [0x43, 0x42, 0x01, 0x00];

/// The coolest and warmest colors of Windows' slider: strength 0 % and 100 %.
const WARMEST: u32 = 1200;
const COOLEST: u32 = 6500;
/// What Windows applies when the settings give no temperature (strength 47 %).
const DEFAULT_KELVIN: u32 = 4000;

// Bond types.
const BOOL: u8 = 2;
const UINT64: u8 = 6;
const STRUCT: u8 = 10;
const LIST: u8 = 11;
const INT8: u8 = 14;
const INT16: u8 = 15;
const INT32: u8 = 16;

// Fields of the state.
/// Present: on.
const ON: u16 = 0;
/// Present: changed by hand. Absent: by the schedule.
const MANUAL: u16 = 10;
/// When it changed (FILETIME).
const CHANGED: u16 = 20;

// Fields of the settings.
/// True: scheduled.
const SCHEDULED: u16 = 0;
/// Present (false): set hours. Absent: sunset to sunrise.
const HOURS: u16 = 10;
const START: u16 = 20;
const END: u16 = 30;
/// Color temperature, in kelvins.
const KELVIN: u16 = 40;

/// The two values, each named by the key it is kept under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    State,
    Settings,
}

/// Where the two values are kept. The tests have their own, and never the real registry.
pub trait Registry {
    /// The value's bytes, or `None` where the key or value isn't there.
    fn read(&self, key: Key) -> Option<Vec<u8>>;
    /// Overwrite a value that is there. Never creates the key.
    fn write(&self, key: Key, data: &[u8]) -> Result<(), String>;
    /// Windows applies what is written a moment later, and may write it again.
    fn settle(&self) {}
}

/// How Night light turns on by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Off,
    SunsetToSunrise,
    SetHours,
}

/// The schedule as Windows keeps it. `start` and `end` (minutes since midnight) count only in `SetHours`,
/// but Windows keeps them in every mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NightSchedule {
    pub mode: Mode,
    pub start: u32,
    pub end: u32,
}

/// Night light as Windows has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    pub on: bool,
    /// 0 % is 6500 K and 100 % is 1200 K, as Windows' slider.
    pub strength: u32,
    pub schedule: NightSchedule,
}

/// `night.state`, and what `night.set` and `night.toggle` answer with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NightView {
    /// False: Windows has no Night light values yet, or ones Seam can't read. Nothing else counts then.
    pub set_up: bool,
    pub on: bool,
    pub strength: u32,
    pub schedule: NightSchedule,
}

impl NightView {
    pub fn of(night: Option<Night>) -> Self {
        match night {
            Some(n) => NightView { set_up: true, on: n.on, strength: n.strength, schedule: n.schedule },
            None => NightView::default(),
        }
    }
}

/// A change to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    On(bool),
    Strength(u32),
    /// `start` and `end` are written only for set hours.
    Schedule(NightSchedule),
}

/// One Bond field: its number, type and value as written.
#[derive(Clone, Debug, PartialEq)]
struct Field {
    id: u16,
    ty: u8,
    raw: Vec<u8>,
}

impl Field {
    fn new(id: u16, ty: u8, raw: Vec<u8>) -> Self {
        Self { id, ty, raw }
    }
}

/// An unsigned integer as a VLQ: 7 bits a byte, the low ones first.
fn vlq(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        v |= u64::from(x & 0x7F) << shift;
        if x & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn vlq_bytes(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let x = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(x);
            return out;
        }
        out.push(x | 0x80);
    }
}

/// The head of a list: the type of its elements and how many, the count in the type byte when it is
/// small (Bond v2), else after it (v1, Windows' form).
fn list_head(b: &[u8], i: &mut usize) -> Option<(u8, u64)> {
    let h = *b.get(*i)?;
    *i += 1;
    match h >> 5 {
        0 => Some((h & 0x1F, vlq(b, i)?)),
        n => Some((h & 0x1F, u64::from(n) - 1)),
    }
}

/// Move `i` on by `n`; `None` when that wraps, as a length a value claims can make it.
fn advance(i: &mut usize, n: usize) -> Option<()> {
    *i = i.checked_add(n)?;
    Some(())
}

/// Skip the value of a field of type `ty`; `None` when it runs over or the type is unknown.
fn skip(b: &[u8], i: &mut usize, ty: u8) -> Option<()> {
    match ty {
        BOOL | 3 | INT8 => advance(i, 1)?,
        4 | 5 | UINT64 | INT16 | INT32 | 17 => {
            vlq(b, i)?;
        }
        7 => advance(i, 4)?,
        8 => advance(i, 8)?,
        9 => {
            let n = usize::try_from(vlq(b, i)?).ok()?;
            advance(i, n)?
        }
        18 => {
            let n = usize::try_from(vlq(b, i)?).ok()?.checked_mul(2)?;
            advance(i, n)?
        }
        STRUCT => {
            fields(b, i)?;
        }
        LIST | 12 => {
            let (t, n) = list_head(b, i)?;
            for _ in 0..n {
                skip(b, i, t)?;
            }
        }
        13 => {
            let (k, v) = (*b.get(*i)? & 0x1F, *b.get(*i + 1)? & 0x1F);
            *i += 2;
            for _ in 0..vlq(b, i)? {
                skip(b, i, k)?;
                skip(b, i, v)?;
            }
        }
        _ => return None,
    }
    (*i <= b.len()).then_some(())
}

/// The fields of a struct, up to its end (byte 0); `i` is after it.
fn fields(b: &[u8], i: &mut usize) -> Option<Vec<Field>> {
    let mut out = Vec::new();
    loop {
        let h = *b.get(*i)?;
        *i += 1;
        let ty = h & 0x1F;
        if ty == 0 {
            return Some(out);
        }
        let id = match h >> 5 {
            6 => {
                *i += 1;
                u16::from(*b.get(*i - 1)?)
            }
            7 => {
                *i += 2;
                u16::from_le_bytes([*b.get(*i - 2)?, *b.get(*i - 1)?])
            }
            n => u16::from(n),
        };
        let start = *i;
        skip(b, i, ty)?;
        out.push(Field::new(id, ty, b.get(start..*i)?.to_vec()));
    }
}

/// A struct as written: each field's head and value, then the end.
fn encode(fs: &[Field]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in fs {
        match f.id {
            0..=5 => out.push((f.id as u8) << 5 | f.ty),
            6..=0xFF => out.extend([0xC0 | f.ty, f.id as u8]),
            _ => {
                out.push(0xE0 | f.ty);
                out.extend(f.id.to_le_bytes());
            }
        }
        out.extend(&f.raw);
    }
    out.push(0);
    out
}

fn find(fs: &[Field], id: u16, ty: u8) -> Option<&Field> {
    fs.iter().find(|f| f.id == id && f.ty == ty)
}

/// Replace the field with the same number, or put it in its place: Bond wants ascending order.
fn put(fs: &mut Vec<Field>, f: Field) {
    fs.retain(|x| x.id != f.id);
    let at = fs.iter().position(|x| x.id > f.id).unwrap_or(fs.len());
    fs.insert(at, f);
}

/// A field present or absent: Windows leaves defaults out.
fn keep(fs: &mut Vec<Field>, f: Field, present: bool) {
    if present {
        put(fs, f);
    } else {
        fs.retain(|x| x.id != f.id);
    }
}

/// A CloudStore value: the envelope and its two levels, kept to be written back as they were around
/// the stamp and the content.
#[derive(Debug)]
struct Blob {
    outer: Vec<Field>,
    wrap: Vec<Field>,
    inner: Vec<Field>,
    stamp: u64,
    body: Vec<Field>,
}

impl Blob {
    /// `43 42 01 00`, then { 0: ...; 1: { 0: stamp; 1: { 1: bytes of the content } } }, the content
    /// being `43 42 01 00` and a struct. Nothing may follow.
    fn parse(b: &[u8]) -> Option<Self> {
        let mut i = MAGIC.len();
        (b.get(..i)? == MAGIC).then_some(())?;
        let outer = fields(b, &mut i)?;
        (i == b.len()).then_some(())?;
        let wrap = fields(&find(&outer, 1, STRUCT)?.raw, &mut 0)?;
        let stamp = vlq(&find(&wrap, 0, UINT64)?.raw, &mut 0)?;
        let inner = fields(&find(&wrap, 1, STRUCT)?.raw, &mut 0)?;
        let list = &find(&inner, 1, LIST)?.raw;
        let mut j = 0;
        let (ty, n) = list_head(list, &mut j)?;
        let content = &list[j..];
        (ty == INT8 && content.len() as u64 == n && content.get(..MAGIC.len())? == MAGIC).then_some(())?;
        let mut k = MAGIC.len();
        let body = fields(content, &mut k)?;
        (k == content.len()).then_some(())?;
        Some(Self { outer, wrap, inner, stamp, body })
    }

    fn bytes(&self) -> Vec<u8> {
        let mut content = MAGIC.to_vec();
        content.extend(encode(&self.body));
        let mut list = vec![INT8];
        list.extend(vlq_bytes(content.len() as u64));
        list.extend(content);
        let (mut inner, mut wrap, mut outer) = (self.inner.clone(), self.wrap.clone(), self.outer.clone());
        put(&mut inner, Field::new(1, LIST, list));
        put(&mut wrap, Field::new(0, UINT64, vlq_bytes(self.stamp)));
        put(&mut wrap, Field::new(1, STRUCT, encode(&inner)));
        put(&mut outer, Field::new(1, STRUCT, encode(&wrap)));
        let mut out = MAGIC.to_vec();
        out.extend(encode(&outer));
        out
    }
}

/// A time of a schedule: { 0: hour; 1: minute }, either left out at zero.
fn clock(min: u32) -> Vec<u8> {
    let (h, m) = ((min / 60 % 24) as u8, (min % 60) as u8);
    let fs: Vec<Field> =
        [(0, h), (1, m)].into_iter().filter(|x| x.1 != 0).map(|(id, v)| Field::new(id, INT8, vec![v])).collect();
    encode(&fs)
}

fn minutes(f: Option<&Field>) -> u32 {
    let Some(fs) = f.and_then(|f| fields(&f.raw, &mut 0)) else { return 0 };
    let part = |id| find(&fs, id, INT8).and_then(|f| f.raw.first()).map_or(0, |&v| u32::from(v));
    part(0).min(23) * 60 + part(1).min(59)
}

/// The kelvins of a strength: 0 % is 6500 K, 100 % is 1200 K.
fn kelvin(strength: u32) -> u32 {
    (COOLEST * 100 - strength.min(100) * (COOLEST - WARMEST) + 50) / 100
}

/// The strength (%) of a temperature.
fn strength(kelvin: u32) -> u32 {
    ((COOLEST - kelvin.clamp(WARMEST, COOLEST)) * 100 + (COOLEST - WARMEST) / 2) / (COOLEST - WARMEST)
}

impl Night {
    fn from(state: &[Field], settings: &[Field]) -> Self {
        // A signed integer in zigzag: 2n for a positive n.
        let k =
            find(settings, KELVIN, INT16).and_then(|f| vlq(&f.raw, &mut 0)).map_or(DEFAULT_KELVIN, |z| (z >> 1) as u32);
        let scheduled = find(settings, SCHEDULED, BOOL).is_some_and(|f| f.raw == [1]);
        let sun = find(settings, HOURS, BOOL).is_none_or(|f| f.raw != [0]);
        let mode = match (scheduled, sun) {
            (false, _) => Mode::Off,
            (true, true) => Mode::SunsetToSunrise,
            (true, false) => Mode::SetHours,
        };
        Self {
            on: find(state, ON, INT32).is_some(),
            strength: strength(k),
            schedule: NightSchedule {
                mode,
                start: minutes(find(settings, START, STRUCT)),
                end: minutes(find(settings, END, STRUCT)),
            },
        }
    }
}

/// Why Night light can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unavailable {
    /// A key or value is missing: Night light was never opened in Windows Settings.
    Missing,
    /// A value is there but isn't the format Seam knows.
    Unreadable,
}

impl Unavailable {
    fn why(self) -> String {
        match self {
            Unavailable::Missing => NOT_SET_UP,
            Unavailable::Unreadable => DIDNT_TAKE,
        }
        .into()
    }
}

fn blob(reg: &dyn Registry, key: Key) -> Result<(Blob, Vec<u8>), Unavailable> {
    let bytes = reg.read(key).ok_or(Unavailable::Missing)?;
    Blob::parse(&bytes).map(|b| (b, bytes)).ok_or(Unavailable::Unreadable)
}

fn load(reg: &dyn Registry) -> Result<Night, Unavailable> {
    let (state, _) = blob(reg, Key::State)?;
    let (settings, _) = blob(reg, Key::Settings)?;
    Ok(Night::from(&state.body, &settings.body))
}

/// Night light as Windows has it. `None` when it isn't set up or Seam can't read it.
pub fn read(reg: &dyn Registry) -> Option<Night> {
    load(reg).ok()
}

/// Night light as Windows has it, or the reason it can't be changed: not set up, or a format Seam doesn't know.
pub fn require(reg: &dyn Registry) -> Result<Night, String> {
    load(reg).map_err(Unavailable::why)
}

/// The time now in FILETIME (100 ns since 1601).
fn filetime(since_unix: std::time::Duration) -> u64 {
    (since_unix.as_nanos() / 100) as u64 + 116_444_736_000_000_000
}

/// Both values exactly as Windows had them, to put back.
#[derive(Clone, Debug)]
pub struct Snapshot {
    state: Vec<u8>,
    settings: Vec<u8>,
}

/// The two values' bytes, or the reason Night light can't be changed.
pub fn snapshot(reg: &dyn Registry) -> Result<Snapshot, String> {
    let (_, state) = blob(reg, Key::State).map_err(Unavailable::why)?;
    let (_, settings) = blob(reg, Key::Settings).map_err(Unavailable::why)?;
    Ok(Snapshot { state, settings })
}

/// Write both values back as they were. Both are tried, and the first failure is the answer.
pub fn restore(reg: &dyn Registry, snap: &Snapshot) -> Result<(), String> {
    let state = reg.write(Key::State, &snap.state);
    let settings = reg.write(Key::Settings, &snap.settings);
    state.and(settings)
}

/// Make a change, read it back, and refuse it if Windows didn't take it. The original bytes go back
/// then. Nothing is written when either value is missing or can't be parsed.
pub fn apply(reg: &dyn Registry, edit: Edit) -> Result<Night, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    apply_at(reg, edit, now)
}

fn apply_at(reg: &dyn Registry, edit: Edit, now: std::time::Duration) -> Result<Night, String> {
    // Both values have to be there and read, whichever one the change is for.
    load(reg).map_err(Unavailable::why)?;
    let key = if matches!(edit, Edit::On(_)) { Key::State } else { Key::Settings };
    let (mut b, original) = blob(reg, key).map_err(Unavailable::why)?;
    match edit {
        // A change by hand, which the schedule replaces at its next time.
        Edit::On(on) => {
            keep(&mut b.body, Field::new(ON, INT32, vec![0]), on);
            put(&mut b.body, Field::new(MANUAL, INT32, vec![2]));
            put(&mut b.body, Field::new(CHANGED, UINT64, vlq_bytes(filetime(now))));
        }
        Edit::Strength(pct) => {
            put(&mut b.body, Field::new(KELVIN, INT16, vlq_bytes(u64::from(kelvin(pct)) * 2)));
        }
        Edit::Schedule(NightSchedule { mode, start, end }) => {
            keep(&mut b.body, Field::new(SCHEDULED, BOOL, vec![1]), mode != Mode::Off);
            if mode != Mode::Off {
                keep(&mut b.body, Field::new(HOURS, BOOL, vec![0]), mode == Mode::SetHours);
            }
            if mode == Mode::SetHours {
                put(&mut b.body, Field::new(START, STRUCT, clock(start)));
                put(&mut b.body, Field::new(END, STRUCT, clock(end)));
            }
        }
    }
    b.stamp = now.as_secs().max(b.stamp + 1);
    // The OS's own words go to the log; the user gets the one reason.
    reg.write(key, &b.bytes()).map_err(|why| {
        crate::log::info!("night light: write failed: {why}");
        DIDNT_TAKE.to_string()
    })?;
    reg.settle();
    if let Ok(night) = load(reg)
        && took(edit, &night)
    {
        return Ok(night);
    }
    // Windows put it back, or wrote something else: give it the bytes it had.
    crate::log::info!("night light: read-back didn't match {edit:?}, putting the original back");
    let _ = reg.write(key, &original);
    Err(DIDNT_TAKE.into())
}

/// Whether what was read back says the change was made.
fn took(edit: Edit, night: &Night) -> bool {
    match edit {
        Edit::On(on) => night.on == on,
        Edit::Strength(pct) => night.strength == pct.min(100),
        Edit::Schedule(s) => {
            let hours = s.mode != Mode::SetHours || (night.schedule.start, night.schedule.end) == (s.start, s.end);
            night.schedule.mode == s.mode && hours
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::time::Duration;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    // Captured on the development machine: on by hand, strength 80 %, schedule off, hours 21:00 to 07:00.
    const STATE_ON: &str = "43 42 01 00 0A 02 01 00 2A 06 A2 B6 B0 D8 06 2A 2B 0E 15 43 42 01 00 10 00 D0 0A 02 C6 14 B3 DD D7 F6 D8 FF DF EE 01 00 00 00 00";
    const SETTINGS_80: &str = "43 42 01 00 0A 02 01 00 2A 06 B0 C1 B0 D8 06 2A 2B 0E 19 43 42 01 00 CA 14 0E 15 00 CA 1E 0E 07 00 CF 28 A8 23 CA 32 00 CA 3C 00 00 00 00 00";
    // The sem-reg example: off by the schedule.
    const STATE_OFF: &str = "43 42 01 00 0a 02 01 00 2a 06 ae 81 d2 a9 06 2a 2b 0e 10 43 42 01 00 c6 14 e6 fd 92 d6 a9 91 81 ed 01 00 00 00 00";

    /// The two values in memory. A write can be made to come back as what Windows would keep.
    struct Fake {
        values: RefCell<BTreeMap<u8, Vec<u8>>>,
        /// Keep this instead of the next write, as Windows reverting it.
        revert_next: Cell<bool>,
        /// Every write that was tried.
        writes: RefCell<Vec<Vec<u8>>>,
        fail: Cell<bool>,
    }

    fn slot(key: Key) -> u8 {
        key as u8
    }

    impl Fake {
        fn with(state: Option<&str>, settings: Option<&str>) -> Self {
            let values = [(Key::State, state), (Key::Settings, settings)]
                .into_iter()
                .filter_map(|(k, v)| Some((slot(k), hex(v?))))
                .collect();
            Fake {
                values: RefCell::new(values),
                revert_next: Cell::new(false),
                writes: RefCell::default(),
                fail: Cell::new(false),
            }
        }

        fn set_up() -> Self {
            Fake::with(Some(STATE_ON), Some(SETTINGS_80))
        }

        fn bytes(&self, key: Key) -> Vec<u8> {
            self.values.borrow()[&slot(key)].clone()
        }
    }

    impl Registry for Fake {
        fn read(&self, key: Key) -> Option<Vec<u8>> {
            self.values.borrow().get(&slot(key)).cloned()
        }

        fn write(&self, key: Key, data: &[u8]) -> Result<(), String> {
            self.writes.borrow_mut().push(data.to_vec());
            if self.fail.get() {
                return Err("Access is denied".into());
            }
            if !self.revert_next.replace(false) {
                self.values.borrow_mut().insert(slot(key), data.to_vec());
            }
            Ok(())
        }
    }

    const NOW: Duration = Duration::from_secs(1_900_000_000);

    #[test]
    fn windows_values_are_read_and_rewritten_byte_for_byte() {
        for v in [STATE_ON, SETTINGS_80, STATE_OFF] {
            let b = Blob::parse(&hex(v)).expect(v);
            assert_eq!(b.bytes(), hex(v));
        }
        let state = Blob::parse(&hex(STATE_ON)).unwrap();
        let settings = Blob::parse(&hex(SETTINGS_80)).unwrap();
        assert_eq!(state.stamp, 1_795_955_490);
        let n = Night::from(&state.body, &settings.body);
        let hours = NightSchedule { mode: Mode::Off, start: 21 * 60, end: 7 * 60 };
        assert_eq!(n, Night { on: true, strength: 80, schedule: hours });
        assert!(!Night::from(&Blob::parse(&hex(STATE_OFF)).unwrap().body, &[]).on);
        // No temperature: Windows' default.
        assert_eq!(Night::from(&[], &[]).strength, 47);
    }

    #[test]
    fn turning_off_drops_the_flag_and_marks_a_manual_change() {
        let mut b = Blob::parse(&hex(STATE_ON)).unwrap();
        keep(&mut b.body, Field::new(ON, INT32, vec![0]), false);
        put(&mut b.body, Field::new(MANUAL, INT32, vec![2]));
        let out = b.bytes();
        // Two bytes less ("10 00"), the length of the content too.
        assert_eq!(out.len(), hex(STATE_ON).len() - 2);
        assert_eq!(out[18], 0x13);
        let back = Blob::parse(&out).unwrap();
        assert!(find(&back.body, ON, INT32).is_none() && find(&back.body, MANUAL, INT32).is_some());
    }

    #[test]
    fn schedule_and_strength_are_written_as_windows_does() {
        let mut b = Blob::parse(&hex(SETTINGS_80)).unwrap();
        keep(&mut b.body, Field::new(SCHEDULED, BOOL, vec![1]), true);
        keep(&mut b.body, Field::new(HOURS, BOOL, vec![0]), true);
        put(&mut b.body, Field::new(START, STRUCT, clock(21 * 60 + 30)));
        put(&mut b.body, Field::new(END, STRUCT, clock(6 * 60)));
        put(&mut b.body, Field::new(KELVIN, INT16, vlq_bytes(u64::from(kelvin(70)) * 2)));
        let content = encode(&b.body);
        assert_eq!(content, hex("02 01 C2 0A 00 CA 14 0E 15 2E 1E 00 CA 1E 0E 06 00 CF 28 CC 2B CA 32 00 CA 3C 00 00"));
        let n = Night::from(&[], &Blob::parse(&b.bytes()).unwrap().body);
        let set = NightSchedule { mode: Mode::SetHours, start: 21 * 60 + 30, end: 6 * 60 };
        assert_eq!((n.schedule, n.strength), (set, 70));
        // Midnight: no fields at all.
        assert_eq!(clock(0), vec![0]);
    }

    #[test]
    fn strength_follows_the_windows_slider() {
        assert_eq!((kelvin(0), kelvin(100), kelvin(80)), (6500, 1200, 2260));
        assert_eq!((strength(6500), strength(1200), strength(2260), strength(9000)), (0, 100, 80, 0));
        for pct in 0..=100 {
            assert_eq!(strength(kelvin(pct)), pct);
        }
    }

    #[test]
    fn damaged_values_are_refused() {
        let good = hex(SETTINGS_80);
        assert!(Blob::parse(&good[..good.len() - 1]).is_none());
        let mut longer = good.clone();
        longer.push(0);
        assert!(Blob::parse(&longer).is_none());
        let mut wrong_len = good;
        wrong_len[18] = 0x7F;
        assert!(Blob::parse(&wrong_len).is_none());
        assert!(Blob::parse(&[]).is_none());
        assert!(Blob::parse(&hex("00 00 00 00 00")).is_none());
        // A string whose length is near 2^64 would wrap the place it is read from round.
        let wraps = hex("43 42 01 00 09 FF FF FF FF FF FF FF FF FF 01");
        assert!(Blob::parse(&wraps).is_none());
        let reg = Fake::set_up();
        reg.values.borrow_mut().insert(slot(Key::State), wraps);
        assert!(read(&reg).is_none());
    }

    #[test]
    fn a_change_is_written_read_back_and_answered_with_what_windows_has() {
        let reg = Fake::set_up();
        let night = apply_at(&reg, Edit::On(false), NOW).unwrap();
        assert!(!night.on);
        // Only the state changed, and the stamp moved to now.
        assert_eq!(reg.bytes(Key::Settings), hex(SETTINGS_80));
        assert_eq!(Blob::parse(&reg.bytes(Key::State)).unwrap().stamp, NOW.as_secs());
        let night = apply_at(&reg, Edit::Strength(30), NOW).unwrap();
        assert_eq!(night.strength, 30);
        assert_eq!(read(&reg), Some(night));
    }

    #[test]
    fn the_stamp_advances_even_when_the_clock_has_not() {
        let reg = Fake::set_up();
        let stamp = Blob::parse(&hex(STATE_ON)).unwrap().stamp;
        apply_at(&reg, Edit::On(false), Duration::from_secs(1_000)).unwrap();
        assert_eq!(Blob::parse(&reg.bytes(Key::State)).unwrap().stamp, stamp + 1);
    }

    #[test]
    fn each_schedule_mode_is_written_and_read_back() {
        let reg = Fake::set_up();
        let hours = NightSchedule { mode: Mode::SetHours, start: 22 * 60 + 15, end: 6 * 60 + 45 };
        assert_eq!(apply_at(&reg, Edit::Schedule(hours), NOW).unwrap().schedule, hours);
        let sun = NightSchedule { mode: Mode::SunsetToSunrise, ..NightSchedule::default() };
        let got = apply_at(&reg, Edit::Schedule(sun), NOW).unwrap().schedule;
        // The hours stay as they were, for the next time they are wanted.
        assert_eq!(got, NightSchedule { mode: Mode::SunsetToSunrise, start: hours.start, end: hours.end });
        let off = NightSchedule::default();
        assert_eq!(apply_at(&reg, Edit::Schedule(off), NOW).unwrap().schedule.mode, Mode::Off);
    }

    #[test]
    fn a_change_windows_reverts_is_refused_and_the_original_bytes_go_back() {
        let reg = Fake::set_up();
        reg.revert_next.set(true);
        assert_eq!(apply_at(&reg, Edit::On(false), NOW), Err(DIDNT_TAKE.to_string()));
        let writes = reg.writes.borrow();
        assert_eq!(writes.len(), 2);
        assert_ne!(writes[0], hex(STATE_ON));
        assert_eq!(writes[1], hex(STATE_ON));
        assert_eq!(reg.bytes(Key::State), hex(STATE_ON));
    }

    #[test]
    fn a_value_windows_rewrote_into_something_unreadable_is_given_back_too() {
        struct Garbles(Fake);
        impl Registry for Garbles {
            fn read(&self, key: Key) -> Option<Vec<u8>> {
                self.0.read(key)
            }
            fn write(&self, key: Key, data: &[u8]) -> Result<(), String> {
                let garbled = self.0.writes.borrow().is_empty();
                self.0.write(key, data)?;
                if garbled {
                    self.0.values.borrow_mut().insert(slot(key), vec![1, 2, 3]);
                }
                Ok(())
            }
        }
        let reg = Garbles(Fake::set_up());
        assert_eq!(apply_at(&reg, Edit::Strength(10), NOW), Err(DIDNT_TAKE.to_string()));
        assert_eq!(reg.0.bytes(Key::Settings), hex(SETTINGS_80));
    }

    #[test]
    fn missing_values_are_refused_and_never_created() {
        for reg in [Fake::with(None, None), Fake::with(Some(STATE_ON), None), Fake::with(None, Some(SETTINGS_80))] {
            for edit in [Edit::On(true), Edit::Strength(5), Edit::Schedule(NightSchedule::default())] {
                assert_eq!(apply_at(&reg, edit, NOW), Err(NOT_SET_UP.to_string()));
            }
            assert!(reg.writes.borrow().is_empty());
            assert_eq!(read(&reg), None);
        }
    }

    #[test]
    fn a_value_in_a_format_seam_does_not_know_is_not_written_to() {
        let reg = Fake::with(Some("43 42 01 00 00"), Some(SETTINGS_80));
        assert_eq!(apply_at(&reg, Edit::On(true), NOW), Err(DIDNT_TAKE.to_string()));
        assert_eq!(apply_at(&reg, Edit::Strength(10), NOW), Err(DIDNT_TAKE.to_string()));
        assert!(reg.writes.borrow().is_empty());
    }

    #[test]
    fn what_is_needed_to_change_it_says_why_it_cannot_be_read() {
        assert_eq!(require(&Fake::with(None, None)), Err(NOT_SET_UP.to_string()));
        assert_eq!(require(&Fake::with(Some("43 42 01 00 00"), Some(SETTINGS_80))), Err(DIDNT_TAKE.to_string()));
        assert!(require(&Fake::set_up()).is_ok());
    }

    #[test]
    fn a_snapshot_puts_both_values_back_byte_for_byte() {
        let reg = Fake::set_up();
        let snap = snapshot(&reg).unwrap();
        apply_at(&reg, Edit::On(false), NOW).unwrap();
        apply_at(&reg, Edit::Strength(10), NOW).unwrap();
        assert_ne!(reg.bytes(Key::State), hex(STATE_ON));
        restore(&reg, &snap).unwrap();
        assert_eq!((reg.bytes(Key::State), reg.bytes(Key::Settings)), (hex(STATE_ON), hex(SETTINGS_80)));
        assert_eq!(snapshot(&Fake::with(None, None)).unwrap_err(), NOT_SET_UP);
        reg.fail.set(true);
        assert!(restore(&reg, &snap).is_err());
    }

    #[test]
    fn a_write_that_fails_says_why() {
        let reg = Fake::set_up();
        reg.fail.set(true);
        assert_eq!(apply_at(&reg, Edit::On(false), NOW), Err(DIDNT_TAKE.to_string()));
    }

    #[test]
    fn the_view_says_when_night_light_is_not_set_up() {
        let night = Night { on: true, strength: 60, schedule: NightSchedule::default() };
        assert_eq!(
            NightView::of(Some(night)),
            NightView { set_up: true, on: true, strength: 60, ..Default::default() }
        );
        assert!(!NightView::of(None).set_up);
        let json = serde_json::to_value(NightView::of(Some(night))).unwrap();
        assert_eq!(json["schedule"]["mode"], "off");
        assert_eq!(serde_json::to_value(Mode::SunsetToSunrise).unwrap(), "sunset_to_sunrise");
    }
}
