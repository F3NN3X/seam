//! What a switch tells about itself (D711 to D716): a notice while it starts apps that Esc or a
//! click stops, and one after it for the apps it couldn't start or move.

use super::*;
use crate::switcher::{Skip, Starting, Switched};
use seam::workspace::report;

/// What the last switch of a workspace did, kept in memory until its next switch or a restart (D713).
pub(in crate::app) struct LastSwitch {
    /// Milliseconds since 1970.
    at: u64,
    cancelled: bool,
    skipped: Vec<Skip>,
}

/// How long a switch starts apps before the tray says so.
const STARTING_AFTER_MS: u32 = 2_000;

/// The skipped apps as the API tells them: the row and the app, why it was skipped, and the
/// words when that is a problem.
pub(in crate::app) fn skipped_json(skipped: &[Skip]) -> Vec<Value> {
    let entry = |s: &Skip| json!({ "row": s.row, "app": s.app, "reason": s.reason, "why": report::words(&s.reason) });
    skipped.iter().map(entry).collect()
}

/// `workspace.last_switch`: what the workspace's last switch did, or null.
pub(in crate::app) fn last_switch(app: &App, id: &str) -> Value {
    let Some(last) = app.last_switch.get(id) else { return Value::Null };
    json!({ "at": last.at, "cancelled": last.cancelled, "skipped": skipped_json(&last.skipped) })
}

/// The Seam window is connected and on screen, so it says it itself.
fn panel_open(app: &App) -> bool {
    crate::tray::panel_shows(app.clients.iter().any(|c| c == "panel"), crate::tray::panel_visible())
}

/// A switch begins starting apps: Esc stops it from now on, and the balloon follows if it takes a while.
pub(in crate::app) fn starting(app: &mut App) {
    let Some(starting) = switcher::take_starting() else { return };
    // Esc is the app in front's while Seam stands aside for a game.
    if standby::reason().is_none() {
        escape::install();
    }
    let data = json!({ "id": starting.id, "name": starting.name, "starting": starting.apps });
    api_server::broadcast("workspace.switching", &data);
    unsafe { SetTimer(Some(app.hwnd), TIMER_STARTING, STARTING_AFTER_MS, None) };
    app.starting_balloon = false;
    app.starting_told = None;
    app.starting = Some(starting);
}

/// The start phase of switch `generation` ended, unless a newer one has begun.
pub(in crate::app) fn started(app: &mut App, generation: u64) {
    if app.starting.as_ref().is_some_and(|s| s.generation == generation) {
        end_start_phase(app);
    }
}

fn end_start_phase(app: &mut App) {
    escape::remove();
    unsafe {
        let _ = KillTimer(Some(app.hwnd), TIMER_STARTING);
    }
    app.starting = None;
}

/// The switch has been starting apps for a while: say so and which it waits for, with a click that
/// stops it. The Seam window says it itself while it is open. The timer runs on until the start
/// phase ends, so clients hear when what is waited for changes; the balloon shows once.
pub(in crate::app) fn starting_due(app: &mut App) {
    let Some(Starting { generation, id, name, apps }) = &app.starting else {
        unsafe {
            let _ = KillTimer(Some(app.hwnd), TIMER_STARTING);
        }
        return;
    };
    let waiting = switcher::waiting(*generation);
    let first = app.starting_told.is_none();
    if app.starting_told.as_ref() != Some(&waiting) {
        let data = json!({ "id": id, "name": name, "starting": apps, "waiting": waiting });
        api_server::broadcast("workspace.waiting", &data);
    }
    let (title, body) = report::starting(name, *apps, &waiting, true);
    app.starting_told = Some(waiting);
    // The Seam window has its own notice with a button, so one stop is enough.
    if !first || panel_open(app) {
        return;
    }
    app.starting_balloon = notify(app, &title, &body, BalloonAction::CancelSwitch);
}

