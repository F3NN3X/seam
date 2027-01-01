//! Rotate windows and Reset sizes on a tiled screen. They change the tree and let
//! `tiled_apply` move the windows, so the one rule (`tiling::may_move`) runs first
//! through `tiled_check`: a window someone else placed floats, and only the windows
//! that may move rotate. A tiled screen's zones are its tiles, in memory, so these
//! can't go through the window worker, which reads the saved layout.

use super::*;
use crate::wincontrol::tile::Back;
use seam::turn::{self, Held};

/// What a turn on a tiled screen did, for the notice and Undo.
pub struct Turned {
    /// Windows that moved, counting each tile once.
    pub moved: usize,
    /// Tiled windows that stayed, because Seam may not move them now.
    pub left: usize,
    /// Each window that moved, and the ones stacked with it, for Undo.
    pub back: Vec<Back>,
    /// The splits before and after, when it changed them, for Undo to put back.
    pub tree: Option<(Node, Node)>,
}

/// A window Seam's zone path leaves where it is, which the one rule doesn't know of: pinned
/// or sticky, on top, or an administrator's.
pub(super) fn pinned(key: isize, exclude: &[String]) -> bool {
    let h = hwnd_of(key);
    winutil::pin_bits(h) != 0 || crate::wincontrol::tile::topmost(h) || crate::wincontrol::movable(h, exclude).is_err()
}

impl Engine {
    /// The tree of a tiled screen on the desktop in front, or why there is none.
    fn turn_tree(&mut self, screen: &str) -> Result<usize, String> {
        if !self.active() {
            return Err("Zones are off, or Seam is standing aside".into());
        }
        if !self.tiling_on(screen) {
            return Err("Smart tiling is off on this screen".into());
        }
        let desktop = self.tiling.desktop.clone();
        let i = self.tree_index(screen, &desktop);
        if self.tiling.trees[i].strip.is_some() {
            return Err("Scrolling has its own keys: Move column and Column width".into());
        }
        Ok(i)
    }

    /// For Undo: where `key` was, and the windows stacked with it, which go back whole.
    fn turn_back(&self, key: isize, screen: &str, from: usize, rect: Rect, set: Rect, dpi: u32) -> Vec<Back> {
        let members = self.stacks.of(key).map_or_else(|| vec![key], |s| s.members.clone());
        let place =
            |hwnd| Placement { hwnd, target: rect, zone: Some((screen.to_string(), from, from)), dpi, maximize: false };
        members.into_iter().map(|m| Back { place: place(m), set, maximized: false, pulled: None }).collect()
    }

    /// Rotate windows: the windows that may move take the next tile in zone order, or the
    /// previous one. A tile nobody holds, or a window may not move from, is stepped over.
    pub(in crate::snap) fn tiled_rotate(&mut self, screen: &str, forward: bool) -> Result<Turned, String> {
        let i = self.turn_tree(screen)?;
        let (work, dpi, gap) = self.tile_area(screen).ok_or("That screen isn't there any more")?;
        let movable = self.tiled_check(i);
        let tree = &self.tiling.trees[i].tree;
        let rects = tree.rects(work, gap);
        let held: Vec<Held> = (tree.tiles.iter().enumerate())
            .filter_map(|(zone, t)| {
                Some(Held { hwnd: t.hwnd?, zone, stuck: !movable.contains(&t.hwnd?) || pinned(t.hwnd?, &self.exclude) })
            })
            .collect();
        let empty: Vec<usize> = (0..tree.tiles.len()).filter(|z| tree.tiles[*z].hwnd.is_none()).collect();
        let moves = turn::rotate(tree.tiles.len(), &held, &empty, forward);
        if moves.is_empty() {
            return Err("Nothing to rotate here".into());
        }
        let was = tree.layout();
        let mut turned = tree.clone();
        for (key, to) in &moves {
            let Some(from) = tree.zone_of(*key) else { continue };
            turned.tiles[*to] = tree.tiles[from];
        }
        // A window in a tile too small for it gets room there, so its size isn't the tile's.
        let turned = turned.fitted(work, gap).unwrap_or(turned);
        let after = turned.rects(work, gap);
        let mut back = Vec::new();
        for (key, to) in &moves {
            let Some(from) = tree.zone_of(*key) else { continue };
            back.extend(self.turn_back(*key, screen, from, rects[from], after[*to], dpi));
        }
        let now = turned.layout();
        self.tiling.trees[i].tree = turned;
        let left = held.len() - moves.len();
        log::info!("tiling: rotated {} tiled windows, {left} stayed", moves.len());
        self.tiled_apply(i);
        let tree = (was != now).then_some((was, now));
        Ok(Turned { moved: moves.len(), left, back, tree })
    }

    /// Reset sizes: the tree's splits are even again, and the windows that may move follow.
    pub(in crate::snap) fn tiled_reset(&mut self, screen: &str) -> Result<Turned, String> {
        let i = self.turn_tree(screen)?;
        let (work, dpi, gap) = self.tile_area(screen).ok_or("That screen isn't there any more")?;
        let movable = self.tiled_check(i);
        let tree = &self.tiling.trees[i].tree;
        let even = tree.evened();
        let even = even.fitted(work, gap).unwrap_or(even);
        if even == *tree {
            return Err("The splits are even already".into());
        }
        let (before, after) = (tree.rects(work, gap), even.rects(work, gap));
        let held = tree.tiles.iter().enumerate().filter_map(|(z, t)| Some((z, t.hwnd?)));
        let (moving, left): (Vec<_>, Vec<_>) = held.partition(|(_, k)| movable.contains(k));
        let mut back = Vec::new();
        for (zone, key) in &moving {
            back.extend(self.turn_back(*key, screen, *zone, before[*zone], after[*zone], dpi));
        }
        let was = tree.layout();
        self.tiling.trees[i].tree = even;
        log::info!("tiling: evened out the splits, {} tiled windows followed", moving.len());
        self.tiled_apply(i);
        let now = self.tiling.trees[i].tree.layout();
        Ok(Turned { moved: moving.len(), left: left.len(), back, tree: Some((was, now)) })
    }

    /// Undo of a reset: the tree's splits are as they were, unless a handle moved them
    /// from `after`, the evened ones, or a window opened or closed, since. Whether they are.
    pub(in crate::snap) fn tiled_restore(&mut self, screen: &str, before: Node, after: Node) -> bool {
        let desktop = self.tiling.desktop.clone();
        let Some(i) = self.tiling.trees.iter().position(|t| t.screen == screen && t.desktop == desktop) else {
            return false;
        };
        if self.tiling.trees[i].strip.is_some() {
            return false;
        }
        let tree = &mut self.tiling.trees[i].tree;
        if !untouched(tree.node.as_ref(), &after) || zones::leaf_count(&before) != tree.tiles.len() {
            return false;
        }
        tree.node = Some(before);
        self.tiled_sync();
        true
    }
}

/// Whether a tree's splits are still the ones a reset gave it.
fn untouched(now: Option<&Node>, after: &Node) -> bool {
    now == Some(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_gives_the_splits_back_only_while_they_are_the_reset_ones() {
        let halves = zones::template_tree(Template::Rows).unwrap();
        let dragged = zones::set_ratio(&halves, &[], 0.7);
        assert!(untouched(Some(&halves), &halves));
        assert!(!untouched(Some(&dragged), &halves));
        assert!(!untouched(None, &halves));
    }
}
