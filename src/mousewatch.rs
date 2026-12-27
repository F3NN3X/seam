//! Where the pointer goes on the desk: resting it in an outer corner opens the
//! overview, Win+wheel over a Scrolling screen scrolls its strip, a shake or a click
//! can show the locator or a ripple, the wheel over the tray icon changes brightness, and a middle or side
//! button with keys held can be a shortcut. A low-level mouse
//! hook on a thread of its own (the D204 pattern), in only while something wants it.
//! The callback reads atomics, the buttons and the modifier keys, keeps the rest's and the
//! wheel's state and posts, and the thread times the rest. It swallows only a wheel
//! turned with Win held over a Scrolling screen, one turned over the tray icon, and a shortcut's press with
//! its release, for which a hook that is stopped in between waits. A use that needs the pointer later adds
//! its own want to `configure`, and the hook is in while any is. `src/hook.rs` is left
//! alone. While it is in, the thread wakes for a rest's timer, for a Win+wheel's key tap, for a shortcut's press,
//! and once a minute to look whether Windows took the hook out, and for nothing else.

use crate::hook::SEAM_INPUT_TAG;
use crate::locate_win::{KIND_LEFT, KIND_RIGHT, KIND_SHAKE, WM_APP_LOCATE};
use crate::log;
use seam::desk::Mon;
use seam::geom::Rect;
use seam::locate::{Sensitivity, Shake};
use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod rules;
mod shortcuts;

pub use rules::Spot;
use rules::{Corner, Rest, Step};
pub use shortcuts::Shortcuts;
use shortcuts::Verdict;

/// The pointer rested in the corner: open the overview.
pub const WM_APP_CORNER: u32 = WM_APP + 40;
/// Win+wheel over a Scrolling screen, one column's worth: wparam the way and when (`wheel_of`),
/// lparam the point, x low and y high.
pub const WM_APP_WHEEL: u32 = WM_APP + 41;

/// The wheel turned over the tray icon, in notches: wparam the notches to raise brightness by, lowering as
/// negative, as a signed word.
pub const WM_APP_TRAY_WHEEL: u32 = WM_APP + 59;

/// To the hook's thread: look at the rest again in wparam milliseconds.
const MSG_WAIT: u32 = WM_APP + 1;
/// Wakes the hook's thread so it looks whether it is still wanted.
const MSG_WAKE: u32 = WM_APP + 2;
/// The hook's thread looks whether Windows took the hook out.
const MSG_CHECK: u32 = WM_APP + 3;
/// The hook's thread taps a key no app uses, so letting go of Win after a Win+wheel opens no Start.
const MSG_TAP: u32 = WM_APP + 4;
/// The hook's thread runs the mouse shortcut in wparam.
const MSG_SHORTCUT: u32 = WM_APP + 5;
/// One notch of a wheel. A touchpad's smaller steps add up to one.
const NOTCH: i32 = 120;
/// How often the hook's thread looks whether Win came up after a tap, so the next press gets its own.
const WIN_UP_MS: u32 = 30;
/// How often the hook's thread looks, while it is in.
const CHECK_MS: u32 = 60_000;
/// Corners kept for the hook, one per screen at most. Past this many screens, the rest are left out.
const MAX_SPOTS: usize = 8;

