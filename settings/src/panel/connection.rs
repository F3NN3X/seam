//! Talking to the tray: the link, calls, config patches and undo.

use super::*;
use seam::api::Event;
use seam::config::diff_patch;
use seam::monitors;
use serde_json::Value;
use std::sync::mpsc::Receiver;

impl Panel {
    /// Ask Windows about the startup task. It blocks, so it runs off the UI thread.
    pub(super) fn refresh_startup(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let state = cx.background_executor().spawn(async { package::startup_state() }).await;
            let _ = this.update(cx, |this, cx| {
                this.startup = state;
                cx.notify();
            });
        })
        .detach();
    }

    /// Turn the Store copy's startup task on or off.
    pub fn set_startup(&self, on: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let state = cx.background_executor().spawn(async move { package::set_startup(on) }).await;
            let _ = this.update(cx, |this, cx| {
                this.startup = state.or(this.startup);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn bind_keys(cx: &mut App) {
        cx.bind_keys([
            KeyBinding::new("ctrl-f", FocusSearch, Some(CONTEXT)),
            KeyBinding::new("escape", ClearSearch, Some(CONTEXT)),
            KeyBinding::new("alt-left", GoBack, Some(CONTEXT)),
            KeyBinding::new("f6", NextRegion, Some(CONTEXT)),
            KeyBinding::new("shift-f6", PreviousRegion, Some(CONTEXT)),
        ]);
        pages::zone_editor::bind_keys(cx);
    }

    /// Stay connected, and redraw from events. There's no polling.
    pub(super) fn link(&self, window: &Window, cx: &mut Context<Self>) -> Task<()> {
        let token = self.token.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let session = {
                    let token = token.clone();
                    cx.background_executor().spawn(async move { connect(&token) }).await
                };
                let Ok((client, events, state, config)) = session else {
                    let linked = this.update(cx, |this, cx| {
                        this.client = None;
                        this.link_tried = true;
                        this.levels.clear_sending();
                        this.moving = false;
                        this.set_state(None);
                        this.setup_unlinked(cx);
                        cx.notify();
                    });
                    if linked.is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    continue;
                };
                let client = Arc::new(Mutex::new(client));
                let accepted = this.update_in(cx, |this, window, cx| {
                    // A new tray has a new token, so this panel can't change settings.
                    // Ask for a fresh one.
                    if this.was_linked {
                        crate::restart_panel(cx);
                        return false;
                    }
                    this.was_linked = true;
                    this.link_tried = true;
                    this.client = Some(client.clone());
                    this.levels.clear_sending();
                    this.moving = false;
                    if this.apply(state, config) {
                        this.open_setup(window, cx);
                    }
                    this.refresh_folder(cx);
                    pages::workspaces::refresh_wallpaper(this, cx);
                    // A change may be waiting to be kept from before this window opened.
                    pages::screens::refresh(this, window, cx);
                    if this.page == Page::Screens {
                        pages::screens::refresh_brightness(this, window, cx);
                    }
                    if this.page == Page::NightAndTiming {
                        pages::night_and_timing::open(this, window, cx);
                    }
                    if this.page == Page::Overview {
                        pages::night_and_timing::read_night(this, window, cx);
                    }
                    if let Some(id) = this.close_ask.take() {
                        this.show(Page::Workspaces, None, window, cx);
                        pages::workspaces::ask_to_close(this, &id, window, cx);
                    }
                    cx.notify();
                    true
                });
                if !matches!(accepted, Ok(true)) {
                    return;
                }
                let events = Arc::new(Mutex::new(events));
                loop {
                    let next = {
                        let events = events.clone();
                        cx.background_executor().spawn(async move { next_event(&events) }).await
                    };
                    let Some(event) = next else { break };
                    let fresh = {
                        let client = client.clone();
                        cx.background_executor()
                            .spawn(async move { client.lock().ok()?.call("config.get", json!({})).ok() })
                            .await
                    };
                    let updated = this.update_in(cx, |this, window, cx| {
                        if event.kind == "panel.show"
                            && let Some(page) = event.data["page"].as_str().and_then(Page::from_arg)
                        {
                            this.show(page, None, window, cx);
                            if let Some(id) = event.data["select"].as_str() {
                                this.workspace = Some(id.to_string());
                            }
                            if let Some(id) = event.data["close"].as_str() {
                                pages::workspaces::ask_to_close(this, id, window, cx);
                            }
                        }
                        // Refresh rate, scale and HDR aren't in the state, so look again on each one.
                        if event.kind == "state.changed"
                            && (matches!(this.page, Page::Screens | Page::MonitorControls)
                                || this.display_until.is_some())
                        {
                            pages::screens::refresh(this, window, cx);
                        }
                        // Night light has no event of its own, so Overview looks again with each state.
                        if event.kind == "state.changed" && this.page == Page::Overview {
                            pages::night_and_timing::read_night(this, window, cx);
                        }
                        match event.kind.as_str() {
                            "display.outcome" => {
                                pages::screens::outcome(&event.data, window, cx);
                                pages::screens::refresh(this, window, cx);
                                if this.page == Page::Screens {
                                    pages::screens::refresh_brightness(this, window, cx);
                                }
                            }
                            "workspace.switching" => this.switching(&event.data, window, cx),
                            "workspace.switched" => this.switched(&event.data, window, cx),
                            "wallpaper.changed" | "wallpaper.failed" | "desk.changed" => {
                                pages::workspaces::wallpaper_event(this, &event, window, cx)
                            }
                            _ => {}
                        }
                        // A moved window of another workspace changes nothing on show.
                        let moved_here = event.kind == "workspace.moved"
                            && this.status.as_ref().is_some_and(|(id, _)| event.data["id"].as_str() == Some(id));
                        let restatus =
                            moved_here || matches!(event.kind.as_str(), "state.changed" | "workspace.switched");
                        // The settings folder's file changed on another PC: its settings are the ones to show.
                        if event.kind == "config.reloaded"
                            && let Some(config) = fresh.clone().and_then(|c| serde_json::from_value(c).ok())
                        {
                            this.set_config(config);
                            this.relink();
                        }
                        let sync_before = this.state.as_ref().map(|s| s.config_sync.clone());
                        // A state that comes back as it was redraws nothing.
                        let mut redraw = event.kind != "state.changed";
                        if event.kind == "state.changed"
                            && let (Ok(state), Some(config)) = (serde_json::from_value::<State>(event.data), fresh)
                        {
                            let same = this.state.as_ref() == Some(&state)
                                && serde_json::to_value(&this.config).is_ok_and(|now| now == config);
                            if same {
                                if this.editor.is_some() {
                                    this.close_editor_if_screens_moved();
                                    redraw = this.editor.is_none();
                                }
                            } else {
                                redraw = true;
                                this.apply(state, config);
                            }
                        }
                        if event.kind == "config.reloaded"
                            || this.state.as_ref().map(|s| s.config_sync.clone()) != sync_before
                        {
                            this.refresh_folder(cx);
                        }
                        if event.kind == "lineup.finished" {
                            this.setup_lineup_finished(window, cx);
                        }
                        if restatus {
                            this.ask_status(cx);
                        }
                        if redraw {
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        return;
                    }
                }
            }
        })
    }

    /// Take the tray's state and config. False when the config couldn't be read, and was left as it was.
    fn apply(&mut self, state: State, config: Value) -> bool {
        let screens_changed = self.state.as_ref().is_none_or(|now| screens_moved(now, &state));
        let parsed = serde_json::from_value(config).map(|config| self.set_config(config)).is_ok();
        // The tray reads the updater's file and says so in the state.
        if self.state.as_ref().map(|s| &s.update) != Some(&state.update) {
            self.update_file = updates::read();
        }
        self.set_state(Some(state));
        // The selected border belongs to this set of screens, and has to still be one of them.
        let picked = self.border_pick.filter(|pick| {
            let borders = self.state.as_ref().map(|s| s.borders.as_slice()).unwrap_or_default();
            !screens_changed && borders.iter().any(|b| (b.a, b.b) == *pick)
        });
        self.border_pick = picked;
        // A screen that came, went, moved or changed size leaves the editor's tree meaning
        // something else, so it closes and nothing is saved.
        if !screens_changed {
            self.close_editor_if_screens_moved();
        }
        if screens_changed {
            self.editor = None;
            self.read_screens();
        }
        pages::zone_editor::reload(self);
        self.relink();
        parsed
    }

    /// The editor's tree belongs to the screens it was opened on. State carries each screen's
    /// rect but not its DPI, so this asks Windows on every `state.changed`, changed or not.
    fn close_editor_if_screens_moved(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let now = monitors::enumerate();
        let same =
            now.len() == self.mons.len() && now.iter().zip(&self.mons).all(|(a, b)| a.id == b.id && a.rect == b.rect);
        if !same {
            self.editor = None;
        }
    }

    pub(super) fn read_screens(&mut self) {
        self.mons = monitors::enumerate();
    }

    /// The tray's answer to what's lined up, worked out here for the map.
    fn relink(&mut self) {
        let sig = self.state.as_ref().map(|s| s.desk.sig.clone()).unwrap_or_default();
        let saved = self.config.desks.get(&sig).map(|d| d.borders.as_slice());
        self.links = desk::resolve(&self.mons, saved);
        self.layout = desk::physical_layout(&self.mons, &self.links);
    }

    pub fn desk_name(&self) -> String {
        self.state.as_ref().map(|s| s.desk.name.clone()).unwrap_or_default()
    }

    /// Call the tray off the UI thread, then carry on here with the answer.
    pub fn call(
        &self,
        method: &'static str,
        params: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Panel, Result<Value, CallError>, &mut Window, &mut Context<Panel>) + 'static,
    ) {
        let Some(client) = self.client.clone() else {
            window.push_notification(refusal("Seam isn't running", "Start it from the sidebar, then try again"), cx);
            return;
        };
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

    /// Run a command whose only feedback is a refusal.
    pub fn command(&self, method: &'static str, params: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.call(method, params, window, cx, |_, result, window, cx| {
            if let Err(e) = result {
                window.push_notification(refusal("Seam can't do that", &error_text(&e)), cx);
            }
        });
    }

    /// Change settings. They show at once, and the tray has the last word.
    pub fn patch(&mut self, patch: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.patch_then(patch, window, cx, |_, _, _| {});
    }

    /// `patch`, then `then` once the tray has it.
    pub fn patch_then(
        &mut self,
        patch: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
    ) {
        if let Ok(config) = self.config.patched(&patch) {
            self.set_config(config);
        }
        self.relink();
        cx.notify();
        self.call("config.patch", json!({ "patch": patch }), window, cx, |this, result, window, cx| {
            if let Err(e) = result {
                window.push_notification(refusal("Setting left as it was", &error_text(&e)), cx);
            }
            this.reload_config(window, cx);
            then(this, window, cx);
        });
    }

    /// Ask the tray about the settings folder: its copies, when it last synced, and what is wrong with its file.
    pub fn refresh_folder(&self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else { return };
        let answer =
            cx.background_executor().spawn(async move { client.lock().ok()?.call("config.folder", json!({})).ok() });
        cx.spawn(async move |this, cx| {
            let info = answer.await.and_then(|v| serde_json::from_value(v).ok());
            let _ = this.update(cx, |this, cx| {
                if let Some(info) = info.filter(|info| *info != this.folder) {
                    this.folder = info;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn reload_config(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.call("config.get", json!({}), window, cx, |this, result, _, cx| {
            if let Some(config) = result.ok().and_then(|c| serde_json::from_value(c).ok()) {
                this.set_config(config);
                this.relink();
                cx.notify();
            }
        });
    }

    /// Ask the tray how the shown workspace's apps are doing. Only while the
    /// Workspaces page is on screen, and one question at a time.
    pub fn ask_status(&mut self, cx: &mut Context<Self>) {
        let Some(id) = pages::workspaces::shown_id(self).filter(|_| self.page == Page::Workspaces) else { return };
        let Some(client) = self.client.clone() else { return };
        // Something changed while the last answer was on its way, so ask again once it's in.
        if self.asking_status.is_some() {
            self.status_again = true;
            return;
        }
        self.asking_status = Some(id.clone());
        self.asking_after = (self.edits_answered == self.edits_sent).then_some(self.edits_sent);
        let params = json!({ "id": id });
        let answer = cx.background_executor().spawn(async move {
            let mut client = client.lock().ok()?;
            let rows = client.call("workspace.status", params.clone()).ok();
            let last = client.call("workspace.last_switch", params).ok();
            drop(client);
            Some((rows.and_then(|rows| serde_json::from_value(rows).ok()), last))
        });
        cx.spawn(async move |this, cx| {
            let answered: Option<(Option<Vec<RowStatus>>, Option<Value>)> = answer.await;
            let (rows, last) = answered.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.asking_status = None;
                let last = last.as_ref().and_then(super::switch::LastSwitch::from_value).map(|l| (id.clone(), l));
                let next = Some((id, rows.unwrap_or_default()));
                // Only an answer that differs redraws the page.
                let changed = this.status != next || this.last_switch != last;
                this.last_switch = last;
                this.status = next;
                this.status_after = this.asking_after.take();
                if std::mem::take(&mut this.status_again) {
                    this.ask_status(cx);
                }
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Say what just happened, with Undo for 8 s. A newer one replaces it.
    pub fn offer_undo(
        &mut self,
        message: String,
        undo: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.offer_undo_titled(None, message, undo, window, cx);
    }

    /// `offer_undo` with a title above the message.
    pub fn offer_undo_titled(
        &mut self,
        title: Option<String>,
        message: String,
        undo: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        struct Undo;
        let view = cx.entity().downgrade();
        self.toast_generation += 1;
        let generation = self.toast_generation;
        let note = ui::undo_notice::<Undo>(
            title,
            message,
            generation,
            UNDO_FOR,
            move |window, cx| {
                let _ = view.update(cx, |panel, cx| undo(panel, window, cx));
            },
            cx,
        );
        window.push_notification(note, cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(UNDO_FOR).await;
            let _ = this.update_in(cx, |panel, window, cx| {
                if panel.toast_generation == generation {
                    window.remove_notification::<Undo>(cx);
                }
            });
        })
        .detach();
    }

    /// Replace every setting with `next`.
    pub fn replace_config(&mut self, next: &Config, window: &mut Window, cx: &mut Context<Self>) {
        let (Ok(old), Ok(new)) = (serde_json::to_value(&self.config), serde_json::to_value(next)) else { return };
        self.patch(diff_patch(&old, &new), window, cx);
    }
}

type Session = (Client, Receiver<Event>, State, Value);

/// The desk has other screens, or the same ones moved, turned or changed resolution. Either way
/// what the window read from Windows is out of date.
fn screens_moved(before: &State, now: &State) -> bool {
    before.desk.sig != now.desk.sig
        || before.screens.len() != now.screens.len()
        || before
            .screens
            .iter()
            .zip(&now.screens)
            .any(|(a, b)| (&a.id, a.rect, a.primary) != (&b.id, b.rect, b.primary))
}

/// The events the window follows. `display` carries whether a change waits to be kept.
const TOPICS: &[&str] = &["state", "desk", "workspace", "update", "lineup", "panel", "config", "wallpaper", "display"];

fn connect(token: &str) -> Result<Session, CallError> {
    let mut client = Client::connect("panel", Some(token))?;
    let events = Client::subscribe("panel", Some(token), TOPICS)?;
    let state = client.call("state.get", json!({}))?;
    let state = serde_json::from_value(state).map_err(std::io::Error::other)?;
    let config = client.call("config.get", json!({}))?;
    Ok((client, events, state, config))
}

fn next_event(events: &Mutex<Receiver<Event>>) -> Option<Event> {
    events.lock().ok()?.recv().ok()
}

#[cfg(test)]
mod tests {
    use super::{TOPICS, screens_moved};
    use seam::api::topic_of;
    use seam::state::{Screen, ScreenRect, State};

    fn state(sig: &str, rects: &[(&str, i32, i32)]) -> State {
        let screen = |(i, &(id, x, w)): (usize, &(&str, i32, i32))| Screen {
            number: i as u32 + 1,
            id: id.into(),
            name: id.into(),
            primary: i == 0,
            rect: ScreenRect { x, y: 0, w, h: 1080 },
            layout: None,
            workspace: None,
        };
        let mut state = State { screens: rects.iter().enumerate().map(screen).collect(), ..State::default() };
        state.desk.sig = sig.into();
        state
    }

    #[test]
    fn screens_that_move_on_the_same_desk_are_read_again() {
        let before = state("a|b", &[("a", 0, 1920), ("b", 1920, 1920)]);
        assert!(!screens_moved(&before, &before));
        // Moved, turned or another resolution, and renumbered because of it.
        assert!(screens_moved(&before, &state("a|b", &[("a", 0, 1920), ("b", -1920, 1920)])));
        assert!(screens_moved(&before, &state("a|b", &[("a", 0, 1920), ("b", 1920, 1080)])));
        assert!(screens_moved(&before, &state("a|b", &[("b", 1920, 1920), ("a", 0, 1920)])));
        assert!(screens_moved(&before, &state("a|c", &[("a", 0, 1920), ("b", 1920, 1920)])));
        // What else is in the state isn't about where the screens are.
        let mut renamed = before.clone();
        renamed.screens[0].layout = Some("halves".into());
        assert!(!screens_moved(&before, &renamed));
    }

    #[test]
    fn the_window_gets_the_events_it_handles() {
        for kind in ["state.changed", "display.outcome", "workspace.switched", "wallpaper.changed", "desk.changed"] {
            assert!(TOPICS.contains(&topic_of(kind)), "{kind} isn't subscribed");
        }
    }
}
