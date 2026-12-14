//! Rotate windows across screens, on the window-control worker: the windows of each screen
//! that takes part move to the next screen in Seam's numbering, or the previous one. Where
//! each goes is `seam::carry`; this reads which windows are where, and which of them Seam
//! may not move. A tiled or Scrolling screen keeps its windows and receives none.

use super::tile::{Back, Done, Plan, Turn, Verb, placed, topmost};
use super::{Job, Outcome, centre, direction, free, geometry, into_zone, is_seam, movable, resized};
use seam::carry::{self, Held};
use seam::winutil;
use seam::zones;

pub(super) fn run(job: &Job, forward: bool, skip: &[String]) -> Result<Outcome, String> {
    let screens = direction::desk_screens(&job.mons, &job.links);
    let geo = geometry(job, &screens);
    // The screens in Line Up order: `carry`'s list and `order` agree, `order` says where each is in `geo`.
    let mut order: Vec<usize> = (0..geo.len()).collect();
    order.sort_by_key(|g| geo[*g].number);
    let list: Vec<carry::Screen> = order
        .iter()
        .map(|g| {
            let g = &geo[*g];
            carry::Screen { full: g.full, dpi: g.dpi, zones: g.zones.clone(), skip: skip.contains(&g.id) }
        })
        .collect();
    if list.iter().filter(|s| !s.skip).count() < 2 {
        return Err("Fewer than two screens take part. Tiled and Scrolling screens are left out".into());
    }
    let own = std::process::id();
    let (mut held, mut windows, mut stuck) = (Vec::new(), Vec::new(), 0);
    for h in winutil::top_level_windows() {
        if is_seam(h) || !winutil::is_snappable(h, own, &job.exclude) {
            continue;
        }
        let Some(rect) = winutil::visible_rect(h) else { continue };
        let (x, y) = centre(rect);
        let Some(s) = geo.iter().position(|g| g.bounds.contains(x, y)) else { continue };
        let Some(at) = order.iter().position(|g| *g == s).filter(|at| !list[*at].skip) else { continue };
        // Pinned, sticky and administrator windows stay, and so do the zones they hold on the target.
        if winutil::pin_bits(h) != 0 || topmost(h) || movable(h, &job.exclude).is_err() {
            stuck += 1;
            continue;
        }
        let maximized = winutil::is_maximized(h);
        let zone = if maximized { None } else { placed(job, &geo, s, h, rect) };
        held.push(Held { hwnd: h.0 as isize, screen: at, rect, zone, maximized });
        windows.push(h);
    }
    let moves = carry::carry(&list, &held, forward);
    if moves.is_empty() {
        return Err("No window can move across screens. Minimized, pinned and administrator windows stay".into());
    }
    let (mut placements, mut back) = (Vec::new(), Vec::new());
    for (w, h) in held.iter().zip(&windows) {
        let Some(m) = moves.iter().find(|m| m.hwnd == w.hwnd) else { continue };
        let (from, to) = (&geo[order[w.screen]], &geo[order[m.screen]]);
        let mut place = match m.zone {
            Some((a, b)) => into_zone(*h, to, a, b, m.rect),
            None if m.maximize => free(*h, to, m.rect),
            // As a move by hand puts it, at the size "When a window moves to another screen" asks for.
            None => free(*h, to, resized(job, *h, w.rect, from, to, m.rect)),
        };
        place.maximize = m.maximize;
        let before = match w.zone {
            Some((a, b)) => into_zone(*h, from, a, b, zones::span(from.zones[a], from.zones[b])),
            None => free(*h, from, w.rect),
        };
        back.push(Back { place: before, set: place.target, maximized: m.maximize, pulled: None });
        placements.push(place);
    }
    let done = Done {
        number: 0,
        tiled: placements.len(),
        left: stuck,
        screen: String::new(),
        changed: None,
        back,
        keep: Vec::new(),
        pick: false,
        split: false,
        pulled: false,
        turn: Some(Turn { verb: Verb::Rotate, tree: None, across: true }),
    };
    Ok(Outcome::Tile(Box::new(Plan { list: placements, layout: None, done })))
}
