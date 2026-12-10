//! `display.set` and its revert timer. A change that can blank a screen waits to be kept for
//! 15 s and goes back on its own. The tray owns the timer, so a settings window that closed or
//! crashed doesn't leave a black screen. A workspace's display settings are a set of such changes,
//! kept or put back together.
//!
//! Windows can take a second or more to change a screen, and the tray thread runs the mouse hook,
//! so every write and read is on a worker, as `arrangement.align` is, and the command is answered
//! when the worker is done. What the revert needs is kept here and not in `App`, so it still
//! runs while `App` is borrowed, as it is while the tray menu is open.
//!
//! Seam stops at once on a panic, so nothing here can catch one. A marker on disk, written before
//! the first risky write and cleared once the change is kept or put back, lets the next start put
//! the screens back instead.

mod profiles;
mod reset;

use super::*;
use seam::display::history::{self, Draft, Source};
use seam::display::marker::{self, AtStart, Marker};
use seam::display::{self, Applied, Change, DisplayState, PendingView, REVERT_AFTER, Saved, Snapshot};
use seam::workspace::display::{Item, Report};
use std::sync::atomic::{AtomicBool, Ordering};

/// Risky changes that are applied and not yet kept: one, or a workspace's set.
struct Pending {
    before: Snapshot,
    until: Instant,
    /// Each screen and how its change is saved, the way it was made, once they are kept.
    saves: Vec<(String, Saved)>,
    /// A change that doesn't wait was made with them, unsaved: putting the screens back saves
    /// what it puts back, so that change stays saved.
    save_back: bool,
    /// Times putting the screens back has failed.
    failed: u8,
    /// What the changes that wait set, so what puts them back can be noted.
    drafts: Vec<Draft>,
}

/// What a worker is doing.
enum What {
    Apply {
        id: String,
        change: Change,
    },
    /// A workspace's display settings.
    Set,
    Keep,
    Revert,
    TimedOut,
    Undo,
    Reset,
    /// Leaving safe mode puts back what a stopped Seam left changed.
    PutBackAtStart,
}

/// What a worker wrote.
enum Wrote {
    Nothing,
    One(Box<Applied>),
    Set(Box<SetDone>),
    /// A reset is done: whether it put back a change that waited.
    Reset(bool),
    /// The put-back after safe mode is done: whether it put the screens back.
    PutBack(bool),
}

/// What a workspace's display settings did on the screens.
pub(super) struct SetDone {
    /// The screens as they were before the first change, with the changes that don't wait taken in.
    pub before: Option<Snapshot>,
    /// The changes made that wait to be kept, by screen.
    pub risky: Vec<(String, Change)>,
    /// What those set.
    pub waiting: Vec<Draft>,
    /// A change that doesn't wait was made unsaved, with risky ones.
    pub unsaved: bool,
    /// Something of the screens' configuration changed, so a display refresh follows.
    pub changed: bool,
    pub report: Report,
}

/// What the tray thread is told of a set once its worker is done.
pub(super) struct SetOutcome {
    pub report: Report,
    pub changed: bool,
}

/// A write running on a worker.
struct Writing {
    reply: Option<Sender<Reply>>,
    what: What,
    /// `None` until the worker is done, and after it if it stopped without an answer.
    result: Option<Result<Wrote, String>>,
}

struct Shared {
    pending: Option<Pending>,
    /// What puts back the last change that didn't wait to be kept: the screen and the change.
    undo: Option<(String, Change)>,
    /// A worker is writing.
    busy: bool,
    writing: Option<Writing>,
    /// The screens were left changed: a revert failed for the last time, or the start couldn't put
    /// them back. The marker stays until a change is kept, which saves the screens as they are.
    stranded: bool,
}

static SHARED: Mutex<Shared> =
    Mutex::new(Shared { pending: None, undo: None, busy: false, writing: None, stranded: false });

/// The last set's outcome, until the tray thread takes it.
static SET_DONE: Mutex<Option<SetOutcome>> = Mutex::new(None);

