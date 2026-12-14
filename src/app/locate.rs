//! Find the pointer from the tray's side: the locator from its shortcut, the API, a shake or a
//! jump, and the click ripple. This decides whether a cue may show; `locate_win` draws it.

use super::*;
use crate::locate_win::{self, KIND_JUMP, KIND_LEFT, KIND_RIGHT, KIND_SHAKE};

/// Whether a cue may show now. Seam standing aside for a game or full-screen app says no, and so
/// does Line Up. A paused Seam says no to what the pointer sets off by itself, but not to a shortcut
/// or the API, which are the user's hand.
fn allowed(by_hand: bool) -> bool {
    match standby::reason() {
        None => {}
        Some(standby::Standby::Paused) if by_hand => {}
        Some(_) => return false,
    }
    !overlay::is_active()
}

/// The locator, from the shortcut or the API. Whether it showed.
pub(super) fn show(_app: &mut App) -> bool {
    let shows = allowed(true);
    if shows {
        locate_win::locate();
    }
    shows
}

/// What the hook or a jump asked for: a shake, a press at `at`, or a landing. Each shows only
/// if its own setting is on, as the setting may have changed since the message was posted.
pub(super) fn requested(app: &mut App, kind: usize, at: (i32, i32)) {
    if !allowed(false) {
        return;
    }
    let set = &app.cfg.locate;
    match kind {
        KIND_SHAKE if set.shake => locate_win::locate(),
        KIND_JUMP if set.after_jump => locate_win::locate(),
        KIND_LEFT | KIND_RIGHT if set.ripple => locate_win::ripple(kind == KIND_LEFT, at),
        _ => {}
    }
}
