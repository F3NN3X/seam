//! Pointer wrap: where moving off an outer edge of the desk puts the pointer, on the
//! opposite outer edge at the same place on the desk. The stretches that wrap are worked
//! out once, when the screens change, so a move off the desk only looks one up.
//!
//! An edge is outer where nothing on the desk lies beyond it at that height. A side never
//! wraps where it has a lined-up border or a Not on my desk border, or where a screen that
//! touches it in Windows reaches past it, as Ease cursor movement carries the pointer there.
//! The edge past the end of a glue does wrap where it is outer.

use super::Link;
use crate::desk::Placed;
use crate::geom::{EdgeMap, Rect, Side, remap_crossing, touching};

#[cfg(test)]
mod tests;

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

/// Which edges wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ways {
    #[default]
    Both,
    LeftRight,
    UpDown,
}

impl Ways {
    /// From the config's name. Anything else reads as both.
    pub fn from_name(name: &str) -> Ways {
        match name {
            "left_right" => Ways::LeftRight,
            "up_down" => Ways::UpDown,
            _ => Ways::Both,
        }
    }

    fn takes(self, side: Side) -> bool {
        match self {
            Ways::Both => true,
            Ways::LeftRight => side.along_is_y(),
            Ways::UpDown => !side.along_is_y(),
        }
    }
}

/// The key held for the pointer to wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapKey {
    #[default]
    None,
    Ctrl,
    Shift,
}

impl WrapKey {
    /// From the config's name. Anything else reads as none.
    pub fn from_name(name: &str) -> WrapKey {
        match name {
            "ctrl" => WrapKey::Ctrl,
            "shift" => WrapKey::Shift,
            _ => WrapKey::None,
        }
    }
}

/// A stretch of one screen's outer edge that wraps, and the screen it wraps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub src: usize,
    /// The side of `src` the pointer leaves by. It comes in on the opposite side of `dst`.
    pub side: Side,
    /// Where the stretch starts and ends along the edge, in pixels from `src`'s origin.
    pub lo: f64,
    pub hi: f64,
    pub dst: usize,
    /// From pixels along `src`'s edge to pixels along `dst`'s, each from its own origin.
    pub map: EdgeMap,
}

/// What `decide` needs to wrap. Empty, nothing wraps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wrap {
    pub spans: Vec<Span>,
    /// Where a push past the edge never wraps: the corners that open the overview.
    pub keep_out: Vec<Rect>,
    /// Checked by the hook, which knows the keys.
    pub key: WrapKey,
}

impl Wrap {
    pub const OFF: Wrap = Wrap { spans: Vec::new(), keep_out: Vec::new(), key: WrapKey::None };
}

/// A screen's edge on `side` in desk millimetres: where it starts along the edge, how long it
/// is, and how far out it lies, larger further out.
fn edge(p: &Placed, side: Side) -> (f64, f64, f64) {
    match side {
        Side::Right => (p.y, p.h, p.x + p.w),
        Side::Left => (p.y, p.h, -p.x),
        Side::Bottom => (p.x, p.w, p.y + p.h),
        Side::Top => (p.x, p.w, -p.y),
    }
}

/// Some of `q` lies past side `side` of `p` on the desk.
fn beyond(q: &Placed, p: &Placed, side: Side) -> bool {
    edge(q, side).2 > edge(p, side).2 + 1e-6
}

/// `p` covers the point `at` mm along an edge on `side`.
fn covers(p: &Placed, side: Side, at: f64) -> bool {
    let (start, len, _) = edge(p, side);
    start < at && at < start + len
}

/// Side `side` of screen `i` never wraps: it has a border that isn't glued, or a screen that
/// touches it in Windows reaches past it, where Ease cursor movement carries the pointer.
fn closed(rects: &[Rect], links: &[Link], i: usize, side: Side) -> bool {
    let a = rects[i];
    links.iter().any(|l| (!l.glued || l.not_on_desk) && l.toward(i, side).is_some())
        || rects.iter().any(|r| touching(&a, r).is_some() && super::reaches_past(r, &a, side))
}

