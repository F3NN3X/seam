//! Color profiles: which profile Windows uses on a screen. Empty for now.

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
        .child(ui::page_header(
            "Color profiles",
            "Windows uses the default profile to show colors on a screen",
            None,
            p,
            cx,
        ))
        .child(ui::note("Coming in a later build", None, p))
}