/// The tray window, told of a rest.
static OWNER: AtomicIsize = AtomicIsize::new(0);
/// The corner's spots, left, top, right and bottom, and how many there are. Written
/// with the count at 0 first, so the callback sees none, the old or the new ones, and
/// at worst a mix for one move during a display change.
static SPOTS: [[AtomicI32; 4]; MAX_SPOTS] = [const { [const { AtomicI32::new(0) }; 4] }; MAX_SPOTS];
static COUNT: AtomicUsize = AtomicUsize::new(0);
/// The Scrolling screens, left, top, right and bottom, and how many, written the same way.
static WHEEL: [[AtomicI32; 4]; MAX_SPOTS] = [const { [const { AtomicI32::new(0) }; 4] }; MAX_SPOTS];
static WHEEL_COUNT: AtomicUsize = AtomicUsize::new(0);
/// What shake the hook looks for as `Sensitivity::code`, 0 for none.
static SHAKE: AtomicU8 = AtomicU8::new(0);
/// Left and right presses are told to the tray, for the ripple.
static RIPPLE: AtomicBool = AtomicBool::new(false);
/// The tray icon, left, top, right and bottom, while the wheel over it is wanted.
static ICON: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
static ICON_ON: AtomicBool = AtomicBool::new(false);
/// A hook swallowed a shortcut's press and its release hasn't come.
static OWING: AtomicBool = AtomicBool::new(false);
/// Something wants the hook.
static ON: AtomicBool = AtomicBool::new(false);
/// Counts starts and stops: a hook whose generation is gone goes.
static WANTED: AtomicU64 = AtomicU64::new(0);
/// The newest hook's thread, or 0.
static OPEN: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Where the pointer is with the corner. The callback runs on the hook's thread,
    /// between its messages, so both keep it here.
    static REST: Cell<Rest> = const { Cell::new(Rest::Away) };
    /// Calls of the hook on this thread, to tell whether Windows took it out.
    static CALLS: Cell<u64> = const { Cell::new(0) };
    /// The wheel turned with Win held and not yet a notch, so a touchpad scrolls a column a notch.
    static TURNED: Cell<i32> = const { Cell::new(0) };
    /// The wheel turned over the tray icon and not yet a notch, so a touchpad changes brightness a notch at a time.
    static ICON_TURNED: Cell<i32> = const { Cell::new(0) };
    /// A Start-suppressing tap was asked for while Win is down; it clears when Win comes up.
    static TAPPED: Cell<bool> = const { Cell::new(false) };
    /// The shake the pointer's moves make so far.
    static SHAKING: RefCell<Shake> = const { RefCell::new(Shake::new()) };
    /// The buttons held, by `held_bit`, so a drag is known without asking Windows on every move.
    static HELD: Cell<u8> = const { Cell::new(0) };
    /// The buttons whose press was a shortcut, so their release is swallowed too.
    static OWED: Cell<u8> = const { Cell::new(0) };
    /// The generation of this thread's hook. Once it is gone, the hook only waits for the releases it owes.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// What the locator and the ripple watch for.
#[derive(Clone, Copy, Default)]
pub struct Watch {
    pub shake: Option<Sensitivity>,
    pub ripple: bool,
}

/// The spots of the chosen corner on this desk: the screens' outer corners only, each
/// a few pixels across at its screen's scale. Called when the screens change.
pub fn corner_spots(mons: &[Mon], corner: &str) -> Vec<Spot> {
    let screens: Vec<(Rect, u32)> = mons.iter().map(|m| (m.rect, dpi_of(m.rect))).collect();
    rules::outer_corners(&screens, Corner::from_name(corner))
}

fn dpi_of(r: Rect) -> u32 {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: r.left, y: r.top }, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 { dx } else { 96 }
    }
}

/// Put the hook in or take it out. `corner` is where a rest opens the overview, empty
/// while that is off or Seam stands by; `wheel` the screens Win+wheel scrolls, empty
/// while none does; `watch` the shake and the clicks the locator and the ripple want, none
/// while they are off or Seam stands by. Cheap when nothing changed.
pub fn configure(owner: isize, corner: &[Spot], wheel: &[Rect], watch: Watch) {
    OWNER.store(owner, Ordering::SeqCst);
    SHAKE.store(watch.shake.map_or(0, Sensitivity::code), Ordering::SeqCst);
    RIPPLE.store(watch.ripple, Ordering::SeqCst);
    COUNT.store(0, Ordering::SeqCst);
    for (slot, spot) in SPOTS.iter().zip(corner) {
        for (cell, value) in slot.iter().zip([spot.left, spot.top, spot.right, spot.bottom]) {
            cell.store(value, Ordering::SeqCst);
        }
    }
    COUNT.store(corner.len().min(MAX_SPOTS), Ordering::SeqCst);
    set_wheel(wheel);
}

/// The screens Win+wheel scrolls now, those scrolling on the virtual desktop in front, kept
/// apart from the corner so a desktop switch changes only these. Puts the hook in or takes
/// it out when that changes what is wanted. Cheap when nothing changed.
pub fn set_wheel(wheel: &[Rect]) {
    WHEEL_COUNT.store(0, Ordering::SeqCst);
    for (slot, r) in WHEEL.iter().zip(wheel) {
        for (cell, value) in slot.iter().zip([r.left, r.top, r.right, r.bottom]) {
            cell.store(value, Ordering::SeqCst);
        }
    }
    WHEEL_COUNT.store(wheel.len().min(MAX_SPOTS), Ordering::SeqCst);
    want(wanted());
}

