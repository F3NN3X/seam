//! Jump's SwatchPicker: a row of 20 px discs for one colour of the preview, with None as the last
//! when the colour is optional. Its colours are its own, not the border swatches of `palette`.

use crate::theme::{Palette, palette};
use crate::ui;
use gpui_kit::component::Icon;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use seam::palette as colours;

/// What a disc stands for: the value kept in the config, and its name.
pub(super) struct Swatch {
    pub value: &'static str,
    pub title: &'static str,
}

pub(super) const ACCENT: &str = "accent";

/// The colours Jump offers, in the order of the discs.
pub(super) const JUMP: [Swatch; 8] = [
    Swatch { value: ACCENT, title: "Windows accent" },
    Swatch { value: "#0D57D2", title: "Blue" },
    Swatch { value: "#0344C0", title: "Deep blue" },
    Swatch { value: "#191970", title: "Midnight" },
    Swatch { value: "#222222", title: "Charcoal" },
    Swatch { value: "#000000", title: "Black" },
    Swatch { value: "#808080", title: "Grey" },
    Swatch { value: "#F2F2F2", title: "White" },
];

/// The disc a config value is on, or `None` when it is no colour of the set. A value that isn't
/// one stays in the config and has no disc chosen.
pub(super) fn disc_of(value: &str) -> Option<usize> {
    JUMP.iter().position(|s| s.value.eq_ignore_ascii_case(value))
}

/// What a colour disc is filled with.
fn fill(value: &str, p: Palette) -> Hsla {
    colours::parse_hex(value).map_or(p.surface_input, |hex| rgb(hex).into())
}

/// A colour too dark to stand out on a dark card, by its luma out of 255.
fn is_dark(value: &str) -> bool {
    colours::parse_hex(value).is_some_and(|hex| {
        let (r, g, b) = ((hex >> 16) & 0xFF, (hex >> 8) & 0xFF, hex & 0xFF);
        (299 * r + 587 * g + 114 * b) / 1000 < 0x40
    })
}

/// The disc a Left or Right press moves the choice to, from `from`, among `count`. None at the ends.
fn step(from: usize, count: usize, key: &str) -> Option<usize> {
    match key {
        "left" => from.checked_sub(1),
        "right" => Some(from + 1).filter(|&to| to < count),
        _ => None,
    }
}

/// The discs of one colour. `chosen` is its config value, or `None` for none; `optional` adds the
/// None disc. `pick` gets the value of the disc pressed, `None` for the None disc. They are a
/// radio group: Left and Right move the choice, and the focus with it.
#[allow(clippy::too_many_arguments)]
pub(super) fn picker(
    id: &'static str,
    title: &'static str,
    chosen: Option<&str>,
    optional: bool,
    window: &mut Window,
    cx: &mut App,
    pick: impl Fn(Option<&'static str>, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let p = palette(cx);
    let pick = std::rc::Rc::new(pick);
    let at = chosen.and_then(disc_of);
    let count = JUMP.len() + usize::from(optional);
    let handles: Vec<FocusHandle> = (0..count).map(|i| ui::item_focus((id, i), window, cx)).collect();
    let current = if chosen.is_none() && optional { Some(JUMP.len()) } else { at };
    let keys = {
        let pick = pick.clone();
        move |e: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            // From the disc with the focus, or the chosen one.
            let from = handles.iter().position(|h| h.is_focused(window)).or(current);
            let Some(to) = from.and_then(|from| step(from, count, e.keystroke.key.as_str())) else { return };
            pick(JUMP.get(to).map(|s| s.value), window, cx);
            handles[to].focus(window, cx);
            cx.stop_propagation();
        }
    };
    let mut row = div()
        .id(SharedString::from(format!("{id}-discs")))
        .flex()
        .items_center()
        .role(Role::RadioGroup)
        .aria_label(title)
        .on_key_down(keys);
    for i in 0..count {
        let swatch = JUMP.get(i);
        let name = swatch.map_or("None", |s| s.title);
        let selected = if swatch.is_some() { at == Some(i) } else { chosen.is_none() };
        let value = swatch.map(|s| s.value);
        let pick = pick.clone();
        let handler = move |window: &mut Window, cx: &mut App| pick(value, window, cx);
        // Windows' accent is a plain disc, with a check when it is the one chosen.
        // A dark colour gets a stronger edge, so it still reads as a disc on a dark card.
        let edge = if swatch.is_some_and(|s| is_dark(s.value)) { p.text_muted } else { p.hairline_strong };
        let disc = match swatch {
            Some(s) if s.value == ACCENT => div().bg(p.surface_input).when(selected, |d| {
                d.child(Icon::new(assets::IconName::Check).size(px(12.)).text_color(p.text_primary))
            }),
            Some(s) => div().bg(fill(s.value, p)),
            None => div().child(Icon::new(assets::IconName::Minus).size(px(12.)).text_color(p.text_muted)),
        };
        let disc =
            disc.flex().items_center().justify_center().size(px(20.)).rounded_full().border_1().border_color(edge);
        // The ring of the chosen disc is 2 px out from it, and takes the room of the gap to its
        // neighbour, so the discs stay 8 px apart.
        let slot = ui::selectable_ringed((id, i), format!("{title}: {name}"), selected, (14., 2.), window, cx, handler)
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_full()
            .border_2()
            .border_color(if selected { p.text_primary } else { transparent_black() })
            .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
            .child(disc);
        row = row.child(slot);
    }
    row
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it holds the kit's glob, whose `test` replaces the std attribute.
    use super::{ACCENT, JUMP, colours, disc_of, is_dark, step};

    #[test]
    fn only_the_darkest_colours_get_the_stronger_edge() {
        assert!(is_dark("#000000"));
        assert!(is_dark("#222222"));
        assert!(is_dark("#191970"));
        assert!(!is_dark("#808080"));
        assert!(!is_dark("#0D57D2"));
        assert!(!is_dark("#F2F2F2"));
        assert!(!is_dark("accent"));
    }

    #[test]
    fn left_and_right_move_one_disc_and_stop_at_the_ends() {
        assert_eq!(step(3, 9, "left"), Some(2));
        assert_eq!(step(3, 9, "right"), Some(4));
        assert_eq!(step(0, 9, "left"), None);
        assert_eq!(step(8, 9, "right"), None);
        assert_eq!(step(3, 9, "up"), None);
    }

    #[test]
    fn a_value_finds_its_disc_whatever_its_case() {
        assert_eq!(disc_of("accent"), Some(0));
        assert_eq!(disc_of("#0d57d2"), Some(1));
        assert_eq!(disc_of("#F2F2F2"), Some(7));
    }

    #[test]
    fn a_colour_outside_the_set_has_no_disc() {
        assert_eq!(disc_of("#123456"), None);
        assert_eq!(disc_of("amber"), None);
        assert_eq!(disc_of(""), None);
    }

    #[test]
    fn every_value_is_one_the_core_reads() {
        for s in &JUMP {
            assert!(s.value == ACCENT || colours::parse_hex(s.value).is_some(), "{}", s.title);
        }
    }
}
