//! Zone snapping: drag a window with the show key held and it lands in a zone.
//! It runs on the tray's main thread from a WinEvent hook and a 16 ms timer
//! that lives only while a window is being dragged. Nothing here touches the
//! mouse hook (D7).

use crate::tray::WM_APP_WINDOWS_CHANGED;
use crate::{dividers, dragkeys, log, minsize, overlay, wincontrol, zone_paint};
use seam::config::{Config, WindowSize, ZoneSettings};
use seam::desk::{self, Mon};
use seam::geom;
use seam::groups::Side;
use seam::margins::Margins;
use seam::winutil::{self, work_area};
use seam::zones::{self, Rect, ZoneLayout};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "refit.rs"]
mod refit;

#[path = "edges.rs"]
mod edges;

pub(crate) use edges::Member;
#[path = "adhoc.rs"]
mod adhoc;
mod drag;
mod glide;
mod overview;
mod placing;
mod stacks;
#[path = "steer.rs"]
mod steer;
#[path = "swap.rs"]
mod swap;
mod sync;
mod tiled;

pub use adhoc::{adhoc_area, adhoc_dragged, fit, is_adhoc};
pub use overview::{overview_place, overview_targets};
pub use refit::{WM_APP_REFIT, WM_APP_REFIT_DONE, display_changed, found as refit_found, line_up_ended, switch_ended};
pub use stacks::{
    StackInfo, WM_APP_STACKS, WM_APP_STACKS_FOUND, cycle as stack_cycle, rebuild as rebuild_stacks, set as stack_set,
    stacks, stacks_found, take_joined,
};
pub use swap::{WM_APP_SWAP_LOOK, look_ready};
pub use tiled::{
    FreeUndo, Turned, is_tiled, on_strip, take_tiling_capped, take_tiling_refused, tiled, tiled_dragged, tiled_layout,
    tiling_can_unfree, tiling_column, tiling_desktop, tiling_events, tiling_fill, tiling_float, tiling_free,
    tiling_free_for_quit, tiling_from_now_on, tiling_pins, tiling_reset, tiling_restore, tiling_resync, tiling_rotate,
    tiling_scroll, tiling_switch_ended, tiling_trade, tiling_undrop, tiling_unfree, tiling_unpark_for_quit,
    tiling_unsplit, tiling_unstrand,
};

/// A window the tray couldn't move, probably because it runs as administrator.
pub const WM_APP_SNAP_BLOCKED: u32 = WM_APP + 14;
/// The app `WM_APP_SNAP_BLOCKED` is about, for the tray to name.
static BLOCKED_APP: Mutex<Option<String>> = Mutex::new(None);

/// The app the last `WM_APP_SNAP_BLOCKED` named, once.
pub fn take_blocked_app() -> Option<String> {
    BLOCKED_APP.lock().unwrap_or_else(|e| e.into_inner()).take()
}
const TICK_MS: u32 = 16;
/// How long an app has to say a drag is over once the button is up.
const DROP_WAIT: Duration = Duration::from_millis(300);
/// Time for an app to react to a move before the next step.
const SETTLE_MS: u32 = 120;
const MAX_SNAPPED: usize = 256;
/// A window this close to where it was put still counts as snapped.
const CLOSE_ENOUGH: i32 = 4;
/// The gap slider's end. A stored gap past it is cut back when used.
const MAX_GAP: u32 = 32;
/// Times a placement is tried again when the app hadn't finished reacting.
const MAX_RETRIES: u8 = 2;

/// Width, height and monitor DPI of a window before it was snapped.
type Old = (i32, i32, u32);

#[derive(PartialEq)]
struct Screen {
    id: String,
    bounds: Rect,
    layout: Option<ZoneLayout>,
    /// The layout saved for it, which `layout` replaces while it is tiled.
    own: Option<ZoneLayout>,
    /// Physical pixels per inch from EDID, 0 when the screen doesn't report its size.
    raw_dpi: f64,
    /// Its margins, which the work area is shrunk by. They are in `seam::margins` for every
    /// lookup; here so a change of them counts as a change of the screens.
    margins: Margins,
}

