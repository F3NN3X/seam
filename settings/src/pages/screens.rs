//! Screens: what Windows has set on each screen. Read only for now.

use crate::panel::Panel;
use crate::theme::palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::{self, Row, card, row, section};
use gpui_kit::component::Disableable;
use gpui_kit::*;
use seam::display::ScreenView;
use serde_json::json;

/// Load what Windows has set from the tray. The panel draws what it has until the answer comes.
pub fn refresh(panel: &Panel, cx: &mut Context<Panel>) {
    let Some(client) = panel.client.clone() else { return };
    let answer =
        cx.background_executor().spawn(async move { client.lock().ok()?.call("display.state", json!({})).ok() });
    cx.spawn(async move |this, cx| {
        let Some(value) = answer.await else { return };
        let Ok(screens) = serde_json::from_value::<Vec<ScreenView>>(value) else { return };
        let _ = this.update(cx, |panel, cx| {
            if panel.display != screens {
                panel.display = screens;
                cx.notify();
            }
        });
    })
    .detach();
}

/// The screen the page shows: the one picked, else the main one, else the first.
fn chosen(panel: &Panel) -> Option<usize> {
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

fn orientation(rotation: u32) -> &'static str {
    match rotation {
        90 => "Portrait",
        180 => "Landscape, flipped",
        270 => "Portrait, flipped",
        _ => "Landscape",
    }
}

fn size(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

/// What a row shows when Windows has nothing to say, as for a screen that's off.
const NONE: &str = "—";

fn value(text: impl Into<SharedString>, p: crate::theme::Palette) -> Div {
    text_style(div(), tokens::BODY).text_color(p.text_secondary).child(text.into())
}

fn display_rows(screen: &ScreenView, p: crate::theme::Palette) -> Vec<Row> {
    let resolution = screen.mode.map_or(NONE.to_string(), |m| size(m.width, m.height));
    let recommended = screen.recommended.map(|(w, h)| format!("Recommended is {}", size(w, h)).into());
    let rate = screen.mode.map_or(NONE.to_string(), |m| format!("{} Hz", m.hz));
    let turned = if screen.active { orientation(screen.rotation) } else { NONE };
    let scale = screen.scale.as_ref().map_or(NONE.to_string(), |s| format!("{}%", s.current));
    let scale_about = screen.scale.as_ref().map(|s| format!("Recommended is {}%", s.recommended).into());
    vec![
        row("Resolution", recommended, value(resolution, p), p),
        row("Refresh rate", None, value(rate, p), p),
        row("Orientation", None, value(turned, p), p),
        row("Scale", scale_about, value(scale, p), p),
        row("Use this screen", None, value(if screen.active { "On" } else { "Off" }, p), p),
    ]
}

fn color_rows(screen: &ScreenView, p: crate::theme::Palette) -> Vec<Row> {
    let hdr = match screen.hdr {
        Some(true) => "On",
        Some(false) => "Off",
        None if screen.active => "Not supported",
        None => NONE,
    };
    vec![row("HDR", None, value(hdr, p), p)]
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let at = chosen(panel);
    let number = at.map(|i| panel.display[i].number);
    let identify = ui::secondary("identify-screens", "Identify screens", cx).disabled(number.is_none()).on_click(
        cx.listener(move |panel, _, window, cx| {
            if let Some(number) = number {
                panel.command("screen.identify", json!({ "number": number }), window, cx);
            }
        }),
    );
    let header = ui::page_header("Screens", "What Windows sets on each screen", None, p, cx)
        .child(div().flex_none().child(identify));
    let body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    let Some(at) = at else {
        return body.child(ui::description("Start Seam to see the screens", p));
    };
    let labels: Vec<SharedString> = panel.display.iter().map(|s| chip(s).into()).collect();
    let view = cx.entity();
    let chips = ui::choice("screens-pick", "Screen", labels, None, at, window, cx, move |i, _, cx| {
        view.update(cx, |panel, cx| {
            panel.display_screen = panel.display.get(i).map(|s| s.id.clone());
            cx.notify();
        })
    });
    let screen = &panel.display[at];
    let column = |title: &'static str, rows: Vec<Row>| {
        div().flex().flex_col().flex_1().min_w_0().child(section(title, card(rows, p), p))
    };
    body.child(div().flex().child(chips)).child(
        div()
            .flex()
            .items_start()
            .gap(px(ui::SECTION_GAP))
            .child(column("Display", display_rows(screen, p)))
            .child(column("Color", color_rows(screen, p))),
    )
}
