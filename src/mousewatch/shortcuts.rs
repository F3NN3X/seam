//! Shortcuts on a mouse button: Windows registers keys only, so the pointer hook looks these up.
//! Which shortcut a press is, and whether a press or a release is swallowed, with no Win32 in it.

use seam::hotkey::Combo;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// The virtual keys of the buttons a shortcut can have: the middle one, then the two side ones.
pub const MIDDLE: u32 = 0x04;
pub const BACK: u32 = 0x05;
pub const FORWARD: u32 = 0x06;

/// Every button with every set of Ctrl, Alt, Shift and Win, so a press is one read.
const SLOTS: usize = 3 * 16;

/// The place of a button with exactly these modifiers, `RegisterHotKey`'s flags.
fn slot(vk: u32, mods: u32) -> Option<usize> {
    (MIDDLE..=FORWARD).contains(&vk).then(|| ((vk - MIDDLE) * 16 + (mods & 0xF)) as usize)
}

/// The mouse shortcuts to look for, each the id its `WM_HOTKEY` has, 0 for none.
pub struct Shortcuts([i32; SLOTS]);

impl Default for Shortcuts {
    fn default() -> Self {
        Self([0; SLOTS])
    }
}

impl Shortcuts {
    /// Add a shortcut. False when another has the combo already, which keeps it, as Windows does with keys.
    pub fn add(&mut self, combo: Combo, id: i32) -> bool {
        match slot(combo.vk, combo.mods).map(|at| &mut self.0[at]) {
            Some(held) if *held == 0 => {
                *held = id;
                true
            }
            _ => false,
        }
    }
}

/// The table the hook reads. A slot is one value, so a press during a change finds the old shortcut or the new one.
static LIVE: [AtomicI32; SLOTS] = [const { AtomicI32::new(0) }; SLOTS];
/// The table has a shortcut.
static ANY: AtomicBool = AtomicBool::new(false);

pub fn store(table: &Shortcuts) {
    for (cell, id) in LIVE.iter().zip(table.0) {
        cell.store(id, Ordering::SeqCst);
    }
    ANY.store(table.0.iter().any(|id| *id != 0), Ordering::SeqCst);
}

/// At least one mouse shortcut is active.
pub fn any() -> bool {
    ANY.load(Ordering::SeqCst)
}

/// The shortcut on this button with exactly these modifiers now, 0 for none.
pub fn live(vk: u32, mods: u32) -> i32 {
    slot(vk, mods).map_or(0, |at| LIVE[at].load(Ordering::Relaxed))
}

/// A press or a release of one of the three buttons.
#[derive(Clone, Copy)]
pub struct Event {
    pub vk: u32,
    pub down: bool,
    /// Input Seam made itself.
    pub own: bool,
}

/// What the hook does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Swallow,
    /// Swallow it and run the shortcut with this id.
    Run(i32),
}

