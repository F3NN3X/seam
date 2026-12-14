//! The Pointer card: the remap switch, edge resistance, wrap, and the options behind "More pointer
//! options".

use super::*;
use crate::pages::shortcuts::shortcut_row;
use crate::ui::Choice;

/// The rows "More pointer options" opens, and its key.
const MORE: &str = "More pointer options";
const HIDDEN: [&str; 2] = ["Glued edge push", "Type measurements in Line Up"];
const NEEDS_REMAP: &str = "Needs Remap pointer at borders";
const WRAP: &str = "Wrap the pointer at the edges of the desk";
const NEEDS_WRAP: &str = "Needs Wrap the pointer at the edges of the desk";
/// The slot of the wrap shortcut's row, as on Shortcuts.
const SHORTCUT_SLOT: usize = 958;
/// The width of the two wrap Selects.
const WIDTH: f32 = 168.;
/// Config value and label of each way "Wrap" offers.
const WAYS: [(&str, &str); 3] =
    [("both", "Both ways"), ("left_right", "Left and right only"), ("up_down", "Up and down only")];
/// Config value and label of each key "Only while holding" offers.
const KEYS: [(&str, &str); 3] = [("none", "None"), ("ctrl", "Ctrl"), ("shift", "Shift")];

/// The wrap switch and the two choices under it, which wait for it. Like the rest of the
/// card, they wait for the remap.
fn wrap_rows(panel: &Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> [Row; 3] {
    let view = cx.entity();
    let remap = panel.config.enabled;
    let wrap = &panel.config.pointer.wrap;
    let toggle = switch("pointer-wrap", WRAP, wrap.on, window, cx, {
        let view = view.clone();
        move |on, window, cx| {
            if remap {
                view.update(cx, |panel, cx| panel.patch(json!({ "pointer": { "wrap": { "on": on } } }), window, cx));
            }
        }
    });
    let why = if !remap { Some(NEEDS_REMAP) } else { (!wrap.on).then_some(NEEDS_WRAP) };
    // A value the config holds that the menu doesn't know reads as the first one.
    let pick = |field: &'static str, title: &'static str, options: &[(&'static str, &'static str)], value: &str| {
        let selected = options.iter().find(|(k, _)| *k == value).map_or(options[0].0, |(k, _)| *k);
        let choices = options.iter().map(|(k, l)| Choice::new(*k, *l)).collect();
        let view = view.clone();
        let id = SharedString::from(format!("pointer-wrap-{field}"));
        let select = ui::select(id, title, choices, selected, WIDTH, cx, move |key, window, cx| {
            if why.is_none() {
                let patch = json!({ "pointer": { "wrap": { field: key } } });
                view.update(cx, |panel, cx| panel.patch(patch, window, cx));
            }
        });
        ui::dimmed(row(title, None, select, p), SharedString::from(format!("pointer-wrap-{field}-off")), why)
    };
    let ways = pick("ways", "Wrap", &WAYS, &wrap.ways);
    let hold = pick("hold", "Only while holding", &KEYS, &wrap.hold);
    let about = "Move off one edge to come in at the opposite one, at the same place";
    [
        ui::dimmed(row(WRAP, Some(about.into()), toggle, p), "pointer-wrap-off", (!remap).then_some(NEEDS_REMAP)),
        ways,
        hold,
    ]
}

/// Ask the tray to set Windows' Hide pointer while typing, then show what Windows kept.
fn set_hide_typing(panel: &mut Panel, on: bool, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("hide_pointer_typing.set", json!({ "on": on }), window, cx, |panel, result, window, cx| {
        panel.hide_typing = seam::pointer_hide::read() == Some(true);
        if let Err(e) = result {
            window.push_notification(refusal("Hide pointer while typing not set", &error_text(&e)), cx);
        }
        cx.notify();
    });
}

/// The Pointer card.
pub(super) fn card_of(panel: &mut Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Card {
    let open = panel.disclosure_open(MORE, &HIDDEN);
    let view = cx.entity();
    let on = panel.config.enabled;
    let remap = switch("remap", "Remap pointer at borders", on, window, cx, {
        let view = view.clone();
        move |on, window, cx| view.update(cx, |panel, cx| panel.patch(json!({ "enabled": on }), window, cx))
    });
    let measure = switch("lineup-measure", "Type measurements in Line Up", panel.config.lineup_measure, window, cx, {
        let view = view.clone();
        move |on, window, cx| {
            view.update(cx, |panel, cx| panel.patch(json!({ "lineup_measure": on }), window, cx));
        }
    });
    let also_align =
        switch("align-arrangement", "Also align Windows arrangement", panel.config.align_arrangement, window, cx, {
            let view = view.clone();
            move |on, window, cx| {
                view.update(cx, |panel, cx| panel.patch(json!({ "align_arrangement": on }), window, cx));
            }
        });
    let hide_typing = switch("hide-pointer-typing", "Hide pointer while typing", panel.hide_typing, window, cx, {
        let view = view.clone();
        move |on, window, cx| view.update(cx, |panel, cx| set_hide_typing(panel, on, window, cx))
    });
    // The sliders follow the settings when something else changed them.
    let pointer_cfg = &panel.config.pointer;
    let resistance = pointer_cfg.edge_resistance_px.min(MAX_EDGE_RESISTANCE_PX);
    let push = pointer_cfg.glue_push_px.min(MAX_GLUE_PUSH_PX);
    for (state, value) in [(&panel.edge_resistance, resistance), (&panel.glue_push, push)] {
        if state.read(cx).value().end() != value as f32 {
            state.update(cx, |state, cx| state.set_value(value as f32, window, cx));
        }
    }
    let why = (!on).then_some(NEEDS_REMAP);
    let resistance_value = if resistance == 0 { "Off".into() } else { format!("{resistance} px") };
    let mut rows = vec![
        row("Remap pointer at borders", Some("Cross where the screens physically meet".into()), remap, p),
        ui::dimmed(
            ui::row(
                "Edge resistance",
                Some(
                    "Push this far past a screen's edge before the pointer crosses, so you can grab a window's edge \
                     there. 0 is off"
                        .into(),
                ),
                ui::slider_with_value(&panel.edge_resistance, resistance_value, on, "Edge resistance", p),
                p,
            ),
            "edge-resistance-off",
            why,
        ),
    ];
    rows.extend(wrap_rows(panel, p, window, cx));
    let keys = panel.config.hotkeys.pointer_wrap.as_ref();
    rows.push(shortcut_row(
        panel,
        "Turn pointer wrap on or off".into(),
        "pointer_wrap".into(),
        keys,
        (SHORTCUT_SLOT, None),
        cx,
    ));
    rows.extend([
        row("Also align Windows arrangement", Some("Move screens in Display settings to match".into()), also_align, p),
        row(
            "Hide pointer while typing",
            Some("Windows' own setting, so apps can change it too".into()),
            hide_typing,
            p,
        ),
        ui::disclosure_row(
            "more-pointer-options",
            MORE,
            "Glued edge push and typing measurements in Line Up",
            open,
            window,
            cx,
            {
                let view = view;
                move |_, cx| {
                    view.update(cx, |panel, cx| {
                        panel.toggle_disclosure(MORE);
                        cx.notify();
                    })
                }
            },
        ),
    ]);
    if open {
        rows.push(ui::dimmed(
            ui::row(
                "Glued edge push",
                Some(
                    "How far to push past a glued edge before the pointer crosses. An auto-hide taskbar there shows \
                     while you push"
                        .into(),
                ),
                ui::slider_with_value(&panel.glue_push, format!("{push} px"), on, "Glued edge push", p),
                p,
            ),
            "glue-push-off",
            why,
        ));
        rows.push(row(
            "Type measurements in Line Up",
            Some("Adds a field to type how far the screens are offset, in cm".into()),
            measure,
            p,
        ));
    }
    card(rows, p)
}
