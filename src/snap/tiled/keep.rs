//! Keeping the arrangement: each tiled window is marked with its place in its tree
//! (`seam::tilemark`), so a restart of Seam tiles the same windows in the same tiles at
//! the same sizes. A screen that goes away leaves the marks on its windows, and once it is
//! back and Windows has settled, they are read the same way. A window someone moved
//! meanwhile isn't pulled back (D562).

use super::fill::filled_rect;
use super::gaps::retry_or_kill;
use super::*;
use seam::strip::Column;
use seam::tilemark::{self, Hold, Mark, Place};

/// Windows goes on moving windows for a while after a screen comes or goes.
const SETTLED_MS: u32 = 1500;

/// A window whose screen went, or whose desk changed, while it was tiled.
pub(super) struct Away {
    /// Where it was before tiling took it, for Free all.
    before: Option<Rect>,
    /// The screen its tree was on.
    screen: String,
    /// That screen was gone once Windows settled, so Windows may move it back by itself.
    screen_gone: bool,
    /// Where Windows left it, once settled. None until then.
    left: Option<Rect>,
}

/// The timer repeats until the engine is free to take it.
unsafe extern "system" fn on_settled(_: HWND, _: u32, id: usize, _: u32) {
    let taken = with_engine(|e| {
        if e.tiling.return_timer == id {
            e.tiling.return_timer = 0;
            e.tiled_settled();
        }
    });
    retry_or_kill(taken.is_some(), id, on_settled);
}

/// Whether a window may have its tile back. One from a screen that went (`away`): it is
/// where Windows left it, or back on its screen. One from before a restart: where tiling
/// put it (`there`), or anywhere on its screen when the screen itself `changed` since.
fn comes_back(away: Option<(bool, Option<Rect>)>, now: Rect, on_screen: bool, there: bool, changed: bool) -> bool {
    match away {
        Some((screen_gone, left)) => {
            left.is_none_or(|at| !tiling::moved(now, at, true)) || (screen_gone && on_screen) || there
        }
        None => there || (on_screen && changed),
    }
}

/// Whether a window is where tiling put it: on its tile `at`, or as near as its smallest
/// size let it. That size is known by app, so a window that fits its tile may have a
/// bigger one on file from another window of the same app.
fn left_there(now: Rect, at: Rect, min: tiling::Min) -> bool {
    let side = |now: i32, at: i32, min: i32| if now > at + tiling::MOVED_PX { at.max(min) } else { at };
    !tiling::moved(now, Rect { w: side(now.w, at.w, min.0), h: side(now.h, at.h, min.1), ..at }, true)
}

/// Whether two rects are the same but for the pixel a share is rounded by.
fn same_rect(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() <= tiling::MOVED_PX)
}

