//! The quick panel: a small window from the tray for the changes made every day. It is the settings
//! process in another mode, started on each click and gone when it closes, so nothing stays resident.
//! It reads what it shows once, when it opens, and every read and write goes through the tray's API.

mod model;
mod view;

use crate::pages::levels::{BRIGHTNESS, Key, Levels};
use crate::panel::error_text;
use gpui_kit::*;
use model::{ScreenRow, Workspace};
use seam::api::{CallError, Client};
use seam::config::Config;
use seam::display::nightlight::NightView;
use seam::display::vcp::{POWER_ON, VCP_POWER, percent};
use seam::display::{BrightnessState, ControlView, DisplayState, ValuesView};
use seam::quickpanel::{self, Screen};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

actions!(seam_quick, [Close]);

const CONTEXT: &str = "SeamQuick";
/// A move of the All screens slider this long after the last starts a new drag, which keeps the screens' levels
/// as they are then: offsets already lost to clamping before a pause stay lost.
const DRAG_GAP: Duration = Duration::from_millis(1000);
/// A window that was never given focus closes after this, so it can't stay up with nothing to close it.
const GIVE_UP_AFTER: Duration = Duration::from_secs(2);

/// Where a refusal shows, under the rows it belongs to.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Slot {
    /// A brightness or control of the screen with this id.
    Screen(String),
    /// Switch input on the screen with this id.
    Input(String),
    Night,
    Workspace,
    /// The All screens slider.
    All,
}

/// Where a refused write of the slider `key` says why: the All screens slider has no screen of its own.
fn slot_for(key: &Key) -> Slot {
    if *key == all_key() { Slot::All } else { Slot::Screen(key.0.clone()) }
}

/// The All screens slider.
fn all_key() -> Key {
    ("all-screens".to_string(), BRIGHTNESS)
}

/// The Night light Strength slider.
fn night_key() -> Key {
    ("night-strength".to_string(), 0)
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some(CONTEXT))]);
}

/// What the tray said when the panel started.
pub struct Loaded {
    client: Client,
    rows: Vec<ScreenRow>,
    night: Option<NightView>,
    workspaces: Vec<Workspace>,
    /// "Keep each screen's offset": All screens moves every screen by the same amount.
    linked: bool,
}

/// Ask the tray for everything the panel shows but the chosen controls' values. A tray that isn't
/// there, or won't give its settings or screens, leaves nothing to show.
pub fn load(token: &str) -> Option<Loaded> {
    let mut client = Client::connect("panel", Some(token)).ok()?;
    let mut ask = |method: &str| client.call(method, json!({})).ok();
    let config: Config = serde_json::from_value(ask("config.get")?).ok()?;
    let display: DisplayState = serde_json::from_value(ask("display.state")?).ok()?;
    let brightness = ask("brightness.get").and_then(|v| serde_json::from_value::<BrightnessState>(v).ok());
    let night = ask("night.state").and_then(|v| serde_json::from_value::<NightView>(v).ok());
    let workspaces = ask("workspaces.list").map(|v| model::workspaces(&v)).unwrap_or_default();
    let rows = model::screen_rows(&display.screens, &brightness.map(|b| b.screens).unwrap_or_default(), &config);
    Some(Loaded { client, rows, night: night.filter(|n| n.set_up), workspaces, linked: config.linked_brightness })
}

/// The panel's window, against the taskbar at `screen`: the card, 12 px in from the edges of the work area.
/// The window has nothing round the card, so no click lands on part of it that can't be seen.
pub fn open(loaded: Loaded, token: String, screen: Screen, look: WindowBackgroundAppearance, cx: &mut App) {
    let height = model::estimate_height(&loaded.rows, loaded.night.is_some(), !loaded.workspaces.is_empty());
    let gap = quickpanel::scaled(quickpanel::MARGIN, screen.dpi);
    let shown = height.min((screen.work.h - 2 * gap) as f32 * 96. / screen.dpi as f32);
    let width = quickpanel::CARD_WIDTH;
    let rect = quickpanel::place(
        screen.monitor,
        screen.work,
        (quickpanel::scaled(width, screen.dpi), quickpanel::scaled(shown, screen.dpi)),
        screen.hint,
        gap,
    );
    let logical = |v: i32| px(v as f32 * 96. / screen.dpi as f32);
    let at = point(logical(rect.x), logical(rect.y));
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(quickpanel::TITLE.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        // Where it goes already, in logical pixels, so it doesn't show elsewhere first. Win32 then sets
        // the exact physical rect straight after.
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(at, size(px(width), px(shown))))),
        display_id: Some(DisplayId::new(screen.handle)),
        kind: WindowKind::PopUp,
        window_background: look,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let opening =
        open_window(options, cx, move |window, cx| cx.new(|cx| Quick::new(loaded, token, screen, shown, window, cx)));
    cx.spawn(async move |cx| {
        if opening.await.is_err() {
            cx.update(|cx| cx.quit());
            return;
        }
        // gpui only hears about the new size if it isn't mid-update when Win32 sends it, which it isn't
        // here, between updates.
        quickpanel::place_window(rect);
    })
    .detach();
}

