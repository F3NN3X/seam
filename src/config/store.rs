//! Where the file lives, and reading, importing and saving it.

use super::*;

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
    pub fn load() -> (Config, Vec<String>) {
        Self::load_noted(&Self::path())
    }

    #[cfg(test)]
    pub(super) fn load_from(p: &Path) -> Config {
        Self::load_noted(p).0
    }

    pub(super) fn load_noted(p: &Path) -> (Config, Vec<String>) {
        let Ok(bytes) = std::fs::read(p) else { return (Config::default(), Vec::new()) };
        let backups = p.with_file_name(backup::DIR);
        let parsed = match lenient::parse(&bytes) {
            Ok(parsed) => parsed,
            Err(e) => {
                // Set it aside: the next save would otherwise destroy the layouts in it.
                let text = serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned());
                backup::keep_unreadable(&backups, &text);
                let _ = std::fs::rename(p, p.with_extension("json.corrupt"));
                let note = format!("config.json isn't a config, so it was set aside as config.json.corrupt: {e}");
                return (Config::default(), vec![note]);
            }
        };
        let mut notes = Self::notes(&parsed);
        // What this Seam can't read goes at the next save, so the file as it was is kept first.
        if parsed.partly || parsed.config.version > CURRENT_VERSION {
            backup::keep_unreadable(&backups, &parsed.value);
        }
        if parsed.config.version < CURRENT_VERSION {
            keep_v1_copy(p, &bytes);
            backup::keep_schema(&backups, &parsed.value);
            notes.push(format!("config.json is moved forward from version {}", parsed.config.version));
        }
        (Self::settled(parsed.config), notes)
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

    pub fn save(&self) {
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
