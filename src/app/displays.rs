//! `display.set` and its revert timer. A change that can blank a screen waits to be kept for
//! 15 s and goes back on its own. The tray owns the timer, so a settings window that closed or
//! crashed doesn't leave a black screen.
//!
//! Windows can take a second or more to change a screen, and the tray thread runs the mouse hook,
//! so every write is on a worker, as `arrangement.align` is. The command is answered when the
//! write is done.

use super::*;
use seam::display::{self, Change, DisplayState, PendingView, REVERT_AFTER, Snapshot};

/// What the tray keeps of the changes it made to the screens.
#[derive(Default)]
pub(super) struct Changes {
    /// A risky change that is applied and not yet kept.
    pending: Option<Pending>,
    /// The screens before the last change that doesn't wait to be kept, for `display.undo`.
    undo: Option<Snapshot>,
    /// A worker is writing.
    busy: bool,
}

struct Pending {
    before: Snapshot,
    until: Instant,
}

/// What a worker is doing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Apply { risky: bool },
    Revert,
    TimedOut,
    Undo,
}

/// A write running on a worker.
struct Writing {
    reply: Option<Sender<Reply>>,
    what: What,
    /// The screens before an `Apply`; nothing for a restore.
    result: Option<Result<Option<Snapshot>, String>>,
}

/// Hands a finished write from its worker to the main thread.
static WRITING: Mutex<Option<Writing>> = Mutex::new(None);

fn slot() -> std::sync::MutexGuard<'static, Option<Writing>> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// `display.state`.
pub(super) fn state(app: &App) -> DisplayState {
    let pending = app.changes.pending.as_ref().map(|p| PendingView {
        seconds_left: display::seconds_left(p.until.saturating_duration_since(Instant::now())),
    });
    DisplayState { screens: display::screens(&app.mons, &app.inactive), pending, can_undo: app.changes.undo.is_some() }
}

/// Run `work` off the tray thread. `None` when it started, else the refusal.
fn start(
    app: &mut App,
    what: What,
    reply: Option<Sender<Reply>>,
    work: impl FnOnce() -> Result<Option<Snapshot>, String> + Send + 'static,
) -> Option<Reply> {
    if app.changes.busy {
        return Some(busy("Another change to the screens is still being made"));
    }
    app.changes.busy = true;
    *slot() = Some(Writing { reply, what, result: None });
    let hwnd = app.hwnd.0 as isize;
    let spawned = std::thread::Builder::new().name("seam-display".into()).spawn(move || {
        let result = work();
        if let Some(job) = slot().as_mut() {
            job.result = Some(result);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_DISPLAYED, WPARAM(0), LPARAM(0));
        }
    });
    if spawned.is_err() {
        slot().take();
        app.changes.busy = false;
        return Some(busy("Couldn't start the change to the screens"));
    }
    None
}

/// `display.set`. `None` when a worker took it and will answer.
pub(super) fn set(app: &mut App, id: String, change: Change, reply: Sender<Reply>) -> Option<Reply> {
    if change.risky() && app.changes.pending.is_some() {
        return Some(refused("Keep or undo the last change first"));
    }
    log::info!("display: set {id}: {change:?}");
    start(app, What::Apply { risky: change.risky() }, Some(reply), move || display::apply(&id, change).map(Some))
}

/// A worker finished a write.
pub(super) fn written(app: &mut App) {
    let Some(job) = slot().take() else { return };
    app.changes.busy = false;
    let reply = match (job.what, job.result) {
        (What::Apply { risky }, Some(Ok(Some(before)))) => {
            if risky {
                // What the undo would put back is from before this change, so it is stale.
                app.changes.undo = None;
                app.changes.pending = Some(Pending { before, until: Instant::now() + REVERT_AFTER });
                unsafe { SetTimer(Some(app.hwnd), TIMER_DISPLAY, REVERT_AFTER.as_millis() as u32, None) };
            } else {
                app.changes.undo = Some(before);
            }
            Ok(json!({ "ok": true }))
        }
        (What::Undo, Some(Ok(_))) => {
            app.changes.undo = None;
            Ok(json!({ "ok": true }))
        }
        (_, Some(Ok(_))) => Ok(json!({ "ok": true })),
        (_, Some(Err(why))) => {
            log::info!("display: change failed: {why}");
            refused(why)
        }
        (_, _) => refused("The change to the screens stopped"),
    };
    if let Some(sender) = job.reply {
        let _ = sender.send(reply);
    }
    send_state_event(app);
}

/// Put the screens back from `before`, for `what`.
fn put_back(app: &mut App, before: Snapshot, what: What, reply: Option<Sender<Reply>>) -> Option<Reply> {
    start(app, what, reply, move || display::restore(&before).map(|()| None))
}

/// `display.keep`: the change that waited stays.
pub(super) fn keep(app: &mut App) -> Reply {
    if app.changes.pending.take().is_none() {
        return refused("There is no change to keep");
    }
    log::info!("display: kept");
    unsafe {
        let _ = KillTimer(Some(app.hwnd), TIMER_DISPLAY);
    }
    send_state_event(app);
    Ok(json!({ "ok": true }))
}

/// `display.revert`. `None` when a worker took it and will answer.
pub(super) fn revert(app: &mut App, reply: Sender<Reply>) -> Option<Reply> {
    if app.changes.busy {
        return Some(busy("Another change to the screens is still being made"));
    }
    let Some(pending) = app.changes.pending.take() else {
        return Some(refused("There is no change to undo"));
    };
    unsafe {
        let _ = KillTimer(Some(app.hwnd), TIMER_DISPLAY);
    }
    log::info!("display: reverted");
    put_back(app, pending.before, What::Revert, Some(reply))
}

/// `display.undo`: the last change that didn't wait to be kept goes back.
pub(super) fn undo(app: &mut App, reply: Sender<Reply>) -> Option<Reply> {
    if app.changes.pending.is_some() {
        return Some(refused("Keep or undo the last change first"));
    }
    let Some(before) = app.changes.undo.clone() else {
        return Some(refused("There is no change to undo"));
    };
    log::info!("display: undone");
    put_back(app, before, What::Undo, Some(reply))
}

/// The 15 s are up: put the screens back. `false` while a write is running, so it is tried again.
pub(super) fn timed_out(app: &mut App) -> bool {
    if app.changes.busy {
        return false;
    }
    let Some(pending) = app.changes.pending.take() else { return true };
    log::info!("display: not kept, putting the screens back");
    if put_back(app, pending.before, What::TimedOut, None).is_some() {
        log::info!("display: the screens were not put back");
    }
    send_state_event(app);
    true
}
