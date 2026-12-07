//! The sliders of Screens and Monitor controls: a screen's brightness, and the controls it lists.
//! A slider sends as it moves, but one call to the tray at a time: while it waits for an answer
//! only the newest value is kept, and sent when the answer comes.

use crate::panel::{Panel, error_text, refusal};
use gpui_kit::component::WindowExt;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;
use serde_json::json;
use std::collections::HashMap;

/// A slider: the screen's id, and the code it sets or one of the numbers below.
pub type Key = (String, u16);

/// The brightness, which isn't a code a screen lists.
pub const BRIGHTNESS: u16 = 0x100;
/// The lowest and the highest of a screen's brightness range.
pub const RANGE_LOW: u16 = 0x101;
pub const RANGE_HIGH: u16 = 0x102;

#[derive(Default)]
pub struct Levels {
    sliders: HashMap<Key, Entity<SliderState>>,
    /// What each slider shows: what it was last moved to, else what the screen said.
    shown: HashMap<Key, u32>,
    /// A slider with a value on its way to the tray, and the newest value waiting behind it.
    sending: HashMap<Key, Option<u32>>,
    subscriptions: Vec<Subscription>,
}

impl Levels {
    /// What the screen said. A slider being moved keeps the value it was moved to.
    pub fn read(&mut self, key: Key, value: u32) {
        if !self.sending.contains_key(&key) {
            self.shown.insert(key, value);
        }
    }

    /// What the slider shows.
    pub fn value(&self, key: &Key) -> Option<u32> {
        self.shown.get(key).copied()
    }

    /// A slider is being moved: what the screen says doesn't move it, until it is released.
    pub fn hold(&mut self, key: Key) {
        self.sending.entry(key).or_insert(None);
    }

    pub fn release(&mut self, key: &Key) {
        self.sending.remove(key);
    }

    /// Show `value`, as a slider moved to it.
    pub fn show(&mut self, key: Key, value: u32) {
        self.shown.insert(key, value);
    }
}

/// The slider for `key`, made when it is first needed. `moved` gets each value it is moved to, and
/// whether it was let go.
pub fn slider(
    panel: &mut Panel,
    key: &Key,
    moved: impl Fn(&mut Panel, u32, bool, &mut Window, &mut Context<Panel>) + 'static,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Entity<SliderState> {
    let value = panel.levels.value(key).unwrap_or(100);
    if let Some(state) = panel.levels.sliders.get(key) {
        if state.read(cx).value().end() as u32 != value {
            state.update(cx, |state, cx| state.set_value(value as f32, window, cx));
        }
        return state.clone();
    }
    let state = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(value as f32));
    let subscription = cx.subscribe_in(&state, window, move |this, _, event: &SliderEvent, window, cx| {
        let (SliderEvent::Change(at) | SliderEvent::Release(at)) = event;
        moved(this, at.end() as u32, matches!(event, SliderEvent::Release(_)), window, cx);
    });
    panel.levels.subscriptions.push(subscription);
    panel.levels.sliders.insert(key.clone(), state.clone());
    state
}

/// A brightness or control slider moved to `value`: send it to the tray.
pub fn send(panel: &mut Panel, key: &Key, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    panel.levels.show(key.clone(), value);
    cx.notify();
    // A call is on its way: this value goes after it, in place of any that waited.
    if let Some(waiting) = panel.levels.sending.get_mut(key) {
        *waiting = Some(value);
        return;
    }
    panel.levels.sending.insert(key.clone(), None);
    call(panel, key.clone(), value, window, cx);
}

fn call(panel: &Panel, key: Key, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    let (id, code) = (key.0.clone(), key.1);
    let (method, params, title) = match code {
        BRIGHTNESS => ("brightness.set", json!({ "id": id, "level": value }), "Brightness not changed"),
        _ => ("ddc.set", json!({ "id": id, "code": code, "value": value }), "Setting not changed"),
    };
    panel.call(method, params, window, cx, move |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal(title, &error_text(&e)), cx);
            // The slider shows what it was moved to, which the screen didn't take: look again.
            if code == BRIGHTNESS {
                super::screens::refresh_brightness(panel, window, cx);
            } else {
                super::monitor_controls::load(panel, false, window, cx);
            }
        }
        match panel.levels.sending.remove(&key).flatten() {
            Some(next) if next != value => {
                panel.levels.sending.insert(key.clone(), None);
                call(panel, key, next, window, cx);
            }
            _ => {}
        }
    });
}
