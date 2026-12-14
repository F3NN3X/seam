//! Monitor controls: the settings a screen keeps itself, over DDC/CI. Only the controls the screen
//! lists show, with the few that Seam adds under Advanced.

use super::levels::{self, Key, RANGE_HIGH, RANGE_LOW};
use super::screen_chips::{chips, chosen};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, Choice, Row, card, row, section};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Disableable, WindowExt};
use gpui_kit::*;
use seam::display::vcp::{BRIGHTNESS_CODES, POWER_ON, SYSTEM_CODES, VCP_MUTE, VCP_POWER, hex, percent};
use seam::display::{
    CapsView, ControlView, Group, PrefsChange, ScreenPrefs, ScreenView, ValuesView, code_name, known_name,
    known_value_name,
};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

mod inputs;
mod quick;

/// The Select width of the Screens page, so the two pages' rows match.
const SELECT_WIDTH: f32 = 168.;

/// What was read from a screen.
pub struct Read {
    /// The screen's id.
    id: String,
    /// False: the screen doesn't answer over DDC/CI.
    answers: bool,
    /// The codes it lists, with the values each one with a list allows.
    caps: BTreeMap<u8, Vec<u8>>,
    /// The value of each control the page shows, in the order it shows them.
    values: Vec<ControlView>,
}

#[derive(Default)]
pub struct Controls {
    /// The screen being read, by id.
    reading: Option<String>,
    read: Option<Read>,
    /// The screens that show the controls with no name, by id. Kept while the window is open.
    unnamed: HashSet<String>,
}

/// Read the controls of the screen the page shows, unless that is the screen already read.
pub fn ensure(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let Some(id) = chosen(panel).map(|at| panel.display[at].id.clone()) else { return };
    let known =
        panel.controls.read.as_ref().is_some_and(|r| r.id == id) || panel.controls.reading.as_ref() == Some(&id);
    if !known {
        load(panel, false, window, cx);
    }
}

/// Ask the tray for the screen's controls, and their values. `again` reads the list of controls off
/// the screen again, which takes seconds, instead of using the one kept.
pub fn load(panel: &mut Panel, again: bool, window: &mut Window, cx: &mut Context<Panel>) {
    let Some(screen) = chosen(panel).map(|at| panel.display[at].clone()) else { return };
    let blocked = panel.config.screens.get(&screen.key).is_some_and(|p| p.blocked);
    // What was read stays on screen while this runs, and is replaced when the new read lands.
    if !screen.active || blocked {
        // Nothing to read, and not read again by itself.
        panel.controls.reading = None;
        panel.controls.read = Some(Read { id: screen.id, answers: true, caps: BTreeMap::new(), values: Vec::new() });
        cx.notify();
        return;
    }
    let id = screen.id;
    panel.controls.reading = Some(id.clone());
    cx.notify();
    panel.call("ddc.caps", json!({ "id": id, "refresh": again }), window, cx, move |panel, result, window, cx| {
        if panel.controls.reading.as_ref() != Some(&id) {
            return;
        }
        let caps = result.as_ref().ok().and_then(|v| serde_json::from_value::<CapsView>(v.clone()).ok());
        let answers = caps.as_ref().is_some_and(|c| c.answers);
        let Some(caps) = caps.filter(|c| c.answers) else {
            if let Err(e) = &result {
                window.push_notification(refusal("Controls not read", &error_text(e)), cx);
            }
            // Not trying again by itself: "Read controls again" does.
            panel.controls.reading = None;
            panel.controls.read = Some(Read { id, answers, caps: BTreeMap::new(), values: Vec::new() });
            cx.notify();
            return;
        };
        let (id, kept) = (caps.id, caps.caps);
        let ask = json!({ "id": id, "all": panel.controls.unnamed.contains(&id) });
        panel.call("ddc.values", ask, window, cx, move |panel, result, window, cx| {
            if panel.controls.reading.as_ref() != Some(&id) {
                return;
            }
            let values = result.as_ref().ok().and_then(|v| serde_json::from_value::<ValuesView>(v.clone()).ok());
            if let Err(e) = &result {
                window.push_notification(refusal("Controls not read", &error_text(e)), cx);
            }
            let values = values.map(|v| v.values).unwrap_or_default();
            for c in values.iter().filter(|c| c.values.is_empty() && c.code != VCP_MUTE) {
                if let Some(pct) = c.current.zip(c.max).and_then(percent) {
                    panel.levels.read((id.clone(), u16::from(c.code)), pct);
                }
            }
            panel.controls.reading = None;
            panel.controls.read = Some(Read { id, answers: true, caps: kept, values });
            cx.notify();
        });
    });
}

