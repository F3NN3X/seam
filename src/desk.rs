//! A desk is one set of connected screens. The tray and the panel both resolve
//! it from here, so they always agree on what's lined up.

use crate::config::{Config, Desk, DeskScreen, SavedBorder, WindowSize};
use crate::geom::{EdgeMap, Rect, Side, corridor, facing, facing_gap, predict_centred, touching};
use crate::layout::Link;
use crate::log;
use crate::state::{Border, BorderState};
use crate::zones;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct Mon {
    /// Stable monitor device path (survives reboots and port changes on the same GPU).
    pub id: String,
    /// GDI name like \\.\DISPLAY1, used to match display-config source modes.
    pub gdi: String,
    /// Friendly name from EDID, e.g. "DELL U2723QE".
    pub name: String,
    /// False when `name` is only a stand-in because Windows reported none.
    pub named: bool,
    /// Desktop rect in physical pixels.
    pub rect: Rect,
    /// Physical pixels per inch from EDID (0 if unknown, e.g. some TVs).
    pub raw_dpi: f64,
    pub primary: bool,
}

/// Resolve saved borders against the monitors that are connected right now.
/// A border applies if the two screens still touch on the same side, if it is
/// glued and the screens still face each other that way across a gap, or if
/// they still sit side by side on the desk without touching in Windows. A
/// border that isn't on the desk applies while the screens still touch.
pub fn resolve(mons: &[Mon], saved: Option<&[SavedBorder]>) -> Vec<Link> {
    let Some(saved) = saved else {
        log::info!("no saved layout for these screens");
        return Vec::new();
    };
    let known: Vec<Link> = saved
        .iter()
        .filter_map(|s| {
            let a = mons.iter().position(|m| m.id == s.a)?;
            let b = mons.iter().position(|m| m.id == s.b)?;
            if !s.map.is_valid() {
                log::info!("link {a}->{b} dropped: invalid map {:?}", s.map);
                return None;
            }
            Some(Link { a, b, side: s.side, map: s.map, glued: s.glued, not_on_desk: s.not_on_desk })
        })
        .collect();
    let now = |l: &Link| touching(&mons[l.a].rect, &mons[l.b].rect);
    let mut links: Vec<Link> = known.iter().copied().filter(|l| now(l) == Some(l.side)).collect();
    // Screens apart in Windows are placed through the touching borders, so those come first.
    let apart = apart_neighbours(mons, &links);
    for l in known.iter().filter(|l| now(l) != Some(l.side)) {
        let still = !l.not_on_desk
            && (l.glued && facing(&mons[l.a].rect, &mons[l.b].rect, l.side)
                || apart.iter().any(|p| {
                    (p.a, p.b, p.side) == (l.a, l.b, l.side) || (p.a, p.b, p.side) == (l.b, l.a, l.side.opposite())
                }));
        if still && now(l).is_none() {
            // Across a gap the link only acts where Windows has no screen under the pointer.
            links.push(Link { glued: true, ..*l });
        } else {
            log::info!("link {}->{} dropped: saved side {:?}, now {:?}", l.a, l.b, l.side, now(l));
        }
    }
    log::info!("resolved {} of {} saved link(s)", links.len(), saved.len());
    for l in &links {
        log::info!("link {}->{} {:?} s={} o={}", l.a, l.b, l.side, l.map.s, l.map.o);
    }
    links
}

pub fn has_neighbours(mons: &[Mon]) -> bool {
    (0..mons.len()).any(|i| (i + 1..mons.len()).any(|j| touching(&mons[i].rect, &mons[j].rect).is_some()))
}

/// Every pair of touching screens: the lined-up ones first, then the rest.
pub fn border_states(mons: &[Mon], links: &[Link]) -> Vec<Border> {
    let number = |i: usize| i as u32 + 1;
    let lined_up = links.iter().map(|l| Border {
        a: number(l.a),
        b: number(l.b),
        side: l.side,
        state: BorderState::LinedUp,
        glued: l.glued,
        not_on_desk: l.not_on_desk,
    });
    let linked = |i: usize, j: usize| links.iter().any(|l| (l.a, l.b) == (i, j) || (l.a, l.b) == (j, i));
    let open = (0..mons.len()).flat_map(|i| (i + 1..mons.len()).map(move |j| (i, j))).filter_map(|(i, j)| {
        let side = touching(&mons[i].rect, &mons[j].rect).filter(|_| !linked(i, j))?;
        Some(Border {
            a: number(i),
            b: number(j),
            side,
            state: BorderState::NotLinedUp,
            glued: false,
            not_on_desk: false,
        })
    });
    let apart = apart_neighbours(mons, links).into_iter().filter(|p| !linked(p.a, p.b)).map(|p| Border {
        a: number(p.a),
        b: number(p.b),
        side: p.side,
        state: BorderState::NotLinedUp,
        glued: false,
        not_on_desk: false,
    });
    lined_up.chain(open).chain(apart).collect()
}

