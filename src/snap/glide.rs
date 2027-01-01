//! Tiled windows glide to their places instead of jumping there. A thread of its own moves
//! the real windows a little at each refresh of the screen. Every move is only posted, and
//! an app gets its next one once it has taken the one before, so a slow app shows fewer
//! steps and is never left behind with a queue of them. Each glide ends with the exact
//! place, and the snapping checks it as any other move.

use super::*;
use std::sync::{Condvar, MutexGuard};
use std::time::Duration;
use windows::Win32::Graphics::Dwm::DwmFlush;

/// How long a glide takes.
pub(super) const GLIDE_MS: u32 = 180;
/// A step when Windows won't say when the screen refreshes.
const STEP: Duration = Duration::from_millis(8);

struct Glide {
    hwnd: isize,
    /// The place of its visible frame, by which the snapping knows the move.
    target: Rect,
    /// The window's own rect, borders included, before and after.
    from: Rect,
    to: Rect,
    started: Instant,
    /// The last place posted, and where the window was then.
    posted: Option<(Rect, Rect)>,
}

static GLIDES: Mutex<Vec<Glide>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();
static THREAD: Mutex<bool> = Mutex::new(false);

fn glides() -> MutexGuard<'static, Vec<Glide>> {
    GLIDES.lock().unwrap_or_else(|e| e.into_inner())
}

/// How far along a glide is, from 0 to 1: fast first, then easing into its place.
fn eased(elapsed: Duration) -> f32 {
    let t = (elapsed.as_secs_f32() * 1000.0 / GLIDE_MS as f32).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The rect `along` the way between two. Each edge moves on its own, so tiles that share a
/// gap keep it on the way.
fn between(from: Rect, to: Rect, along: f32) -> Rect {
    let mix = |a: i32, b: i32| a + ((b - a) as f32 * along).round() as i32;
    let (x, y) = (mix(from.x, to.x), mix(from.y, to.y));
    let (right, bottom) = (mix(from.x + from.w, to.x + to.w), mix(from.y + from.h, to.y + to.h));
    Rect { x, y, w: (right - x).max(1), h: (bottom - y).max(1) }
}

/// Whether an app has yet to take the last step: nothing about its window changed since.
fn behind(posted: Option<(Rect, Rect)>, now: Rect) -> bool {
    posted.is_some_and(|(to, was)| to != was && now == was)
}

/// Windows shows animations, and this isn't a remote session, where each step is sent over the wire.
pub(super) fn allowed() -> bool {
    seam::winver::animation_effects() && unsafe { GetSystemMetrics(SM_REMOTESESSION) } == 0
}

/// Whether the window glides to this place now.
pub(super) fn heading(hwnd: isize, target: Rect) -> bool {
    glides().iter().any(|g| g.hwnd == hwnd && g.target == target)
}

/// Glide a window's visible frame to `target`. False when it can't, and the caller moves it.
pub(super) fn start(h: HWND, target: Rect) -> bool {
    let Some(from) = winutil::window_rect(h).filter(|_| ready()) else { return false };
    let to = zones::frame_adjust(target, from, winutil::visible_rect(h).unwrap_or(from));
    let hwnd = h.0 as isize;
    let mut list = glides();
    list.retain(|g| g.hwnd != hwnd);
    list.push(Glide { hwnd, target, from, to, started: Instant::now(), posted: None });
    drop(list);
    WAKE.notify_one();
    true
}

/// A window stops where it is, as when it is dragged. Whether it was gliding.
pub(super) fn stop(hwnd: isize) -> bool {
    let mut list = glides();
    let n = list.len();
    list.retain(|g| g.hwnd != hwnd);
    list.len() != n
}

/// The thread runs, or could be started.
fn ready() -> bool {
    let mut running = THREAD.lock().unwrap_or_else(|e| e.into_inner());
    if !*running {
        *running = std::thread::Builder::new().name("seam-glide".into()).spawn(run).is_ok();
    }
    *running
}

fn run() {
    loop {
        let mut list = glides();
        while list.is_empty() {
            list = WAKE.wait(list).unwrap_or_else(|e| e.into_inner());
        }
        // Posted under the lock, so nothing is sent to a window after `stop`.
        list.retain_mut(step);
        drop(list);
        if unsafe { DwmFlush() }.is_err() {
            std::thread::sleep(STEP);
        }
    }
}

/// Post a glide's next place. False once it has sent the last one.
fn step(g: &mut Glide) -> bool {
    let h = hwnd_of(g.hwnd);
    let Some(now) = winutil::window_rect(h) else { return false };
    let along = eased(g.started.elapsed());
    let last = along >= 1.0;
    if !last && behind(g.posted, now) {
        return true;
    }
    let r = if last { g.to } else { between(g.from, g.to, along) };
    if last || g.posted.is_none_or(|(at, _)| at != r) {
        unsafe {
            let _ = SetWindowPos(h, None, r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        g.posted = Some((r, now));
    }
    !last
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Rect = Rect { x: 0, y: 0, w: 1000, h: 800 };
    const HALF: Rect = Rect { x: 0, y: 0, w: 500, h: 800 };

    #[test]
    fn a_glide_starts_and_ends_exactly_and_slows_down() {
        let at = |ms| eased(Duration::from_millis(ms));
        assert_eq!((at(0), at(180), at(900)), (0.0, 1.0, 1.0));
        assert!(at(90) > 0.8, "most of the way by half time");
        assert!((1..18).all(|i| at(i * 10) > at((i - 1) * 10)), "never back");
        assert_eq!((between(LEFT, HALF, 0.0), between(LEFT, HALF, 1.0)), (LEFT, HALF));
    }

    #[test]
    fn two_tiles_keep_their_gap_on_the_way() {
        let (a, b) = (Rect { x: 8, y: 8, w: 700, h: 500 }, Rect { x: 716, y: 8, w: 1196, h: 500 });
        let (to_a, to_b) = (Rect { w: 948, ..a }, Rect { x: 964, w: 948, ..b });
        for i in 0..=20 {
            let (a, b) = (between(a, to_a, i as f32 / 20.0), between(b, to_b, i as f32 / 20.0));
            assert_eq!(b.x - (a.x + a.w), 8, "step {i}");
            assert_eq!(b.x + b.w, 1912, "the far edge stays");
        }
    }

    #[test]
    fn an_app_that_has_not_moved_gets_no_more_steps() {
        assert!(!behind(None, LEFT), "the first step goes");
        assert!(behind(Some((HALF, LEFT)), LEFT), "it hasn't taken it");
        assert!(!behind(Some((HALF, LEFT)), HALF));
        let near = Rect { w: 510, ..HALF };
        assert!(!behind(Some((HALF, LEFT)), near), "a terminal takes the nearest size it can");
    }
}