/// The mouse shortcuts to look for, as the tray registers the keys. Puts the hook in or takes it out
/// when that changes what is wanted.
pub fn set_shortcuts(owner: isize, table: &Shortcuts) {
    OWNER.store(owner, Ordering::SeqCst);
    shortcuts::store(table);
    want(wanted());
}

/// The tray icon's rectangle while the wheel over it changes brightness, `None` while it doesn't. Puts the
/// hook in or takes it out when that changes what is wanted. Cheap when nothing changed.
fn set_icon(icon: Option<Spot>) {
    ICON_ON.store(false, Ordering::SeqCst);
    if let Some(spot) = icon {
        for (cell, value) in ICON.iter().zip([spot.left, spot.top, spot.right, spot.bottom]) {
            cell.store(value, Ordering::SeqCst);
        }
        ICON_ON.store(true, Ordering::SeqCst);
    }
    want(wanted());
}

/// Something needs the hook: the corner, a Scrolling screen, the tray icon, the shake, the ripple or a
/// mouse shortcut.
fn wanted() -> bool {
    COUNT.load(Ordering::SeqCst) > 0
        || WHEEL_COUNT.load(Ordering::SeqCst) > 0
        || ICON_ON.load(Ordering::SeqCst)
        || SHAKE.load(Ordering::SeqCst) != 0
        || RIPPLE.load(Ordering::SeqCst)
        || shortcuts::any()
}