/// A screen's place on the desk, in millimetres from the primary's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Index into the monitor list, so the Line Up number is this plus one.
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// False when the screen reports no size, so its size here comes from Line Up or is a guess.
    pub sized: bool,
}

/// How far apart a screen's density across and down can be and still be believed. Pixels are
/// square, or nearly so on a stretched mode; a panel that reports another panel's size isn't.
const MAX_DENSITY_RATIO: f64 = 1.5;

/// The raw density of a screen from what Windows works out across and down, or 0 when it
/// reports no size or one its picture can't have, such as 60 by 34 cm for 2560 by 720.
pub fn believable_dpi(across: u32, down: u32) -> f64 {
    let (x, y) = (f64::from(across), f64::from(down));
    if x <= 0.0 || y <= 0.0 || x.max(y) / x.min(y) >= MAX_DENSITY_RATIO { 0.0 } else { (x + y) / 2.0 }
}

/// The density of every screen. One that reports no size takes it from a border lined up with a
/// screen that has one, since the lines set the scale; without such a border 96 dpi is a guess.
fn densities(mons: &[Mon], links: &[Link]) -> Vec<f64> {
    let mut out: Vec<Option<f64>> = mons.iter().map(|m| (m.raw_dpi > 0.0).then_some(m.raw_dpi)).collect();
    for _ in 0..mons.len() {
        for l in links.iter().filter(|l| !l.not_on_desk && l.map.s > 0.0) {
            match (out[l.a], out[l.b]) {
                (Some(a), None) => out[l.b] = Some(a * l.map.s),
                (None, Some(b)) => out[l.a] = Some(b / l.map.s),
                _ => {}
            }
        }
    }
    out.into_iter().map(|d| d.unwrap_or(96.0)).collect()
}

fn to_mm(px: f64, dpi: f64) -> f64 {
    px / dpi * 25.4
}

/// Where `next` starts along the edge it shares with the placed screen, in mm
/// from the placed screen's origin. A lined-up border knows this physically;
/// otherwise the Windows pixel offset is the best there is.
fn along_offset(mons: &[Mon], links: &[Link], placed_dpi: f64, placed: usize, next: usize, side: Side) -> f64 {
    let map = |a, b| links.iter().find(|l| !l.not_on_desk && (l.a, l.b) == (a, b)).map(|l| l.map);
    if let Some(m) = map(placed, next) {
        return to_mm(-m.o / m.s, placed_dpi);
    }
    if let Some(m) = map(next, placed) {
        return to_mm(m.o, placed_dpi);
    }
    let px = mons[next].rect.along_origin(side) - mons[placed].rect.along_origin(side);
    to_mm(px as f64, placed_dpi)
}

/// The screens as they stand on the desk, for the Displays map. Walks outward
/// from the primary across touching screens and glued borders, but not across
/// a border that isn't on the desk.
pub fn physical_layout(mons: &[Mon], links: &[Link]) -> Vec<Placed> {
    walk(mons, links, 0.0).0
}