/// The All screens slider's drag with the screens linked: where it and each screen were when it began, so
/// every move is worked out from there and a screen that stopped at 0 or 100 comes back to its offset.
struct LinkedDrag {
    last: Instant,
    from: u32,
    levels: Vec<(String, u32)>,
}

pub struct Quick {
    client: Arc<Mutex<Client>>,
    token: String,
    rows: Vec<ScreenRow>,
    night: Option<NightView>,
    workspaces: Vec<Workspace>,
    linked: bool,
    drag: Option<LinkedDrag>,
    levels: Levels,
    /// What the mouse wheel has turned that isn't a whole notch yet.
    wheel: model::Wheel,
    /// The chosen controls of each screen, by its id, once read. A screen not here is still being read.
    values: HashMap<String, Vec<ControlView>>,
    refused: HashMap<Slot, String>,
    focus: FocusHandle,
    /// How tall what is drawn is, which the last frame measured.
    natural: Rc<Cell<f32>>,
    /// How tall the window is, in logical pixels.
    shown: f32,
    at: Screen,
    /// The window has had focus, so losing it now closes it.
    was_active: bool,
    /// An answer is awaited before the panel closes, so losing focus doesn't.
    closing: bool,
    _subscriptions: Vec<Subscription>,
}

impl Quick {
    fn new(
        loaded: Loaded,
        token: String,
        at: Screen,
        shown: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Quick {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let Loaded { client, rows, night, workspaces, linked } = loaded;
        let mut levels = Levels::default();
        for row in &rows {
            if let Some(level) = row.brightness {
                levels.read((row.id.clone(), BRIGHTNESS), level);
            }
        }
        if let Some(average) = model::all_screens_level(&rows) {
            levels.read(all_key(), average);
        }
        if let Some(night) = night {
            levels.read(night_key(), night.strength);
        }
        let subscriptions = vec![cx.observe_window_activation(window, |this, window, cx| this.activation(window, cx))];
        let ids: Vec<String> = rows.iter().filter(|r| !r.codes.is_empty()).map(|r| r.id.clone()).collect();
        let mut quick = Quick {
            client: Arc::new(Mutex::new(client)),
            token,
            rows,
            night,
            workspaces,
            linked,
            drag: None,
            levels,
            wheel: model::Wheel::default(),
            values: HashMap::new(),
            refused: HashMap::new(),
            focus,
            natural: Rc::new(Cell::new(0.)),
            shown,
            at,
            was_active: false,
            closing: false,
            _subscriptions: subscriptions,
        };
        for id in ids {
            quick.read_controls(id, window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(GIVE_UP_AFTER).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.was_active {
                    this.close(window, cx);
                }
            });
        })
        .detach();
        quick
    }

    /// Losing focus closes the panel, once it has had it.
    fn activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            self.was_active = true;
        } else if self.was_active && !self.closing {
            self.close(window, cx);
        }
    }

    /// Close the panel, which ends this process. The stamp is what the next tray click is checked against.
    fn close(&mut self, window: &mut Window, _: &mut Context<Self>) {
        quickpanel::note_closed();
        window.remove_window();
    }

    /// Fit the window to what was drawn, against the same corner of the work area.
    fn fit(&mut self, cx: &mut Context<Self>) {
        let natural = self.natural.get();
        if natural <= 0. {
            return;
        }
        let dpi = self.at.dpi;
        let gap = quickpanel::scaled(quickpanel::MARGIN, dpi);
        let most = (self.at.work.h - 2 * gap) as f32 * 96. / dpi as f32;
        // The window is what was drawn and its border.
        let wanted = (natural + 2.).min(most);
        if (wanted - self.shown).abs() < 1. {
            return;
        }
        self.shown = wanted;
        let width = quickpanel::scaled(quickpanel::CARD_WIDTH, dpi);
        let size = (width, quickpanel::scaled(wanted, dpi));
        let rect = quickpanel::place(self.at.monitor, self.at.work, size, self.at.hint, gap);
        cx.spawn(async move |_, _| {
            quickpanel::place_window(rect);
        })
        .detach();
    }

    /// Call the tray off the UI thread, then carry on here with the answer.
    fn call(
        &self,
        method: &'static str,
        params: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Quick, Result<Value, CallError>, &mut Window, &mut Context<Quick>) + 'static,
    ) {
        let client = self.client.clone();
        let answer = cx.background_executor().spawn(async move {
            match client.lock() {
                Ok(mut c) => c.call(method, params),
                Err(_) => Err(CallError::Io(std::io::ErrorKind::BrokenPipe.into())),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = answer.await;
            let _ = this.update_in(cx, |this, window, cx| then(this, result, window, cx));
        })
        .detach();
    }

    fn refuse(&mut self, slot: Slot, error: &CallError, cx: &mut Context<Self>) {
        self.refused.insert(slot, error_text(error));
        cx.notify();
    }

    /// Read the values of a screen's chosen controls. A screen that doesn't answer shows "No answer".
    fn read_controls(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let codes = self.rows.iter().find(|r| r.id == id).map(|r| r.codes.clone()).unwrap_or_default();
        self.call("ddc.values", json!({ "id": id }), window, cx, move |this, result, _, cx| {
            let read = result.ok().and_then(|v| serde_json::from_value::<ValuesView>(v).ok());
            let chosen: Vec<ControlView> =
                read.map(|v| v.values).unwrap_or_default().into_iter().filter(|c| codes.contains(&c.code)).collect();
            for c in chosen.iter().filter(|c| c.values.is_empty()) {
                if let Some(pct) = c.current.zip(c.max).and_then(percent) {
                    this.levels.read((id.clone(), u16::from(c.code)), pct);
                }
            }
            this.values.insert(id, chosen);
            cx.notify();
        });
    }

    /// Look at each screen's brightness again, after one that wasn't taken.
    fn read_brightness(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.call("brightness.get", json!({}), window, cx, |this, result, _, cx| {
            let state = result.ok().and_then(|v| serde_json::from_value::<BrightnessState>(v).ok());
            for view in state.into_iter().flat_map(|s| s.screens) {
                if let Some(level) = view.level {
                    this.levels.read((view.id, BRIGHTNESS), level);
                }
            }
            // The All screens slider goes back to where the screens are.
            let mut rows = this.rows.clone();
            for row in rows.iter_mut().filter(|r| r.brightness.is_some()) {
                row.brightness = this.levels.value(&(row.id.clone(), BRIGHTNESS));
            }
            if let Some(average) = model::all_screens_level(&rows) {
                this.levels.read(all_key(), average);
            }
            cx.notify();
        });
    }

    /// A brightness or control slider moved to `value`: the screens follow the All screens slider, and the
    /// value is sent, one call at a time, with the newest waiting behind it.
    fn move_level(&mut self, key: Key, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        if key == all_key() && self.linked {
            self.move_linked(value, window, cx);
            return;
        }
        // A screen moved by itself: the next All screens move starts from where the screens are now.
        self.drag = None;
        self.levels.show(key.clone(), value);
        if key == all_key() {
            for row in self.rows.iter().filter(|r| r.brightness.is_some()) {
                self.levels.show((row.id.clone(), BRIGHTNESS), value);
            }
        }
        cx.notify();
        if self.levels.begin(&key, value) {
            self.send_level(key, value, window, cx);
        }
    }

    /// The All screens slider moved to `value` with the screens linked: each screen goes by the same amount,
    /// and is sent its own level, so the offsets between them stay.
    fn move_linked(&mut self, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.as_ref().is_none_or(|d| d.last.elapsed() > DRAG_GAP) {
            let levels = self
                .rows
                .iter()
                .filter(|r| r.brightness.is_some())
                .filter_map(|r| Some((r.id.clone(), self.levels.value(&(r.id.clone(), BRIGHTNESS))?)))
                .collect();
            self.drag =
                Some(LinkedDrag { last: Instant::now(), from: self.levels.value(&all_key()).unwrap_or(value), levels });
        }
        self.levels.show(all_key(), value);
        let Some(drag) = self.drag.as_mut() else { return };
        drag.last = Instant::now();
        for (id, level) in model::linked_levels(&drag.levels, drag.from, value) {
            let key = (id, BRIGHTNESS);
            self.levels.show(key.clone(), level);
            if self.levels.begin(&key, level) {
                self.send_level(key, level, window, cx);
            }
        }
        cx.notify();
    }

    fn send_level(&mut self, key: Key, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        let (id, code) = (key.0.clone(), key.1);
        let (method, params) = if key == all_key() {
            ("brightness.set", json!({ "level": value }))
        } else if code == BRIGHTNESS {
            ("brightness.set", json!({ "id": id, "level": value }))
        } else {
            ("ddc.set", json!({ "id": id, "code": code, "value": value }))
        };
        self.call(method, params, window, cx, move |this, result, window, cx| {
            let next = this.levels.finish(&key, value);
            if let Err(e) = &result {
                this.refuse(slot_for(&key), e, cx);
                // The slider shows what it was moved to, which the screen didn't take: look again.
                if code == BRIGHTNESS {
                    this.read_brightness(window, cx);
                } else {
                    this.read_controls(id, window, cx);
                }
            } else {
                this.refused.remove(&slot_for(&key));
            }
            if let Some(next) = next {
                this.send_level(key, next, window, cx);
            }
        });
    }

    /// A control with a list, or Mute, set to `value`.
    fn pick_value(&mut self, id: String, code: u8, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        let params = json!({ "id": id, "code": code, "value": value });
        self.call("ddc.set", params, window, cx, move |this, result, window, cx| match result {
            Ok(_) => {
                let shown = this.values.get_mut(&id).and_then(|v| v.iter_mut().find(|c| c.code == code));
                if let Some(control) = shown {
                    control.current = Some(value);
                }
                this.refused.remove(&Slot::Screen(id));
                cx.notify();
            }
            Err(e) => {
                this.refuse(Slot::Screen(id.clone()), &e, cx);
                this.read_controls(id, window, cx);
            }
        });
    }

    /// Wake a screen from standby, the way its own button would.
    fn wake_screen(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let params = json!({ "id": id, "code": VCP_POWER, "value": POWER_ON });
        self.call("ddc.set", params, window, cx, move |this, result, _, cx| {
            match result {
                Ok(_) => this.refused.remove(&Slot::Screen(id)),
                Err(e) => this.refused.insert(Slot::Screen(id), error_text(&e)),
            };
            cx.notify();
        });
    }

    fn switch_input(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.call("input.switch", json!({ "screen": id }), window, cx, move |this, result, window, cx| match result {
            Ok(_) => {
                this.refused.remove(&Slot::Input(id.clone()));
                // The Input control, if it is one of the chosen, shows the new input.
                if this.rows.iter().any(|r| r.id == id && !r.codes.is_empty()) {
                    this.read_controls(id, window, cx);
                }
                cx.notify();
            }
            Err(e) => this.refuse(Slot::Input(id), &e, cx),
        });
    }

    /// What Night light says now: after a change, or after one that was refused.
    fn learn_night(&mut self, value: Value, cx: &mut Context<Self>) {
        if let Ok(night) = serde_json::from_value::<NightView>(value) {
            self.levels.read(night_key(), night.strength);
            self.night = Some(night);
        }
        cx.notify();
    }

    /// What a change to Night light answered: the new state, or why not, and the controls go back to what
    /// Windows reports.
    fn night_answer(&mut self, result: Result<Value, CallError>, window: &mut Window, cx: &mut Context<Self>) {
        match result {
            Ok(value) => {
                self.refused.remove(&Slot::Night);
                self.learn_night(value, cx);
            }
            Err(e) => {
                self.refuse(Slot::Night, &e, cx);
                self.call("night.state", json!({}), window, cx, |this, result, _, cx| {
                    if let Ok(value) = result {
                        this.learn_night(value, cx);
                    }
                });
            }
        }
    }

    fn set_night(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.call("night.set", json!({ "on": on }), window, cx, |this, result, window, cx| {
            this.night_answer(result, window, cx)
        });
    }

    fn move_strength(&mut self, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.levels.show(night_key(), value);
        cx.notify();
        if self.levels.begin(&night_key(), value) {
            self.send_strength(value, window, cx);
        }
    }

    fn send_strength(&mut self, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.call("night.set", json!({ "strength": value }), window, cx, move |this, result, window, cx| {
            let next = this.levels.finish(&night_key(), value);
            this.night_answer(result, window, cx);
            if let Some(next) = next {
                this.send_strength(next, window, cx);
            }
        });
    }

    /// Switch to a workspace the way a shortcut does, and close once it has.
    fn switch_workspace(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.closing = true;
        self.call("workspace.switch", json!({ "id": id }), window, cx, |this, result, window, cx| match result {
            Ok(_) => this.close(window, cx),
            Err(e) => {
                this.closing = false;
                this.refuse(Slot::Workspace, &e, cx);
            }
        });
    }

    /// Close, then turn the displays off, so the panel isn't what is on them when they come back.
    fn displays_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closing = true;
        quickpanel::hide_window();
        self.call("displays.off", json!({}), window, cx, |this, _, window, cx| this.close(window, cx));
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        quickpanel::allow_foreground();
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(["--token", &self.token]).spawn();
        }
        self.close(window, cx);
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::{Slot, all_key, night_key, slot_for};

    #[test]
    fn a_refused_write_says_why_under_the_row_it_came_from() {
        // The All screens slider has no screen: its reason shows under its own row.
        assert!(slot_for(&all_key()) == Slot::All);
        assert!(slot_for(&("screen-1".to_string(), 0x100)) == Slot::Screen("screen-1".into()));
        assert!(slot_for(&("screen-1".to_string(), 0x12)) == Slot::Screen("screen-1".into()));
        // The Night light slider is told apart by its caller, not by this.
        assert!(slot_for(&night_key()) != Slot::All);
    }
}
