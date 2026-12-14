//! Rotate windows across screens: which screen and place each window goes to. Pure, so
//! the window worker and the tests share it. Screens come in Seam's numbering order; each
//! one's windows go to the next screen that takes part, or the previous one, and the last
//! wraps to the first.

use crate::zones::{self, Rect};

/// A screen, with the room a window may use on it.
#[derive(Clone, Debug)]
pub struct Screen {
    /// Work area in pixels, without margins.
    pub full: Rect,
    pub dpi: u32,
    /// Its zones in pixels, none without a layout.
    pub zones: Vec<Rect>,
    /// A tiled or Scrolling screen keeps its windows and receives none.
    pub skip: bool,
}

/// A window Seam may move, on the screen at this place in the list.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub hwnd: isize,
    pub screen: usize,
    pub rect: Rect,
    /// The first and last zone it is snapped in.
    pub zone: Option<(usize, usize)>,
    pub maximized: bool,
}

/// Where a window goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    pub hwnd: isize,
    pub screen: usize,
    pub rect: Rect,
    pub zone: Option<(usize, usize)>,
    pub maximize: bool,
}

/// Where along the free room a window starts, from 0 to 1.
fn fraction(at: i32, room: i32) -> f64 {
    if room <= 0 { 0.5 } else { (at as f64 / room as f64).clamp(0.0, 1.0) }
}

/// The same place on another screen, as (work area, DPI) pairs: the size follows the
/// scale, and the position keeps its share of the room left in the work area.
pub fn relative(rect: Rect, from: (Rect, u32), to: (Rect, u32)) -> Rect {
    let k = to.1 as f64 / from.1.max(1) as f64;
    let w = ((rect.w as f64 * k).round() as i32).clamp(1, to.0.w.max(1));
    let h = ((rect.h as f64 * k).round() as i32).clamp(1, to.0.h.max(1));
    let fx = fraction(rect.x - from.0.x, from.0.w - rect.w);
    let fy = fraction(rect.y - from.0.y, from.0.h - rect.h);
    let x = to.0.x + (fx * (to.0.w - w) as f64).round() as i32;
    let y = to.0.y + (fy * (to.0.h - h) as f64).round() as i32;
    Rect { x, y, w, h }
}

