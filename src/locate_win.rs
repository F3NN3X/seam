//! Find the pointer, on screen: the locator, a ring or a dimmed screen with a bright circle
//! at the pointer, and the ripple at a click. They live on a thread of their own, started the
//! first time one is wanted and idle in `GetMessage` between cues, so nothing runs while none
//! shows. The windows are click-through, topmost tool windows that never take focus, so they
//! are never in Alt+Tab and never block a click. They are not kept out of screen captures.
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
use surface::{HALO_PX, Rgb, Surface, paint_dim, paint_ring};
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
    if *thread == 0 {
        *thread = start();
    }
    if *thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(*thread, message, WPARAM(wparam), LPARAM(lparam));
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

/// The locator on screen.
struct Locator {
    surface: Surface,
    look: Look,
    started: Instant,
    total_ms: u32,
    animate: bool,
    /// The circle's radius and the ring's thickness, in the screen's pixels.
    radius: f32,
    thickness: f32,
    colour: Rgb,
    /// The screen's top left, for a dim, which fills the screen it was shown on.
    origin: (i32, i32),
    /// What was last painted, so a frame that looks the same isn't painted again.
    last: Option<(i32, i32, u8, u8)>,
}

impl Locator {
    fn new(set: &LocateSettings, animate: bool) -> Option<Locator> {
        let pt = cursor()?;
        let (scale, screen) = monitor_at(pt);
        let radius = set.diameter_px() as f32 * scale / 2.0;
        let thickness = (radius / 8.0).max(3.0 * scale);
        let look = set.look_kind();
        let (w, h, origin) = match look {
            // Room for the ring at its biggest, when it closes in, and its halo.
            Look::Ring => {
                let side = ((radius * 1.5 + thickness + HALO_PX + 2.0) * 2.0).ceil() as i32;
                (side, side, (0, 0))
            }
            Look::Dim => (screen.right - screen.left, screen.bottom - screen.top, (screen.left, screen.top)),
        };
        let mut surface = Surface::new(CLASS, w, h)?;
        let colour = colour(&set.color, COLOR_HIGHLIGHT);
        if look == Look::Dim {
            paint_dim(surface.pixels(), (w, h), (pt.x - origin.0, pt.y - origin.1), colour, radius, thickness);
        }
        Some(Locator {
            surface,
            look,
            started: Instant::now(),
            total_ms: set.show_ms(),
            animate,
            radius,
            thickness,
            colour,
            origin,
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
        match self.look {
            Look::Ring => {
                let Some(pt) = cursor() else { return true };
                let key = (pt.x, pt.y, alpha, alpha_byte(frame.scale / 2.0));
                if self.last == Some(key) {
                    return true;
                }
                self.last = Some(key);
                let side = self.surface.w;
                paint_ring(
                    self.surface.pixels(),
                    side,
                    self.colour,
                    self.radius * frame.scale,
                    self.thickness,
                    frame.alpha,
                    0.0,
                );
                self.surface.present((pt.x - side / 2, pt.y - side / 2), 255);
            }
            Look::Dim => {
                let key = (0, 0, alpha, 0);
                if self.last != Some(key) {
                    self.last = Some(key);
                    self.surface.present(self.origin, alpha);
                }
            }
        }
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
        let surface = Surface::new(CLASS, side, side)?;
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
        self.locator = None;
        self.locator = Locator::new(&set, winver::animation_effects());
        self.step();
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
