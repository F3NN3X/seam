//! Night and timing: brightness by time of day, Windows' Night light, and the screen timeout. The
//! schedule is Seam's config; Night light and the timeout are Windows', read and changed through the
//! tray's `night.*` and `power.*` requests, which read each change back.

use super::levels::{self, Key};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::{self, Choice, Row, card, row, section};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::{Disableable, Icon, WindowExt};
use gpui_kit::*;
use seam::display::nightlight::{Mode, NightView};
use seam::display::schedule::{Schedule, Step, clock};
use seam::display::screen_off::{self, ScreenOffView};
use serde_json::{Value, json};

mod steps;

/// The width of the Selects of this page.
const SELECT_WIDTH: f32 = 168.;
/// The width of a step's time Select.
const TIME_WIDTH: f32 = 104.;
const NIGHT_LIGHT_SETTINGS: &str = "ms-settings:nightlight";

/// What the tray said Windows has, and the order of the step rows. The panel's memory only.
#[derive(Default)]
pub struct Timing {
    night: Option<NightView>,
    power: Option<ScreenOffView>,
    /// The minute of each step row, in the order drawn. Kept while the page is open, so a row stays where
    /// it is after its time changes, and sorted again the next time the page opens.
    order: Vec<u32>,
}

/// The Night light strength slider.
fn strength_key() -> Key {
    ("night-strength".to_string(), 0)
}

/// The level slider of the step at `minute`.
fn step_key(minute: u32) -> Key {
    ("schedule-step".to_string(), minute as u16)
}

/// The page opened: rows in the order of the steps, and a fresh look at Windows.
pub fn open(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let steps = panel.config.brightness_schedule.steps.clone();
    panel.timing.order = steps.iter().map(|s| s.minute).collect();
    for step in &steps {
        panel.levels.show(step_key(step.minute), step.level);
    }
    load(panel, window, cx);
}

/// Ask the tray for Night light and the screen timeout.
fn load(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("night.state", json!({}), window, cx, |panel, result, window, cx| match result {
        Ok(v) => learn_night(panel, v, cx),
        Err(e) => window.push_notification(refusal("Night light not read", &error_text(&e)), cx),
    });
    panel.call("power.screen_off", json!({}), window, cx, |panel, result, window, cx| match result {
        Ok(v) => learn_power(panel, v, cx),
        Err(e) => window.push_notification(refusal("Screen timeout not read", &error_text(&e)), cx),
    });
}

fn learn_night(panel: &mut Panel, value: Value, cx: &mut Context<Panel>) {
    let Ok(view) = serde_json::from_value::<NightView>(value) else { return };
    panel.levels.read(strength_key(), view.strength);
    panel.timing.night = Some(view);
    cx.notify();
}

fn learn_power(panel: &mut Panel, value: Value, cx: &mut Context<Panel>) {
    if let Ok(view) = serde_json::from_value::<ScreenOffView>(value) {
        panel.timing.power = Some(view);
        cx.notify();
    }
}

/// Ask the tray for one change to Night light. A refusal says why, and the controls go back to what
/// Windows reports.
fn night_call(
    panel: &Panel,
    method: &'static str,
    params: Value,
    held: Option<Key>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    panel.call(method, params, window, cx, move |panel, result, window, cx| {
        if let Some(key) = &held {
            panel.levels.release(key);
        }
        match result {
            Ok(v) => learn_night(panel, v, cx),
            Err(e) => {
                window.push_notification(refusal("Night light not changed", &error_text(&e)), cx);
                load(panel, window, cx);
            }
        }
    });
}

fn power_call(panel: &Panel, params: Value, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("power.set_screen_off", params, window, cx, |panel, result, window, cx| match result {
        Ok(v) => learn_power(panel, v, cx),
        Err(e) => {
            window.push_notification(refusal("Screen timeout not changed", &error_text(&e)), cx);
            load(panel, window, cx);
        }
    });
}

fn save_steps(panel: &mut Panel, steps: &[Step], window: &mut Window, cx: &mut Context<Panel>) {
    panel.patch(steps::patch(steps), window, cx);
}

