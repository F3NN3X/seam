//! Screens: what Windows has set on each screen, and the controls to change it. A change that
//! can leave a screen black waits to be kept, and the tray puts it back after 15 s.

use super::color_profiles;
use super::levels::{self, BRIGHTNESS};
use super::monitor_controls;
use super::screen_chips::{chips, chosen};

pub mod presets;
use super::screen_history;
use crate::panel::{Page, Panel, error_text, refusal};
use crate::theme::palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::{self, Choice, Row, card, row, section};
use gpui_kit::component::dialog::{Dialog, DialogFooter};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Disableable, WindowExt};
use gpui_kit::*;
use seam::display::color::{ColorList, ProfileView};
use seam::display::edid;
use seam::display::{BrightnessState, DisplayState, How, ScreenView, seconds_left};
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Load what Windows has set from the tray. The panel draws what it has until the answer comes.
pub fn refresh(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let Some(client) = panel.client.clone() else { return };
    let asked = panel.display_seq;
    let answer =
        cx.background_executor().spawn(async move { client.lock().ok()?.call("display.state", json!({})).ok() });
    cx.spawn_in(window, async move |this, cx| {
        let Some(value) = answer.await else { return };
        let Ok(state) = serde_json::from_value::<DisplayState>(value) else { return };
        let _ = this.update_in(cx, |panel, window, cx| {
            // An answer to a question asked before the user kept or undid the change is out of date.
            if panel.display_seq == asked {
                learn(panel, state, window, cx);
            }
        });
    })
    .detach();
}

/// Load each screen's brightness. The tray reads it off the screens, which takes a moment.
pub fn refresh_brightness(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("brightness.get", json!({}), window, cx, |panel, result, _, cx| {
        let Some(state) = result.ok().and_then(|v| serde_json::from_value::<BrightnessState>(v).ok()) else { return };
        for view in &state.screens {
            if let Some(level) = view.level {
                panel.levels.read((view.id.clone(), BRIGHTNESS), level);
            }
        }
        if panel.brightness != state.screens {
            panel.brightness = state.screens;
        }
        cx.notify();
    });
}

/// Take what the tray says: the screens, and whether a change is waiting to be kept, which the
/// Keep dialog follows.
fn learn(panel: &mut Panel, state: DisplayState, window: &mut Window, cx: &mut Context<Panel>) {
    // A second short of what the tray says: its count is rounded up and the answer took a while.
    let waiting = state.pending.map(|p| Instant::now() + Duration::from_secs(p.seconds_left.saturating_sub(1).into()));
    // A screen plugged in or out has no brightness yet, or none any more.
    let ids = |screens: &[ScreenView]| screens.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
    if panel.page == Page::Screens && !panel.display.is_empty() && ids(&panel.display) != ids(&state.screens) {
        refresh_brightness(panel, window, cx);
    }
    let changed = panel.display != state.screens || waiting.is_some() != panel.display_until.is_some();
    panel.display = state.screens;
    panel.display_until = waiting;
    match (waiting.is_some(), panel.display_keep.is_some()) {
        (true, false) => open_keep(panel, window, cx),
        (false, true) => close_keep(panel, window, cx),
        _ => {}
    }
    if panel.page == Page::MonitorControls {
        monitor_controls::ensure(panel, window, cx);
    }
    if matches!(panel.page, Page::Screens | Page::ColorProfiles) {
        color_profiles::ensure(panel, window, cx);
    }
    if panel.page == Page::Screens {
        screen_history::refresh(panel, window, cx);
    }
    if changed {
        cx.notify();
    }
}

/// Ask the tray for one change to a screen. `said` is what to tell the user when it is made and
/// can be undone, which is a change that doesn't wait to be kept (not HDR, which does).
fn change(
    panel: &Panel,
    id: &str,
    mut what: Value,
    said: Option<String>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    what["id"] = json!(id);
    panel.call("display.set", what, window, cx, move |panel, result, window, cx| match result {
        Ok(_) => {
            refresh(panel, window, cx);
            if let Some(said) = said {
                let undo = |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
                    panel.command("display.undo", json!({}), window, cx)
                };
                panel.offer_undo(said, undo, window, cx);
            }
        }
        Err(e) => window.push_notification(refusal("Screen not changed", &error_text(&e)), cx),
    });
}

