//! Backups of the whole config in `%APPDATA%\Seam\backups`, one file each: before an update, an import
//! or a restore, once a day, when a newer Seam first moves an older file forward, when a file didn't
//! load whole, and by hand. Only for this PC: never in the install folder or the settings folder.
//! The folder's files are untrusted: one that isn't a backup is skipped, never deleted.

use super::*;
use serde_json::Value;
use std::io::Read;
use std::sync::Mutex;

pub const DIR: &str = "backups";
const FORMAT: u32 = 1;
/// Daily backups kept.
const KEEP_DAILY: usize = 7;
/// Backups made before an update, import or restore, or on a schema change, kept together. One made
/// by hand and one with a reason a newer Seam gave are never deleted by Seam.
const KEEP_AUTOMATIC: usize = 20;
/// Backups of a file that didn't load kept, and the oldest of them besides, which may be the only copy
/// of what a newer Seam wrote before this one first saved over it.
const KEEP_UNREADABLE: usize = 50;
/// The biggest backup read: a local copy and the shared part, each up to what the folder may hold.
const MAX_READ: usize = 4 * sync::MAX_READ;
/// A temp file left this long by a write that never finished is deleted.
const STALE_TMP: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Why a backup was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Update,
    Import,
    Restore,
    Schema,
    Daily,
    Manual,
    /// The file didn't load whole, or was from a newer Seam, or wasn't JSON at all.
    Unreadable,
    /// A reason only a newer Seam knows. It is listed and restored, and never deleted.
    #[serde(other)]
    Unknown,
}

impl Reason {
    fn name(self) -> &'static str {
        match self {
            Reason::Update => "update",
            Reason::Import => "import",
            Reason::Restore => "restore",
            Reason::Schema => "schema",
            Reason::Daily => "daily",
            Reason::Manual => "manual",
            Reason::Unreadable => "unreadable",
            Reason::Unknown => "unknown",
        }
    }

    /// One of the backups kept together, the newest 20.
    fn automatic(self) -> bool {
        matches!(self, Reason::Update | Reason::Import | Reason::Restore | Reason::Schema)
    }
}

/// One backup in the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// The file name in the backups folder.
    pub id: String,
    /// RFC 3339, local time.
    pub made_at: String,
    pub seam_version: String,
    pub reason: Reason,
    /// The version an update was going to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_version: Option<String>,
    /// Bytes.
    pub size: u64,
}

/// The file, as written.
#[derive(Serialize)]
struct File<'a> {
    seam_backup: u32,
    made_at: String,
    seam_version: &'static str,
    reason: Reason,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_version: Option<&'a str>,
    /// `config.json` as stored, or null when it wasn't JSON.
    config: &'a Value,
    /// A `config.json` that wasn't JSON, every byte of it, in base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    original: Option<String>,
    /// With a settings folder, the shared part as this PC last saw it in the folder (`folder::base`).
    /// It is there to recover by hand: a restore doesn't use it.
    #[serde(skip_serializing_if = "Option::is_none")]
    shared: Option<&'a Value>,
}

/// What a backup keeps of `config.json`: the file as JSON, or the bytes of one that isn't.
#[derive(Clone, Copy)]
pub(super) struct Kept<'a> {
    pub config: &'a Value,
    pub original: Option<&'a [u8]>,
}

