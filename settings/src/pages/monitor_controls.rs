//! Monitor controls: the settings a screen keeps itself. Empty for now.

use crate::panel::Panel;
use crate::theme::palette;
use crate::ui;
use gpui_kit::*;

pub fn render(_: &mut Panel, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    div()
        .flex()
        .flex_col()
        .gap(px(ui::SECTION_GAP))
        .child(ui::page_header("Monitor controls", "Settings the screen keeps itself, over DDC/CI", None, p, cx))
        .child(ui::note("Coming in a later build", None, p))
}