fn set_schedule_on(panel: &mut Panel, on: bool, window: &mut Window, cx: &mut Context<Panel>) {
    let mut patch = json!({ "brightness_schedule": { "on": on } });
    if on && panel.config.brightness_schedule.steps.is_empty() {
        patch["brightness_schedule"]["steps"] = json!(steps::FIRST_STEPS);
        panel.timing.order = steps::FIRST_STEPS.iter().map(|s| s.minute).collect();
        for step in steps::FIRST_STEPS {
            panel.levels.show(step_key(step.minute), step.level);
        }
    }
    panel.patch(patch, window, cx);
}

fn add_step(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let current = panel.config.brightness_schedule.steps.clone();
    let rows = steps::in_order(&panel.timing.order, &current);
    let Some(step) = steps::added(&current, rows.last().copied()) else { return };
    panel.timing.order.push(step.minute);
    panel.levels.show(step_key(step.minute), step.level);
    save_steps(panel, &[current, vec![step]].concat(), window, cx);
}

fn remove_step(panel: &mut Panel, minute: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let kept = steps::removed(&panel.config.brightness_schedule.steps, minute);
    panel.timing.order.retain(|m| *m != minute);
    save_steps(panel, &kept, window, cx);
}

fn retime_step(panel: &mut Panel, minute: u32, to: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let current = &panel.config.brightness_schedule.steps;
    let Some(level) = current.iter().find(|s| s.minute == minute).map(|s| s.level) else { return };
    let Some(next) = steps::retimed(current, minute, to).filter(|_| minute != to) else { return };
    panel.timing.order = steps::moved_in(&panel.timing.order, minute, to);
    panel.levels.show(step_key(to), level);
    save_steps(panel, &next, window, cx);
}

/// A step's slider moved. The level shows as it moves and is saved when it is let go.
fn move_level(
    panel: &mut Panel,
    minute: u32,
    level: u32,
    released: bool,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    panel.levels.show(step_key(minute), level);
    cx.notify();
    if released {
        let next = steps::releveled(&panel.config.brightness_schedule.steps, minute, level);
        save_steps(panel, &next, window, cx);
    }
}

/// A time Select's options: the grid, and the time itself when it isn't on it. `taken` are greyed out.
fn times(current: u32, taken: &[u32]) -> Vec<Choice> {
    let mut all: Vec<Choice> = steps::grid()
        .map(|m| {
            let choice = Choice::new(m.to_string(), clock(m));
            if m != current && taken.contains(&m) { choice.disabled() } else { choice }
        })
        .collect();
    if !current.is_multiple_of(steps::GRID) {
        all.push(Choice::new(current.to_string(), clock(current)).unlisted());
    }
    all
}