/// Show the Keep dialog, and redraw it each second so its count follows the clock.
fn open_keep(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let answered = Rc::new(Cell::new(false));
    panel.display_keep = Some(answered.clone());
    let view = cx.entity().downgrade();
    window.open_dialog(cx, move |dialog, _, cx| keep_dialog(dialog, &view, &answered, cx));
    cx.spawn_in(window, async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let open = this.update_in(cx, |panel, window, _| {
                window.refresh();
                panel.display_keep.is_some()
            });
            if !open.unwrap_or(false) {
                break;
            }
        }
    })
    .detach();
}

/// The change is no longer waiting. The tray says what became of it in `display.outcome`.
fn close_keep(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let Some(answered) = panel.display_keep.take() else { return };
    if !answered.replace(true) {
        window.close_dialog(cx);
    }
}

/// What the tray did with a change that was waiting: the toast for a revert it made by itself,
/// and for one it couldn't make.
pub fn outcome(data: &Value, window: &mut Window, cx: &mut Context<Panel>) {
    let by_timeout = data["by"].as_str() == Some("timeout");
    match data["outcome"].as_str() {
        Some("reverted") if by_timeout => {
            window.push_notification(Notification::new().message("Put the previous display settings back"), cx);
        }
        Some("revert_failed") if by_timeout && data["last"].as_bool() == Some(true) => {
            let reason = data["reason"].as_str().unwrap_or("Windows didn't say why");
            window.push_notification(refusal("Seam couldn't put the previous display settings back", reason), cx);
        }
        _ => {}
    }
}

/// Keep or undo the change, once. `close` is false when the dialog is already closing.
fn answer(
    view: &WeakEntity<Panel>,
    answered: &Rc<Cell<bool>>,
    keep: bool,
    close: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if answered.replace(true) {
        return;
    }
    if keep {
        // Closes when the tray has saved it. If it couldn't, the dialog stays and says why.
        let answered = answered.clone();
        let _ = view.update(cx, |panel, cx| {
            panel.call("display.keep", json!({}), window, cx, move |panel, result, window, cx| match result {
                Ok(_) => {
                    panel.display_seq += 1;
                    panel.display_keep = None;
                    panel.display_until = None;
                    window.close_dialog(cx);
                    refresh(panel, window, cx);
                }
                Err(e) => {
                    answered.set(false);
                    // The tray put the screens back meanwhile: nothing is left to keep.
                    if panel.display_keep.is_none() {
                        window.close_dialog(cx);
                    }
                    window.push_notification(refusal("Changes not kept", &error_text(&e)), cx);
                    refresh(panel, window, cx);
                }
            });
        });
        return;
    }
    let _ = view.update(cx, |panel, cx| {
        panel.display_seq += 1;
        panel.display_keep = None;
        panel.display_until = None;
        panel.call("display.revert", json!({}), window, cx, |panel, result, window, cx| {
            if let Err(e) = result {
                window.push_notification(refusal("Seam can't do that", &error_text(&e)), cx);
            }
            refresh(panel, window, cx);
        });
    });
    if close {
        window.close_dialog(cx);
    }
}

fn keep_dialog(dialog: Dialog, view: &WeakEntity<Panel>, answered: &Rc<Cell<bool>>, cx: &mut App) -> Dialog {
    let p = palette(cx);
    let left = view
        .upgrade()
        .and_then(|panel| panel.read(cx).display_until)
        .map_or(0, |until| seconds_left(until.saturating_duration_since(Instant::now())));
    let (undo_view, undo_answered) = (view.clone(), answered.clone());
    let undo = ui::secondary("display-undo", "Undo changes", cx)
        .on_click(move |_, window, cx| answer(&undo_view, &undo_answered, false, true, window, cx));
    let (keep_view, keep_answered) = (view.clone(), answered.clone());
    let keep = ui::primary("display-keep", "Keep changes")
        .on_click(move |_, window, cx| answer(&keep_view, &keep_answered, true, true, window, cx));
    // Esc, like Undo changes, puts the screens back: it is the safe answer.
    let (esc_view, esc_answered) = (view.clone(), answered.clone());
    dialog
        .w(px(420.))
        .title("Keep these display settings?")
        .overlay_closable(false)
        .child(
            text_style(div(), tokens::BODY)
                .text_color(p.text_secondary)
                .child(format!("Seam puts the previous settings back in {left} s")),
        )
        .footer(DialogFooter::new().child(undo).child(keep))
        .on_close(move |_, window, cx| answer(&esc_view, &esc_answered, false, false, window, cx))
}