/// `physical_layout` with `gap` mm between screens that meet, and for each screen whether the
/// walk reached it. A screen that touches nothing isn't reached; it sits in the row to the right
/// as the Displays map has it (brief L, D804).
pub fn walk(mons: &[Mon], links: &[Link], gap: f64) -> (Vec<Placed>, Vec<bool>) {
    let dpi = densities(mons, links);
    let size = |i: usize| {
        let m = &mons[i];
        (to_mm(m.rect.width() as f64, dpi[i]), to_mm(m.rect.height() as f64, dpi[i]))
    };
    let at = |i: usize, x: f64, y: f64| {
        let (w, h) = size(i);
        Placed { index: i, x, y, w, h, sized: mons[i].raw_dpi > 0.0 }
    };
    let Some(first) = mons.iter().position(|m| m.primary).or_else(|| (!mons.is_empty()).then_some(0)) else {
        return (Vec::new(), Vec::new());
    };
    let mut placed = vec![at(first, 0.0, 0.0)];
    let mut queue = VecDeque::from([first]);
    while let Some(i) = queue.pop_front() {
        let Some(from) = placed.iter().find(|p| p.index == i).copied() else { continue };
        let glued = |j: usize| {
            links.iter().filter(|l| l.glued && !l.not_on_desk).find_map(|l| {
                if (l.a, l.b) == (i, j) {
                    Some(l.side)
                } else if (l.a, l.b) == (j, i) {
                    Some(l.side.opposite())
                } else {
                    None
                }
            })
        };
        for j in 0..mons.len() {
            if placed.iter().any(|p| p.index == j) {
                continue;
            }
            let off_desk = links.iter().any(|l| l.not_on_desk && ((l.a, l.b) == (i, j) || (l.a, l.b) == (j, i)));
            let Some(side) = touching(&mons[i].rect, &mons[j].rect).filter(|_| !off_desk).or_else(|| glued(j)) else {
                continue;
            };
            let along = along_offset(mons, links, dpi[i], i, j, side);
            let (w, h) = size(j);
            placed.push(match side {
                Side::Right => at(j, from.x + from.w + gap, from.y + along),
                Side::Left => at(j, from.x - w - gap, from.y + along),
                Side::Bottom => at(j, from.x + along, from.y + from.h + gap),
                Side::Top => at(j, from.x + along, from.y - h - gap),
            });
            queue.push_back(j);
        }
    }
    let reached: Vec<bool> = (0..mons.len()).map(|j| placed.iter().any(|p| p.index == j)).collect();
    // Screens that touch nothing sit in a row to the right.
    for j in 0..mons.len() {
        if !placed.iter().any(|p| p.index == j) {
            let right = placed.iter().map(|p| p.x + p.w).fold(f64::MIN, f64::max);
            placed.push(at(j, right + 50.0, 0.0));
        }
    }
    (placed, reached)
}

/// A size in millimetres is a size on a screen of this many "pixels" per inch.
pub const MM_PER_INCH: f64 = 25.4;

/// A frame's width and height in millimetres on a screen of this raw density, or
/// `None` when the screen doesn't report its size.
pub fn size_mm(w: i32, h: i32, raw_dpi: f64) -> Option<[f32; 2]> {
    (raw_dpi > 0.0).then(|| [to_mm(w as f64, raw_dpi) as f32, to_mm(h as f64, raw_dpi) as f32])
}

/// A frame `size` pixels big, centred where the move put it (`at`) and kept inside
/// the work area.
pub fn centred(size: (f64, f64), at: zones::Rect, work: zones::Rect) -> zones::Rect {
    let w = (size.0.round() as i32).clamp(1, work.w.max(1));
    let h = (size.1.round() as i32).clamp(1, work.h.max(1));
    let (cx, cy) = (at.x + at.w / 2, at.y + at.h / 2);
    let x = (cx - w / 2).min(work.x + work.w - w).max(work.x);
    let y = (cy - h / 2).min(work.y + work.h - h).max(work.y);
    zones::Rect { x, y, w, h }
}

/// Real size (§11.4): a frame `size` pixels big on a screen of `src_dpi` raw
/// density, the same size on the desk on one of `dst_dpi`. That is
/// `px_dst = px_src × raw_dpi_dst / raw_dpi_src` per axis, `centred` on `at`.
/// `None` when either screen doesn't report its size.
pub fn physical_rect(
    size: (f64, f64),
    src_dpi: f64,
    dst_dpi: f64,
    at: zones::Rect,
    work: zones::Rect,
) -> Option<zones::Rect> {
    if !(src_dpi > 0.0 && dst_dpi > 0.0) {
        return None;
    }
    let k = dst_dpi / src_dpi;
    Some(centred((size.0 * k, size.1 * k), at, work))
}

/// The frame a window moved to another screen gets, as `mode` says: the pixels it
/// had there, or its real size, `centred` on where the move put it (`at`). `None`
/// leaves the size to Windows: its own mode, or a real size where either screen
/// doesn't report its size.
pub fn moved_rect(
    mode: WindowSize,
    size: (f64, f64),
    (src_dpi, dst_dpi): (f64, f64),
    at: zones::Rect,
    work: zones::Rect,
) -> Option<zones::Rect> {
    match mode {
        WindowSize::Windows => None,
        WindowSize::Pixels => Some(centred(size, at, work)),
        WindowSize::Real => physical_rect(size, src_dpi, dst_dpi, at, work),
    }
}

