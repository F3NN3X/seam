//! Safe mode on the tray's side: the notice at the start, and leaving it. What it stops, and when
//! it begins, is `seam::safe`'s; the writes it stops ask there.

use super::*;

const TITLE: &str = "Seam started in safe mode";
const BODY: &str = "It stopped twice soon after starting, so it isn't changing your screens. Click to leave safe mode";

/// Tell the user the start is in safe mode, and that a click leaves it.
pub(super) fn announce(app: &mut App) {
    notify(app, TITLE, BODY, BalloonAction::LeaveSafeMode);
}

/// Whether the user was told yet, in this run, that a switch left a workspace's display settings.
static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A switch left the workspace's display settings in safe mode: say so, once, and a click leaves it.
pub(super) fn skipped_switch(app: &mut App) {
    if !TOLD.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let body = "Seam is in safe mode, so the workspace's display settings weren't set";
        notify(app, "Seam", body, BalloonAction::LeaveSafeMode);
    }
}

/// Leave safe mode, and do what the start would have: put back the screens a stopped Seam left
/// changed (on the display worker, and not over a change waiting to be kept: see
/// `safe::put_back_on_leave`), and give the screens their brightness for now. Whether it was on.
pub(super) fn leave(app: &mut App) -> bool {
    if !seam::safe::leave() {
        return false;
    }
    log::info!("safe mode: left, doing what the start would have");
    displays::put_back_after_safe_mode(app.hwnd);
    schedule::apply_later(app);
    publish(app);
    true
}
