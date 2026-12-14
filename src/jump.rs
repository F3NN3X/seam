//! Jump's rules, with no Win32 in them: where each screen goes in the preview, which
//! screen a point in it is over, where on the desk a click in it lands, what each key
//! does, and the numbers a pointer move needs. The tray's `jump_win` draws the preview
//! and moves the pointer.
//!
//! Screens come in Seam's order, which is Line Up's numbering: left to right, then top
//! to bottom. Every point a jump lands on is in Windows' coordinates, in physical
//! pixels, whichever layout the preview shows.

use crate::geom::Rect;

mod style;
#[cfg(test)]
mod tests;

pub use style::{JumpSettings, JumpStyle, Layout, MAX_STYLE_PX, MIN_PREVIEW, Style};

/// One screen as Jump sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Its Line Up number, from 1.
    pub number: u32,
    /// Its device path, which keeps its last picture between opens.
    pub id: String,
    /// The name it reports, or empty when it reports none.
    pub name: String,
    /// Where Windows has it, in physical pixels.
    pub rect: Rect,
    pub primary: bool,
    /// Where it stands on the desk, in mm: x, y, width, height. None until the desk is lined up.
    pub mm: Option<[f32; 4]>,
}

/// Mirrored screens show the same picture in the same place, so only the first of them stays.
pub fn dedupe(screens: Vec<Screen>) -> Vec<Screen> {
    let mut kept: Vec<Screen> = Vec::with_capacity(screens.len());
    for s in screens {
        if !kept.iter().any(|k| k.rect == s.rect) {
            kept.push(s);
        }
    }
    kept
}

/// The kept screen screen `number` stands for: itself, or for a screen left out as a mirror,
/// the kept one in the same place. `all` is every screen's rect in Seam's order, mirrors too.
pub fn by_number(kept: &[Screen], all: &[Rect], number: u32) -> Option<usize> {
    let rect = all.get(usize::try_from(number).ok()?.checked_sub(1)?)?;
    kept.iter().position(|s| s.rect == *rect)
}

/// The middle of a rect.
pub fn centre(r: Rect) -> (i32, i32) {
    (r.left + r.width() / 2, r.top + r.height() / 2)
}

/// One axis of `squeeze`: a coordinate moved back by what the empty runs before it lose.
/// `spans` are the screens' extents on that axis.
fn squeeze_axis(spans: &[(i32, i32)], gap: i64) -> impl Fn(i32) -> i64 + use<> {
    let mut sorted: Vec<(i64, i64)> = spans.iter().map(|&(a, b)| (i64::from(a), i64::from(b))).collect();
    sorted.sort_unstable();
    // Each empty run's end, with what it and every run before it lose.
    let mut cuts: Vec<(i64, i64)> = Vec::new();
    let mut reach: Option<i64> = None;
    let mut lost = 0;
    for (a, b) in sorted {
        if let Some(r) = reach
            && a > r
        {
            lost += (a - r) - (a - r).min(gap);
            cuts.push((a, lost));
        }
        reach = Some(reach.map_or(b, |r| r.max(b)));
    }
    move |c| {
        let c = i64::from(c);
        c - cuts.iter().rev().find(|(end, _)| *end <= c).map_or(0, |(_, l)| *l)
    }
}

/// The screens with every run of the desk that no screen covers, across and down, cut to a
/// tenth of the widest screen. Screens far apart, such as a virtual display set off on its
/// own, would otherwise shrink to specks. Order and sizes stay, and nothing comes to overlap.
pub fn squeeze(rects: &[Rect]) -> Vec<Rect> {
    let gap = i64::from(rects.iter().map(Rect::width).max().unwrap_or(0) / 10);
    let across = squeeze_axis(&rects.iter().map(|r| (r.left, r.right)).collect::<Vec<_>>(), gap);
    let down = squeeze_axis(&rects.iter().map(|r| (r.top, r.bottom)).collect::<Vec<_>>(), gap);
    rects
        .iter()
        .map(|r| Rect {
            left: across(r.left) as i32,
            top: down(r.top) as i32,
            right: across(r.right) as i32,
            bottom: down(r.bottom) as i32,
        })
        .collect()
}

