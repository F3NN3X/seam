//! Jump to a screen: a preview of every screen, scaled to fit on the one under the pointer,
//! where a click or a key puts the pointer. A click lands at the same place on the real
//! screen; a number, P, the arrows, Home and End go to a screen's middle, and Shift with
//! the arrows moves a marker that Enter goes to. Esc, a right-click or another app taking
//! the focus closes it. The rules are `seam::jump`'s; this draws them and moves the pointer.
//!
//! It lives on a thread of its own, started the first time and kept, with one window it
//! shows and hides. That window is a tool window of Seam's own process, so it never shows
//! in Alt+Tab and the foreground hooks, which skip Seam's process, never count it. It is
//! kept out of screen captures, its own included. Between opens its region is empty, and
//! it is revealed only once its first frame is composed, so it never flashes.

use crate::geom::Rect;
use crate::log;
use crate::showlayout::{Color, fill, rgb, text};
use seam::jump::{self, JumpSettings, Marker, Preview};
use seam::{palette, winver};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

mod capture;
mod draw;
mod pointer;
mod window;

pub use pointer::direct as move_pointer;
pub use window::{close, is_open, show, shutdown};

/// Asks the preview's thread to open, with the spec in `PENDING`.
const WM_APP_JUMP_SHOW: u32 = WM_APP + 42;
/// Asks the preview's thread to close.
const WM_APP_JUMP_CLOSE: u32 = WM_APP + 43;
/// The mouse left the window after `TrackMouseEvent`. Windows keeps it with the common
/// controls, a feature Seam doesn't otherwise need.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Steps the crossfades on.
const TIMER_FADE: usize = 1;
/// Looks once more, a little after a jump that let go of a clip, whether the game clipped the
/// pointer again as it lost the focus.
const TIMER_SETTLE: usize = 2;
const SETTLE_MS: u32 = 100;
/// How many times the check waits for the state before it gives up.
const SETTLE_TRIES: u8 = 5;
const FADE_STEP_MS: u32 = 15;
/// How long a picture takes to fade in over its placeholder.
const FADE_MS: u128 = 100;
/// How long an open waits for the picture of the screen under the pointer before it shows.
const FIRST_PICTURE_MS: u64 = 60;

const CLASS: PCWSTR = w!("SeamJump");
const SCREEN_CLASS: PCWSTR = w!("SeamJumpScreen");

/// What the preview needs to open.
pub struct Spec {
    /// The screens in Seam's order, mirrored ones left out.
    pub screens: Vec<jump::Screen>,
    /// Every screen's rect in Seam's order, mirrors too, for their number keys.
    pub all: Vec<Rect>,
    pub settings: JumpSettings,
    /// Opened from the API, which has to earn focus.
    pub from_api: bool,
    /// When the key was pressed, for the log's time to show.
    pub pressed: Instant,
}

/// The preview as it is open.
struct State {
    hwnd: HWND,
    /// One empty window per screen, for screen readers.
    children: Vec<HWND>,
    screens: Vec<jump::Screen>,
    /// Every screen's rect, mirrors too.
    all: Vec<Rect>,
    preview: Preview,
    look: draw::Look,
    /// Each screen's placeholder and picture.
    pics: Vec<draw::Pic>,
    /// The screen under the pointer when it opened, by index.
    here: usize,
    hover: Option<usize>,
    marker: Option<Marker>,
    /// The thumbnail a left button went down on.
    press: Option<usize>,
    generation: u64,
    /// The clip that held the pointer before the preview opened.
    clip: Option<Rect>,
    /// The window in front before the preview opened, which a cancel gives the focus back to.
    before: isize,
    /// Windows tells it when the mouse leaves, to take the outline off.
    tracking: bool,
    /// Where the last jump put the pointer and the input tick right after it, for the check
    /// after it that a game hasn't clipped it again.
    settle: Option<((i32, i32), u32)>,
    free_game_pointer: bool,
    /// Windows' Animation effects are on, so pictures fade in.
    animate: bool,
    /// Revealed: its region is whole.
    shown: bool,
    /// The name last given to a screen reader, so it hears a change once.
    spoken: String,
}

impl State {
    fn rects(&self) -> Vec<Rect> {
        self.screens.iter().map(|s| s.rect).collect()
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The preview's thread, 0 until it runs.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// The preview is open.
static OPEN: AtomicBool = AtomicBool::new(false);
/// The spec of the open the thread was asked for.
static PENDING: Mutex<Option<Spec>> = Mutex::new(None);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The effective DPI of the screen at `r`, at least 96.
fn dpi_at(r: Rect) -> u32 {
    let rc = RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(96)
}
