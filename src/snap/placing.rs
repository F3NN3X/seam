//! Moving windows into their zones, a step at a time, and back out.

use super::*;

impl Engine {
    /// The window stopped being in a zone, so forget it, including the stamp on the window.
    pub(super) fn unsnap(&mut self, hwnd: HWND, stamped: bool) {
        self.snapped.remove(&(hwnd.0 as isize));
        // Out of its zones, it's out of its stack.
        self.stack_leave(hwnd.0 as isize);
        if stamped {
            winutil::clear_zone_stamp(hwnd);
        } else {
            // A stamp may stay with no record of it.
            self.no_stray_stamps = false;
        }
        self.sync_dividers();
    }

    pub(super) fn snap_to(
        &mut self,
        hwnd: HWND,
        g: &Placed,
        (from, to): (usize, usize),
        rect: Rect,
        was: Option<Option<Old>>,
    ) {
        let key = hwnd.0 as isize;
        // A window put in a zone a moment ago isn't there yet, but its old size still counts.
        let known = self.current(hwnd).is_some() || self.on_its_way(key);
        let old = match was {
            Some(old) => old,
            None => match self.snapped.get(&key).filter(|_| known) {
                Some(s) => s.old,
                None if winutil::is_maximized(hwnd) => None,
                None => winutil::window_rect(hwnd).map(|r| (r.w, r.h, winutil::monitor_dpi(hwnd))),
            },
        };
        // The screen's DPI, not the window's: a window that ignores DPI needs no extra step.
        let crosses = winutil::monitor_dpi(hwnd) != g.dpi;
        // Into zones, it's out of any ad-hoc group, and out of its stack for other zones.
        self.leave_adhoc(key);
        self.stack_moving(key, (&g.id, from, to));
        let first = if !crosses && self.glides(hwnd, &g.id) { Step::Glide } else { Step::Fit };
        self.place_by(first, hwnd, rect, crosses, false);
        self.snapped.insert(key, Snapped { old, screen: g.id.clone(), from, to, at: rect });
        // The zones the window covers, kept on the window so a restart of the tray remembers them.
        winutil::stamp_zones(hwnd, &refit::covered(&g.cells, from, to));
        if self.snapped.len() > MAX_SNAPPED {
            // Windows that closed since. A system-wide destroy hook would cost more than this.
            self.snapped.retain(|k, _| unsafe { IsWindow(Some(hwnd_of(*k))) }.as_bool());
            if self.snapped.len() > MAX_SNAPPED {
                self.snapped.clear();
                // Their stamps stay.
                self.no_stray_stamps = false;
            }
        }
        self.sync_dividers();
    }

    /// Put the window's visible frame on `target`, a step at a time with the
    /// app's own reactions in between (D8). Each window has its own steps and timer, so
    /// several move at once and a slow app holds up no other.
    pub(super) fn place(&mut self, hwnd: HWND, target: Rect, crosses_dpi: bool, quiet: bool) -> bool {
        self.place_by(Step::Fit, hwnd, target, crosses_dpi, quiet)
    }

    /// Whether a window put in a tile of `screen` glides there: the setting is on, Windows
    /// shows animations, and the window is in view on that screen. One that comes from
    /// another screen, or from off every screen, would cross what is between.
    fn glides(&self, hwnd: HWND, screen: &str) -> bool {
        let on_screen = || {
            let s = self.screens.iter().find(|s| s.id == screen)?;
            let r = winutil::visible_rect(hwnd)?;
            Some(s.bounds.contains(r.x + r.w / 2, r.y + r.h / 2))
        };
        self.settings.tiling_glide
            && self.tiling_on(screen)
            && !winutil::is_maximized(hwnd)
            && !winutil::is_minimized(hwnd)
            && !winutil::is_hung(hwnd)
            && winutil::is_resizable(hwnd)
            && !self.stacks.of(hwnd.0 as isize).is_some_and(|s| s.top() != hwnd.0 as isize)
            && on_screen() == Some(true)
            && glide::allowed()
    }

    /// `place`, with `first` as the step that takes it there.
    fn place_by(&mut self, first: Step, hwnd: HWND, target: Rect, crosses_dpi: bool, quiet: bool) -> bool {
        let Some(before) = winutil::window_rect(hwnd) else { return false };
        let key = hwnd.0 as isize;
        // One on its way elsewhere only looks like it's there, and would still leave.
        if winutil::visible_rect(hwnd) == Some(target) && !self.on_its_way(key) {
            return false;
        }
        // On its way there already: it goes on, rather than start over from where it is.
        if self.on_its_way(key) && glide::heading(key, target) {
            return true;
        }
        let mut steps = VecDeque::new();
        if winutil::is_maximized(hwnd) {
            steps.push_back(Step::Restore);
        }
        if crosses_dpi {
            steps.push_back(Step::Move);
        }
        steps.push_back(first);
        steps.push_back(Step::Verify);
        self.stop_placing(|k| k == key);
        self.advance_step(Pending { hwnd: key, target, before, steps, retries: 0, quiet, maximize: false, timer: 0 });
        unsafe {
            let _ = PostMessageW(Some(hwnd_of(self.owner)), WM_APP_WINDOWS_CHANGED, WPARAM(0), LPARAM(0));
        }
        true
    }