/// The stretches that wrap, from the screens in Windows, their borders, and where they stand
/// on the desk (`desk::walk`). A screen the walk didn't reach isn't on the desk, so it neither
/// wraps nor stops a wrap. A desk of one screen doesn't wrap.
pub fn spans(rects: &[Rect], links: &[Link], desk: &[Placed], reached: &[bool], ways: Ways) -> Vec<Span> {
    let on: Vec<&Placed> = desk
        .iter()
        .filter(|p| reached.get(p.index) == Some(&true))
        .filter(|p| rects.get(p.index).is_some_and(|r| r.width() > 0 && r.height() > 0) && p.w > 0.0 && p.h > 0.0)
        .collect();
    let mut out: Vec<Span> = Vec::new();
    if on.len() < 2 {
        return out;
    }
    for s in &on {
        for side in SIDES.into_iter().filter(|&side| ways.takes(side)) {
            if closed(rects, links, s.index, side) {
                continue;
            }
            let (start, len, _) = edge(s, side);
            let mm = len / rects[s.index].along_len(side) as f64;
            // Where any screen starts or ends along this edge, the stretch may change.
            let mut cuts = vec![start, start + len];
            for q in &on {
                let (q0, ql, _) = edge(q, side);
                cuts.extend([q0, q0 + ql].into_iter().filter(|&c| start < c && c < start + len));
            }
            cuts.sort_by(f64::total_cmp);
            cuts.dedup();
            for w in cuts.windows(2) {
                let at = (w[0] + w[1]) / 2.0;
                if w[1] - w[0] < 1e-6 || on.iter().any(|q| covers(q, side, at) && beyond(q, s, side)) {
                    continue;
                }
                // The screen furthest out the other way at this height; this one, at least.
                let Some(d) = on.iter().filter(|q| covers(q, side, at)).max_by(|q, r| {
                    edge(q, side.opposite()).2.total_cmp(&edge(r, side.opposite()).2).then(r.index.cmp(&q.index))
                }) else {
                    continue;
                };
                if closed(rects, links, d.index, side.opposite()) {
                    continue;
                }
                let (d0, dl, _) = edge(d, side);
                let mm_d = dl / rects[d.index].along_len(side) as f64;
                let map = EdgeMap { s: mm / mm_d, o: (start - d0) / mm_d };
                let (lo, hi) = ((w[0] - start) / mm, (w[1] - start) / mm);
                match out.last_mut() {
                    Some(last) if (last.src, last.side, last.dst) == (s.index, side, d.index) && last.hi == lo => {
                        last.hi = hi;
                    }
                    _ => out.push(Span { src: s.index, side, lo, hi, dst: d.index, map }),
                }
            }
        }
    }
    out
}

/// Where a move off `src` by side `side`, `along` the edge (absolute) and `over` pixels past it,
/// wraps to, if a stretch takes it and Windows has no screen just past the edge it comes in by.
pub(super) fn landing(
    live: &super::Live,
    src: usize,
    side: Side,
    along: f64,
    over: i32,
) -> Option<(usize, (i32, i32))> {
    let a = live.rects[src];
    let rel = along - a.along_origin(side) as f64;
    let span = live.wrap.spans.iter().find(|s| s.src == src && s.side == side && s.lo <= rel && rel < s.hi)?;
    let b = live.rects[span.dst];
    let last = b.along_len(side) - 1;
    let along_b = b.along_origin(side) + (span.map.apply(rel).round().clamp(0.0, last as f64) as i32);
    let over = over.max(0);
    let (to, outside) = match side {
        Side::Right => (((b.left + over).min(b.right - 1), along_b), (b.left - 1, along_b)),
        Side::Left => (((b.right - 1 - over).max(b.left), along_b), (b.right, along_b)),
        Side::Bottom => ((along_b, (b.top + over).min(b.bottom - 1)), (along_b, b.top - 1)),
        Side::Top => ((along_b, (b.bottom - 1 - over).max(b.top)), (along_b, b.bottom)),
    };
    if live.rects.iter().any(|r| r.contains(outside.0, outside.1)) {
        return None;
    }
    // Nor where a move back out would cross a glue, whose map can reach further than the desk
    // has the screens meet, so a wrap always has a wrap back.
    let back = side.opposite();
    let crosses = |l: &Link| {
        let to = l.toward(span.dst, back).filter(|_| !l.not_on_desk);
        to.is_some_and(|(p, m)| remap_crossing(&b, &live.rects[p], back, &m, along_b as f64, 0).is_some())
    };
    if live.links.iter().any(crosses) {
        return None;
    }
    Some((span.dst, to))
}
