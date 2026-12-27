//! Recording a shortcut, and giving the ones with no keys suggested ones.

use super::catalog;
use super::clash;
use crate::pages::{monitor_controls, screens, workspaces};
use crate::panel::Panel;
use gpui_kit::*;
use seam::hotkey;
use serde_json::{Map, Value, json};

/// Keys just saved that something else holds. They work or not, as before, and the row says why.
pub struct Clash {
    pub action: String,
    /// What holds them and what to do, for the line under the row.
    pub message: String,
}

/// The config form of a keystroke, or `None` for a key Seam can't register.
fn combo_of(k: &Keystroke) -> Option<String> {
    let key = match k.key.as_str() {
        "left" | "right" | "up" | "down" | "space" | "tab" | "enter" | "home" | "end" | "delete" | "insert" => {
            let mut c = k.key.chars();
            c.next().map(|first| first.to_ascii_uppercase().to_string() + c.as_str())?
        }
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        key => key.to_ascii_uppercase(),
    };
    with_modifiers(&k.modifiers, key)
}

/// The config's name of a mouse button a shortcut can have. Left and right have none.
fn button_name(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Middle => Some("MiddleMouse"),
        MouseButton::Navigate(NavigationDirection::Back) => Some("Mouse4"),
        MouseButton::Navigate(NavigationDirection::Forward) => Some("Mouse5"),
        MouseButton::Left | MouseButton::Right => None,
    }
}

/// The key with the modifiers held, or `None` when Seam can't register that.
fn with_modifiers(m: &Modifiers, key: String) -> Option<String> {
    let parts = [(m.control, "Ctrl"), (m.shift, "Shift"), (m.alt, "Alt"), (m.platform, "Win")];
    let held = parts.iter().filter(|(on, _)| *on).map(|(_, name)| name.to_string());
    let combo = held.chain([key]).collect::<Vec<_>>().join("+");
    hotkey::parse(&combo).map(|_| combo)
}

/// Ctrl+Alt is AltGr on many layouts, so it can eat a typed character.
fn types_characters(combo: &str) -> bool {
    let printable = combo.rsplit('+').next().is_some_and(|key| key.chars().count() == 1);
    combo.contains("Ctrl") && combo.contains("Alt") && !combo.contains("Shift") && printable
}

pub fn stop_recording(panel: &mut Panel) {
    panel.recording = None;
    panel.recorder = None;
    panel.clash = None;
}

/// Set or clear one shortcut. A workspace's is saved with the workspace, a display preset's with the
/// preset, a screen's input switch with the screen, the rest with the settings.
fn save(panel: &mut Panel, action: &str, value: Value, window: &mut Window, cx: &mut Context<Panel>) {
    let combo = value.as_str().map(String::from);
    if let Some(id) = action.strip_prefix("workspace:") {
        workspaces::set_hotkey(panel, id, combo, window, cx);
    } else if let Some(id) = action.strip_prefix("preset:") {
        screens::presets::set_hotkey(panel, id, combo, window, cx);
    } else if let Some(key) = action.strip_prefix("input:") {
        monitor_controls::set_input_hotkey(panel, key, combo, window, cx);
    } else {
        panel.patch(json!({ "hotkeys": { action: value } }), window, cx);
    }
}

/// The shortcuts that aren't a field of `hotkeys`.
fn kept_apart(action: &str) -> bool {
    action.starts_with("workspace:") || action.starts_with("preset:") || action.starts_with("input:")
}

fn finish(panel: &mut Panel, action: &str, value: Value, window: &mut Window, cx: &mut Context<Panel>) {
    stop_recording(panel);
    panel.hotkey_warning = value.as_str().is_some_and(types_characters).then(|| action.to_string());
    save(panel, action, value, window, cx);
}

/// Save the keys or the mouse button just pressed, and say what else holds them.
fn record(panel: &mut Panel, action: &str, combo: String, window: &mut Window, cx: &mut Context<Panel>) {
    let message = clash::conflict(&combo, action, &catalog::items(panel));
    finish(panel, action, json!(combo), window, cx);
    panel.clash = message.map(|message| Clash { action: action.to_string(), message });
}

