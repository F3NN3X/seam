//! `display.set` and its revert timer. A change that can blank a screen waits to be kept for
//! 15 s and goes back on its own. The tray owns the timer, so a settings window that closed or
//! crashed doesn't leave a black screen.
//!
//! Windows can take a second or more to change a screen, and the tray thread runs the mouse hook,
//! so every write and read is on a worker, as `arrangement.align` is, and the command is answered
//! when the worker is done. What the revert needs is kept here and not in `App`, so it still
//! runs while `App` is borrowed, as it is while the tray menu is open.

use super::*;
use seam::display::{self, Applied, Change, DisplayState, PendingView, REVERT_AFTER, Snapshot};
use std::sync::atomic::{AtomicBool, Ordering};

/// A risky change that is applied and not yet kept.
struct Pending {
    before: Snapshot,
    until: Instant,
    /// The screen and the change, to save it the way it was made once it is kept.
    id: String,
    change: Change,
    /// Times putting the screens back has failed.
    failed: u8,
}

/// What a worker is doing.
enum What {
    Apply { id: String, change: Change },
    Keep,
    Revert,
    TimedOut,
    Undo,
}

/// A write running on a worker.
struct Writing {
    reply: Option<Sender<Reply>>,
    what: What,
    /// `None` until the worker is done, and after it if it stopped without an answer.
    result: Option<Result<Option<Applied>, String>>,
}

struct Shared {
    pending: Option<Pending>,
    /// What puts back the last change that didn't wait to be kept: the screen and the change.
    undo: Option<(String, Change)>,
    /// A worker is writing.
    busy: bool,
    writing: Option<Writing>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { pending: None, undo: None, busy: false, writing: None });

/// How long before the next try at putting the screens back, when it failed.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Failed tries at putting the screens back before Seam stops trying.
const REVERT_TRIES: u8 = 3;
/// How long a quit waits for the screens to be put back.
pub(super) const QUIT_WAITS: Duration = Duration::from_secs(4);
/// What a sign-out leaves: Windows gives apps a few seconds to end it.
pub(super) const SIGN_OUT_WAITS: Duration = Duration::from_secs(2);

/// Seam is quitting and has begun to put the screens back, so nothing else may change them.
static QUITTING: AtomicBool = AtomicBool::new(false);

fn quitting() -> Option<Reply> {
    QUITTING.load(Ordering::SeqCst).then(|| refused("Seam is quitting"))
}

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

fn arm(hwnd: HWND, after: Duration) {
    unsafe { SetTimer(Some(hwnd), TIMER_DISPLAY, after.as_millis().max(1) as u32, None) };
}

fn disarm(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_DISPLAY);
    }
}

/// Posts "done" when the worker ends, however it ends.
struct Done(isize);

impl Drop for Done {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), WM_APP_DISPLAYED, WPARAM(0), LPARAM(0));
        }
    }
}

/// Run `work` off the tray thread. `None` when it started, else the refusal.
fn start(
    hwnd: HWND,
    what: What,
    reply: Option<Sender<Reply>>,
    work: impl FnOnce() -> Result<Option<Applied>, String> + Send + 'static,
) -> Option<Reply> {
    let mut sh = shared();
    if sh.busy {
        return Some(busy("Another change to the screens is still being made"));
    }
    sh.busy = true;
    sh.writing = Some(Writing { reply, what, result: None });
    let owner = hwnd.0 as isize;
    let spawned = std::thread::Builder::new().name("seam-display".into()).spawn(move || {
        let _done = Done(owner);
        let result = work();
        if let Some(job) = shared().writing.as_mut() {
            job.result = Some(result);
        }
    });
    if spawned.is_err() {
        sh.busy = false;
        sh.writing = None;
        return Some(busy("Couldn't start the change to the screens"));
    }
    None
}

/// `display.state`, read on a worker. `None` when it started.
pub(super) fn state(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    let (mons, inactive) = (app.mons.clone(), app.inactive.clone());
    let answer = reply.clone();
    let spawned = std::thread::Builder::new().name("seam-display-state".into()).spawn(move || {
        let screens = display::screens(&mons, &inactive);
        let sh = shared();
        let pending = sh.pending.as_ref().map(|p| PendingView {
            seconds_left: display::seconds_left(p.until.saturating_duration_since(Instant::now())),
        });
        let state = DisplayState { screens, pending, can_undo: sh.undo.is_some() };
        drop(sh);
        let _ = answer.send(Ok(json!(state)));
    });
    spawned.is_err().then(|| busy("Couldn't read the screens"))
}

