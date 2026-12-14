//! Jump from the tray's side: the screens and settings for the preview, opened from the
//! key, the tray menu or the API, and jumps straight to a screen or a point with no
//! preview. The preview itself runs on its own thread (`jump_win`).

use super::*;
use crate::jump_win;
use seam::api::JumpTarget;
use seam::jump;

/// The screens in Seam's order, with where each stands on the current desk once it is
/// lined up, mirrored ones left out.
fn screens(app: &App) -> Vec<jump::Screen> {
    let desk = app.cfg.desks.get(&app.sig);
    let mm = |id: &str| desk.and_then(|d| d.screens.iter().find(|s| s.id == id)).and_then(|s| s.mm);
    let screen = |(i, m): (usize, &Mon)| jump::Screen {
        number: i as u32 + 1,
        id: m.id.clone(),
        name: if m.named { m.name.clone() } else { String::new() },
        rect: m.rect,
        primary: m.primary,
        mm: mm(&m.id),
    };
    jump::dedupe(app.mons.iter().enumerate().map(screen).collect())
}

/// Open the preview. The key closes one that is open; the API leaves it as it is.
pub(super) fn open_jump(app: &mut App, toggle: bool, from_api: bool) {
    let pressed = Instant::now();
    if toggle && jump_win::close() {
        return;
    }
    if from_api && jump_win::is_open() {
        return;
    }
    let all = app.mons.iter().map(|m| m.rect).collect();
    jump_win::show(jump_win::Spec { screens: screens(app), all, settings: app.cfg.jump.clone(), from_api, pressed });
}

/// A jump with no preview: to the middle of a screen, or to a desktop point kept 1 px
/// inside the screen it is on or the nearest. A screen left out as a mirror goes to the one
/// kept in its place. An assistant's jump may let go of a clip and move the pointer, but
/// never changes the window in front. Answers where it went.
pub(super) fn jump_now(app: &mut App, target: JumpTarget, assistant: bool) -> Reply {
    let all = screens(app);
    let rects: Vec<crate::geom::Rect> = all.iter().map(|s| s.rect).collect();
    let (i, to) = match target {
        JumpTarget::Screen(n) => {
            let every: Vec<crate::geom::Rect> = app.mons.iter().map(|m| m.rect).collect();
            let i = jump::by_number(&all, &every, n).ok_or_else(|| RpcError::new(api::NOT_FOUND, "no such screen"))?;
            (i, jump::centre(all[i].rect))
        }
        JumpTarget::Point(x, y) => {
            jump::onto_screens(&rects, (x, y)).ok_or_else(|| RpcError::new(api::REFUSED, "No screens"))?
        }
    };
    jump_win::move_pointer(to, &rects, app.cfg.jump.free_game_pointer && !assistant);
    Ok(json!({ "screen": all[i].number, "x": to.0, "y": to.1 }))
}