/// Seam is changing the screens itself, so the display changes it causes never read as a desk
/// being plugged in.
static OWN: Mutex<Own> = Mutex::new(Own { writing: false, last: None });

/// How long the screens have to stay as they are after Seam's own change before a change is no
/// longer its own. Docks and DisplayPort screens can report a new mode a second or more late.
const SETTLES_AFTER: Duration = Duration::from_secs(5);

/// The mark of Seam's own change: set while a write runs, and held after it until the screens
/// have gone `SETTLES_AFTER` without a display change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Own {
    writing: bool,
    /// The end of the last write that changed something, or the last display change after it.
    last: Option<Instant>,
}

impl Own {
    fn started(&mut self) {
        self.writing = true;
    }

    fn ended(&mut self, changed: bool, now: Instant) {
        self.writing = false;
        if changed {
            self.last = Some(now);
        }
    }

    /// A display change: one while the mark holds is Seam's own and holds it longer.
    fn display_changed(&mut self, now: Instant) {
        if self.holds(now) {
            self.last = Some(now);
        }
    }

    fn holds(&self, now: Instant) -> bool {
        self.writing || self.last.is_some_and(|at| now.saturating_duration_since(at) < SETTLES_AFTER)
    }
}

fn own() -> std::sync::MutexGuard<'static, Own> {
    OWN.lock().unwrap_or_else(|e| e.into_inner())
}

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
#[expect(clippy::significant_drop_tightening, reason = "the lock is held from the busy check to the spawn result")]
fn start(
    hwnd: HWND,
    what: What,
    reply: Option<Sender<Reply>>,
    work: impl FnOnce() -> Result<Wrote, String> + Send + 'static,
) -> Option<Reply> {
    let mut sh = shared();
    if sh.busy {
        return Some(busy(BUSY));
    }
    sh.busy = true;
    own().started();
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
        own().ended(false, Instant::now());
        return Some(busy("Couldn't start the change to the screens"));
    }
    None
}

const BUSY: &str = "Another change to the screens is still being made";

/// A change that can blank a screen is about to be made: note it on disk, with the HDR of each
/// screen it sets HDR on, as it is now, so a Seam that stops under it puts them back when it next
/// starts. On a worker, before the first risky write.
pub(super) fn mark(hdr: Vec<(String, bool)>) {
    let path = marker::path();
    let mut marker = Marker::new(hdr);
    // The screens were left changed before: the HDR noted then is from before that, so it stays.
    if shared().stranded
        && let Some(kept) = marker::read(&path)
    {
        let new: Vec<_> = marker
            .hdr
            .into_iter()
            .filter(|(id, _)| !kept.hdr.iter().any(|(k, _)| k.eq_ignore_ascii_case(id)))
            .collect();
        marker.hdr = kept.hdr.into_iter().chain(new).collect();
    }
    if let Err(why) = marker::write(&path, &marker) {
        log::info!("display: couldn't note the change that waits: {why}");
    }
}

/// The balloon a start shows when it put the screens back.
pub(super) const PUT_BACK_AT_START: &str = "Display settings put back after Seam stopped";

/// At start, before the tray's window exists: Seam stopped while a change waited to be kept, so
/// the screens go back to what Windows has saved, and HDR to what it was. Whether they did. One
/// that fails leaves the marker for the next start, `marker::TRIES` starts in all.
pub(super) fn recover_at_start() -> bool {
    let path = marker::path();
    let (mut found, old) = match marker::at_start(marker::read(&path), &marker::computer(), marker::now()) {
        AtStart::Nothing => return false,
        AtStart::Drop(why) => {
            log::info!("display: a note of a change that waited is dropped: {why}");
            marker::clear(&path);
            return false;
        }
        AtStart::PutBack { marker, old } => (marker, old),
    };
    if old {
        let hours = marker::now().saturating_sub(found.at) / 3600;
        log::info!("display: the change that waited was noted {hours} hours ago");
    }
    // Counted before trying: a start that stops here too doesn't try for ever.
    found.tries += 1;
    if let Err(why) = marker::write(&path, &found) {
        log::info!("display: couldn't note the try: {why}");
    }
    let (tries, of) = (found.tries, marker::TRIES);
    log::info!("display: Seam stopped while a change waited to be kept, putting the screens back ({tries} of {of})");
    own().started();
    let done = display::restore_saved(&found.hdr);
    own().ended(true, Instant::now());
    match done {
        Ok(()) => {
            marker::clear(&path);
            log::info!("display: the screens are back as Windows saved them");
            true
        }
        Err(why) => {
            log::info!("display: the screens were not put back at start, HDR was: {why}");
            if tries >= of {
                log::info!("display: giving up putting the screens back");
                marker::clear(&path);
            } else {
                shared().stranded = true;
            }
            false
        }
    }
}