/// A screen's zones in pixels, worked out when they're needed so a moved taskbar counts.
struct Placed {
    id: String,
    bounds: Rect,
    work: Rect,
    dpi: u32,
    /// With no gap, so every point of the work area is in a zone.
    cells: Vec<Rect>,
    zones: Vec<Rect>,
}

/// What the overlay shows: a screen, the zones lit on it, and the part of them the
/// drag's keys give the window, on which side.
#[derive(Clone, Copy, PartialEq)]
struct View {
    screen: usize,
    hit: Option<(usize, usize)>,
    cut: Option<(dragkeys::Part, Side)>,
}

/// A drag is only a move once the window has moved without changing size.
/// Until then it could still be an edge resize, which zones leave alone.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Waiting,
    Moving,
    Resizing,
}

struct Drag {
    hwnd: isize,
    phase: Phase,
    /// The window's rect when the drag began.
    start: Rect,
    /// Its visible frame then, for keeping its size (§11.4).
    frame: Option<Rect>,
    was_maximized: bool,
    /// The window carried a zone stamp when the drag began.
    stamped: bool,
    /// The screen and zones it was snapped to when the drag began.
    old_zone: Option<(String, usize, usize)>,
    /// What the window's snapped entry said when the drag began, if it was snapped.
    /// Its old size is given back at the drop, or carried to the next zone.
    was_snapped: Option<Option<Old>>,
    /// The main mouse button, if it was down when the drag began. A drag started
    /// from the keyboard has none, so it can't be told it ended.
    button: Option<VIRTUAL_KEY>,
    /// When it was first seen up, while the app hasn't ended the drag.
    button_up: Option<Instant>,
    geometry: Vec<Placed>,
    /// The zone Span started from.
    anchor: Option<(usize, usize)>,
    shown: Option<View>,
    timer: usize,
    /// The windows that follow its edges, when it's a window in a group of zones.
    edges: Option<edges::Edges>,
    /// What the keys pressed during the drag chose.
    keys: dragkeys::Steer,
    /// Pause to snap: where the pointer came to rest, where it was last tick, and since when.
    rest: Option<(POINT, POINT, Instant)>,
    /// The other windows a drop could swap with, topmost first, and where each was
    /// when the drag began: one look at the windows, for every preview.
    others: Vec<(isize, Rect)>,
    /// `others` was read, the first time zones showed.
    looked: bool,
    /// The worker's look at the windows, with its generation, asked for with the drag and
    /// taken once it is there.
    ahead: Option<(u64, swap::Ahead)>,
    /// Zones were painted without the look, so the worker's post paints them again.
    bare: bool,
    /// Moves posted at drag start, and where to, as they may not have landed yet.
    landed: Vec<(isize, Rect)>,
    /// The pointer rested, so zones show as if the show key were held.
    paused: bool,
    /// The window edge the pointer is on, while that is what a drop does.
    beside: Option<adhoc::Beside>,
    /// The last edge looked at, and what a drop there would show, if anything.
    tried: Option<(adhoc::Beside, Option<usize>, Option<Option<View>>)>,
    /// Windows looked at as targets, and whether Seam may move each.
    allowed: Vec<(isize, bool)>,
    /// It began in `altdrag`, from anywhere in the window.
    alt: bool,
    /// The ad-hoc group it left once the drag was a move, to go back if it ends where it began.
    left: Option<adhoc::Left>,
}

struct Snapped {
    /// Size and DPI before snapping, for "restore size". None for a maximized window.
    old: Option<Old>,
    screen: String,
    from: usize,
    to: usize,
    at: Rect,
}

enum Step {
    Restore,
    Move,
    Fit,
    /// To its place over a moment, in place of the first fit.
    Glide,
    Verify,
}

