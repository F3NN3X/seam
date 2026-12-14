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
use seam::api::CallError;
use seam::display::nightlight::{Mode, NightView};
use seam::display::schedule::{Schedule, Step, clock};
use seam::display::screen_off::{self, ScreenOffView};
use seam::display::theme::{self, Look, ThemeSchedule};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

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
    /// Why Night light couldn't be read, shown in its card.
    night_error: Option<String>,
    /// A `night.state` read is on its way, and whether another was asked for meanwhile.
    night_reading: bool,
    night_again: bool,
    /// The minute of each step row, in the order drawn. Kept while the page is open, so a row stays where
    /// it is after its time changes, and sorted again the next time the page opens.
    order: Vec<u32>,
    /// When a Remove or Add a step was last used. The rows slide under the pointer after one, so a second click
    /// that soon is a double-click, not another step.
    step_click: Option<Instant>,
}

/// How long after a Remove or Add a step the next one is ignored.
const STEP_CLICK_GAP: Duration = Duration::from_millis(500);

impl Timing {
    /// A click on Remove or Add a step at `now`: false when it comes too soon after the last one.
    fn step_click(&mut self, now: Instant) -> bool {
        if self.step_click.is_some_and(|last| now.saturating_duration_since(last) < STEP_CLICK_GAP) {
            return false;
        }
        self.step_click = Some(now);
        true
    }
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
    load(panel, true, window, cx);
}

/// Ask the tray for Night light and the screen timeout. `loud` says why when it can't, as opening the page
/// does; after a refused change the notice for it is the only one.
fn load(panel: &Panel, loud: bool, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("night.state", json!({}), window, cx, move |panel, result, window, cx| match result {
        Ok(v) => learn_night(panel, v, cx),
        Err(e) => {
            if loud {
                window.push_notification(refusal("Night light not read", &error_text(&e)), cx);
            }
            panel.timing.night = None;
            panel.timing.night_error = Some(error_text(&e));
            cx.notify();
        }
    });
    panel.call("power.screen_off", json!({}), window, cx, move |panel, result, window, cx| match result {
        Ok(v) => learn_power(panel, v, cx),
        Err(e) if loud => window.push_notification(refusal("Screen timeout not read", &error_text(&e)), cx),
        Err(_) => {}
    });
}

/// Night light as the tray last said, for Overview.
pub fn night(panel: &Panel) -> Option<NightView> {
    panel.timing.night
}

/// Ask the tray for Night light alone, as Overview needs it. Without an answer it keeps what it has.
/// One read at a time: state events can come ten a second, and each read waits on the tray's
/// DDC worker, so one asked for meanwhile goes once the answer is in.
pub fn read_night(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    if panel.timing.night_reading {
        panel.timing.night_again = true;
        return;
    }
    panel.timing.night_reading = true;
    panel.call("night.state", json!({}), window, cx, |panel, result, window, cx| {
        panel.timing.night_reading = false;
        if let Ok(v) = result {
            learn_night(panel, v, cx);
        }
        if std::mem::take(&mut panel.timing.night_again) {
            read_night(panel, window, cx);
        }
    });
}

/// Turn Night light on if it is off, off if it is on, with the notice this page gives for a refusal.
pub fn toggle_night(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    night_call(panel, "night.toggle", json!({}), window, cx);
}

fn learn_night(panel: &mut Panel, value: Value, cx: &mut Context<Panel>) {
    let Ok(view) = serde_json::from_value::<NightView>(value) else { return };
    panel.levels.read(strength_key(), view.strength);
    panel.timing.night = Some(view);
    panel.timing.night_error = None;
    cx.notify();
}

fn learn_power(panel: &mut Panel, value: Value, cx: &mut Context<Panel>) {
    if let Ok(view) = serde_json::from_value::<ScreenOffView>(value) {
        panel.timing.power = Some(view);
        cx.notify();
    }
}

/// What a change to Night light answered: the new state, or why not, and the controls go back to what
/// Windows reports.
fn night_answer(panel: &mut Panel, result: Result<Value, CallError>, window: &mut Window, cx: &mut Context<Panel>) {
    match result {
        Ok(v) => learn_night(panel, v, cx),
        Err(e) => {
            window.push_notification(refusal("Night light not changed", &error_text(&e)), cx);
            load(panel, false, window, cx);
        }
    }
}

/// Ask the tray for one change to Night light.
fn night_call(panel: &Panel, method: &'static str, params: Value, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call(method, params, window, cx, night_answer);
}

/// The Strength slider moved to `value`: one call at a time, and the newest value waits behind it.
fn move_strength(panel: &mut Panel, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    panel.levels.show(strength_key(), value);
    cx.notify();
    if panel.levels.begin(&strength_key(), value) {
        send_strength(panel, value, window, cx);
    }
}

fn send_strength(panel: &mut Panel, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    // With no link to the tray the call says so and never answers, so the slider is let go now.
    if panel.client.is_none() {
        panel.levels.finish(&strength_key(), value);
    }
    panel.call("night.set", json!({ "strength": value }), window, cx, move |panel, result, window, cx| {
        let next = panel.levels.finish(&strength_key(), value);
        night_answer(panel, result, window, cx);
        if let Some(next) = next {
            send_strength(panel, next, window, cx);
        }
    });
}

