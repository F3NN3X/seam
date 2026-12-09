//! `display.reset`: one action that puts the screens back when a change has left one black. It has
//! to work blind and while the Seam window is hung, so it lives in the tray, takes no dialog, and
//! never waits behind a display worker that has stopped answering: after `WAITS` it runs on a
//! thread of its own, without the lock that worker may hold.
//!
//! What goes back is what Seam has a "before" for and nothing more: the change that waits to be
//! kept, what Windows has saved for the screens, the veil of software dimming, and the last
//! scale or main screen change that `display.undo` would put back.

use super::*;

/// How long a reset waits for a busy display worker before it runs on its own.
const WAITS: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(50);

/// Where a reset runs, given whether the display worker is busy and how long it has waited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// On the display worker, as any change is.
    Worker,
    /// The worker is busy: look again soon.
    Wait,
    /// The worker has been busy for `WAITS`: a thread of its own.
    Direct,
}

pub(super) fn route(busy: bool, waited: Duration) -> Route {
    match (busy, waited >= WAITS) {
        (false, _) => Route::Worker,
        (true, false) => Route::Wait,
        (true, true) => Route::Direct,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// The change that waits to be kept goes back exactly as the 15 s timeout puts it back.
    RevertPending,
    /// The screens, their modes, places and which are on, go back to what Windows has saved.
    PutBackSaved,
    /// Software dimming comes off every screen.
    ClearVeil,
    /// The last scale or main screen change goes back.
    UndoLast,
}

/// The steps for what is waiting. Run on its own, a reset can't take the write lock, so it puts
/// back what Windows has saved, which is what a change that waits has not yet replaced, and
/// leaves the undo for later.
pub(super) fn steps(pending: bool, can_undo: bool, direct: bool) -> Vec<Step> {
    let back = if pending && !direct { Step::RevertPending } else { Step::PutBackSaved };
    let undo = can_undo && !pending && !direct;
    [Some(back), Some(Step::ClearVeil), undo.then_some(Step::UndoLast)].into_iter().flatten().collect()
}

/// What the notice says went back. A waiting change put back from what Windows saved, which has no
/// HDR or scale from before it, isn't claimed as put back.
pub(super) fn line(change_put_back: bool) -> &'static str {
    if change_put_back { "Put back the change waiting to be kept" } else { "Windows' saved display settings are back" }
}

/// What a reset has to tell the user, until the tray thread takes it.
pub(super) struct Note {
    title: &'static str,
    body: String,
}

static NOTE: Mutex<Option<Note>> = Mutex::new(None);

fn note() -> std::sync::MutexGuard<'static, Option<Note>> {
    NOTE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Say something on the tray thread, as a reset does.
pub(super) fn say(owner: HWND, title: &'static str, body: &str) {
    *note() = Some(Note { title, body: body.to_string() });
    done(owner);
}

/// Ask the tray thread to show the note.
pub(super) fn done(owner: HWND) {
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_RESET, WPARAM(0), LPARAM(0));
    }
}

/// On the tray thread: show the note a reset left.
pub(in crate::app) fn announce(app: &mut App) {
    if let Some(Note { title, body, .. }) = note().take() {
        notify(app, title, &body, BalloonAction::None);
    }
}

/// Do the steps, each logged. A step that puts the screens back and fails fails the reset, but the
/// others still run: a veil left up would hide a screen that came back.
fn execute(direct: bool) -> Result<bool, String> {
    let (back, undo) = {
        let sh = shared();
        (sh.pending.as_ref().map(|p| (p.before.clone(), p.save_back, p.drafts.clone())), sh.undo.clone())
    };
    let pending = back.is_some();
    let mut failed = None;
    // The waiting change went back from the screens as they were, not from what Windows saved.
    let mut exact = false;
    for step in steps(pending, undo.is_some(), direct) {
        log::info!("display reset: {step:?}");
        let done = match step {
            Step::RevertPending => back.as_ref().map_or(Ok(()), |(before, save, drafts)| {
                let first = display::restore(before, *save);
                exact = first.is_ok();
                if exact {
                    let undone: Vec<_> = drafts.iter().map(history::Draft::undone).collect();
                    history::record(history::Source::Reset, &undone);
                }
                first.or_else(|why| {
                    // What Windows has saved is still from before the change.
                    log::info!("display reset: the change was not put back ({why}), trying what Windows saved");
                    display::restore_saved(&[])?;
                    // It puts back the modes, places and screens in use, which the waiting change
                    // hadn't saved, but not HDR, which Windows saved as soon as it was set.
                    let undone: Vec<_> = drafts
                        .iter()
                        .filter(|d| !matches!(d.before, history::Value::Hdr { .. }))
                        .map(history::Draft::undone)
                        .collect();
                    history::record(history::Source::Reset, &undone);
                    Ok(())
                })
            }),
            Step::PutBackSaved if direct => display::restore_saved_unlocked(),
            Step::PutBackSaved => display::restore_saved(&[]),
            Step::ClearVeil => {
                if display::veil::drop_all() {
                    log::info!("display reset: the dimming is off");
                }
                Ok(())
            }
            Step::UndoLast => undo.clone().map_or(Ok(()), |(id, change)| {
                display::apply(&id, change).map(|done| history::record(history::Source::Reset, done.moved.as_slice()))
            }),
        };
        if let Err(why) = done {
            log::info!("display reset: {step:?} failed: {why}");
            if matches!(step, Step::RevertPending | Step::PutBackSaved) {
                failed.get_or_insert(why);
            }
        }
    }
    *note() = Some(match &failed {
        None => Note { title: "Screens reset", body: line(exact).into() },
        Some(why) => Note { title: "Screens not reset", body: why.clone() },
    });
    failed.map_or(Ok(pending), Err)
}