/// Change what Seam keeps for a screen. It shows at once, and the tray has the last word.
fn change_prefs(
    panel: &mut Panel,
    key: &str,
    change: PrefsChange,
    window: &mut Window,
    cx: &mut Context<Panel>,
    then: impl FnOnce(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) {
    let mut params = json!({ "key": key });
    if let Some(blocked) = change.blocked {
        params["blocked"] = json!(blocked);
    }
    if let Some(code) = change.brightness_code {
        params["brightness_code"] = json!(code);
    }
    if let Some(range) = change.range {
        params["range"] = json!([range.0, range.1]);
    }
    if let Some(codes) = &change.extra_codes {
        params["extra_codes"] = json!(codes);
    }
    if let Some(pair) = change.inputs {
        params["inputs"] = json!(pair.map(|(a, b)| [a, b]));
    }
    if let Some(keys) = &change.input_hotkey {
        params["input_hotkey"] = json!(keys);
    }
    if let Some(codes) = &change.quick_codes {
        params["quick_codes"] = json!(codes);
    }
    let mut prefs = panel.config.screens.get(key).cloned().unwrap_or_default();
    change.apply(&mut prefs);
    panel.config_mut().screens.insert(key.to_string(), prefs);
    cx.notify();
    panel.call("screen.prefs", params, window, cx, move |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Setting left as it was", &error_text(&e)), cx);
        }
        panel.reload_config(window, cx);
        then(panel, window, cx);
    });
}

/// Set or clear the shortcut that switches a screen between its two inputs. The tray registers it.
pub fn set_input_hotkey(
    panel: &mut Panel,
    key: &str,
    combo: Option<String>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    let change = PrefsChange { input_hotkey: Some(combo), ..PrefsChange::default() };
    change_prefs(panel, key, change, window, cx, |_, _, _| {});
}

/// Send one value of a control with a list, then show it.
fn pick_value(panel: &Panel, id: &str, code: u8, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let id = id.to_string();
    let params = json!({ "id": id, "code": code, "value": value });
    panel.call("ddc.set", params, window, cx, move |panel, result, window, cx| match result {
        Ok(_) => {
            let shown = panel.controls.read.as_mut().filter(|r| r.id == id);
            if let Some(c) = shown.and_then(|r| r.values.iter_mut().find(|c| c.code == code)) {
                c.current = Some(value);
            }
            cx.notify();
        }
        Err(e) => window.push_notification(refusal("Setting not changed", &error_text(&e)), cx),
    });
}

/// Wake a screen from standby, the way its own button would.
fn wake(panel: &Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    let params = json!({ "id": id, "code": VCP_POWER, "value": POWER_ON });
    panel.call("ddc.set", params, window, cx, |_, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Screen not woken", &error_text(&e)), cx);
        }
    });
}

fn value(text: impl Into<SharedString>, p: Palette) -> Div {
    text_style(div(), tokens::BODY).text_color(p.text_secondary).child(text.into())
}