/// How far apart two edges can be on the desk and still count as side by side, in mm.
const NEAR_MM: f64 = 25.0;
/// How much of an edge two screens must share to count as neighbours, in mm.
const SHARED_MM: f64 = 50.0;

/// Two screens that sit side by side on the desk but don't touch in Windows'
/// pixel layout, so Line Up can still give them a border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub a: usize,
    /// Right of or below `a`.
    pub b: usize,
    pub side: Side,
    /// Where the screens' sizes put the border, before it's lined up.
    pub guess: EdgeMap,
}

fn shared(a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    a1.min(b1) - a0.max(b0)
}

/// Whether `q` sits against the `side` (Right or Bottom) of `p` on the desk.
fn beside(p: &Placed, q: &Placed, side: Side) -> bool {
    match side {
        Side::Right => (q.x - (p.x + p.w)).abs() <= NEAR_MM && shared(p.y, p.y + p.h, q.y, q.y + q.h) >= SHARED_MM,
        Side::Bottom => (q.y - (p.y + p.h)).abs() <= NEAR_MM && shared(p.x, p.x + p.w, q.x, q.x + q.w) >= SHARED_MM,
        Side::Left | Side::Top => false,
    }
}

/// Screens that meet on the desk but not in Windows, such as a tall screen
/// beside two stacked ones. Windows must still have them the same way round,
/// so a move off that edge heads towards the other screen.
pub fn apart_neighbours(mons: &[Mon], links: &[Link]) -> Vec<Apart> {
    let placed = physical_layout(mons, links);
    let at = |i: usize| placed.iter().find(|p| p.index == i).filter(|p| p.sized);
    let mut out = Vec::new();
    for i in 0..mons.len() {
        for j in (i + 1)..mons.len() {
            let (ri, rj) = (&mons[i].rect, &mons[j].rect);
            let (Some(pi), Some(pj)) = (at(i), at(j)) else { continue };
            if touching(ri, rj).is_some() {
                continue;
            }
            let found = [
                (rj.left >= ri.right && beside(pi, pj, Side::Right)).then_some((i, j, Side::Right)),
                (ri.left >= rj.right && beside(pj, pi, Side::Right)).then_some((j, i, Side::Right)),
                (rj.top >= ri.bottom && beside(pi, pj, Side::Bottom)).then_some((i, j, Side::Bottom)),
                (ri.top >= rj.bottom && beside(pj, pi, Side::Bottom)).then_some((j, i, Side::Bottom)),
            ];
            if let Some((a, b, side)) = found.into_iter().flatten().next() {
                let (pa, pb) = if a == i { (pi, pj) } else { (pj, pi) };
                let (start_a, start_b) = if side.along_is_y() { (pa.y, pb.y) } else { (pa.x, pb.x) };
                // Only screens that report a size get here.
                let (da, db) = (mons[a].raw_dpi, mons[b].raw_dpi);
                let guess = EdgeMap { s: db / da, o: (start_a - start_b) / 25.4 * db };
                out.push(Apart { a, b, side, guess });
            }
        }
    }
    out
}

/// A pair of screens Line Up can offer to glue across a gap in Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub a: usize,
    /// Right of or below `a`.
    pub b: usize,
    pub side: Side,
    pub guess: EdgeMap,
    /// True when the screens' sizes put them side by side on the desk, false
    /// when only the pixel layout has them facing each other.
    pub apart: bool,
}

/// Every pair that could be glued: the `apart_neighbours`, then screens that face
/// each other across a gap of up to `MAX_GLUE_GAP_PX` with nothing in between.
pub fn glue_candidates(mons: &[Mon], links: &[Link]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = apart_neighbours(mons, links)
        .into_iter()
        .map(|p| Candidate { a: p.a, b: p.b, side: p.side, guess: p.guess, apart: true })
        .collect();
    for i in 0..mons.len() {
        for j in (i + 1)..mons.len() {
            let (ri, rj) = (&mons[i].rect, &mons[j].rect);
            let Some((side, _)) = facing_gap(ri, rj) else { continue };
            let (a, b, side) = match side {
                Side::Right | Side::Bottom => (i, j, side),
                Side::Left | Side::Top => (j, i, side.opposite()),
            };
            if out.iter().any(|c| (c.a, c.b) == (a, b)) {
                continue;
            }
            let gap = corridor(&mons[a].rect, &mons[b].rect, side);
            if mons.iter().enumerate().any(|(k, m)| k != a && k != b && m.rect.intersects(&gap)) {
                continue;
            }
            let guess = predict_centred(&mons[a].rect, &mons[b].rect, side, mons[a].raw_dpi, mons[b].raw_dpi);
            out.push(Candidate { a, b, side, guess, apart: false });
        }
    }
    out
}

