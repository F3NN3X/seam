//! A test window for Jump's game pointer lock, not shipped: while it is the active window it
//! holds the pointer on its own screen with ClipCursor, as a game does, and holds it again
//! each time it is activated. It doesn't let go when it loses the focus, as many games
//! don't. Esc or closing it lets go.
//!
//! `cargo run --example clip_cursor`, then jump to another screen with Seam.

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This test window is for Windows.");
}

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    /// Holds the pointer on again while it is active, as a game's loop does.
    const TIMER_CLIP: usize = 1;

    /// Hold the pointer on the screen the window is on.
    fn clip_to_screen(hwnd: HWND) {
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let _ = ClipCursor(Some(&info.rcMonitor));
            }
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 != WA_INACTIVE => {
                    clip_to_screen(hwnd);
                    LRESULT(0)
                }
                WM_TIMER if wparam.0 == TIMER_CLIP => {
                    if GetForegroundWindow() == hwnd {
                        clip_to_screen(hwnd);
                    }
                    LRESULT(0)
                }
                WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
                    let _ = DestroyWindow(hwnd);
                    LRESULT(0)
                }
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut ps);
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let mut words: Vec<u16> =
                        "This window holds the pointer on its screen while it is active. Esc lets go."
                            .encode_utf16()
                            .collect();
                    DrawTextW(dc, &mut words, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    let _ = EndPaint(hwnd, &ps);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    let _ = ClipCursor(None);
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    pub fn run() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: w!("SeamClipCursorTest"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as *mut _),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("SeamClipCursorTest"),
                w!("Pointer held here"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                640,
                240,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                return;
            };
            let _ = SetTimer(Some(hwnd), TIMER_CLIP, 250, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
