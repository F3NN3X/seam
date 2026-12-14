//! The pointer move itself: let go of a game's clip when the jump leaves it, put the
//! pointer there, check it got there, and tell the apps with a move of their own.

use crate::geom::Rect;
use crate::hook::SEAM_INPUT_TAG;
use crate::jump;
use crate::log;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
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
/// from `to` goes first; then, with `free_game_pointer`, the window under `to` comes to the
/// front, so the game that clipped the pointer doesn't take it back when it is active again.
pub fn jump(to: (i32, i32), desk: &[Rect], before: Option<Rect>, free_game_pointer: bool) {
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
    if unsafe { SendInput(&[input], size_of::<INPUT>() as i32) } == 0 {
        // A window running as administrator in front blocks Seam's input.
        log::info!("jump: Windows took no move from Seam, so apps may not see it");
    }
    if cursor() != Some(to) {
        log::info!("jump: the pointer is at {:?}, not {to:?}", cursor());
    }
    if released && free_game_pointer {
        bring_forward(to);
    }
}

/// The top-level window under `to` comes to the front, unless it is one of Seam's.
fn bring_forward((x, y): (i32, i32)) {
    unsafe {
        let under = WindowFromPoint(POINT { x, y });
        if under.is_invalid() {
            return;
        }
        let top = GetAncestor(under, GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(top, Some(&mut pid));
        if top.is_invalid() || pid == GetCurrentProcessId() {
            return;
        }
        if !SetForegroundWindow(top).as_bool() {
            log::info!("jump: Windows kept the window in front where it was");
        }
    }
}