/// "PG32UCDM + 3 more", or the generic name when no screen reports a name.
pub fn default_name(mons: &[Mon]) -> String {
    match (mons.iter().find(|m| m.named), mons.len()) {
        (Some(m), 1) => m.name.clone(),
        (Some(m), n) => format!("{} + {} more", m.name, n - 1),
        (None, n) => Desk::placeholder(n),
    }
}

/// A calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// Days since 1970-01-01 (Howard Hinnant's algorithm).
    fn days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = i64::from((self.month + 9) % 12);
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
}

/// "12 Oct".
pub fn month_day(date: Date) -> String {
    let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", date.day, names[(date.month as usize).clamp(1, 12) - 1])
}

/// How long ago `then` was, by the calendar: "today", "yesterday", "3 days ago",
/// then the date from a week on. A day in the future counts as today.
pub fn relative_day(today: Date, then: Date) -> String {
    match today.days() - then.days() {
        ..=0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n @ 2..=6 => format!("{n} days ago"),
        _ => month_day(then),
    }
}

/// Record that this desk is the connected one, creating it the first time and
/// replacing a migrated desk's generic name now that the screens can be asked.
pub fn note_active(cfg: &mut Config, sig: &str, mons: &[Mon], now: u64) {
    let desk = cfg.desks.entry(sig.to_string()).or_default();
    if desk.name.is_empty() || desk.name == Desk::placeholder(mons.len()) {
        desk.name = default_name(mons);
    }
    desk.last_seen = now;
}

/// The screens as a desk remembers them: where Windows has each, and where it stands on the
/// desk (in mm) once the desk is lined up. Without links there is no physical position.
pub fn screens_of(mons: &[Mon], links: &[Link]) -> Vec<DeskScreen> {
    let placed = if links.is_empty() { Vec::new() } else { physical_layout(mons, links) };
    mons.iter()
        .enumerate()
        .map(|(i, m)| DeskScreen {
            id: m.id.clone(),
            number: i as u32 + 1,
            name: m.name.clone(),
            rect: [m.rect.left, m.rect.top, m.rect.width(), m.rect.height()],
            primary: m.primary,
            mm: placed.iter().find(|p| p.index == i).map(|p| [p.x as f32, p.y as f32, p.w as f32, p.h as f32]),
        })
        .collect()
}