pub(super) fn orientation(rotation: u32) -> &'static str {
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
/// The Select width the Workspaces table uses, so a row's second line keeps one line.
const SELECT_WIDTH: f32 = 168.;

fn value(text: impl Into<SharedString>, p: crate::theme::Palette) -> Div {
    text_style(div(), tokens::BODY).text_color(p.text_secondary).child(text.into())
}

/// A Select of `options`, which sends `send(key)` to the tray as one change to the screen.
#[allow(clippy::too_many_arguments)]
fn pick_row(
    id: &'static str,
    label: &'static str,
    options: Vec<Choice>,
    selected: &str,
    (screen, view): (&ScreenView, &Entity<Panel>),
    send: impl Fn(&str) -> Option<Value> + 'static,
    cx: &App,
) -> AnyElement {
    let (view, screen) = (view.clone(), screen.id.clone());
    ui::select(id, label, options, selected, SELECT_WIDTH, cx, move |key, window, cx| {
        let Some(what) = send(key) else { return };
        let id = screen.clone();
        view.update(cx, |panel, cx| change(panel, &id, what, None, window, cx));
    })
}

fn display_rows(
    screen: &ScreenView,
    only: bool,
    view: &Entity<Panel>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Row> {
    let p = palette(cx);
    let id = screen.id.clone();
    let on = {
        let (view, id) = (view.clone(), id.clone());
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            if !only {
                view.update(cx, |panel, cx| change(panel, &id, json!({ "active": on }), None, window, cx));
            }
        };
        let switch = ui::switch("screen-active", "Use this screen", screen.active, window, cx, toggle);
        let about = if only {
            Some("This is the only screen in use".into())
        } else if screen.active {
            None
        } else {
            Some("Turn it on to change its settings".into())
        };
        let use_row = row("Use this screen", about, switch, p);
        match only {
            true => ui::dimmed(use_row, "screen-active-only", Some("This is the only screen in use")),
            false => use_row,
        }
    };
    let Some(mode) = screen.mode.filter(|_| screen.active) else { return vec![on] };
    let recommended = screen.recommended.map(|(w, h)| format!("Recommended is {}", size(w, h)).into());
    let sizes: Vec<Choice> = screen
        .resolutions
        .iter()
        .map(|r| Choice::new(format!("{}x{}", r.width, r.height), size(r.width, r.height)))
        .collect();
    let resolution = pick_row(
        "screen-resolution",
        "Resolution",
        sizes,
        &format!("{}x{}", mode.width, mode.height),
        (screen, view),
        move |key| {
            let (width, height) = key.split_once('x')?;
            Some(
                json!({ "mode": { "width": width.parse::<u32>().ok()?, "height": height.parse::<u32>().ok()?, "hz": mode.hz } }),
            )
        },
        cx,
    );
    let rates: Vec<Choice> = screen
        .resolutions
        .iter()
        .find(|r| (r.width, r.height) == (mode.width, mode.height))
        .map(|r| r.rates.iter().map(|hz| Choice::new(hz.to_string(), format!("{hz} Hz"))).collect())
        .unwrap_or_default();
    let rate = pick_row(
        "screen-rate",
        "Refresh rate",
        rates,
        &mode.hz.to_string(),
        (screen, view),
        move |key| {
            let hz = key.parse::<u32>().ok()?;
            Some(json!({ "mode": { "width": mode.width, "height": mode.height, "hz": hz } }))
        },
        cx,
    );
    let turns: Vec<Choice> = [0, 90, 180, 270].map(|d| Choice::new(d.to_string(), orientation(d))).into();
    let turned = pick_row(
        "screen-orientation",
        "Orientation",
        turns,
        &screen.rotation.to_string(),
        (screen, view),
        |key| Some(json!({ "rotation": key.parse::<u32>().ok()? })),
        cx,
    );
    let (scale, scale_about) = match &screen.scale {
        Some(s) => {
            let steps: Vec<Choice> =
                s.offered.iter().map(|pct| Choice::new(pct.to_string(), format!("{pct}%"))).collect();
            let (view, id) = (view.clone(), id.clone());
            let scale = ui::select(
                "screen-scale",
                "Scale",
                steps,
                &s.current.to_string(),
                SELECT_WIDTH,
                cx,
                move |key, window, cx| {
                    let Some(pct) = key.parse::<u32>().ok() else { return };
                    let id = id.clone();
                    view.update(cx, |panel, cx| {
                        change(panel, &id, json!({ "scale": pct }), Some(format!("Set scale to {pct}%")), window, cx)
                    });
                },
            );
            (scale, Some(format!("Recommended is {}%", s.recommended).into()))
        }
        None => (value(NONE, p).into_any_element(), None),
    };
    let main = if screen.primary {
        value("This is your main screen", p).into_any_element()
    } else {
        let (view, id, number) = (view.clone(), id.clone(), screen.number);
        ui::secondary("screen-make-main", "Make this my main screen", cx)
            .on_click(move |_, window, cx| {
                let id = id.clone();
                view.update(cx, |panel, cx| {
                    let said = Some(format!("Made screen {number} your main screen"));
                    change(panel, &id, json!({ "primary": true }), said, window, cx)
                });
            })
            .into_any_element()
    };
    vec![
        row("Resolution", recommended, resolution, p),
        row("Refresh rate", None, rate, p),
        row("Orientation", None, turned, p),
        row("Scale", scale_about, scale, p),
        on,
        row("Main screen", None, main, p),
    ]
}

