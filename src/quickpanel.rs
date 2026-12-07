//! The tray's quick panel is a small borderless window of the settings process, started on each click.
//! This is where it goes, when it may open, and how it is found again: the placement against the taskbar,
//! the guard against reopening, and the Win32 calls gpui has no options for.

use crate::config::Config;
use crate::zones::Rect;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// The window's title, which finds it from its own process and from the next one.
pub const TITLE: &str = "Seam quick panel";
/// The card's width, in logical pixels.
pub const CARD_WIDTH: f32 = 360.;
/// The clear space round the card, in logical pixels: its shadow, and how far it sits from the work area's edges.
pub const MARGIN: f32 = 12.;
/// A click on the tray icon this soon after the panel closed on losing focus is the click that took the focus.
pub const REOPEN_GUARD_MS: u64 = 400;

/// The side of the screen the taskbar is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// The side the taskbar is on. With the icon's `anchor` it is the side of the work area the anchor is
/// nearest, which also holds for a taskbar that hides (the work area is then the whole screen). Without
/// one it is the side where the work area is furthest in from the screen, and the bottom if none is.
pub fn taskbar_edge(monitor: Rect, work: Rect, anchor: Option<(i32, i32)>) -> Edge {
    if let Some((x, y)) = anchor {
        let near = [
            (Edge::Bottom, (y - (work.y + work.h)).abs()),
            (Edge::Right, (x - (work.x + work.w)).abs()),
            (Edge::Left, (x - work.x).abs()),
            (Edge::Top, (y - work.y).abs()),
        ];
        return near
            .into_iter()
            .fold((Edge::Bottom, i32::MAX), |best, next| if next.1 < best.1 { next } else { best })
            .0;
    }
    let insets = [
        (Edge::Bottom, monitor.y + monitor.h - (work.y + work.h)),
        (Edge::Right, monitor.x + monitor.w - (work.x + work.w)),
        (Edge::Left, work.x - monitor.x),
        (Edge::Top, work.y - monitor.y),
    ];
    insets.into_iter().fold((Edge::Bottom, 0), |best, next| if next.1 > best.1 { next } else { best }).0
}

/// Where a window of `size` (physical pixels) goes: against the corner of the work area nearest the
/// taskbar, which is bottom right for a bottom or right taskbar, bottom left for a left one and top
/// right for one on top. It is made smaller if the work area is.
pub fn place(monitor: Rect, work: Rect, (width, height): (i32, i32), anchor: Option<(i32, i32)>) -> Rect {
    let edge = taskbar_edge(monitor, work, anchor);
    let (w, h) = (width.min(work.w), height.min(work.h));
    let x = if edge == Edge::Left { work.x } else { work.x + work.w - w };
    let y = if edge == Edge::Top { work.y } else { work.y + work.h - h };
    Rect { x, y, w, h }
}

/// Whether a tray click at `now` is the one that closed the panel, which `closed` (ms since the epoch)
/// was closed by losing focus.
pub fn reopen_blocked(closed: Option<u64>, now: u64) -> bool {
    closed.is_some_and(|at| now >= at && now - at < REOPEN_GUARD_MS)
}

/// A window size in physical pixels at `dpi`, from logical pixels.
pub fn scaled(logical: f32, dpi: u32) -> i32 {
    (logical * dpi as f32 / 96.).round() as i32
}

/// The point the tray passes, "x,y".
pub fn parse_anchor(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// The icon's anchor point in a `NIN_SELECT` message's `wParam`: x in the low word and y in the high
/// one, each signed (a screen to the left of or above the main one has negative coordinates).
pub fn anchor_of(wparam: usize) -> (i32, i32) {
    (i32::from((wparam & 0xffff) as u16 as i16), i32::from(((wparam >> 16) & 0xffff) as u16 as i16))
}

/// The screen a point is on: its handle (gpui's display id), its rect and work area in physical
/// pixels, and its DPI.
pub struct Screen {
    pub handle: u64,
    pub monitor: Rect,
    pub work: Rect,
    pub dpi: u32,
    /// The icon's anchor point, when the tray gave one.
    pub anchor: Option<(i32, i32)>,
}

/// The screen at `at`, or the one under the pointer when there is no point.
pub fn screen_at(at: Option<(i32, i32)>) -> Option<Screen> {
    unsafe {
        let (x, y) = match at {
            Some(point) => point,
            None => {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt).ok()?;
                (pt.x, pt.y)
            }
        };
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (0u32, 0u32);
        let dpi = match GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) {
            Ok(()) if dx > 0 => dx,
            _ => 96,
        };
        let rect = |r: windows::Win32::Foundation::RECT| Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        };
        Some(Screen {
            handle: monitor.0 as u64,
            monitor: rect(info.rcMonitor),
            work: rect(info.rcWork),
            dpi,
            anchor: at,
        })
    }
}