/// The undo of a change that didn't wait to be kept, from the screens as they were before it.
fn inverse(id: &str, change: Change, before: &Snapshot) -> Option<(String, Change)> {
    match change {
        Change::Scale(_) => before.scale_of(id).map(|pct| (id.to_string(), Change::Scale(pct))),
        Change::Primary => before.main_id().map(|main| (main, Change::Primary)),
        _ => None,
    }
}

/// `display.set`. `None` when a worker took it and will answer.
pub(super) fn set(app: &App, id: String, change: Change, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    // Saving anything now would save the change that waits, which isn't kept yet.
    if shared().pending.is_some() {
        return Some(refused("Keep or undo the last change first"));
    }
    log::info!("display: set {id}: {change:?}");
    let (screen, what) = (id.clone(), What::Apply { id: id.clone(), change });
    start(app.hwnd, what, Some(reply), move || display::apply(&screen, change).map(Some))
}

/// A worker finished.
pub(super) fn written(hwnd: HWND) {
    let mut sh = shared();
    let Some(job) = sh.writing.take() else { return };
    sh.busy = false;
    let mut event = None;
    let reply = match (job.what, job.result) {
        (What::Apply { id, change }, Some(Ok(Some(done)))) => {
            if done.changed && change.risky() {
                // What an undo would put back is from before this change, so it is stale.
                sh.undo = None;
                let until = Instant::now() + REVERT_AFTER;
                sh.pending = Some(Pending { before: done.before, until, id, change, failed: 0 });
                arm(hwnd, REVERT_AFTER);
            } else if done.changed {
                sh.undo = inverse(&id, change, &done.before);
            }
            Ok(json!({ "ok": true }))
        }
        (What::Keep, Some(Ok(_))) => {
            sh.pending = None;
            disarm(hwnd);
            log::info!("display: kept");
            event = Some(json!({ "outcome": "kept" }));
            Ok(json!({ "ok": true }))
        }
        (what @ (What::Revert | What::TimedOut), Some(Ok(_))) => {
            sh.pending = None;
            disarm(hwnd);
            log::info!("display: the screens are back");
            let by = if matches!(what, What::TimedOut) { "timeout" } else { "request" };
            event = Some(json!({ "outcome": "reverted", "by": by }));
            Ok(json!({ "ok": true }))
        }
        (What::Undo, Some(Ok(_))) => {
            sh.undo = None;
            Ok(json!({ "ok": true }))
        }
        (what @ (What::Revert | What::TimedOut), result) => {
            let why = result.and_then(Result::err).unwrap_or_else(|| "The change to the screens stopped".into());
            log::info!("display: the screens were not put back: {why}");
            // The screens are as the change left them: try again soon, a few times.
            let mut last = true;
            if let Some(pending) = sh.pending.as_mut() {
                pending.failed += 1;
                last = pending.failed >= REVERT_TRIES;
                if !last {
                    pending.until = Instant::now() + RETRY_AFTER;
                    arm(hwnd, RETRY_AFTER);
                }
            }
            if last {
                sh.pending = None;
                disarm(hwnd);
            }
            let by = if matches!(what, What::TimedOut) { "timeout" } else { "request" };
            event = Some(json!({ "outcome": "revert_failed", "by": by, "reason": why, "last": last }));
            refused(why)
        }
        (What::Keep, Some(Err(why))) => {
            log::info!("display: couldn't save the change: {why}");
            // The dialog stays to say so, and the clock doesn't run out under it.
            if let Some(pending) = sh.pending.as_mut() {
                pending.until = Instant::now() + RETRY_AFTER;
                arm(hwnd, RETRY_AFTER);
            }
            refused(why)
        }
        (_, Some(Err(why))) => {
            log::info!("display: change failed: {why}");
            refused(why)
        }
        (_, _) => refused("The change to the screens stopped"),
    };
    drop(sh);
    if let Some(sender) = job.reply {
        let _ = sender.send(reply);
    }
    if let Some(event) = event {
        api_server::broadcast_to_panels("display.outcome", &event);
    }
}