/// While recording, takes a press of the middle or a side button anywhere in the window, ahead of what is
/// under the pointer and of the back button's own use. Without Ctrl, Alt or Win held it does nothing. gpui
/// doesn't hear a side button over the title bar.
/// Goes first in the window, so its listener is asked before any other.
pub fn catch_mouse(panel: &Panel, cx: &mut Context<Panel>) -> Option<impl IntoElement + use<>> {
    let action = panel.recording.clone()?;
    let view = cx.entity().downgrade();
    let listen = move |event: &MouseDownEvent, phase: DispatchPhase, window: &mut Window, cx: &mut App| {
        let Some(button) = button_name(event.button).filter(|_| phase == DispatchPhase::Capture) else { return };
        cx.stop_propagation();
        let Some(combo) = with_modifiers(&event.modifiers, button.to_string()) else { return };
        let _ = view.update(cx, |panel, cx| {
            // A second press before the next frame finds the recording over.
            if panel.recording.as_deref() == Some(action.as_str()) {
                record(panel, &action, combo, window, cx);
                cx.notify();
            }
        });
    };
    Some(canvas(|_, _, _| {}, move |_, _, window, _| window.on_mouse_event(listen)).absolute().size_0())
}

/// Listens ahead of every key binding, so Tab and Ctrl+C can be recorded too.
pub fn start_recording(panel: &mut Panel, action: String, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    panel.recording = Some(action.clone());
    panel.clash = None;
    panel.hotkey_warning = None;
    panel.recorder = Some(cx.intercept_keystrokes(move |event, window, cx| {
        let key = event.keystroke.clone();
        if ["shift", "control", "alt", "platform", "function"].contains(&key.key.as_str()) {
            return;
        }
        cx.stop_propagation();
        let _ = view.update(cx, |panel, cx| {
            match key.key.as_str() {
                "escape" => stop_recording(panel),
                "backspace" => finish(panel, &action, Value::Null, window, cx),
                _ => {
                    if let Some(combo) = combo_of(&key) {
                        record(panel, &action, combo, window, cx);
                    }
                }
            }
            cx.notify();
        });
    }));
    cx.notify();
}

/// Give every shortcut with no keys a suggestion, with Undo.
pub fn use_suggested(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let chosen = clash::suggest(&catalog::items(panel));
    if chosen.is_empty() {
        return;
    }
    let hotkeys: Map<String, Value> = chosen
        .iter()
        .filter(|(action, _)| !kept_apart(action))
        .map(|(action, keys)| (action.clone(), json!(keys)))
        .collect();
    if !hotkeys.is_empty() {
        panel.patch(json!({ "hotkeys": hotkeys }), window, cx);
    }
    for (action, keys) in chosen.iter().filter(|(action, _)| kept_apart(action)) {
        save(panel, action, json!(keys), window, cx);
    }
    let plural = if chosen.len() == 1 { "" } else { "s" };
    let message = format!("Set {} shortcut{plural}", chosen.len());
    panel.offer_undo(
        message,
        move |panel, window, cx| {
            // A shortcut changed since stays as it is.
            let now = catalog::items(panel);
            for (action, keys) in &chosen {
                let same = now.iter().any(|i| i.action == *action && i.combo.as_ref() == Some(keys));
                if same {
                    save(panel, action, Value::Null, window, cx);
                }
            }
        },
        window,
        cx,
    );
}

#[cfg(test)]
mod tests {
    // Not all of `super`: gpui has a `test` of its own.
    use super::{button_name, with_modifiers};
    use gpui_kit::{Modifiers, MouseButton, NavigationDirection};
    use seam::hotkey;

    fn held(control: bool, alt: bool, shift: bool, platform: bool) -> Modifiers {
        Modifiers { control, alt, shift, platform, ..Modifiers::default() }
    }

    #[test]
    fn a_recorded_mouse_button_is_one_seam_reads_back() {
        let buttons = [
            (MouseButton::Middle, "MiddleMouse", 0x04),
            (MouseButton::Navigate(NavigationDirection::Back), "Mouse4", 0x05),
            (MouseButton::Navigate(NavigationDirection::Forward), "Mouse5", 0x06),
        ];
        for (button, name, vk) in buttons {
            assert_eq!(button_name(button), Some(name));
            let combo = with_modifiers(&held(true, true, true, true), name.to_string()).unwrap();
            assert_eq!(combo, format!("Ctrl+Shift+Alt+Win+{name}"));
            let read = hotkey::parse(&combo).unwrap();
            assert!(read.is_mouse() && read.vk == vk, "{combo}");
        }
    }

    #[test]
    fn left_right_and_a_button_with_no_modifier_record_nothing() {
        assert_eq!(button_name(MouseButton::Left), None);
        assert_eq!(button_name(MouseButton::Right), None);
        assert_eq!(with_modifiers(&held(false, false, false, false), "Mouse4".into()), None);
        assert_eq!(with_modifiers(&held(false, false, true, false), "Mouse4".into()), None);
    }
}
