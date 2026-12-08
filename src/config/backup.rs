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
/// Backups made before an update, import or restore, on a schema change or of a file that didn't load,
/// kept together. One made by hand is never deleted by Seam.
const KEEP_AUTOMATIC: usize = 20;
/// The biggest backup read: a local copy and the shared part, each up to what the folder may hold.
const MAX_READ: usize = 4 * sync::MAX_READ;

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
        }
    }

    fn automatic(self) -> bool {
        !matches!(self, Reason::Daily | Reason::Manual)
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
    /// `config.json` as stored. A file that wasn't JSON is kept as its text.
    config: &'a Value,
    /// With a settings folder, the shared part as this PC last saw it in the folder (`folder::base`).
    #[serde(skip_serializing_if = "Option::is_none")]
    shared: Option<&'a Value>,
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

/// One writer at a time, so two backups in the same second get two names and a prune never races one.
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
    folder::folder().and(folder::base())
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// A backup's file from its id, which has to be a plain `.json` name in the folder. Never a link, as
/// `config.json` in a settings folder never is.
fn path_of(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let plain = id.ends_with(".json")
        && !id.contains(['/', '\\', ':'])
        && !id.contains("..")
        && !id.chars().any(char::is_control)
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

/// Write a backup of `config` in `dir`, under a name no other backup has.
fn write_in(
    dir: &Path,
    config: &Value,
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
        config,
        shared,
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    let _writing = writing();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if is_link(dir) {
        return Err("The backups folder is a link, so Seam doesn't write there".to_string());
    }
    let stem = at.stem(reason);
    let id = std::iter::once(format!("{stem}.json"))
        .chain((2..100).map(|n| format!("{stem}_{n}.json")))
        .find(|name| std::fs::symlink_metadata(dir.join(name)).is_err())
        .ok_or_else(|| "Too many backups at once".to_string())?;
    write_atomic(&dir.join(&id), &text).map_err(|e| e.to_string())?;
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

/// What `config.json` holds now, as JSON, or as its text when it isn't JSON.
fn on_disk(config: &Path) -> std::io::Result<Value> {
    let bytes = std::fs::read(config)?;
    Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned())))
}

/// Back up `config.json` as it is on disk, for when no tray is running.
pub fn create(reason: Reason, to_version: Option<&str>) -> Result<Backup, String> {
    let config = on_disk(&Config::path()).map_err(|e| e.to_string())?;
    write_in(&dir(), &config, shared_now().as_ref(), (reason, to_version), Stamp::now())
}

/// Back up a config the tray holds, `config.json` as it will be written.
pub fn create_from(config: &Value, reason: Reason, to_version: Option<&str>) -> Result<Backup, String> {
    write_in(&dir(), config, shared_now().as_ref(), (reason, to_version), Stamp::now())
}

/// Keep a file that didn't load whole, unless the newest such backup already holds the same.
pub(super) fn keep_unreadable(dir: &Path, config: &Value) {
    let newest = list_in(dir).into_iter().find(|b| b.reason == Reason::Unreadable);
    let same = newest.and_then(|b| read_file(dir, &b.id).ok()).is_some_and(|file| file.get("config") == Some(config));
    if same {
        return;
    }
    if let Err(e) = write_in(dir, config, None, (Reason::Unreadable, None), Stamp::now()) {
        log::info!("backup of the config that didn't load not written: {e}");
    }
}

/// Keep the file as it was before a newer Seam moved it forward.
pub(super) fn keep_schema(dir: &Path, config: &Value) {
    if let Err(e) = write_in(dir, config, None, (Reason::Schema, None), Stamp::now()) {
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
        && let Ok(before) = on_disk(config)
        && let Err(e) = write_in(dir, &before, shared, (Reason::Daily, None), at)
    {
        log::info!("daily backup not written: {e}");
    }
    *done = Some(today);
}

/// The backups in `dir`, newest first. A file that isn't a backup, or is a link, isn't one.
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
    // Names start with the local time they were made at.
    found.sort_by(|a, b| b.id.cmp(&a.id));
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
    Ok(Config::settled(parsed.config))
}

/// The config in a backup, as a start-up load reads it: what this version can't read is left out and
/// an older file is moved forward. Unlike an import, places, startup commands and display settings stay.
pub fn read(id: &str) -> Result<Config, String> {
    read_in(&dir(), id)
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

/// Keep the newest daily backups and the newest automatic ones. One made by hand stays.
fn prune_locked(dir: &Path) {
    let all = list_in(dir);
    let daily = all.iter().filter(|b| b.reason == Reason::Daily).skip(KEEP_DAILY);
    let automatic = all.iter().filter(|b| b.reason.automatic()).skip(KEEP_AUTOMATIC);
    for old in daily.chain(automatic) {
        if let Ok(path) = path_of(dir, &old.id)
            && let Err(e) = std::fs::remove_file(path)
        {
            log::info!("old backup {} not deleted: {e}", old.id);
        }
    }
}

pub fn prune() {
    let _writing = writing();
    prune_locked(&dir());
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