fn step_row(
    step: Step,
    taken: &[u32],
    only: bool,
    panel: &mut Panel,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Row {
    let p = palette(cx);
    let view = cx.entity();
    let minute = step.minute;
    let key = step_key(minute);
    if panel.levels.value(&key).is_none() {
        panel.levels.show(key.clone(), step.level);
    }
    let pick = {
        let view = view.clone();
        move |to: &str, window: &mut Window, cx: &mut App| {
            let Ok(to) = to.parse::<u32>() else { return };
            view.update(cx, |panel, cx| retime_step(panel, minute, to, window, cx));
        }
    };
    let time = ui::select(
        ElementId::Name(format!("step-time-{minute}").into()),
        "Time",
        times(minute, taken),
        &minute.to_string(),
        TIME_WIDTH,
        cx,
        pick,
    );
    let moved = move |panel: &mut Panel, value, released, window: &mut Window, cx: &mut Context<Panel>| {
        move_level(panel, minute, value, released, window, cx)
    };
    let slider = levels::slider(panel, &key, moved, window, cx);
    let level = panel.levels.value(&key).unwrap_or(step.level);
    let level = ui::slider_with_value(&slider, format!("{level}%"), true, "Level", p);
    let remove = ui::secondary(("step-remove", minute as usize), "", cx)
        .ghost()
        .icon(Icon::new(assets::IconName::X))
        .tooltip("Remove")
        .accessibility_label("Remove")
        .disabled(only)
        .on_click(cx.listener(move |panel, _, window, cx| remove_step(panel, minute, window, cx)));
    let row = div()
        .flex()
        .items_center()
        .gap(px(tokens::SPACE_16))
        .min_h(px(tokens::SIZE_ROW))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(time)
        .child(level)
        .child(div().flex_1())
        .child(remove);
    row.into_any_element().into()
}

/// The footer of the Step list: Add a step, and why it can't be used at 12 steps.
fn step_footer(full: bool, cx: &mut Context<Panel>) -> Row {
    let p = palette(cx);
    let add = ui::secondary("step-add", "Add a step", cx)
        .disabled(full)
        .on_click(cx.listener(|panel, _, window, cx| add_step(panel, window, cx)));
    let hint = full.then(|| text_style(div(), tokens::LABEL).text_color(p.text_secondary).child("Up to 12 steps"));
    div()
        .flex()
        .items_center()
        .gap(px(tokens::SPACE_16))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(add)
        .children(hint)
        .into_any_element()
        .into()
}

fn schedule_section(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> AnyElement {
    let p = palette(cx);
    let view = cx.entity();
    let Schedule { on, smooth, steps: kept } = panel.config.brightness_schedule.clone();
    let about = if on { steps::summary(&kept) } else { "Change brightness on every screen through the day".into() };
    let toggle = {
        let view = view.clone();
        move |on: bool, window: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| set_schedule_on(panel, on, window, cx));
        }
    };
    let switch = ui::switch("schedule-on", "Brightness by time of day", on, window, cx, toggle);
    let mut rows = vec![row("Brightness by time of day", Some(about.into()), switch, p)];
    if on {
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| {
                panel.patch(json!({ "brightness_schedule": { "smooth": on } }), window, cx);
            });
        };
        let switch = ui::switch("schedule-smooth", "Smooth transition", smooth, window, cx, toggle);
        rows.push(row("Smooth transition", Some("Glide from one step to the next".into()), switch, p));
        let shown = steps::in_order(&panel.timing.order, &kept);
        let used: Vec<u32> = shown.iter().map(|s| s.minute).collect();
        for step in &shown {
            rows.push(step_row(*step, &used, shown.len() <= 1, panel, window, cx));
        }
        rows.push(step_footer(shown.len() >= Schedule::MAX_STEPS, cx));
        let hint = text_style(div(), tokens::CAPTION)
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_8))
            .text_color(p.text_muted)
            .child("A change you make by hand stays until the next step");
        rows.push(hint.into_any_element().into());
    }
    section("Brightness by time of day", card(rows, p), p)
}

fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Off => "off",
        Mode::SunsetToSunrise => "sunset_to_sunrise",
        Mode::SetHours => "set_hours",
    }
}

