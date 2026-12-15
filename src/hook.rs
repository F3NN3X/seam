//! Low-level mouse hook: when the pointer crosses a calibrated border, put it
//! where the screens physically meet instead of at the same pixel row.
//!
//! The hook lives on its own high-priority thread with its own message loop, so
//! UI work like painting the overlay can never delay mouse input.

use crate::geom::Rect;
use crate::jump;
use crate::jump_win;
use crate::layout::{Crossing, Link, Live, Move, Push, Wrap, WrapKey, decide_with};
use crate::log;
use std::cell::Cell;
use std::sync::mpsc::{Sender, channel};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Hook timing in ns since the last `log_stats`. Only updated while logging.
#[derive(Clone, Copy, Default)]
struct Stats {
    events: u64,
    total: u64,
    max: u64,
    own_max: u64,
    next_max: u64,
    own_hist: [u32; BUCKETS],
    next_hist: [u32; BUCKETS],
    own_over_1ms: u32,
    next_over_1ms: u32,
}

const BUCKETS: usize = 13;
const MS_NS: u64 = 1_000_000;

/// Log2 bucket of a time in microseconds: 0 is under 1us, then 1, 2-3, 4-7 and
/// so on, with the last holding 2048us and up.
fn bucket(ns: u64) -> usize {
    ((64 - (ns / 1000).leading_zeros()) as usize).min(BUCKETS - 1)
}

/// Written by the UI thread, read by the hook. The hook only ever tries the
/// lock, so at worst one move falls through to Windows during a swap.
static LIVE: RwLock<Live> =
    RwLock::new(Live { rects: Vec::new(), links: Vec::new(), edge_resistance: 0, glue_push: 0, wrap: Wrap::OFF });

thread_local! {
    // These four belong to the hook thread.
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static STATS: Cell<Stats> = Cell::new(Stats::default());
    /// How far the pointer has pushed past an edge.
    static PUSH: Cell<Push> = Cell::new(Push::default());
    /// Time the current event spent in hooks after ours.
    static NEXT_NS: Cell<u64> = const { Cell::new(0) };
}

/// Marks Seam's own input: the empty mouse move window control sends so Windows lets it
/// take focus, and the move a jump sends. `ll_proc` passes tagged input on untouched, so a
/// jump is never remapped at a border, held by edge resistance or stopped at an edge that
/// isn't on the desk.
pub const SEAM_INPUT_TAG: usize = 0x5EA3_F0C5;
const WM_APP_COMMAND: u32 = WM_APP + 20;
const OFF: usize = 0;
const ON: usize = 1;
const STATS_LINE: usize = 2;

pub fn set_live(live: Live) {
    let mut guard = LIVE.write().unwrap_or_else(|e| e.into_inner());
    let old = std::mem::replace(&mut *guard, live);
    drop(guard);
    drop(old); // freed outside the lock
}

/// Swap in Line Up's screens and borders, keeping the glued edge push. Edge
/// resistance and wrap stay off meanwhile, so they don't get in the way of trying
/// the lines; `relink` brings them back.
pub fn set_borders(rects: Vec<Rect>, links: Vec<Link>) {
    let mut guard = LIVE.write().unwrap_or_else(|e| e.into_inner());
    guard.edge_resistance = 0;
    let old = (
        std::mem::replace(&mut guard.rects, rects),
        std::mem::replace(&mut guard.links, links),
        std::mem::replace(&mut guard.wrap, Wrap::OFF),
    );
    drop(guard);
    drop(old); // freed outside the lock
}

/// Install or remove the hook. Waits until it's done, because callers rely on
/// the hook being gone before a mode set.
pub fn enable(on: bool) {
    command(if on { ON } else { OFF });
}

fn command(cmd: usize) {
    let (done, wait) = channel::<()>();
    let done = Box::into_raw(Box::new(done));
    unsafe {
        if PostThreadMessageW(hook_thread(), WM_APP_COMMAND, WPARAM(cmd), LPARAM(done as isize)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(1));
        } else {
            drop(Box::from_raw(done));
            log::info!("hook thread unavailable");
        }
    }
}

