//! The tests for pointer wrap: the stretches that wrap, and `decide` with them.

use super::super::{Crossing, Live, Move, Push, decide, decide_with};
use super::*;
use crate::desk::{Mon, walk};
use crate::geom::{place_against, predict, predict_centred};
use proptest::prelude::*;

fn mon(i: usize, rect: Rect, dpi: f64, primary: usize) -> Mon {
    Mon {
        id: format!("m{i}"),
        gdi: String::new(),
        name: String::new(),
        named: false,
        rect,
        raw_dpi: dpi,
        primary: i == primary,
    }
}

/// The desk these screens and borders make, with wrap on `ways`. The first screen is the primary.
fn desk_with(screens: &[(Rect, f64)], links: &[Link], ways: Ways) -> Live {
    let mons: Vec<Mon> = screens.iter().enumerate().map(|(i, &(r, dpi))| mon(i, r, dpi, 0)).collect();
    let rects: Vec<Rect> = mons.iter().map(|m| m.rect).collect();
    let (placed, reached) = walk(&mons, links, 0.0);
    let spans = spans(&rects, links, &placed, &reached, ways);
    Live { rects, links: links.to_vec(), wrap: Wrap { spans, ..Wrap::default() }, ..Live::default() }
}

fn desk(screens: &[(Rect, f64)], links: &[Link]) -> Live {
    desk_with(screens, links, Ways::Both)
}

/// The same desk with wrap off.
fn off(live: &Live) -> Live {
    Live {
        rects: live.rects.clone(),
        links: live.links.clone(),
        edge_resistance: live.edge_resistance,
        glue_push: live.glue_push,
        wrap: Wrap::OFF,
    }
}

fn link(a: usize, b: usize, side: Side, map: EdgeMap) -> Link {
    Link { a, b, side, map, glued: false, not_on_desk: false }
}

/// The wrap `decide` makes of this move, if it wraps.
fn wrap_of(live: &Live, prev: (i32, i32), pt: (i32, i32)) -> Option<Crossing> {
    match decide(live, prev, pt) {
        Some(Move::Wrap(c)) => Some(c),
        _ => None,
    }
}

/// A pointer step that leaves `r` through `side` at absolute coordinate `along`, moving `past`
/// pixels beyond the edge (0 = the first pixel out).
fn step_out(r: &Rect, side: Side, along: i32, past: i32) -> ((i32, i32), (i32, i32)) {
    match side {
        Side::Right => ((r.right - 1, along), (r.right + past, along)),
        Side::Left => ((r.left, along), (r.left - 1 - past, along)),
        Side::Bottom => ((along, r.bottom - 1), (along, r.bottom + past)),
        Side::Top => ((along, r.top), (along, r.top - 1 - past)),
    }
}

fn along_of(side: Side, p: (i32, i32)) -> i32 {
    if side.along_is_y() { p.1 } else { p.0 }
}

// ------------------------------------------------------------- spans --

#[test]
fn two_screens_side_by_side_wrap_across_the_desk_and_each_up_and_down() {
    let a = Rect::new(0, 0, 1920, 1080);
    let b = Rect::new(1920, 0, 1920, 1080);
    let l = desk(&[(a, 96.0), (b, 96.0)], &[]);

    let (prev, pt) = step_out(&b, Side::Right, 500, 0);
    let c = wrap_of(&l, prev, pt).unwrap();
    assert_eq!((c.src, c.dst, c.side, c.to), (1, 0, Side::Right, (0, 500)));
    let (prev, pt) = step_out(&a, Side::Left, 300, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| (c.dst, c.to)), Some((1, (3839, 300))));
    // Up and down, each screen is its own opposite edge.
    let (prev, pt) = step_out(&a, Side::Top, 700, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| (c.dst, c.to)), Some((0, (700, 1079))));
    let (prev, pt) = step_out(&b, Side::Bottom, 2500, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| (c.dst, c.to)), Some((1, (2500, 0))));
    // The border between them is Windows' to cross.
    let (prev, pt) = step_out(&a, Side::Right, 500, 0);
    assert_eq!(decide(&l, prev, pt), None);
}

