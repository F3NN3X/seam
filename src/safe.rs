//! Safe mode: after Seam stopped twice in a row without a clean quit, each time soon after it
//! started, the next start doesn't change the screens by itself. What was changing them may be
//! what stopped it.
//!
//! A file of the last starts, beside the display marker, says how each ended. A start is written
//! as not clean; an orderly exit marks it clean, and a run that has lasted `STABLE` is marked once
//! so, with nothing written on a timer after that. The next start decides from the file alone.
//!
//! Safe mode ends when the user leaves it, or at the next start after a run that lasted `STABLE`
//! or ended cleanly. It doesn't end by itself while the run goes on: a run that has lasted a
//! minute may still be on its way to the same stop.

use crate::display::marker;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// A run that lasted this long is a stable one: stopping after it says nothing of the start.
pub const STABLE: Duration = Duration::from_secs(60);

/// Starts kept. Two are what the decision looks at.
const KEEP: usize = 5;
/// Unclean, short runs in a row that make the next start safe.
const IN_A_ROW: usize = 2;

/// One start of Seam.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    /// Unix seconds.
    pub start: u64,
    /// It ended through an orderly exit: quit, sign-out, an update or a restart.
    pub clean: bool,
    /// It lasted `STABLE`.
    pub stable: bool,
}

/// Whether the start after `runs` is in safe mode: the last two stopped without a clean quit, and
/// neither lasted `STABLE`. A clean run, a long one, or fewer than two, is not.
pub fn after(runs: &[Run]) -> bool {
    runs.len() >= IN_A_ROW && runs[runs.len() - IN_A_ROW..].iter().all(|r| !r.clean && !r.stable)
}

/// `runs` with a start at `now`, as one that hasn't ended.
pub fn started(mut runs: Vec<Run>, now: u64) -> Vec<Run> {
    runs.push(Run { start: now, clean: false, stable: false });
    let extra = runs.len().saturating_sub(KEEP);
    runs.drain(..extra);
    runs
}

/// What an automatic write is, for the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auto {
    /// A desk's default workspace puts its display settings on the screens that connected.
    OnConnect,
    /// Brightness by time of day and light and dark mode by schedule, after a start or a resume, and each of
    /// their steps.
    Schedule,
    /// A start puts back the screens a stopped Seam left changed.
    PutBack,
    /// A workspace switch's display settings; `from_panel` when the Seam window asked.
    Switch { from_panel: bool },
}

/// Whether safe mode stops this write. What the user does by hand on Screens, Reset screens and
/// the Seam window's own switch aren't automatic.
pub fn stops(safe: bool, what: Auto) -> bool {
    safe && !matches!(what, Auto::Switch { from_panel: true })
}

static SAFE: AtomicBool = AtomicBool::new(false);
/// One at a time: the tray thread and the exit write the same file.
static FILE: Mutex<()> = Mutex::new(());

/// The file of runs, beside the marker.
pub fn path() -> PathBuf {
    marker::beside("runs.json")
}

/// The runs on disk, oldest first. A file that can't be read is logged and read as none, which is
/// not safe mode.
pub fn read(path: &Path) -> Vec<Run> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            crate::log::info!("safe mode: the list of starts can't be read: {e}");
            return Vec::new();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        crate::log::info!("safe mode: the list of starts can't be read: {e}");
        Vec::new()
    })
}

/// Whether the file was written.
fn write(path: &Path, runs: &[Run]) -> bool {
    let done = serde_json::to_string(runs).map_err(std::io::Error::other).and_then(|t| marker::write_text(path, &t));
    if let Err(why) = &done {
        crate::log::info!("safe mode: couldn't note the start: {why}");
    }
    done.is_ok()
}

/// What `begin` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Began {
    /// This start is in safe mode.
    pub safe: bool,
    /// This start was written to the file. If not, nothing marks a run later: the last one in the
    /// file is an earlier start's.
    pub written: bool,
}

/// The start of this run, once it is written: 0 until then.
static OURS: AtomicU64 = AtomicU64::new(0);

/// Note this start, and say whether it is in safe mode. Once, before anything changes a screen.
pub fn begin() -> Began {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let path = path();
    let before = read(&path);
    let safe = after(&before);
    let now = marker::now();
    let written = write(&path, &started(before, now));
    OURS.store(if written { now } else { 0 }, Ordering::SeqCst);
    SAFE.store(safe, Ordering::SeqCst);
    Began { safe, written }
}

/// Safe mode is on.
pub fn is_on() -> bool {
    SAFE.load(Ordering::SeqCst)
}

/// Whether safe mode stops this write now.
pub fn stopped(what: Auto) -> bool {
    stops(is_on(), what)
}

/// Safe mode ends. Whether it was on.
pub fn leave() -> bool {
    SAFE.swap(false, Ordering::SeqCst)
}

/// The last run changed by `change`, when it is this run's: it began at `ours`, which is 0 when
/// `begin` couldn't write it. Never an older run. `false` when nothing was changed.
fn marked(runs: &mut [Run], ours: u64, change: impl FnOnce(&mut Run)) -> bool {
    match runs.last_mut() {
        Some(run) if ours != 0 && run.start == ours => {
            change(run);
            true
        }
        _ => false,
    }
}

