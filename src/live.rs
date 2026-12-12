//! The active workspace while it's in use: whether its windows drifted, and
//! putting the windows that open into place (§5, §11.1). One worker does both,
//! one job at a time, so two windows opening together never take the same row.
//! It also keeps the `Seam_ws` stamps right after a save changes a workspace's
//! rows. The tray thread only hands it the workspace and reads what it found.

use crate::log;
use crate::switcher::{self, AppRules, LiveWorkspace};
use seam::api::Reply;
use seam::{winutil, workspace};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// The worker checked the active workspace for drift. Read it with `take_drift`.
pub const WM_APP_DRIFT: u32 = WM_APP + 27;
/// The worker looked which workspace's windows are all in place. Read it with `take_detected`.
pub const WM_APP_DETECTED: u32 = WM_APP + 28;
/// An app rule sent windows to workspaces. Read them with `take_sent`.
pub const WM_APP_SENT: u32 = WM_APP + 47;
/// A worker found the window a row matches: `wparam` is its handle, to bring to the front.
pub const WM_APP_SHOW_ROW: u32 = WM_APP + 53;

/// What the worker found about the active workspace.
pub struct Drift {
    pub id: String,
    pub drifted: bool,
    /// Windows not where it puts them, and rows whose app isn't open (`workspace::counts`).
    pub moved: usize,
    pub not_open: usize,
    /// Auto-apply placed a window of it.
    pub placed: bool,
}

/// Which workspace looks like the one in use, for the desk it was asked about.
pub struct Detected {
    pub sig: String,
    /// None unless exactly one qualifies.
    pub id: Option<String>,
}

enum Job {
    Drift,
    /// Find the one workspace of these whose running apps are all in place.
    Detect {
        sig: String,
        workspaces: Vec<LiveWorkspace>,
    },
    Opened(isize),
    /// This window joined a workspace in use, by id, as a row: put it where the row says,
    /// whether or not auto-apply is on.
    Join(isize, String),
    /// Pin the open windows of the rules that keep an app on top. The windows of these
    /// rules are pinned again even if they were released.
    PinOpen(Vec<workspace::Rule>),
    /// A switch finished, so the windows that opened during it get their turn.
    SwitchEnded,
    /// These windows now hold these rows of the workspace with this stamp key. With
    /// `whole`, no other window holds one of its rows; otherwise none holds these rows.
    Stamp {
        key: u32,
        windows: Vec<(isize, usize)>,
        whole: bool,
    },
    /// The workspace's rows moved: what was row i is row `moves[i]` now, or gone.
    Restamp {
        key: u32,
        moves: Vec<Option<usize>>,
    },
}

/// The workspaces in use, with what placing their windows needs: each screen's own, limited
/// to its screen, and the desk-wide one, limited to the screens it still holds (D786).
static ACTIVE: Mutex<Vec<Arc<LiveWorkspace>>> = Mutex::new(Vec::new());
static RULES: Mutex<Option<Arc<AppRules>>> = Mutex::new(None);
/// "Put apps in place when they open" is on, so the active workspace places what opens.
/// Windows that showed while a switch ran, which no app rule places.
static SWITCH_OWNED: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// The app rules with a pin that the open windows were last looked at for.
static PINNING: Mutex<Vec<workspace::Rule>> = Mutex::new(Vec::new());
/// The rules were taken away for a pause, so the open windows are looked at on resume.
static RESUME: AtomicBool = AtomicBool::new(false);
static AUTO: AtomicBool = AtomicBool::new(false);
static OWNER: AtomicIsize = AtomicIsize::new(0);
/// One per workspace in use, from the last look.
static DRIFT: Mutex<Vec<Drift>> = Mutex::new(Vec::new());
/// Windows an app rule sent to a workspace, by id, for the tray thread to join.
static SENT: Mutex<Vec<(isize, String)>> = Mutex::new(Vec::new());
static DETECTED: Mutex<Option<Detected>> = Mutex::new(None);
static WORKER: OnceLock<Option<Sender<Job>>> = OnceLock::new();