/// Leaving safe mode: put back the screens a stopped Seam left changed, as the start would have,
/// on the display worker. Never on the tray thread: the display change it makes is for the tray
/// to see. Not while a change waits to be kept or a write is running (`safe::put_back_on_leave`),
/// and not when no marker was left.
pub(super) fn put_back_after_safe_mode(hwnd: HWND) {
    if !marker::path().exists() {
        return;
    }
    let (waits, writing) = {
        let sh = shared();
        (sh.pending.is_some(), sh.busy)
    };
    if !seam::safe::put_back_on_leave(waits, writing) {
        log::info!("safe mode: left, but a change is waiting or being made, so the screens aren't put back");
        // A change that waits takes the marker's place, and keeping it clears the old one. A write
        // that is only running leaves the stranded screens as they are, which the user is told.
        if !waits {
            reset::say(hwnd, NOT_PUT_BACK, NOT_PUT_BACK_WHY);
        }
        return;
    }
    let work = || Ok(Wrote::PutBack(recover_at_start()));
    if let Some(refusal) = start(hwnd, What::PutBackAtStart, None, work) {
        log::info!("safe mode: couldn't put the screens back: {refusal:?}");
        reset::say(hwnd, NOT_PUT_BACK, NOT_PUT_BACK_WHY);
    }
}

const NOT_PUT_BACK: &str = "Screens not put back";
const NOT_PUT_BACK_WHY: &str = "Seam was busy setting the screens. Use Reset screens if one looks wrong";

/// Seam is changing the screens, or did and they haven't settled since.
pub(super) fn own_change() -> bool {
    own().holds(Instant::now())
}

/// Windows says the screens changed.
pub(super) fn display_changed() {
    own().display_changed(Instant::now());
}

/// How each change of a set is saved once it is kept: each screen whose mode changed through GDI,
/// then the display configuration once, for screens turned on or off and for a change made unsaved
/// with them.
fn saves_of(risky: &[(String, Change)], unsaved: bool) -> Vec<(String, Saved)> {
    let mut saves: Vec<(String, Saved)> = Vec::new();
    for (id, change) in risky {
        let how = change.saved_by();
        if how == Saved::Gdi && !saves.iter().any(|(s, h)| s.eq_ignore_ascii_case(id) && *h == how) {
            saves.push((id.clone(), how));
        }
    }
    let ccd = unsaved || risky.iter().any(|(_, c)| c.saved_by() == Saved::Ccd);
    if let Some((id, _)) = risky.first().filter(|_| ccd) {
        saves.push((id.clone(), Saved::Ccd));
    }
    saves
}

/// Put a workspace's display settings on the screens with `work`, on a worker, as one set. `None`
/// when it started; its outcome is for `take_set` once the worker is done.
pub(super) fn apply_set(app: &App, work: impl FnOnce() -> SetDone + Send + 'static) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    if shared().pending.is_some() {
        return Some(refused(KEEP_FIRST));
    }
    start(app.hwnd, What::Set, None, move || Ok(Wrote::Set(Box::new(work()))))
}

const KEEP_FIRST: &str = "Keep or undo the last change first";

