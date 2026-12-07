//! The chips at the top of Screens and Monitor controls, which pick the screen the page shows.

use crate::panel::Panel;
use crate::ui;
use gpui_kit::*;
use seam::display::ScreenView;

/// The screen the page shows: the one picked, else the main one, else the first.
pub fn chosen(panel: &Panel) -> Option<usize> {
    let picked = panel.display_screen.as_ref().and_then(|id| panel.display.iter().position(|s| &s.id == id));
    picked.or_else(|| panel.display.iter().position(|s| s.primary)).or(if panel.display.is_empty() {
        None
    } else {
        Some(0)
    })
}

/// "1 PG32UCDM, main", "3 LG TV, off".
fn chip(screen: &ScreenView) -> String {
    let note = if !screen.active {
        ", off"
    } else if screen.primary {
        ", main"
    } else {
        ""
    };
    format!("{} {}{note}", screen.number, screen.name)
}

/// One chip for each screen, with the one at `at` picked. `picked` runs after another is chosen.
pub fn chips(
    id: &'static str,
    panel: &Panel,
    at: usize,
    picked: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Div {
    let labels: Vec<SharedString> = panel.display.iter().map(|s| chip(s).into()).collect();
    let view = cx.entity();
    let chips = ui::choice(id, "Screen", labels, None, at, window, cx, move |i, window, cx| {
        view.update(cx, |panel, cx| {
            panel.display_screen = panel.display.get(i).map(|s| s.id.clone());
            picked(panel, window, cx);
            cx.notify();
        })
    });
    div().flex().child(chips)
}