impl Engine {
    /// Write the mark of every tiled window that changed, and clear those of windows that
    /// left. The trees of other desktops keep the marks they had in front.
    pub(super) fn tiled_marks(&mut self) {
        let mut marks: HashMap<isize, (u64, Option<Rect>)> = HashMap::new();
        for (i, t) in self.tiling.trees.iter().enumerate() {
            let tree = tilemark::tree_id(&t.screen, &t.desktop);
            let here = self.here(i);
            let cuts = tilemark::cuts(&t.tree.layout());
            let area = self.tile_area(&t.screen);
            let rects = area.map(|(work, _, gap)| t.tree.rects(work, gap)).unwrap_or_default();
            // A minimized window's tile is its own until it closes, so its screen can go meanwhile.
            let rests = |at: usize| t.resting.iter().find(|(_, zone, ..)| *zone == at).map(|(k, ..)| *k);
            let places: Vec<(isize, Place)> = match &t.strip {
                Some(strip) => {
                    let column = |(at, c): (usize, &Column)| {
                        (c.hwnd, Place::Column { at, width: c.width, first: at == strip.view })
                    };
                    strip.cols.iter().enumerate().map(column).collect()
                }
                None => {
                    let of = t.tree.tiles.len();
                    let tile = |(at, x): (usize, &tiling::Tile)| {
                        Some((x.hwnd.or_else(|| rests(at))?, tilemark::tile(&cuts, at, of)?))
                    };
                    t.tree.tiles.iter().enumerate().filter_map(tile).collect()
                }
            };
            for (key, place) in places {
                // A column out of view goes back to where it was before when Seam quits.
                let tile = || t.tree.zone_of(key).and_then(|z| rects.get(z).copied());
                let filling = || area.filter(|_| t.full == Some(key)).map(|(work, _, gap)| filled_rect(work, gap));
                // While the tree waits to be carried out, the windows are where they were.
                let at = match self.tiling.marks.get(&key) {
                    Some((_, was)) if !here || t.dirty => *was,
                    _ => filling().or_else(tile).or_else(|| self.home_of(t, key)),
                };
                let mark = |hold| (Mark { family: t.tree.family, tree, hold, place }.pack(), at);
                marks.insert(key, mark(Hold::Tile));
                for &m in self.stacks.of(key).map_or(&[][..], |s| &s.members).iter().filter(|m| **m != key) {
                    let waits = t.overflow.iter().any(|(k, _)| *k == m);
                    marks.insert(m, mark(if waits { Hold::Waiting } else { Hold::Stacked }));
                }
            }
            let minimized = t.resting.iter().filter(|_| t.strip.is_some()).map(|(k, ..)| *k);
            if here {
                // A minimized column has left the strip, and keeps the place it had.
                for k in minimized {
                    if let Some(old) = self.tiling.marks.get(&k) {
                        marks.entry(k).or_insert(*old);
                    }
                }
            } else {
                // Their stacks may have come apart while their records are put away.
                for k in t.all().into_iter().chain(minimized) {
                    if let Some(old) = self.tiling.marks.get(&k) {
                        marks.entry(k).or_insert(*old);
                    }
                }
            }
        }
        for (k, mark) in &marks {
            if self.tiling.marks.get(k) != Some(mark) {
                winutil::set_tile_mark(hwnd_of(*k), mark.0);
                winutil::set_tile_at(hwnd_of(*k), mark.1);
            }
        }
        for k in self.tiling.marks.keys().filter(|k| !marks.contains_key(*k)) {
            unmark(*k);
        }
        self.tiling.marks = marks;
    }

    /// A tree ends because its screen went or the desk changed: its windows keep their
    /// marks, and it comes back once the screen does.
    pub(super) fn tiled_put_away(&mut self, t: &Tiled) {
        let mut keys = t.all();
        keys.extend(t.resting.iter().map(|(k, ..)| *k));
        for k in t.all() {
            keys.extend(self.stacks.of(k).into_iter().flat_map(|s| s.members.iter().copied()));
        }
        for k in keys {
            if self.tiling.marks.remove(&k).is_some() {
                let before = t.before.get(&k).copied();
                self.tiling.away.insert(k, Away { before, screen: t.screen.clone(), screen_gone: false, left: None });
            }
        }
    }

    /// Whether the screens change in the update under way.
    pub(in crate::snap) fn tiling_screens_moving(&mut self, moving: bool) {
        self.tiling.screens_moved = moving;
    }

    /// Screens came, went or moved: look once Windows is done moving windows.
    pub(in crate::snap) fn tiled_await_settle(&mut self) {
        if self.tiling.away.is_empty() {
            return;
        }
        if self.tiling.return_timer != 0 {
            unsafe {
                let _ = KillTimer(None, self.tiling.return_timer);
            }
        }
        self.tiling.return_timer = unsafe { SetTimer(None, 0, SETTLED_MS, Some(on_settled)) };
    }

    /// The tree id of each tiled screen on the desktop in front.
    fn tree_ids(&self) -> Vec<(u16, String)> {
        let on = self.screens.iter().filter(|s| self.tiling_on(&s.id));
        on.map(|s| (tilemark::tree_id(&s.id, &self.tiling.desktop), s.id.clone())).collect()
    }

