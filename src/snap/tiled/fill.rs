//! Fill the screen with this window: one tiled window takes its whole screen, in front of
//! the others, which keep their tiles behind it. The second press puts it back in its own.

use super::*;

/// The focused tiled window fills its screen, or goes back to its tile. Returns whether it fills it now.
pub fn tiling_fill(hwnd: HWND) -> Result<bool, String> {
    with_engine(|e| e.tiled_fill(hwnd.0 as isize)).unwrap_or_else(|| Err("Seam is busy, try again".into()))
}

/// Where a window that fills the screen goes: one tile for all of it.
pub(super) fn filled_rect(work: Rect, gap: i32) -> Rect {
    zones::rects(&Node::Leaf(LeafTag::Leaf), work, gap)[0]
}

impl Engine {
    fn tiled_fill(&mut self, key: isize) -> Result<bool, String> {
        if !self.active() {
            return Err("Zones are off, or Seam is standing aside".into());
        }
        if crate::switcher::switching() || self.drag.is_some() {
            return Err("Seam is busy, try again".into());
        }
        // A stack fills the screen as one.
        let stack = self.stacks.of(key).map_or_else(|| vec![key], |s| s.members.clone());
        let holds = |t: &Tiled| stack.iter().copied().find(|k| t.tree.zone_of(*k).is_some());
        let found = (0..self.tiling.trees.len()).filter(|i| self.here(*i));
        let (i, tile) =
            found.filter_map(|i| Some((i, holds(&self.tiling.trees[i])?))).next().ok_or("That window isn't tiled")?;
        let t = &mut self.tiling.trees[i];
        let fills = t.full != Some(tile);
        if fills && t.all().len() == 1 {
            return Err("It fills the screen already".into());
        }
        t.full = fills.then_some(tile);
        log::info!("tiling: a window {}", if fills { "fills its screen" } else { "is back in its tile" });
        self.tiled_apply(i);
        Ok(fills)
    }

    /// The window that fills tree `i`'s screen, while it still has a tile there.
    pub(super) fn tiled_full(&mut self, i: usize) -> Option<isize> {
        let t = &mut self.tiling.trees[i];
        t.full.take_if(|k| t.tree.zone_of(*k).is_none());
        t.full
    }

    /// Whether a window fills this screen on the desktop in front, over its tiles.
    pub(in crate::snap) fn filled(&self, screen: &str) -> bool {
        self.tiling.trees.iter().enumerate().any(|(i, t)| t.screen == screen && t.full.is_some() && self.here(i))
    }
}