fn power_call(panel: &Panel, params: Value, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("power.set_screen_off", params, window, cx, |panel, result, window, cx| match result {
        Ok(v) => learn_power(panel, v, cx),
        Err(e) => {
            window.push_notification(refusal("Screen timeout not changed", &error_text(&e)), cx);
            load(panel, false, window, cx);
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
    if !panel.timing.step_click(Instant::now()) {
        return;
    }
    let current = panel.config.brightness_schedule.steps.clone();
    let rows = steps::in_order(&panel.timing.order, &current);
    let Some(step) = steps::added(&current, rows.last().copied()) else { return };
    panel.timing.order.push(step.minute);
    panel.levels.show(step_key(step.minute), step.level);
    save_steps(panel, &[current, vec![step]].concat(), window, cx);
}

fn remove_step(panel: &mut Panel, minute: u32, window: &mut Window, cx: &mut Context<Panel>) {
    if !panel.timing.step_click(Instant::now()) {
        return;
    }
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

/// A step's slider moved. The level shows as it moves and is saved as it goes, one call at a time, with the
/// newest level waiting behind it, so the keyboard saves too and a drag doesn't flood.
fn move_level(panel: &mut Panel, minute: u32, level: u32, window: &mut Window, cx: &mut Context<Panel>) {
    panel.levels.show(step_key(minute), level);
    cx.notify();
    if panel.levels.begin(&step_key(minute), level) {
        send_level(panel, minute, level, window, cx);
    }
}

fn send_level(panel: &mut Panel, minute: u32, level: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let key = step_key(minute);
    if panel.client.is_none() {
        panel.levels.finish(&key, level);
    }
    let next = steps::releveled(&panel.config.brightness_schedule.steps, minute, level);
    panel.patch_then(steps::patch(&next), window, cx, move |panel, window, cx| {
        if let Some(waiting) = panel.levels.finish(&key, level) {
            send_level(panel, minute, waiting, window, cx);
        }
    });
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
    (number, step): (usize, Step),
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
        let view = view;
        move |to: &str, window: &mut Window, cx: &mut App| {
            let Ok(to) = to.parse::<u32>() else { return };
            view.update(cx, |panel, cx| retime_step(panel, minute, to, window, cx));
        }
    };
    let time = ui::select(
        ElementId::Name(format!("step-time-{minute}").into()),
        format!("Step {number} time"),
        times(minute, taken),
        &minute.to_string(),
        TIME_WIDTH,
        cx,
        pick,
    );
    let moved = move |panel: &mut Panel, value, _, window: &mut Window, cx: &mut Context<Panel>| {
        move_level(panel, minute, value, window, cx)
    };
    let slider = levels::slider(panel, &key, moved, window, cx);
    let level = panel.levels.value(&key).unwrap_or(step.level);
    let level = ui::slider_with_value(&slider, format!("{level}%"), true, format!("Step {number} level"), p);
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
    let about = if on && !kept.is_empty() {
        steps::summary(&kept)
    } else {
        "Change brightness on every screen through the day".into()
    };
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
        for (at, step) in shown.iter().enumerate() {
            rows.push(step_row((at + 1, *step), &used, shown.len() <= 1, panel, window, cx));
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
            view.update(cx, |panel, cx| night_call(panel, "night.set", json!({ "on": on }), window, cx));
        }
    };
    let switch = ui::switch("night-on", "Night light", night.on, window, cx, toggle);
    let key = strength_key();
    let moved = |panel: &mut Panel, value, _, window: &mut Window, cx: &mut Context<Panel>| {
        move_strength(panel, value, window, cx)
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
            view.update(cx, |panel, cx| night_call(panel, "night.schedule", params, window, cx));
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
                view.update(cx, |panel, cx| night_call(panel, "night.schedule", params, window, cx));
            };
            let select = ui::select(id, title, times(at, &[]), &at.to_string(), TIME_WIDTH, cx, pick);
            rows.push(row(title, None, select, p));
        }
    }
    section("Night light", card(rows, p), p)
}

/// A `theme_schedule` change from one of the rows below.
fn patch_theme(panel: &mut Panel, change: Value, window: &mut Window, cx: &mut Context<Panel>) {
    panel.patch(json!({ "theme_schedule": change }), window, cx);
}

fn theme_mode_key(mode: theme::Mode) -> &'static str {
    match mode {
        theme::Mode::Off => "off",
        theme::Mode::AtTimes => "at_times",
        theme::Mode::NightLight => "night_light",
    }
}

fn theme_change_key(change: theme::Change) -> &'static str {
    match change {
        theme::Change::Both => "both",
        theme::Change::Apps => "apps",
        theme::Change::System => "system",
    }
}

/// "Next: dark at 19:00".
fn next_switch(panel: &Panel) -> Option<String> {
    let next = panel.state.as_ref()?.theme?.next?;
    let look = if next.look == Look::Light { "light" } else { "dark" };
    Some(format!("Next: {look} at {}", clock(next.minute)))
}