/// Where the shell has the tray icon, or `None` while it can't say (the taskbar is gone or the icon not
/// added yet). With the icon in the hidden-icons flyout the shell answers with where the flyout's button is.
pub fn icon_rect(owner: HWND) -> Option<Spot> {
    let id = windows::Win32::UI::Shell::NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<windows::Win32::UI::Shell::NOTIFYICONIDENTIFIER>() as u32,
        hWnd: owner,
        uID: 1,
        ..Default::default()
    };
    let r = unsafe { windows::Win32::UI::Shell::Shell_NotifyIconGetRect(&id) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(Spot {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// Whether the point is in the tray icon's rectangle the hook was given, and the wheel over it is wanted.
/// A window over the taskbar doesn't change that: `over_taskbar` says what is there.
pub fn over_icon(pt: POINT) -> bool {
    let [left, top, right, bottom] = [0, 1, 2, 3].map(|edge| ICON[edge].load(Ordering::Relaxed));
    ICON_ON.load(Ordering::SeqCst) && Spot { left, top, right, bottom }.contains((pt.x, pt.y))
}

/// Whether the window under the point is the taskbar or the hidden-icons flyout, and not a game, a video or
/// a window that covers the icon.
pub fn over_taskbar(pt: POINT) -> bool {
    unsafe {
        let under = WindowFromPoint(pt);
        if under.is_invalid() {
            return false;
        }
        let root = GetAncestor(under, GA_ROOT);
        let mut class = [0u16; 64];
        let len = GetClassNameW(if root.is_invalid() { under } else { root }, &mut class);
        len > 0 && rules::is_taskbar_class(&String::from_utf16_lossy(&class[..len as usize]))
    }
}

/// Where the lookups for the tray icon's rectangle stand. The hook is given a rectangle only under this lock.
struct Look {
    /// Counts forced looks and `forget_icon`: a look that began under an older one doesn't write its answer.
    generation: u64,
    /// A look is running, off the tray thread, since the shell may be slow to answer.
    running: bool,
    /// A forced look came while one ran: another follows it.
    again: bool,
    /// The rectangle is wanted: set by the tray with the setting.
    wanted: bool,
}

static LOOK: Mutex<Look> = Mutex::new(Look { generation: 0, running: false, again: false, wanted: false });

fn look_state() -> std::sync::MutexGuard<'static, Look> {
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// When the last look began, by the tick clock.
static LOOKED: AtomicU32 = AtomicU32::new(0);
/// The least time between two looks that aren't forced.
const LOOK_GAP_MS: u32 = 250;

/// Look for the tray icon's rectangle off the tray thread, and give it to the hook. `force` skips the wait
/// between looks, for a change of screens or settings, and makes a look that is running look again after it.
pub fn look_for_icon(owner: HWND, force: bool) {
    let now = unsafe { GetTickCount() };
    let mut look = look_state();
    look.wanted = true;
    if !force && now.wrapping_sub(LOOKED.load(Ordering::SeqCst)) < LOOK_GAP_MS {
        return;
    }
    if force {
        look.generation += 1;
    }
    if look.running {
        look.again |= force;
        return;
    }
    look.running = true;
    LOOKED.store(now, Ordering::SeqCst);
    let owner = owner.0 as isize;
    let spawned = std::thread::Builder::new().name("seam-tray-icon".into()).spawn(move || {
        loop {
            let began = look_state().generation;
            let spot = icon_rect(HWND(owner as *mut _));
            let again = {
                let mut look = look_state();
                if look.wanted && look.generation == began {
                    set_icon(spot);
                }
                let again = std::mem::take(&mut look.again);
                look.running = again;
                again
            };
            if !again {
                break;
            }
        }
    });
    if spawned.is_err() {
        look.running = false;
    }
}

/// The wheel over the tray icon isn't wanted: the hook leaves it alone, and a look that is running writes nothing.
pub fn forget_icon() {
    let mut look = look_state();
    look.wanted = false;
    look.generation += 1;
    set_icon(None);
    drop(look);
}

/// The hook in or out, as `on` says.
fn want(on: bool) {
    if ON.swap(on, Ordering::SeqCst) == on {
        // Still on: the hook's thread looks whether Windows took the hook out.
        let open = OPEN.load(Ordering::SeqCst);
        if on && open != 0 {
            unsafe {
                let _ = PostThreadMessageW(open, MSG_CHECK, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }
    if on {
        let generation = WANTED.fetch_add(1, Ordering::SeqCst) + 1;
        if let Err(e) = std::thread::Builder::new().name("seam-mousewatch".into()).spawn(move || run(generation)) {
            log::info!("pointer watch: couldn't start: {e}");
            // The next change of settings tries again.
            ON.store(false, Ordering::SeqCst);
        }
    } else {
        stop();
    }
}

/// Nothing wants the hook any more, or Seam is quitting. A hook that owes a shortcut's release stays
/// until it comes, and does nothing else.
pub fn stop() {
    ON.store(false, Ordering::SeqCst);
    COUNT.store(0, Ordering::SeqCst);
    WHEEL_COUNT.store(0, Ordering::SeqCst);
    SHAKE.store(0, Ordering::SeqCst);
    RIPPLE.store(false, Ordering::SeqCst);
    ICON_ON.store(false, Ordering::SeqCst);
    shortcuts::store(&Shortcuts::default());
    WANTED.fetch_add(1, Ordering::SeqCst);
    let open = OPEN.swap(0, Ordering::SeqCst);
    if open != 0 {
        unsafe {
            let _ = PostThreadMessageW(open, MSG_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// A mouse button is down, so a drag or a click is going on.
pub fn button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .into_iter()
        .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
}

/// A mouse shortcut's button is still down. Windows doesn't say so, as the press was swallowed.
pub fn shortcut_held() -> bool {
    OWING.load(Ordering::SeqCst)
}

/// The hook couldn't go in, or was lost: the next change of settings tries again.
fn failed(generation: u64) {
    if WANTED.load(Ordering::SeqCst) == generation {
        ON.store(false, Ordering::SeqCst);
    }
}

fn run(generation: u64) {
    unsafe {
        let id = GetCurrentThreadId();
        let mut msg = MSG::default();
        // Creates this thread's queue, so a stop from now on reaches it.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        OPEN.store(id, Ordering::SeqCst);
        GENERATION.set(generation);
        let install = || SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0);
        if WANTED.load(Ordering::SeqCst) == generation {
            match install() {
                Ok(mut hook) => {
                    log::info!("pointer watch: hook installed");
                    let check = SetTimer(None, 0, CHECK_MS, None);
                    // The rest's timer, or 0 while none runs.
                    let mut wait = 0;
                    // The timer that watches for Win coming up after a tap, or 0.
                    let mut win_up = 0;
                    let mut seen = (CALLS.get(), cursor());
                    while (wanted_still() || OWED.get() != 0) && GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let timer = msg.message == WM_TIMER && msg.hwnd.is_invalid();
                        if msg.message == MSG_SHORTCUT {
                            // Letting go of Win or Alt after it opens no Start and no menu bar. It is also
                            // Seam's own input, which lets the shortcut's action take the focus as a
                            // registered key's may, so it comes first.
                            crate::altdrag::tap();
                            let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
                            let _ = PostMessageW(Some(owner), WM_HOTKEY, msg.wParam, LPARAM(0));
                        } else if msg.message == MSG_TAP {
                            crate::altdrag::tap();
                            win_up = SetTimer(None, win_up, WIN_UP_MS, None);
                        } else if timer && win_up != 0 && msg.wParam.0 == win_up {
                            if !win_held() {
                                let _ = KillTimer(None, win_up);
                                win_up = 0;
                                TAPPED.set(false);
                            }
                        } else if msg.message == MSG_WAIT {
                            // The same id puts the timer back rather than start another.
                            wait = SetTimer(None, wait, msg.wParam.0 as u32, None);
                        } else if timer && wait != 0 && msg.wParam.0 == wait {
                            let _ = KillTimer(None, wait);
                            wait = 0;
                            // Where the pointer is now, not where the hook last saw it. A read
                            // that fails counts as out of the corner, since 0,0 may be in one.
                            let mut pt = POINT::default();
                            let inside = GetCursorPos(&mut pt).is_ok() && in_corner(pt);
                            let (rest, step) = REST.get().tick(inside, button_down(), GetTickCount());
                            REST.set(rest);
                            match step {
                                Step::Wait(ms) => wait = SetTimer(None, 0, ms, None),
                                Step::Open if wanted_still() => tell(),
                                Step::Open => {}
                                Step::Nothing => {}
                            }
                        } else if msg.message == MSG_CHECK || (timer && msg.wParam.0 == check) {
                            // Windows takes out a hook that was too slow, and says nothing. The
                            // pointer moved since the last look, and the hook heard nothing of it.
                            let now = (CALLS.get(), cursor());
                            if now.0 == seen.0 && now.1 != seen.1 {
                                let _ = UnhookWindowsHookEx(hook);
                                match install() {
                                    Ok(again) => {
                                        hook = again;
                                        log::info!("pointer watch: hook re-armed, Windows had taken it out");
                                    }
                                    Err(e) => {
                                        log::info!("pointer watch: hook lost and not put back: {e}");
                                        failed(generation);
                                        break;
                                    }
                                }
                            }
                            seen = (CALLS.get(), cursor());
                        }
                    }
                    let _ = UnhookWindowsHookEx(hook);
                    if OWED.get() != 0 {
                        OWING.store(false, Ordering::SeqCst);
                    }
                    log::info!("pointer watch: hook uninstalled");
                }
                Err(e) => {
                    log::info!("pointer watch: no mouse hook: {e}");
                    failed(generation);
                }
            }
        }
        let _ = OPEN.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// This thread's hook is the one that is wanted.
fn wanted_still() -> bool {
    WANTED.load(Ordering::Relaxed) == GENERATION.get()
}

fn cursor() -> POINT {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    pt
}

/// Whether the point is in one of the corner's spots, from the atomics.
fn in_corner(pt: POINT) -> bool {
    let count = COUNT.load(Ordering::Relaxed).min(MAX_SPOTS);
    let spot = |s: &[AtomicI32; 4]| {
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|edge| s[edge].load(Ordering::Relaxed));
        Spot { left, top, right, bottom }
    };
    rules::in_corner(SPOTS[..count].iter().map(spot), (pt.x, pt.y))
}

/// Whether the point is over a Scrolling screen, from the atomics.
fn over_scrolling(pt: POINT) -> bool {
    let count = WHEEL_COUNT.load(Ordering::Relaxed).min(MAX_SPOTS);
    WHEEL[..count].iter().any(|s| {
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|edge| s[edge].load(Ordering::Relaxed));
        pt.x >= left && pt.x < right && pt.y >= top && pt.y < bottom
    })
}

/// Either Win key is down.
fn win_held() -> bool {
    [VK_LWIN, VK_RWIN].into_iter().any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
}

/// A post's wparam: the way, and the hook's time of the wheel, for the lag in `--log`.
fn wheel_param(left: bool, time: u32) -> usize {
    ((time as usize) << 1) | usize::from(left)
}

/// The way and how many milliseconds ago the hook heard it, from a `WM_APP_WHEEL`'s wparam.
pub fn wheel_of(wparam: usize) -> (bool, u32) {
    let time = (wparam >> 1) as u32;
    (wparam & 1 == 1, unsafe { GetTickCount() }.wrapping_sub(time))
}

/// A wheel turned with Win held over a Scrolling screen: tell the tray a notch at a time,
/// and have the thread tap a key so letting go of Win opens no Start. Up and left
/// scroll left. Whether it is swallowed.
fn wheel(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    let vertical = msg == WM_MOUSEWHEEL;
    if !(vertical || msg == WM_MOUSEHWHEEL) || !win_held() || !over_scrolling(info.pt) {
        TURNED.set(0);
        return false;
    }
    let delta = i32::from((info.mouseData >> 16) as u16 as i16);
    let (steps, turned) = seam::strip::notches(TURNED.get(), delta, vertical, NOTCH);
    TURNED.set(turned);
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    let point = (info.pt.x as u16 as isize) | ((info.pt.y as u16 as isize) << 16);
    for _ in 0..steps.unsigned_abs() {
        unsafe {
            let _ = PostMessageW(Some(owner), WM_APP_WHEEL, WPARAM(wheel_param(steps < 0, info.time)), LPARAM(point));
        }
    }
    // One tap per Win press: a touchpad's swipe sends dozens of events.
    if !TAPPED.get() {
        TAPPED.set(true);
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_TAP, WPARAM(0), LPARAM(0));
        }
    }
    true
}

/// The bit of a button in `HELD`, 0 for a message that isn't one of a button's.
fn held_bit(msg: u32) -> (u8, bool) {
    match msg {
        WM_LBUTTONDOWN => (1, true),
        WM_LBUTTONUP => (1, false),
        WM_RBUTTONDOWN => (2, true),
        WM_RBUTTONUP => (2, false),
        WM_MBUTTONDOWN => (4, true),
        WM_MBUTTONUP => (4, false),
        WM_XBUTTONDOWN => (8, true),
        WM_XBUTTONUP => (8, false),
        _ => (0, false),
    }
}

/// Keep the buttons held, feed a move to the shake and tell the tray of a click, for the
/// locator and the ripple. Moves and clicks Seam made itself are left out.
fn track(msg: u32, info: &MSLLHOOKSTRUCT) {
    let (bit, down) = held_bit(msg);
    HELD.set(if down { HELD.get() | bit } else { HELD.get() & !bit });
    if info.dwExtraInfo == SEAM_INPUT_TAG {
        // Its own move: start the shake over, so what Seam did is no part of one.
        if msg == WM_MOUSEMOVE {
            SHAKING.with_borrow_mut(|s| {
                s.feed(Sensitivity::Medium.params(), (info.pt.x, info.pt.y), info.time, true, false);
            });
        }
        return;
    }
    if msg == WM_MOUSEMOVE {
        if let Some(sensitivity) = Sensitivity::from_code(SHAKE.load(Ordering::Relaxed)) {
            let shaken = SHAKING.with_borrow_mut(|s| {
                s.feed(sensitivity.params(), (info.pt.x, info.pt.y), info.time, false, HELD.get() != 0)
            });
            if shaken {
                locate(KIND_SHAKE, info.pt);
            }
        }
    } else if RIPPLE.load(Ordering::Relaxed) && matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
        locate(if msg == WM_LBUTTONDOWN { KIND_LEFT } else { KIND_RIGHT }, info.pt);
    }
}

/// Tell the tray: a shake, or a press at `pt`.
fn locate(kind: usize, pt: POINT) {
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    let point = (pt.x as u16 as isize) | ((pt.y as u16 as isize) << 16);
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_LOCATE, WPARAM(kind), LPARAM(point));
    }
}

/// A wheel turned over the tray icon: tell the tray the notches, which it sums for a moment before it asks
/// the screens. Only a wheel over the icon is swallowed, and a tilt never. Whether it is swallowed.
fn icon_wheel(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    // The rectangle first, which is atomics; the window under the pointer is looked at only for a wheel there.
    if msg != WM_MOUSEWHEEL || !over_icon(info.pt) || !over_taskbar(info.pt) {
        ICON_TURNED.set(0);
        return false;
    }
    let delta = i32::from((info.mouseData >> 16) as u16 as i16);
    let (steps, turned) = rules::icon_notches(ICON_TURNED.get(), delta, NOTCH);
    ICON_TURNED.set(turned);
    if steps != 0 {
        let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
        unsafe {
            let _ = PostMessageW(Some(owner), WM_APP_TRAY_WHEEL, WPARAM(steps as i16 as usize), LPARAM(0));
        }
    }
    true
}

/// The modifiers held now, as `RegisterHotKey`'s flags.
fn mods_held() -> u32 {
    let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0;
    let flag = |on: bool, flag: HOT_KEY_MODIFIERS| if on { flag.0 } else { 0 };
    flag(down(VK_CONTROL), MOD_CONTROL)
        | flag(down(VK_MENU), MOD_ALT)
        | flag(down(VK_SHIFT), MOD_SHIFT)
        | flag(win_held(), MOD_WIN)
}

/// A middle or side button: a shortcut's press has the thread run it, and is swallowed with its release.
/// A window drag with a key held wins over one. Whether it is swallowed.
fn shortcut(msg: u32, info: &MSLLHOOKSTRUCT, live: bool) -> bool {
    let vk = match (msg, (info.mouseData >> 16) as u16) {
        (WM_MBUTTONDOWN | WM_MBUTTONUP, _) => shortcuts::MIDDLE,
        (WM_XBUTTONDOWN | WM_XBUTTONUP, XBUTTON1) => shortcuts::BACK,
        (WM_XBUTTONDOWN | WM_XBUTTONUP, XBUTTON2) => shortcuts::FORWARD,
        _ => return false,
    };
    let down = matches!(msg, WM_MBUTTONDOWN | WM_XBUTTONDOWN);
    let event = shortcuts::Event { vk, down, own: info.dwExtraInfo == SEAM_INPUT_TAG };
    let before = OWED.get();
    let (owed, verdict) = shortcuts::decide(before, event, || {
        if live && shortcuts::any() && !crate::altdrag::dragging() { shortcuts::live(vk, mods_held()) } else { 0 }
    });
    if owed != before {
        OWED.set(owed);
        OWING.store(owed != 0, Ordering::SeqCst);
    }
    unsafe {
        if let Verdict::Run(id) = verdict {
            let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_SHORTCUT, WPARAM(id as usize), LPARAM(0));
        }
        if !live && before != 0 && owed == 0 {
            // The last release a stopped hook waited for: its thread looks again and goes.
            let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_WAKE, WPARAM(0), LPARAM(0));
        }
    }
    verdict != Verdict::Pass
}

/// Follow the pointer in and out of the corner, and have the thread time a rest. Only a
/// Win+wheel over a Scrolling screen, a wheel over the tray icon and a shortcut's button are
/// swallowed; everything else passes through.
unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        CALLS.set(CALLS.get() + 1);
        if code >= 0 {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let live = wanted_still();
            // Every event is tracked, swallowed or not.
            if live {
                track(msg, info);
            }
            if shortcut(msg, info, live) {
                return LRESULT(1);
            }
            if !live {
                return CallNextHookEx(None, code, wparam, lparam);
            }
            if wheel(msg, info) || icon_wheel(msg, info) {
                return LRESULT(1);
            }
            let press = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
            if press || msg == WM_MOUSEMOVE {
                let inside = in_corner(info.pt);
                // The press isn't in the button state yet, so it counts on its own.
                let button = press || (inside && button_down());
                let (rest, step) = REST.get().moved(inside, button, info.time);
                REST.set(rest);
                if let Step::Wait(ms) = step {
                    let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_WAIT, WPARAM(ms as usize), LPARAM(0));
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

/// Tell the tray the pointer rested in the corner. It decides whether the overview opens.
fn tell() {
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_CORNER, WPARAM(0), LPARAM(0));
    }
}
