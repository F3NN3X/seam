//! The pointer move itself: let go of a game's clip when the jump leaves it, put the
//! pointer there, check it got there, and tell the apps with a move of their own.

use crate::geom::Rect;
use crate::hook::SEAM_INPUT_TAG;
use crate::jump;
use crate::log;
use windows::Win32::Foundation::{GetLastError, HWND, POINT, RECT};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_MOUSE, LASTINPUTINFO, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The clip in force now, or None when Windows doesn't say.
pub(super) fn clip_now() -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetClipCursor(&mut r) }.ok()?;
    Some(Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
}

/// The virtual screen: every screen's bounds together.
fn virtual_screen() -> Rect {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        Rect::new(x, y, GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}

fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

/// Put the pointer at `to`, in physical pixels. `desk` is every screen's rect, and `before`
/// the clip as it was before the preview opened, if it did. A clip that keeps the pointer
/// from `to` goes first. Returns whether one did, now or before the preview opened.
pub(super) fn jump(to: (i32, i32), desk: &[Rect], before: Option<Rect>) -> bool {
    let now = clip_now();
    let held = |clip: Option<Rect>| clip.is_some_and(|c| jump::needs_release(&c, desk, to));
    let released = held(now) || held(before);
    if held(now) {
        unsafe {
            let _ = ClipCursor(None);
        }
        log::info!("jump: let go of the clip {:?}", now);
    }
    // Across the dead space between screens that don't line up, Windows can leave it short.
    for _ in 0..2 {
        unsafe {
            let _ = SetCursorPos(to.0, to.1);
        }
        if cursor() == Some(to) {
            break;
        }
    }
    let (dx, dy) = jump::virtual_desk_norm(to.0, to.1, virtual_screen());
    let mi = MOUSEINPUT {
        dx,
        dy,
        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        dwExtraInfo: SEAM_INPUT_TAG,
        ..Default::default()
    };
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
    // A window running as administrator in front may not see the move, and Windows doesn't say
    // so here: the pointer is placed all the same. A 0 is input held by another thread.
    if unsafe { SendInput(&[input], size_of::<INPUT>() as i32) } == 0 {
        log::info!("jump: Windows took no move from Seam: {:?}", unsafe { GetLastError() });
    }
    if cursor() != Some(to) {
        log::info!("jump: the pointer is at {:?}, not {to:?}", cursor());
    }
    crate::locate_win::landed();
    released
}

/// A jump with no preview, from the API. With `bring` and a clip let go, the window under
/// `to` comes to the front, so the game that clipped the pointer doesn't take it back.
pub fn direct(to: (i32, i32), desk: &[Rect], bring: bool) {
    if jump(to, desk, None) && bring {
        bring_forward(to);
        settle(to, desk);
    }
}

/// Whether a window is one of Seam's own.
fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid == unsafe { GetCurrentProcessId() }
}

/// The top-level window under `to` comes to the front, unless it is one of Seam's. The
/// preview's region is empty by then, so it is never the one found.
pub(super) fn bring_forward((x, y): (i32, i32)) {
    unsafe {
        let under = WindowFromPoint(POINT { x, y });
        if under.is_invalid() {
            log::info!("jump: no window under the pointer to bring to the front");
            return;
        }
        let top = GetAncestor(under, GA_ROOT);
        if top.is_invalid() || ours(top) {
            log::info!("jump: the window under the pointer is Seam's own, so none comes to the front");
            return;
        }
        if !SetForegroundWindow(top).as_bool() {
            log::info!("jump: Windows kept the window in front where it was");
        }
    }
}

/// The game may have clipped the pointer again while it was in front for a moment: let go
/// once more and put the pointer back, if the clip keeps it from `to`.
pub(super) fn settle(to: (i32, i32), desk: &[Rect]) {
    if clip_now().is_some_and(|c| jump::needs_release(&c, desk, to)) {
        unsafe {
            let _ = ClipCursor(None);
            let _ = SetCursorPos(to.0, to.1);
        }
        log::info!("jump: the clip came back, let go of it again");
    }
}

/// When the last input from the user, or Seam's own, came, in Windows' tick count.
pub(super) fn last_input() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut info) };
    info.dwTime
}

/// The look a little after a jump from the preview, `since` being the input tick right after
/// it. With no input since, a clip back that keeps the pointer from `to` is let go of and the
/// pointer put back. After input the pointer stays where the user took it: a clip is let go
/// of only if it keeps the pointer out of where it is now.
pub(super) fn recheck(to: (i32, i32), desk: &[Rect], since: u32) {
    if last_input() == since {
        if clip_now().is_some_and(|c| jump::needs_release(&c, desk, to)) {
            settle(to, desk);
        } else {
            log::info!("jump: no clip came back after the jump");
        }
        return;
    }
    // A clip that came back has already pulled the pointer inside it, so test it against the
    // jump's target, not where the pointer is now.
    if clip_now().is_some_and(|c| jump::needs_release(&c, desk, to)) {
        unsafe {
            let _ = ClipCursor(None);
        }
        log::info!("jump: input came after the jump, so only the clip was let go of");
    } else {
        log::info!("jump: input came after the jump, so the pointer and the clip are left as they are");
    }
}

/// Give the focus back to the window that was in front when the preview opened, while it is
/// still there and isn't Seam's own.
pub(super) fn give_back(before: isize) {
    let h = HWND(before as *mut _);
    unsafe {
        if before == 0 || !IsWindow(Some(h)).as_bool() || ours(h) {
            return;
        }
        if !SetForegroundWindow(h).as_bool() {
            log::info!("jump: Windows didn't give the focus back to the window that had it");
        }
    }
}