#[test]
fn a_wrap_keeps_the_push_past_the_edge_and_holds_at_the_edge() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let l = desk(&[(a, 96.0), (b, 96.0)], &[]);
    let c = wrap_of(&l, (1999, 400), (2005, 410)).unwrap();
    // It crossed the edge at 401, on the way from 400 to 410.
    assert_eq!((c.over, c.to, c.hold, c.glue), (5, (5, 401), Some((1999, 410)), None));
}

#[test]
fn a_wrap_waits_for_the_glued_edge_push() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let mut l = desk(&[(a, 96.0), (b, 96.0)], &[]);
    l.glue_push = 60;
    // The hook asks for a glued edge's push, with no button down.
    let need = l.push_needed(true, || false);
    assert_eq!(need, 60);
    let right = wrap_of(&l, (1999, 500), (2019, 500)).unwrap();
    let (push, go) = Push::default().after(Some(&right), need);
    assert!(!go);
    let (push, go) = push.after(Some(&right), need);
    assert!(!go);
    let (_, go) = push.after(Some(&right), need);
    assert!(go, "60 px pushed in three moves of 20");
    // Edge resistance, when larger, holds a wrap as long.
    l.edge_resistance = 90;
    assert_eq!(l.push_needed(true, || false), 90);
}

#[test]
fn mixed_scales_land_at_the_same_height_on_the_desk() {
    // Two screens of the same size on the desk, one with twice the pixels.
    let a = Rect::new(0, 0, 1920, 1080);
    let b = Rect::new(1920, 0, 3840, 2160);
    let l = desk(&[(a, 96.0), (b, 192.0)], &[]);
    let (prev, pt) = step_out(&b, Side::Right, 2000, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((0, 1000)));
    let (prev, pt) = step_out(&a, Side::Left, 1000, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((5759, 2000)));
}

#[test]
fn a_lined_up_border_follows_its_map_on_the_desk() {
    // B sits 100 px of A lower on the desk than in Windows, so the wrap lands 100 px higher.
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let l = desk(&[(a, 96.0), (b, 96.0)], &[link(0, 1, Side::Right, EdgeMap { s: 1.0, o: -100.0 })]);
    let (prev, pt) = step_out(&b, Side::Right, 500, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((0, 600)));
    // Nothing of A at that height: B's own left side has the border, so it stays.
    let (prev, pt) = step_out(&b, Side::Right, 950, 0);
    assert_eq!(decide(&l, prev, pt), None);
    // The lined-up sides never wrap, and the outer ones still do.
    for s in &l.wrap.spans {
        assert!(!(s.src == 0 && s.side == Side::Right) && !(s.src == 1 && s.side == Side::Left), "{s:?}");
        assert!(!(s.dst == 0 && s.side == Side::Left) && !(s.dst == 1 && s.side == Side::Right), "{s:?}");
    }
}

#[test]
fn a_screen_set_higher_has_no_counterpart_above_the_other() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, -500, 1000, 2000);
    let l = desk(&[(a, 96.0), (b, 96.0)], &[]);
    // Beside A, B's right edge wraps to A's left.
    let (prev, pt) = step_out(&b, Side::Right, 500, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((0, 500)));
    // Above A, Windows carries the pointer from B's left onto A, so B's left isn't outer.
    let (prev, pt) = step_out(&b, Side::Right, -200, 0);
    assert_eq!(decide(&l, prev, pt), None);
    // B reaches past A's top, where Windows carries the pointer onto B.
    let (prev, pt) = step_out(&a, Side::Top, 500, 0);
    assert_eq!(decide(&l, prev, pt), None);
    // B's own top and bottom are outer.
    let (prev, pt) = step_out(&b, Side::Top, 1500, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((1500, 1499)));
}

