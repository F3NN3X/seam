//! Find the pointer, on screen: the locator, a ring or a dimmed screen with a bright circle
//! at the pointer, and the ripple at a click. They live on a thread of their own, started the
//! first time one is wanted and idle in `GetMessage` between cues, so nothing runs while none
//! shows. The windows are click-through, topmost tool windows that never take focus, so they
//! are never in Alt+Tab and never block a click. They are kept out of screen captures, as Jump's
//! preview is, unless the setting **Show in recordings and streams** is on.
//!
//! They stack above Spotlight's dim, which sits below the window in use or just above the
//! windows that aren't topmost, so a locator ring and its halo always show over it. The rules
//! (the shake, the frames) are `seam::locate`'s; the tray decides whether a cue may show, and
//! nothing here is asked for while Seam stands aside for a game or Line Up is open.

use crate::log;
use seam::locate::{self, LocateSettings, Look};
use seam::{palette, winver};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;
use surface::{HALO_PX, Rgb, Surface, keep_out_of_captures, paint_ring};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

mod surface;

/// To the tray window: something asks for a cue. wparam is one of the kinds below, and for a
/// press lparam is the point, x low and y high, as in `mousewatch`.
pub const WM_APP_LOCATE: u32 = WM_APP + 56;
/// The pointer was shaken.
pub const KIND_SHAKE: usize = 0;
/// A left button went down.
pub const KIND_LEFT: usize = 1;
/// A right button went down.
pub const KIND_RIGHT: usize = 2;
/// The pointer landed from a jump.
pub const KIND_JUMP: usize = 3;
/// To the thread: show the locator.
const MSG_LOCATE: u32 = WM_APP + 1;
/// To the thread: a ripple at the point in lparam, for the left button if wparam is 1.
const MSG_RIPPLE: u32 = WM_APP + 2;
const CLASS: PCWSTR = w!("SeamLocate");
/// The dim's class, with a black background.
const DIM_CLASS: PCWSTR = w!("SeamLocateDim");
/// How often a cue is stepped.
const FRAME_MS: u32 = 16;
/// The most ripples at once; the oldest goes when another comes.
const MAX_RIPPLES: usize = 6;
/// A ripple's largest radius, and a ring's thickness, in pixels at 100% scale.
const RIPPLE_RADIUS_PX: f32 = 36.0;
const RIPPLE_THICKNESS_PX: f32 = 3.0;

/// The thread, 0 until it runs.
static THREAD: Mutex<u32> = Mutex::new(0);
static SETTINGS: Mutex<Option<LocateSettings>> = Mutex::new(None);
/// The tray window, told when the pointer lands from a jump.
static OWNER: AtomicIsize = AtomicIsize::new(0);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn settings() -> LocateSettings {
    locked(&SETTINGS).clone().unwrap_or_default()
}

/// The tray window to tell, and what the cues look like, from now on.
pub fn configure(owner: isize, set: &LocateSettings) {
    OWNER.store(owner, Ordering::SeqCst);
    *locked(&SETTINGS) = Some(set.clone());
}

/// The pointer landed from a jump: ask the tray for a locator, if one is wanted there. Called
/// from any thread; the tray decides.
pub fn landed() {
    if !settings().after_jump {
        return;
    }
    let owner = HWND(OWNER.load(Ordering::SeqCst) as *mut _);
    if !owner.is_invalid() {
        unsafe {
            let _ = PostMessageW(Some(owner), WM_APP_LOCATE, WPARAM(KIND_JUMP), LPARAM(0));
        }
    }
}

/// Show the locator where the pointer is.
pub fn locate() {
    post(MSG_LOCATE, 0, 0);
}

/// Show a ripple at a click at `at`, in physical pixels.
pub fn ripple(left: bool, at: (i32, i32)) {
    let point = (at.0 as u16 as isize) | ((at.1 as u16 as isize) << 16);
    post(MSG_RIPPLE, usize::from(left), point);
}