fn theme_section(panel: &mut Panel, cx: &mut Context<Panel>) -> AnyElement {
    let p = palette(cx);
    let view = cx.entity();
    let ThemeSchedule { mode, change, light_from, dark_from } = panel.config.theme_schedule;
    let modes = [
        (theme::Mode::Off, "Off"),
        (theme::Mode::AtTimes, "At set times"),
        (theme::Mode::NightLight, "Follow Night light"),
    ];
    let options = modes.iter().map(|(m, name)| Choice::new(theme_mode_key(*m), *name)).collect();
    let pick = {
        let view = view.clone();
        move |to: &str, window: &mut Window, cx: &mut App| {
            let to = to.to_string();
            view.update(cx, |panel, cx| patch_theme(panel, json!({ "mode": to }), window, cx));
        }
    };
    let select = ui::select("theme-mode", "Light and dark mode", options, theme_mode_key(mode), SELECT_WIDTH, cx, pick);
    let about = next_switch(panel).filter(|_| mode == theme::Mode::AtTimes);
    let about = about.unwrap_or_else(|| "Switch Windows between light and dark by itself".into());
    let mut rows = vec![row("Light and dark mode", Some(about.into()), select, p)];
    if mode == theme::Mode::AtTimes {
        for (title, id, at, other, key) in [
            ("Light from", "theme-light-from", light_from, dark_from, "light_from"),
            ("Dark from", "theme-dark-from", dark_from, light_from, "dark_from"),
        ] {
            let view = view.clone();
            let pick = move |to: &str, window: &mut Window, cx: &mut App| {
                let Ok(to) = to.parse::<u32>() else { return };
                view.update(cx, |panel, cx| patch_theme(panel, json!({ key: to }), window, cx));
            };
            let select = ui::select(id, title, times(at, &[other]), &at.to_string(), TIME_WIDTH, cx, pick);
            rows.push(row(title, None, select, p));
        }
    }
    if mode != theme::Mode::Off {
        let changes = [
            (theme::Change::Both, "Apps and system"),
            (theme::Change::Apps, "Apps only"),
            (theme::Change::System, "System only"),
        ];
        let options = changes.iter().map(|(c, name)| Choice::new(theme_change_key(*c), *name)).collect();
        let pick = move |to: &str, window: &mut Window, cx: &mut App| {
            let to = to.to_string();
            view.update(cx, |panel, cx| patch_theme(panel, json!({ "change": to }), window, cx));
        };
        let select =
            ui::select("theme-change", "What to change", options, theme_change_key(change), SELECT_WIDTH, cx, pick);
        rows.push(row("What to change", None, select, p));
        let contrast = panel.state.as_ref().and_then(|s| s.theme).is_some_and(|t| t.contrast);
        let unset = mode == theme::Mode::NightLight && panel.timing.night.is_some_and(|n| !n.set_up);
        let hint = if contrast {
            "A contrast theme is on, so Seam leaves light and dark mode alone"
        } else if unset {
            "Night light isn't set up yet. Open it once in Windows Settings"
        } else if mode == theme::Mode::NightLight {
            "Dark while Night light is on, light while it is off"
        } else {
            "A change you make by hand stays until the next time"
        };
        let hint = text_style(div(), tokens::CAPTION)
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_8))
            .text_color(p.text_muted)
            .child(hint);
        rows.push(hint.into_any_element().into());
    }
    section("Light and dark mode", card(rows, p), p)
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
            if c.listed { choice } else { choice.muted() }
        })
        .collect();
    let pick = move |to: &str, window: &mut Window, cx: &mut App| {
        // The value already set, which may be off the list, is not written again.
        let Some(to) = to.parse::<u32>().ok().filter(|t| *t != seconds) else { return };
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
    let p = palette(cx);
    let subtitle = "Brightness through the day, Night light, light and dark mode and when screens turn off";
    let header = ui::page_header("Night and timing", subtitle, Some("Night and timing"), p, cx);
    let mut body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    body = body.child(schedule_section(panel, window, cx));
    if let Some(night) = panel.timing.night {
        body = body.child(night_section(night, window, cx, panel));
    } else if let Some(why) = panel.timing.night_error.clone() {
        let p = palette(cx);
        body = body.child(section("Night light", ui::note(why, None, p), p));
    }
    body = body.child(theme_section(panel, cx));
    if let Some(power) = panel.timing.power {
        body = body.child(timeout_section(power, cx));
    }
    body
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::{STEP_CLICK_GAP, Timing};
    use std::time::Instant;

    #[test]
    fn a_second_click_on_remove_or_add_within_half_a_second_is_ignored() {
        let mut timing = Timing::default();
        let start = Instant::now();
        assert!(timing.step_click(start));
        assert!(!timing.step_click(start + STEP_CLICK_GAP / 2));
        // The ignored click doesn't push the gap out.
        assert!(timing.step_click(start + STEP_CLICK_GAP));
    }
}
