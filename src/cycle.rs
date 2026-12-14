//! Same-app window cycling: which windows of the focused window's app are walked and in
//! what order, and where a run of presses stands. The windows are read elsewhere.

/// How long a press stays part of the run before it. A longer pause starts a new run from
/// the windows' use order, as it is by then.
pub const HOLD_MS: u64 = 1500;

/// What the rules look at in a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub id: isize,
    /// The app, as text that is the same for every window of it.
    pub app: String,
    pub minimized: bool,
    /// It belongs to a workspace that isn't in use.
    pub other_workspace: bool,
    /// Seam can't activate it.
    pub administrator: bool,
    /// The app answers messages.
    pub responsive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub other_workspaces: bool,
    pub minimized: bool,
}

/// Whether the cycle may land on the window. A window Seam can't activate, or that isn't
/// responding, never counts.
fn takes_part(f: &Facts, rules: &Rules) -> bool {
    f.responsive
        && !f.administrator
        && (rules.minimized || !f.minimized)
        && (rules.other_workspaces || !f.other_workspace)
}

/// The windows to walk: the focused one first, then the app's others as `windows` lists
/// them, most recently used first. Empty when the focused window isn't in the list.
pub fn order(windows: &[Facts], focused: isize, rules: &Rules) -> Vec<isize> {
    let Some(own) = windows.iter().find(|w| w.id == focused) else { return Vec::new() };
    let others = windows.iter().filter(|w| w.id != focused && w.app == own.app && takes_part(w, rules));
    std::iter::once(focused).chain(others.map(|w| w.id)).collect()
}

/// Whether the app has a window the cycle had to leave out for being one Seam can't activate.
pub fn leaves_out_administrator(windows: &[Facts], focused: isize) -> bool {
    let Some(own) = windows.iter().find(|w| w.id == focused) else { return false };
    windows.iter().any(|w| w.app == own.app && w.administrator)
}

/// The window after `from` in `order`, or before it with `back`, going round. None for a
/// window that isn't in it, or when there is no other.
pub fn step(order: &[isize], from: isize, back: bool) -> Option<isize> {
    let n = order.len();
    let i = order.iter().position(|&id| id == from)?;
    (n > 1).then(|| order[if back { (i + n - 1) % n } else { (i + 1) % n }])
}

/// A run of presses: the order it walks, fixed when it began, and the window it went to.
/// Activating a window makes it the most recently used, so an order read again at each
/// press would only swap between two windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    order: Vec<isize>,
    /// The window in front when the press began.
    from: isize,
    on: isize,
    at: u64,
    /// Windows kept the focus where it was, so `on` was never reached.
    refused: bool,
}

impl Session {
    /// The window the press goes to.
    pub fn on(&self) -> isize {
        self.on
    }

    /// Note that the focus didn't reach `on`, so the next press goes on past it.
    pub fn refused(self) -> Session {
        Session { refused: true, ..self }
    }
}