    /// Whether a window's placement is under way.
    pub(super) fn on_its_way(&self, key: isize) -> bool {
        self.pending.iter().any(|p| p.hwnd == key)
    }

    /// Drop the placements under way for the windows `which` picks. They stay where they are.
    pub(super) fn stop_placing(&mut self, which: impl Fn(isize) -> bool) {
        for p in self.pending.extract_if(.., |p| which(p.hwnd)) {
            unsafe {
                let _ = KillTimer(None, p.timer);
            }
            glide::stop(p.hwnd);
        }
    }

    /// Seam is quitting, and no timer fires after that: every placement under way is sent
    /// the rest of its steps at once.
    pub(super) fn finish_placing(&mut self) {
        for p in std::mem::take(&mut self.pending) {
            let hwnd = hwnd_of(p.hwnd);
            unsafe {
                let _ = KillTimer(None, p.timer);
            }
            if glide::stop(p.hwnd) || p.steps.iter().any(|s| matches!(s, Step::Fit | Step::Glide)) {
                winutil::fit(hwnd, p.target);
            }
            if p.maximize {
                winutil::maximize(hwnd);
            }
        }
    }

    /// A placement's settle timer fired. When every placement is over, the next re-fit can start.
    pub(super) fn advance(&mut self, timer: usize) {
        let Some(i) = self.pending.iter().position(|p| p.timer == timer) else { return };
        let p = self.pending.swap_remove(i);
        self.advance_step(p);
        if self.pending.is_empty() {
            self.window_pump();
            self.refit_pump();
        }
        // Every move is over, so the stacks are looked at, and their hidden windows follow.
        self.stacks_settle();
        // A tile or a regroup on a tiled screen: its tree follows where the windows landed.
        self.tiled_resync(None);
    }

    /// Start every move that waits, all at once. During a drag they wait for its end.
    pub(super) fn window_pump(&mut self) {
        while self.drag.is_none() {
            let Some(p) = self.queued.pop_front() else { break };
            if !self.moved_since_plan(&p) {
                self.place_queued(p);
            }
        }
    }

    /// One of window control's moves, posted at once without the steps between, and
    /// recorded where it goes. Returns the window and its frame's new place.
    pub(super) fn land_now(&mut self, p: Placement) -> Option<(isize, Rect)> {
        let h = hwnd_of(p.hwnd);
        if !unsafe { IsWindow(Some(h)) }.as_bool() {
            return None;
        }
        // Across a DPI change, or out of maximized, it takes the steps with their checks.
        if winutil::is_maximized(h) || winutil::monitor_dpi(h) != p.dpi {
            let at = (p.hwnd, p.target);
            self.place_queued(p);
            return Some(at);
        }
        // A placement under way would take it back to where it was going.
        self.stop_placing(|k| k == p.hwnd);
        let window = winutil::window_rect(h)?;
        let visible = winutil::visible_rect(h).unwrap_or(window);
        let r = zones::frame_adjust(p.target, window, visible);
        let size = if winutil::is_resizable(h) { SWP_NOACTIVATE } else { SWP_NOACTIVATE | SWP_NOSIZE };
        unsafe {
            let _ = SetWindowPos(h, None, r.x, r.y, r.w, r.h, SWP_ASYNCWINDOWPOS | SWP_NOZORDER | size);
        }
        let geometry = self.geometry();
        match p.zone.and_then(|(id, from, to)| Some((geometry.iter().find(|g| g.id == id)?, from, to))) {
            Some((g, from, to)) if to < g.zones.len() => {
                self.stack_moving(p.hwnd, (&g.id, from, to));
                self.keep_snapped(p.hwnd, &g.id, (from, to), p.target);
                winutil::stamp_zones(h, &refit::covered(&g.cells, from, to));
            }
            _ => self.unsnap(h, winutil::has_zone_stamp(h)),
        }
        Some((p.hwnd, p.target))
    }

