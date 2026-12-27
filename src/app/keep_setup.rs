//! "Use my setup here": a bare desk that is a known one with a screen replaced, removed or added
//! takes that desk's setup over (`seam::workspace::kin`). Nothing is done without a click, no window
//! moves and nothing starts.

use super::*;
use seam::api::KeepSetup;
use seam::display::identity;
use seam::state::BorderState;
use seam::workspace::kin::{self, Change, KeepError, Kept, Kin};
use std::collections::{BTreeSet, HashSet};

const DONE: &str = "Your setup is on this desk now";
const NOT_USED: &str = "Setup not used";
const NOT_UNDONE: &str = "Nothing undone";
const OTHER_SCREENS: &str = "Other screens are connected now";

/// What this run knows of the setups desks took over. Nothing of it is saved.
#[derive(Default)]
pub(super) struct Keeps {
    /// The desks that start fresh, which aren't offered a setup until Seam restarts.
    fresh: BTreeSet<String>,
    /// The last takeover of each desk, by the desk's signature.
    kept: BTreeMap<String, Kept>,
    /// The desk the notice was shown on and the desk whose setup it offers, for its click.
    offered: Option<(String, String)>,
    /// The desk the notice with Undo is about, and until when it may be clicked.
    undo: Option<(String, Instant)>,
}

impl Keeps {
    /// The pairs of screens Line Up starts as glued on desk `sig`, as they were on the desk its setup is from.
    pub(super) fn glue(&self, sig: &str) -> &[(String, String)] {
        self.kept.get(sig).map_or(&[], |k| &k.glue)
    }

    /// Desk `sig` was lined up, so its own borders say what is glued from here on.
    pub(super) fn lined_up(&mut self, sig: &str) {
        if let Some(kept) = self.kept.get_mut(sig) {
            kept.glue.clear();
        }
    }
}

/// The desk whose setup is offered on the connected one.
pub(super) fn kin(app: &App) -> Option<Kin> {
    if app.keeps.fresh.contains(&app.sig) {
        return None;
    }
    kin::find(&app.cfg, &app.sig)
}

/// Say once per set of screens that a screen was replaced or removed. True when the shell showed it.
pub(super) fn offer(app: &mut App) -> bool {
    if app.cfg.seen.contains(&app.sig) {
        return false;
    }
    let Some(found) = kin(app) else { return false };
    let Some((title, body)) = found.notice() else { return false };
    let shown = notify(app, title, &body, BalloonAction::KeepSetup);
    app.keeps.offered = shown.then(|| (app.sig.clone(), found.sig));
    shown
}

/// `desk.keep_setup`.
pub(super) fn answer(app: &mut App, ask: &KeepSetup) -> Reply {
    match ask {
        KeepSetup::From(from) => {
            let (ids, line_up) = keep(app, from).map_err(refusal)?;
            Ok(json!({ "desk": app.sig, "ids": ids, "line_up": line_up }))
        }
        KeepSetup::Fresh => {
            app.keeps.fresh.insert(app.sig.clone());
            publish(app);
            Ok(json!({ "ok": true }))
        }
        KeepSetup::Undo(sig) => {
            undo(app, sig).map_err(refusal)?;
            Ok(json!({ "ok": true }))
        }
    }
}

fn refusal(why: KeepError) -> RpcError {
    RpcError::new(api::REFUSED, why.message())
}

/// The notice was clicked: the setup it offers is used on the desk it was shown on, and on no other.
pub(super) fn offered(app: &mut App) {
    let Some((here, from)) = app.keeps.offered.take() else { return };
    if here != app.sig {
        notify(app, NOT_USED, OTHER_SCREENS, BalloonAction::None);
        return;
    }
    match keep(app, &from) {
        Ok((_, line_up)) => {
            app.keeps.undo = Some((here, Instant::now() + QUICK_UNDO_FOR));
            let body = if line_up { "Line up the new screen next. Click to undo" } else { "Click to undo" };
            notify(app, DONE, body, BalloonAction::UndoKeepSetup);
        }
        Err(why) => {
            notify(app, NOT_USED, why.message(), BalloonAction::None);
        }
    }
}

/// The notice with Undo was clicked: the desk it is about is put back, connected or not.
pub(super) fn undo_offered(app: &mut App) {
    let Some((sig, until)) = app.keeps.undo.take() else { return };
    if Instant::now() > until {
        log::info!("keep setup: too late to undo");
        return;
    }
    if let Err(why) = undo(app, &sig) {
        notify(app, NOT_UNDONE, why.message(), BalloonAction::None);
    }
}

/// Take the setup of desk `from` over. Answers the ids of the workspaces here, and whether the new
/// screen is still to be lined up.
fn keep(app: &mut App, from: &str) -> Result<(Vec<String>, bool), KeepError> {
    let here = app.sig.clone();
    let default_name = desk::default_name(&app.mons);
    // Two screens of one model and serial are told apart by all there are, on or off.
    let off = app.inactive.iter().map(|s| s.id.as_str());
    let all = identity::keys_of(app.mons.iter().map(|m| m.id.as_str()).chain(off));
    let keys: HashSet<String> = app.mons.iter().filter_map(|m| all.get(&m.id)).cloned().collect();
    let facts = kin::Facts { default_name: &default_name, keys: &keys };
    let kept = kin::keep(&mut app.cfg, &mut app.following, &here, from, facts, workspace::new_id)?;
    log::info!("this desk took over a setup, {:?}: {} workspaces", kept.change, kept.ids.len());
    let (ids, change) = (kept.ids.clone(), kept.change);
    if app.cfg.desks.get(&here).is_some_and(|d| d.tiling.values().any(|t| !t.desktops.is_empty())) {
        snap::tiling_from_now_on();
    }
    app.keeps.kept.insert(here, kept);
    apply(app);
    let open = desk::border_states(&app.mons, &app.links).iter().any(|b| b.state == BorderState::NotLinedUp);
    Ok((ids, change != Change::Removed && open))
}

fn undo(app: &mut App, sig: &str) -> Result<(), KeepError> {
    let kept = app.keeps.kept.get(sig).ok_or(KeepError::NothingToUndo)?;
    kin::undo(&mut app.cfg, &mut app.following, kept)?;
    app.keeps.kept.remove(sig);
    log::info!("the setup a desk took over is taken off it again");
    apply(app);
    Ok(())
}

/// The config changed under the connected desk, or under another one: what depends on it follows.
fn apply(app: &mut App) {
    forget_deleted(app);
    // Shortcuts of the workspaces act on this desk.
    apply_hotkeys(app);
    relink(app);
    desk::note_screens(&mut app.cfg, &app.sig, &app.mons, &app.links);
    persist(app);
    wallpaper_sync(app, None);
    publish(app);
}