impl<'a> Kept<'a> {
    pub fn json(config: &'a Value) -> Kept<'a> {
        Kept { config, original: None }
    }

    pub fn bytes(original: &'a [u8]) -> Kept<'a> {
        static NULL: Value = Value::Null;
        Kept { config: &NULL, original: Some(original) }
    }
}

/// The file, as read for the list.
#[derive(Deserialize)]
struct Head {
    seam_backup: u32,
    made_at: String,
    seam_version: String,
    reason: Reason,
    #[serde(default)]
    to_version: Option<String>,
}

/// A local time and its offset from UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    /// Minutes east of UTC.
    pub offset: i32,
}

impl Stamp {
    #[cfg(windows)]
    pub fn now() -> Stamp {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let t = unsafe { GetLocalTime() };
        let mut zone = TIME_ZONE_INFORMATION::default();
        // 1 is standard time, 2 daylight time, anything else neither.
        let offset = match unsafe { GetTimeZoneInformation(&mut zone) } {
            1 => zone.Bias + zone.StandardBias,
            2 => zone.Bias + zone.DaylightBias,
            _ => zone.Bias,
        };
        Stamp {
            year: t.wYear,
            month: t.wMonth,
            day: t.wDay,
            hour: t.wHour,
            minute: t.wMinute,
            second: t.wSecond,
            offset: -offset,
        }
    }

    #[cfg(not(windows))]
    pub fn now() -> Stamp {
        Stamp { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0, offset: 0 }
    }

    /// `2026-12-08`.
    fn date(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `2026-12-08_114703_daily`.
    fn stem(self, reason: Reason) -> String {
        format!("{}_{:02}{:02}{:02}_{}", self.date(), self.hour, self.minute, self.second, reason.name())
    }

    /// `2026-12-08T11:47:03+01:00`.
    fn rfc3339(self) -> String {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let off = self.offset.unsigned_abs();
        let time = format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second);
        format!("{}T{time}{sign}{:02}:{:02}", self.date(), off / 60, off % 60)
    }
}

/// Seconds since 1970 of an RFC 3339 time such as `made_at`, whatever its offset. None for anything else.
fn instant(time: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| time.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let offset = match time.get(19..)? {
        "Z" => 0,
        zone => {
            let sign = match zone.get(..1)? {
                "+" => 1,
                "-" => -1,
                _ => return None,
            };
            sign * (number(20..22)? * 60 + number(23..25)?)
        }
    };
    // Days since 1970-01-01 (Howard Hinnant's algorithm).
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset * 60)
}