fn night_section(night: NightView, window: &mut Window, cx: &mut Context<Panel>, panel: &mut Panel) -> AnyElement {
    let p = palette(cx);
    if !night.set_up {
        let open = ui::secondary("night-open", "Open Night light settings", cx)
            .on_click(|_, _, cx| cx.open_url(NIGHT_LIGHT_SETTINGS));
        let text = "Night light isn't set up yet. Open it once in Windows Settings, then try again";
        return section("Night light", ui::note(text, Some(open), p), p);
    }
    let view = cx.entity();
    let toggle = {
        let view = view.clone();
        move |on: bool, window: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| night_call(panel, "night.set", json!({ "on": on }), None, window, cx));
        }
    };
    let switch = ui::switch("night-on", "Night light", night.on, window, cx, toggle);
    let key = strength_key();
    let moved = {
        let key = key.clone();
        move |panel: &mut Panel, value, released, window: &mut Window, cx: &mut Context<Panel>| {
            panel.levels.show(key.clone(), value);
            cx.notify();
            if released {
                panel.levels.hold(key.clone());
                night_call(panel, "night.set", json!({ "strength": value }), Some(key.clone()), window, cx);
            }
        }
    };
    let slider = levels::slider(panel, &key, moved, window, cx);
    let strength = panel.levels.value(&key).unwrap_or(night.strength);
    let strength = ui::slider_with_value(&slider, format!("{strength}%"), true, "Strength", p);
    let modes = [(Mode::Off, "Off"), (Mode::SunsetToSunrise, "Sunset to sunrise"), (Mode::SetHours, "Set hours")];
    let options = modes.iter().map(|(mode, name)| Choice::new(mode_key(*mode), *name)).collect();
    let hours = night.schedule;
    let pick = {
        let view = view.clone();
        move |to: &str, window: &mut Window, cx: &mut App| {
            let mut params = json!({ "mode": to });
            if to == "set_hours" {
                params["start"] = json!(hours.start);
                params["end"] = json!(hours.end);
            }
            view.update(cx, |panel, cx| night_call(panel, "night.schedule", params, None, window, cx));
        }
    };
    let schedule = ui::select("night-schedule", "Schedule", options, mode_key(hours.mode), SELECT_WIDTH, cx, pick);
    let mut rows = vec![
        row("Night light", Some("Warmer colors to help you sleep".into()), switch, p),
        row("Strength", None, strength, p),
        row("Schedule", None, schedule, p),
    ];
    if hours.mode == Mode::SetHours {
        for (title, id, at, is_start) in
            [("Turn on at", "night-from", hours.start, true), ("Turn off at", "night-to", hours.end, false)]
        {
            let view = view.clone();
            let pick = move |to: &str, window: &mut Window, cx: &mut App| {
                let Ok(to) = to.parse::<u32>() else { return };
                let (start, end) = if is_start { (to, hours.end) } else { (hours.start, to) };
                let params = json!({ "mode": "set_hours", "start": start, "end": end });
                view.update(cx, |panel, cx| night_call(panel, "night.schedule", params, None, window, cx));
            };
            let select = ui::select(id, title, times(at, &[]), &at.to_string(), TIME_WIDTH, cx, pick);
            rows.push(row(title, None, select, p));
        }
    }
    section("Night light", card(rows, p), p)
}

/// One timeout Select: "plugged in" or "on battery".
fn timeout_row(
    title: &'static str,
    id: &'static str,
    seconds: u32,
    field: &'static str,
    cx: &mut Context<Panel>,
) -> Row {
    let p = palette(cx);
    let view = cx.entity();
    let options = screen_off::choices(seconds)
        .into_iter()
        .map(|c| {
            let choice = Choice::new(c.seconds.to_string(), c.label);
            if c.listed { choice } else { choice.muted().unlisted() }
        })
        .collect();
    let pick = move |to: &str, window: &mut Window, cx: &mut App| {
        let Ok(to) = to.parse::<u32>() else { return };
        view.update(cx, |panel, cx| power_call(panel, json!({ field: to }), window, cx));
    };
    let select = ui::select(id, title, options, &seconds.to_string(), SELECT_WIDTH, cx, pick);
    row(title, None, select, p)
}

fn timeout_section(power: ScreenOffView, cx: &mut Context<Panel>) -> AnyElement {
    let p = palette(cx);
    let plugged = "Turn off the screen after, plugged in";
    let mut rows = vec![timeout_row(plugged, "timeout-plugged", power.plugged_in, "plugged_in", cx)];
    if let Some(on_battery) = power.on_battery.filter(|_| power.battery) {
        let title = "Turn off the screen after, on battery";
        rows.push(timeout_row(title, "timeout-battery", on_battery, "on_battery", cx));
    }
    section("Screen timeout", card(rows, p), p)
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let header = ui::page_header_with("Night and timing", None, div(), cx);
    let mut body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    body = body.child(schedule_section(panel, window, cx));
    if let Some(night) = panel.timing.night {
        body = body.child(night_section(night, window, cx, panel));
    }
    if let Some(power) = panel.timing.power {
        body = body.child(timeout_section(power, cx));
    }
    body
}
