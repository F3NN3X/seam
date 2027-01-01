//! What I do by hand on a tiled screen, and the desktop in front: drags re-slot or
//! float windows, the Float key, Free all, and switching virtual desktops.

use super::*;

/// A screen and the virtual desktop whose tree was freed.
pub type Freed = (String, String);

/// What Free all took apart, for its Undo: the tree, and where it left each window.
pub struct FreeUndo {
    screen: String,
    desktop: String,
    tree: Tree,
    strip: Option<Strip>,
    before: HashMap<isize, Rect>,
    /// The place each window went back to, or where it stayed.
    left: HashMap<isize, Rect>,
}

impl FreeUndo {
    pub fn screen(&self) -> &str {
        &self.screen
    }

    pub fn desktop(&self) -> &str {
        &self.desktop
    }
}

impl Engine {
    /// The worker said which desktop is in front, or `None` when it can't tell, as on a
    /// desktop with no windows. The snapping keeps only the records of the windows on
    /// the one in front, and its trees close the gaps left while it was away.
    pub(in crate::snap) fn tiled_desktop(&mut self, now: Option<String>) {
        let Some(now) = now else {
            // Nothing is tiled, and nothing taken for gone, until it is known again.
            if self.tiling.known {
                self.tiling.known = false;
                self.tiled_sync();
            }
            return;
        };
        let (first, was_known) = (!self.tiling.seen, self.tiling.known);
        (self.tiling.seen, self.tiling.known) = (true, true);
        if now == self.tiling.desktop && !first {
            if !was_known {
                self.tiled_sync();
                self.tiled_await_settle();
            }
            return;
        }
        let before = std::mem::replace(&mut self.tiling.desktop, now.clone());
        // An Undo's splits were for the desktop that was in front.
        self.tiling.unsplit = None;
        for i in 0..self.tiling.trees.len() {
            let t = &self.tiling.trees[i];
            if t.desktop == before && !first {
                let windows = t.all();
                let parked: Vec<(isize, Snapped)> =
                    windows.into_iter().filter_map(|k| Some((k, self.snapped.remove(&k)?))).collect();
                self.tiling.trees[i].parked = parked;
            } else if t.desktop == now {
                for (k, s) in std::mem::take(&mut self.tiling.trees[i].parked) {
                    self.snapped.insert(k, s);
                }
            }
        }
        if !first {
            self.tiled_look_stale(&now);
        }
        if self.drag.is_some() {
            self.cancel_drag();
        }
        // A desktop seen for the first time this run may hold windows a tray that ran before tiled.
        let seen = self.tiling.trees.iter().any(|t| t.desktop == now);
        if !first && !seen && self.tiling.config.values().any(|c| c.on(&now)) {
            crate::tiler::retile();
        }
        let screens: Vec<String> = self.screens.iter().map(|s| s.id.clone()).filter(|s| self.tiling_on(s)).collect();
        for screen in &screens {
            self.tiled_adopt_none(screen);
        }
        self.tiled_sync();
        for i in 0..self.tiling.trees.len() {
            if self.tiling.trees[i].desktop == now && self.tiling.trees[i].dirty {
                self.tiled_check(i);
                self.tiled_apply(i);
            }
        }
        // A parked window gone to on this desktop, by Alt+Tab or the taskbar, scrolls into view now.
        self.scroll_focus_waited();
        // Windows here may belong to a screen that is back.
        self.tiled_await_settle();
    }

    /// The desktop in front changed, as it does when one is deleted and Windows moves its
    /// windows to a neighbour: the worker looks whether each other desktop's trees still
    /// have a window there (`tiling::stale`). The public API can't list desktops.
    fn tiled_look_stale(&self, now: &str) {
        let mut others: Vec<(String, Vec<isize>)> = Vec::new();
        for t in self.tiling.trees.iter().filter(|t| t.desktop != now && !t.desktop.is_empty()) {
            let windows = t.all().into_iter().chain(t.resting.iter().map(|(k, ..)| *k));
            match others.iter_mut().find(|(d, _)| *d == t.desktop) {
                Some((_, list)) => list.extend(windows),
                None => others.push((t.desktop.clone(), windows.collect())),
            }
        }
        crate::tiler::check_stale(others);
    }