#[test]
fn negative_coordinates_and_a_portrait_screen_left_of_the_primary() {
    let a = Rect::new(0, 0, 2560, 1440);
    let p = Rect::new(-1080, -240, 1080, 1920);
    let l = desk(&[(a, 109.0), (p, 92.0)], &[]);
    // A's right edge wraps to the portrait screen's left, scaled by the two densities.
    let (prev, pt) = step_out(&a, Side::Right, 720, 0);
    let c = wrap_of(&l, prev, pt).unwrap();
    assert_eq!(c.dst, 1);
    assert_eq!(c.to.0, -1080);
    // 960 px of A below P's top on the desk is 960 * 92 / 109 px of P.
    assert_eq!(c.to.1, -240 + (960.0f64 * 92.0 / 109.0).round() as i32);
    // And back.
    let (prev, pt) = step_out(&p, Side::Left, c.to.1, 0);
    let back = wrap_of(&l, prev, pt).unwrap();
    assert_eq!(back.dst, 0);
    assert!((back.to.1 - 720).abs() <= 1, "{:?}", back.to);
}

#[test]
fn glued_screens_wrap_past_the_end_of_the_glue_only_where_nothing_lies_beyond() {
    // B is glued to A's right across a 100 px gap and covers A's top half on the desk.
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1100, 0, 1000, 500);
    let glue = Link { glued: true, ..link(0, 1, Side::Right, EdgeMap { s: 1.0, o: 0.0 }) };
    let l = desk(&[(a, 96.0), (b, 96.0)], &[glue]);
    // Along the glue it crosses as before.
    let (prev, pt) = step_out(&a, Side::Right, 200, 0);
    assert!(matches!(decide(&l, prev, pt), Some(Move::Cross(c)) if c.dst == 1));
    // Past its end the dead edge is outer, so it wraps instead of stopping.
    let (prev, pt) = step_out(&a, Side::Right, 800, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| (c.dst, c.to)), Some((0, (0, 800))));
    assert!(matches!(decide(&off(&l), prev, pt), Some(Move::Block(_))));

    // With a screen below B on the desk, something lies beyond, and it still stops.
    let c = Rect::new(1100, 500, 1000, 500);
    let l = desk(&[(a, 96.0), (b, 96.0), (c, 96.0)], &[glue]);
    assert!(matches!(decide(&l, prev, pt), Some(Move::Block(_))));
}

#[test]
fn a_border_not_on_the_desk_never_wraps() {
    // A and B touch in Windows only; C is glued below A, so A has company on the desk.
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let c = Rect::new(0, 1100, 1000, 1000);
    let apart = Link { not_on_desk: true, ..link(0, 1, Side::Right, EdgeMap { s: 1.0, o: 0.0 }) };
    let glue = Link { glued: true, ..link(0, 2, Side::Bottom, EdgeMap { s: 1.0, o: 0.0 }) };
    let l = desk(&[(a, 96.0), (b, 96.0), (c, 96.0)], &[apart, glue]);
    assert!(!l.wrap.spans.is_empty());
    for s in &l.wrap.spans {
        assert!(s.src != 1 && s.dst != 1, "B isn't on the desk: {s:?}");
        assert!(!(s.src == 0 && s.side == Side::Right) && !(s.dst == 0 && s.side == Side::Left), "{s:?}");
    }
    // The border still stops the pointer, wrap or not.
    let (prev, pt) = step_out(&a, Side::Right, 500, 0);
    assert_eq!(decide(&l, prev, pt), Some(Move::Block(prev)));
}

#[test]
fn one_screen_or_none_never_wraps() {
    let a = Rect::new(-1920, -100, 1920, 1080);
    let l = desk(&[(a, 96.0)], &[]);
    assert!(l.wrap.spans.is_empty());
    let (prev, pt) = step_out(&a, Side::Left, 0, 3);
    assert_eq!(decide(&l, prev, pt), None);
    assert!(desk(&[], &[]).wrap.spans.is_empty());
}