/// Where each window goes, in the windows' order. A window in zones the next screen has
/// takes the same zones there, so a stack stays one; otherwise it keeps its place and size
/// relative to the work area, scaled and kept inside. A maximized window fills the work
/// area. Fewer than two screens taking part means nothing moves.
pub fn carry(screens: &[Screen], windows: &[Held], forward: bool) -> Vec<Carried> {
    let taking: Vec<usize> = (0..screens.len()).filter(|s| !screens[*s].skip).collect();
    let n = taking.len();
    if n < 2 {
        return Vec::new();
    }
    let step = |w: &Held| {
        let at = taking.iter().position(|s| *s == w.screen)?;
        let to = taking[if forward { (at + 1) % n } else { (at + n - 1) % n }];
        let (from, there) = (&screens[w.screen], &screens[to]);
        if w.maximized {
            return Some(Carried { hwnd: w.hwnd, screen: to, rect: there.full, zone: None, maximize: true });
        }
        let same = w.zone.filter(|(a, b)| a <= b && *b < there.zones.len());
        let rect = match same {
            Some((a, b)) => zones::span(there.zones[a], there.zones[b]),
            None => relative(w.rect, (from.full, from.dpi), (there.full, there.dpi)),
        };
        Some(Carried { hwnd: w.hwnd, screen: to, rect, zone: same, maximize: false })
    };
    windows.iter().filter_map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn screen(full: Rect, zones: Vec<Rect>) -> Screen {
        Screen { full, dpi: 96, zones, skip: false }
    }

    fn halves(full: Rect) -> Vec<Rect> {
        let w = full.w / 2;
        vec![r(full.x, full.y, w, full.h), r(full.x + w, full.y, full.w - w, full.h)]
    }

    fn zoned(hwnd: isize, screen: usize, rect: Rect, zone: usize) -> Held {
        Held { hwnd, screen, rect, zone: Some((zone, zone)), maximized: false }
    }

    fn loose(hwnd: isize, screen: usize, rect: Rect) -> Held {
        Held { hwnd, screen, rect, zone: None, maximized: false }
    }

    fn goes(moves: &[Carried]) -> Vec<(isize, usize)> {
        moves.iter().map(|m| (m.hwnd, m.screen)).collect()
    }

    #[test]
    fn two_screens_swap_their_windows() {
        let (a, b) = (r(0, 0, 1920, 1080), r(1920, 0, 1920, 1080));
        let screens = [screen(a, halves(a)), screen(b, halves(b))];
        let windows = [zoned(1, 0, r(0, 0, 960, 1080), 0), zoned(2, 1, r(2880, 0, 960, 1080), 1)];
        let moves = carry(&screens, &windows, true);
        assert_eq!(goes(&moves), vec![(1, 1), (2, 0)]);
        // Zone k goes to zone k.
        assert_eq!((moves[0].zone, moves[0].rect), (Some((0, 0)), r(1920, 0, 960, 1080)));
        assert_eq!((moves[1].zone, moves[1].rect), (Some((1, 1)), r(960, 0, 960, 1080)));
        assert_eq!(goes(&carry(&screens, &windows, false)), vec![(1, 1), (2, 0)]);
    }

    #[test]
    fn three_screens_go_round_and_wrap_either_way() {
        let full = |i: usize| r(i as i32 * 1000, 0, 1000, 800);
        let screens: Vec<Screen> = (0..3).map(|i| screen(full(i), Vec::new())).collect();
        let windows: Vec<Held> = (0..3).map(|i| loose(i as isize + 1, i, full(i))).collect();
        assert_eq!(goes(&carry(&screens, &windows, true)), vec![(1, 1), (2, 2), (3, 0)]);
        assert_eq!(goes(&carry(&screens, &windows, false)), vec![(1, 2), (2, 0), (3, 1)]);
    }

    #[test]
    fn a_skipped_screen_keeps_its_windows_and_receives_none() {
        let full = |i: usize| r(i as i32 * 1000, 0, 1000, 800);
        let mut screens: Vec<Screen> = (0..3).map(|i| screen(full(i), Vec::new())).collect();
        screens[1].skip = true;
        let windows: Vec<Held> = (0..3).map(|i| loose(i as isize + 1, i, full(i))).collect();
        assert_eq!(goes(&carry(&screens, &windows, true)), vec![(1, 2), (3, 0)]);
        assert_eq!(goes(&carry(&screens, &windows, false)), vec![(1, 2), (3, 0)]);
    }

    #[test]
    fn fewer_than_two_screens_taking_part_moves_nothing() {
        let full = r(0, 0, 1000, 800);
        let mut screens = [screen(full, Vec::new()), screen(r(1000, 0, 1000, 800), Vec::new())];
        let windows = [loose(1, 0, r(0, 0, 100, 100)), loose(2, 1, r(1000, 0, 100, 100))];
        screens[1].skip = true;
        assert!(carry(&screens, &windows, true).is_empty());
        assert!(carry(&screens[..1], &windows[..1], true).is_empty());
        assert!(carry(&[], &[], true).is_empty());
    }

    #[test]
    fn a_zone_the_target_lacks_falls_back_to_the_same_place_in_the_work_area() {
        let (a, b) = (r(0, 0, 1000, 800), r(1000, 0, 2000, 1600));
        let four = vec![r(0, 0, 500, 400), r(500, 0, 500, 400), r(0, 400, 500, 400), r(500, 400, 500, 400)];
        let screens = [screen(a, four), screen(b, halves(b))];
        let windows = [zoned(1, 0, r(500, 400, 500, 400), 3)];
        let moves = carry(&screens, &windows, true);
        // The same corner of the work area, at the same size.
        assert_eq!((moves[0].zone, moves[0].rect), (None, r(2500, 1200, 500, 400)));
        // A target with no layout does the same.
        let bare = [screens[0].clone(), screen(b, Vec::new())];
        assert_eq!(carry(&bare, &windows, true)[0].zone, None);
    }

    #[test]
    fn a_window_over_several_zones_keeps_them_when_the_target_has_them() {
        let (a, b) = (r(0, 0, 1000, 800), r(1000, 0, 1000, 800));
        let screens = [screen(a, halves(a)), screen(b, halves(b))];
        let both = Held { zone: Some((0, 1)), ..zoned(1, 0, a, 0) };
        let moves = carry(&screens, &[both], true);
        assert_eq!((moves[0].zone, moves[0].rect), (Some((0, 1)), b));
        let past = Held { zone: Some((1, 2)), ..both };
        assert_eq!(carry(&screens, &[past], true)[0].zone, None);
    }

    #[test]
    fn windows_of_one_zone_go_to_one_zone() {
        let (a, b) = (r(0, 0, 1000, 800), r(1000, 0, 1000, 800));
        let screens = [screen(a, halves(a)), screen(b, halves(b))];
        let stack = [zoned(1, 0, r(0, 0, 500, 800), 0), zoned(2, 0, r(0, 0, 500, 800), 0)];
        let moves = carry(&screens, &stack, true);
        assert_eq!(moves[0], Carried { hwnd: 1, ..moves[1] });
    }

    #[test]
    fn size_follows_the_scale_between_screens_of_different_density() {
        let (a, b) = (r(0, 0, 1920, 1080), r(1920, 0, 3840, 2160));
        let screens = [Screen { dpi: 96, ..screen(a, Vec::new()) }, Screen { dpi: 192, ..screen(b, Vec::new()) }];
        let there = carry(&screens, &[loose(1, 0, r(0, 0, 960, 540))], true)[0].rect;
        assert_eq!(there, r(1920, 0, 1920, 1080));
        // And back, the size halves and the share of the room stays.
        let back = carry(&screens, &[loose(1, 1, r(1920 + 1920, 1080, 1920, 1080))], true)[0].rect;
        assert_eq!(back, r(960, 540, 960, 540));
        // A window too big for the target is clamped inside it.
        let big = carry(&screens, &[loose(1, 1, r(1920, 0, 3840, 2160))], true)[0].rect;
        assert_eq!(big, a);
    }

    #[test]
    fn negative_coordinates_keep_their_share_of_the_room() {
        let (a, b) = (r(-1920, -200, 1920, 1080), r(0, 0, 2560, 1440));
        let screens = [screen(a, Vec::new()), screen(b, Vec::new())];
        // Right-aligned and halfway down the free room.
        let moves = carry(&screens, &[loose(1, 0, r(-960, 70, 960, 540))], true);
        assert_eq!(moves[0].rect, r(1600, 450, 960, 540));
        let back = carry(&screens, &[loose(1, 1, r(0, 0, 960, 540))], true);
        assert_eq!(back[0].rect, r(-1920, -200, 960, 540));
        let corner = carry(&screens, &[loose(1, 1, r(1600, 900, 960, 540))], true);
        assert_eq!(corner[0].screen, 0);
        assert_eq!(corner[0].rect, r(-960, 340, 960, 540));
    }

    #[test]
    fn a_maximized_window_stays_maximized_on_the_target() {
        let (a, b) = (r(0, 0, 1000, 800), r(1000, 0, 1600, 900));
        let screens = [screen(a, halves(a)), screen(b, halves(b))];
        let window = Held { maximized: true, ..zoned(1, 0, a, 0) };
        let moves = carry(&screens, &[window], true);
        assert_eq!((moves[0].zone, moves[0].rect, moves[0].maximize), (None, b, true));
    }

    #[test]
    fn a_window_on_a_screen_that_sits_out_is_left_out() {
        let full = |i: i32| r(i * 1000, 0, 1000, 800);
        let mut screens = [screen(full(0), Vec::new()), screen(full(1), Vec::new()), screen(full(2), Vec::new())];
        screens[0].skip = true;
        // One is on the screen that sits out, the other on a screen that isn't in the list.
        let windows = [loose(1, 0, full(0)), loose(2, 5, full(0))];
        assert!(carry(&screens, &windows, true).is_empty());
    }
}