/// A switch ended: remember what it did, and tell what went wrong, if anything. A balloon the
/// start phase showed goes, or is replaced by the summary.
pub(in crate::app) fn ended(app: &mut App, done: &Switched) {
    end_start_phase(app);
    let session = done.id == SESSION_ID;
    let named = done.skipped.iter().map(|s| (s.app.as_str(), s.reason.as_str()));
    let problems = if session { Vec::new() } else { report::problems(named) };
    let left = done.cancelled.then(|| report::left_unstarted(done.skipped.iter().map(|s| (s.row, s.reason.as_str()))));
    if !session {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let last = LastSwitch { at, cancelled: done.cancelled, skipped: done.skipped.clone() };
        app.last_switch.insert(done.id.clone(), last);
    }
    // The Seam window shows the result itself, while it is open.
    let panel_shows = done.from_panel && panel_open(app);
    let notice = if session || panel_shows { None } else { report::summary(&done.name, &problems, left) };
    let shown = std::mem::take(&mut app.starting_balloon);
    // A click on the summary opens the workspace it names, not a later one.
    app.switched_id = None;
    match notice {
        Some((title, body)) => {
            let click = if problems.is_empty() { BalloonAction::None } else { BalloonAction::OpenSwitched };
            if !problems.is_empty() {
                app.switched_id = Some(done.id.clone());
            }
            notify(app, &title, &body, click);
        }
        None if shown => clear_balloon(app),
        None => {}
    }
}

/// Whether a switch that ended names its workspace on screen (D769).
fn label_wanted(on: bool, standing_by: bool, done: &Switched, panel_shows: bool) -> bool {
    on && !standing_by && !done.cancelled && !done.put_back && done.id != SESSION_ID && !panel_shows
}

/// Name the workspace a switch ended on, on each screen it changed (D768). Not with the toggle
/// off, while Seam stands by, for a cancelled switch, the last session, Snap back, or when the
/// Seam window asked and shows the result itself (D769).
pub(in crate::app) fn show_label(app: &App, done: &Switched) {
    let panel_shows = done.from_panel && panel_open(app);
    if !label_wanted(app.cfg.workspaces_switch_label, standby::reason().is_some(), done, panel_shows) {
        return;
    }
    let list = desk_workspaces(app);
    let Some(at) = list.iter().position(|w| w.id == done.id) else { return };
    let ids: Vec<&str> = app.mons.iter().map(|m| m.id.as_str()).collect();
    let mut screens = workspace::screens_changed(&list[at], &ids);
    if screens.is_empty() {
        // Nothing of it is on a connected screen: the one under the pointer.
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        screens.extend(app.mons.iter().position(|m| m.rect.contains(pt.x, pt.y)));
    }
    let rects: Vec<_> = screens.into_iter().map(|i| app.mons[i].rect).collect();
    switch_label::show(&done.name, &switch_label::place_text(at + 1, list.len()), &rects);
}

/// A click on the summary: the Seam window on the workspace that was switched.
pub(in crate::app) fn open_switched(app: &mut App) {
    let id = app.switched_id.clone();
    open_panel_with(app, Some("workspaces"), None, id.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(id: &str) -> Switched {
        Switched {
            id: id.into(),
            name: id.into(),
            launched: 0,
            placed: 0,
            skipped: Vec::new(),
            stacks: Vec::new(),
            from_panel: false,
            cancelled: false,
            put_back: false,
            scope: None,
            left_screens: false,
        }
    }

    #[test]
    fn the_label_shows_unless_one_of_the_d769_cases_holds() {
        assert!(label_wanted(true, false, &done("a"), false));
        assert!(!label_wanted(false, false, &done("a"), false), "toggle off");
        assert!(!label_wanted(true, true, &done("a"), false), "standing by");
        assert!(!label_wanted(true, false, &Switched { cancelled: true, ..done("a") }, false), "cancelled");
        assert!(!label_wanted(true, false, &Switched { put_back: true, ..done("a") }, false), "Snap back");
        assert!(!label_wanted(true, false, &done(SESSION_ID), false), "last session");
        assert!(!label_wanted(true, false, &Switched { from_panel: true, ..done("a") }, true), "the panel shows it");
    }
}