/// The preview's frame, in its own pixels: the border round the window and the padding
/// inside it, and round each screen the margin and the bezel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub border: i32,
    pub padding: i32,
    pub margin: i32,
    pub bezel: i32,
}

/// One screen in the preview, in the window's own pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thumb {
    /// The thumbnail with its bezel.
    pub outer: Rect,
    /// The picture of the screen, inside the bezel.
    pub content: Rect,
}

/// What the preview shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The window's width and height.
    pub size: (i32, i32),
    /// Each screen's thumbnail, in the screens' order.
    pub thumbs: Vec<Thumb>,
    /// The desk layout was asked for, but some screen has no place on the desk yet, so
    /// the preview shows Windows' layout.
    pub fell_back: bool,
}

/// A rect less `by` on every side, never less than a pixel across.
fn inset(r: Rect, by: i32) -> Rect {
    let by = by.min((r.width() - 1) / 2).min((r.height() - 1) / 2).max(0);
    Rect { left: r.left + by, top: r.top + by, right: r.right - by, bottom: r.bottom - by }
}

/// Lay the screens out for the preview, as Windows arranges them (with the empty runs cut
/// short) or where they stand on the desk, scaled alike so the whole of it and its frame
/// fit in `most`. Every edge is rounded to a whole pixel on its own, so screens that touch
/// still touch, at the cost of a 1 px overlap now and then.
pub fn lay_out(screens: &[Screen], layout: Layout, frame: Frame, most: (i32, i32)) -> Preview {
    let placed = |s: &Screen| s.mm.filter(|m| m[2] > 0.0 && m[3] > 0.0);
    let desk = layout == Layout::Desk && !screens.is_empty() && screens.iter().all(|s| placed(s).is_some());
    let boxes: Vec<[f64; 4]> = if desk {
        screens
            .iter()
            .filter_map(placed)
            .map(|[x, y, w, h]| [f64::from(x), f64::from(y), f64::from(x + w), f64::from(y + h)])
            .collect()
    } else {
        let rects: Vec<Rect> = screens.iter().map(|s| s.rect).collect();
        squeeze(&rects).iter().map(|r| [r.left, r.top, r.right, r.bottom].map(f64::from)).collect()
    };
    let fell_back = layout == Layout::Desk && !desk;
    if boxes.is_empty() {
        return Preview { size: (0, 0), thumbs: Vec::new(), fell_back };
    }
    let fold = |i: usize, pick: fn(f64, f64) -> f64| boxes.iter().map(|b| b[i]).reduce(pick).unwrap_or(0.0);
    let (left, top, right, bottom) = (fold(0, f64::min), fold(1, f64::min), fold(2, f64::max), fold(3, f64::max));
    let edge = frame.border.max(0) + frame.padding.max(0);
    let room = |most: i32| f64::from((most - 2 * edge).max(1));
    let k = (room(most.0) / (right - left).max(1.0)).min(room(most.1) / (bottom - top).max(1.0));
    let at = |v: f64, origin: f64| edge + ((v - origin) * k).round() as i32;
    let thumbs = boxes
        .iter()
        .map(|b| {
            let cell = Rect { left: at(b[0], left), top: at(b[1], top), right: at(b[2], left), bottom: at(b[3], top) };
            let outer = inset(cell, frame.margin);
            Thumb { outer, content: inset(outer, frame.bezel) }
        })
        .collect();
    Preview { size: (at(right, left) + edge, at(bottom, top) + edge), thumbs, fell_back }
}

/// The screen a point is on, or the nearest when it is in a gap between screens.
pub fn nearest(rects: &[Rect], (x, y): (i32, i32)) -> Option<usize> {
    let distance = |r: &Rect| {
        let dx = i64::from((r.left - x).max(x - (r.right - 1)).max(0));
        let dy = i64::from((r.top - y).max(y - (r.bottom - 1)).max(0));
        dx * dx + dy * dy
    };
    rects.iter().position(|r| r.contains(x, y)).or_else(|| (0..rects.len()).min_by_key(|&i| distance(&rects[i])))
}

