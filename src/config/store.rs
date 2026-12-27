//! Where the file lives, and reading, importing and saving it.

use super::*;
use crate::state::SaveProblem;
use std::sync::{Mutex, MutexGuard};

/// Why saves to a file are held.
#[derive(Clone)]
enum Hold {
    /// It didn't load whole and no copy of it could be kept: its bytes, to try again.
    Bytes(Vec<u8>),
    /// It couldn't be read at all, so what runs was never loaded from it.
    Unread,
}

/// Files whose saves are held: a save would lose what this Seam can't read, so none happens until
/// it is dealt with. By path, as a test's file is never the real one.
static HELD: Mutex<Vec<(PathBuf, Hold)>> = Mutex::new(Vec::new());

/// Files the last write to failed, by path for the same reason.
static FAILED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<(PathBuf, Hold)>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

fn hold(p: &Path, why: Hold) {
    let mut held = held();
    held.retain(|(path, _)| path != p);
    held.push((p.to_path_buf(), why));
}

/// Tries in all for a read or a write that fails, and how long between them.
const TRIES: u32 = 5;
const TRY_GAP: std::time::Duration =
    if cfg!(test) { std::time::Duration::from_millis(1) } else { std::time::Duration::from_millis(200) };

/// `once`, again after a gap while it fails, as a file another program has open does for a moment.
/// A file that isn't there is an answer, not a failure.
pub(super) fn tries<T>(mut once: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut result = once();
    for _ in 1..TRIES {
        match &result {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(TRY_GAP);
                result = once();
            }
            _ => break,
        }
    }
    result
}

/// Whether `e` says there is no file at `p`, as on a first launch. With the folder Seam's own is in gone
/// too, such as a roaming profile on a share that is offline, the file may only be out of reach.
fn is_absent(p: &Path, e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound && p.ancestors().nth(2).is_none_or(Path::is_dir)
}

/// What a write came to: a failure is logged when it starts, and one line when it works again.
fn note_write(p: &Path, result: &std::io::Result<()>) {
    let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
    let was = failed.iter().any(|path| path == p);
    match result {
        Err(e) if !was => {
            log::info!("config.json couldn't be written, so changes aren't saved until it can: {e}");
            failed.push(p.to_path_buf());
        }
        Ok(()) if was => {
            log::info!("config.json is written again");
            failed.retain(|path| path != p);
        }
        _ => {}
    }
}

pub(super) fn write_failed(p: &Path) -> bool {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|path| path == p)
}

/// What a turn of the save thread came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Saves are held, so nothing was written.
    Held,
    Saved,
    /// The write failed, and nothing was pushed to the settings folder.
    Failed,
}

pub(super) fn is_held(p: &Path) -> bool {
    held().iter().any(|(path, _)| path == p)
}

pub(super) fn problem(p: &Path) -> Option<SaveProblem> {
    if held().iter().any(|(path, why)| path == p && matches!(why, Hold::Unread)) {
        Some(SaveProblem::Unread)
    } else {
        write_failed(p).then_some(SaveProblem::Failed)
    }
}

/// The most copies kept beside `config.json` when the backups folder can't be written.
const MAX_BESIDE: usize = 10;

/// A copy of a file that didn't load whole: in the backups folder, or beside it when that can't be
/// written. Where it went, or why it went nowhere.
fn keep_copy(p: &Path, bytes: &[u8]) -> Result<String, String> {
    let value = serde_json::from_slice::<serde_json::Value>(bytes).ok();
    let kept = value.as_ref().map_or_else(|| backup::Kept::bytes(bytes), backup::Kept::json);
    let Err(first) = backup::keep_unreadable(&p.with_file_name(backup::DIR), kept) else {
        return Ok("the backups folder".to_string());
    };
    keep_beside(p, bytes).map(|to| to.display().to_string()).map_err(|e| format!("{first}, and beside it: {e}"))
}

