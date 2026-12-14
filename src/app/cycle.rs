//! Same-app window cycling from the tray's side: reads the settings and which workspaces are
//! idle, and hands a press to `cycle_win`, which reads the windows and does the rest.

use super::*;
use crate::cycle_win;
use seam::cycle::Rules;

/// Go to the next window of the app in front, or the previous one with `back`.
pub(super) fn press(app: &App, back: bool) {
    let in_use = in_use_ids(app);
    let idle_workspaces = desk_workspaces(app)
        .into_iter()
        .filter(|w| !in_use.contains(&w.id))
        .map(|w| workspace::stamp_key(&w.id))
        .collect();
    let windows = &app.cfg.windows;
    let rules = Rules { other_workspaces: windows.cycle_other_workspaces, minimized: windows.cycle_minimized };
    cycle_win::start(cycle_win::Job { owner: app.hwnd.0 as isize, back, rules, idle_workspaces });
}