/// One quick panel at a time. If one is already open this closes it and returns true: a second
/// click on the tray icon while it shows is a close.
pub fn close_open_one() -> bool {
    unsafe {
        // The mutex stays held until this process exits.
        let _ = CreateMutexW(None, true, w!("Local\\Seam.QuickPanel"));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        if let Ok(open) = FindWindowW(None, w!("Seam quick panel")) {
            let _ = PostMessageW(Some(open), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        true
    }
}

/// Put the panel's window (a rect in physical pixels), above other windows and without taking focus.
pub fn place_window(rect: Rect) -> bool {
    let Some(window) = crate::panelwin::find(TITLE) else { return false };
    unsafe {
        let keep = SWP_NOACTIVATE.0;
        // Moving first settles any change of scaling, which would otherwise replace the size set next.
        let _ =
            SetWindowPos(window, Some(HWND_TOPMOST), rect.x, rect.y, 0, 0, SET_WINDOW_POS_FLAGS(keep | SWP_NOSIZE.0));
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), rect.x, rect.y, rect.w, rect.h, SET_WINDOW_POS_FLAGS(keep));
    }
    true
}

/// Take the panel off the screen at once, for a close that waits for an answer.
pub fn hide_window() {
    if let Some(window) = crate::panelwin::find(TITLE) {
        unsafe {
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

/// Lets a window this process starts come to the front.
pub fn allow_foreground() {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

fn closed_file() -> PathBuf {
    Config::path().with_file_name("quick-closed.txt")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The panel closed on losing focus: a click on the tray icon right after is the one that did it.
pub fn note_closed() {
    let _ = std::fs::write(closed_file(), now_ms().to_string());
}

/// A click now is the one that closed the panel.
pub fn closed_just_now() -> bool {
    let closed = std::fs::read_to_string(closed_file()).ok().and_then(|t| t.trim().parse().ok());
    reopen_blocked(closed, now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    /// 1920 x 1080 with a 48 px taskbar on each edge in turn.
    const MAIN: Rect = rect(0, 0, 1920, 1080);
    const BOTTOM: Rect = rect(0, 0, 1920, 1032);
    const TOP: Rect = rect(0, 48, 1920, 1032);
    const LEFT: Rect = rect(48, 0, 1872, 1080);
    const RIGHT: Rect = rect(0, 0, 1872, 1080);
    const SIZE: (i32, i32) = (384, 500);

    #[test]
    fn the_taskbar_is_where_the_work_area_is_furthest_in() {
        assert_eq!(
            [BOTTOM, TOP, LEFT, RIGHT].map(|work| taskbar_edge(MAIN, work, None)),
            [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right]
        );
        // No taskbar, or one that hides, leaves the whole screen: the bottom.
        assert_eq!(taskbar_edge(MAIN, MAIN, None), Edge::Bottom);
    }

    #[test]
    fn the_panel_sits_in_the_corner_nearest_the_taskbar_on_each_edge() {
        assert_eq!(place(MAIN, BOTTOM, SIZE, None), rect(1536, 532, 384, 500));
        assert_eq!(place(MAIN, RIGHT, SIZE, None), rect(1488, 580, 384, 500));
        assert_eq!(place(MAIN, LEFT, SIZE, None), rect(48, 580, 384, 500));
        assert_eq!(place(MAIN, TOP, SIZE, None), rect(1536, 48, 384, 500));
    }

    #[test]
    fn the_anchor_picks_the_edge_even_when_the_taskbar_hides() {
        // An auto-hidden taskbar leaves the work area as big as the screen, so only the icon says where it is.
        let at = |x, y| Some((x, y));
        assert_eq!(place(MAIN, MAIN, SIZE, at(1800, 1070)), rect(1536, 580, 384, 500));
        assert_eq!(place(MAIN, MAIN, SIZE, at(1800, 5)), rect(1536, 0, 384, 500));
        assert_eq!(place(MAIN, MAIN, SIZE, at(5, 700)), rect(0, 580, 384, 500));
        assert_eq!(place(MAIN, MAIN, SIZE, at(1915, 700)), rect(1536, 580, 384, 500));
        assert_eq!(taskbar_edge(MAIN, MAIN, at(1915, 700)), Edge::Right);
        // A shown taskbar: the icon sits in it, past the work area, and the same edge comes out.
        assert_eq!(taskbar_edge(MAIN, TOP, at(1800, 20)), Edge::Top);
        assert_eq!(taskbar_edge(MAIN, LEFT, at(20, 600)), Edge::Left);
        // A docked toolbar on the left doesn't turn a bottom taskbar into a left one.
        let both = rect(100, 0, 1820, 1032);
        assert_eq!(taskbar_edge(MAIN, both, at(1800, 1060)), Edge::Bottom);
        assert_eq!(taskbar_edge(MAIN, both, None), Edge::Left);
        // On a second screen, from its own work area.
        let monitor = rect(1920, 0, 2560, 1440);
        assert_eq!(place(monitor, monitor, SIZE, at(2000, 3)), rect(4096, 0, 384, 500));
    }

    #[test]
    fn a_scaled_screen_places_the_window_in_physical_pixels() {
        // 150%: the work area is physical, so the size is scaled before it is placed.
        let monitor = rect(0, 0, 2880, 1620);
        let work = rect(0, 0, 2880, 1548);
        let size = (scaled(384., 144), scaled(500., 144));
        assert_eq!(place(monitor, work, size, Some((2800, 1600))), rect(2304, 798, 576, 750));
    }

    #[test]
    fn a_second_screen_places_from_its_own_work_area() {
        // To the right of the main one, taller, with the taskbar at the bottom, and one to the left
        // of it that is above the main one's top.
        let monitor = rect(1920, -200, 2560, 1440);
        let work = rect(1920, -200, 2560, 1392);
        assert_eq!(place(monitor, work, SIZE, None), rect(4096, 692, 384, 500));
        let monitor = rect(-1280, -720, 1280, 720);
        let work = rect(-1280, -720 + 40, 1280, 680);
        assert_eq!(place(monitor, work, SIZE, None), rect(-384, -720 + 40, 384, 500));
    }

    #[test]
    fn a_work_area_smaller_than_the_panel_shrinks_it() {
        assert_eq!(place(MAIN, rect(0, 0, 1920, 400), (384, 900), None), rect(1536, 0, 384, 400));
        assert_eq!(place(MAIN, rect(0, 0, 300, 1032), (384, 500), None), rect(0, 532, 300, 500));
    }

    #[test]
    fn a_click_just_after_the_panel_closed_is_the_one_that_closed_it() {
        assert!(reopen_blocked(Some(10_000), 10_000));
        assert!(reopen_blocked(Some(10_000), 10_399));
        assert!(!reopen_blocked(Some(10_000), 10_400));
        assert!(!reopen_blocked(None, 10_000));
        // A clock that went back is no reason to refuse.
        assert!(!reopen_blocked(Some(10_000), 9_000));
    }

    #[test]
    fn the_anchor_is_two_signed_words() {
        assert_eq!(anchor_of(0x0438_0780), (1920, 1080));
        assert_eq!(anchor_of(0x0010_FFF0), (-16, 16));
        assert_eq!(anchor_of(0xFF38_0780), (1920, -200));
        assert_eq!(parse_anchor("1920,1080"), Some((1920, 1080)));
        assert_eq!(parse_anchor("-16, 16"), Some((-16, 16)));
        assert_eq!(parse_anchor("1920"), None);
        assert_eq!(parse_anchor("a,b"), None);
    }

    #[test]
    fn logical_sizes_scale_with_the_screen() {
        assert_eq!((scaled(384., 96), scaled(384., 144), scaled(12., 120)), (384, 576, 15));
    }
}