/// Change the run this start began.
fn mark(change: impl FnOnce(&mut Run)) {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let path = path();
    let mut runs = read(&path);
    if marked(&mut runs, OURS.load(Ordering::SeqCst), change) {
        write(&path, &runs);
    }
}

/// Whether leaving safe mode puts back the screens a stopped Seam left changed. Not while a change
/// waits to be kept or a write is running: the marker that change wrote has taken the place of the
/// stranded one (`displays::mark` overwrites it), so putting back from it now would undo the change
/// the user is looking at. Once that change is kept the stranded marker is gone with it.
pub fn put_back_on_leave(change_waits: bool, writing: bool) -> bool {
    !change_waits && !writing
}

/// This run has lasted `STABLE`.
pub fn stable() {
    mark(|run| run.stable = true);
}

/// This run is ending in an orderly way.
pub fn clean() {
    mark(|run| run.clean = true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(clean: bool, stable: bool) -> Run {
        Run { start: 1, clean, stable }
    }

    const SHORT: fn() -> Run = || run(false, false);

    #[test]
    fn two_short_runs_that_stopped_in_a_row_make_the_next_start_safe() {
        assert!(after(&[SHORT(), SHORT()]));
        // Older ones don't matter, only the last two.
        assert!(after(&[run(true, false), SHORT(), SHORT()]));
        assert!(after(&[SHORT(), SHORT(), SHORT()]));
    }

    #[test]
    fn one_short_run_or_none_is_not_enough() {
        assert!(!after(&[]));
        assert!(!after(&[SHORT()]));
        assert!(!after(&[run(true, false), SHORT()]));
    }

    #[test]
    fn a_run_that_lasted_a_minute_between_them_breaks_the_row() {
        assert!(!after(&[SHORT(), run(false, true), SHORT()]));
        assert!(!after(&[SHORT(), SHORT(), run(false, true)]));
        // And it stays broken until two more stop soon.
        assert!(!after(&[SHORT(), SHORT(), run(false, true), SHORT()]));
        assert!(after(&[SHORT(), SHORT(), run(false, true), SHORT(), SHORT()]));
    }

    #[test]
    fn clean_runs_are_never_a_crash() {
        assert!(!after(&[run(true, false), run(true, false)]));
        assert!(!after(&[SHORT(), run(true, false)]));
        assert!(!after(&[run(true, false), SHORT()]));
        assert!(!after(&[run(true, true), run(true, true)]));
    }

    #[test]
    fn the_start_is_noted_as_not_clean_and_only_the_last_few_are_kept() {
        let mut runs = Vec::new();
        for now in 1..=8 {
            runs = started(runs, now);
        }
        assert_eq!(runs.len(), KEEP);
        assert_eq!(runs.first().map(|r| r.start), Some(4));
        assert_eq!(runs.last(), Some(&Run { start: 8, clean: false, stable: false }));
    }

    #[test]
    fn a_file_that_cant_be_read_is_not_safe_mode() {
        let dir = std::env::temp_dir().join(format!("seam-test-{}-runs", std::process::id()));
        let path = dir.join("runs.json");
        assert!(!after(&read(&path)));
        marker::write_text(&path, &serde_json::to_string(&[SHORT(), SHORT()]).unwrap()).unwrap();
        assert!(after(&read(&path)));
        for damaged in [&b"{\"runs\": [["[..], b"", b"\xff\xfe"] {
            std::fs::write(&path, damaged).unwrap();
            assert!(read(&path).is_empty());
            assert!(!after(&read(&path)));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_mode_stops_what_seam_does_by_itself_and_nothing_a_hand_does() {
        let automatic = [Auto::OnConnect, Auto::Schedule, Auto::PutBack, Auto::Switch { from_panel: false }];
        for what in automatic {
            assert!(stops(true, what), "{what:?}");
            assert!(!stops(false, what), "{what:?}");
        }
        // A switch the Seam window asked for is the user's own.
        assert!(!stops(true, Auto::Switch { from_panel: true }));
        assert!(!stops(false, Auto::Switch { from_panel: true }));
    }

    #[test]
    fn a_run_is_marked_only_when_it_is_ours_and_was_written() {
        let mut runs =
            vec![Run { start: 10, clean: false, stable: false }, Run { start: 20, clean: false, stable: false }];
        // `begin` couldn't write: the last run in the file is an older start's, and is left alone.
        assert!(!marked(&mut runs, 0, |r| r.clean = true));
        assert!(!runs.last().unwrap().clean);
        // The file has a start that isn't this run's.
        assert!(!marked(&mut runs, 30, |r| r.clean = true));
        assert!(!runs.last().unwrap().clean);
        assert!(!marked(&mut [], 20, |r| r.clean = true));
        // Ours: the last one, and never the one before it.
        assert!(marked(&mut runs, 20, |r| r.stable = true));
        assert_eq!(runs.iter().map(|r| r.stable).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn leaving_puts_the_screens_back_only_when_nothing_is_waiting_or_writing() {
        assert!(put_back_on_leave(false, false));
        assert!(!put_back_on_leave(true, false));
        assert!(!put_back_on_leave(false, true));
        assert!(!put_back_on_leave(true, true));
    }
}