/// End the thread and its cues when Seam quits.
pub fn shutdown() {
    let id = std::mem::take(&mut *locked(&THREAD));
    if id != 0 {
        unsafe {
            let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn post(message: u32, wparam: usize, lparam: isize) {
    let mut thread = locked(&THREAD);
    // Only a thread that is gone (it panicked) is started again, and once: a post can fail for
    // a full queue too, and then the thread is still there.
    let mut restarted = false;
    loop {
        if *thread == 0 {
            *thread = start();
        }
        if *thread == 0 {
            return;
        }
        match unsafe { PostThreadMessageW(*thread, message, WPARAM(wparam), LPARAM(lparam)) } {
            Ok(()) => return,
            Err(e) if !restarted && e.code() == ERROR_INVALID_THREAD_ID.to_hresult() => {
                restarted = true;
                *thread = 0;
            }
            Err(_) => return,
        }
    }
}

/// Start the thread and wait for its id. Zero if it couldn't start.
fn start() -> u32 {
    let (ready, wait) = channel();
    let spawned = std::thread::Builder::new().name("seam-locate".into()).spawn(move || run(ready));
    match spawned {
        Ok(_) => wait.recv().unwrap_or(0),
        Err(e) => {
            log::info!("locate: couldn't start: {e}");
            0
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// The screen scale of the monitor at `pt`, 1.0 at 96 dpi, and the monitor's rect.
fn monitor_at(pt: POINT) -> (f32, RECT) {
    unsafe {
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (dx.max(96) as f32 / 96.0, info.rcMonitor)
    }
}

fn cursor() -> Option<POINT> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok().map(|()| pt)
}

/// A colour of a setting as RGB, or the contrast theme's `theme` colour while one is on.
fn colour(value: &str, theme: SYS_COLOR_INDEX) -> Rgb {
    let c = if winver::high_contrast() {
        unsafe { GetSysColor(theme) }
    } else {
        palette::resolve(value, "accent").unwrap_or(0x00D7_7800)
    };
    ((c & 0xFF) as u8, (c >> 8 & 0xFF) as u8, (c >> 16 & 0xFF) as u8)
}

/// How much of 255 an opacity is.
fn alpha_byte(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The dimmed screen: one black window of the screen's size with a round hole at the pointer,
/// faded by its window alpha. A region and a constant alpha cost no bitmap, where a per-pixel
/// one would be about 33 MB at 4K to build and send on every step of the fade. The hole's edge
/// is a pixel stair, which the ring over it hides.
struct Dim {
    hwnd: HWND,
}

impl Dim {
    fn new(screen: RECT, hole: POINT, radius: f32, recorded: bool) -> Option<Dim> {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                DIM_CLASS,
                PCWSTR::null(),
                WS_POPUP,
                screen.left,
                screen.top,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?;
            keep_out_of_captures(hwnd, recorded);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
            let (w, h) = (screen.right - screen.left, screen.bottom - screen.top);
            let _ = SetWindowPos(hwnd, None, screen.left, screen.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let r = radius.round() as i32;
            let (cx, cy) = (hole.x - screen.left, hole.y - screen.top);
            let whole = CreateRectRgn(0, 0, w, h);
            let round = CreateEllipticRgn(cx - r, cy - r, cx + r, cy + r);
            CombineRgn(Some(whole), Some(whole), Some(round), RGN_DIFF);
            let _ = DeleteObject(round.into());
            // The window owns the region from here on.
            if SetWindowRgn(hwnd, Some(whole), false) == 0 {
                let _ = DeleteObject(whole.into());
            }
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            Some(Dim { hwnd })
        }
    }

    /// How dark it is, as a share of its darkest.
    fn fade(&self, share: f32) {
        let alpha = alpha_byte(locate::DIM_ALPHA * share);
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }
}

impl Drop for Dim {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The locator on screen: a ring, and with the dim look a dimmed screen under it. The ring is
/// painted once for each size it takes while it closes in and then only moved (`SetWindowPos`)
/// with the pointer and faded (`SourceConstantAlpha`, no bitmap sent), so while the pointer
/// moves a step costs a window move, not a repaint of up to 830 px square at 4K and 200%. With
/// the dim look the ring and the dim stay where the pointer was when they came up.
struct Locator {
    ring: Surface,
    dim: Option<Dim>,
    started: Instant,
    total_ms: u32,
    animate: bool,
    /// The circle's radius and the ring's thickness, in the screen's pixels, fixed by the screen
    /// the pointer was on when it came up.
    radius: f32,
    thickness: f32,
    colour: Rgb,
    /// Where the ring is, its middle.
    at: POINT,
    /// What was last painted and set: the size in 64ths and the opacity.
    last: Option<(u32, u8)>,
}

impl Locator {
    fn new(set: &LocateSettings, animate: bool) -> Option<Locator> {
        let pt = cursor()?;
        let (scale, screen) = monitor_at(pt);
        let radius = set.diameter_px() as f32 * scale / 2.0;
        let thickness = (radius / 8.0).max(3.0 * scale);
        // Room for the ring at its biggest, when it closes in, and its halo.
        let side = ((radius * 1.5 + thickness + HALO_PX + 2.0) * 2.0).ceil() as i32;
        let dim =
            if set.look_kind() == Look::Dim { Dim::new(screen, pt, radius, set.show_in_recordings) } else { None };
        let ring = Surface::new(CLASS, side, side, set.show_in_recordings)?;
        let colour = colour(&set.color, COLOR_HIGHLIGHT);
        Some(Locator {
            ring,
            dim,
            started: Instant::now(),
            total_ms: set.show_ms(),
            animate,
            radius,
            thickness,
            colour,
            at: pt,
            last: None,
        })
    }

    /// Paint the frame for now. False once the locator is over.
    fn step(&mut self) -> bool {
        let elapsed = self.started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
        let Some(frame) = locate::locator_frame(elapsed, self.total_ms, self.animate) else {
            return false;
        };
        let alpha = alpha_byte(frame.alpha);
        let follows = self.dim.is_none();
        let scale = if follows { frame.scale } else { 1.0 };
        let size = (scale * 64.0) as u32;
        let pt = if follows { cursor().unwrap_or(self.at) } else { self.at };
        let side = self.ring.w;
        let corner = (pt.x - side / 2, pt.y - side / 2);
        match self.last {
            Some((was, _)) if was == size => {
                if self.last.map(|l| l.1) != Some(alpha) {
                    self.ring.blend(alpha);
                }
                if (pt.x, pt.y) != (self.at.x, self.at.y) {
                    self.ring.move_to(corner);
                }
            }
            _ => {
                paint_ring(self.ring.pixels(), side, self.colour, self.radius * scale, self.thickness, 1.0, 0.0);
                self.ring.present(corner, alpha);
            }
        }
        if let (Some(dim), Some((_, was))) = (&self.dim, self.last) {
            if was != alpha {
                dim.fade(frame.alpha);
            }
        } else if let Some(dim) = &self.dim {
            dim.fade(frame.alpha);
        }
        self.at = pt;
        self.last = Some((size, alpha));
        true
    }
}

/// One ripple on screen.
struct Ripple {
    surface: Surface,
    started: Instant,
    animate: bool,
    centre: POINT,
    radius: f32,
    thickness: f32,
    colour: Rgb,
}

impl Ripple {
    fn new(left: bool, at: POINT, set: &LocateSettings, animate: bool) -> Option<Ripple> {
        let (scale, _) = monitor_at(at);
        let (radius, thickness) = (RIPPLE_RADIUS_PX * scale, RIPPLE_THICKNESS_PX * scale);
        let side = ((radius + thickness + HALO_PX + 2.0) * 2.0).ceil() as i32;
        let surface = Surface::new(CLASS, side, side, set.show_in_recordings)?;
        let colour = if left {
            colour(&set.ripple_left_color, COLOR_HIGHLIGHT)
        } else {
            colour(&set.ripple_right_color, COLOR_WINDOWTEXT)
        };
        Some(Ripple { surface, started: Instant::now(), animate, centre: at, radius, thickness, colour })
    }

    fn step(&mut self) -> bool {
        let elapsed = self.started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
        let Some(frame) = locate::ripple_frame(elapsed, self.animate) else {
            return false;
        };
        let side = self.surface.w;
        paint_ring(
            self.surface.pixels(),
            side,
            self.colour,
            self.radius * frame.scale,
            self.thickness,
            frame.alpha,
            0.2,
        );
        self.surface.present((self.centre.x - side / 2, self.centre.y - side / 2), 255);
        true
    }
}

/// What is on screen now, and the timer that steps it while anything is.
#[derive(Default)]
struct Cues {
    locator: Option<Locator>,
    ripples: Vec<Ripple>,
    timer: usize,
}

impl Cues {
    fn locate(&mut self) {
        let set = settings();
        // The new one is painted and shown before the old one is dropped, so showing it again
        // leaves no gap. It comes in from clear, so the two cross-fade rather than flash.
        let mut next = Locator::new(&set, winver::animation_effects());
        if let Some(n) = next.as_mut() {
            n.step();
        }
        self.locator = next;
    }

    fn ripple(&mut self, left: bool, at: POINT) {
        if self.ripples.len() >= MAX_RIPPLES {
            self.ripples.remove(0);
        }
        if let Some(ripple) = Ripple::new(left, at, &settings(), winver::animation_effects()) {
            self.ripples.push(ripple);
            self.step();
        }
    }

    /// Paint every cue's next frame, and drop the ones that are over.
    fn step(&mut self) {
        if self.locator.as_mut().is_some_and(|l| !l.step()) {
            self.locator = None;
        }
        self.ripples.retain_mut(Ripple::step);
    }

    /// The timer runs while a cue shows and not a moment longer.
    fn keep_timer(&mut self) {
        let active = self.locator.is_some() || !self.ripples.is_empty();
        unsafe {
            if active && self.timer == 0 {
                self.timer = SetTimer(None, 0, FRAME_MS, None);
            } else if !active && self.timer != 0 {
                let _ = KillTimer(None, self.timer);
                self.timer = 0;
            }
        }
    }
}

fn run(ready: Sender<u32>) {
    unsafe {
        let mut msg = MSG::default();
        // Creates this thread's queue, so posting to it can't fail once `ready` is sent.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc); // fails harmlessly if already registered
        let dim = WNDCLASSEXW { lpszClassName: DIM_CLASS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..wc };
        RegisterClassExW(&dim);
        let mut cues = Cues::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                MSG_LOCATE => cues.locate(),
                MSG_RIPPLE => {
                    let at = POINT { x: msg.lParam.0 as i16 as i32, y: (msg.lParam.0 >> 16) as i16 as i32 };
                    cues.ripple(msg.wParam.0 == 1, at);
                }
                WM_TIMER if msg.hwnd.is_invalid() => cues.step(),
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            cues.keep_timer();
        }
        cues.locator = None;
        cues.ripples.clear();
        if cues.timer != 0 {
            let _ = KillTimer(None, cues.timer);
        }
    }
}
