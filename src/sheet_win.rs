//! The shortcut sheet: the shortcuts that are set, in the Shortcuts page's sections, each as
//! its title and keys, on a window over the screen the pointer is on. Esc, a click, the
//! key again or another app taking the focus closes it. The rules are
//! `seam::shortcuts_sheet`'s; this measures and draws them.
//!
//! It lives on a thread of its own with one window, a tool window of Seam's own process, so
//! it never shows in Alt+Tab and the foreground hooks never count it. It fades in unless
//! Windows' Animation effects are off, and takes the system colours in high contrast.

use crate::log;
use crate::overview_win::{Colours, colours};
use crate::showlayout::{Color, fill, rgb, text};
use crate::wincontrol;
use seam::shortcuts_sheet::{self, Group};
use seam::winver;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("SeamShortcuts");
/// Closes the sheet if Windows kept the focus elsewhere.
const TIMER_FOCUS: usize = 1;
const FOCUS_GRACE_MS: u32 = 300;
const TIMER_FOCUS_LAST: usize = 2;
const FOCUS_LAST_MS: u32 = 500;
/// Steps the fade on.
const TIMER_FADE: usize = 3;
const FADE_STEP_MS: u32 = 15;

// Sizes at 96 dpi and 100% text size.
const PAD: i32 = 24;
const HEAD: i32 = 36;
const ROW: i32 = 32;
const TEXT: i32 = 15;
const HEAD_TEXT: i32 = 13;
const CAP_TEXT: i32 = 13;
const CAP_H: i32 = 24;
const CAP_PAD: i32 = 8;
const CAP_GAP: i32 = 4;
const CAP_RADIUS: i32 = 4;
const GAP: i32 = 24;
const COLUMN_GAP: i32 = 40;

/// What the sheet needs to open.
pub struct Spec {
    pub groups: Vec<Group>,
    /// What it says with no group: none is set, or none is registered now.
    pub empty: &'static str,
    /// Opened from the API, which has to earn focus.
    pub from_api: bool,
}

/// One thing on the sheet, in the window's own pixels.
enum Item {
    Heading(String, RECT),
    Row { title: String, title_at: RECT, keys: Vec<(String, RECT)> },
    Empty(String, RECT),
}

struct State {
    items: Vec<Item>,
    colours: Colours,
    scale: f64,
    /// It has been the active app, so losing that closes it.
    active: bool,
    started: Instant,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The id of the thread showing the sheet, or 0.
static OPEN: AtomicU32 = AtomicU32::new(0);
/// The sheet is asked for and its window doesn't exist yet.
static OPENING: AtomicBool = AtomicBool::new(false);

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst) != 0 || OPENING.load(Ordering::SeqCst)
}