#[test]
fn a_screen_off_the_desk_neither_wraps_nor_stops_one() {
    // A virtual screen far away touches nothing, so the walk never reaches it.
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let far = Rect::new(9000, 5000, 800, 600);
    let l = desk(&[(a, 96.0), (b, 96.0), (far, 96.0)], &[]);
    assert!(l.wrap.spans.iter().all(|s| s.src != 2 && s.dst != 2));
    let (prev, pt) = step_out(&b, Side::Right, 500, 0);
    assert_eq!(wrap_of(&l, prev, pt).map(|c| c.to), Some((0, 500)));
}

#[test]
fn ways_pick_the_sides() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let screens = [(a, 96.0), (b, 96.0)];
    let sides = |ways| desk_with(&screens, &[], ways).wrap.spans.iter().map(|s| s.side).collect::<Vec<_>>();
    assert!(sides(Ways::LeftRight).iter().all(|s| s.along_is_y()));
    assert!(sides(Ways::UpDown).iter().all(|s| !s.along_is_y()));
    assert_eq!(sides(Ways::Both).len(), sides(Ways::LeftRight).len() + sides(Ways::UpDown).len());
    assert_eq!(Ways::from_name("up_down"), Ways::UpDown);
    assert_eq!(Ways::from_name("sideways"), Ways::Both);
    assert_eq!(WrapKey::from_name("shift"), WrapKey::Shift);
    assert_eq!(WrapKey::from_name("alt"), WrapKey::None);
}

#[test]
fn the_keys_and_buttons_are_asked_only_for_a_wrap_and_can_refuse_it() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let l = desk(&[(a, 96.0), (b, 96.0)], &[]);
    let asked = &std::cell::Cell::new(0);
    let ask = |answer| {
        move || {
            asked.set(asked.get() + 1);
            answer
        }
    };
    // A move on the screen, or onto the other one, doesn't ask.
    assert_eq!(decide_with(&l, (500, 500), (510, 500), ask(true)), None);
    assert_eq!(decide_with(&l, (999, 500), (1001, 500), ask(true)), None);
    assert_eq!(asked.get(), 0);
    // A wrap asks once, and a refusal leaves the move as it was without wrap.
    assert!(matches!(decide_with(&l, (1999, 500), (2001, 500), ask(true)), Some(Move::Wrap(_))));
    assert_eq!(decide_with(&l, (1999, 500), (2001, 500), ask(false)), None);
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_rest_or_a_push_in_the_overview_corner_never_wraps() {
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let mut l = desk(&[(a, 96.0), (b, 96.0)], &[]);
    l.wrap.keep_out = vec![Rect::new(0, 0, 4, 4)];
    // Resting there is no move off the screen.
    assert_eq!(decide(&l, (0, 0), (0, 0)), None);
    // Pushing out of the corner, either way, is left to Windows, which keeps it there.
    assert_eq!(decide(&l, (0, 2), (-3, 2)), None);
    assert_eq!(decide(&l, (2, 0), (2, -3)), None);
    // Out through the corner, from anywhere, it doesn't wrap either.
    assert_eq!(decide(&l, (20, 30), (-5, -2)), None);
    assert_eq!(decide(&l, (1990, 990), (2003, 1004)), None);
    // Just outside the corner it wraps.
    assert!(wrap_of(&l, (0, 10), (-1, 10)).is_some());
}

#[test]
fn wrap_off_is_the_default_and_never_asks() {
    assert_eq!(Live::default().wrap, Wrap::OFF);
    let a = Rect::new(0, 0, 1000, 1000);
    let b = Rect::new(1000, 0, 1000, 1000);
    let l = off(&desk(&[(a, 96.0), (b, 96.0)], &[]));
    let never = || -> bool { panic!("asked with wrap off") };
    assert_eq!(decide_with(&l, (1999, 500), (2001, 500), never), None);
    assert_eq!(decide_with(&l, (0, 500), (-2, 500), never), None);
}

// -------------------------------------------------------- properties --

const DPIS: [f64; 5] = [0.0, 92.0, 96.0, 140.0, 163.0];
const SIDES4: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

/// One screen added to the desk: the one it joins (by index, modulo), the side, its size, where
/// along the edge it sits (0 to 1 of the overlapping range), its density, and how they meet:
/// 0 touching, 1 lined up, 2 Not on my desk, 3 glued across a gap.
type Add = (usize, usize, i32, i32, f64, usize, u8);

