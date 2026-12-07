//! A Select: one value out of a list. A feature that can be off has Off or None as its first option.

use crate::theme::palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::dot;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;

/// An option of a Select, with a small colour dot when it stands for a colour.
#[derive(Clone)]
pub struct Choice {
    key: String,
    label: SharedString,
    dot: Option<Hsla>,
    /// Shown in muted text, for a value that no longer stands for anything on offer.
    muted: bool,
    /// Shown as the value only, never offered in the menu.
    unlisted: bool,
    /// Offered, greyed out, and can't be picked.
    disabled: bool,
}

/// A menu with more options than this scrolls, and opens at the chosen one.
const SCROLLS_PAST: usize = 16;
/// How many frames a scrolling menu is asked for as it opens, and how far apart.
const SCROLL_FRAMES: u32 = 6;
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);
/// How tall a scrolling menu is.
const MENU_HEIGHT: f32 = 320.;

impl Choice {
    pub fn new(key: impl Into<String>, label: impl Into<SharedString>) -> Choice {
        Choice { key: key.into(), label: label.into(), dot: None, muted: false, unlisted: false, disabled: false }
    }

    pub fn dot(self, colour: Option<Hsla>) -> Choice {
        Choice { dot: colour, ..self }
    }

    pub fn muted(self) -> Choice {
        Choice { muted: true, ..self }
    }

    /// The value while it is the one chosen, and not in the menu to pick again.
    pub fn unlisted(self) -> Choice {
        Choice { unlisted: true, ..self }
    }

    /// Listed but not pickable, such as a time another step already has.
    pub fn disabled(self) -> Choice {
        Choice { disabled: true, ..self }
    }
}

/// The Select: the chosen option on a button, and the options in a menu under it. `pick` gets the
/// key of the option chosen.
pub fn select(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    options: Vec<Choice>,
    selected: &str,
    width: f32,
    cx: &App,
    pick: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let p = palette(cx);
    let current = options.iter().find(|c| c.key == selected);
    let shown = current.map(|c| c.label.clone()).unwrap_or_default();
    let face = div()
        .flex()
        .items_center()
        .gap(px(tokens::SPACE_8))
        .children(current.and_then(|c| c.dot).map(|colour| dot(colour, true)))
        .child(
            text_style(div(), tokens::LABEL)
                .when(current.is_some_and(|c| c.muted), |d| d.text_color(p.text_muted))
                .child(shown.clone()),
        );
    let (pick, selected) = (Rc::new(pick), selected.to_string());
    Button::new(id)
        .secondary()
        .border_1()
        .border_color(p.hairline)
        .rounded(px(tokens::RADIUS_8))
        .dropdown_caret(true)
        .accessibility_label(format!("{}: {shown}", label.into()))
        .w(px(width))
        .child(face)
        .dropdown_menu(move |mut menu, window, cx| {
            for choice in options.iter().filter(|c| !c.unlisted) {
                let (pick, key) = (pick.clone(), choice.key.clone());
                let item = match choice.dot {
                    Some(colour) => {
                        let text = choice.label.clone();
                        PopupMenuItem::element(move |_, _| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(tokens::SPACE_8))
                                .child(dot(colour, true))
                                .child(text.clone())
                        })
                    }
                    None => PopupMenuItem::new(choice.label.clone()),
                };
                let item = item.checked(choice.key == selected).disabled(choice.disabled);
                menu = menu.item(item.on_click(move |_, window, cx| pick(&key, window, cx)));
            }
            if options.iter().filter(|c| !c.unlisted).count() > SCROLLS_PAST {
                menu = menu.scrollable(true).max_h(px(MENU_HEIGHT));
                scroll_to_chosen(window, cx);
            }
            menu
        })
        .into_any_element()
}

/// The menu scrolls to its chosen item over its first few frames, which it asks for by notifying itself while it
/// draws. A notify made while drawing asks for no frame, so the menu would stay at the top until the pointer
/// moved: ask for them from outside the draw.
fn scroll_to_chosen(window: &mut Window, cx: &mut Context<PopupMenu>) {
    cx.spawn_in(window, async move |menu, cx| {
        for _ in 0..SCROLL_FRAMES {
            cx.background_executor().timer(FRAME).await;
            if menu.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
}