fn color_rows(
    screen: &ScreenView,
    colors: Option<&ColorList>,
    view: &Entity<Panel>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Row> {
    let p = palette(cx);
    let control = match screen.hdr {
        Some(now) => {
            let (view, id) = (view.clone(), screen.id.clone());
            let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
                let id = id.clone();
                view.update(cx, |panel, cx| change(panel, &id, json!({ "hdr": on }), None, window, cx));
            };
            ui::switch("screen-hdr", "HDR", now, window, cx, toggle).into_any_element()
        }
        None => value("Not supported", p).into_any_element(),
    };
    let profiles: Vec<&ProfileView> =
        colors.map(|c| c.profiles.iter().filter(|p| !p.hdr).collect()).unwrap_or_default();
    let profile = if profiles.is_empty() {
        value("Windows default", p).into_any_element()
    } else {
        let mut options: Vec<Choice> = profiles.iter().map(|p| Choice::new(p.file.clone(), p.name.clone())).collect();
        options.push(Choice::new("", "Windows default").unlisted());
        let now = profiles.iter().find(|p| p.default).map_or("", |p| p.file.as_str());
        let (view, id) = (view.clone(), screen.id.clone());
        ui::select("screen-color-profile", "Color profile", options, now, SELECT_WIDTH, cx, move |key, window, cx| {
            let id = id.clone();
            view.update(cx, |panel, cx| color_profiles::make_default(panel, &id, key, false, window, cx));
        })
    };
    vec![
        row("HDR", None, control, p),
        row("Color profile", Some("Add and manage profiles in Color profiles".into()), profile, p),
    ]
}

/// The key of the Details disclosure.
const DETAILS: &str = "Details";