/// `display.reset`, from the API, the menu or the shortcut. The reset runs on a thread that waits
/// for the worker, never the tray's. `reply` is answered when it is done. `None` when it started.
pub(in crate::app) fn reset(owner: HWND, reply: Option<Sender<Reply>>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    log::info!("display reset: asked");
    let owner = owner.0 as isize;
    let spawned = std::thread::Builder::new().name("seam-display-reset".into()).spawn(move || run(owner, reply));
    spawned.is_err().then(|| busy("Couldn't start the reset"))
}

/// The shortcut and the menu item: there is no one to answer, so a refusal is only logged.
pub(in crate::app) fn reset_from_key(owner: HWND) {
    if let Some(refusal) = reset(owner, None) {
        log::info!("display reset: {refusal:?}");
    }
}

/// When the reset without the display worker that is running began.
static DIRECT: Mutex<Option<Instant>> = Mutex::new(None);

fn direct() -> std::sync::MutexGuard<'static, Option<Instant>> {
    DIRECT.lock().unwrap_or_else(|e| e.into_inner())
}

struct Alone;

impl Drop for Alone {
    fn drop(&mut self) {
        *direct() = None;
    }
}

fn run(owner: isize, reply: Option<Sender<Reply>>) {
    let hwnd = HWND(owner as *mut _);
    let begun = Instant::now();
    loop {
        match route(shared().busy, begun.elapsed()) {
            Route::Worker => {
                let work = || execute(false).map(Wrote::Reset);
                if start(hwnd, What::Reset, reply.clone(), work).is_none() {
                    return;
                }
                // Another write took the worker first, or none could start: only the second goes on.
                if !shared().busy {
                    break;
                }
            }
            Route::Wait => std::thread::sleep(POLL),
            Route::Direct => break,
        }
    }
    // Two resets without the worker would share the mark of Seam's own change.
    let running = {
        let mut at = direct();
        let running = *at;
        at.get_or_insert_with(Instant::now);
        running
    };
    if let Some(since) = running {
        const RUNNING: &str = "A reset of the screens is already running";
        log::info!("display reset: skipped, the one running has gone on for {} s", since.elapsed().as_secs());
        *note() = Some(Note { title: "Screens not reset", body: RUNNING.into() });
        done(hwnd);
        if let Some(sender) = reply {
            let _ = sender.send(busy(RUNNING));
        }
        return;
    }
    let _alone = Alone;
    log::info!("display reset: the display worker is busy, resetting without it");
    own().started();
    let result = execute(true);
    own().ended(true, Instant::now());
    let answer = match &result {
        Ok(reverted) => {
            let mut sh = shared();
            // The revert timer isn't stopped from here: it fires with nothing pending, which ends it.
            sh.pending = None;
            sh.undo = None;
            sh.stranded = false;
            drop(sh);
            marker::clear(&marker::path());
            if *reverted {
                api_server::broadcast_to_panels("display.outcome", &json!({ "outcome": "reverted", "by": "reset" }));
            }
            Ok(json!({ "ok": true }))
        }
        Err(why) => refused(why.clone()),
    };
    done(hwnd);
    if let Some(sender) = reply {
        let _ = sender.send(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_worker_is_waited_for_two_seconds_and_then_done_without() {
        let s = Duration::from_secs;
        assert_eq!(route(false, s(0)), Route::Worker);
        assert_eq!(route(false, s(5)), Route::Worker);
        assert_eq!(route(true, s(0)), Route::Wait);
        assert_eq!(route(true, Duration::from_millis(1999)), Route::Wait);
        assert_eq!(route(true, s(2)), Route::Direct);
    }

    #[test]
    fn a_waiting_change_is_reverted_and_otherwise_what_windows_saved_goes_back() {
        assert_eq!(steps(true, false, false), [Step::RevertPending, Step::ClearVeil]);
        assert_eq!(steps(false, false, false), [Step::PutBackSaved, Step::ClearVeil]);
        // A pending change leaves no undo: a risky change dropped it.
        assert_eq!(steps(true, true, false), [Step::RevertPending, Step::ClearVeil]);
        assert_eq!(steps(false, true, false), [Step::PutBackSaved, Step::ClearVeil, Step::UndoLast]);
    }

    #[test]
    fn a_reset_without_the_worker_takes_no_lock_that_a_stuck_write_holds() {
        assert_eq!(steps(true, false, true), [Step::PutBackSaved, Step::ClearVeil]);
        assert_eq!(steps(false, true, true), [Step::PutBackSaved, Step::ClearVeil]);
    }

    #[test]
    fn the_notice_names_what_went_back_and_claims_no_more() {
        // Put back from the screens as they were.
        assert_eq!(line(true), "Put back the change waiting to be kept");
        // Nothing waited, or the fallback to what Windows saved ran.
        assert_eq!(line(false), "Windows' saved display settings are back");
    }
}