/// A placement waiting on the app between steps.
struct Pending {
    hwnd: isize,
    target: Rect,
    before: Rect,
    steps: VecDeque<Step>,
    retries: u8,
    /// A re-fit after a display change: say nothing if the window doesn't move.
    quiet: bool,
    /// Maximize it once it has landed (Undo of a window that was maximized).
    maximize: bool,
    timer: usize,
}

#[derive(Default)]
struct Engine {
    owner: isize,
    enabled: bool,
    /// Another window manager has the windows, and why Seam steps aside (D110).
    aside: Option<String>,
    /// Seam is paused or a full-screen app is in front (D390): no drag snapping, zones or handles.
    standing_by: bool,
    settings: ZoneSettings,
    /// Lower case. Shared, so a worker can hold it without a copy.
    exclude: std::sync::Arc<[String]>,
    /// The size a free drag to another screen gives the window: Windows' own unless
    /// "Also when I drag a window to another screen" is on and nothing steps aside.
    drag_size: WindowSize,
    /// The keys held for dragging from anywhere in a window, for the whole drag, or none when that is off.
    alt_keys: Vec<VIRTUAL_KEY>,
    screens: Vec<Screen>,
    hook: Option<HWINEVENTHOOK>,
    drag: Option<Drag>,
    snapped: HashMap<isize, Snapped>,
    /// The placements under way, one for each window at most.
    pending: Vec<Pending>,
    /// Exe paths already told about this run.
    warned: HashSet<String>,
    refit: refit::Refit,
    /// Window control's moves that wait for a drag to end, before they go through the same steps.
    queued: VecDeque<Placement>,
    /// For a swap's moves still waiting: the window, its target, and where the plan saw it.
    saw: Vec<swap::Saw>,
    /// A look found no window with a stamp the snapping has no record of, so none is looked for again.
    no_stray_stamps: bool,
    /// Windows put side by side on screens with no zones, in memory only.
    adhoc: Vec<adhoc::Adhoc>,
    /// The last ad-hoc group's id.
    adhoc_next: u64,
    /// Hooks on moving, per thread of a group's windows.
    member_hooks: Vec<(u32, Vec<HWINEVENTHOOK>)>,
    /// Hooks on closing and minimizing, for any window.
    member_global: Vec<HWINEVENTHOOK>,
    /// Waits for a moved member to stay put.
    adhoc_timer: usize,
    /// Windows that share a zone, one of them on top (`stacks`).
    stacks: seam::stack::Stacks,
    /// Focus changes, while there is a stack, so the window that takes it is its stack's top.
    stack_hook: Option<HWINEVENTHOOK>,
    /// Windows sent to other zones with their whole stack, which they stay in.
    carried: Vec<isize>,
    /// The stack stamps were looked for this run, as after a restart of the tray.
    stacks_looked: bool,
    /// The stacks' marks last handed to the overlay.
    marks: Vec<zone_paint::Mark>,
    /// Each stack window's process and its start, from when it joined.
    stack_owners: HashMap<isize, (u32, u64)>,
    /// Tops of stacks a swap carried, shown again once every window has landed.
    restack: Vec<isize>,
    /// Smart tiling's trees, per screen and virtual desktop (`tiled`).
    tiling: tiled::Tiling,
}

/// Where window control wants a window, worked out on its worker.
pub struct Placement {
    pub hwnd: isize,
    /// The visible frame's rect.
    pub target: Rect,
    /// The screen and zones it lands in, or None for a free place.
    pub zone: Option<(String, usize, usize)>,
    /// The effective DPI of the screen it lands on.
    pub dpi: u32,
    /// Maximize it once it has landed (Undo of a window that was maximized).
    pub maximize: bool,
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
}

fn with_engine<R>(f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    ENGINE.with(|e| e.try_borrow_mut().ok().map(|mut e| f(&mut e)))
}

fn hwnd_of(key: isize) -> HWND {
    HWND(key as *mut _)
}