/// Whether saves to `p` may go on: none is held, or a copy kept now lets them.
fn may_save(p: &Path) -> bool {
    let Some(why) = held().iter().find(|(path, _)| path == p).map(|(_, why)| why.clone()) else {
        return true;
    };
    let bytes = match why {
        Hold::Bytes(bytes) => bytes,
        // A file that reads fine by now stays held: what runs was never loaded from it, so a save
        // would reset the user's settings. A restart loads it. Only a file that is gone is free to write.
        Hold::Unread => {
            if !matches!(std::fs::metadata(p), Err(e) if is_absent(p, &e)) {
                return false;
            }
            log::info!("config.json is gone, so saving goes on");
            held().retain(|(path, _)| path != p);
            return true;
        }
    };
    match keep_copy(p, &bytes) {
        Ok(kept) => {
            log::info!("config.json is kept in {kept} now, so saving goes on");
            held().retain(|(path, _)| path != p);
            true
        }
        Err(_) => false,
    }
}

/// What the tray's start-up load came to.
pub(super) struct Loaded {
    pub config: Config,
    /// What to log about it.
    pub notes: Vec<String>,
    /// No copy of a file that didn't load whole could be kept, or the file couldn't be read, so nothing may be saved.
    pub hold_saves: bool,
}

impl Loaded {
    fn clean(config: Config) -> Loaded {
        Loaded { config, notes: Vec::new(), hold_saves: false }
    }
}

/// `config.json.<what>`, then `config.json.<what>.2` and on up to `most`, for a copy that never replaces another.
fn numbered<'a>(p: &'a Path, what: &'a str, most: usize) -> impl Iterator<Item = PathBuf> + 'a {
    let first = p.with_extension(format!("json.{what}"));
    std::iter::once(first).chain((2..=most).map(move |n| p.with_extension(format!("json.{what}.{n}"))))
}