/// `display.keep`: save the change that waited. `None` when a worker took it and will answer.
pub(super) fn keep(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    let kept = shared().pending.as_ref().map(|p| (p.id.clone(), p.change.saved_by()));
    let Some((id, how)) = kept else { return Some(refused("There is no change to keep")) };
    start(app.hwnd, What::Keep, Some(reply), move || display::persist(&id, how).map(|()| None))
}

/// Put the screens back from what the change that waits has kept. `None` when a worker took it.
fn put_back(hwnd: HWND, what: What, reply: Option<Sender<Reply>>) -> Option<Reply> {
    let before = shared().pending.as_ref().map(|p| p.before.clone());
    let Some(before) = before else { return Some(refused("There is no change to undo")) };
    // Not saved: the change wasn't either, so what Windows saved is what the screens go back to.
    start(hwnd, what, reply, move || display::restore(&before, false).map(|()| None))
}

/// `display.revert`. `None` when a worker took it and will answer.
pub(super) fn revert(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    log::info!("display: reverting");
    put_back(app.hwnd, What::Revert, Some(reply))
}

/// `display.undo`: the last change that didn't wait to be kept goes back. `None` when a worker
/// took it and will answer.
pub(super) fn undo(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    let sh = shared();
    if sh.pending.is_some() {
        return Some(refused("Keep or undo the last change first"));
    }
    let Some((id, change)) = sh.undo.clone() else {
        return Some(refused("There is no change to undo"));
    };
    drop(sh);
    log::info!("display: undo {id}: {change:?}");
    start(app.hwnd, What::Undo, Some(reply), move || display::apply(&id, change).map(Some))
}

/// The 15 s are up: put the screens back. `false` while a write is running, so it is tried again.
pub(super) fn timed_out(hwnd: HWND) -> bool {
    if shared().busy {
        return false;
    }
    if shared().pending.is_some() {
        log::info!("display: not kept, putting the screens back");
        if put_back(hwnd, What::TimedOut, None).is_some() {
            log::info!("display: couldn't start putting the screens back");
            return false;
        }
    }
    true
}

/// A change is waiting to be kept, so Seam shouldn't be updated or closed under it.
pub(super) fn waiting() -> bool {
    shared().pending.is_some()
}

/// What `display.undo` would put back is for a screen that is gone: forget it.
pub(super) fn forget_stale(mons: &[Mon]) {
    let mut sh = shared();
    if sh.undo.as_ref().is_some_and(|(id, _)| !mons.iter().any(|m| m.id.eq_ignore_ascii_case(id))) {
        sh.undo = None;
    }
}

/// Wait until `done` or `until`, answering messages meanwhile: a display write broadcasts to the
/// top-level windows, the tray's among them, and waits for them to answer.
fn wait_pumping(until: Instant, mut done: impl FnMut() -> bool) {
    while !done() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        unsafe {
            MsgWaitForMultipleObjects(None, false, left.as_millis().min(20) as u32, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    // Not ours to swallow: the message loop still has to end.
                    PostQuitMessage(msg.wParam.0 as i32);
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Before Seam goes: wait for a write to end, then put the screens back if a change is still
/// waiting to be kept, for as long as `waits` allows.
pub(super) fn settle_before_exit(waits: Duration) {
    let until = Instant::now() + waits;
    QUITTING.store(true, Ordering::SeqCst);
    wait_pumping(until, || !shared().busy);
    let Some(before) = shared().pending.take().map(|p| p.before) else { return };
    log::info!("display: quitting with a change not kept, putting the screens back");
    let (done, answer) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("seam-display-quit".into()).spawn(move || {
        let _ = done.send(display::restore(&before, false));
    });
    let mut result = None;
    wait_pumping(until, || {
        result = answer.try_recv().ok();
        result.is_some()
    });
    match result {
        Some(Ok(())) => {}
        other => log::info!("display: the screens were not put back before quitting: {other:?}"),
    }
}