fn rect_of(r: &geom::Rect) -> Rect {
    Rect { x: r.left, y: r.top, w: r.width(), h: r.height() }
}

fn key_code(key: &str) -> Option<VIRTUAL_KEY> {
    match key {
        "shift" => Some(VK_SHIFT),
        "ctrl" => Some(VK_CONTROL),
        "alt" => Some(VK_MENU),
        _ => None,
    }
}

fn held(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
}

/// Whether two rects match within a few pixels. A window that can't be resized
/// only has to start in the right place.
fn close(a: Rect, b: Rect, sized: bool) -> bool {
    let size = [(a.w, b.w), (a.h, b.h)];
    let sides = [(a.x, b.x), (a.y, b.y)].into_iter().chain(size.into_iter().filter(|_| sized));
    sides.into_iter().all(|(p, q)| (p - q).abs() <= CLOSE_ENOUGH)
}

/// The main mouse button as the keyboard-state calls see it, so a swapped pair counts.
fn main_button() -> VIRTUAL_KEY {
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON }
}

/// Tell the engine what the settings, this desk's layouts and the screens are
/// now, and why it steps aside if another window manager has the windows.
pub fn update(owner: HWND, cfg: &Config, sig: &str, mons: &[Mon], aside: Option<&str>) {
    let desk = cfg.desks.get(sig);
    let screens = mons.iter().map(|m| {
        let own = desk.and_then(|d| d.zones.get(&m.id)).and_then(zones::layout_of);
        let margins = desk.and_then(|d| d.margins.get(&m.id)).copied().unwrap_or_default();
        Screen { id: m.id.clone(), bounds: rect_of(&m.rect), layout: own.clone(), own, raw_dpi: m.raw_dpi, margins }
    });
    let screens: Vec<Screen> = screens.collect();
    // Every work-area lookup, on any thread, reads these.
    seam::margins::set(screens.iter().map(|s| (s.bounds, s.margins)).collect());
    let standing_by = crate::standby::reason().is_some();
    let on_drag = cfg.window_size_on_drag && aside.is_none() && !standing_by;
    let drag_size = if on_drag { cfg.window_size_on_move } else { WindowSize::Windows };
    let alt_keys = match cfg.windows.alt_drag.key.as_str() {
        _ if !cfg.windows.alt_drag.on => Vec::new(),
        "win" => vec![VK_LWIN],
        "ctrl_alt" => vec![VK_CONTROL, VK_MENU],
        _ => vec![VK_MENU],
    };
    let exclude: std::sync::Arc<[String]> = cfg.zones.exclude.iter().map(|x| x.to_lowercase()).collect();
    let tiling = desk.map(|d| d.tiling.clone()).unwrap_or_default();
    // Closes and minimizes are heard while zones are off too, so no tile outlives its
    // window; nothing moves until tiling is active again.
    let tiles = tiling.values().any(|t| !t.desktops.is_empty());
    // The worker reads opens and restores only while they can be tiled.
    crate::tiler::configure(owner.0 as isize, exclude.to_vec(), tiles && cfg.zones.enabled);
    crate::wm::tiling(tiles);
    // Paused, stepped aside or zones off, nothing would scroll a parked window back into view.
    let paused = matches!(crate::standby::reason(), Some(crate::standby::Standby::Paused));
    let stood_down = !cfg.zones.enabled || aside.is_some() || paused;
    with_engine(|e| {
        // A screen that came, went or moved takes its trees along, and they come back with it.
        let moved = e.screens.iter().map(|s| (&s.id, s.bounds)).ne(screens.iter().map(|s| (&s.id, s.bounds)));
        e.tiling_screens_moving(moved);
        // A tiled screen's zones are its tree, in place of its own layout.
        e.tiling_config(tiling);
        e.scroll_standing(stood_down);
        let screens = e.with_tiled(screens);
        // A change that isn't about zones mustn't cut a drag short.
        let same = e.owner == owner.0 as isize
            && e.enabled == cfg.zones.enabled
            && e.aside.as_deref() == aside
            && e.standing_by == standing_by
            && e.settings == cfg.zones
            && e.exclude == exclude
            && e.drag_size == drag_size
            && e.alt_keys == alt_keys
            && e.screens == screens;
        if same {
            return;
        }
        e.cancel_drag();
        let margins_changed = e.screens.iter().map(|s| s.margins).ne(screens.iter().map(|s| s.margins));
        // `owner` is 0 until the first update, whose gap isn't a change.
        let first = e.owner == 0;
        let old_gap = e.settings.gap;
        let gap_changed = !first && refit::gap_changed(old_gap, cfg.zones.gap);
        e.owner = owner.0 as isize;
        e.enabled = cfg.zones.enabled;
        e.aside = aside.map(String::from);
        e.standing_by = standing_by;
        e.settings = cfg.zones.clone();
        e.exclude = exclude;
        e.drag_size = drag_size;
        e.alt_keys = alt_keys;
        e.screens = screens;
        // A screen went, came or moved: parked windows come back first, then park again below.
        if moved {
            e.scroll_screens_changed();
        }
        e.tiling_screens_moving(false);
        // An ad-hoc group is for a screen with no zones, as it was when it was made.
        e.adhoc_screens_changed();
        if e.refit_unwanted() {
            e.refit_stop();
        }
        e.sync_hook();
        e.sync_overlay();
        e.sync_dividers();
        e.stack_marks();
        e.stacks_look();
        // Back from zones off, a pause or a full-screen app: the gaps left meanwhile close.
        e.tiled_resume();
        // The windows in zones move to the new gap, as the zones' overlay did.
        if gap_changed {
            e.regap(old_gap);
            // A tiled screen keeps its tree, laid out again at the new gap.
            e.tiled_refit();
        }
        // New margins move the windows tiling holds now, not at the next change.
        if margins_changed {
            e.tiled_refit();
        }
    });
}