/// A copy of the file beside it, under a name nothing has, for when the backups folder can't be written.
/// At most `MAX_BESIDE` of them: past that saves are held.
fn keep_beside(p: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    for name in numbered(p, "unreadable", MAX_BESIDE) {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&name) {
            Ok(mut file) => {
                // A short copy would take a name and hold nothing, so it goes.
                if let Err(e) = std::io::Write::write_all(&mut file, bytes).and_then(|()| file.sync_all()) {
                    drop(file);
                    let _ = std::fs::remove_file(&name);
                    return Err(e);
                }
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// Write-then-rename so a crash never leaves half a file.
pub(crate) fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

impl Config {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("Seam").join("config.json")
    }

    /// The tray's start-up load, with what to log about it once the log is on. Only the tray loads
    /// this way: a file that didn't load whole is backed up first, and one that isn't JSON is set aside.
    /// When no copy of such a file could be kept, nothing is saved until one is (see `save_turn`).
    pub fn load() -> (Config, Vec<String>) {
        let loaded = Self::load_noted(&Self::path());
        (loaded.config, loaded.notes)
    }

    /// Saves are held because no copy of a file that didn't load whole could be kept yet, or the file
    /// couldn't be read at start-up.
    pub fn saves_held() -> bool {
        is_held(&Self::path())
    }

    /// Why changes aren't being saved, apart from the copy of the file: it couldn't be read at start-up
    /// (which wins), or the last write failed.
    pub fn save_problem() -> Option<SaveProblem> {
        problem(&Self::path())
    }

    #[cfg(test)]
    pub(super) fn load_from(p: &Path) -> Config {
        Self::load_noted(p).config
    }

    pub(super) fn load_noted(p: &Path) -> Loaded {
        Self::load_with(p, || std::fs::read(p))
    }

    /// `load_noted`, with the read passed in so a test can make it fail at first.
    pub(super) fn load_with(p: &Path, read: impl FnMut() -> std::io::Result<Vec<u8>>) -> Loaded {
        held().retain(|(path, _)| path != p);
        let bytes = match tries(read) {
            Ok(bytes) => bytes,
            Err(e) if is_absent(p, &e) => return Loaded::clean(Config::default()),
            Err(e) => {
                // Defaults saved over a file that is only locked for now would lose the real settings.
                hold(p, Hold::Unread);
                let note = format!("config.json couldn't be read ({e}), so nothing is saved until Seam is restarted");
                return Loaded { notes: vec![note], hold_saves: true, ..Loaded::clean(Config::default()) };
            }
        };
        let backups = p.with_file_name(backup::DIR);
        let parsed = match lenient::parse(&bytes) {
            Ok(parsed) => parsed,
            Err(e) => return Self::set_aside(p, &bytes, &e),
        };
        let mut loaded = Loaded { notes: Self::notes(&parsed), ..Loaded::clean(Config::default()) };
        // A newer Seam's file that this one has saved since loses nothing more, so it isn't kept again.
        let newer = parsed.config.version > CURRENT_VERSION;
        let own = serde_json::to_value(&parsed.config).ok().as_ref() == Some(&parsed.value);
        // What this Seam can't read goes at the next save, so the file as it was is kept first.
        if (parsed.loses() || (newer && !own))
            && let Err(e) = backup::keep_unreadable(&backups, backup::Kept::json(&parsed.value))
        {
            loaded.notes.push(format!("backup of config.json not written: {e}"));
            match keep_beside(p, &bytes) {
                Ok(kept) => loaded.notes.push(format!("config.json was kept as {} instead", kept.display())),
                Err(e) => {
                    loaded
                        .notes
                        .push(format!("no copy of config.json kept ({e}), so nothing is saved until one can be"));
                    loaded.hold_saves = true;
                    hold(p, Hold::Bytes(bytes.clone()));
                }
            }
        }
        if parsed.config.version < CURRENT_VERSION {
            keep_v1_copy(p, &bytes);
            backup::keep_schema(&backups, &parsed.value);
            loaded.notes.push(format!("config.json is moved forward from version {}", parsed.config.version));
        }
        loaded.config = Self::settled(parsed.config);
        loaded
    }

    /// A file that isn't a config: kept in a backup, every byte of it, and set aside under a name of its
    /// own so the next save doesn't destroy the layouts in it. A pointer to a settings folder in it is kept,
    /// so the shared part comes back from the folder.
    pub(super) fn set_aside(p: &Path, bytes: &[u8], why: &str) -> Loaded {
        let mut loaded = Loaded::clean(Config::default());
        let backed_up = backup::keep_unreadable(&p.with_file_name(backup::DIR), backup::Kept::bytes(bytes));
        if let Err(e) = &backed_up {
            loaded.notes.push(format!("backup of config.json not written: {e}"));
        }
        let free = numbered(p, "corrupt", 99).find(|name| std::fs::symlink_metadata(name).is_err());
        let moved = free.ok_or_else(|| std::io::Error::other("no free name")).and_then(|to| {
            std::fs::rename(p, &to)?;
            Ok(to)
        });
        match &moved {
            Ok(to) => {
                loaded.notes.push(format!("config.json isn't a config, so it was set aside as {}: {why}", to.display()))
            }
            Err(e) => loaded.notes.push(format!("config.json isn't a config and couldn't be set aside ({e}): {why}")),
        }
        if backed_up.is_err() && moved.is_err() {
            loaded.notes.push("no copy of config.json kept, so nothing is saved until one can be".to_string());
            loaded.hold_saves = true;
            hold(p, Hold::Bytes(bytes.to_vec()));
        }
        let folder = serde_json::from_slice::<serde_json::Value>(bytes)
            .ok()
            .and_then(|v| v.get("config_folder")?.as_str().map(str::to_string));
        if folder.is_some() {
            loaded.notes.push("the shared part is rebuilt from the settings folder".to_string());
        }
        loaded.config.config_folder = folder;
        loaded
    }

    /// `load`, for anything but the tray's start-up: a file that doesn't load whole is read as far as
    /// it can be, and nothing is renamed, written or backed up.
    pub fn load_read_only() -> Config {
        Self::read_only_from(&Self::path())
    }

    pub(super) fn read_only_from(p: &Path) -> Config {
        let Ok(bytes) = std::fs::read(p) else { return Config::default() };
        match lenient::parse(&bytes) {
            Ok(parsed) => {
                for note in Self::notes(&parsed) {
                    log::info!("{note}");
                }
                Self::settled(parsed.config)
            }
            Err(e) => {
                log::info!("config.json isn't a config: {e}");
                Config::default()
            }
        }
    }

    /// What to log about a load that wasn't clean.
    fn notes(parsed: &lenient::Parsed) -> Vec<String> {
        let mut notes: Vec<String> =
            parsed.dropped.iter().map(|dropped| format!("config.json: left out {dropped}")).collect();
        if parsed.partly && notes.is_empty() {
            notes.push("config.json didn't parse whole, but nothing had to be left out".to_string());
        }
        if parsed.config.version > CURRENT_VERSION {
            notes.push(format!("config.json is from a newer Seam (version {})", parsed.config.version));
        }
        notes
    }

    /// A config as read, the way every load leaves it: an older file moved forward, and what a file
    /// can't have taken out. Unlike an import, places, startup commands and display settings stay.
    pub(super) fn settled(mut c: Config) -> Config {
        if c.version < CURRENT_VERSION {
            c.migrate_v1();
        }
        c.migrate_sign_in();
        c.clean_items();
        c.repair_screens();
        // Only the shared file has a stamp.
        c.sync = None;
        c
    }

    /// What a file can't have: a clear startup command, which is only ever the panel's on its way
    /// to be sealed, and an item in the last session, which a capture never makes (D736, D737).
    fn clean_items(&mut self) {
        for desk in self.desks.values_mut() {
            desk.workspaces = crate::workspace::without_clear(&desk.workspaces);
            if let Some(session) = desk.last_session.take() {
                desk.last_session = crate::workspace::without_items(&[session]).pop();
            }
        }
    }

    /// Read a file the user chose to import. Old files convert, as on load. A
    /// folder or page from a file is never opened (D98, D330), so they're dropped.
    pub fn from_import(bytes: &[u8]) -> Result<Config, String> {
        let mut c: Config = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if c.version < CURRENT_VERSION {
            c.migrate_v1();
        }
        c.migrate_sign_in();
        c.repair_screens();
        // A settings file shouldn't point this PC at another one's folder.
        (c.config_folder, c.sync) = (None, None);
        for desk in c.desks.values_mut() {
            let clean = |saved: &[serde_json::Value]| {
                let typed = crate::workspace::without_open_with(&crate::workspace::without_places(saved));
                // An item that passes its check stays, a startup command never does (D737).
                crate::workspace::display::without_display(&crate::workspace::clean_imported_items(&typed))
            };
            // An import makes each desk's workspaces its own.
            desk.workspaces_from = None;
            desk.workspaces = crate::workspace::unpaired(&clean(&desk.workspaces));
            // They name this PC's screens by serial number, as a workspace's display settings do.
            desk.display_presets.clear();
            // The last session never saves them, so one in a file is dropped too.
            if let Some(session) = desk.last_session.take() {
                desk.last_session = crate::workspace::without_items(&clean(&[session])).pop();
            }
        }
        Ok(c)
    }

    /// Write `config.json`, unless saves are held (see `load`).
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::path())
    }

    /// The save thread's turn: the daily backup, the save, then `pushed`, which writes the settings
    /// folder. None of it while saves are held, and each turn first tries again to keep a copy of the file
    /// that held them. A save that failed isn't pushed, so the folder never gets what this PC doesn't have.
    pub fn save_turn(&self, pushed: impl FnOnce(&Config)) -> Turn {
        self.save_turn_at(&Self::path(), backup::daily, pushed)
    }

    pub(super) fn save_turn_at(&self, p: &Path, daily: impl FnOnce(), pushed: impl FnOnce(&Config)) -> Turn {
        if !may_save(p) {
            return Turn::Held;
        }
        daily();
        if self.save_to(p).is_err() {
            return Turn::Failed;
        }
        pushed(self);
        Turn::Saved
    }

    pub(super) fn save_to(&self, p: &Path) -> std::io::Result<()> {
        if is_held(p) {
            return Err(std::io::Error::other("saves are held"));
        }
        let result = self.write_to(p);
        note_write(p, &result);
        result
    }

    fn write_to(&self, p: &Path) -> std::io::Result<()> {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        tries(|| write_atomic(p, &text))
    }
}
