//! The Quick panel card: which of the screen's controls the tray's quick panel shows under its brightness.

use super::{Read, change_prefs};
use crate::panel::Panel;
use crate::theme::palette;
use crate::theme::tokens;
use crate::ui::{Row, card, row, section};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::*;
use seam::display::vcp::{VCP_COLOR_TEMP, shown_codes};
use seam::display::{PrefsChange, ScreenPrefs, ScreenView, code_name};

/// The controls that can be picked: the named ones the page shows, in its order. Color temperature is
/// always in the quick panel when the screen lists it, so it isn't one to pick.
fn pickable(prefs: &ScreenPrefs, read: &Read) -> Vec<u8> {
    let mut codes = shown_codes(&read.caps, &prefs.extra_codes, prefs.brightness_code(), false);
    codes.retain(|c| *c != VCP_COLOR_TEMP);
    codes
}

/// What the picks become with `code` ticked or unticked. A code the screen stopped listing goes with it.
fn picked(prefs: &ScreenPrefs, code: u8, on: bool) -> Vec<u8> {
    let mut codes = prefs.quick_shown();
    codes.retain(|c| *c != code && *c != VCP_COLOR_TEMP);
    if on {
        codes.push(code);
    }
    codes
}

/// A Checkbox row for one control.
fn pick_row(screen: &ScreenView, prefs: &ScreenPrefs, code: u8, view: &Entity<Panel>) -> Row {
    let on = prefs.quick_codes.contains(&code) && prefs.quick_shown().contains(&code);
    let (view, key, prefs) = (view.clone(), screen.key.clone(), prefs.clone());
    let check = Checkbox::new(("quick-code", usize::from(code))).label(code_name(code)).checked(on).on_click(
        move |on, window, cx| {
            let change = PrefsChange { quick_codes: Some(picked(&prefs, code, *on)), ..PrefsChange::default() };
            let key = key.clone();
            view.update(cx, |panel, cx| change_prefs(panel, &key, change, window, cx, |_, _, _| {}));
        },
    );
    let row = div()
        .flex()
        .items_center()
        .min_h(px(tokens::SIZE_ROW))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(check);
    row.into_any_element().into()
}

/// The card, when the screen has controls with a name.
pub(super) fn section_for(
    screen: &ScreenView,
    prefs: &ScreenPrefs,
    read: &Read,
    view: &Entity<Panel>,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let codes = pickable(prefs, read);
    if codes.is_empty() {
        return None;
    }
    let p = palette(cx);
    let mut rows = vec![row("Show in the quick panel", Some("Brightness is always there".into()), div(), p)];
    rows.extend(codes.into_iter().map(|code| pick_row(screen, prefs, code, view)));
    Some(section("Quick panel", card(rows, p), p))
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::picked;
    use seam::display::ScreenPrefs;
    use std::collections::BTreeMap;

    fn prefs() -> ScreenPrefs {
        ScreenPrefs {
            caps: BTreeMap::from([(0x12, vec![]), (0x60, vec![0x0F, 0x11]), (0x87, vec![])]),
            quick_codes: vec![0x87, 0x14],
            ..ScreenPrefs::default()
        }
    }

    #[test]
    fn ticking_adds_a_control_and_unticking_takes_it_out() {
        assert_eq!(picked(&prefs(), 0x12, true), vec![0x87, 0x12]);
        assert_eq!(picked(&prefs(), 0x87, false), Vec::<u8>::new());
        // Ticking one that is ticked keeps it once.
        assert_eq!(picked(&prefs(), 0x87, true), vec![0x87]);
    }

    #[test]
    fn a_control_the_screen_no_longer_lists_is_dropped_by_the_next_change() {
        // 0x14 was ticked, and isn't listed now.
        assert_eq!(picked(&prefs(), 0x60, true), vec![0x87, 0x60]);
    }
}