/// The work area changed (a moved taskbar, a scaling change), so the zones' pixels did.
pub fn work_area_changed() {
    with_engine(|e| {
        e.adhoc_screens_changed();
        e.sync_overlay();
        e.sync_dividers();
    });
}

/// The tray is quitting: free the overlay's windows and bitmaps, and the divider handles.
pub fn shutdown() {
    with_engine(Engine::end_adhoc);
    dragkeys::stop();
    zone_paint::clear();
    dividers::stop();
}

/// Windows a divider drag moved: still in the same zones, at their new places.
pub fn keep_all(list: Vec<Zoned>) {
    if list.is_empty() {
        return;
    }
    with_engine(|e| {
        for z in list {
            let (screen, from, to) = z.zone;
            e.keep_snapped(z.hwnd, &screen, (from, to), z.at);
        }
        e.sync_dividers();
        // The hidden windows of a stack whose top moved follow it now.
        e.stacks_settle();
    });
}

/// Take a window out of its zones: it gets its size from before it was snapped,
/// centred on the zones it was in, and the layout and the other windows stay.
pub fn take_out(hwnd: HWND) -> Result<(), String> {
    with_engine(|e| e.take_out(hwnd)).unwrap_or_else(|| Err("Seam is busy, try again".into()))
}

/// Open the size menu for a window in its zones, at its centre.
pub fn size_menu(hwnd: HWND) -> Result<(), String> {
    with_engine(|e| e.size_menu(hwnd)).unwrap_or_else(|| Err("Seam is busy, try again".into()))
}

fn specs(geometry: &[Placed]) -> Vec<zone_paint::ScreenSpec> {
    let spec = |g: &Placed| zone_paint::ScreenSpec {
        id: g.id.clone(),
        work: g.work,
        scale: g.dpi as f32 / 96.0,
        zones: g.zones.clone(),
    };
    geometry.iter().map(spec).collect()
}

