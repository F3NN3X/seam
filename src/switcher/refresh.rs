//! Rows that take the exe and AUMID of the window they matched, when the app was updated.

use super::*;

/// A row whose saved exe or AUMID is out of date, with what it was saved as, so the tray
/// changes only a row that is still that one.
pub struct RowRefresh {
    pub workspace: String,
    pub row: usize,
    pub app: String,
    pub was: (String, Option<String>),
    pub now: Refresh,
}

static REFRESHED: Mutex<Vec<RowRefresh>> = Mutex::new(Vec::new());

/// The refresh a row takes from the window it matched, if it needs one.
pub(super) fn refresh_of(ws: &Workspace, row: usize, win: &Candidate) -> Option<RowRefresh> {
    let rule = ws.windows.get(row)?;
    let from_process = win.aumid.is_some() && winutil::aumid(hwnd_of(win.hwnd)).is_none();
    let now = workspace::refresh_row(&rule.exe, rule.aumid.as_deref(), &win.exe, (win.aumid.as_deref(), from_process))?;
    Some(RowRefresh {
        workspace: ws.id.clone(),
        row,
        app: app_name(rule),
        was: (rule.exe.clone(), rule.aumid.clone()),
        now,
    })
}

/// Hand the rows a switch matched to the tray, which changes the config. The last session isn't saved.
pub(super) fn refresh_matched(ws: &Workspace, found: &[Option<isize>], wins: &[Candidate]) {
    if ws.id == SESSION_ID {
        return;
    }
    let matched = found.iter().enumerate().filter_map(|(row, hit)| Some((row, (*hit)?)));
    let list: Vec<RowRefresh> =
        matched.filter_map(|(row, hwnd)| refresh_of(ws, row, wins.iter().find(|w| w.hwnd == hwnd)?)).collect();
    keep(list);
}

pub(super) fn keep(list: Vec<RowRefresh>) {
    REFRESHED.lock().unwrap_or_else(|e| e.into_inner()).extend(list);
}

pub fn take_refreshed() -> Vec<RowRefresh> {
    std::mem::take(&mut *REFRESHED.lock().unwrap_or_else(|e| e.into_inner()))
}