/// The room the preview may take on the screen it opens on: no more than its size, and the
/// screen less a twentieth on each side.
pub fn room((w, h): (u32, u32), screen: Rect) -> (i32, i32) {
    let most = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    (most(w).min(screen.width() - screen.width() / 10), most(h).min(screen.height() - screen.height() / 10))
}

/// Where the preview's window goes: centred on the pointer, kept inside the screen.
pub fn place((w, h): (i32, i32), (x, y): (i32, i32), screen: Rect) -> Rect {
    let left = (x - w / 2).min(screen.right - w).max(screen.left);
    let top = (y - h / 2).min(screen.bottom - h).max(screen.top);
    Rect::new(left, top, w, h)
}

/// The thumbnail under a point in the preview: the first that has it, so the 1 px overlap
/// rounding leaves between neighbours goes to one of them.
pub fn hit(thumbs: &[Thumb], (x, y): (i32, i32)) -> Option<usize> {
    thumbs.iter().position(|t| t.outer.contains(x, y))
}

/// A point kept 1 px inside a screen.
pub fn inside(screen: Rect, (x, y): (i32, i32)) -> (i32, i32) {
    let keep = |v: i32, lo: i32, hi: i32| v.clamp(lo + 1, (hi - 2).max(lo + 1));
    (keep(x, screen.left, screen.right), keep(y, screen.top, screen.bottom))
}

/// Where a point in a thumbnail's picture lands on its screen: the same share of the way
/// across and down, which also undoes any squash of the picture, kept 1 px inside.
pub fn to_desk(content: Rect, screen: Rect, (x, y): (i32, i32)) -> (i32, i32) {
    // The share of the way is taken in whole pixels of the screen, rounded down.
    let along = |p: i32, from: i32, len: i32, to: i32, to_len: i32| {
        let share = f64::from(p - from) / f64::from(len.max(1));
        let offset = (share * f64::from(to_len)).floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i64;
        (i64::from(to) + offset).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    };
    let px = along(x, content.left, content.width(), screen.left, screen.width());
    let py = along(y, content.top, content.height(), screen.top, screen.height());
    inside(screen, (px, py))
}

/// Where a point on a screen shows in its thumbnail's picture, for the marker and the pointer.
pub fn to_preview(content: Rect, screen: Rect, (x, y): (i32, i32)) -> (i32, i32) {
    let along = |p: i32, from: i32, len: i32, to: i32, to_len: i32| {
        let share = f64::from(p - from) / f64::from(len.max(1));
        to + (share * f64::from(to_len)).floor() as i32
    };
    (
        along(x, screen.left, screen.width(), content.left, content.width()),
        along(y, screen.top, screen.height(), content.top, content.height()),
    )
}

/// A desktop point for a jump with no preview: kept 1 px inside the screen it is on, or
/// the nearest screen when it is in a gap or off the desk. None with no screens.
pub fn onto_screens(rects: &[Rect], at: (i32, i32)) -> Option<(usize, (i32, i32))> {
    let i = nearest(rects, at)?;
    Some((i, inside(rects[i], at)))
}

/// A key the preview takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    /// 1 to 9, on the main keys or the number pad.
    Number(u32),
    /// P, for the main screen.
    Main,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
}

/// The target marker Shift and the arrows move: a point on one screen, in desktop pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    pub screen: usize,
    pub at: (i32, i32),
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Cancel,
    /// Put the pointer on screen `screen`, by index, at `to`.
    Jump {
        screen: usize,
        to: (i32, i32),
    },
    /// Move the marker here.
    Mark(Marker),
}