/// The outcome of the set whose worker is done, once.
pub(super) fn take_set() -> Option<SetOutcome> {
    SET_DONE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// `display.state`, read on a worker. `None` when it started.
pub(super) fn state(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    let (mons, inactive) = (app.mons.clone(), app.inactive.clone());
    let answer = reply;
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

/// One change to a screen, on a worker: noted on disk first if it can blank the screen, and in the
/// history once it is made.
fn make(screen: &str, change: Change, source: Source) -> Result<Wrote, String> {
    if change.risky() {
        let hdr = matches!(change, Change::Hdr(_)).then(|| display::hdr_now(screen)).flatten();
        mark(hdr.map(|was| (screen.to_string(), was)).into_iter().collect());
    }
    let done = display::apply(screen, change)?;
    history::record(source, done.moved.as_slice());
    Ok(Wrote::One(Box::new(done)))
}

/// `display.set`. `None` when a worker took it and will answer.
pub(super) fn set(app: &App, id: String, change: Change, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    // Saving anything now would save the change that waits, which isn't kept yet.
    if shared().pending.is_some() {
        return Some(refused(KEEP_FIRST));
    }
    log::info!("display: set {id}: {change:?}");
    let (screen, what) = (id.clone(), What::Apply { id, change });
    start(app.hwnd, what, Some(reply), move || make(&screen, change, Source::Screens))
}

/// `display.history`: the changes made, newest first, with whether each can be put back now. The
/// screens are read on a worker. `None` when it started.
pub(super) fn history(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    let (mons, inactive) = (app.mons.clone(), app.inactive.clone());
    let spawned = std::thread::Builder::new().name("seam-display-history".into()).spawn(move || {
        let screens = display::screens(&mons, &inactive);
        // Each screen's profiles are asked of the color worker once for the whole list.
        let mut profiles = profiles::Seen::default();
        let entries: Vec<_> = history::list()
            .into_iter()
            .map(|e| {
                let revert = match e.before {
                    history::Value::Profile { .. } => profiles.can_revert(&e, &screens),
                    _ => history::plan(&e, &screens).is_ok(),
                };
                let mut entry = json!(e);
                entry["revert"] = json!(revert);
                entry
            })
            .collect();
        let _ = reply.send(Ok(json!({ "entries": entries })));
    });
    spawned.is_err().then(|| busy("Couldn't read the changes"))
}

/// `display.history.revert`: put an entry's "before" values back, as `display.set` would, so a
/// risky one waits to be kept. `None` when a worker took it and will answer.
pub(super) fn revert_entry(app: &App, id: u64, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    if shared().pending.is_some() {
        return Some(refused(KEEP_FIRST));
    }
    let Some(entry) = history::find(id) else { return Some(refused("That change is no longer in the list")) };
    let (mons, inactive) = (app.mons.clone(), app.inactive.clone());
    log::info!("display: put back change {id}: {:?}", entry.before);
    // A color profile goes through the color worker, not the display worker.
    let Some((_, change)) = history::change_of(&entry.before) else {
        return profiles::revert(entry, mons, inactive, reply);
    };
    let what = What::Apply { id: entry.screen.clone(), change };
    start(app.hwnd, what, Some(reply), move || {
        let (screen, change) = history::plan(&entry, &display::screens(&mons, &inactive))?;
        make(&screen, change, Source::History)
    })
}

/// A worker finished.
pub(super) fn written(hwnd: HWND) {
    let mut sh = shared();
    let Some(job) = sh.writing.take() else { return };
    sh.busy = false;
    let mut event = None;
    // What a revert put back, to be noted once the lock is let go.
    let mut put_back_drafts: Option<Vec<Draft>> = None;
    // Unless the worker changed nothing, a display refresh follows, which ends Seam's own change.
    let mut changed = true;
    let reply = match (job.what, job.result) {
        (What::Apply { id, change }, Some(Ok(Wrote::One(done)))) => {
            changed = done.changed;
            if done.changed && change.risky() {
                // What an undo would put back is from before this change, so it is stale.
                sh.undo = None;
                let until = Instant::now() + REVERT_AFTER;
                let saves = saves_of(&[(id, change)], false);
                let drafts = done.moved.into_iter().collect();
                sh.pending = Some(Pending { before: done.before, until, saves, save_back: false, failed: 0, drafts });
                arm(hwnd, REVERT_AFTER);
            } else if done.changed {
                sh.undo = inverse(&id, change, &done.before);
            }
            Ok(json!({ "ok": true }))
        }
        (What::Set, result) => {
            let outcome = match result {
                Some(Ok(Wrote::Set(done))) => {
                    let SetDone { before, risky, waiting, unsaved, changed: made, report } = *done;
                    changed = made;
                    if made {
                        sh.undo = None;
                    }
                    if let Some(before) = before.filter(|_| !risky.is_empty()) {
                        let until = Instant::now() + REVERT_AFTER;
                        let saves = saves_of(&risky, unsaved);
                        let drafts = waiting;
                        sh.pending = Some(Pending { before, until, saves, save_back: unsaved, failed: 0, drafts });
                        arm(hwnd, REVERT_AFTER);
                        log::info!("display: {} changes wait to be kept", risky.len());
                    }
                    SetOutcome { report, changed: made }
                }
                _ => {
                    let why = "The change to the screens stopped".to_string();
                    let item = Item { screen: None, key: String::new(), what: "screens".into(), why: Some(why) };
                    SetOutcome { report: Report { skipped: vec![item], ..Report::default() }, changed: true }
                }
            };
            *SET_DONE.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
            Ok(json!({ "ok": true }))
        }
        (What::Keep, Some(Ok(_))) => {
            sh.pending = None;
            // Keeping saves the screens as they are, whatever was left changed before.
            sh.stranded = false;
            disarm(hwnd);
            log::info!("display: kept");
            event = Some(json!({ "outcome": "kept" }));
            Ok(json!({ "ok": true }))
        }
        (what @ (What::Revert | What::TimedOut), Some(Ok(_))) => {
            let drafts = sh.pending.take().map(|p| p.drafts).unwrap_or_default();
            put_back_drafts = Some(drafts.iter().map(Draft::undone).collect());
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
        (What::PutBackAtStart, Some(Ok(Wrote::PutBack(put)))) => {
            if put {
                reset::say(hwnd, "Seam", PUT_BACK_AT_START);
            }
            Ok(json!({ "ok": true }))
        }
        (What::Reset, Some(Ok(wrote))) => {
            if matches!(wrote, Wrote::Reset(true)) {
                event = Some(json!({ "outcome": "reverted", "by": "reset" }));
            }
            sh.pending = None;
            sh.undo = None;
            // The screens are as Windows saved them, whatever was left changed before.
            sh.stranded = false;
            disarm(hwnd);
            log::info!("display reset: done");
            reset::done(hwnd);
            Ok(json!({ "ok": true }))
        }
        (What::Reset, result) => {
            let why = result.and_then(Result::err).unwrap_or_else(|| "The reset of the screens stopped".into());
            log::info!("display reset: failed: {why}");
            reset::done(hwnd);
            refused(why)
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
                // The screens stay changed: the marker stays, so the next start puts them back.
                sh.stranded = true;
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
    let settled = sh.pending.is_none() && !sh.stranded;
    drop(sh);
    if let Some(drafts) = put_back_drafts {
        history::record(Source::Revert, &drafts);
    }
    // Nothing waits to be kept: kept, put back, or never made.
    if settled {
        marker::clear(&marker::path());
    }
    own().ended(changed, Instant::now());
    if changed {
        // As a display change does, so what waits on the refresh after it isn't left waiting.
        unsafe { SetTimer(Some(hwnd), TIMER_REFRESH, 800, None) };
    }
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
    let kept = shared().pending.as_ref().map(|p| p.saves.clone());
    let Some(saves) = kept else { return Some(refused("There is no change to keep")) };
    start(app.hwnd, What::Keep, Some(reply), move || {
        saves.iter().try_for_each(|(id, how)| display::persist(id, *how)).map(|()| Wrote::Nothing)
    })
}

/// Put the screens back from what the change that waits has kept. `None` when a worker took it.
fn put_back(hwnd: HWND, what: What, reply: Option<Sender<Reply>>) -> Option<Reply> {
    let back = shared().pending.as_ref().map(|p| (p.before.clone(), p.save_back));
    let Some((before, save)) = back else { return Some(refused("There is no change to undo")) };
    // Not saved: the change wasn't either, so what Windows saved is what the screens go back to.
    // Unless a change that stays was made with it: then what they go back to is saved.
    start(hwnd, what, reply, move || display::restore(&before, save).map(|()| Wrote::Nothing))
}

/// `display.revert`. `None` when a worker took it and will answer.
pub(super) fn revert(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    log::info!("display: reverting");
    put_back(app.hwnd, What::Revert, Some(reply))
}

pub(super) use reset::{announce as announce_reset, reset, reset_from_key};

/// `display.undo`: the last change that didn't wait to be kept goes back. `None` when a worker
/// took it and will answer.
pub(super) fn undo(app: &App, reply: Sender<Reply>) -> Option<Reply> {
    if let Some(refusal) = quitting() {
        return Some(refusal);
    }
    let sh = shared();
    if sh.pending.is_some() {
        return Some(refused(KEEP_FIRST));
    }
    let Some((id, change)) = sh.undo.clone() else {
        return Some(refused("There is no change to undo"));
    };
    drop(sh);
    log::info!("display: undo {id}: {change:?}");
    start(app.hwnd, What::Undo, Some(reply), move || make(&id, change, Source::Undo))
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
    if shared().busy {
        // The marker it wrote first stays: the next start puts the screens back.
        log::info!("display: quitting while the screens are still being changed");
    }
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
        Some(Ok(())) if !shared().stranded => marker::clear(&marker::path()),
        Some(Ok(())) => {}
        other => log::info!("display: the screens were not put back before quitting: {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seams_own_change_holds_until_the_screens_settle() {
        let t = Instant::now();
        let mut own = Own::default();
        assert!(!own.holds(t));
        own.started();
        assert!(own.holds(t + Duration::from_secs(60)));
        own.ended(true, t);
        // A late report of the same change, and the refresh after it, are still its own.
        own.display_changed(t + Duration::from_secs(3));
        assert!(own.holds(t + Duration::from_secs(7)));
        assert!(!own.holds(t + Duration::from_secs(9)));
        // Once settled, a display change is someone else's, and doesn't bring the mark back.
        own.display_changed(t + Duration::from_secs(20));
        assert!(!own.holds(t + Duration::from_secs(20)));
        // A write that changed nothing leaves nothing held.
        let mut quiet = Own::default();
        quiet.started();
        quiet.ended(false, t);
        assert!(!quiet.holds(t));
    }

    #[test]
    fn a_set_is_saved_once_per_screen_mode_and_once_for_the_configuration() {
        let mode = Change::Mode { width: 1920, height: 1080, hz: 60 };
        let risky =
            [("a".to_string(), mode), ("a".to_string(), Change::Rotation(90)), ("b".to_string(), Change::Hdr(true))];
        assert_eq!(saves_of(&risky, false), vec![("a".to_string(), Saved::Gdi)]);
        let with_off = [("b".to_string(), Change::Hdr(true)), ("c".to_string(), Change::Active(false))];
        assert_eq!(saves_of(&with_off, false), vec![("b".to_string(), Saved::Ccd)]);
        // A main screen made unsaved with them is saved with the configuration.
        assert_eq!(saves_of(&risky, true), vec![("a".to_string(), Saved::Gdi), ("a".to_string(), Saved::Ccd)]);
        // HDR saves itself.
        assert!(saves_of(&[("b".to_string(), Change::Hdr(false))], false).is_empty());
    }
}