/// The hook thread's id, starting it on first use. Zero if it couldn't start.
fn hook_thread() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| {
        let (ready, wait) = channel();
        let spawned = std::thread::Builder::new().name("seam-hook".into()).spawn(move || unsafe {
            let mut msg = MSG::default();
            // Creates this thread's queue, so posting to it can't fail once `ready` is sent.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let _ = ready.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP_COMMAND {
                    run_command(msg.wParam.0);
                    let _ = Box::from_raw(msg.lParam.0 as *mut Sender<()>).send(());
                }
            }
        });
        spawned.ok().and_then(|_| wait.recv().ok()).unwrap_or(0)
    })
}

fn run_command(cmd: usize) {
    if cmd == STATS_LINE {
        write_stats();
        return;
    }
    // A push from before the hook went out, or from another layout, counts for nothing.
    PUSH.set(Push::default());
    HOOK.with(|h| unsafe {
        match (cmd == ON, h.get()) {
            (true, None) => match SetWindowsHookExW(WH_MOUSE_LL, Some(ll_proc), None, 0) {
                Ok(hh) => {
                    h.set(Some(hh));
                    log::info!("hook installed");
                }
                Err(e) => log::info!("hook install failed: {e}"),
            },
            (false, Some(hh)) => {
                let res = UnhookWindowsHookEx(hh);
                h.set(None);
                log::info!("hook uninstalled: {res:?}");
            }
            _ => {}
        }
    });
}

/// What to do with this move, unless the pointer is confined, and how far a
/// crossing must push past the edge first.
fn crossing(from: (i32, i32), pt: (i32, i32)) -> Option<(Move, i32)> {
    let live = LIVE.try_read().ok()?;
    // Most moves cross nothing, so only then pay for the system calls.
    let m = decide_with(&live, from, pt, || may_wrap(live.wrap.key))?;
    if cursor_is_confined(&live) {
        return None;
    }
    let need = match m {
        Move::Cross(c) => live.push_needed(c.glue.is_some(), buttons_down),
        // `may_wrap` found no button down.
        Move::Wrap(_) => live.push_needed(true, || false),
        Move::Block(_) => 0,
    };
    drop(live);
    Some((m, need))
}

/// Any mouse button is down, as in a window drag or a drag and drop.
fn buttons_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .iter()
        .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
}

/// The pointer may wrap: Jump isn't open, the key wrap asks for is down and no button is.
/// The cheapest check goes first.
fn may_wrap(key: WrapKey) -> bool {
    if jump_win::is_open() {
        return false;
    }
    let held = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0;
    let key = match key {
        WrapKey::None => true,
        WrapKey::Ctrl => held(VK_CONTROL),
        WrapKey::Shift => held(VK_SHIFT),
    };
    key && !buttons_down()
}

/// Where this move should put the pointer, with the crossing if it crosses. A
/// crossing waits at the edge until the push past it adds up, and a border
/// that isn't on the desk keeps the pointer at the edge.
fn target(from: (i32, i32), pt: (i32, i32)) -> Option<((i32, i32), Option<Crossing>)> {
    let m = crossing(from, pt);
    let (c, need) = match m {
        Some((Move::Cross(c) | Move::Wrap(c), need)) => (Some(c), need),
        _ => (None, 0),
    };
    let (push, go) = PUSH.get().after(c.as_ref(), need);
    PUSH.set(push);
    match m?.0 {
        Move::Block(at) => Some((at, None)),
        Move::Cross(c) | Move::Wrap(c) if go => Some((c.to, Some(c))),
        Move::Cross(c) | Move::Wrap(c) => c.hold.map(|at| (at, None)),
    }
}

/// Games and some apps confine the pointer with ClipCursor; leave those alone.
fn cursor_is_confined(live: &Live) -> bool {
    let mut clip = RECT::default();
    if unsafe { GetClipCursor(&mut clip) }.is_err() {
        return false;
    }
    let clip = Rect { left: clip.left, top: clip.top, right: clip.right, bottom: clip.bottom };
    jump::confined(&clip, &live.rects)
}