/// The row of one control: a switch for mute, a Select for a setting with a list, else a slider.
fn control_row(
    c: &ControlView,
    id: &str,
    (panel, view): (&mut Panel, &Entity<Panel>),
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Row {
    let p = palette(cx);
    let (code, title) = (c.code, code_name(c.code));
    let Some(current) = c.current else { return row(title, None, value("No answer", p), p) };
    let element_id = ElementId::Name(format!("ddc-{code}").into());
    let control = if code == VCP_MUTE {
        let (view, id) = (view.clone(), id.to_string());
        // 1 is muted and 2 is sound on.
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            let id = id.clone();
            view.update(cx, |panel, cx| pick_value(panel, &id, code, if on { 1 } else { 2 }, window, cx));
        };
        ui::switch(element_id, title.clone(), current == 1, window, cx, toggle).into_any_element()
    } else if !c.values.is_empty() {
        let mut options: Vec<Choice> =
            c.values.iter().enumerate().map(|(i, v)| Choice::new(v.to_string(), list_name(code, *v, i))).collect();
        if !c.values.iter().any(|v| u32::from(*v) == current) {
            let name = u8::try_from(current).ok().and_then(|v| known_value_name(code, v));
            options.push(
                Choice::new(current.to_string(), name.unwrap_or_else(|| "Other value".into())).muted().unlisted(),
            );
        }
        let (view, id) = (view.clone(), id.to_string());
        ui::select(
            element_id,
            title.clone(),
            options,
            &current.to_string(),
            SELECT_WIDTH,
            cx,
            move |key, window, cx| {
                let Ok(value) = key.parse::<u32>() else { return };
                let id = id.clone();
                view.update(cx, |panel, cx| pick_value(panel, &id, code, value, window, cx));
            },
        )
    } else {
        let key: Key = (id.to_string(), u16::from(code));
        let moved = {
            let key = key.clone();
            move |panel: &mut Panel, value, _, window: &mut Window, cx: &mut Context<Panel>| {
                levels::send(panel, &key, value, window, cx)
            }
        };
        let slider = levels::slider(panel, &key, moved, window, cx);
        let shown = panel.levels.value(&key).unwrap_or(0);
        ui::slider_with_value(&slider, shown.to_string(), true, title.clone(), p).into_any_element()
    };
    row(title, None, control, p)
}

/// A value of a setting with a list: its name, else "Setting 2" by its place in the list.
pub(crate) fn list_name(code: u8, value: u8, at: usize) -> String {
    known_value_name(code, value).unwrap_or_else(|| format!("Setting {}", at + 1))
}

/// Whether the screen lists a code with no name, which the page leaves out unless asked.
fn lists_unnamed(read: &Read, prefs: &ScreenPrefs) -> bool {
    let hidden = |c: &u8| {
        known_name(*c).is_none()
            && !SYSTEM_CODES.contains(c)
            && *c != prefs.brightness_code()
            && *c != VCP_POWER
            && !prefs.extra_codes.contains(c)
    };
    read.caps.keys().any(hidden)
}

/// "Show controls without a name": the last row of Other controls.
fn unnamed_row(id: &str, on: bool, view: &Entity<Panel>, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = palette(cx);
    let (view, id) = (view.clone(), id.to_string());
    let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
        let id = id.clone();
        view.update(cx, |panel, cx| {
            if on {
                panel.controls.unnamed.insert(id);
            } else {
                panel.controls.unnamed.remove(&id);
            }
            load(panel, false, window, cx);
        });
    };
    let switch = ui::switch("ddc-unnamed", "Show controls without a name", on, window, cx, toggle);
    row("Show controls without a name", None, switch, p)
}

/// The sections of the controls the screen lists, by group. `last` is a row that ends the section.
fn group_section(
    group: Group,
    title: &'static str,
    read: &Read,
    last: impl IntoIterator<Item = Row>,
    (panel, view): (&mut Panel, &Entity<Panel>),
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let p = palette(cx);
    let mut rows: Vec<Row> = read
        .values
        .iter()
        .filter(|c| Group::of(c.code).0 == group)
        .map(|c| control_row(c, &read.id, (&mut *panel, view), window, cx))
        .collect();
    rows.extend(last);
    (!rows.is_empty()).then(|| section(title, card(rows, p), p))
}

