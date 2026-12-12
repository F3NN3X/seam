//! Opt-in debug log (`--log` or `SEAM_LOG=1`), appended to %APPDATA%\Seam\seam.log.
//! The file is capped: past 5 MiB it moves to `seam.log.1`, replacing the old one.
//! `SEAM_LOG=2` or `--log-trace` also logs per-event lines, such as every held move.
//!
//! Lines go to a writer thread, so file I/O never runs inside the mouse hook.
//! With logging off, `info!` is one atomic load: no formatting, no allocation.
//! Only the tray calls `apply`, so the panel's calls into the lib write nothing.

use crate::config::Config;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};

enum Msg {
    Line(String),
    Flush(Sender<()>),
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static TRACE: AtomicBool = AtomicBool::new(false);

/// The file's size cap; one old file is kept beside it.
const MAX_BYTES: u64 = 5 * 1024 * 1024;

fn requested<A: AsRef<OsStr>>(mut args: impl Iterator<Item = A>, env: Option<&OsStr>) -> bool {
    env.is_some_and(|v| v == "1" || v == "2") || args.any(|a| a.as_ref() == "--log" || a.as_ref() == "--log-trace")
}

fn trace_requested<A: AsRef<OsStr>>(mut args: impl Iterator<Item = A>, env: Option<&OsStr>) -> bool {
    env.is_some_and(|v| v == "2") || args.any(|a| a.as_ref() == "--log-trace")
}

/// Whether writing `next` more bytes to a file holding `written` crosses the cap.
/// An empty file never rotates, so one oversized line can't loop.
fn should_rotate(written: u64, next: usize) -> bool {
    written > 0 && written + next as u64 > MAX_BYTES
}

/// Move `path` to `<path>.1`, replacing the old one. False if the rename failed.
fn rotate(path: &Path) -> bool {
    let mut old = path.as_os_str().to_owned();
    old.push(".1");
    fs::rename(path, old).is_ok()
}

fn open(path: &Path) -> Option<fs::File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Turn logging on or off now. `--log` and `SEAM_LOG=1` keep it on whatever
/// the setting says. Stays off, silently, if the file can't be opened.
pub fn apply(setting: bool) {
    let on = setting || requested(std::env::args_os(), std::env::var_os("SEAM_LOG").as_deref());
    if on && TX.get().is_none() {
        start_writer();
    }
    ON.store(on && TX.get().is_some(), Ordering::Relaxed);
    let trace = trace_requested(std::env::args_os(), std::env::var_os("SEAM_LOG").as_deref());
    TRACE.store(trace && ON.load(Ordering::Relaxed), Ordering::Relaxed);
}

fn start_writer() {
    let path = Config::path().with_file_name("seam.log");
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let Some(mut file) = open(&path) else { return };
    let mut written = file.metadata().map_or(0, |m| m.len());
    // A file left over from before the cap existed rotates on the first launch.
    if should_rotate(written, 0) {
        drop(file);
        if rotate(&path) {
            written = 0;
        }
        let Some(f) = open(&path) else { return };
        file = f;
    }
    let (tx, rx) = channel();
    let writer = std::thread::Builder::new().name("seam-log".into()).spawn(move || {
        let mut file = Some(file);
        // Bytes written before a rename that failed: the next try is a whole cap later.
        let mut kept = 0;
        for msg in rx {
            match msg {
                Msg::Line(s) => {
                    if should_rotate(written - kept, s.len()) {
                        // Windows won't rename an open file. If the rename fails, keep appending.
                        file = None;
                        (written, kept) = if rotate(&path) { (0, 0) } else { (written, written) };
                    }
                    // A file that didn't open is tried again with the next line.
                    if file.is_none() {
                        file = open(&path);
                    }
                    if let Some(f) = file.as_mut()
                        && f.write_all(s.as_bytes()).is_ok()
                    {
                        written += s.len() as u64;
                    }
                }
                Msg::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
    });
    if writer.is_ok() {
        let _ = TX.set(tx);
    }
}

#[inline]
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Per-event lines (every held move) log only when this is on.
#[inline]
pub fn trace_enabled() -> bool {
    TRACE.load(Ordering::Relaxed)
}

pub fn write(args: fmt::Arguments) {
    let Some(tx) = TX.get() else { return };
    let _ = tx.send(Msg::Line(format!("{} {args}\n", stamp())));
}

#[cfg(windows)]
fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

#[cfg(not(windows))]
fn stamp() -> String {
    String::new()
}

/// Wait for queued lines to reach the file. The writer dies with the process.
pub fn flush() {
    let Some(tx) = TX.get() else { return };
    let (done, wait) = channel();
    if tx.send(Msg::Flush(done)).is_ok() {
        let _ = wait.recv();
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        if $crate::log::enabled() {
            $crate::log::write(format_args!($($arg)*));
        }
    };
}
pub use crate::log_info as info;

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(args: &[&str], env: Option<&str>) -> bool {
        requested(args.iter(), env.map(OsStr::new))
    }

    #[test]
    fn off_unless_asked() {
        assert!(!asked(&["seam.exe"], None));
        assert!(!asked(&["seam.exe", "--line-up"], Some("0")));
    }

    #[test]
    fn trace_needs_level_two_or_its_flag() {
        let t = |args: &[&str], env: Option<&str>| trace_requested(args.iter(), env.map(OsStr::new));
        assert!(!t(&["seam.exe", "--log"], Some("1")));
        assert!(t(&["seam.exe"], Some("2")));
        assert!(t(&["seam.exe", "--log-trace"], None));
        assert!(asked(&["seam.exe", "--log-trace"], None));
        assert!(asked(&["seam.exe"], Some("2")));
    }

    #[test]
    fn rotates_only_past_the_cap() {
        assert!(!should_rotate(0, 10));
        assert!(!should_rotate(0, MAX_BYTES as usize + 1));
        assert!(!should_rotate(MAX_BYTES - 10, 10));
        assert!(should_rotate(MAX_BYTES - 10, 11));
        assert!(should_rotate(38 << 20, 0));
    }

    #[test]
    fn rotate_replaces_the_old_file() {
        let dir = std::env::temp_dir().join(format!("seam-log-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seam.log");
        fs::write(&path, "new").unwrap();
        fs::write(dir.join("seam.log.1"), "old").unwrap();
        assert!(rotate(&path));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(dir.join("seam.log.1")).unwrap(), "new");
        assert!(!rotate(&path));
        // Another process's handle (the settings window logs here too) doesn't stop the rename.
        let other = open(&path).unwrap();
        assert!(rotate(&path));
        drop(other);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flag_or_env_turns_it_on() {
        assert!(asked(&["seam.exe", "--log"], None));
        assert!(asked(&["seam.exe"], Some("1")));
    }
}