fn rules() -> Option<Arc<AppRules>> {
    RULES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn active() -> Vec<Arc<LiveWorkspace>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The workspaces in use now, maybe none. The seam-wm thread hears whether to watch.
pub fn set_active(owner: isize, lives: Vec<LiveWorkspace>, auto_apply: bool) {
    OWNER.store(owner, Ordering::SeqCst);
    AUTO.store(auto_apply, Ordering::SeqCst);
    let active = !lives.is_empty();
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = lives.into_iter().map(Arc::new).collect();
    crate::wm::workspace(active, auto_apply);
}

/// The workspaces in use, the one in use on the screen the window is on first (D786).
fn first_for(lives: &[Arc<LiveWorkspace>], hwnd: isize) -> Vec<Arc<LiveWorkspace>> {
    let at = winutil::window_rect(HWND(hwnd as *mut _)).map(|r| (r.x + r.w / 2, r.y + r.h / 2));
    let on = |live: &Arc<LiveWorkspace>| at.is_some_and(|(x, y)| live.screens.iter().any(|s| s.bounds.contains(x, y)));
    let (mut here, others): (Vec<_>, Vec<_>) = lives.iter().cloned().partition(on);
    here.extend(others);
    here
}

/// The app rules now, or none. The seam-wm thread hears whether to watch. Open windows
/// get the pins of a new rule or one that gained a pin, and all of them on resume.
pub fn set_rules(rules: Option<AppRules>, standing_by: bool) {
    let any = rules.is_some();
    let pinning: Vec<workspace::Rule> =
        rules.iter().flat_map(|set| &set.rules).filter(|r| r.pin.is_some()).cloned().collect();
    *RULES.lock().unwrap_or_else(|e| e.into_inner()) = rules.map(Arc::new);
    crate::wm::app_rules(any);
    if standing_by {
        RESUME.store(true, Ordering::SeqCst);
        return;
    }
    let before = std::mem::replace(&mut *PINNING.lock().unwrap_or_else(|e| e.into_inner()), pinning.clone());
    let fresh: Vec<workspace::Rule> = pinning.iter().filter(|r| gained(&before, r)).cloned().collect();
    let resumed = RESUME.swap(false, Ordering::SeqCst);
    if !pinning.is_empty() && (resumed || !fresh.is_empty()) {
        send(Job::PinOpen(fresh));
    }
}

/// The rule is new, or has a pin it didn't have.
fn gained(before: &[workspace::Rule], rule: &workspace::Rule) -> bool {
    let bits = |r: &workspace::Rule| r.pin.map_or(0, |p| p.bits());
    let same = |p: &&workspace::Rule| {
        workspace::same_exe(&p.exe, &rule.exe)
            && p.aumid == rule.aumid
            && p.class == rule.class
            && p.title_hint == rule.title_hint
    };
    before.iter().find(same).is_none_or(|p| bits(rule) & !bits(p) != 0)
}

pub fn take_drift() -> Vec<Drift> {
    std::mem::take(&mut *DRIFT.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Look again whether the workspaces in use drifted.
pub fn check_drift() {
    send(Job::Drift);
}

/// A window showed while a switch was running. Called from the seam-wm thread.
pub fn owned_by_switch(hwnd: isize) {
    let mut list = SWITCH_OWNED.lock().unwrap_or_else(|e| e.into_inner());
    // Windows that closed or never settled would otherwise stay here for good.
    list.retain(|h| {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(windows::Win32::Foundation::HWND(*h as *mut _)))
        }
        .as_bool()
    });
    list.push(hwnd);
}

/// A window opened and has settled. Called from the seam-wm thread, which never waits.
pub fn opened(hwnd: isize) {
    send(Job::Opened(hwnd));
}

/// An app rule sends a window to a workspace. Called from the worker, which asks the tray
/// thread to join it.
pub fn send_to(hwnd: isize, id: String) {
    SENT.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd, id));
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_SENT, WPARAM(0), LPARAM(0));
    }
}