/// Undo of a split: give these windows their old zone numbers back, without moving them.
pub fn rezone(list: Vec<Zoned>) {
    if !list.is_empty() {
        with_engine(|e| e.rezone(list));
    }
}

/// A key the drag's keyboard hook passed on, by virtual-key code, or 0 when the
/// hook took itself out at the cap, with the id of the drag it was for.
pub fn drag_key(vk: u32, generation: u64) {
    with_engine(|e| e.drag_key(vk, generation));
}

/// A drag from anywhere in a window (`altdrag`) started or ended. It is a drag like
/// any other from here on. Its press never reached Windows, so only its end counts.
pub fn alt_drag(hwnd: HWND, started: bool) {
    with_engine(|e| {
        if !started {
            e.drag_end(hwnd);
            return;
        }
        e.drag_start(hwnd);
        if let Some(drag) = e.drag.as_mut() {
            drag.button = None;
            drag.alt = true;
        }
    });
}

/// Move the foreground window to the next or previous zone, across screens.
pub fn move_foreground(next: bool) -> Result<(), String> {
    with_engine(|e| e.move_foreground(next)).unwrap_or_else(|| Err("Seam is busy, try again".into()))
}

/// The screen and zones a window is snapped to, while it's still where it was
/// put. A window still on its way counts as being where it's going.
pub fn zone_of(hwnd: HWND) -> Option<(String, usize, usize)> {
    let key = hwnd.0 as isize;
    with_engine(|e| {
        if let Some(q) = e.queued.iter().rev().find(|q| q.hwnd == key) {
            return q.zone.clone();
        }
        let moving = e.on_its_way(key);
        let s = if moving { e.snapped.get(&key) } else { e.current(hwnd) };
        s.map(|s| (s.screen.clone(), s.from, s.to))
    })
    .flatten()
}

/// A window the snapping put in zones, as it recorded it.
pub struct Zoned {
    pub hwnd: isize,
    /// The screen and zones.
    pub zone: (String, usize, usize),
    /// Where its visible frame was put.
    pub at: Rect,
    /// Still on its way there.
    pub moving: bool,
}

/// Every snapped window as recorded, for finding a group's members. Whether each
/// is still there is for the worker to check: that reads every window's rect.
pub fn zoned() -> Vec<Zoned> {
    with_engine(|e| e.zoned()).unwrap_or_default()
}

/// Put windows where window control worked out, all at once. A newer
/// list replaces what is still waiting. With `together`, a stack whose windows are all
/// in the list, for the same zones, keeps its stack there.
pub fn place_all(list: Vec<Placement>, together: bool) {
    with_engine(|e| {
        if together {
            e.stack_keep(&list);
        }
        e.queued = list.into();
        e.saw.clear();
        e.window_pump();
    });
}

/// Add moves to the ones still waiting, which `place_all` would replace. Only Undo
/// does, and a stack it puts back whole stays one.
pub fn place_more(list: Vec<Placement>) {
    with_engine(|e| {
        e.stack_keep(&list);
        e.queued.extend(list);
        e.window_pump();
    });
}

/// Undo of a pull-out: the window goes back in its zone with the size it had before
/// it was snapped, if it still exists, isn't minimized or maximized and is on that screen.
pub fn put_back(place: Placement, old: Option<Old>) {
    with_engine(|e| e.put_back(place, old));
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    with_engine(|e| match event {
        EVENT_SYSTEM_MOVESIZESTART => e.drag_start(hwnd),
        EVENT_SYSTEM_MOVESIZEEND => e.drag_end(hwnd),
        _ => {}
    });
}

unsafe extern "system" fn on_tick(_: HWND, _: u32, _: usize, _: u32) {
    with_engine(Engine::tick);
}

unsafe extern "system" fn on_settle(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        with_engine(|e| {
            if e.pending.iter().any(|p| p.timer == id) {
                e.advance(id);
            } else {
                let _ = KillTimer(None, id);
            }
        });
    }
}