/// What a key does in the preview. `screens` are the screens it shows and `all` every
/// screen's rect in Seam's order, mirrors too, so a mirror's number goes to the screen kept in
/// its place. `here` is the index of the screen under the pointer, and `marker` the marker
/// while there is one. A key that picks a screen lands on its
/// middle; Left and Right go to the previous and next screen in Seam's order, wrapping.
/// With Shift the arrows move the marker an eighth of its screen, from the middle of the
/// screen under the pointer at first, never off that screen; Enter goes to the marker.
pub fn on_key(screens: &[Screen], all: &[Rect], here: usize, marker: Option<Marker>, key: Key, shift: bool) -> Action {
    let n = screens.len();
    if n == 0 {
        return if key == Key::Escape { Action::Cancel } else { Action::Nothing };
    }
    let here = here.min(n - 1);
    let to = |i: usize| Action::Jump { screen: i, to: centre(screens[i].rect) };
    match (key, shift) {
        (Key::Escape, _) => Action::Cancel,
        (Key::Number(k), _) => by_number(screens, all, k).map_or(Action::Nothing, to),
        (Key::Main, _) => screens.iter().position(|s| s.primary).map_or(Action::Nothing, to),
        (Key::Left | Key::Right | Key::Up | Key::Down, true) => {
            let m = marker
                .filter(|m| m.screen < n)
                .unwrap_or_else(|| Marker { screen: here, at: centre(screens[here].rect) });
            let r = screens[m.screen].rect;
            let (dx, dy) = match key {
                Key::Left => (-r.width() / 8, 0),
                Key::Right => (r.width() / 8, 0),
                Key::Up => (0, -r.height() / 8),
                _ => (0, r.height() / 8),
            };
            Action::Mark(Marker { screen: m.screen, at: inside(r, (m.at.0 + dx, m.at.1 + dy)) })
        }
        (Key::Left, false) => to((here + n - 1) % n),
        (Key::Right, false) => to((here + 1) % n),
        (Key::Up | Key::Down, false) => Action::Nothing,
        (Key::Home, _) => to(0),
        (Key::End, _) => to(n - 1),
        (Key::Enter, _) => {
            marker.filter(|m| m.screen < n).map_or(Action::Nothing, |m| Action::Jump { screen: m.screen, to: m.at })
        }
    }
}

/// The position `SendInput` takes for a pixel with `MOUSEEVENTF_ABSOLUTE |
/// MOUSEEVENTF_VIRTUALDESK`: 0 to 65535 across the whole virtual screen, not only the main
/// one. Windows reads it back as `origin + n * size / 65536`, rounded down, so this rounds
/// up, which lands on exactly that pixel for a desk up to 65536 px across.
pub fn virtual_desk_norm(px: i32, py: i32, virtual_screen: Rect) -> (i32, i32) {
    let axis = |p: i32, origin: i32, size: i32| {
        let size = i64::from(size.max(1));
        let d = (i64::from(p) - i64::from(origin)).clamp(0, size - 1);
        ((d * 65536 + size - 1) / size) as i32
    };
    (axis(px, virtual_screen.left, virtual_screen.width()), axis(py, virtual_screen.top, virtual_screen.height()))
}

/// The clip leaves out part of the area the screens cover: a game or app holds the pointer.
pub fn confined(clip: &Rect, rects: &[Rect]) -> bool {
    let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for rc in rects {
        l = l.min(rc.left);
        t = t.min(rc.top);
        r = r.max(rc.right);
        b = b.max(rc.bottom);
    }
    clip.left > l || clip.top > t || clip.right < r || clip.bottom < b
}

/// A jump to `target` has to let go of the clip first: something holds the pointer, and
/// not where it is going.
pub fn needs_release(clip: &Rect, rects: &[Rect], target: (i32, i32)) -> bool {
    confined(clip, rects) && !clip.contains(target.0, target.1)
}

/// What a screen reader hears for a thumbnail: "Screen 2, DELL U2723QE", and ", main" for
/// the main screen.
pub fn spoken(s: &Screen) -> String {
    let name = if s.name.is_empty() { String::new() } else { format!(", {}", s.name) };
    let main = if s.primary { ", main" } else { "" };
    format!("Screen {}{name}{main}", s.number)
}

/// The label on a thumbnail, as Line Up's corner has it: "2 (DELL U2723QE)", or the number
/// alone for a screen with no name.
pub fn label(s: &Screen) -> String {
    if s.name.is_empty() { s.number.to_string() } else { format!("{} ({})", s.number, s.name) }
}