/// Close the sheet if it's up. Returns whether it was.
pub fn close() -> bool {
    let open = OPEN.swap(0, Ordering::SeqCst);
    if open != 0 {
        unsafe {
            let _ = PostThreadMessageW(open, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    open != 0
}

/// Seam is quitting.
pub fn shutdown() {
    close();
}

fn quit() {
    unsafe { PostQuitMessage(0) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The width of `s` set `px` tall.
unsafe fn measure(dc: HDC, s: &str, px: i32) -> i32 {
    unsafe {
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font.into());
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &units, &mut size);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        size.cx
    }
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// One row as measured: its title's width and each key with its cap's width.
struct Measured<'a> {
    title: &'a str,
    title_w: i32,
    keys: Vec<(&'a str, i32)>,
}

impl Measured<'_> {
    fn keys_w(&self, t: &dyn Fn(i32) -> i32) -> i32 {
        let caps: i32 = self.keys.iter().map(|(_, w)| w).sum();
        caps + t(CAP_GAP) * self.keys.len().saturating_sub(1) as i32
    }
}

/// Lay the sheet out in columns that fit `avail`. Gives the items and the window's size.
unsafe fn build(
    dc: HDC,
    groups: &[Group],
    said: &str,
    t: &dyn Fn(i32) -> i32,
    avail: (i32, i32),
) -> (Vec<Item>, (i32, i32)) {
    unsafe {
        if groups.is_empty() {
            let w = (measure(dc, said, t(TEXT)) + 2 * t(PAD)).min(avail.0);
            let h = t(ROW) + 2 * t(PAD);
            return (vec![Item::Empty(said.into(), rect(t(PAD), t(PAD), w - 2 * t(PAD), t(ROW)))], (w, h));
        }
        let measured: Vec<Vec<Measured>> = groups
            .iter()
            .map(|g| {
                g.rows
                    .iter()
                    .map(|r| Measured {
                        title: &r.title,
                        title_w: measure(dc, &r.title, t(TEXT)),
                        keys: r
                            .keys
                            .iter()
                            .map(|k| (k.as_str(), measure(dc, k, t(CAP_TEXT)) + 2 * t(CAP_PAD)))
                            .collect(),
                    })
                    .collect()
            })
            .collect();
        // Every heading and row in order: (group, row), no row for a heading.
        let blocks: Vec<(usize, Option<usize>)> = measured
            .iter()
            .enumerate()
            .flat_map(|(g, rows)| std::iter::once((g, None)).chain((0..rows.len()).map(move |r| (g, Some(r)))))
            .collect();
        let heights: Vec<(i32, bool)> =
            blocks.iter().map(|(_, r)| if r.is_none() { (t(HEAD), true) } else { (t(ROW), false) }).collect();
        let columns = shortcuts_sheet::columns(&heights, avail.1 - 2 * t(PAD));
        let n = columns.len() as i32;
        let natural = measured.iter().flatten().map(|m| m.title_w + t(GAP) + m.keys_w(t)).max().unwrap_or(0);
        let room = (avail.0 - 2 * t(PAD) - (n - 1) * t(COLUMN_GAP)) / n;
        let column_w = shortcuts_sheet::column_width(natural, room);
        let mut items = Vec::new();
        let mut tallest = 0;
        for (c, column) in columns.iter().enumerate() {
            let x = t(PAD) + c as i32 * (column_w + t(COLUMN_GAP));
            let mut y = t(PAD);
            for &b in column {
                let (g, row) = blocks[b];
                match row {
                    None => items.push(Item::Heading(groups[g].section.title().into(), rect(x, y, column_w, t(HEAD)))),
                    Some(r) => {
                        let m = &measured[g][r];
                        // The keys sit against the column's right edge, the title takes what is left.
                        let mut right = x + column_w;
                        let mut keys = Vec::new();
                        for (key, w) in m.keys.iter().rev() {
                            keys.push((key.to_string(), rect(right - w, y + (t(ROW) - t(CAP_H)) / 2, *w, t(CAP_H))));
                            right -= w + t(CAP_GAP);
                        }
                        keys.reverse();
                        let title_w = shortcuts_sheet::title_room(column_w, m.keys_w(t), t(GAP));
                        items.push(Item::Row { title: m.title.into(), title_at: rect(x, y, title_w, t(ROW)), keys });
                    }
                }
                y += heights[b].0;
            }
            tallest = tallest.max(y - t(PAD));
        }
        let w = (n * column_w + (n - 1) * t(COLUMN_GAP) + 2 * t(PAD)).min(avail.0);
        (items, (w, (tallest + 2 * t(PAD)).min(avail.1)))
    }
}

/// A rect with corners rounded by `radius`.
unsafe fn round(dc: HDC, r: RECT, radius: i32, c: Color) {
    unsafe {
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, 2 * radius, 2 * radius);
        let brush = CreateSolidBrush(rgb(c));
        let _ = FillRgn(dc, region, brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(region.into());
    }
}

unsafe fn paint(dc: HDC, s: &State, client: RECT) {
    unsafe {
        let (c, t) = (&s.colours, |v: i32| (v as f64 * s.scale).round() as i32);
        fill(dc, client, c.hairline);
        fill(dc, RECT { left: 1, top: 1, right: client.right - 1, bottom: client.bottom - 1 }, c.page);
        for item in &s.items {
            match item {
                Item::Empty(said, at) => text(dc, said, *at, t(TEXT), c.text, DT_LEFT | DT_VCENTER),
                Item::Heading(said, at) => {
                    text(dc, said, *at, t(HEAD_TEXT), c.secondary, DT_LEFT | DT_BOTTOM | DT_END_ELLIPSIS)
                }
                Item::Row { title, title_at, keys } => {
                    text(dc, title, *title_at, t(TEXT), c.text, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
                    for (key, at) in keys {
                        round(dc, *at, t(CAP_RADIUS), c.hairline);
                        let inner =
                            RECT { left: at.left + 1, top: at.top + 1, right: at.right - 1, bottom: at.bottom - 1 };
                        round(dc, inner, t(CAP_RADIUS), c.raised);
                        text(dc, key, *at, t(CAP_TEXT), c.text, DT_CENTER | DT_VCENTER);
                    }
                }
            }
        }
    }
}

unsafe fn on_paint(hwnd: HWND) -> LRESULT {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        // Drawn off screen and copied over, so it doesn't flicker.
        let back = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, client.right, client.bottom);
        let old = SelectObject(back, bitmap.into());
        with_state(|s| paint(back, s, client));
        let _ = BitBlt(dc, 0, 0, client.right, client.bottom, Some(back), 0, 0, SRCCOPY);
        SelectObject(back, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(back);
        let _ = EndPaint(hwnd, &ps);
        LRESULT(0)
    }
}

unsafe fn on_focus_timer(hwnd: HWND, id: usize) -> LRESULT {
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
        if GetForegroundWindow() == hwnd {
            return LRESULT(0);
        }
        if id == TIMER_FOCUS {
            let _ = SetForegroundWindow(hwnd);
            let _ = SetTimer(Some(hwnd), TIMER_FOCUS_LAST, FOCUS_LAST_MS, None);
        } else {
            log::info!("shortcut sheet: Windows kept the focus elsewhere, so it closes");
            quit();
        }
        LRESULT(0)
    }
}

unsafe fn on_fade(hwnd: HWND) -> LRESULT {
    unsafe {
        let elapsed = with_state(|s| s.started.elapsed().as_millis() as u32).unwrap_or(shortcuts_sheet::FADE_MS);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), shortcuts_sheet::alpha(elapsed), LWA_ALPHA);
        if elapsed >= shortcuts_sheet::FADE_MS {
            let _ = KillTimer(Some(hwnd), TIMER_FADE);
        }
        LRESULT(0)
    }
}