/// Base64 with padding, the standard alphabet.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            let shown = i <= chunk.len();
            out.push(if shown { ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// One writer at a time in this process, so a prune never races a write. Another process is kept off
/// a name by the file that holds it (see `write_new`).
static WRITING: Mutex<()> = Mutex::new(());

fn writing() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The backups folder on this PC.
pub fn dir() -> PathBuf {
    folder::local_dir().join(DIR)
}

/// The shared part to keep with a backup, while the settings are in a folder.
fn shared_now() -> Option<Value> {
    folder::folder().and_then(|_| folder::base())
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// A name Windows keeps for a device, whatever comes after it: `CON.json` opens the console.
fn reserved(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    // A digit, or the superscript ¹, ² or ³, which Windows reserves too.
    let numbered = |prefix: &str| {
        let digit = |c: char| c.is_ascii_digit() || "¹²³".contains(c);
        let rest = stem.strip_prefix(prefix).unwrap_or_default();
        rest.chars().count() == 1 && rest.chars().all(digit)
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// A backup's file from its id, which has to be a plain `.json` name in the folder. Never a link, as
/// `config.json` in a settings folder never is, and never a device's name.
fn path_of(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let plain = id.ends_with(".json")
        && !id.contains(['/', '\\', ':'])
        && !id.contains("..")
        && !id.chars().any(char::is_control)
        && !reserved(id)
        && Path::new(id).file_name().is_some_and(|name| name == id);
    if !plain {
        return Err("That isn't a backup".to_string());
    }
    let path = dir.join(id);
    if is_link(dir) || is_link(&path) {
        return Err("That backup is a link, so Seam doesn't use it".to_string());
    }
    Ok(path)
}

/// A file's bytes, never more than the limit.
fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_READ as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_READ {
        return Err(std::io::Error::other("the file is too big"));
    }
    Ok(bytes)
}

/// Write `text` under the first name from `stem` that nothing has. The name is taken first with a file
/// only this call can create, so another process backing up in the same second takes the next one, and
/// the backup then replaces it in one step from a temp file of this process's own.
fn write_new(dir: &Path, stem: &str, text: &str) -> Result<String, String> {
    let names = std::iter::once(format!("{stem}.json")).chain((2..100).map(|n| format!("{stem}_{n}.json")));
    for id in names {
        let path = dir.join(&id);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
        let tmp = dir.join(format!("{}.{}.json.tmp", id.trim_end_matches(".json"), std::process::id()));
        let written = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_file(&path);
            return Err(e.to_string());
        }
        return Ok(id);
    }
    Err("Too many backups at once".to_string())
}

/// Write a backup of `kept` in `dir`, under a name no other backup has.
fn write_in(
    dir: &Path,
    kept: Kept<'_>,
    shared: Option<&Value>,
    (reason, to_version): (Reason, Option<&str>),
    at: Stamp,
) -> Result<Backup, String> {
    let file = File {
        seam_backup: FORMAT,
        made_at: at.rfc3339(),
        seam_version: env!("CARGO_PKG_VERSION"),
        reason,
        to_version,
        config: kept.config,
        original: kept.original.map(base64),
        shared,
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    let _writing = writing();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if is_link(dir) {
        return Err("The backups folder is a link, so Seam doesn't write there".to_string());
    }
    let id = write_new(dir, &at.stem(reason), &text)?;
    let made = Backup {
        id,
        made_at: file.made_at,
        seam_version: file.seam_version.to_string(),
        reason,
        to_version: to_version.map(str::to_string),
        size: text.len() as u64,
    };
    prune_locked(dir);
    Ok(made)
}

/// What `config.json` holds now: the file as JSON, or the bytes of one that isn't.
fn on_disk(config: &Path) -> std::io::Result<(Value, Option<Vec<u8>>)> {
    let bytes = std::fs::read(config)?;
    Ok(match serde_json::from_slice(&bytes) {
        Ok(value) => (value, None),
        Err(_) => (Value::Null, Some(bytes)),
    })
}

fn create_in(
    dir: &Path,
    config: &Path,
    shared: Option<&Value>,
    made: (Reason, Option<&str>),
    at: Stamp,
) -> Result<Backup, String> {
    create_in_with(&HEALTH, dir, config, shared, made, at)
}

/// `create_in`, noting how it went in `health`.
fn create_in_with(
    health: &Mutex<Health>,
    dir: &Path,
    config: &Path,
    shared: Option<&Value>,
    made: (Reason, Option<&str>),
    at: Stamp,
) -> Result<Backup, String> {
    let made_by = made.0;
    let result = on_disk(config).map_err(|e| e.to_string()).and_then(|(value, original)| {
        write_in(dir, Kept { config: &value, original: original.as_deref() }, shared, made, at)
    });
    noted_in(health, result, made_by, at)
}

/// A backup that couldn't be made, for the Seam window to say so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub reason: Reason,
    pub error: String,
    /// RFC 3339, local time, as `Backup::made_at`.
    pub at: String,
}

/// How backups have gone since the tray started. Not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// The last backup tried failed. The next one that is written clears it.
    pub failed: Option<Failure>,
    /// When the last one was written, as `Backup::made_at`.
    pub last_good: Option<String>,
}

static HEALTH: Mutex<Health> = Mutex::new(Health { failed: None, last_good: None });

pub fn health() -> Health {
    HEALTH.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Remember how a backup went, and pass the result on.
fn noted(result: Result<Backup, String>, reason: Reason, at: Stamp) -> Result<Backup, String> {
    noted_in(&HEALTH, result, reason, at)
}

fn noted_in(
    health: &Mutex<Health>,
    result: Result<Backup, String>,
    reason: Reason,
    at: Stamp,
) -> Result<Backup, String> {
    let mut health = health.lock().unwrap_or_else(|e| e.into_inner());
    match &result {
        Ok(made) => *health = Health { failed: None, last_good: Some(made.made_at.clone()) },
        Err(error) => health.failed = Some(Failure { reason, error: error.clone(), at: at.rfc3339() }),
    }
    result
}

/// Back up `config.json` as it is on disk, for when no tray is running.
pub fn create(reason: Reason, to_version: Option<&str>) -> Result<Backup, String> {
    create_in(&dir(), &Config::path(), shared_now().as_ref(), (reason, to_version), Stamp::now())
}

/// Back up a config the tray holds, `config.json` as it will be written.
pub fn create_from(config: &Value, reason: Reason, to_version: Option<&str>) -> Result<Backup, String> {
    let at = Stamp::now();
    noted(write_in(&dir(), Kept::json(config), shared_now().as_ref(), (reason, to_version), at), reason, at)
}

/// Keep a file that didn't load whole, unless a backup of one already holds the same.
pub(super) fn keep_unreadable(dir: &Path, kept: Kept<'_>) -> Result<(), String> {
    let original = kept.original.map(base64);
    let kept_before = list_in(dir).into_iter().filter(|b| b.reason == Reason::Unreadable).any(|b| {
        let Ok(file) = read_file(dir, &b.id) else { return false };
        file.get("config") == Some(kept.config) && file.get("original").and_then(Value::as_str) == original.as_deref()
    });
    if kept_before {
        return Ok(());
    }
    let at = Stamp::now();
    noted(write_in(dir, kept, None, (Reason::Unreadable, None), at), Reason::Unreadable, at).map(|_| ())
}

/// Keep the file as it was before a newer Seam moved it forward.
pub(super) fn keep_schema(dir: &Path, config: &Value) {
    let at = Stamp::now();
    if let Err(e) = noted(write_in(dir, Kept::json(config), None, (Reason::Schema, None), at), Reason::Schema, at) {
        log::info!("backup before the settings upgrade not written: {e}");
    }
}

/// The last day a daily backup was looked for, by folder, so a save only looks once a day.
static DAILY: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// Before a save: on the first one of the day, back up `config.json` as it is before it, then prune.
pub fn daily() {
    daily_in(&dir(), &Config::path(), shared_now().as_ref(), Stamp::now());
}

fn daily_in(dir: &Path, config: &Path, shared: Option<&Value>, at: Stamp) {
    let today = (dir.to_path_buf(), at.date());
    let mut done = DAILY.lock().unwrap_or_else(|e| e.into_inner());
    if done.as_ref() == Some(&today) {
        return;
    }
    let made_today =
        list_in(dir).iter().any(|b| b.reason == Reason::Daily && b.id.starts_with(&format!("{}_", today.1)));
    // Nothing is saved yet the first time: there is nothing to keep.
    if !made_today
        && config.exists()
        && let Err(e) = create_in(dir, config, shared, (Reason::Daily, None), at)
    {
        log::info!("daily backup not written: {e}");
    }
    *done = Some(today);
}

/// The backups in `dir`, newest first by when they were made, whatever the clock or time zone did
/// in between. A file that isn't a backup, or is a link, isn't one.
fn list_in(dir: &Path) -> Vec<Backup> {
    if is_link(dir) {
        return Vec::new();
    }
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<Backup> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|id| {
            let bytes = read_capped(&path_of(dir, &id).ok()?).ok()?;
            let head: Head = serde_json::from_slice(&bytes).ok().filter(|h: &Head| h.seam_backup == FORMAT)?;
            let Head { made_at, seam_version, reason, to_version, .. } = head;
            Some(Backup { id, made_at, seam_version, reason, to_version, size: bytes.len() as u64 })
        })
        .collect();
    // A time that doesn't read counts as the oldest. Two in the same second go by name.
    found.sort_by(|a, b| (instant(&b.made_at), &b.id).cmp(&(instant(&a.made_at), &a.id)));
    found
}

pub fn list() -> Vec<Backup> {
    list_in(&dir())
}

/// A backup file, as JSON.
fn read_file(dir: &Path, id: &str) -> Result<Value, String> {
    let bytes = read_capped(&path_of(dir, id)?).map_err(|_| "That backup isn't there".to_string())?;
    let file: Value = serde_json::from_slice(&bytes).map_err(|_| "That backup can't be read".to_string())?;
    if file.get("seam_backup").and_then(Value::as_u64) != Some(u64::from(FORMAT)) {
        return Err("That isn't a backup".to_string());
    }
    Ok(file)
}

fn read_in(dir: &Path, id: &str) -> Result<Config, String> {
    let file = read_file(dir, id)?;
    let Some(config) = file.get("config").filter(|c| c.is_object()) else {
        return Err("That backup holds a file Seam couldn't read".to_string());
    };
    let parsed = lenient::from_value(config.clone()).map_err(|_| "That backup can't be read".to_string())?;
    for dropped in &parsed.dropped {
        log::info!("backup {id}: left out {dropped}");
    }
    let mut config = Config::settled(parsed.config);
    // What this version took of a newer Seam's file is in this version's shape, so it says so: a
    // settings folder would otherwise read it as from a newer Seam on every other PC.
    config.version = config.version.min(CURRENT_VERSION);
    Ok(config)
}

/// The config in a backup, as a start-up load reads it: what this version can't read is left out and
/// an older file is moved forward. Unlike an import, places, startup commands and display settings stay.
pub fn read(id: &str) -> Result<Config, String> {
    read_in(&dir(), id)
}

/// A restored config as the tray takes it in place of `current`: this PC keeps its settings folder, and
/// only the shared file has a stamp.
pub fn taken_over(mut restored: Config, current: &Config) -> Config {
    restored.config_folder.clone_from(&current.config_folder);
    restored.sync = None;
    restored
}

fn delete_in(dir: &Path, id: &str) -> Result<(), String> {
    let path = path_of(dir, id)?;
    let _writing = writing();
    let made = list_in(dir).into_iter().find(|b| b.id == id).ok_or_else(|| "That backup isn't there".to_string())?;
    if made.reason != Reason::Manual {
        return Err("Seam deletes its own backups when they're old".to_string());
    }
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Delete a backup made by hand.
pub fn delete(id: &str) -> Result<(), String> {
    delete_in(&dir(), id)
}

/// Keep the newest daily backups, the newest automatic ones, and the newest of a file that didn't load
/// with the oldest of those, and drop what writes that never finished left. One made by hand and one a
/// newer Seam made for a reason this one doesn't know stay.
fn prune_locked(dir: &Path) {
    let all = list_in(dir);
    let daily = all.iter().filter(|b| b.reason == Reason::Daily).skip(KEEP_DAILY);
    let automatic = all.iter().filter(|b| b.reason.automatic()).skip(KEEP_AUTOMATIC);
    let unreadable: Vec<&Backup> = all.iter().filter(|b| b.reason == Reason::Unreadable).collect();
    // The newest ones and the oldest one stay.
    let between = unreadable.len().saturating_sub(KEEP_UNREADABLE + 1);
    let unreadable = unreadable.into_iter().skip(KEEP_UNREADABLE).take(between);
    for old in daily.chain(automatic).chain(unreadable) {
        if let Ok(path) = path_of(dir, &old.id)
            && let Err(e) = std::fs::remove_file(path)
        {
            log::info!("old backup {} not deleted: {e}", old.id);
        }
    }
    // A temp file, or an empty name a write took and never filled, left a day ago by a crash.
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let stale = entries.filter(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(meta) = e.metadata().ok().filter(|_| e.file_type().is_ok_and(|t| t.is_file())) else { return false };
        let old = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|o| o > STALE_TMP);
        old && (name.ends_with(".json.tmp") || (name.ends_with(".json") && meta.len() == 0))
    });
    for tmp in stale {
        let _ = std::fs::remove_file(tmp.path());
    }
}

pub fn prune() {
    let _writing = writing();
    prune_locked(&dir());
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