    /// Windows is done moving windows: those whose screen is back are asked for, and the
    /// others are remembered where they are now.
    fn tiled_settled(&mut self) {
        // With no desktop known nothing is tiled, and this runs again once one is.
        if !self.tiling.known {
            return;
        }
        self.tiling.away.retain(|k, _| winutil::tile_mark(hwnd_of(*k)) != 0);
        let ids = self.tree_ids();
        let back = |k: &isize| {
            let mark = Mark::unpack(winutil::tile_mark(hwnd_of(*k)));
            mark.is_some_and(|m| ids.iter().any(|(id, _)| *id == m.tree))
        };
        let returning = self.tiling.away.keys().any(back);
        for (k, a) in self.tiling.away.iter_mut().filter(|(k, a)| a.left.is_none() && !back(k)) {
            let h = hwnd_of(*k);
            a.left = if winutil::is_minimized(h) { winutil::normal_rect(h) } else { winutil::visible_rect(h) };
            a.screen_gone = !self.screens.iter().any(|s| s.id == a.screen);
        }
        if returning {
            crate::tiler::retile();
        }
    }

    /// The windows a worker found by their stamps, or that waited for a drag or a switch:
    /// the trees their marks describe come back, and the rest arrive one by one.
    pub(super) fn tiles_back(&mut self, list: Vec<Arrival>) {
        if self.active() && (crate::switcher::switching() || self.drag.is_some()) {
            let wait = if crate::switcher::switching() { &mut self.tiling.paused } else { &mut self.tiling.waiting };
            wait.extend(list);
            return;
        }
        let mut rest = list;
        rest.retain(|a| self.tree_of(a.hwnd).is_none());
        if self.active() && rest.iter().any(|a| a.mark != 0) {
            // They show, so their desktop is the one in front.
            if let Some(a) = rest.iter().find(|a| !a.desktop.is_empty()) {
                self.tiled_desktop(Some(a.desktop.clone()));
            } else if !crate::tiler::has_desktops() {
                self.tiled_desktop(Some(String::new()));
            }
            for (id, screen) in self.tree_ids() {
                let of_tree = |a: &Arrival| Mark::unpack(a.mark).is_some_and(|m| m.tree == id);
                let (ours, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(of_tree);
                rest = others;
                if ours.is_empty() {
                    continue;
                }
                rest.extend(self.tree_back(&screen, ours));
                // Whatever of it couldn't come now, such as a maximized window, is on its own. A
                // minimized one takes a share once it is restored.
                let late = |k: &isize| {
                    let h = hwnd_of(*k);
                    !winutil::is_minimized(h) && Mark::unpack(winutil::tile_mark(h)).is_some_and(|m| m.tree == id)
                };
                let late: Vec<isize> = self.tiling.away.keys().copied().filter(late).collect();
                self.tiled_forget(&late);
            }
        }
        // The trees of every screen that is here, on any desktop: one moved between desktops
        // while Seam was closed is tiled where it is now.
        let desktops = |id: &str| self.tiling.config.get(id).map(|c| c.desktops.clone()).unwrap_or_default();
        let trees = |s: &Screen| desktops(&s.id).into_iter().map(|d| tilemark::tree_id(&s.id, &d)).collect::<Vec<_>>();
        let here: Vec<u16> = self.screens.iter().flat_map(trees).collect();
        for a in rest {
            // One whose screen is still away waits for it, where Windows left it. After a
            // restart too, when only its mark says it is waiting.
            let waits = !a.asked && Mark::unpack(a.mark).is_some_and(|m| !here.contains(&m.tree));
            if waits && self.active() && self.tiling.known {
                self.tiling.away.entry(a.hwnd).or_insert(Away {
                    before: None,
                    screen: String::new(),
                    screen_gone: true,
                    left: Some(a.frame),
                });
                continue;
            }
            self.tile_arrived(a);
        }
    }

    /// The tree of `screen` again, from the marks of its windows. Returns the windows that
    /// arrive as new ones instead: those the tree has no place for, or all when the marks
    /// don't make a tree. One moved since stays where it is and is tiling's no more.
    fn tree_back(&mut self, screen: &str, found: Vec<Arrival>) -> Vec<Arrival> {
        let found: Vec<(Arrival, Mark)> =
            found.into_iter().filter_map(|a| Mark::unpack(a.mark).map(|m| (a, m))).collect();
        let family = self.tiling.config.get(screen).map(|c| c.family).unwrap_or_default();
        let Some((work, _, gap)) = self.tile_area(screen) else {
            return found.into_iter().map(|(a, _)| a).collect();
        };
        let held: Vec<&(Arrival, Mark)> = found.iter().filter(|(_, m)| m.hold == Hold::Tile).collect();
        let bounds = self.screens.iter().find(|s| s.id == screen).map(|s| s.bounds).unwrap_or(work);
        let on_screen = |r: Rect| bounds.contains(r.x + r.w / 2, r.y + r.h / 2);
        let places: Vec<Place> = held.iter().map(|(_, m)| m.place).collect();
        let tree = tilemark::rebuild(&places).filter(|_| family != Family::Scrolling);
        let rects = tree.as_ref().map(|(node, _)| zones::rects(node, work, gap)).unwrap_or_default();
        let whole = strip_of(held.iter().copied());
        let columns = whole.tree();
        let columns_at = columns.rects(work, gap);
        // Where the tile is now, or None for a column out of view.
        let tile_now = |a: &Arrival, m: &Mark| match m.place {
            Place::Tile { at, .. } => rects.get(at).copied(),
            Place::Column { .. } => columns.zone_of(a.hwnd).and_then(|z| columns_at.get(z).copied()),
        };
        // Where tiling put it, or as near as its smallest size let it.
        let there = |a: &Arrival| winutil::tile_at(hwnd_of(a.hwnd)).is_none_or(|at| left_there(a.frame, at, a.min));
        // No tile is where it was: the screen's size or its margins changed.
        let stayed = |a: &Arrival, m: &Mark| {
            winutil::tile_at(hwnd_of(a.hwnd)).zip(tile_now(a, m)).is_some_and(|(was, now)| same_rect(was, now))
        };
        let changed = !held.iter().any(|(a, m)| stayed(a, m));
        let moved: Vec<isize> = (found.iter().filter(|(a, _)| {
            let away = self.tiling.away.get(&a.hwnd).map(|x| (x.screen_gone, x.left));
            !comes_back(away, a.frame, on_screen(a.frame), there(a), changed)
        }))
        .map(|(a, _)| a.hwnd)
        .collect();
        let built = match tree {
            Some((node, zones)) if held.iter().all(|(_, m)| m.family == family) => {
                let tile = |i: &Option<usize>| {
                    let of = i.map(|i| &held[i].0).filter(|a| !moved.contains(&a.hwnd));
                    of.map_or(tiling::Tile { hwnd: None, min: (0, 0) }, |a| tiling::Tile {
                        hwnd: Some(a.hwnd),
                        min: a.min,
                    })
                };
                let whole = Tree { family, node: Some(node), tiles: zones.iter().map(tile).collect() };
                // The tiles of windows that are gone close, last first, so the numbers before them hold.
                let gone = |t: &Tree, z: usize| t.tiles.get(z).is_some_and(|x| x.hwnd.is_none());
                let close = |t: Tree, z: usize| if gone(&t, z) { t.remove_zone(z).unwrap_or(t) } else { t };
                Some(((0..zones.len()).rev().fold(whole, close), None))
            }
            _ if family == Family::Scrolling => {
                let strip = strip_of(held.iter().filter(|(a, _)| !moved.contains(&a.hwnd)).copied());
                (!strip.is_empty()).then(|| (strip.tree(), Some(strip)))
            }
            _ => None,
        };
        let tiles: Vec<(usize, isize)> = held.iter().map(|(a, m)| (m.place.at(), a.hwnd)).collect();
        if !moved.is_empty() {
            log::info!("tiling: {} windows were moved meanwhile, so they stay where they are", moved.len());
        }
        self.tiled_forget(&moved);
        let Some((tree, strip)) = built else {
            for (a, _) in &found {
                self.tiling.away.remove(&a.hwnd);
            }
            return found.into_iter().map(|(a, _)| a).filter(|a| !moved.contains(&a.hwnd)).collect();
        };
        let desktop = self.tiling.desktop.clone();
        let i = self.tree_index(screen, &desktop);
        // Windows that opened here before this one was back arrive again after it.
        let newer = self.tiling.trees[i].tree.tiles.clone();
        let columns = self.tiling.trees[i].strip.as_ref().map(Strip::whole).map(|w| w.tiles).unwrap_or_default();
        let stacked = self.tiling.trees[i].overflow.iter().map(|(k, min)| tiling::Tile { hwnd: Some(*k), min: *min });
        let stacked: Vec<tiling::Tile> = stacked.collect();
        let back: Vec<isize> = strip.as_ref().map_or_else(|| tree.windows().collect(), |s| s.windows().collect());
        let t = &mut self.tiling.trees[i];
        (t.tree, t.strip) = (tree, strip);
        t.overflow.clear();
        let mut rest = Vec::new();
        for (a, m) in found.into_iter().filter(|(a, _)| !moved.contains(&a.hwnd)) {
            // The window of the tile it was stacked in, when that one is back and shown.
            let onto =
                tiles.iter().find(|(at, k)| *at == m.place.at() && self.tiling.trees[i].tree.zone_of(*k).is_some());
            let onto = onto.map(|(_, k)| *k);
            if !back.contains(&a.hwnd) && onto.is_none() {
                self.tiling.away.remove(&a.hwnd);
                rest.push(a);
                continue;
            }
            self.back_in(i, &a);
            if let Some(onto) = onto.filter(|_| !back.contains(&a.hwnd)) {
                self.tiled_stack(i, a.hwnd, a.min, onto, m.hold == Hold::Waiting);
                // The stack shows what it showed.
                if let Some(top) = self.stacks.of(onto).and_then(|s| winutil::topmost_of(&s.members)) {
                    self.stacks.raise(top);
                }
            }
        }
        log::info!("tiling: an arrangement of {} tiles is back", back.len());
        self.tiled_apply(i);
        let mut seen: Vec<isize> = back;
        rest.extend(newer.into_iter().chain(columns).chain(stacked).filter_map(|t| again(t, &desktop)).filter(|a| {
            let new = !seen.contains(&a.hwnd);
            seen.push(a.hwnd);
            new
        }));
        rest
    }

    /// Whether a tiled window is where it was put, though its tile is smaller than it can get,
    /// so it sticks out: one that waits in a stack for room, most often.
    pub(in crate::snap) fn at_its_smallest(&self, key: isize) -> bool {
        let of = |t: &Tiled| {
            let tile = t.tree.tiles.iter().find(|x| x.hwnd == Some(key)).map(|x| x.min);
            tile.or_else(|| t.overflow.iter().find(|(k, _)| *k == key).map(|(_, min)| *min))
        };
        self.tiling
            .trees
            .iter()
            .find_map(of)
            .zip(self.snapped.get(&key))
            .is_some_and(|(min, s)| winutil::visible_rect(hwnd_of(key)).is_some_and(|now| left_there(now, s.at, min)))
    }

    /// These windows are tiling's no more.
    pub(super) fn tiled_forget(&mut self, keys: &[isize]) {
        for k in keys {
            self.tiling.away.remove(k);
            winutil::set_tile_stamp(hwnd_of(*k), 0);
            unmark(*k);
        }
    }

    /// Whether a mark is from the tree of `screen` on the desktop in front.
    pub(super) fn marked_for(&self, mark: u64, screen: &str) -> bool {
        Mark::unpack(mark).is_some_and(|m| m.tree == tilemark::tree_id(screen, &self.tiling.desktop))
    }

    /// Whether smart tiling is on for a screen, on any desktop.
    pub(in crate::snap) fn tiles_windows(&self, screen: &str) -> bool {
        self.tiling.config.get(screen).is_some_and(|c| !c.desktops.is_empty())
    }

    /// What tiling keeps of a window that is in tree `i` again.
    fn back_in(&mut self, i: usize, a: &Arrival) {
        let h = hwnd_of(a.hwnd);
        let order = if a.order > 0 { a.order } else { self.tiling.seq + 1 };
        self.tiling.seq = self.tiling.seq.max(order);
        winutil::set_tile_stamp(h, order);
        self.tiling.marks.insert(a.hwnd, (a.mark, None));
        let before = self.tiling.away.remove(&a.hwnd).and_then(|x| x.before).unwrap_or(a.frame);
        self.tiling.trees[i].before.entry(a.hwnd).or_insert(before);
    }
}

fn unmark(key: isize) {
    winutil::set_tile_mark(hwnd_of(key), 0);
    winutil::set_tile_at(hwnd_of(key), None);
}

/// The columns their marks describe, left to right.
fn strip_of<'a>(held: impl Iterator<Item = &'a (Arrival, Mark)>) -> Strip {
    let mut cols: Vec<(usize, Column, bool)> = held
        .filter_map(|(a, m)| match m.place {
            Place::Column { at, width, first } => Some((at, Column { hwnd: a.hwnd, min: a.min, width }, first)),
            Place::Tile { .. } => None,
        })
        .collect();
    cols.sort_by_key(|(at, ..)| *at);
    cols.truncate(seam::strip::MAX_COLUMNS);
    let view = cols.iter().position(|(.., first)| *first).unwrap_or(0);
    Strip { cols: cols.into_iter().map(|(_, c, _)| c).collect(), view, focus: None }
}