/// Another app took the focus: the sheet closes.
fn on_activate_app(wparam: WPARAM) -> LRESULT {
    let gone = with_state(|s| {
        let was = s.active;
        s.active |= wparam.0 != 0;
        wparam.0 == 0 && was
    });
    if gone == Some(true) {
        quit();
    }
    LRESULT(0)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => on_paint(hwnd),
            WM_ERASEBKGND => LRESULT(1),
            WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
                quit();
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                quit();
                LRESULT(0)
            }
            WM_TIMER if matches!(wparam.0, TIMER_FOCUS | TIMER_FOCUS_LAST) => on_focus_timer(hwnd, wparam.0),
            WM_TIMER if wparam.0 == TIMER_FADE => on_fade(hwnd),
            WM_ACTIVATEAPP => on_activate_app(wparam),
            // It took the focus: a screen reader reads its name.
            WM_SETFOCUS => {
                NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, hwnd, OBJID_WINDOW.0, CHILDID_SELF as i32);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE | WM_DISPLAYCHANGE => {
                quit();
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Clears `OPEN` when the sheet's thread ends, however it ends.
struct Closing(u32);

impl Drop for Closing {
    fn drop(&mut self) {
        let _ = OPEN.compare_exchange(self.0, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Clears `OPENING` when the sheet's window exists or its thread ends without one.
struct Launch;

impl Drop for Launch {
    fn drop(&mut self) {
        OPENING.store(false, Ordering::SeqCst);
    }
}

fn run(spec: Spec) {
    let launch = Launch;
    unsafe {
        let id = GetCurrentThreadId();
        let _closing = Closing(id);
        // The queue exists before the tray hears of it, so a close is never lost.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        OPEN.store(id, Ordering::SeqCst);
        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            log::info!("shortcut sheet: couldn't read the screen");
            return;
        }
        let (mut dpi, mut _y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y);
        // Text size scales the whole sheet, as the screen's DPI does.
        let scale = dpi.max(96) as f64 / 96.0 * winver::text_scale_percent() as f64 / 100.0;
        let t = |v: i32| (v as f64 * scale).round() as i32;
        let work = info.rcWork;
        let avail = ((work.right - work.left) * 9 / 10, (work.bottom - work.top) * 9 / 10);
        let screen_dc = GetDC(None);
        let (items, (width, height)) = build(screen_dc, &spec.groups, spec.empty, &t, avail);
        ReleaseDC(None, screen_dc);
        let animate = winver::animation_effects();
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc); // fails harmlessly if already registered
        let (x, y) =
            (work.left + (work.right - work.left - width) / 2, work.top + (work.bottom - work.top - height) / 2);
        // A tool window has no taskbar button and stays out of Alt+Tab. Its name is what a screen reader says.
        let created = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            &HSTRING::from(shortcuts_sheet::NAME),
            WS_POPUP,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(hinst.into()),
            None,
        );
        let Ok(hwnd) = created else {
            log::info!("shortcut sheet: couldn't make its window");
            return;
        };
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as _,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        // `colours` takes Windows' own in high contrast.
        let colours = colours();
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), if animate { 0 } else { 255 }, LWA_ALPHA);
        STATE.with(|s| *s.borrow_mut() = Some(State { items, colours, scale, active: false, started: Instant::now() }));
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_SHOWWINDOW);
        drop(launch);
        wincontrol::focus(hwnd, spec.from_api);
        let _ = SetTimer(Some(hwnd), TIMER_FOCUS, FOCUS_GRACE_MS, None);
        if animate {
            let _ = SetTimer(Some(hwnd), TIMER_FADE, FADE_STEP_MS, None);
        }
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STATE.with(|s| s.borrow_mut().take());
        let _ = DestroyWindow(hwnd);
    }
}

/// Open the sheet, replacing one that's up. It runs on a thread of its own and this doesn't wait.
pub fn show(spec: Spec) {
    // A request made while a first is still opening is dropped, as the overview's is.
    if OPENING.swap(true, Ordering::SeqCst) {
        log::info!("shortcut sheet: one is still opening, so this request is dropped");
        return;
    }
    close();
    if let Err(e) = std::thread::Builder::new().name("seam-shortcuts".into()).spawn(move || run(spec)) {
        OPENING.store(false, Ordering::SeqCst);
        log::info!("shortcut sheet: couldn't start: {e}");
    }
}
