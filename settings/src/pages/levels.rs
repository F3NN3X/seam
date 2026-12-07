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

    /// Forget every call in flight: the link to the tray changed, so none will be answered.
    pub fn clear_sending(&mut self) {
        self.sending.clear();
    }

    /// A value is to be sent for `key`. True: nothing is in flight, so send it now. False: a call is
    /// on its way, and this value waits behind it in place of any that waited.
    pub(crate) fn begin(&mut self, key: &Key, value: u32) -> bool {
        match self.sending.get_mut(key) {
            Some(waiting) => {
                *waiting = Some(value);
                false
            }
            None => {
                self.sending.insert(key.clone(), None);
                true
            }
        }
    }

    /// The call for `key` that sent `sent` was answered: the value to send next, if one waited and
    /// differs. Otherwise the slider is free.
    pub(crate) fn finish(&mut self, key: &Key, sent: u32) -> Option<u32> {
        let next = self.sending.remove(key).flatten().filter(|next| *next != sent)?;
        self.sending.insert(key.clone(), None);
        Some(next)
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
    panel.levels.slider(key, moved, window, cx)
}

impl Levels {
    /// The slider for `key` of a view `V`, made when it is first needed. The settings window and the quick
    /// panel both keep theirs here.
    pub fn slider<V: 'static>(
        &mut self,
        key: &Key,
        moved: impl Fn(&mut V, u32, bool, &mut Window, &mut Context<V>) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<SliderState> {
        let value = self.value(key).unwrap_or(100);
        if let Some(state) = self.sliders.get(key) {
            // Not while it is being moved or its value is on its way: it shows what it was moved to.
            let held = self.sending.contains_key(key);
            if !held && state.read(cx).value().end() as u32 != value {
                state.update(cx, |state, cx| state.set_value(value as f32, window, cx));
            }
            return state.clone();
        }
        let state = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(value as f32));
        let subscription = cx.subscribe_in(&state, window, move |this, _, event: &SliderEvent, window, cx| {
            let (SliderEvent::Change(at) | SliderEvent::Release(at)) = event;
            moved(this, at.end() as u32, matches!(event, SliderEvent::Release(_)), window, cx);
        });
        self.subscriptions.push(subscription);
        self.sliders.insert(key.clone(), state.clone());
        state
    }
}

impl Levels {
    /// Move the slider for `key`, if it has been made, to `value`: for a change that didn't come from the
    /// slider, such as the mouse wheel. It sends nothing.
    pub fn move_slider<V: 'static>(&self, key: &Key, value: u32, window: &mut Window, cx: &mut Context<V>) {
        if let Some(state) = self.sliders.get(key) {
            state.update(cx, |state, cx| state.set_value(value as f32, window, cx));
        }
    }
}

/// A brightness or control slider moved to `value`: send it to the tray.
pub fn send(panel: &mut Panel, key: &Key, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    panel.levels.show(key.clone(), value);
    cx.notify();
    if panel.levels.begin(key, value) {
        call(panel, key.clone(), value, window, cx);
    }
}

fn call(panel: &mut Panel, key: Key, value: u32, window: &mut Window, cx: &mut Context<Panel>) {
    // With no link to the tray the call says so and never answers, so the slider is let go now.
    if panel.client.is_none() {
        panel.levels.finish(&key, value);
    }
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
        if let Some(next) = panel.levels.finish(&key, value) {
            call(panel, key, next, window, cx);
        }
    });
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::{Key, Levels};

    fn key() -> Key {
        ("m".to_string(), 0x12)
    }

    #[test]
    fn one_call_is_in_flight_and_only_the_newest_value_waits_behind_it() {
        let mut levels = Levels::default();
        assert!(levels.begin(&key(), 50));
        assert!(!levels.begin(&key(), 60) && !levels.begin(&key(), 70));
        // The first answer: the newest value goes next, and the slider stays held.
        assert_eq!(levels.finish(&key(), 50), Some(70));
        assert!(!levels.begin(&key(), 80));
        assert_eq!(levels.finish(&key(), 70), Some(80));
        // Nothing waited: the slider is free, and the next value is sent at once.
        assert_eq!(levels.finish(&key(), 80), None);
        assert!(levels.begin(&key(), 90));
    }

    #[test]
    fn a_value_that_waited_and_matches_the_one_sent_is_not_sent_again() {
        let mut levels = Levels::default();
        assert!(levels.begin(&key(), 50));
        assert!(!levels.begin(&key(), 60) && !levels.begin(&key(), 50));
        assert_eq!(levels.finish(&key(), 50), None);
        assert!(levels.begin(&key(), 50));
    }

    #[test]
    fn a_slider_is_held_only_while_a_call_is_pending() {
        let mut levels = Levels::default();
        assert!(levels.begin(&key(), 10));
        // The link changed: nothing will answer, and the slider is free.
        levels.clear_sending();
        assert!(levels.begin(&key(), 20));
        // No link: the value is let go at once.
        assert_eq!(levels.finish(&key(), 20), None);
        assert!(levels.begin(&key(), 30));
    }

    #[test]
    fn what_the_screen_says_doesnt_move_a_slider_that_is_held() {
        let mut levels = Levels::default();
        levels.show(key(), 40);
        assert!(levels.begin(&key(), 40));
        levels.read(key(), 80);
        assert_eq!(levels.value(&key()), Some(40));
        levels.finish(&key(), 40);
        levels.read(key(), 80);
        assert_eq!(levels.value(&key()), Some(80));
    }
}
