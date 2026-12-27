//! Which windows "Close this workspace" and "Minimize this workspace" take (D701, D702), and
//! which "Close other windows" takes.
//! Pure, so the tray's worker and the tests agree.

use super::{Bound, Candidate, Rule, assign_bound_all};
use crate::winutil::{PIN_STICKY, PIN_TOP};
use std::collections::HashSet;

/// Why a window the workspace has open is left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Pinned on top.
    Pinned,
    /// Kept out of workspace switches.
    Sticky,
    /// Running as administrator, which a normal app can't send a close request.
    Elevated,
}

impl Why {
    /// The word the API uses.
    pub fn word(self) -> &'static str {
        match self {
            Why::Pinned => "pinned",
            Why::Sticky => "sticky",
            Why::Elevated => "elevated",
        }
    }
}

/// What the matcher found for a window: its handle, `Seam_pin` bits and whether it is elevated.
pub type Fact = (isize, usize, bool);

/// A window taken, with its row.
pub type Taken = (usize, isize);

/// A window kept, with its row and why.
pub type Kept = (usize, isize, Why);

/// Why a window with these pin bits and rights is left alone, if it is.
fn why_kept(pin: usize, elevated: bool) -> Option<Why> {
    if pin & PIN_STICKY != 0 {
        Some(Why::Sticky)
    } else if pin & PIN_TOP != 0 {
        Some(Why::Pinned)
    } else {
        elevated.then_some(Why::Elevated)
    }
}

/// The other windows, split like `sort_out`'s: every one of `wins` that no row matches, a row
/// that is off included, and that no workspace in use elsewhere holds (`held`). `bound` and
/// `elsewhere` are what `assign_bound` takes.
pub fn others(
    rows: &[Rule],
    wins: &[Candidate],
    held: &HashSet<isize>,
    (bound, elsewhere): (&[Option<Bound>], &HashSet<isize>),
    facts: &[Fact],
) -> (Vec<isize>, Vec<(isize, Why)>) {
    let free: Vec<Candidate> = wins.iter().filter(|w| !held.contains(&w.hwnd)).cloned().collect();
    let mine: HashSet<isize> = assign_bound_all(rows, &free, bound, elsewhere).into_iter().flatten().collect();
    let (mut take, mut kept) = (Vec::new(), Vec::new());
    for hwnd in free.iter().map(|w| w.hwnd).filter(|h| !mine.contains(h)) {
        let Some(&(_, pin, elevated)) = facts.iter().find(|f| f.0 == hwnd) else { continue };
        match why_kept(pin, elevated) {
            Some(why) => kept.push((hwnd, why)),
            None => take.push(hwnd),
        }
    }
    (take, kept)
}

/// The windows matched to the rows, split into the ones taken and the ones kept, each with
/// its row. A row that is off takes nothing, and a window with any pin bit is never taken,
/// whatever "Pins stay on switch" says.
pub fn sort_out(rows: &[Rule], matched: &[Option<isize>], facts: &[Fact]) -> (Vec<Taken>, Vec<Kept>) {
    let (mut take, mut kept) = (Vec::new(), Vec::new());
    for (row, _) in rows.iter().enumerate().filter(|(_, r)| !r.off) {
        let Some(hwnd) = matched.get(row).copied().flatten() else { continue };
        let Some(&(_, pin, elevated)) = facts.iter().find(|f| f.0 == hwnd) else { continue };
        match why_kept(pin, elevated) {
            Some(why) => kept.push((row, hwnd, why)),
            None => take.push((row, hwnd)),
        }
    }
    (take, kept)
}

