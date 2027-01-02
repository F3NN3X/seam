//! Move and Swap from a tile: the window trades tiles with the nearest one that way, and its
//! stack comes along. The tree changes and `tiled_apply` moves the windows, as in `turn`, so
//! the one rule (`tiling::may_move`) runs first. The window worker can't do it: it finds a
//! window by where its frame is, and a terminal comes out smaller than its tile.

use super::turn::pinned;
use super::*;
use seam::direction::{self, Dir};

/// A tile another window holds: its tree, its zone, its rect and its window.
struct Slot {
    tree: usize,
    zone: usize,
    rect: Rect,
    key: isize,
}

/// Move, or Swap with `swap`, for a tiled window. None when it isn't tiled, or for a Move with
/// no tile that way, and window control takes the key. Swap never goes there from a tile: it
/// would put both windows in loose places.
pub fn tiling_trade(hwnd: HWND, dir: Dir, swap: bool, desk: &[direction::Screen]) -> Option<Result<(), String>> {
    with_engine(|e| {
        let key = hwnd.0 as isize;
        let i = e.tree_of(key).filter(|i| e.here(*i) && e.active())?;
        let traded =
            if e.tiling.trees[i].strip.is_some() { e.column_trade(key, dir) } else { e.tiled_trade(key, dir, desk) };
        traded.or_else(|| swap.then(|| Err("No tiled window in that direction".into())))
    })
    .unwrap_or_else(|| Some(Err("Seam is busy, try again".into())))
}

/// Whether a window is on a Scrolling strip, whose columns have keys of their own.
pub fn on_strip(hwnd: HWND) -> bool {
    let on = |e: &mut Engine| e.tree_of(hwnd.0 as isize).is_some_and(|i| e.tiling.trees[i].strip.is_some());
    with_engine(on).unwrap_or(false)
}

impl Engine {
    /// The tiles of the trees in front, Scrolling's aside, for the windows that may move.
    fn slots(&mut self) -> Vec<Slot> {
        let mut slots = Vec::new();
        for tree in 0..self.tiling.trees.len() {
            if !self.here(tree) || self.tiling.trees[tree].strip.is_some() {
                continue;
            }
            let before = self.tiling.trees[tree].tree.clone();
            let movable = self.tiled_check(tree);
            if self.tiling.trees[tree].tree != before {
                // A window closed or was moved by hand unseen: the others close up, trade or not.
                self.tiled_apply(tree);
            }
            let t = &self.tiling.trees[tree];
            let Some((work, _, gap)) = self.tile_area(&t.screen) else { continue };
            let held = t.tree.tiles.iter().zip(t.tree.rects(work, gap)).enumerate();
            slots.extend(held.filter_map(|(zone, (tile, rect))| {
                let key = tile.hwnd.filter(|k| movable.contains(k))?;
                Some(Slot { tree, zone, rect, key })
            }));
        }
        slots
    }

    /// On a strip, left and right trade columns, as Move column does. None at the strip's end.
    fn column_trade(&mut self, key: isize, dir: Dir) -> Option<Result<(), String>> {
        if !matches!(dir, Dir::Left | Dir::Right) {
            return None;
        }
        self.tiled_column(key, Some(dir == Dir::Left)).ok().map(Ok)
    }

    fn tiled_trade(&mut self, key: isize, dir: Dir, desk: &[direction::Screen]) -> Option<Result<(), String>> {
        if self.drag.is_some() || crate::switcher::switching() {
            return Some(Err("Seam is busy, try again".into()));
        }
        let mut slots = self.slots();
        let stack = self.stacks.of(key).map_or_else(|| vec![key], |s| s.members.clone());
        let own = slots.swap_remove(slots.iter().position(|s| stack.contains(&s.key))?);
        let rects: Vec<Rect> = slots.iter().map(|s| s.rect).collect();
        let to = slots.swap_remove(direction::pick(desk, &rects, own.rect, dir)?);
        if to.tree != own.tree {
            // Only the screen next to this one, and a stack stays on its screen.
            let next = direction::next_screen(desk, own.rect, dir)?;
            if direction::screen_at(desk, to.rect) != Some(next) {
                return None;
            }
            if self.stacks.of(own.key).is_some() || self.stacks.of(to.key).is_some() {
                return Some(Err("A stack can't trade places with a window on another screen".into()));
            }
        }
        if pinned(own.key, &self.exclude) || pinned(to.key, &self.exclude) {
            return Some(Err("That window can't be moved".into()));
        }
        let (mine, theirs) = (self.tile_for(&own, to.tree)?, self.tile_for(&to, own.tree)?);
        let (was_own, was_to) = (self.tiling.trees[own.tree].tree.clone(), self.tiling.trees[to.tree].tree.clone());
        let held = self.tiled_holds(own.tree) && self.tiled_holds(to.tree);
        self.tiling.trees[own.tree].tree.tiles[own.zone] = theirs;
        self.tiling.trees[to.tree].tree.tiles[to.zone] = mine;
        if held && !(self.tiled_holds(own.tree) && self.tiled_holds(to.tree)) {
            self.tiling.trees[to.tree].tree = was_to;
            self.tiling.trees[own.tree].tree = was_own;
            return Some(Err("There isn't room for those windows to trade places".into()));
        }
        if to.tree != own.tree {
            for (slot, other) in [(&own, to.tree), (&to, own.tree)] {
                if let Some(before) = self.tiling.trees[slot.tree].before.remove(&slot.key) {
                    self.tiling.trees[other].before.insert(slot.key, before);
                }
            }
            self.tiled_apply(to.tree);
        }
        self.tiled_apply(own.tree);
        Some(Ok(()))
    }

    /// Whether tree `i` has room for every window at its smallest size.
    fn tiled_holds(&self, i: usize) -> bool {
        let t = &self.tiling.trees[i];
        self.tile_area(&t.screen).is_some_and(|(work, _, gap)| t.tree.fitted(work, gap).is_some())
    }

    /// A slot's tile as tree `tree` has it: its smallest size is in the pixels of its screen.
    fn tile_for(&self, slot: &Slot, tree: usize) -> Option<tiling::Tile> {
        let tile = self.tiling.trees[slot.tree].tree.tiles[slot.zone];
        let (_, from, _) = self.tile_area(&self.tiling.trees[slot.tree].screen)?;
        let (_, to, _) = self.tile_area(&self.tiling.trees[tree].screen)?;
        let scaled = |v: i32| (i64::from(v) * i64::from(to) / i64::from(from.max(1))) as i32;
        Some(tiling::Tile { min: (scaled(tile.min.0), scaled(tile.min.1)), ..tile })
    }
}
