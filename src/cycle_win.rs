//! Same-app window cycling, the Win32 side: reads the windows and activates the one the rules
//! pick (`seam::cycle`). Each press runs on a thread of its own, so a slow app never holds
//! the tray up, and the presses wait for each other so a run of them keeps its order.

use crate::log;
use crate::wincontrol;
use seam::classify::{Verdict, classify};
use seam::cycle::{self, Facts, Rules, Session};
use seam::winutil;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_SHELL, DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetAncestor, GetForegroundWindow, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SW_RESTORE,
    ShowWindowAsync, WM_APP,
};

/// The cycle left out windows of an app that runs as administrator, which the tray says once.
pub const WM_APP_CYCLE_SKIPPED: u32 = WM_APP + 58;

/// The run of presses so far. Held for a whole press, which keeps the presses in order.
static RUN: Mutex<Option<Session>> = Mutex::new(None);
/// The app `WM_APP_CYCLE_SKIPPED` is about, for the tray to name.
static SKIPPED_APP: Mutex<Option<String>> = Mutex::new(None);
/// The apps already said so for, by exe path.
static WARNED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static EPOCH: OnceLock<Instant> = OnceLock::new();

const WS_EX_TOPMOST_BIT: u32 = 0x0000_0008;

/// One press.
pub struct Job {
    /// The tray's window, which hears of skipped windows.
    pub owner: isize,
    pub back: bool,
    pub rules: Rules,
    /// The `Seam_ws` keys of the workspaces that aren't in use.
    pub idle_workspaces: Vec<u32>,
}

/// The app the last `WM_APP_CYCLE_SKIPPED` named, once.
pub fn take_skipped_app() -> Option<String> {
    SKIPPED_APP.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Go to the next window of the app in front, or the previous one.
pub fn start(job: Job) {
    let now = EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if let Err(e) = std::thread::Builder::new().name("seam-cycle".into()).spawn(move || run(job, now)) {
        log::info!("cycle: no thread to run on: {e}");
    }
}

fn hwnd_of(id: isize) -> HWND {
    HWND(id as *mut _)
}

fn run(job: Job, now: u64) {
    walk(&job, now, &mut RUN.lock().unwrap_or_else(|e| e.into_inner()));
}

fn walk(job: &Job, now: u64, held: &mut Option<Session>) {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let front = unsafe { GetForegroundWindow() };
    let root = unsafe { GetAncestor(front, GA_ROOTOWNER) };
    let focused = if root.is_invalid() { front } else { root }.0 as isize;
    let alive = |id: isize| unsafe { IsWindow(Some(hwnd_of(id))) }.as_bool();
    let fresh = || {
        let windows = gather(&job.idle_workspaces);
        if cycle::leaves_out_administrator(&windows, focused) {
            say_so(job, focused);
        }
        cycle::order(&windows, focused, &job.rules)
    };
    match cycle::press(held.take(), (focused, job.back, now), alive, fresh) {
        Some(session) => {
            let target = hwnd_of(session.on());
            go(target);
            *held = Some(if reached(target) { session } else { session.refused() });
        }
        None => log::info!("cycle: no other window of this app to go to"),
    }
    if com {
        unsafe { CoUninitialize() };
    }
}

/// Whether the window took the focus, given a moment for Windows to move it.
fn reached(target: HWND) -> bool {
    for _ in 0..5 {
        let front = unsafe { GetForegroundWindow() };
        let root = unsafe { GetAncestor(front, GA_ROOTOWNER) };
        if (if root.is_invalid() { front } else { root }) == target {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    false
}

/// Restore the window if it is minimized and give it the focus, as the overview does.
fn go(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
    }
    wincontrol::focus(h, true);
}

/// Say once per app per run that its administrator windows are left out, because Windows
/// won't let Seam give them the focus.
fn say_so(job: &Job, focused: isize) {
    let h = hwnd_of(focused);
    let path = winutil::exe_path_of(winutil::process_id(h)).unwrap_or_default();
    log::info!("cycle: a window of this app runs as administrator, so it is left out");
    let first = WARNED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(path);
    if first {
        *SKIPPED_APP.lock().unwrap_or_else(|e| e.into_inner()) = winutil::app_name(h);
        unsafe {
            let _ = PostMessageW(Some(hwnd_of(job.owner)), WM_APP_CYCLE_SKIPPED, WPARAM(0), LPARAM(0));
        }
    }
}

/// Whether the shell cloaked the window, as it does one on another virtual desktop.
fn shell_cloaked(h: HWND) -> bool {
    let mut v: u32 = 0;
    let read = unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4) };
    read.is_ok() && v & DWM_CLOAKED_SHELL != 0
}

/// The app windows on every virtual desktop, most recently used first: the rules are the
/// capture's, so only real app windows with a taskbar button count, never Seam's own. One on
/// another desktop is listed, and going to it takes Windows there. Z-order stands for the use
/// order, except that topmost windows come last: their band would put a pinned window first.
fn gather(idle_workspaces: &[u32]) -> Vec<Facts> {
    let own = std::process::id();
    let manager: Option<IVirtualDesktopManager> =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
    let mut paths: HashMap<u32, Option<String>> = HashMap::new();
    let mut elevated: HashMap<u32, bool> = HashMap::new();
    let mut out = Vec::new();
    let mut topmost = Vec::new();
    for h in winutil::top_level_windows() {
        if !unsafe { IsWindowVisible(h) }.as_bool() {
            continue;
        }
        let mut facts = winutil::window_facts_quiet(h, own);
        if !facts.visible {
            continue;
        }
        if facts.cloaked {
            // Only the shell's cloak of a window on another desktop counts.
            let away = manager
                .as_ref()
                .is_some_and(|m| unsafe { m.IsWindowOnCurrentVirtualDesktop(h) }.is_ok_and(|on| !on.as_bool()));
            if !(away && shell_cloaked(h)) {
                continue;
            }
            facts.cloaked = false;
        }
        if classify(&facts, &|_| false) != Verdict::Capture {
            continue;
        }
        let pid = winutil::process_id(h);
        let path = paths.entry(pid).or_insert_with(|| winutil::exe_path_of(pid)).clone();
        let Some(path) = path.and_then(|p| winutil::exe_path_from(h, p)) else { continue };
        facts.exe_name = winutil::file_name(&path);
        if classify(&facts, &|_| false) != Verdict::Capture {
            continue;
        }
        let administrator = *elevated.entry(pid).or_insert_with(|| winutil::elevated_over_us(pid));
        let list = if facts.ex_style & WS_EX_TOPMOST_BIT != 0 { &mut topmost } else { &mut out };
        list.push(Facts {
            id: h.0 as isize,
            app: path.to_lowercase(),
            minimized: facts.minimized,
            other_workspace: winutil::ws_stamp(h).is_some_and(|(key, _)| idle_workspaces.contains(&key)),
            administrator,
            responsive: !winutil::is_hung(h),
        });
    }
    out.extend(topmost);
    out
}