/// A window tiled already, as if it came now.
fn again(t: tiling::Tile, desktop: &str) -> Option<Arrival> {
    let hwnd = t.hwnd?;
    let h = hwnd_of(hwnd);
    let order = winutil::tile_stamp(h);
    let (frame, desktop) = (winutil::visible_rect(h)?, desktop.to_string());
    Some(Arrival { hwnd, frame, desktop, min: t.min, order, mark: 0, restored: false, asked: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: Rect = Rect { x: 0, y: 0, w: 800, h: 600 };
    const OTHER: Rect = Rect { x: 3000, y: 50, w: 800, h: 600 };

    #[test]
    fn after_a_restart_only_a_window_moved_off_its_tile_stays_out() {
        assert!(comes_back(None, TILE, true, true, false));
        assert!(!comes_back(None, TILE, true, false, false), "moved while Seam was closed");
        assert!(comes_back(None, TILE, true, false, true), "the screen changed, so no tile is where it was");
        assert!(!comes_back(None, OTHER, false, false, true), "moved to another screen");
    }

    #[test]
    fn a_window_on_its_tile_or_at_its_smallest_size_was_left_there() {
        let big = Rect { w: 1500, h: 900, ..TILE };
        assert!(left_there(TILE, TILE, (1, 1)));
        assert!(left_there(TILE, TILE, (1500, 900)), "another window of the app can't go this small");
        assert!(left_there(big, TILE, (1500, 900)), "this one couldn't go smaller");
        assert!(!left_there(big, TILE, (1, 1)), "made bigger by hand");
        assert!(!left_there(Rect { w: 1100, ..TILE }, TILE, (1500, 900)), "made bigger by hand, but not to that size");
        assert!(!left_there(Rect { x: 90, ..TILE }, TILE, (1500, 900)), "moved by hand");
    }

    #[test]
    fn a_window_from_a_screen_that_went_comes_back_from_where_windows_left_it() {
        assert!(comes_back(Some((true, Some(OTHER))), OTHER, false, false, false), "still where Windows put it");
        assert!(comes_back(Some((true, Some(OTHER))), TILE, true, false, false), "Windows moved it back");
        assert!(comes_back(Some((true, None)), OTHER, false, false, false), "the screen was back at once");
        let moved = Rect { x: 3400, ..OTHER };
        assert!(!comes_back(Some((true, Some(OTHER))), moved, false, false, false), "moved by hand since");
        assert!(!comes_back(Some((false, Some(OTHER))), TILE, true, false, false), "its screen never went");
    }
}