unsafe extern "system" fn ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        // Seam's own empty move before it takes focus is never a pointer move to remap.
        if (*(lparam.0 as *const MSLLHOOKSTRUCT)).dwExtraInfo == SEAM_INPUT_TAG {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        if !log::enabled() {
            return on_mouse(code, wparam, lparam);
        }
        let started = Instant::now();
        let res = on_mouse(code, wparam, lparam);
        let ns = started.elapsed().as_nanos() as u64;
        let next = NEXT_NS.take();
        STATS.with(|s| {
            let t = s.get();
            let own = ns - next;
            let (mut own_hist, mut next_hist) = (t.own_hist, t.next_hist);
            own_hist[bucket(own)] += 1;
            next_hist[bucket(next)] += 1;
            s.set(Stats {
                events: t.events + 1,
                total: t.total + ns,
                max: t.max.max(ns),
                own_max: t.own_max.max(own),
                next_max: t.next_max.max(next),
                own_hist,
                next_hist,
                own_over_1ms: t.own_over_1ms + (own >= MS_NS) as u32,
                next_over_1ms: t.next_over_1ms + (next >= MS_NS) as u32,
            });
        });
        res
    }
}

/// Log the hook's timing since the last call.
pub fn log_stats() {
    if log::enabled() {
        command(STATS_LINE);
    }
}

/// Covers every event, not just remaps, and separates our own time from hooks
/// later in the chain.
fn write_stats() {
    let t = STATS.with(Cell::take);
    if t.events > 0 {
        let us = |ns: u64| ns as f64 / 1e3;
        log::info!(
            "hook stats: {} events, avg {:.1}us, max {:.1}us, own max {:.1}us, next hooks max {:.1}us, own_hist={:?} next_hist={:?} own_over_1ms={} next_over_1ms={}",
            t.events,
            t.total as f64 / t.events as f64 / 1e3,
            us(t.max),
            us(t.own_max),
            us(t.next_max),
            t.own_hist,
            t.next_hist,
            t.own_over_1ms,
            t.next_over_1ms
        );
    }
}

unsafe fn call_next(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if !log::enabled() {
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let started = Instant::now();
        let res = CallNextHookEx(None, code, wparam, lparam);
        NEXT_NS.set(started.elapsed().as_nanos() as u64);
        res
    }
}

unsafe fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && wparam.0 as u32 == WM_MOUSEMOVE {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            // Leave injected input (remote desktop, automation, our own moves) alone.
            if info.flags & LLMHF_INJECTED == 0 {
                let started = log::enabled().then(Instant::now);
                let mut prev = POINT::default();
                if GetCursorPos(&mut prev).is_ok() {
                    let (from, pt) = ((prev.x, prev.y), (info.pt.x, info.pt.y));
                    if let Some((to, c)) = target(from, pt)
                        && to != pt
                        && SetCursorPos(to.0, to.1).is_ok()
                    {
                        if let Some(t0) = started {
                            let us = t0.elapsed().as_secs_f64() * 1e6;
                            match c {
                                Some(c) => log::info!(
                                    "remap {from:?} -> {to:?} (raw {pt:?}) border {}->{} {:?} hook {us:.1}us",
                                    c.src,
                                    c.dst,
                                    c.side
                                ),
                                None if log::trace_enabled() => {
                                    log::info!("hold {from:?} at {to:?} (raw {pt:?}) hook {us:.1}us")
                                }
                                None => {}
                            }
                        }
                        return LRESULT(1); // swallow the original move
                    }
                }
            }
        }
        call_next(code, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_are_log2_microseconds_and_the_last_takes_the_rest() {
        let cases = [
            (0, 0),
            (999, 0),
            (1_000, 1),
            (1_999, 1),
            (2_000, 2),
            (3_999, 2),
            (4_000, 3),
            (2_047_999, 11),
            (2_048_000, 12),
            (u64::MAX, 12),
        ];
        for (ns, want) in cases {
            assert_eq!(bucket(ns), want, "{ns}ns");
        }
    }

    #[test]
    fn a_push_starts_again_once_the_hook_goes_out() {
        let edge =
            Crossing { to: (0, 0), src: 0, dst: 1, side: crate::geom::Side::Right, over: 49, glue: None, hold: None };
        let (push, crossed) = Push::default().after(Some(&edge), 60);
        assert!(!crossed && push != Push::default());
        PUSH.set(push);
        // This thread has no hook, so taking it out only drops the push.
        run_command(OFF);
        assert_eq!(PUSH.get(), Push::default());
    }
}