/// A desk built from `adds`, its primary moved to 0,0 so the others may sit at negative
/// coordinates. `None` when two screens would overlap in Windows or on the desk.
fn build(first: (i32, i32, usize), adds: &[Add], primary: usize) -> Option<Live> {
    let mut screens = vec![(Rect::new(0, 0, first.0, first.1), DPIS[first.2])];
    let mut links = Vec::new();
    for &(parent, side, w, h, at, dpi, kind) in adds {
        let p = parent % screens.len();
        let (pr, pd) = screens[p];
        let side = SIDES4[side % 4];
        let shape = Rect::new(0, 0, w, h);
        let (p0, plen, len) = (pr.along_origin(side), pr.along_len(side), shape.along_len(side));
        let origin = p0 - len + 1 + ((plen + len - 2) as f64 * at) as i32;
        let mut r = place_against(&pr, &shape, side, origin);
        if kind == 3 {
            r = match side {
                Side::Right => Rect::new(r.left + 50, r.top, w, h),
                Side::Left => Rect::new(r.left - 50, r.top, w, h),
                Side::Bottom => Rect::new(r.left, r.top + 50, w, h),
                Side::Top => Rect::new(r.left, r.top - 50, w, h),
            };
        }
        let i = screens.len();
        let d = DPIS[dpi];
        match kind {
            1 => links.push(link(p, i, side, predict(&pr, &r, side, pd, d))),
            2 => links.push(Link { not_on_desk: true, ..link(p, i, side, predict(&pr, &r, side, pd, d)) }),
            3 => links.push(Link { glued: true, ..link(p, i, side, predict_centred(&pr, &r, side, pd, d)) }),
            _ => {}
        }
        screens.push((r, d));
    }
    let primary = primary % screens.len();
    let (dx, dy) = (screens[primary].0.left, screens[primary].0.top);
    let screens: Vec<(Rect, f64)> =
        screens.into_iter().map(|(r, d)| (Rect::new(r.left - dx, r.top - dy, r.width(), r.height()), d)).collect();
    for i in 0..screens.len() {
        for j in i + 1..screens.len() {
            if screens[i].0.intersects(&screens[j].0) {
                return None;
            }
        }
    }
    let mons: Vec<Mon> = screens.iter().enumerate().map(|(i, &(r, d))| mon(i, r, d, primary)).collect();
    let rects: Vec<Rect> = mons.iter().map(|m| m.rect).collect();
    let (placed, reached) = walk(&mons, &links, 0.0);
    let on: Vec<&Placed> = placed.iter().filter(|p| reached[p.index]).collect();
    for (k, p) in on.iter().enumerate() {
        for q in &on[k + 1..] {
            let apart = p.x + p.w <= q.x + 1e-6
                || q.x + q.w <= p.x + 1e-6
                || p.y + p.h <= q.y + 1e-6
                || q.y + q.h <= p.y + 1e-6;
            if !apart {
                return None;
            }
        }
    }
    let spans = spans(&rects, &links, &placed, &reached, Ways::Both);
    Some(Live { rects, links, wrap: Wrap { spans, ..Wrap::default() }, ..Live::default() })
}

fn adds() -> impl Strategy<Value = Vec<Add>> {
    prop::collection::vec((0usize..4, 0usize..4, 600i32..2600, 600i32..2000, 0.0f64..1.0, 0usize..5, 0u8..4), 0..4)
}