/// The "Details" row, and under it, once opened, what the screen reports in its EDID.
fn details_rows(
    screen: &ScreenView,
    open: bool,
    view: &Entity<Panel>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Row> {
    let p = palette(cx);
    let toggle = {
        let view = view.clone();
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| {
                panel.toggle_disclosure(DETAILS);
                cx.notify();
            })
        }
    };
    let mut rows = vec![ui::disclosure_row(
        "screen-details",
        DETAILS,
        "What the screen reports about itself",
        open,
        window,
        cx,
        toggle,
    )];
    if !open {
        return rows;
    }
    let Some(report) = &screen.edid else {
        let line = text_style(div(), tokens::LABEL)
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_12))
            .text_color(p.text_muted)
            .child("This screen doesn't report its details");
        rows.push(line.into_any_element().into());
        return rows;
    };
    rows.extend(edid::lines(report).into_iter().map(|(label, text)| row(label, None, value(text, p), p)));
    let copied = edid::text(&screen.name, report);
    let copy = ui::secondary("screen-copy-details", "Copy details", cx).on_click(move |_, window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
        window.push_notification(Notification::new().message("Copied the screen's details"), cx);
    });
    let line =
        div().flex().justify_end().px(px(tokens::SPACE_16)).py(px(tokens::SPACE_8)).child(copy).into_any_element();
    rows.push(line.into());
    rows
}

/// The Brightness section: one slider, for the screens that have something to set.
fn brightness_section(
    screen: &ScreenView,
    panel: &mut Panel,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let p = palette(cx);
    let how = panel.brightness.iter().find(|b| b.id == screen.id).map(|b| b.how)?;
    let about = match how {
        How::Ddc => "Over DDC/CI",
        How::Builtin => "Built-in screen",
        How::Software => "Software dimming, this screen doesn't answer over DDC/CI",
        How::None => return None,
    };
    let key = (screen.id.clone(), BRIGHTNESS);
    let moved = {
        let key = key.clone();
        move |panel: &mut Panel, value, _, window: &mut Window, cx: &mut Context<Panel>| {
            levels::send(panel, &key, value, window, cx)
        }
    };
    let slider = levels::slider(panel, &key, moved, window, cx);
    let level = panel.levels.value(&key).unwrap_or(100);
    let control = ui::slider_with_value(&slider, format!("{level}%"), true, "Brightness", p);
    Some(section("Brightness", card(vec![row("Brightness", Some(about.into()), control, p)], p), p))
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let at = chosen(panel);
    let number = at.map(|i| panel.display[i].number);
    let identify = ui::secondary("identify-screen", "Identify screen", cx).disabled(number.is_none()).on_click(
        cx.listener(move |panel, _, window, cx| {
            if let Some(number) = number {
                panel.command("screen.identify", json!({ "number": number }), window, cx);
            }
        }),
    );
    let header = ui::page_header("Screens", "What Windows sets on each screen", Some("Screens"), p, cx)
        .child(div().flex_none().child(identify));
    let body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    let Some(at) = at else {
        return body.child(ui::description("Start Seam to see the screens", p));
    };
    let view = cx.entity();
    let chips = chips("screens-pick", panel, at, color_profiles::ensure, window, cx);
    let only = panel.display.iter().filter(|s| s.active).count() <= 1;
    let screen = panel.display[at].clone();
    let colors = panel.colors.lists.get(&screen.id).cloned();
    let open = panel.disclosure_open(DETAILS, &[]);
    let mut rows = display_rows(&screen, only && screen.active, &view, window, cx);
    rows.extend(details_rows(&screen, open, &view, window, cx));
    let display = div().flex().flex_col().flex_1().min_w_0().child(section("Display", card(rows, p), p));
    // A screen that's off has only the switch to turn it on.
    let color = screen.active.then(|| {
        let brightness = brightness_section(&screen, panel, window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(ui::SECTION_GAP))
            .flex_1()
            .min_w_0()
            .child(section("Color", card(color_rows(&screen, colors.as_ref(), &view, window, cx), p), p))
            .children(brightness)
    });
    let presets = presets::section_of(panel, window, cx);
    let history = card(screen_history::rows(panel, &view, window, cx), p);
    body.child(chips)
        .child(div().flex().items_start().gap(px(ui::SECTION_GAP)).child(display).children(color))
        .child(presets)
        .child(history)
}