/// A press at `now` (ms) with `focused` in front. Continues `old` while the window in front is
/// the one it went to and it was recent, leaving out windows that are gone; else walks `fresh`.
/// The session to go to, or None when there is nowhere to go.
pub fn press(
    old: Option<Session>,
    (focused, back, now): (isize, bool, u64),
    alive: impl Fn(isize) -> bool,
    fresh: impl FnOnce() -> Vec<isize>,
) -> Option<Session> {
    // A refused focus leaves the window the press began on in front: go on past the one refused.
    // Any other window in front, one the user went to by hand, ends the run.
    let kept =
        old.filter(|s| (s.on == focused || (s.refused && s.from == focused)) && now.saturating_sub(s.at) <= HOLD_MS);
    let (order, cursor, refused) = match kept {
        Some(s) => {
            let order: Vec<isize> = s.order.into_iter().filter(|&id| id == focused || alive(id)).collect();
            let cursor = if order.contains(&s.on) { s.on } else { focused };
            (order, cursor, s.refused)
        }
        None => (fresh(), focused, false),
    };
    let mut on = step(&order, cursor, back)?;
    // Going the other way past a refused window can come round to the one in front.
    if refused && on == focused {
        on = step(&order, focused, back)?;
    }
    Some(Session { order, from: focused, on, at: now, refused: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn win(id: isize, app: &str) -> Facts {
        Facts { id, app: app.into(), minimized: false, other_workspace: false, administrator: false, responsive: true }
    }

    const PLAIN: Rules = Rules { other_workspaces: false, minimized: true };

    #[test]
    fn the_order_is_the_focused_window_then_the_apps_others_most_recent_first() {
        let list = [win(1, "a"), win(2, "b"), win(3, "a"), win(4, "a")];
        assert_eq!(order(&list, 3, &PLAIN), vec![3, 1, 4]);
        assert_eq!(order(&list, 2, &PLAIN), vec![2]);
        assert!(order(&list, 9, &PLAIN).is_empty());
    }

    #[test]
    fn windows_that_cannot_be_landed_on_are_skipped() {
        let list = [
            win(1, "a"),
            Facts { administrator: true, ..win(2, "a") },
            Facts { responsive: false, ..win(3, "a") },
            Facts { minimized: true, ..win(4, "a") },
            Facts { other_workspace: true, ..win(5, "a") },
            win(6, "a"),
        ];
        assert_eq!(order(&list, 1, &PLAIN), vec![1, 4, 6]);
        assert_eq!(order(&list, 1, &Rules { minimized: false, ..PLAIN }), vec![1, 6]);
        assert_eq!(order(&list, 1, &Rules { other_workspaces: true, ..PLAIN }), vec![1, 4, 5, 6]);
        assert!(leaves_out_administrator(&list, 1));
        assert!(!leaves_out_administrator(&list[2..], 3));
    }

    #[test]
    fn a_focused_window_that_cannot_be_landed_on_still_starts_the_walk() {
        let list = [Facts { other_workspace: true, ..win(1, "a") }, win(2, "a")];
        assert_eq!(order(&list, 1, &PLAIN), vec![1, 2]);
    }

    #[test]
    fn the_first_press_goes_to_the_last_used_other_window_and_back_to_the_least_used() {
        assert_eq!(step(&[1, 2, 3], 1, false), Some(2));
        assert_eq!(step(&[1, 2, 3], 1, true), Some(3));
        assert_eq!(step(&[1], 1, false), None);
        assert_eq!(step(&[1, 2], 7, false), None);
    }

    /// The use order as Windows keeps it: the window just activated goes first.
    fn used(order: &[isize], on: isize) -> Vec<isize> {
        std::iter::once(on).chain(order.iter().copied().filter(|&id| id != on)).collect()
    }

    #[test]
    fn a_run_keeps_its_order_while_the_use_order_changes_under_it() {
        let mut recent = vec![1, 2, 3, 4];
        let mut run = None;
        let mut seen = vec![1];
        for i in 0..4u64 {
            let focused = *seen.last().unwrap();
            let fresh = recent.clone();
            run = press(run, (focused, false, i * 100), |_| true, || fresh);
            let on = run.as_ref().unwrap().on();
            recent = used(&recent, on);
            seen.push(on);
        }
        assert_eq!(seen, vec![1, 2, 3, 4, 1]);
    }

    #[test]
    fn a_pause_or_a_window_changed_by_hand_starts_a_new_run() {
        let first = press(None, (1, false, 0), |_| true, || vec![1, 2, 3]);
        assert_eq!(first.as_ref().map(Session::on), Some(2));
        let late = press(first.clone(), (2, false, HOLD_MS + 1), |_| true, || vec![2, 3, 1]);
        assert_eq!(late.map(|s| s.on()), Some(3));
        let moved = press(first, (3, false, 10), |_| true, || vec![3, 1, 2]);
        assert_eq!(moved.map(|s| s.on()), Some(1));
    }

    #[test]
    fn a_refused_focus_is_stepped_past_on_the_next_press() {
        let first = press(None, (1, false, 0), |_| true, || vec![1, 2, 3]);
        assert_eq!(first.as_ref().map(Session::on), Some(2));
        // Window 1 is still in front: Windows kept the focus there.
        let again = press(first.clone().map(Session::refused), (1, false, 100), |_| true, || unreachable!());
        assert_eq!(again.map(|s| s.on()), Some(3));
        // Going back past the refused window must not land on the one in front.
        let back = press(first.map(Session::refused), (1, true, 100), |_| true, || unreachable!());
        assert_eq!(back.map(|s| s.on()), Some(3));
    }

    #[test]
    fn going_back_by_hand_to_the_start_window_begins_a_new_run() {
        let first = press(None, (1, false, 0), |_| true, || vec![1, 2, 3]);
        let again = press(first, (1, false, 100), |_| true, || vec![1, 2, 3]);
        assert_eq!(again.map(|s| s.on()), Some(2));
    }

    #[test]
    fn a_window_that_closed_during_a_run_is_stepped_over() {
        let first = press(None, (1, false, 0), |_| true, || vec![1, 2, 3, 4]);
        let next = press(first, (2, false, 50), |id| id != 3, || unreachable!());
        assert_eq!(next.map(|s| s.on()), Some(4));
    }

    #[test]
    fn nowhere_to_go_with_one_window() {
        assert_eq!(press(None, (1, false, 0), |_| true, || vec![1]), None);
        assert_eq!(press(None, (1, true, 0), |_| true, Vec::new), None);
    }

    proptest! {
        #[test]
        fn a_full_cycle_visits_each_window_once_and_comes_back(n in 2usize..12, start in 0usize..12) {
            let order: Vec<isize> = (0..n as isize).collect();
            let first = order[start % n];
            let mut at = first;
            let mut seen = Vec::new();
            for _ in 0..n {
                at = step(&order, at, false).unwrap();
                seen.push(at);
            }
            prop_assert_eq!(at, first);
            seen.sort_unstable();
            prop_assert_eq!(seen, order);
        }

        #[test]
        fn back_undoes_forward(n in 2usize..12, start in 0usize..12) {
            let order: Vec<isize> = (0..n as isize).collect();
            let from = order[start % n];
            let forward = step(&order, from, false).unwrap();
            prop_assert_eq!(step(&order, forward, true), Some(from));
            let back = step(&order, from, true).unwrap();
            prop_assert_eq!(step(&order, back, false), Some(from));
        }

        #[test]
        fn one_window_does_nothing(id in any::<isize>(), back in any::<bool>()) {
            prop_assert_eq!(step(&[id], id, back), None);
        }
    }
}
