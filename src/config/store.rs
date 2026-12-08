//! Where the file lives, and reading, importing and saving it.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when the start-up load couldn't keep any copy of a file that didn't load whole: a save would
/// lose what this Seam can't read, so none happens this session.
static SAVES_HELD: AtomicBool = AtomicBool::new(false);

/// What the tray's start-up load came to.
pub(super) struct Loaded {
    pub config: Config,
    /// What to log about it.
    pub notes: Vec<String>,
    /// No copy of a file that didn't load whole could be kept, so nothing may be saved.
    pub hold_saves: bool,
}

impl Loaded {
    fn clean(config: Config) -> Loaded {
        Loaded { config, notes: Vec::new(), hold_saves: false }
    }
}

/// `config.json.<what>`, then `config.json.<what>.2` and on, for a copy that never replaces another.
fn numbered<'a>(p: &'a Path, what: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
    let first = p.with_extension(format!("json.{what}"));
    std::iter::once(first).chain((2..100).map(move |n| p.with_extension(format!("json.{what}.{n}"))))
}

/// A copy of the file beside it, under a name nothing has, for when the backups folder can't be written.
fn keep_beside(p: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    for name in numbered(p, "unreadable") {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&name) {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, bytes)?;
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
    /// When no copy of such a file could be kept, nothing is saved for the rest of the session.
    pub fn load() -> (Config, Vec<String>) {
        let loaded = Self::load_noted(&Self::path());
        if loaded.hold_saves {
            SAVES_HELD.store(true, Ordering::Relaxed);
        }
        (loaded.config, loaded.notes)
    }

    #[cfg(test)]
    pub(super) fn load_from(p: &Path) -> Config {
        Self::load_noted(p).config
    }

    pub(super) fn load_noted(p: &Path) -> Loaded {
        let Ok(bytes) = std::fs::read(p) else { return Loaded::clean(Config::default()) };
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
                    loaded.notes.push(format!(
                        "no copy of config.json kept ({e}), so nothing is saved until Seam starts again"
                    ));
                    loaded.hold_saves = true;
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
        let free = numbered(p, "corrupt").find(|name| std::fs::symlink_metadata(name).is_err());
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
            loaded.notes.push("no copy of config.json kept, so nothing is saved until Seam starts again".to_string());
            loaded.hold_saves = true;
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
            desk.workspaces = clean(&desk.workspaces);
            // The last session never saves them, so one in a file is dropped too.
            if let Some(session) = desk.last_session.take() {
                desk.last_session = crate::workspace::without_items(&clean(&[session])).pop();
            }
        }
        Ok(c)
    }

    /// Write `config.json`, unless the start-up load holds saves (see `load`).
    pub fn save(&self) {
        if SAVES_HELD.load(Ordering::Relaxed) {
            return;
        }
        self.save_to(&Self::path());
    }

    pub(super) fn save_to(&self, p: &Path) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = write_atomic(p, &s);
        }
    }
}
