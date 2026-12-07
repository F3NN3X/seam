//! What a screen change decides without asking Windows: which refresh rate a new resolution
//! gets, how a turn swaps the size, where the screens sit once another is main, what a refusal
//! says. Pure, so it is tested without a screen.

/// The refresh rate a new resolution gets: the one asked for if the resolution offers it, else
/// the highest it offers. With nothing offered, the one asked for.
pub fn pick_rate(wanted: u32, offered: &[u32]) -> u32 {
    if offered.contains(&wanted) { wanted } else { offered.iter().copied().max().unwrap_or(wanted) }
}

/// The size after turning from `from` to `to` degrees: width and height swap when one is a
/// landscape and the other a portrait.
pub fn turned_size(from: u32, to: u32, (width, height): (u32, u32)) -> (u32, u32) {
    if (from / 90 + to / 90) % 2 == 1 { (height, width) } else { (width, height) }
}

/// A size as the driver lists it. The page can name a turned screen's size the other way round
/// from GDI (3440 × 1440 for a screen GDI lists as 1440 × 3440), and GDI refuses the size it
/// doesn't list, so it is turned when only the other way is listed.
pub fn as_listed((width, height): (u32, u32), listed: impl Fn((u32, u32)) -> bool) -> (u32, u32) {
    if !listed((width, height)) && listed((height, width)) { (height, width) } else { (width, height) }
}

/// A source's position once the screen at `origin` is main: Windows takes the screen at 0,0 as
/// main, so every screen moves by the same amount.
pub fn after_main(position: (i32, i32), origin: (i32, i32)) -> (i32, i32) {
    (position.0 - origin.0, position.1 - origin.1)
}

/// How a revert puts the screens back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    /// As the configuration taken before the change has them.
    Captured,
    /// As Windows has them saved: a screen was plugged in or taken out since the change, and the
    /// configuration taken before it would turn a new screen off, or fail on one that is gone.
    Saved,
}

/// The way back, from the screens connected when the change was made and now, in any order. When
/// either isn't known, the configuration taken before is tried.
pub fn way_back<T: Ord + Clone>(then: Option<&[T]>, now: Option<&[T]>) -> Back {
    let sorted = |list: &[T]| {
        let mut list = list.to_vec();
        list.sort();
        list.dedup();
        list
    };
    match (then, now) {
        (Some(then), Some(now)) if sorted(then) != sorted(now) => Back::Saved,
        _ => Back::Captured,
    }
}

/// Turning a screen off is refused when it is the only one in use.
pub fn can_turn_off(in_use: usize) -> Result<(), &'static str> {
    if in_use <= 1 { Err("Seam can't turn off the last screen") } else { Ok(()) }
}

/// What `ChangeDisplaySettingsEx` returned, in words. 0 is success.
pub fn change_error(code: i32) -> String {
    match code {
        1 => "Windows needs a restart for that setting".into(),
        -2 => "This screen doesn't support that mode".into(),
        -3 => "Windows couldn't save that setting".into(),
        -6 => "Windows can't change one screen of a pair that shows the same picture".into(),
        _ => format!("Windows refused the change (code {code})"),
    }
}

/// What `SetDisplayConfig` or `DisplayConfigSetDeviceInfo` returned, in words.
pub fn config_error(code: u32) -> String {
    match code {
        5 => "Windows says Seam isn't allowed to change the screens".into(),
        50 => "This screen doesn't support that".into(),
        87 | 1610 => "Windows doesn't accept that arrangement of screens".into(),
        1167 => "That screen is no longer connected".into(),
        _ => format!("Windows refused the change (code {code})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_the_new_resolution_lacks_becomes_its_highest() {
        assert_eq!(pick_rate(144, &[240, 144, 60]), 144);
        assert_eq!(pick_rate(240, &[60, 30]), 60);
        assert_eq!(pick_rate(75, &[30, 60, 50]), 60);
        assert_eq!(pick_rate(75, &[]), 75);
    }

    #[test]
    fn turning_between_landscape_and_portrait_swaps_the_size() {
        assert_eq!(turned_size(0, 90, (1920, 1080)), (1080, 1920));
        assert_eq!(turned_size(90, 0, (1080, 1920)), (1920, 1080));
        assert_eq!(turned_size(0, 180, (1920, 1080)), (1920, 1080));
        assert_eq!(turned_size(90, 270, (1080, 1920)), (1080, 1920));
        assert_eq!(turned_size(180, 270, (1920, 1080)), (1080, 1920));
        assert_eq!(turned_size(0, 0, (1920, 1080)), (1920, 1080));
    }

    #[test]
    fn a_new_main_screen_sits_at_the_origin_and_the_others_keep_their_distance() {
        let screens = [(0, 0), (3840, 0), (-1920, 200)];
        let origin = screens[1];
        let moved: Vec<_> = screens.iter().map(|&s| after_main(s, origin)).collect();
        assert_eq!(moved, vec![(-3840, 0), (0, 0), (-5760, 200)]);
    }

    #[test]
    fn the_last_screen_in_use_stays_on() {
        assert_eq!(can_turn_off(1), Err("Seam can't turn off the last screen"));
        assert_eq!(can_turn_off(0), Err("Seam can't turn off the last screen"));
        assert_eq!(can_turn_off(2), Ok(()));
    }

    #[test]
    fn a_revert_after_a_screen_came_or_went_puts_back_what_windows_saved() {
        let (a, b, c) = ((1, 10), (1, 11), (2, 10));
        assert_eq!(way_back(Some(&[a, b]), Some(&[b, a])), Back::Captured);
        // Plugged in, and taken out.
        assert_eq!(way_back(Some(&[a, b]), Some(&[a, b, c])), Back::Saved);
        assert_eq!(way_back(Some(&[a, b]), Some(&[a])), Back::Saved);
        // An adapter that came back under another id is a screen that came and went.
        assert_eq!(way_back(Some(&[a, b]), Some(&[a, c])), Back::Saved);
        // A path listed twice is still one screen.
        assert_eq!(way_back(Some(&[a, a, b]), Some(&[a, b])), Back::Captured);
        // Not known, the capture is tried.
        assert_eq!(way_back(None, Some(&[a])), Back::Captured);
        assert_eq!(way_back(Some(&[a]), None), Back::Captured);
    }

    #[test]
    fn refusals_are_plain_words() {
        assert_eq!(change_error(-2), "This screen doesn't support that mode");
        assert_eq!(change_error(-1), "Windows refused the change (code -1)");
        assert_eq!(config_error(87), "Windows doesn't accept that arrangement of screens");
        assert_eq!(config_error(9999), "Windows refused the change (code 9999)");
    }

    #[test]
    fn a_size_is_turned_only_when_the_driver_lists_it_the_other_way() {
        let gdi = [(1440, 3440), (1440, 2560)];
        let listed = |size| gdi.contains(&size);
        assert_eq!(as_listed((3440, 1440), listed), (1440, 3440));
        assert_eq!(as_listed((1440, 3440), listed), (1440, 3440));
        assert_eq!(as_listed((1920, 1080), listed), (1920, 1080));
    }
}