/// A code typed as `87`, `0x87` or `0X8a`.
fn parse_code(text: &str) -> Option<u8> {
    let text = text.trim();
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    u8::from_str_radix(digits, 16).ok().filter(|_| digits.len() <= 2)
}

/// "Add a control": a dialog that asks for a code the screen didn't list.
fn add_code(key: String, listed: Vec<u8>, window: &mut Window, cx: &mut Context<Panel>) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder("Code, such as 0x87"));
    let view = cx.entity().downgrade();
    let first = std::cell::Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            input.update(cx, |state, cx| state.focus(window, cx));
        }
        let (typed, view, key, listed) = (input.clone(), view.clone(), key.clone(), listed.clone());
        dialog
            .title("Add a control")
            .child(Input::new(&input))
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().trigger(|b| b.label("Don't add")))
                    .child(DialogAction::new().child(ui::primary("add-control-ok", "Add control"))),
            )
            .on_ok(move |_, window, cx| {
                let text = typed.read(cx).value();
                let Some(code) = parse_code(&text).filter(|c| !SYSTEM_CODES.contains(c)) else {
                    let why = "Type a code from 0x00 to 0xFF that Seam can send, such as 0x87";
                    window.push_notification(refusal("Control not added", why), cx);
                    return false;
                };
                let mut codes = listed.clone();
                if !codes.contains(&code) {
                    codes.push(code);
                }
                let key = key.clone();
                let _ = view.update(cx, |panel, cx| {
                    let change = PrefsChange { extra_codes: Some(codes), ..PrefsChange::default() };
                    change_prefs(panel, &key, change, window, cx, |panel, window, cx| load(panel, false, window, cx));
                });
                true
            })
    });
}

/// A range slider moved: both ends are kept apart, shown as it moves and saved as it goes, one call at a time
/// with the newest range waiting behind it, so the keyboard saves too. The pair is filed under the low end's key.
fn range_moved(
    panel: &mut Panel,
    (id, key): (&str, &str),
    low: bool,
    at: u32,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    let (lo_key, hi_key): (Key, Key) = ((id.to_string(), RANGE_LOW), (id.to_string(), RANGE_HIGH));
    let (mut lo, mut hi) = (panel.levels.value(&lo_key).unwrap_or(0), panel.levels.value(&hi_key).unwrap_or(100));
    if low {
        lo = at.min(hi.saturating_sub(1));
    } else {
        hi = at.max(lo + 1).min(100);
    }
    panel.levels.hold(hi_key.clone());
    panel.levels.show(lo_key.clone(), lo);
    panel.levels.show(hi_key, hi);
    cx.notify();
    if panel.levels.begin(&lo_key, lo << 8 | hi) {
        send_range(panel, (id, key), lo << 8 | hi, window, cx);
    }
}

/// Save the range `packed` as `lo << 8 | hi`, then the one that waited behind it, if it differs.
fn send_range(panel: &mut Panel, (id, key): (&str, &str), packed: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let (lo_key, hi_key): (Key, Key) = ((id.to_string(), RANGE_LOW), (id.to_string(), RANGE_HIGH));
    // With no link to the tray the call says so and never answers, so the sliders are let go now.
    if panel.client.is_none() {
        panel.levels.finish(&lo_key, packed);
        panel.levels.release(&hi_key);
    }
    let change =
        PrefsChange { range: Some(seam::display::Range(packed >> 8, packed & 0xFF)), ..PrefsChange::default() };
    let owner = (id.to_string(), key.to_string());
    change_prefs(panel, key, change, window, cx, move |panel, window, cx| {
        match panel.levels.finish(&lo_key, packed) {
            Some(next) => send_range(panel, (&owner.0, &owner.1), next, window, cx),
            None => {
                panel.levels.release(&hi_key);
                // The Brightness slider on Screens maps through the range.
                super::screens::refresh_brightness(panel, window, cx);
            }
        }
    });
}

