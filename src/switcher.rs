//! Workspaces on the tray's side: capture the windows on screen, and switch to
//! a saved set. Both run on worker threads and post one message back. Nothing
//! here waits on another app from the main thread, and every call that could
//! wait on a hung app is the asynchronous one (`ShowWindowAsync`, `PostMessageW`,
//! `SWP_ASYNCWINDOWPOS`) or is skipped for a window that has stopped answering.

use crate::log;
use crate::places;
use crate::wincontrol;
use crate::wm::Pinned;
use seam::api::PinKind;
use seam::classify::{Verdict, WindowFacts, classify};
use seam::config::WindowSize;
use seam::desk;
use seam::stack;
use seam::winutil;
use seam::workspace::report::{CANCELLED, OTHER_DESKTOP, RUNS_IN_BACKGROUND, TOOK_TOO_LONG};
use seam::workspace::{
    self, Bound, Candidate, Item, OTHER_SCREEN, OpenWith, OtherWindows, Pin, Place, Refresh, RowAction, RowState,
    RowStatus, Rule, SCREEN_GONE, SESSION_ID, Shown, Target, WinState, Workspace,
};
use seam::zones::{self, Rect, ZoneLayout};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx,
};
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::UI::Shell::{
    IShellItem, IVirtualDesktopManager, SHCreateItemFromParsingName, ShellExecuteW, VirtualDesktopManager,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

mod bind;
mod capture;
mod close;
mod launch;
mod place;
mod refresh;
mod rows;
mod rules;
mod run;
mod stages;
mod startup;

use bind::{bind, bindings, bound_windows, match_reached, match_rows, unbind};
use launch::{earlier_launch, launch, launch_key, note_launch, place_kind};
use place::{destination, in_place, now_of, place_all, restack, to_focus};
use refresh::{keep, refresh_matched, refresh_of};
use rows::move_opened;
use run::pin_again;
use run::{begin_starting, end_starting, note_waiting, stopped};
use stages::{catch, place_rules, run_stages, usable_place};

pub use bind::{bind_rows, capture_bindings, forget_edited, keep_bindings, know_item_rows, rebind};
pub use capture::{
    CaptureJob, Captured, capture, capture_added, capture_session, capture_window, take_added, take_captured,
    take_session, wait_session,
};
pub use close::{CloseJob, Done, Entry, Owned, Verb, restore, start as start_close, take_done};
pub use refresh::take_refreshed;
pub use rows::{LiveWorkspace, place_opened, row_window, status};
pub use rules::{AppRules, closed_name, pin_by_rules, place_by_rule, reopen};
pub use run::{
    Skip, Starting, SwitchJob, Switched, cancel, outside, switch, switching, take_starting, take_switched, waiting,
};

/// A worker finished a switch.
pub const WM_APP_SWITCHED: u32 = WM_APP + 16;
/// A switch begins starting apps.
pub const WM_APP_SWITCH_STARTING: u32 = WM_APP + 43;
/// A switch is done starting apps. Its generation is in `wparam`.
pub const WM_APP_SWITCH_STARTED: u32 = WM_APP + 44;
/// A worker finished closing or minimizing a workspace's windows.
pub const WM_APP_CLOSED: u32 = WM_APP + 42;
/// A worker finished a capture.
pub const WM_APP_CAPTURED: u32 = WM_APP + 17;
/// Auto-apply matched a row to a window whose exe or AUMID the row doesn't have yet.
pub const WM_APP_ROWS_REFRESHED: u32 = WM_APP + 55;
/// A worker finished capturing the last session.
pub const WM_APP_SESSION: u32 = WM_APP + 25;

/// How long a started app gets to show its window.
const LAUNCH_WAIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(250);
/// While a switch waits for windows, how often it looks for itself, for an app
/// whose window shows without the event (or before it has a title).
const LAUNCH_POLL: Duration = Duration::from_secs(1);
/// How often a switch that starts apps looks whether it was cancelled while it waits.
const CANCEL_LOOK: Duration = Duration::from_millis(100);
/// How often an arranging switch looks for windows that have appeared.
const ARRANGE_POLL: Duration = Duration::from_millis(500);
/// Time for an app to react to a move before the next step.
const SETTLE: Duration = Duration::from_millis(120);
/// A window this close to where it was put counts as there.
const CLOSE_ENOUGH: i32 = 4;
/// A free place whose saved fractions come within this share of its size at
/// capture is on the screen it was captured on.
const SAME_SIZE: f32 = 0.1;
/// The gap slider's end, as in the snapping.
const MAX_GAP: u32 = 32;

/// A connected screen and its zones, as the tray knows them.
pub struct Screen {
    pub id: String,
    /// Line Up number.
    pub number: usize,
    pub bounds: Rect,
    pub layout: Option<ZoneLayout>,
    /// Physical pixels per inch from EDID, 0 when the screen doesn't report its size.
    pub raw_dpi: f64,
}

/// A screen with its work area and zones in pixels, worked out when a job runs so a moved taskbar counts.
/// `work` has no margins: workspaces' rects are fractions of it, and a maximized window fills it.
struct Geo {
    id: String,
    number: usize,
    bounds: Rect,
    work: Rect,
    dpi: u32,
    raw_dpi: f64,
    zones: Vec<Rect>,
}

fn geometry(screens: &[Screen], gap: u32) -> Vec<Geo> {
    let placed = screens.iter().filter_map(|s| {
        let (work, dpi) = winutil::work_area_full(s.bounds)?;
        let (inset, _) = winutil::work_area(s.bounds)?;
        let gap = (gap.min(MAX_GAP) as f32 * dpi as f32 / 96.0).round() as i32;
        let zones = s.layout.as_ref().map(|l| zones::rects(&l.tree, inset, gap)).unwrap_or_default();
        Some(Geo { id: s.id.clone(), number: s.number, bounds: s.bounds, work, dpi, raw_dpi: s.raw_dpi, zones })
    });
    placed.collect()
}

fn hwnd_of(key: isize) -> HWND {
    HWND(key as *mut _)
}

fn centre(r: Rect) -> (i32, i32) {
    (r.x + r.w / 2, r.y + r.h / 2)
}

/// The middle of a window, or of where a minimized one restores to.
fn screen_point(h: HWND) -> Option<(i32, i32)> {
    let rect = if winutil::is_minimized(h) { winutil::normal_rect(h) } else { winutil::visible_rect(h) };
    rect.map(centre)
}

/// The windows other screens' workspaces hold: each stamped by the workspace in use on the
/// screen it is on. `holders` are those screens' bounds with that workspace's stamp key.
/// Reads only window properties and rects, so it never waits on an app.
pub fn held_windows(holders: &[(Rect, u32)]) -> HashSet<isize> {
    if holders.is_empty() {
        return HashSet::new();
    }
    let stamped = winutil::top_level_windows().into_iter().filter_map(|h| {
        let (key, _) = winutil::ws_stamp(h)?;
        Some((h.0 as isize, Some(key), screen_point(h)?))
    });
    workspace::held(&stamped.collect::<Vec<_>>(), holders)
}

/// Windows for COM calls (the property store, `ShellExecuteW`) on a worker.
struct Com;

impl Com {
    fn enter() -> Com {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// A capturable window, with what the matcher and the placement need to know.
struct Seen {
    cand: Candidate,
    elevated: bool,
    /// `Seam_pin` bits. A sticky window is never moved, minimized or closed by a
    /// switch (D106), and with pins staying neither is one pinned on top.
    pin: usize,
}

/// A window a switch leaves alone: sticky, or pinned on top while pins stay.
fn stays(pin: usize, pins_stay: bool) -> bool {
    pin & winutil::PIN_STICKY != 0 || (pins_stay && pin & winutil::PIN_TOP != 0)
}

/// What a capture or a switch knows about a process, read once per process ID.
/// A window's own AUMID isn't here: windows of one process can have different ones (PWAs).
struct Proc {
    path: Option<String>,
    elevated: bool,
    /// The process's own AUMID, read when a window has none.
    app_id: OnceCell<Option<String>>,
}

impl Proc {
    fn app_id_of(&self, h: HWND) -> Option<String> {
        winutil::app_id(h, || self.app_id.get_or_init(|| winutil::process_aumid(winutil::process_id(h))).clone())
    }
}

type Procs = HashMap<u32, Proc>;

fn proc_of(procs: &mut Procs, pid: u32) -> &Proc {
    procs.entry(pid).or_insert_with(|| Proc {
        path: winutil::exe_path_of(pid),
        elevated: winutil::elevated_over_us(pid),
        app_id: OnceCell::new(),
    })
}

/// Whether an app with no window still runs, as one closed to the tray does. The
/// process list is read once, when first needed, and paths come from `Procs`.
#[derive(Default)]
struct Background {
    running: Option<Vec<(u32, String)>>,
    families: HashMap<u32, Option<String>>,
}

impl Background {
    /// A process runs the rule's program, or for a Store app, belongs to its package.
    fn runs(&mut self, rule: &Rule, procs: &mut Procs) -> bool {
        let Background { running, families } = self;
        let running = running.get_or_insert_with(winutil::processes);
        let name = winutil::file_name(&rule.exe);
        let mut same_exe =
            |pid: u32| proc_of(procs, pid).path.as_deref().is_some_and(|path| workspace::same_exe(path, &rule.exe));
        if !rule.exe.is_empty() && running.iter().any(|(pid, n)| *n == name && same_exe(*pid)) {
            return true;
        }
        let Some((family, _)) = rule.aumid.as_deref().and_then(|a| a.split_once('!')) else { return false };
        running.iter().any(|(pid, _)| {
            let of = families.entry(*pid).or_insert_with(|| winutil::package_family_of(*pid));
            of.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(family))
        })
    }
}

/// The windows a workspace may use, topmost first. Seam's own are never among them.
fn snapshot(procs: &mut Procs) -> Vec<Seen> {
    snapshot_with(&[], procs, &mut |_, _| {})
}

/// `snapshot`, leaving out the apps in `exclude` (lower-case exe names) and telling
/// `skip` why each other window was left out. The window's own facts decide first,
/// so only windows that pass them open their process.
fn snapshot_with(exclude: &[String], procs: &mut Procs, skip: &mut dyn FnMut(&'static str, &WindowFacts)) -> Vec<Seen> {
    let mut seen = Vec::new();
    for h in winutil::top_level_windows() {
        let z = seen.len();
        seen.extend(seen_of(h, z, exclude, procs, skip));
    }
    seen
}

/// The app windows on the other virtual desktops, which `snapshot` leaves out: the shell cloaks
/// them, and the desktop manager says they are elsewhere.
fn on_other_desktops(procs: &mut Procs) -> Vec<Candidate> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let manager: Option<IVirtualDesktopManager> =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
    let away = |h: HWND| {
        let manager = manager.as_ref()?;
        unsafe { manager.IsWindowOnCurrentVirtualDesktop(h) }.ok().map(|here| !here.as_bool())
    };
    let mut found = Vec::new();
    for h in winutil::top_level_windows() {
        if winutil::is_cloaked(h) && away(h) == Some(true) {
            let mut facts = winutil::window_facts(h, std::process::id());
            facts.cloaked = false;
            found.extend(seen_as(h, facts, found.len(), &[], procs, &mut |_, _| {}).map(|s| s.cand));
        }
    }
    drop(manager);
    if com {
        unsafe { CoUninitialize() };
    }
    found
}

/// One window as a snapshot sees it, or `None` if it isn't a real app window.
fn seen_of(
    h: HWND,
    z: usize,
    exclude: &[String],
    procs: &mut Procs,
    skip: &mut dyn FnMut(&'static str, &WindowFacts),
) -> Option<Seen> {
    seen_as(h, winutil::window_facts(h, std::process::id()), z, exclude, procs, skip)
}

/// `seen_of`, from facts read already.
fn seen_as(
    h: HWND,
    mut facts: WindowFacts,
    z: usize,
    exclude: &[String],
    procs: &mut Procs,
    skip: &mut dyn FnMut(&'static str, &WindowFacts),
) -> Option<Seen> {
    let excluded = |name: &str| exclude.iter().any(|x| x == name);
    if let Verdict::Skip(why) = classify(&facts, &excluded) {
        skip(why, &facts);
        return None;
    }
    let proc = proc_of(procs, winutil::process_id(h));
    let Some(exe) = proc.path.clone().and_then(|path| winutil::exe_path_from(h, path)) else {
        skip("no exe", &facts);
        return None;
    };
    facts.exe_name = winutil::file_name(&exe);
    if let Verdict::Skip(why) = classify(&facts, &excluded) {
        skip(why, &facts);
        return None;
    }
    let (elevated, aumid) = (proc.elevated, proc.app_id_of(h));
    let cand = Candidate { hwnd: h.0 as isize, exe, aumid, class: facts.class, title: winutil::title(h), z };
    Some(Seen { cand, elevated, pin: winutil::pin_bits(h) })
}

/// How the window is shown now.
fn shown_of(h: HWND) -> Shown {
    if winutil::is_minimized(h) {
        Shown::Minimized
    } else if winutil::is_maximized(h) {
        Shown::Maximized
    } else if winutil::is_full_screen(h) {
        Shown::Fullscreen
    } else {
        Shown::Normal
    }
}

/// What to call an app in a message: its exe's name, or failing that its window title.
fn app_name(rule: &Rule) -> String {
    workspace::report::app_name(&rule.exe, &rule.title_hint)
}

/// Where a window goes, and how it's shown there.
enum Kind {
    /// Shown normally, its visible frame on the rect.
    Rect(Rect),
    Max {
        work: Rect,
        normal: Option<Rect>,
    },
    /// Minimized, restoring onto the rect later.
    Min(Rect),
    /// Borderless on the whole screen.
    Full(Rect),
}

/// A matched window as it is now, read once before planning.
struct Now {
    window: Rect,
    /// The visible frame, or for a minimized window the frame it restores to.
    frame: Rect,
    shown: Shown,
    resizable: bool,
}

/// A window's screen and place, and what to log when it's moved there.
type Planned<'g> = (&'g Geo, Kind, Option<String>);

/// One window on its way to its place.
struct Move {
    hwnd: isize,
    /// The row it belongs to, for the problem it may report.
    row: Option<usize>,
    app: String,
    kind: Kind,
    /// How it's shown before the move.
    was: Shown,
    /// It's going to another screen, which a maximized window can't do in one step.
    on_screen: bool,
    /// The screen it's going to has another DPI, so it takes a Move step first (D8).
    crosses: bool,
    /// The DPI of the screen it's going to.
    dpi: u32,
    before: Rect,
}

/// How the switch is going, for the log and the event.
#[derive(Default)]
struct Tally {
    skipped: Vec<Skip>,
    /// The user stopped the switch while it started apps (D714).
    cancelled: bool,
    placed: usize,
    moves: usize,
    in_place: usize,
    plan: Duration,
    /// The windows shown on screen after placing, for the stacking and the focus.
    stack: Vec<Stacked>,
}

/// A window the switch shows, with where it stood at capture.
struct Stacked {
    hwnd: isize,
    /// The rule's stacking, 0 the topmost.
    z: u32,
    /// Its stacking now, if the first snapshot saw it.
    now: Option<usize>,
    focused: bool,
}

/// What every step of a switch reads.
struct Run<'a> {
    /// The tray's window, which hears when the start phase begins and ends.
    owner: isize,
    ws: &'a Workspace,
    geos: Vec<Geo>,
    pins_stay: bool,
    size_mode: WindowSize,
    cancelled: &'a dyn Fn() -> bool,
    /// The `Seam_ws` key the matched windows are stamped with. The last session stamps none.
    stamp: Option<u32>,
    /// Apps started open on their row's folder or page.
    places: bool,
    /// Snap back: windows already open are moved whatever the workspace says.
    put_back: bool,
    /// Another app asked for the switch: no startup command runs.
    other_app: bool,
    /// Each row's remembered window as the switch began, `None` for a row without a
    /// place (D336).
    bound: Vec<Option<Bound>>,
    /// Screens another workspace holds: the rows there take no part.
    away: &'a [String],
    /// Windows another screen's workspace holds, never claimed (D783).
    held: &'a HashSet<isize>,
    /// Sign-in asked for the switch: when Seam started.
    signed_in: Option<Instant>,
}

impl Run<'_> {
    /// The row is on a screen this switch reaches: its workspace's, and not one another holds.
    fn reaches(&self, rule: &Rule) -> bool {
        workspace::in_scope(rule, self.ws.scope.as_deref()) && !self.away.contains(&rule.monitor)
    }

    /// What the switch does with row `i`, given the window it found.
    fn action(&self, i: usize, found: Option<isize>) -> RowAction {
        let (ws, rule) = (self.ws, &self.ws.windows[i]);
        if self.away.contains(&rule.monitor) {
            return RowAction::Leave;
        }
        workspace::row_action(rule, found, ws.open_windows, self.put_back, ws.scope.as_deref())
    }
}

/// The apps a switch has started.
#[derive(Default)]
struct Starts {
    /// Started by this switch.
    launched: usize,
    /// Rows started by this switch or a replaced one.
    started: Vec<usize>,
    /// Rows still waiting for their window, and since when.
    waiting: Vec<(usize, Instant)>,
    /// A replaced switch's launches this one took over.
    reused: Vec<usize>,
}

/// What a switch waiting for windows reads and changes.
struct Waits<'a> {
    found: &'a mut Vec<Option<isize>>,
    known: &'a mut Vec<Candidate>,
    procs: &'a mut Procs,
    seen: &'a [Seen],
}