    /// After a drag, and once moves are over: who holds each zone of a tiled screen is
    /// what the snapping recorded, so a swap, a split, a stack by S or a drop from
    /// elsewhere re-slots windows by the drag's rules. A tiled window dragged out of the
    /// screen's zones (`dragged`) floats, and its neighbours fill the gap, as the Float
    /// key does (D562). Windows that closed or went to another desktop leave first.
    pub(in crate::snap) fn tiled_resync(&mut self, dragged: Option<isize>) {
        if self.tiling.trees.is_empty() && !self.tiling.config.values().any(|c| c.on(&self.tiling.desktop)) {
            return;
        }
        if self.pending.is_empty() {
            self.tiled_follow(dragged);
        }
    }

    /// `tiled_resync` without waiting for the moves under way, which are recorded as they start.
    fn tiled_follow(&mut self, dragged: Option<isize>) {
        if self.drag.is_some() || !self.queued.is_empty() || !self.tiling.known {
            return;
        }
        let screens: Vec<(String, Node)> = self
            .screens
            .iter()
            .filter(|s| self.tiling_on(&s.id))
            .filter_map(|s| Some((s.id.clone(), s.layout.as_ref()?.tree.clone())))
            .collect();
        // An Undo's splits not taken in time are an old split's, and no later drag's.
        self.tiling.unsplit.take_if(|(.., at)| at.elapsed() >= UNSPLIT_FOR);
        let mut changed = false;
        for (screen, node) in screens {
            let desktop = self.tiling.desktop.clone();
            let i = self.tree_index(&screen, &desktop);
            // A window gone unseen leaves, and the others close up: this runs again once they have moved.
            if self.tiling.trees[i].tree.windows().any(gone) {
                self.tiled_check(i);
                self.tiled_apply(i);
                continue;
            }
            // Undo of a split: the splits before it, which the windows it put back are numbered by.
            let ours = |(s, _, at): &mut (String, Node, Instant)| *s == screen && at.elapsed() < UNSPLIT_FOR;
            let node = self.tiling.unsplit.take_if(ours).map_or(node, |(_, before, _)| before);
            let n = zones::leaf_count(&node);
            let old = self.tiling.trees[i].tree.clone();
            let mut held: Vec<(usize, isize, bool)> = Vec::new();
            for (k, s) in &self.snapped {
                let h = hwnd_of(*k);
                let live = unsafe { IsWindow(Some(h)) }.as_bool() && !winutil::is_cloaked(h);
                if s.screen == screen && s.from == s.to && s.from < n && live {
                    held.push((s.from, *k, self.stacks.of(*k).is_none_or(|st| st.top() == *k)));
                }
            }
            // A tiled window minimized keeps its tile until the worker says so.
            let resting = |h: isize| winutil::is_minimized(hwnd_of(h));
            let kept: Vec<Option<isize>> =
                old.tiles.iter().map(|t| t.hwnd.filter(|h| n == old.tiles.len() && resting(*h))).collect();
            let olds: Vec<Option<isize>> = old.tiles.iter().map(|t| t.hwnd).collect();
            let holders = tiling::holders(n, &olds, &kept, &held);
            let min_of = |k: isize| {
                let tile = old.tiles.iter().find(|t| t.hwnd == Some(k)).map(|t| t.min);
                tile.unwrap_or_else(|| self.min_of(i, k))
            };
            let tiles: Vec<tiling::Tile> =
                holders.iter().map(|h| tiling::Tile { hwnd: *h, min: h.map_or((0, 0), min_of) }).collect();
            let stacked: HashSet<isize> =
                holders.iter().flatten().filter_map(|h| self.stacks.of(*h)).flat_map(|s| s.members.clone()).collect();
            let family = old.family;
            let mut tree = if tiles.iter().all(|t| t.hwnd.is_none()) && old.windows().next().is_some() {
                Tree::new(family)
            } else {
                Tree { family, node: Some(node), tiles }
            };
            let mut close = false;
            let out: Vec<isize> =
                old.windows().filter(|k| tree.zone_of(*k).is_none() && !stacked.contains(k)).collect();
            for &k in &out {
                winutil::set_tile_stamp(hwnd_of(k), 0);
                self.tiling.trees[i].before.remove(&k);
                if Some(k) != dragged {
                    continue;
                }
                log::info!("tiling: a tiled window was dragged out of its tile, so it floats and the others close up");
                winutil::set_floated(hwnd_of(k), true);
                // Its tile held only as the drop target while the drag ran.
                let zone = old.zone_of(k).filter(|z| n == old.tiles.len() && tree.tiles[*z].hwnd.is_none());
                if let Some(less) = zone.and_then(|z| tree.remove_zone(z)) {
                    tree = less;
                    self.tiling.trees[i].closed_zone(zone.unwrap_or(usize::MAX));
                    close = true;
                }
            }
            self.capped_drop(i, &mut tree, &out);
            // Dropped on another tile, its own closes.
            let mut dropped = None;
            if self.tiling.trees[i].strip.is_none()
                && let Some((work, ..)) = self.tile_area(&screen)
            {
                let left = tiling::left_empty(&old, &tree, work, |k| stacked.contains(&k));
                let t = &mut self.tiling.trees[i];
                if !left.is_empty() {
                    let moved = left.iter().map(|(_, k)| *k).collect();
                    dropped = Some((moved, t.overflow.clone(), t.resting.clone()));
                    close = true;
                }
                for (zone, _) in left {
                    if let Some(less) = tree.remove_zone(zone) {
                        tree = less;
                        t.closed_zone(zone);
                    }
                }
            }
            if tree == old {
                // The window that filled the screen was dropped on its own tile.
                let rects = self.tile_area(&screen).map(|(work, _, gap)| old.rects(work, gap)).unwrap_or_default();
                let dropped = |k: &mut isize| {
                    let tile = old.zone_of(*k).and_then(|z| rects.get(z));
                    tile.is_some() && self.snapped.get(k).map(|s| &s.at) == tile
                };
                if self.tiling.trees[i].full.take_if(dropped).is_some() {
                    self.tiled_apply(i);
                }
                continue;
            }
            changed = true;
            for k in tree.windows().filter(|k| old.zone_of(*k).is_none()) {
                let h = hwnd_of(k);
                winutil::set_floated(h, false);
                self.tiling.seq += 1;
                winutil::set_tile_stamp(h, self.tiling.seq);
                if let Some(r) = winutil::visible_rect(h) {
                    self.tiling.trees[i].before.entry(k).or_insert(r);
                }
            }
            let t = &mut self.tiling.trees[i];
            t.overflow.retain(|(k, _)| stacked.contains(k));
            t.tree = tree;
            // A window that filled the screen goes back to its tile.
            let filled = t.full.take().is_some();
            // Scrolling: the view's columns follow the drag, and the strip settles around them.
            // A swap can put a big window in a small tile, which the others then make room for.
            if close || filled || t.strip.is_some() || self.tiled_tight(i) {
                self.tiled_unstack(i);
                self.tiled_apply(i);
            }
            if let Some((moved, overflow, resting)) = dropped {
                let (after, at) = (self.tiling.trees[i].tree.clone(), Instant::now());
                self.tiling.dropped = Some(Dropped { screen, before: old, overflow, resting, after, moved, at });
            }
        }
        if changed {
            self.tiled_sync();
        }
    }