/// A side of `i` with a border that isn't glued, or one not on the desk.
fn bordered(live: &Live, i: usize, side: Side) -> bool {
    live.links.iter().any(|l| (!l.glued || l.not_on_desk) && l.toward(i, side).is_some())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn no_wrap_at_a_side_with_a_border_and_none_with_one_screen(
        first in (600i32..2600, 600i32..2000, 0usize..5),
        adds in adds(),
        primary in 0usize..5,
    ) {
        let Some(live) = build(first, &adds, primary) else { return Ok(()) };
        for s in &live.wrap.spans {
            prop_assert!(!bordered(&live, s.src, s.side), "{s:?}");
            prop_assert!(!bordered(&live, s.dst, s.side.opposite()), "{s:?}");
            prop_assert!(s.lo < s.hi && s.lo >= -1e-6, "{s:?}");
            prop_assert!(s.hi <= live.rects[s.src].along_len(s.side) as f64 + 1e-6, "{s:?}");
        }
        if live.rects.len() == 1 {
            prop_assert!(live.wrap.spans.is_empty());
        }
    }

    #[test]
    fn a_wrap_then_a_wrap_back_returns_near_the_start(
        first in (600i32..2600, 600i32..2000, 0usize..5),
        adds in adds(),
        primary in 0usize..5,
    ) {
        let Some(live) = build(first, &adds, primary) else { return Ok(()) };
        for s in live.wrap.spans.iter().filter(|s| s.hi - s.lo >= 8.0) {
            let a = live.rects[s.src];
            let rel = ((s.lo + s.hi) / 2.0).floor() as i32;
            let (prev, pt) = step_out(&a, s.side, a.along_origin(s.side) + rel, 0);
            let Some(Move::Wrap(c)) = decide(&live, prev, pt) else { continue };
            let b = live.rects[c.dst];
            prop_assert_eq!(c.dst, s.dst);
            prop_assert!(b.contains(c.to.0, c.to.1), "{:?} off {:?}", c.to, b);
            prop_assert!(a.contains(c.hold.unwrap().0, c.hold.unwrap().1));
            let (prev, pt) = step_out(&b, s.side.opposite(), along_of(s.side, c.to), 0);
            let back = decide(&live, prev, pt);
            let Some(Move::Wrap(back)) = back else {
                return Err(TestCaseError::fail(format!("no way back from {:?}: {back:?}", c.to)));
            };
            prop_assert_eq!(back.dst, s.src);
            let tolerance = 1.0 + 0.5 / s.map.s;
            let start = a.along_origin(s.side) + rel;
            let off_by = (along_of(s.side, back.to) - start).abs() as f64;
            prop_assert!(off_by <= tolerance, "{} vs {start}, tolerance {tolerance}", along_of(s.side, back.to));
        }
    }

    #[test]
    fn decide_is_unchanged_with_wrap_off_and_wrap_only_takes_what_was_left_or_dead(
        first in (600i32..2600, 600i32..2000, 0usize..5),
        adds in adds(),
        primary in 0usize..5,
        moves in prop::collection::vec((0usize..5, 0usize..4, 0.0f64..1.0, 0i32..40, -40i32..40), 1..24),
        resistance in prop::sample::select(vec![0, 10]),
    ) {
        let Some(mut live) = build(first, &adds, primary) else { return Ok(()) };
        live.edge_resistance = resistance;
        let without = off(&live);
        for (i, side, at, past, slide) in moves {
            let r = live.rects[i % live.rects.len()];
            let side = SIDES4[side];
            let along = r.along_origin(side) + (at * (r.along_len(side) - 1) as f64) as i32;
            let (prev, pt) = step_out(&r, side, along, past);
            let pt = if side.along_is_y() { (pt.0, pt.1 + slide) } else { (pt.0 + slide, pt.1) };
            let before = decide_with(&without, prev, pt, || panic!("asked with wrap off"));
            prop_assert_eq!(decide_with(&live, prev, pt, || false), before);
            let now = decide(&live, prev, pt);
            if now == before {
                continue;
            }
            let Some(Move::Wrap(c)) = now else {
                return Err(TestCaseError::fail(format!("{now:?} for {before:?}")));
            };
            prop_assert!(matches!(before, None | Some(Move::Block(_))), "{before:?}");
            prop_assert!(!live.rects.iter().any(|r| r.contains(pt.0, pt.1)), "a screen under {pt:?}");
            prop_assert!(!bordered(&live, c.src, c.side), "{c:?}");
            prop_assert!(live.rects[c.dst].contains(c.to.0, c.to.1));
        }
    }
}