/// The windows asked for that a fresh look still matches, and how many it doesn't. Never
/// a window the request didn't name.
pub fn still_ours(asked: &[isize], fresh: &[isize]) -> (Vec<isize>, usize) {
    let mut ours: Vec<isize> = Vec::new();
    for h in asked.iter().copied().filter(|h| fresh.contains(h)) {
        if !ours.contains(&h) {
            ours.push(h);
        }
    }
    let changed = asked.iter().filter(|h| !fresh.contains(h)).count();
    (ours, changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{Candidate, assign};

    fn rule(exe: &str, title: &str) -> Rule {
        Rule { exe: exe.into(), title_hint: title.into(), monitor: "m".into(), ..Rule::default() }
    }

    fn win(hwnd: isize, exe: &str, title: &str, z: usize) -> Candidate {
        Candidate { hwnd, exe: exe.into(), aumid: None, class: String::new(), title: title.into(), z }
    }

    fn plain(hwnds: &[isize]) -> Vec<Fact> {
        hwnds.iter().map(|h| (*h, 0, false)).collect()
    }

    #[test]
    fn only_matched_windows_are_taken() {
        let rows = [rule("a.exe", ""), rule("b.exe", ""), rule("c.exe", "")];
        let matched = [Some(1), None, Some(3)];
        let (take, kept) = sort_out(&rows, &matched, &plain(&[1, 3, 7]));
        assert_eq!(take, [(0, 1), (2, 3)]);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_second_window_of_the_app_is_left_alone() {
        let rows = [rule("chrome.exe", "")];
        let wins = [win(1, "chrome.exe", "one", 0), win(2, "chrome.exe", "two", 1)];
        let matched = assign(&rows, &wins);
        let (take, _) = sort_out(&rows, &matched, &plain(&[1, 2]));
        assert_eq!(take.len(), 1);
        assert_eq!(Some(take[0].1), matched[0]);
    }

    #[test]
    fn pinned_sticky_and_elevated_are_kept_with_a_reason() {
        let rows = [rule("a.exe", ""), rule("b.exe", ""), rule("c.exe", ""), rule("d.exe", "")];
        let matched = [Some(1), Some(2), Some(3), Some(4)];
        let facts = [(1, PIN_TOP, false), (2, PIN_STICKY, false), (3, 0, true), (4, 0, false)];
        let (take, kept) = sort_out(&rows, &matched, &facts);
        assert_eq!(take, [(3, 4)]);
        assert_eq!(kept, [(0, 1, Why::Pinned), (1, 2, Why::Sticky), (2, 3, Why::Elevated)]);
        // Both bits: kept out of switches is the stronger word.
        let (_, both) = sort_out(&rows[..1], &matched[..1], &[(1, PIN_TOP | PIN_STICKY, false)]);
        assert_eq!(both, [(0, 1, Why::Sticky)]);
    }

    #[test]
    fn off_rows_take_nothing() {
        let off = Rule { off: true, ..rule("a.exe", "") };
        let rows = [off, rule("b.exe", "")];
        let (take, kept) = sort_out(&rows, &[Some(1), Some(2)], &plain(&[1, 2]));
        assert_eq!(take, [(1, 2)]);
        assert!(kept.is_empty());
    }

    fn pick_others(
        rows: &[Rule],
        wins: &[Candidate],
        held: &[isize],
        facts: &[Fact],
    ) -> (Vec<isize>, Vec<(isize, Why)>) {
        let held = held.iter().copied().collect();
        others(rows, wins, &held, (&[], &HashSet::new()), facts)
    }

    #[test]
    fn others_are_what_no_row_matches_off_rows_included() {
        let rows = [rule("chrome.exe", ""), Rule { off: true, ..rule("b.exe", "") }];
        let wins = [
            win(1, "chrome.exe", "one", 0),
            win(2, "chrome.exe", "two", 1),
            win(3, "b.exe", "", 2),
            win(4, "c.exe", "", 3),
        ];
        let (take, kept) = pick_others(&rows, &wins, &[], &plain(&[1, 2, 3, 4]));
        // The second window of a listed app is listed; the rows' own, an off row's too, are not.
        assert_eq!(take, [2, 4]);
        assert!(kept.is_empty());
    }

    #[test]
    fn others_skip_held_windows_and_keep_pinned_and_elevated_ones() {
        let wins: Vec<Candidate> = (1..=5).map(|h| win(h, "a.exe", "", h as usize)).collect();
        let facts = [(1, 0, false), (2, PIN_TOP, false), (3, PIN_STICKY, false), (4, 0, true), (5, 0, false)];
        let (take, kept) = pick_others(&[], &wins, &[5], &facts);
        assert_eq!(take, [1]);
        assert_eq!(kept, [(2, Why::Pinned), (3, Why::Sticky), (4, Why::Elevated)]);
    }

    #[test]
    fn an_app_left_alone_never_reaches_the_pick() {
        use crate::classify::{Verdict, WindowFacts, classify};
        use crate::zones::Rect;
        let seen = WindowFacts {
            title_len: 4,
            visible: true,
            root_owner_is_self: true,
            rect: Rect { x: 0, y: 0, w: 800, h: 600 },
            on_any_screen: true,
            exe_name: "keep.exe".into(),
            ..WindowFacts::default()
        };
        assert_eq!(classify(&seen, &|_| false), Verdict::Capture);
        assert_eq!(classify(&seen, &|exe| exe == "keep.exe"), Verdict::Skip("never include"));
    }

    #[test]
    fn the_recheck_never_adds_a_window() {
        // 9 appeared since the list; 2 went.
        let (ours, changed) = still_ours(&[1, 2, 3], &[1, 3, 9]);
        assert_eq!(ours, [1, 3]);
        assert_eq!(changed, 1);
        assert_eq!(still_ours(&[], &[1, 2]), (vec![], 0));
    }

    #[test]
    fn duplicates_are_asked_once() {
        assert_eq!(still_ours(&[1, 1, 2, 2], &[1, 2]), (vec![1, 2], 0));
        assert_eq!(still_ours(&[1, 1], &[1]), (vec![1], 0));
    }

    #[test]
    fn a_matched_window_the_look_missed_is_dropped() {
        let rows = [rule("a.exe", "")];
        let (take, kept) = sort_out(&rows, &[Some(1)], &[]);
        assert!(take.is_empty() && kept.is_empty());
    }
}