/// Write the connected desk's screens when they differ from what it has. Returns whether it changed.
pub fn note_screens(cfg: &mut Config, sig: &str, mons: &[Mon], links: &[Link]) -> bool {
    let Some(desk) = cfg.desks.get_mut(sig) else { return false };
    let screens = screens_of(mons, links);
    if desk.screens == screens {
        return false;
    }
    desk.screens = screens;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen with no reported size, so only the pixel layout can place it.
    fn mon(id: &str, rect: Rect) -> Mon {
        Mon { id: id.into(), gdi: String::new(), name: id.into(), named: true, rect, raw_dpi: 0.0, primary: false }
    }

    #[test]
    fn a_size_the_picture_cant_have_isnt_believed() {
        // A 2560 x 720 panel whose EDID says 597 x 336 mm.
        assert_eq!(believable_dpi(109, 54), 0.0);
        assert_eq!(believable_dpi(0, 0), 0.0);
        assert_eq!(believable_dpi(93, 93), 93.0);
        // Rounding, and 4:3 stretched over a 16:9 screen.
        assert_eq!(believable_dpi(138, 139), 138.5);
        assert!(believable_dpi(72, 96) > 0.0);
    }

    #[test]
    fn a_screen_without_a_size_takes_it_from_a_lined_up_border() {
        let big = Mon { raw_dpi: 100.0, primary: true, ..mon("big", Rect::new(0, 0, 4000, 2000)) };
        let mons = [big, mon("panel", Rect::new(0, 2000, 2000, 500))];
        let map = |s, o| crate::geom::EdgeMap { s, o };
        let link = Link { a: 0, b: 1, side: Side::Bottom, map: map(2.0, 0.0), glued: false, not_on_desk: false };
        // Twice the density of the screen above it: 2000 px at 200 dpi.
        let placed = physical_layout(&mons, &[link]);
        assert!((placed[1].w - 254.0).abs() < 1e-6 && !placed[1].sized);
        // A border that isn't on the desk was never lined up, so it says nothing.
        let off = Link { not_on_desk: true, ..link };
        assert!((densities(&mons, &[off])[1] - 96.0).abs() < 1e-9);
        // Either way round.
        let back = Link { a: 1, b: 0, side: Side::Top, map: map(0.5, 0.0), ..link };
        assert!((densities(&mons, &[back])[1] - 200.0).abs() < 1e-9);
    }

    #[test]
    fn a_glued_border_that_isnt_on_the_desk_places_no_screen() {
        let main = Mon { primary: true, ..mon("a", Rect::new(0, 0, 1000, 1000)) };
        let mons = [main, mon("b", Rect::new(0, 1000, 1000, 1000))];
        let map = EdgeMap { s: 1.0, o: 0.0 };
        let glue = Link { a: 0, b: 1, side: Side::Bottom, map, glued: true, not_on_desk: false };
        assert_eq!(walk(&mons, &[glue], 0.0).1, [true, true]);
        assert_eq!(walk(&mons, &[Link { not_on_desk: true, ..glue }], 0.0).1, [true, false]);
    }

    #[test]
    fn screens_are_remembered_with_a_place_in_mm_only_when_lined_up() {
        let mut left = mon("a", Rect::new(0, 0, 1000, 1000));
        left.primary = true;
        let right = mon("b", Rect::new(1000, 0, 1000, 1000));
        let mons = [left, right];
        let plain = screens_of(&mons, &[]);
        assert_eq!(plain.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 2]);
        assert!(plain[0].primary && !plain[1].primary);
        assert_eq!(plain[1].rect, [1000, 0, 1000, 1000]);
        assert!(plain.iter().all(|s| s.mm.is_none()));
        let link =
            Link { a: 0, b: 1, side: Side::Right, map: EdgeMap { s: 1.0, o: 0.0 }, glued: false, not_on_desk: false };
        let lined = screens_of(&mons, &[link]);
        assert!(lined[0].mm.is_some() && lined[1].mm.is_some());
    }

    #[test]
    fn note_screens_writes_only_when_they_changed() {
        let mons = [mon("a", Rect::new(0, 0, 1000, 1000))];
        let mut cfg = Config::default();
        assert!(!note_screens(&mut cfg, "a", &mons, &[]), "an unknown desk is left alone");
        cfg.desks.insert("a".into(), Desk::default());
        assert!(note_screens(&mut cfg, "a", &mons, &[]));
        assert!(!note_screens(&mut cfg, "a", &mons, &[]));
        let moved = [mon("a", Rect::new(0, 0, 2000, 1000))];
        assert!(note_screens(&mut cfg, "a", &moved, &[]));
        assert_eq!(cfg.desks["a"].screens[0].rect, [0, 0, 2000, 1000]);
    }

    #[test]
    fn a_glued_border_holds_across_a_gap_and_when_it_closes_but_not_when_it_flips() {
        let saved = [SavedBorder {
            a: "a".into(),
            b: "b".into(),
            side: Side::Right,
            map: EdgeMap { s: 1.0, o: 0.0 },
            glued: true,
            not_on_desk: false,
        }];
        let left = mon("a", Rect::new(0, 0, 1000, 1000));
        let sides = |b: Rect| {
            resolve(&[left.clone(), mon("b", b)], Some(&saved)).iter().map(|l| (l.side, l.glued)).collect::<Vec<_>>()
        };
        assert_eq!(sides(Rect::new(1150, 0, 1000, 1000)), [(Side::Right, true)]);
        assert_eq!(sides(Rect::new(1000, 0, 1000, 1000)), [(Side::Right, true)]);
        assert_eq!(sides(Rect::new(-1150, 0, 1000, 1000)), []);
        assert_eq!(sides(Rect::new(900, 0, 1000, 1000)), []);
    }

    #[test]
    fn a_border_not_on_the_desk_holds_only_while_the_screens_touch() {
        let saved = [SavedBorder {
            a: "a".into(),
            b: "b".into(),
            side: Side::Bottom,
            map: EdgeMap { s: 1.0, o: 7.0 },
            glued: false,
            not_on_desk: true,
        }];
        let top = mon("a", Rect::new(0, 0, 1000, 1000));
        let kept = |b: Rect| {
            resolve(&[top.clone(), mon("b", b)], Some(&saved))
                .iter()
                .map(|l| (l.side, l.glued, l.not_on_desk))
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(Rect::new(0, 1000, 1000, 500)), [(Side::Bottom, false, true)]);
        assert_eq!(kept(Rect::new(0, 1100, 1000, 500)), []);
    }
}