/// What to do with a button's event, and the buttons whose release is still to be swallowed, `owed` before it.
/// A release goes only by its press, whatever the modifiers and the shortcuts are by then. `find` gives the
/// shortcut on a press, 0 for none.
pub fn decide(owed: u8, event: Event, find: impl FnOnce() -> i32) -> (u8, Verdict) {
    if event.own {
        return (owed, Verdict::Pass);
    }
    let bit = 1u8 << (event.vk - MIDDLE);
    // A second press means the first one's release never came (a secure desktop took it), so that is over.
    let rest = owed & !bit;
    if !event.down {
        return (rest, if owed & bit != 0 { Verdict::Swallow } else { Verdict::Pass });
    }
    match find() {
        0 => (rest, Verdict::Pass),
        id => (rest | bit, Verdict::Run(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seam::hotkey::parse;

    const CTRL_ALT: u32 = 0x2 | 0x1;

    fn table(combos: &[(&str, i32)]) -> Shortcuts {
        let mut table = Shortcuts::default();
        for (combo, id) in combos {
            assert!(table.add(parse(combo).unwrap(), *id), "{combo}");
        }
        table
    }

    fn find(table: &Shortcuts, vk: u32, mods: u32) -> i32 {
        slot(vk, mods).map_or(0, |at| table.0[at])
    }

    fn press(vk: u32) -> Event {
        Event { vk, down: true, own: false }
    }

    fn release(vk: u32) -> Event {
        Event { down: false, ..press(vk) }
    }

    #[test]
    fn only_the_exact_modifiers_match() {
        let t = table(&[("Ctrl+Alt+Mouse4", 7), ("Win+MiddleMouse", 8)]);
        assert_eq!(find(&t, BACK, CTRL_ALT), 7);
        assert_eq!(find(&t, MIDDLE, 0x8), 8);
        for mods in [0, 0x1, 0x2, CTRL_ALT | 0x4, CTRL_ALT | 0x8] {
            assert_eq!(find(&t, BACK, mods), 0, "{mods}");
        }
        assert_eq!(find(&t, FORWARD, CTRL_ALT), 0);
        assert_eq!(decide(0, press(BACK), || find(&t, BACK, 0)), (0, Verdict::Pass));
    }

    #[test]
    fn the_first_of_two_on_one_combo_keeps_it() {
        let mut t = table(&[("Ctrl+Alt+Mouse5", 3)]);
        assert!(!t.add(parse("Alt+Ctrl+mouse5").unwrap(), 4));
        assert!(t.add(parse("Ctrl+Alt+Shift+Mouse5").unwrap(), 5));
        assert_eq!(find(&t, FORWARD, CTRL_ALT), 3);
        // A key has no place in it.
        assert!(!t.add(parse("Ctrl+Alt+L").unwrap(), 6));
    }

    #[test]
    fn every_button_and_modifier_has_a_place_of_its_own() {
        let mut seen: Vec<usize> = Vec::new();
        for vk in [MIDDLE, BACK, FORWARD] {
            seen.extend((0..16).map(|mods| slot(vk, mods).unwrap()));
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..SLOTS).collect::<Vec<_>>());
        assert_eq!(slot(0x01, CTRL_ALT), None);
        assert_eq!(slot(0x02, CTRL_ALT), None);
    }

    #[test]
    fn a_release_is_swallowed_after_the_modifiers_went_up_or_the_shortcuts_changed() {
        let t = table(&[("Ctrl+Alt+Mouse4", 7)]);
        let (owed, verdict) = decide(0, press(BACK), || find(&t, BACK, CTRL_ALT));
        assert_eq!(verdict, Verdict::Run(7));
        // A release never looks a shortcut up, so neither the modifiers nor the table matter by then.
        let (owed, verdict) = decide(owed, release(BACK), || unreachable!());
        assert_eq!((owed, verdict), (0, Verdict::Swallow));
        assert_eq!(decide(owed, release(BACK), || unreachable!()), (0, Verdict::Pass));
    }

    #[test]
    fn a_release_passes_when_its_press_did_even_if_a_shortcut_came_meanwhile() {
        let (owed, verdict) = decide(0, press(BACK), || 0);
        assert_eq!(verdict, Verdict::Pass);
        let t = table(&[("Ctrl+Alt+Mouse4", 7)]);
        assert_eq!(decide(owed, release(BACK), || find(&t, BACK, CTRL_ALT)), (0, Verdict::Pass));
    }

    #[test]
    fn each_button_owes_its_own_release() {
        let (owed, _) = decide(0, press(BACK), || 1);
        let (owed, _) = decide(owed, press(MIDDLE), || 2);
        assert_eq!(decide(owed, release(FORWARD), || 0), (owed, Verdict::Pass));
        let (owed, verdict) = decide(owed, release(BACK), || 0);
        assert_eq!(verdict, Verdict::Swallow);
        assert_eq!(decide(owed, release(MIDDLE), || 0), (0, Verdict::Swallow));
    }

    #[test]
    fn a_press_after_a_lost_release_is_a_new_one() {
        let (owed, _) = decide(0, press(BACK), || 1);
        let (owed, verdict) = decide(owed, press(BACK), || 0);
        assert_eq!((owed, verdict), (0, Verdict::Pass));
        assert_eq!(decide(owed, release(BACK), || 0), (0, Verdict::Pass));
    }

    #[test]
    fn input_seam_made_never_matches_and_settles_nothing() {
        let own = |event: Event| Event { own: true, ..event };
        assert_eq!(decide(0, own(press(BACK)), || 1), (0, Verdict::Pass));
        let (owed, _) = decide(0, press(BACK), || 1);
        assert_eq!(decide(owed, own(release(BACK)), || 1), (owed, Verdict::Pass));
        assert_eq!(decide(owed, release(BACK), || 1), (0, Verdict::Swallow));
    }
}