    /// Scrolling: a drop never takes a strip past `MAX_COLUMNS`. A window new to it past
    /// that leaves the view's tile empty, which the strip drops, and floats where it was
    /// dropped, and the tray says so. `out` are the windows leaving the strip.
    fn capped_drop(&mut self, i: usize, tree: &mut Tree, out: &[isize]) {
        let Some(strip) = &self.tiling.trees[i].strip else { return };
        let room = seam::strip::MAX_COLUMNS.saturating_sub(strip.windows().filter(|k| !out.contains(k)).count());
        let over: Vec<isize> = tree.windows().filter(|k| !strip.has(*k)).skip(room).collect();
        for k in over {
            if let Some(z) = tree.zone_of(k) {
                tree.tiles[z].hwnd = None;
            }
            log::info!(
                "scrolling: the strip holds {} columns already, so a dropped window floats",
                seam::strip::MAX_COLUMNS
            );
            winutil::set_floated(hwnd_of(k), true);
            self.unsnap(hwnd_of(k), true);
            self.tiling.capped = true;
            unsafe {
                let _ = PostMessageW(Some(hwnd_of(self.owner)), crate::tiler::WM_APP_TILING, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// The trees of a deleted virtual desktop end, its windows staying where Windows moved
    /// them. Its id stays in the settings: a deleted desktop's id never comes back, so it
    /// is harmless there, and a misfire never turns tiling off on a desktop that is there
    /// (D644). Never the desktop in front.
    pub(in crate::snap) fn tiled_end_desktop(&mut self, desktop: &str) {
        if self.tiling.known && desktop == self.tiling.desktop {
            return;
        }
        let (ended, kept): (Vec<Tiled>, Vec<Tiled>) =
            std::mem::take(&mut self.tiling.trees).into_iter().partition(|t| t.desktop == desktop);
        self.tiling.trees = kept;
        if ended.is_empty() {
            return;
        }
        log::info!("tiling: a virtual desktop was deleted, so its {} tiled screens end", ended.len());
        for t in ended {
            self.tiled_release(t);
        }
        self.tiled_sync();
    }

    /// Undo of a split on a tiled screen: its tree takes the splits it had before
    /// (`before`) while it still has the split's (`after`), by the next `tiled_resync`,
    /// once Undo's windows have landed. False when the screen isn't tiled, scrolls, or its
    /// splits changed since.
    pub(in crate::snap) fn tiled_unsplit(&mut self, screen: &str, before: Node, after: &Node) -> bool {
        let here = |t: &&Tiled| t.screen == screen && t.desktop == self.tiling.desktop;
        let Some(t) = self.tiling.trees.iter().find(here).filter(|_| self.tiling_on(screen)) else { return false };
        if t.strip.is_some() || t.tree.layout() != *after {
            return false;
        }
        self.tiling.unsplit = Some((screen.to_string(), before, Instant::now()));
        true
    }

    pub(in crate::snap) fn tiled_undrop(&mut self, screen: &str, noticed: Instant) -> Option<bool> {
        // A later notice, of a rotation or a layout, has its own Undo.
        let near = |at: Instant| at.max(noticed).duration_since(at.min(noticed)) < DROP_NOTICE;
        let d = self.tiling.dropped.take_if(|d| d.screen == screen && near(d.at))?;
        let here = |t: &Tiled| t.screen == screen && t.desktop == self.tiling.desktop;
        let i = self.tiling.trees.iter().position(here).filter(|_| self.tiling_on(screen));
        let Some(i) = i.filter(|i| self.tiling.trees[*i].tree == d.after) else { return Some(false) };
        for k in d.moved {
            self.stack_leave(k);
        }
        let t = &mut self.tiling.trees[i];
        // Those that waited in a stack and took a tile since wait again.
        let tiled = |k: isize| d.before.zone_of(k).is_none() && t.tree.zone_of(k).is_some();
        let waited: Vec<_> = d.overflow.into_iter().filter(|(k, _)| tiled(*k)).collect();
        t.tree = d.before;
        for r in &mut t.resting {
            if let Some((_, zone, ..)) = d.resting.iter().find(|(k, ..)| *k == r.0) {
                r.1 = *zone;
            }
        }
        self.tiled_apply(i);
        for (k, min) in waited {
            let t = &self.tiling.trees[i];
            let onto = self.tile_area(screen).and_then(|(work, ..)| t.tree.largest_window(work));
            if let Some(onto) = onto {
                self.tiled_stack(i, k, min, onto, true);
            }
        }
        Some(true)
    }

    pub(in crate::snap) fn tiled_dragged(&mut self, screen: &str, tree: &Node) -> bool {
        if !self.tiling_on(screen) {
            return false;
        }
        if let Some(s) = self.screens.iter_mut().find(|s| s.id == screen) {
            s.layout = Some(ZoneLayout { template: Template::Custom, custom: None, from: None, tree: tree.clone() });
        }
        let desktop = self.tiling.desktop.clone();
        let i = self.tree_index(screen, &desktop);
        self.tiling.trees[i].full = None;
        if self.tiling.trees[i].strip.is_some() {
            // A column takes the width nearest the one the handle gave it.
            self.scroll_dragged(i, tree);
            return true;
        }
        if zones::leaf_count(tree) == self.tiling.trees[i].tree.tiles.len() {
            self.tiling.trees[i].tree.node = Some(tree.clone());
            self.tiled_resync(None);
        } else {
            // A drop split a tile, and its windows are numbered by the new ones already: the tree
            // can't wait for them to land, or the old tiles would be back before then.
            self.tiled_follow(None);
        }
        self.tiled_sync();
        true
    }

    /// The drag ended: the tiled screens follow it, then the arrivals that waited for it.
    pub(in crate::snap) fn tiled_after_drag(&mut self, dragged: isize) {
        self.tiled_resync(Some(dragged));
        let waited = std::mem::take(&mut self.tiling.waiting);
        self.tiles_back(waited);
        self.scroll_focus_waited();
    }

    pub(in crate::snap) fn tiling_free(&mut self, screen: &str) -> (usize, Option<FreeUndo>) {
        let desktop = self.tiling.desktop.clone();
        let (n, _, undo) = self.free_screen(screen, &desktop, None);
        (n, undo)
    }

    /// Whether Undo of Free all can still tile its windows, before tiling is turned on for
    /// it: its desktop is in front, the screen's family is the freed tree's, and nothing
    /// is tiled on the screen since.
    pub(in crate::snap) fn free_undoable(&self, undo: &FreeUndo) -> bool {
        let family = self.tiling.config.get(&undo.screen).map(|c| c.family).unwrap_or_default();
        let tiled = |t: &Tiled| t.screen == undo.screen && t.desktop == undo.desktop && !t.all().is_empty();
        let front = self.tiling.known && undo.desktop == self.tiling.desktop;
        front && family == undo.tree.family && !self.tiling.trees.iter().any(tiled)
    }

    /// Undo of Free all, with tiling on again for its screen and desktop: the tree it freed
    /// takes back the windows still where Free all left them, by `tiling::plan_apply`, and
    /// they move into their tiles. A window moved by hand since, minimized, maximized,
    /// floated, tiled elsewhere or closed stays as it is. Returns how many were tiled again.
    pub(in crate::snap) fn tiling_unfree(&mut self, undo: FreeUndo) -> usize {
        if !self.tiling_on(&undo.screen) || !self.free_undoable(&undo) {
            return 0;
        }
        let looked = undo.strip.as_ref().map_or_else(|| undo.tree.clone(), Strip::whole);
        let seen = |k: isize| {
            let h = hwnd_of(k);
            let (now, resizable) = (winutil::visible_rect(h), winutil::is_resizable(h));
            let away = winutil::is_minimized(h) || winutil::is_maximized(h);
            let (floated, tiled) = (winutil::is_floated(h), self.tree_of(k).is_some());
            let untouched = tiling::untouched(undo.left.get(&k).copied(), now, resizable, away, floated, tiled);
            Seen { floated: !untouched, gone: gone(k), ..Seen::default() }
        };
        let plan = tiling::plan_apply(&looked, seen, |_| None);
        let i = self.tree_index(&undo.screen, &undo.desktop);
        let t = &mut self.tiling.trees[i];
        match &undo.strip {
            Some(strip) => {
                let strip = strip.keep(&plan.tree.tiles, &plan.heirs);
                t.tree = strip.tree();
                t.strip = Some(strip);
            }
            None => t.tree = plan.tree,
        }
        let back = t.all();
        for &k in &back {
            if let Some(r) = undo.before.get(&k) {
                t.before.insert(k, *r);
            }
            self.tiling.seq += 1;
            winutil::set_tile_stamp(hwnd_of(k), self.tiling.seq);
            winutil::set_floated(hwnd_of(k), false);
        }
        log::info!("tiling: Free all undone, {} windows tiled again", back.len());
        self.tiled_apply(i);
        back.len()
    }

    /// Seam quits and was asked to put windows back: every tiled screen on every desktop is
    /// freed, and its moves are posted at once, since no timer will run them. Returns where
    /// the windows are going, and the (screen, desktop) pairs freed.
    pub(in crate::snap) fn tiling_free_for_quit(&mut self, until: Instant) -> (Vec<(isize, Rect)>, Vec<Freed>) {
        let freed: Vec<Freed> = self.tiling.trees.iter().map(|t| (t.screen.clone(), t.desktop.clone())).collect();
        let landing = freed.iter().flat_map(|(s, d)| self.free_screen(s, d, Some(until)).1).collect();
        self.finish_placing();
        // Nothing of a screen that is away is tiled by the next start either.
        let away: Vec<isize> = self.tiling.away.keys().copied().collect();
        self.tiled_forget(&away);
        (landing, freed)
    }

    /// Free one screen. When Seam quits (`until`) the moves are posted here rather than queued.
    /// Returns how many windows, where they are landing when Seam quits, and what Undo needs.
    fn free_screen(
        &mut self,
        screen: &str,
        desktop: &str,
        until: Option<Instant>,
    ) -> (usize, Vec<(isize, Rect)>, Option<FreeUndo>) {
        let now = until.is_some();
        let front = desktop == self.tiling.desktop;
        let Some(i) = self.tiling.trees.iter().position(|t| t.screen == screen && t.desktop == desktop) else {
            return (0, Vec::new(), None);
        };
        let t = self.tiling.trees.remove(i);
        let dpi = self.tile_area(screen).map_or(96, |(_, dpi, _)| dpi);
        let windows = t.all();
        let parked = |k: &isize| t.offscreen.contains_key(k);
        // Parked windows that aren't columns now (minimized ones) come back here, given their
        // place to restore to; the columns come back with the others below.
        let columns: Vec<isize> =
            windows.iter().copied().filter(|k| parked(k) && !winutil::is_minimized(hwnd_of(*k))).collect();
        let shown = self.screens_now();
        self.unpark(&t, until, &columns, &shown);
        let screens: Vec<Rect> = self.screens.iter().map(|s| s.bounds).collect();
        let mut moves = Vec::new();
        for k in &windows {
            let h = hwnd_of(*k);
            winutil::set_tile_stamp(h, 0);
            if self.stacks.of(*k).is_some() {
                self.stack_leave(*k);
            }
            // Gone to another desktop, it isn't moved from here. On a desktop not in front every
            // window is cloaked, so only a closed window counts as gone.
            let away = if front { gone(*k) } else { !unsafe { IsWindow(Some(h)) }.as_bool() }
                || winutil::is_minimized(h)
                || winutil::is_maximized(h);
            // A parked window always comes back, to where it was before or onto its screen. A
            // place before off every screen (a window a crash left parked) is never gone back to.
            let back = if columns.contains(k) {
                winutil::set_park_stamp(h, None);
                self.home_of(&t, *k)
            } else if parked(k) {
                None
            } else {
                t.before.get(k).copied().filter(|r| !seam::strip::stranded(&screens, *r))
            };
            if let Some(r) = back.filter(|_| !away || columns.contains(k)) {
                moves.push(Placement { hwnd: *k, target: r, zone: None, dpi, maximize: false });
            } else if self.snapped.contains_key(k) {
                self.unsnap(h, true);
            }
        }
        log::info!("tiling: freed {} windows", windows.len());
        self.tiled_sync();
        if now {
            return (windows.len(), moves.into_iter().filter_map(|p| self.land_now(p)).collect(), None);
        }
        let stayed = windows.iter().filter_map(|k| Some((*k, winutil::visible_rect(hwnd_of(*k))?)));
        let left = stayed.chain(moves.iter().map(|p| (p.hwnd, p.target))).collect();
        let undo =
            FreeUndo { screen: t.screen, desktop: t.desktop, tree: t.tree, strip: t.strip, before: t.before, left };
        self.queued.extend(moves);
        self.window_pump();
        (windows.len(), Vec::new(), Some(undo))
    }

    pub(in crate::snap) fn tiling_float(&mut self, key: isize) -> Result<bool, String> {
        if !self.active() {
            return Err("Zones are off, or Seam is standing aside".into());
        }
        let h = hwnd_of(key);
        if let Some(i) = self.tree_of(key) {
            winutil::set_tile_stamp(h, 0);
            winutil::set_floated(h, true);
            let t = &mut self.tiling.trees[i];
            t.before.remove(&key);
            if let Some(strip) = &t.strip {
                let strip = strip.remove(key);
                t.tree = strip.tree();
                t.strip = Some(strip);
                t.offscreen.remove(&key);
            } else if t.overflow.iter().any(|(k, _)| *k == key) {
                t.overflow.retain(|(k, _)| *k != key);
            } else if t.remove(key) {
                self.tiled_unstack(i);
            }
            if self.snapped.contains_key(&key) {
                self.unsnap(h, true);
            }
            self.tiled_check(i);
            self.tiled_apply(i);
            log::info!("tiling: a window floats by the key");
            return Ok(true);
        }
        let at = winutil::visible_rect(h).ok_or("No window has focus")?;
        let (x, y) = (at.x + at.w / 2, at.y + at.h / 2);
        let screen = self.screens.iter().find(|s| s.bounds.contains(x, y)).map(|s| s.id.clone());
        if !screen.is_some_and(|s| self.tiling_on(&s)) {
            return Err("Smart tiling is off on this window's screen".into());
        }
        // Its float mark stays until tiling takes it, so a refusal leaves it floating.
        crate::tiler::asked(key);
        Ok(false)
    }
}