fn advanced(
    screen: &ScreenView,
    prefs: &ScreenPrefs,
    read: Option<&Read>,
    (panel, view): (&mut Panel, &Entity<Panel>),
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let p = palette(cx);
    let (id, key) = (screen.id.clone(), screen.key.clone());
    let ranges = {
        let ends = [
            (RANGE_LOW, true, prefs.range.0, "Lowest brightness", Some("Matches screens that light up differently")),
            (RANGE_HIGH, false, prefs.range.1, "Highest brightness", None),
        ];
        let mut rows = Vec::new();
        for (code, low, saved, title, about) in ends {
            let slider_key: Key = (id.clone(), code);
            panel.levels.read(slider_key.clone(), saved);
            let moved = {
                let (id, key) = (id.clone(), key.clone());
                move |panel: &mut Panel, at, _, window: &mut Window, cx: &mut Context<Panel>| {
                    range_moved(panel, (&id, &key), low, at, window, cx)
                }
            };
            let state = levels::slider(panel, &slider_key, moved, window, cx);
            let shown = panel.levels.value(&slider_key).unwrap_or(saved);
            let slider = ui::slider_with_value(&state, format!("{shown}%"), true, title, p);
            rows.push(row(title, about.map(Into::into), slider, p));
        }
        rows
    };
    let current = prefs.brightness_code();
    let mut codes: Vec<u8> = BRIGHTNESS_CODES
        .iter()
        .copied()
        .filter(|c| read.is_some_and(|r| r.caps.contains_key(c)) || prefs.caps.contains_key(c))
        .collect();
    if !codes.contains(&current) {
        codes.push(current);
        codes.sort_unstable();
    }
    let options: Vec<Choice> =
        codes.iter().map(|c| Choice::new(c.to_string(), format!("{} ({})", code_name(*c), hex(*c)))).collect();
    let code = {
        let (view, key) = (view.clone(), key.clone());
        ui::select(
            "ddc-brightness-code",
            "Brightness code",
            options,
            &current.to_string(),
            SELECT_WIDTH,
            cx,
            move |picked, window, cx| {
                let Ok(code) = picked.parse::<u8>() else { return };
                let key = key.clone();
                view.update(cx, |panel, cx| {
                    let change = PrefsChange { brightness_code: Some(Some(code)), ..PrefsChange::default() };
                    change_prefs(panel, &key, change, window, cx, |panel, window, cx| {
                        super::screens::refresh_brightness(panel, window, cx)
                    });
                });
            },
        )
    };
    let block = {
        let (view, key) = (view.clone(), key.clone());
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            let key = key.clone();
            view.update(cx, |panel, cx| {
                let change = PrefsChange { blocked: Some(on), ..PrefsChange::default() };
                change_prefs(panel, &key, change, window, cx, |panel, window, cx| {
                    load(panel, false, window, cx);
                    super::screens::refresh_brightness(panel, window, cx);
                });
            });
        };
        ui::switch("ddc-block", "Block DDC/CI on this screen", prefs.blocked, window, cx, toggle)
    };
    let add = {
        let (view, key, listed) = (view.clone(), key, prefs.extra_codes.clone());
        ui::secondary("ddc-add-code", "Add code", cx)
            .on_click(move |_, window, cx| view.update(cx, |_, cx| add_code(key.clone(), listed.clone(), window, cx)))
    };
    let mut rows = ranges;
    if prefs.can_wake() {
        let (view, id) = (view.clone(), id);
        let button = ui::secondary("ddc-wake", "Wake screen", cx)
            .on_click(move |_, window, cx| view.update(cx, |panel, cx| wake(panel, &id, window, cx)));
        rows.push(row("Wake from standby", Some("For a screen that doesn't wake by itself".into()), button, p));
    }
    rows.extend([
        row("Brightness code", Some("Change it if the brightness slider does nothing".into()), code, p),
        row("Block DDC/CI on this screen", Some("For a screen that slows down when asked".into()), block, p),
        row("Add a control by code", Some("For a control the screen doesn't list".into()), add, p),
    ]);
    section("Advanced", card(rows, p), p)
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let at = chosen(panel);
    let reading = panel.controls.reading.is_some();
    let again = ui::secondary("ddc-read-again", "Read controls again", cx)
        .disabled(at.is_none() || reading)
        .on_click(cx.listener(|panel, _, window, cx| load(panel, true, window, cx)));
    let header = ui::page_header(
        "Monitor controls",
        "Settings the screen keeps itself, over DDC/CI",
        Some("Monitor controls"),
        p,
        cx,
    )
    .child(div().flex_none().child(again));
    let linked = {
        let view = cx.entity();
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            view.update(cx, |panel, cx| panel.patch(json!({ "linked_brightness": on }), window, cx));
        };
        ui::switch(
            "ddc-linked-brightness",
            "Keep each screen's offset",
            panel.config.linked_brightness,
            window,
            cx,
            toggle,
        )
    };
    let all_screens = section(
        "All screens",
        card(
            vec![row(
                "Keep each screen's offset",
                Some("All screens in the quick panel moves every screen by the same amount".into()),
                linked,
                p,
            )],
            p,
        ),
        p,
    );
    let body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header).child(all_screens);
    let Some(at) = at else {
        return body.child(ui::description("Start Seam to see the screens", p));
    };
    let chips = chips("controls-pick", panel, at, |panel, window, cx| load(panel, false, window, cx), window, cx);
    let body = body.child(chips);
    let screen = panel.display[at].clone();
    let prefs = panel.config.screens.get(&screen.key).cloned().unwrap_or_default();
    let view = cx.entity();
    if !screen.active {
        return body.child(ui::note("Turn it on to change its settings", None, p));
    }
    if prefs.blocked {
        return body.child(advanced(&screen, &prefs, None, (panel, &view), window, cx));
    }
    let read = panel.controls.read.take().filter(|r| r.id == screen.id);
    let Some(read) = read else {
        return body.child(ui::note("Reading the screen's controls", None, p));
    };
    let page = if read.answers {
        let on = panel.controls.unnamed.contains(&screen.id);
        let unnamed = (on || lists_unnamed(&read, &prefs)).then(|| unnamed_row(&screen.id, on, &view, window, cx));
        let column = || div().flex().flex_col().gap(px(ui::SECTION_GAP)).flex_1().min_w_0();
        let left = column()
            .children(group_section(Group::Picture, "Picture", &read, None, (&mut *panel, &view), window, cx))
            .children(group_section(Group::Sound, "Sound", &read, None, (&mut *panel, &view), window, cx))
            .children(group_section(Group::Other, "Other controls", &read, unnamed, (&mut *panel, &view), window, cx));
        let pair = inputs::rows(&screen, &prefs, &read, (&*panel, &view), window, cx);
        let right = column()
            .children(group_section(Group::Input, "Input", &read, pair, (&mut *panel, &view), window, cx))
            .child(advanced(&screen, &prefs, Some(&read), (&mut *panel, &view), window, cx))
            .children(quick::section_for(&screen, &prefs, &read, &view, cx));
        div().flex().items_start().gap(px(ui::SECTION_GAP)).child(left).child(right)
    } else {
        div().child(ui::note(
            "This screen doesn't answer over DDC/CI. Turn on DDC/CI in its on-screen menu, then read controls again",
            None,
            p,
        ))
    };
    panel.controls.read = Some(read);
    body.child(page)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::parse_code;

    #[test]
    fn a_code_is_typed_in_hex_with_or_without_the_prefix() {
        assert_eq!(
            [" 0x87 ", "87", "0X8a", "0xE2", "0"].map(parse_code),
            [Some(0x87), Some(0x87), Some(0x8A), Some(0xE2), Some(0)]
        );
        assert_eq!(["", "0x", "0x100", "123", "zz", "-1", "0x8 7"].map(parse_code), [None; 7]);
    }
}
