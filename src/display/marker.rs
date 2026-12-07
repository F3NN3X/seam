//! What Seam leaves beside its config while a change that can blank a screen waits to be kept, so
//! a Seam that stopped under it puts the screens back when it next starts. It is written before
//! the first risky write and cleared once the change is kept or put back.
//!
//! Windows never saves a risky change before it is kept, so what it has saved is what the screens
//! go back to. HDR is the exception: Windows saves it as soon as it is set, so each changed
//! screen's HDR from before is kept here.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A change waits to be kept: that it is here says so.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    /// Each screen whose HDR the change sets, by id, and whether HDR was on before it.
    pub hdr: Vec<(String, bool)>,
}

/// Where the marker lives: beside the config.
pub fn beside(config: &Path) -> PathBuf {
    config.with_file_name("display-pending.json")
}

/// Write the marker, whole or not at all.
pub fn write(path: &Path, marker: &Marker) -> std::io::Result<()> {
    let text = serde_json::to_string(marker).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// The marker on disk, if there is one.
pub fn read(path: &Path) -> Option<Marker> {
    at_start(std::fs::read(path).ok().as_deref())
}

/// Nothing waits any more.
pub fn clear(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// What a start does with what it found: no marker, nothing; a marker, the screens go back. One
/// that can't be read still says a change was waiting, so the screens go back without HDR.
pub fn at_start(found: Option<&[u8]>) -> Option<Marker> {
    found.map(|bytes| serde_json::from_slice(bytes).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_puts_the_screens_back_only_when_a_change_was_waiting() {
        assert_eq!(at_start(None), None);
        let marker = Marker { hdr: vec![("\\\\?\\DISPLAY#A".into(), false)] };
        let bytes = serde_json::to_vec(&marker).unwrap();
        assert_eq!(at_start(Some(&bytes)), Some(marker));
        // Damaged, it still says something waited.
        assert_eq!(at_start(Some(b"{\"hdr\": [[")), Some(Marker::default()));
        assert_eq!(at_start(Some(b"")), Some(Marker::default()));
    }

    #[test]
    fn the_marker_is_written_read_and_cleared() {
        let dir = std::env::temp_dir().join(format!("seam-test-{}-marker", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = beside(&dir.join("config.json"));
        assert_eq!(path, dir.join("display-pending.json"));
        assert_eq!(read(&path), None);
        let marker = Marker { hdr: vec![("a".into(), true), ("b".into(), false)] };
        write(&path, &marker).unwrap();
        assert_eq!(read(&path), Some(marker));
        // Written again, the last one is what is there.
        write(&path, &Marker::default()).unwrap();
        assert_eq!(read(&path), Some(Marker::default()));
        clear(&path);
        assert_eq!(read(&path), None);
        // Clearing what isn't there is fine.
        clear(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