    pub(super) fn put_back(&mut self, p: Placement, old: Option<Old>) {
        let hwnd = hwnd_of(p.hwnd);
        let Some((id, from, to)) = p.zone else { return };
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() || winutil::is_minimized(hwnd) || winutil::is_maximized(hwnd) {
            return;
        }
        let geometry = self.geometry();
        let Some(g) = geometry.iter().find(|g| g.id == id && to < g.zones.len()) else { return };
        let on = winutil::visible_rect(hwnd).is_some_and(|r| g.bounds.contains(r.x + r.w / 2, r.y + r.h / 2));
        let held = self
            .snapped
            .iter()
            .any(|(k, x)| *k != p.hwnd && x.screen == id && refit::covered(&g.cells, x.from, x.to).contains(&from));
        if held {
            log::info!("pull out: Undo left the window where it is, another window holds its zone");
            return;
        }
        if on {
            self.snap_to(hwnd, g, (from, to), p.target, Some(old));
        }
    }

    /// Start one of window control's moves, recorded where it goes: snapped in its
    /// zones, or loose.
    fn place_queued(&mut self, p: Placement) {
        let hwnd = hwnd_of(p.hwnd);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return;
        }
        let geometry = self.geometry();
        match p.zone.and_then(|(id, from, to)| Some((geometry.iter().find(|g| g.id == id)?, from, to))) {
            Some((g, from, to)) if to < g.zones.len() => self.snap_to(hwnd, g, (from, to), p.target, None),
            _ => {
                // The screen's DPI, as in `snap_to`.
                self.place(hwnd, p.target, winutil::monitor_dpi(hwnd) != p.dpi, false);
                self.unsnap(hwnd, winutil::has_zone_stamp(hwnd));
            }
        }
        if p.maximize {
            // After its steps if it has some, else now.
            match self.pending.iter_mut().find(|x| x.hwnd == p.hwnd) {
                Some(pending) => pending.maximize = true,
                None => winutil::maximize(hwnd),
            }
        }
    }

    /// The placement's next step. Until its last one it goes back among those under way,
    /// with a timer for the step after.
    fn advance_step(&mut self, mut p: Pending) {
        if p.timer != 0 {
            unsafe {
                let _ = KillTimer(None, p.timer);
            }
            p.timer = 0;
        }
        let hwnd = hwnd_of(p.hwnd);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return;
        }
        let mut settle = SETTLE_MS;
        match p.steps.pop_front() {
            Some(Step::Restore) => winutil::restore(hwnd),
            Some(Step::Move) => winutil::move_to(hwnd, p.target),
            Some(Step::Fit) => winutil::fit(hwnd, p.target),
            Some(Step::Glide) if glide::start(hwnd, p.target) => settle += glide::GLIDE_MS,
            Some(Step::Glide) => winutil::fit(hwnd, p.target),
            Some(Step::Verify) => {
                // It moved, but an app that answered a DPI change late can leave it off by its margins.
                let (visible, sized) = (winutil::visible_rect(hwnd), winutil::is_resizable(hwnd));
                let landed = visible.is_some_and(|v| close(v, p.target, sized));
                let stayed = winutil::window_rect(hwnd) == Some(p.before);
                match settled(landed, stayed, p.retries) {
                    Settled::Again => {
                        p.retries += 1;
                        p.steps.extend([Step::Fit, Step::Verify]);
                    }
                    Settled::Stuck => {
                        if !self.tiled_busy(p.hwnd, p.before) && !p.quiet && !winutil::is_hung(hwnd) {
                            self.blocked(hwnd);
                        }
                        return;
                    }
                    Settled::Landed | Settled::Off => {
                        if let (false, Some(v)) = (landed, visible) {
                            // Still bigger than its place after the retries: that's as small as the app goes.
                            if sized {
                                minsize::observed(hwnd, v, p.target, CLOSE_ENOUGH);
                            }
                            let t = p.target;
                            let (dx, dy, dw, dh) = (v.x - t.x, v.y - t.y, v.w - t.w, v.h - t.h);
                            log::info!("zone place: landed {dx},{dy} px off its place, {dw}x{dh} px in size");
                        }
                        if p.maximize {
                            winutil::maximize(hwnd);
                        }
                        return;
                    }
                }
            }
            None => return,
        }
        p.timer = unsafe { SetTimer(None, 0, settle, Some(on_settle)) };
        self.pending.push(p);
    }

    /// Say so once per app per run, because a window that won't move is nearly
    /// always one running as administrator (D12).
    pub(super) fn blocked(&mut self, hwnd: HWND) {
        log::info!("a window didn't move, probably because it runs as administrator");
        let path = winutil::exe_path_of(winutil::process_id(hwnd)).unwrap_or_default();
        if self.warned.insert(path) {
            *BLOCKED_APP.lock().unwrap_or_else(|e| e.into_inner()) = winutil::app_name(hwnd);
            unsafe {
                let _ = PostMessageW(Some(hwnd_of(self.owner)), WM_APP_SNAP_BLOCKED, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub(super) fn move_foreground(&mut self, next: bool) -> Result<(), String> {
        if let Some(why) = &self.aside {
            return Err(why.clone());
        }
        if !self.enabled {
            return Err("Zones are off".into());
        }
        let geometry = self.geometry();
        if geometry.is_empty() {
            return Err("No screen has zones yet. Pick a layout on the Zones page".into());
        }
        let hwnd = unsafe { GetForegroundWindow() };
        if !winutil::is_snappable(hwnd, std::process::id(), &self.exclude) {
            return Err("That window can't be moved into a zone".into());
        }
        // Every zone in order, screen by screen, so the last one wraps onto the next screen.
        let flat: Vec<(usize, usize)> =
            geometry.iter().enumerate().flat_map(|(s, g)| (0..g.zones.len()).map(move |z| (s, z))).collect();
        let position = |id: &str, zone: usize| geometry.iter().position(|g| g.id == id).map(|s| (s, zone));
        let snapped = self.current(hwnd).and_then(|s| position(&s.screen, if next { s.to } else { s.from }));
        let centre = winutil::visible_rect(hwnd).map(|r| (r.x + r.w / 2, r.y + r.h / 2));
        let under = centre.and_then(|(x, y)| {
            let s = geometry.iter().position(|g| g.bounds.contains(x, y))?;
            Some((s, zones::zone_at(&geometry[s].cells, x, y)?))
        });
        let n = flat.len();
        let index = match (snapped, under) {
            (Some(at), _) => {
                flat.iter().position(|f| *f == at).map(|i| if next { (i + 1) % n } else { (i + n - 1) % n })
            }
            (None, Some(at)) => flat.iter().position(|f| *f == at),
            (None, None) => Some(if next { 0 } else { n - 1 }),
        };
        let (screen, zone) = flat[index.unwrap_or(0)];
        let g = &geometry[screen];
        self.snap_to(hwnd, g, (zone, zone), g.zones[zone], None);
        Ok(())
    }
}

/// What a look at a window after its settle makes of its placement.
#[derive(Debug, PartialEq)]
enum Settled {
    Landed,
    /// Not there yet, so it's sent there again.
    Again,
    /// It moved, but not to its place, and the retries are used up.
    Off,
    /// It never moved.
    Stuck,
}

/// Many windows moving at once can keep an app from answering in time, so only one that
/// `stayed` where it was through every retry is one that can't be moved.
fn settled(landed: bool, stayed: bool, retries: u8) -> Settled {
    match (landed, stayed) {
        (true, _) => Settled::Landed,
        _ if retries < MAX_RETRIES => Settled::Again,
        (_, true) => Settled::Stuck,
        _ => Settled::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under_way(hwnd: isize, timer: usize) -> Pending {
        let r = Rect { x: 0, y: 0, w: 100, h: 100 };
        let steps = VecDeque::from([Step::Verify]);
        Pending { hwnd, target: r, before: r, steps, retries: 0, quiet: true, maximize: false, timer }
    }

    #[test]
    fn a_window_counts_as_stuck_only_after_every_retry() {
        assert_eq!(settled(false, true, 0), Settled::Again, "a slow app gets its retries");
        assert_eq!(settled(false, true, MAX_RETRIES), Settled::Stuck);
        assert_eq!(settled(false, false, 0), Settled::Again);
        assert_eq!(settled(false, false, MAX_RETRIES), Settled::Off, "as small as the app goes");
        assert_eq!(settled(true, true, 0), Settled::Landed, "sent back to where it was");
        assert_eq!(settled(true, false, MAX_RETRIES), Settled::Landed);
    }

    #[test]
    fn stopping_one_window_leaves_the_others_on_their_way() {
        let mut e = Engine { pending: vec![under_way(1, 0), under_way(2, 0), under_way(3, 0)], ..Engine::default() };
        e.stop_placing(|k| k == 2);
        assert!(e.moving(1) && !e.moving(2) && e.moving(3));
    }

    #[test]
    fn a_timer_takes_only_its_own_window() {
        // No window has these handles, so the placement the timer is for just ends.
        let mut e = Engine { pending: vec![under_way(-11, 901), under_way(-12, 902)], ..Engine::default() };
        e.advance(902);
        assert!(e.on_its_way(-11) && !e.on_its_way(-12));
        e.advance(903);
        assert!(e.on_its_way(-11), "a timer that is no placement's does nothing");
    }
}
