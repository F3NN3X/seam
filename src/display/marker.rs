//! What Seam leaves on this PC while a change that can blank a screen waits to be kept, so a Seam
//! that stopped under it puts the screens back when it next starts. It is written before the
//! first risky write and cleared once the change is kept or put back. It lives in the local app
//! data folder, which doesn't roam: it names this PC's screens.
//!
//! Windows never saves a risky change before it is kept, so what it has saved is what the screens
//! go back to. HDR is the exception: Windows saves it as soon as it is set, so each changed
//! screen's HDR from before is kept here.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A change waits to be kept: that it is here says so.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    /// The PC it was written on.
    pub computer: String,
    /// Unix seconds when it was written.
    pub at: u64,
    /// Starts that tried to put the screens back and didn't.
    pub tries: u8,
    /// Each screen whose HDR the change sets, by id, and whether HDR was on before it.
    pub hdr: Vec<(String, bool)>,
}

/// Starts that try to put the screens back before Seam gives up.
pub const TRIES: u8 = 3;

/// A marker older than this is still acted on, and its age logged: Seam may not have been started
/// again for a while.
pub const OLD: Duration = Duration::from_secs(24 * 60 * 60);

/// This PC's name.
pub fn computer() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// Unix seconds now.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Marker {
    /// A marker for a change about to be made on this PC.
    pub fn new(hdr: Vec<(String, bool)>) -> Marker {
        Marker { computer: computer(), at: now(), tries: 0, hdr }
    }
}

/// Where the marker lives: `%LOCALAPPDATA%\Seam`.
pub fn path() -> PathBuf {
    beside("display-pending.json")
}

/// A file of the same kind as the marker, in its folder: local to this PC, which doesn't roam.
pub fn beside(name: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Seam").join(name)
}

/// Write the marker, whole or not at all.
pub fn write(path: &Path, marker: &Marker) -> std::io::Result<()> {
    write_text(path, &serde_json::to_string(marker).map_err(std::io::Error::other)?)
}

/// Write a file, whole or not at all: to a temporary file beside it, then renamed over it.
pub fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// The marker on disk, if there is one. One that can't be read still says a change was waiting.
pub fn read(path: &Path) -> Option<Marker> {
    std::fs::read(path).ok().map(|bytes| serde_json::from_slice(&bytes).unwrap_or_default())
}

/// Nothing waits any more.
pub fn clear(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// What a start does with the marker it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtStart {
    Nothing,
    /// It isn't this PC's to act on, or Seam has tried often enough: deleted, with why.
    Drop(&'static str),
    /// The screens go back. `old` when it was written longer ago than `OLD`.
    PutBack {
        marker: Marker,
        old: bool,
    },
}

/// The start's decision, on the PC `here` at unix second `now`. One with no PC named (a damaged
/// one) is taken as this PC's.
pub fn at_start(found: Option<Marker>, here: &str, now: u64) -> AtStart {
    let Some(marker) = found else { return AtStart::Nothing };
    if !marker.computer.is_empty() && !marker.computer.eq_ignore_ascii_case(here) {
        return AtStart::Drop("it is from another PC");
    }
    if marker.tries >= TRIES {
        return AtStart::Drop("putting the screens back failed too often");
    }
    let old = now.saturating_sub(marker.at) > OLD.as_secs();
    AtStart::PutBack { marker, old }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(computer: &str, at: u64, tries: u8) -> Marker {
        Marker { computer: computer.into(), at, tries, hdr: vec![("\\\\?\\DISPLAY#A".into(), false)] }
    }

    #[test]
    fn a_start_puts_the_screens_back_only_for_this_pcs_change() {
        let t = 1_900_000_000;
        assert_eq!(at_start(None, "DESK", t), AtStart::Nothing);
        let here = marker("DESK", t - 60, 0);
        assert_eq!(at_start(Some(here.clone()), "desk", t), AtStart::PutBack { marker: here, old: false });
        // Another PC's, through a copied or synced folder: left alone.
        assert_eq!(at_start(Some(marker("LAPTOP", t, 0)), "DESK", t), AtStart::Drop("it is from another PC"));
        // Damaged, it still says something waited.
        let damaged = Marker::default();
        assert_eq!(at_start(Some(damaged.clone()), "DESK", t), AtStart::PutBack { marker: damaged, old: true });
    }

    #[test]
    fn an_old_marker_is_still_acted_on_and_a_failing_one_gives_up() {
        let t = 1_900_000_000;
        let old = marker("DESK", t - OLD.as_secs() - 1, 0);
        assert_eq!(at_start(Some(old.clone()), "DESK", t), AtStart::PutBack { marker: old, old: true });
        let tried = marker("DESK", t, TRIES - 1);
        assert!(matches!(at_start(Some(tried), "DESK", t), AtStart::PutBack { .. }));
        let given_up = at_start(Some(marker("DESK", t, TRIES)), "DESK", t);
        assert_eq!(given_up, AtStart::Drop("putting the screens back failed too often"));
    }

    #[test]
    fn the_marker_is_written_read_and_cleared() {
        let dir = std::env::temp_dir().join(format!("seam-test-{}-marker", std::process::id()));
        let path = dir.join("Seam").join("display-pending.json");
        assert_eq!(read(&path), None);
        // Its folder is made when it is first written.
        let marker = Marker { tries: 1, ..marker("DESK", 5, 0) };
        write(&path, &marker).unwrap();
        assert_eq!(read(&path), Some(marker));
        // Written again, the last one is what is there.
        write(&path, &Marker::default()).unwrap();
        assert_eq!(read(&path), Some(Marker::default()));
        // One that can't be read still counts.
        std::fs::write(&path, b"{\"hdr\": [[").unwrap();
        assert_eq!(read(&path), Some(Marker::default()));
        clear(&path);
        assert_eq!(read(&path), None);
        // Clearing what isn't there is fine.
        clear(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