pub fn take_sent() -> Vec<(isize, String)> {
    std::mem::take(&mut *SENT.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A window joined workspace `id`, which is in use: place it where its row says.
pub fn join(hwnd: isize, id: &str) {
    send(Job::Join(hwnd, id.to_string()));
}

/// With nothing remembered or chosen at start, find the workspace in use by its windows.
pub fn detect(sig: String, workspaces: Vec<LiveWorkspace>) {
    send(Job::Detect { sig, workspaces });
}

pub fn take_detected() -> Option<Detected> {
    DETECTED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// A switch finished. Called from the tray thread, which never waits.
pub fn switch_ended() {
    send(Job::SwitchEnded);
}

/// Stamp windows a capture saved with their rows, as a switch does. `whole` for a
/// capture of every row, so the workspace's stamps on other windows are stale.
pub fn stamp(key: u32, windows: Vec<(isize, usize)>, whole: bool) {
    send(Job::Stamp { key, windows, whole });
}

/// Move the stamps of a workspace whose rows were reordered, removed or added.
pub fn restamp(key: u32, moves: Vec<Option<usize>>) {
    send(Job::Restamp { key, moves });
}

fn send(job: Job) {
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("seam-live".into()).spawn(move || work(rx));
        spawned.ok().map(|_| tx)
    });
    match worker {
        Some(tx) if tx.send(job).is_ok() => {}
        _ => log::info!("live worker unavailable"),
    }
}

/// Jobs that came in together run as one: the stamps first, then every opened
/// window, the pins of rules for windows already open, then one drift check. Windows that open while a switch runs wait for
/// it to end, and then go through auto-apply like any other. The switch owns them,
/// so no app rule places them.
fn work(jobs: Receiver<Job>) {
    let mut later: Vec<isize> = Vec::new();
    // Waits for a switch to end, like the opened windows.
    let mut pin_open = false;
    let mut pin_fresh: Vec<workspace::Rule> = Vec::new();
    while let Ok(first) = jobs.recv() {
        let batch: Vec<Job> = std::iter::once(first).chain(jobs.try_iter()).collect();
        for job in &batch {
            match job {
                Job::Stamp { key, windows, whole } => stamp_windows(*key, windows, *whole),
                Job::Restamp { key, moves } => restamp_windows(*key, moves),
                Job::Detect { sig, workspaces } => detect_in_use(sig, workspaces),
                _ => {}
            }
        }
        let mut joins: Vec<(isize, String)> = Vec::new();
        for job in &batch {
            match job {
                Job::Opened(hwnd) if !later.contains(hwnd) => later.push(*hwnd),
                Job::Join(hwnd, id) if !joins.iter().any(|(h, _)| h == hwnd) => joins.push((*hwnd, id.clone())),
                Job::PinOpen(fresh) => {
                    pin_open = true;
                    pin_fresh.extend(fresh.iter().cloned());
                }
                _ => {}
            }
        }
        // The switch stamps what it waited for, so only the others are placed after it.
        let opened = if switcher::switching() { Vec::new() } else { std::mem::take(&mut later) };
        let (lives, rules) = (active(), rules());
        let auto = AUTO.load(Ordering::SeqCst);
        // The workspaces a window of whose was placed, by id.
        let mut placed: Vec<String> = Vec::new();
        for hwnd in opened {
            let owned = {
                let mut list = SWITCH_OWNED.lock().unwrap_or_else(|e| e.into_inner());
                let held = list.contains(&hwnd);
                list.retain(|h| *h != hwnd);
                held
            };
            // The workspace's row wins, the one in use where the window opened first; the app
            // rule is for what none has a row for.
            let order = first_for(&lives, hwnd);
            let row = order
                .iter()
                .filter(|_| auto)
                .find_map(|live| switcher::place_opened(live, hwnd).map(|what| (what, live)));
            let here = order.first().map(|l| &l.workspace);
            if let Some((what, live)) = &row {
                log::info!("auto-apply {}: {what}", live.workspace.name);
                rows_refreshed();
                placed.push(live.workspace.id.clone());
            } else if let Some(set) = rules.as_ref().filter(|_| !owned)
                && let Some(what) = switcher::place_by_rule(set, here, hwnd)
            {
                log::info!("app rule {what}");
            } else if !owned {
                // No row or rule claims it, so smart tiling may, on a screen where it is on.
                crate::tiler::opened(hwnd);
            }
        }
        for (hwnd, id) in joins {
            let live = lives.iter().find(|l| l.workspace.id == id);
            if let Some(what) = live.and_then(|live| join_place(live, hwnd)) {
                log::info!("app rule joined {what}");
                placed.push(id);
            }
        }
        if pin_open && !switcher::switching() {
            pin_open = false;
            let owner = lives.first().map(|l| &l.workspace);
            // Taken even with no rules, so a stale list never pins a released window later.
            let fresh = std::mem::take(&mut pin_fresh);
            let pinned = rules.as_ref().map_or(0, |set| switcher::pin_by_rules(set, owner, &fresh));
            if pinned > 0 {
                log::info!("app rules pinned {pinned} open windows");
            }
        }
        if lives.is_empty() {
            continue;
        }
        if !placed.is_empty() || batch.iter().any(|j| matches!(j, Job::Drift)) {
            let drift = |live: &Arc<LiveWorkspace>| {
                let id = live.workspace.id.clone();
                let rows = switcher::status(live);
                let (moved, not_open) = workspace::counts(&rows);
                Drift { placed: placed.contains(&id), id, drifted: workspace::drifted(&rows), moved, not_open }
            };
            *DRIFT.lock().unwrap_or_else(|e| e.into_inner()) = lives.iter().map(drift).collect();
            let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
            unsafe {
                let _ = PostMessageW(Some(owner), WM_APP_DRIFT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Place a window that joined the workspace in use where its row says, ignoring auto-apply.
/// It carries the rule's stamp or its new row's, which `place_opened` would stop at, so the
/// stamp is lifted for that and put back if no free row takes the window (D776).
fn join_place(live: &LiveWorkspace, hwnd: isize) -> Option<String> {
    if switcher::switching() {
        log::info!("app rule: a window joined while a switch ran, so it stays");
        return None;
    }
    let h = HWND(hwnd as *mut _);
    let before = winutil::ws_stamp(h);
    winutil::clear_ws_stamp(h);
    let placed = switcher::place_opened(live, hwnd);
    if placed.is_some() {
        rows_refreshed();
    }
    if placed.is_none() {
        if let Some((key, row)) = before {
            winutil::set_ws_stamp(h, key, row);
        }
        log::info!("app rule: no free row of {} for a window of the app, so it stays", live.workspace.name);
    }
    placed
}

/// A placed window may have given its row a newer exe or an AUMID, which the tray saves.
fn rows_refreshed() {
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(owner), switcher::WM_APP_ROWS_REFRESHED, WPARAM(0), LPARAM(0));
    }
}

fn detect_in_use(sig: &str, workspaces: &[LiveWorkspace]) {
    let fits: Vec<&LiveWorkspace> =
        workspaces.iter().filter(|live| workspace::all_in_place(&switcher::status(live))).collect();
    let id = match fits[..] {
        [one] => Some(one.workspace.id.clone()),
        _ => None,
    };
    log::info!("workspace in use at start: {} of {} have every running app in place", fits.len(), workspaces.len());
    *DETECTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Detected { sig: sig.to_string(), id });
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_DETECTED, WPARAM(0), LPARAM(0));
    }
}

/// Every top-level window with this workspace's stamp, and its row.
fn stamped(key: u32) -> impl Iterator<Item = (HWND, usize)> {
    let stamps = winutil::top_level_windows().into_iter().map(|h| (h, winutil::ws_stamp(h)));
    stamps.filter_map(move |(h, stamp)| stamp.filter(|(k, _)| *k == key).map(|(_, row)| (h, row)))
}

fn stamp_windows(key: u32, windows: &[(isize, usize)], whole: bool) {
    let stale = |(h, row): &(HWND, usize)| {
        let ours = windows.iter().any(|(w, _)| *w == h.0 as isize);
        !ours && (whole || windows.iter().any(|(_, r)| r == row))
    };
    for (h, _) in stamped(key).filter(stale) {
        winutil::clear_ws_stamp(h);
    }
    for (hwnd, row) in windows {
        winutil::set_ws_stamp(HWND(*hwnd as *mut _), key, *row);
    }
}

fn restamp_windows(key: u32, moves: &[Option<usize>]) {
    let (mut moved, mut cleared) = (0, 0);
    for (h, row) in stamped(key) {
        match moves.get(row).copied().flatten() {
            Some(to) if to == row => {}
            Some(to) => {
                winutil::set_ws_stamp(h, key, to);
                moved += 1;
            }
            None => {
                winutil::clear_ws_stamp(h);
                cleared += 1;
            }
        }
    }
    log::info!("workspace rows changed: {moved} stamps moved, {cleared} cleared");
}

/// Answer `workspace.show_row`: find the row's window on a worker of its own, then hand it to
/// the tray thread (`owner`), which restores it and brings it to the front.
pub fn answer_show_row(live: LiveWorkspace, row: usize, owner: isize, reply: Sender<Reply>) {
    let spawned = std::thread::Builder::new().name("seam-show-row".into()).spawn({
        let reply = reply.clone();
        move || match switcher::row_window(&live, row) {
            Some(hwnd) => {
                let _ = reply.send(Ok(json!({ "ok": true })));
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(owner as *mut _)), WM_APP_SHOW_ROW, WPARAM(hwnd as usize), LPARAM(0));
                }
            }
            None => {
                let _ = reply.send(Err(seam::api::RpcError::new(seam::api::NOT_FOUND, "That window isn't open")));
            }
        }
    });
    if spawned.is_err() {
        let _ = reply.send(Err(seam::api::RpcError::new(seam::api::BUSY, "Couldn't check the windows")));
    }
}

/// Answer `workspace.status` from a worker of its own, so a slow app holds up nobody.
pub fn answer_status(live: LiveWorkspace, reply: Sender<Reply>) {
    let spawned = std::thread::Builder::new().name("seam-status".into()).spawn({
        let reply = reply.clone();
        move || {
            let rows = switcher::status(&live);
            let _ = reply.send(Ok(json!(rows)));
        }
    });
    if spawned.is_err() {
        let _ = reply.send(Err(seam::api::RpcError::new(seam::api::BUSY, "Couldn't check the windows")));
    }
}
