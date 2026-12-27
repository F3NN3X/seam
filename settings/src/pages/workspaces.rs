//! Workspaces: save which apps are where on a desk, and switch between them.

use crate::icons;
use crate::pages::{app_picker, keep_setup, shortcuts, workspace_editor};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, card};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, WindowExt};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use list::{Marks, Moved, scope_of};
use seam::state::Screen;
use seam::workspace::{self, Export, RowState, Rule, ScreenInfo, Target, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

mod close;
mod display;
mod follow;
mod list;
mod review;
mod sections;
mod wallpaper;

pub use wallpaper::{WallpaperView, event as wallpaper_event, gap_subscription, refresh as refresh_wallpaper};

pub use close::ask as ask_to_close;
pub use follow::ids_in;

const LIST_WIDTH: f32 = 200.;
/// Past this the buttons of the note on an empty page wrap, so its text keeps room.
const NOTE_BUTTONS_WIDTH: f32 = 420.;

// ---- What is saved. The config keeps workspaces as raw JSON. Creating, deleting and
// importing send the whole list; the editor sends one workspace.

pub fn desk_sig(panel: &Panel) -> String {
    panel.state.as_ref().map(|s| s.desk.sig.clone()).unwrap_or_default()
}

/// The workspace this desk takes as in use at start when none is remembered.
fn default_id(panel: &Panel) -> Option<String> {
    panel.config.desks.get(&desk_sig(panel)).and_then(|d| d.default_workspace.clone())
}

fn saved(panel: &Panel) -> Vec<Value> {
    panel.config.desks.get(&desk_sig(panel)).map(|d| d.workspaces.clone()).unwrap_or_default()
}

pub fn all(panel: &Panel) -> Vec<Workspace> {
    workspace::list(&saved(panel))
}

/// The workspace on show: the one picked, or else the first.
fn selected(panel: &Panel) -> Option<Workspace> {
    let all = all(panel);
    let picked = panel.workspace.as_ref().and_then(|id| all.iter().find(|w| w.id == *id));
    picked.or_else(|| all.first()).cloned()
}

/// The id of the workspace on show, for its live status.
pub fn shown_id(panel: &Panel) -> Option<String> {
    selected(panel).map(|w| w.id)
}

fn save(panel: &mut Panel, list: Vec<Value>, window: &mut Window, cx: &mut Context<Panel>) {
    let sig = desk_sig(panel);
    panel.patch(json!({ "desks": { sig: { "workspaces": list } } }), window, cx);
}

/// Change one workspace's settings, with no Undo: its name, shortcut and switches.
fn edit(
    panel: &mut Panel,
    id: &str,
    window: &mut Window,
    cx: &mut Context<Panel>,
    change: impl FnOnce(&mut Workspace),
) {
    workspace_editor::update(panel, id, None, window, cx, change);
}

/// Set or clear a workspace's shortcut. The tray registers it.
pub fn set_hotkey(panel: &mut Panel, id: &str, combo: Option<String>, window: &mut Window, cx: &mut Context<Panel>) {
    edit(panel, id, window, cx, |ws| ws.hotkey = combo);
}

/// The workspaces on this desk, for the Shortcuts page.
pub fn on_desk(panel: &Panel) -> Vec<Workspace> {
    all(panel)
}

/// Move a workspace to number `to` of the list, which is the number Add window to workspace
/// counts by. Undo moves it back.
fn move_workspace(panel: &mut Panel, id: &str, to: usize, window: &mut Window, cx: &mut Context<Panel>) {
    let list = all(panel);
    let Some(from) = list.iter().position(|w| w.id == id) else { return };
    if from + 1 == to || panel.moving {
        return;
    }
    // Without a connection `call` never answers, so there is nothing to wait for.
    panel.moving = panel.client.is_some();
    let (name, id) = (list[from].name.clone(), id.to_string());
    panel.call("workspace.move", json!({ "id": id, "to": to }), window, cx, move |panel, result, window, cx| {
        panel.moving = false;
        match result {
            Ok(_) => {
                // The list shows the new order now, not after the reload, so the next move reads it right.
                let sig = desk_sig(panel);
                if let Ok(moved) = workspace::moved_to(&saved(panel), &id, to)
                    && let Some(desk) = panel.config_mut().desks.get_mut(&sig)
                {
                    desk.workspaces = moved;
                }
                panel.focus_workspace = Some(id.clone());
                panel.reload_config(window, cx);
                let (id, back) = (id.clone(), from + 1);
                let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
                    let params = json!({ "id": id, "to": back });
                    panel.call("workspace.move", params, window, cx, |panel, result, window, cx| {
                        if let Err(e) = result {
                            window.push_notification(refusal("Workspace not moved", &error_text(&e)), cx);
                        }
                        panel.reload_config(window, cx);
                    });
                };
                panel.offer_undo(format!("Moved {name} to {to}"), undo, window, cx);
            }
            Err(e) => window.push_notification(refusal("Workspace not moved", &error_text(&e)), cx),
        }
    });
}

/// A workspace was dropped just before the one at place `before` of the list, or last when
/// that is the count.
fn dropped(panel: &mut Panel, id: &str, before: usize, window: &mut Window, cx: &mut Context<Panel>) {
    let list = all(panel);
    let Some(from) = list.iter().position(|w| w.id == id) else { return };
    move_workspace(panel, id, list::number_after(from, before, list.len()), window, cx);
}

fn start_naming(panel: &mut Panel, cx: &mut Context<Panel>) {
    panel.naming = true;
    panel.focus_name = true;
    cx.notify();
}

/// Enter or leaving the field keeps the name. A name already in use gets " 2".
pub fn finish_naming(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    // Until the field has been filled in and focused it hasn't been used.
    if !panel.naming || panel.focus_name {
        return;
    }
    panel.naming = false;
    let name = panel.name_input.read(cx).value().trim().to_string();
    if let (Some(ws), false) = (selected(panel), name.is_empty()) {
        let others: Vec<String> = all(panel).into_iter().filter(|w| w.id != ws.id).map(|w| w.name).collect();
        let name = workspace::unique_name(&name, &others);
        if name != ws.name {
            edit(panel, &ws.id, window, cx, |ws| ws.name = name);
        }
    }
    cx.notify();
}

// ---- Actions

/// Capture current windows: list them first, then save the ones ticked.
pub fn capture(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    review::open(panel, window, cx);
}

fn update_from_screen(panel: &Panel, ws: &Workspace, window: &mut Window, cx: &mut Context<Panel>) {
    review::update(panel, ws, window, cx);
}

/// A copy of the workspace with a name of its own, and no shortcut.
fn duplicate(panel: &mut Panel, ws: &Workspace, window: &mut Window, cx: &mut Context<Panel>) {
    let before = saved(panel);
    let existing = workspace::list(&before);
    let names: Vec<String> = existing.iter().map(|w| w.name.clone()).collect();
    let ids: Vec<String> = existing.iter().map(|w| w.id.clone()).collect();
    let name = workspace::unique_name(&format!("{} copy", ws.name), &names);
    let mut copy = Workspace { id: workspace::new_id(&ids), name: name.clone(), hotkey: None, ..ws.clone() };
    copy.unpair();
    let mut list = before.clone();
    list.push(workspace::to_value(&copy));
    shortcuts::stop_recording(panel);
    panel.workspace = Some(copy.id.clone());
    // The pictures are this PC's, apart from the workspace, so they follow once the copy is saved.
    let (from, to) = (ws.id.clone(), copy.id);
    let sig = desk_sig(panel);
    let copy_pictures = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
        wallpaper::copy_pictures(panel, &from, to, window, cx)
    };
    panel.patch_then(json!({ "desks": { sig: { "workspaces": list } } }), window, cx, copy_pictures);
    let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
        shortcuts::stop_recording(panel);
        panel.workspace = None;
        save(panel, before.clone(), window, cx)
    };
    panel.offer_undo(format!("Duplicated as {name}"), undo, window, cx);
}

fn create_empty(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let mut list = saved(panel);
    let existing = workspace::list(&list);
    let names: Vec<String> = existing.iter().map(|w| w.name.clone()).collect();
    let ids: Vec<String> = existing.iter().map(|w| w.id.clone()).collect();
    let created = Workspace { id: workspace::new_id(&ids), name: workspace::next_name(&names), ..Workspace::default() };
    shortcuts::stop_recording(panel);
    panel.workspace = Some(created.id.clone());
    list.push(workspace::to_value(&created));
    save(panel, list, window, cx);
    start_naming(panel, cx);
}

/// The workspace taken as in use at start, or none. The tray saves it.
fn set_default(panel: &mut Panel, id: Option<String>, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("workspace.set_default", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Default left as it was", &error_text(&e)), cx);
        }
        panel.reload_config(window, cx);
    });
}

fn delete(panel: &mut Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    let before = saved(panel);
    let name = workspace::list(&before).into_iter().find(|w| w.id == id).map(|w| w.name).unwrap_or_default();
    let rest = before.iter().filter(|v| workspace::parse(v).is_none_or(|w| w.id != id)).cloned().collect();
    // The tray drops a deleted workspace's pictures, so Undo gives them back once the workspace is.
    let pictures = wallpaper::pictures_of(panel, id);
    let (id, sig) = (id.to_string(), desk_sig(panel));
    shortcuts::stop_recording(panel);
    panel.workspace = None;
    save(panel, rest, window, cx);
    let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
        let (id, pictures) = (id.clone(), pictures.clone());
        // The desk it was deleted on, if another is connected by now.
        let sig = sig.clone();
        let patch = json!({ "desks": { sig: { "workspaces": before.clone() } } });
        panel.patch_then(patch, window, cx, move |panel, window, cx| {
            wallpaper::put_pictures(panel, id, pictures, window, cx)
        });
    };
    panel.offer_undo(format!("Deleted {name}"), undo, window, cx);
}

/// The connected screens as an export file describes them.
fn screen_infos(panel: &Panel) -> BTreeMap<String, ScreenInfo> {
    let screens = panel.state.as_ref().map(|s| s.screens.clone()).unwrap_or_default();
    let info = |s: &Screen| {
        let size = panel.mons.iter().find(|m| m.id == s.id).map(|m| (m.rect.width(), m.rect.height()));
        let (width, height) = size.unwrap_or_default();
        (s.id.clone(), ScreenInfo { number: s.number, name: s.name.clone(), width, height })
    };
    screens.iter().map(info).collect()
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

fn export(panel: &Panel, mut ws: Workspace, window: &mut Window, cx: &mut Context<Panel>) {
    // Folders and pages say where I've been, so they stay on this PC (D330).
    ws.windows.iter_mut().for_each(|r| (r.place, r.open_with) = (None, None));
    // A folder, web links or an editor go with it, a startup command never does (D737).
    ws.windows.iter_mut().for_each(|r| r.item = r.item.take().map(workspace::Item::without_commands));
    // Display settings name this PC's screens by serial number and set them, so they stay here.
    ws.display = None;
    // Nor does what pairs it with another desk's.
    ws.unpair();
    let refers = |id: &String| {
        ws.windows.iter().any(|r| r.monitor == *id) || ws.zones.contains_key(id) || ws.scope.as_ref() == Some(id)
    };
    let used: BTreeMap<String, ScreenInfo> = screen_infos(panel).into_iter().filter(|(id, _)| refers(id)).collect();
    let name: String = ws.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '-' }).collect();
    let file = Export { seam_workspace: Export::VERSION, workspace: ws, screens: used };
    let chosen = cx.prompt_for_new_path(&home(), Some(&format!("{name}.seam-workspace.json")));
    cx.spawn_in(window, async move |_, cx| {
        let Ok(Ok(Some(path))) = chosen.await else { return };
        let written = serde_json::to_string_pretty(&file).map_err(std::io::Error::other);
        let written = written.and_then(|text| std::fs::write(&path, text));
        let _ = cx.update(|window, cx| match written {
            Ok(()) => window.push_notification(Notification::new().message("Exported the workspace"), cx),
            Err(e) => window.push_notification(refusal("Workspace not exported", &e.to_string()), cx),
        });
    })
    .detach();
}

fn import(window: &mut Window, cx: &mut Context<Panel>) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Import".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        let Some(path) = paths.first() else { return };
        let read = std::fs::read(path).map_err(|e| e.to_string());
        let parsed = read.and_then(|bytes| serde_json::from_slice::<Export>(&bytes).map_err(|e| e.to_string()));
        let _ = this.update_in(cx, move |panel, window, cx| match parsed {
            Ok(file) if file.seam_workspace == Export::VERSION => add_imported(panel, file, window, cx),
            Ok(_) => window.push_notification(refusal("That file can't be imported", "It's from a newer Seam"), cx),
            Err(e) => window.push_notification(refusal("That file can't be imported", &e), cx),
        });
    })
    .detach();
}

/// Put an imported workspace on this desk, with its windows on the screens that match.
fn add_imported(panel: &mut Panel, file: Export, window: &mut Window, cx: &mut Context<Panel>) {
    let mut list = saved(panel);
    let existing = workspace::list(&list);
    let names: Vec<String> = existing.iter().map(|w| w.name.clone()).collect();
    let ids: Vec<String> = existing.iter().map(|w| w.id.clone()).collect();
    let imported = workspace::import(file, &screen_infos(panel), &names, &ids);
    let note = Notification::new().message(format!("Imported {}", imported.name));
    shortcuts::stop_recording(panel);
    panel.workspace = Some(imported.id.clone());
    list.push(workspace::to_value(&imported));
    save(panel, list, window, cx);
    window.push_notification(note, cx);
}

// ---- What is drawn

/// "Windows Terminal" from `WindowsTerminal.exe`, "Firefox" from `firefox.exe`.
pub fn app_title(rule: &Rule) -> String {
    let app = app_name(rule);
    app_picker::words::title(rule, &app).unwrap_or(app)
}

/// The app's own name, for a row that has an item too: its exe's description when it has one,
/// else made from the exe's file name.
fn app_name(rule: &Rule) -> String {
    crate::names::pick(crate::names::description(&rule.exe), &rule.exe, stem_name(rule))
}

/// "Windows Terminal" from `WindowsTerminal.exe`.
fn stem_name(rule: &Rule) -> String {
    let stem = rule.exe.rsplit('\\').next().unwrap_or(&rule.exe);
    let stem = stem.strip_suffix(".exe").or_else(|| stem.strip_suffix(".EXE")).unwrap_or(stem);
    let mut title = String::new();
    let mut before = ' ';
    for c in stem.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            title.push(' ');
        }
        title.push(if title.is_empty() { c.to_ascii_uppercase() } else { c });
        before = c;
    }
    if title.is_empty() { rule.title_hint.clone() } else { title }
}

/// How many windows of the workspace aren't where it puts them, as far as the tray last said.
fn moved_windows(panel: &Panel, ws: &Workspace) -> usize {
    let moved =
        |i: &usize| matches!(workspace_editor::row_state(panel, ws, *i), Some(RowState::Moved | RowState::Minimized));
    (0..ws.windows.len()).filter(moved).count()
}

/// "1, 2 and 4".
pub(super) fn numbers(of: &[u32]) -> String {
    let words: Vec<String> = of.iter().map(u32::to_string).collect();
    match words.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The line under the name: which screens have zones, and how many windows have moved.
fn summary(panel: &Panel, ws: &Workspace) -> String {
    let screens = panel.state.as_ref().map(|s| s.screens.as_slice()).unwrap_or_default();
    header_words(ws, screens, moved_windows(panel, ws))
}

/// `summary` for `moved` windows that aren't where the workspace puts them. A one-screen
/// workspace counts the zones and windows on its screen only, since its other rows are left alone (D788).
fn header_words(ws: &Workspace, screens: &[Screen], moved: usize) -> String {
    let rows: Vec<&Rule> = ws.windows.iter().filter(|r| workspace::in_scope(r, ws.scope.as_deref())).collect();
    let mut used: Vec<u32> = rows
        .iter()
        .filter(|r| matches!(r.target, Target::Zone { .. }))
        .filter_map(|r| screens.iter().find(|s| s.id == r.monitor).map(|s| s.number))
        .collect();
    used.sort_unstable();
    used.dedup();
    let zones = match used.as_slice() {
        [] if rows.is_empty() => "No windows yet".to_string(),
        [] => format!("{} window{}", rows.len(), if rows.len() == 1 { "" } else { "s" }),
        [only] => format!("Zones on screen {only}"),
        many => format!("Zones on screens {}", numbers(many)),
    };
    // A one-screen workspace says so first (D781); its zones and moved windows follow.
    let zones = match ws.scope.as_deref().map(|id| screens.iter().find(|s| s.id == id)) {
        Some(Some(screen)) => format!("Screen {} only. {zones}", screen.number),
        Some(None) => return "Its screen isn't connected".into(),
        None => zones,
    };
    match moved {
        0 => zones,
        1 => format!("{zones}. 1 window isn't where this workspace puts it"),
        n => format!("{zones}. {n} windows aren't where this workspace puts them"),
    }
}

/// The screens, by Line Up number, this workspace is in use on.
fn held_on(panel: &Panel, ws: &Workspace) -> Vec<u32> {
    let screens = panel.state.as_ref().map(|s| s.screens.as_slice()).unwrap_or_default();
    screens.iter().filter(|s| s.workspace.as_ref().is_some_and(|w| w.id == ws.id)).map(|s| s.number).collect()
}

/// Whether this is a workspace in use, on any screen.
fn in_use(panel: &Panel, ws: &Workspace) -> bool {
    !held_on(panel, ws).is_empty()
}

/// Move the windows of the workspace in use on `screen` back to where it puts them.
pub fn put_back(panel: &mut Panel, screen: Option<u32>, count: usize, window: &mut Window, cx: &mut Context<Panel>) {
    let params = screen.map_or_else(|| json!({}), |screen| json!({ "screen": screen }));
    panel.call("workspace.snap_back", params, window, cx, move |_, result, window, cx| match result {
        Ok(_) => {
            let said = match count {
                0 => "Put windows back".to_string(),
                1 => "Put 1 window back".to_string(),
                n => format!("Put {n} windows back"),
            };
            window.push_notification(Notification::new().message(said), cx);
        }
        Err(e) => window.push_notification(refusal("Windows left as they were", &error_text(&e)), cx),
    });
}

/// Switch to the workspace. Undo goes back to the one that was in use, when there was another.
fn switch_to(panel: &mut Panel, ws: &Workspace, window: &mut Window, cx: &mut Context<Panel>) {
    let before = panel.state.as_ref().and_then(|s| s.workspace.as_ref()).map(|w| w.id.clone());
    // The notice comes when the switch ends, so what it says is ready before the tray starts.
    panel.expect_switch(ws.id.clone(), ws.name.clone(), before.is_some_and(|id| id != ws.id));
    panel.call("workspace.switch", json!({ "id": ws.id }), window, cx, move |panel, result, window, cx| match result {
        Ok(value) => display::switched(&value, window, cx),
        Err(e) => {
            panel.asked = None;
            window.push_notification(refusal("Seam can't do that", &error_text(&e)), cx);
        }
    });
}

/// The one primary button of the card: "Put windows back" while the workspace is in use and its
/// windows moved, else "Switch now".
fn primary_action(panel: &Panel, ws: &Workspace, cx: &mut Context<Panel>) -> Button {
    let moved = moved_windows(panel, ws);
    let drifted = moved > 0 || workspace_editor::zones_moved(panel, ws);
    let ws = ws.clone();
    if in_use(panel, &ws) && drifted {
        let screen = held_on(panel, &ws).first().copied();
        return ui::primary("snap-back", "Put windows back")
            .on_click(cx.listener(move |panel, _, window, cx| put_back(panel, screen, moved, window, cx)));
    }
    ui::primary("switch-workspace", "Switch now")
        .on_click(cx.listener(move |panel, _, window, cx| switch_to(panel, &ws, window, cx)))
}

fn detail(panel: &mut Panel, ws: Workspace, window: &mut Window, cx: &mut Context<Panel>) -> Div {
    let p = palette(cx);
    let header = detail_header(panel, &ws, p, window, cx);

    let mut rows = Vec::new();
    rows.extend(problems_note(panel, &ws, p, cx));
    rows.push(header);
    rows.extend(other_screens_note(&ws, panel, p, cx));
    rows.extend(workspace_editor::rows(panel, &ws, window, cx));
    let (id, item_for) = (ws.id.clone(), ws.id.clone());
    let add_app: app_picker::Add =
        Rc::new(move |panel, rule, hwnd, window, cx| workspace_editor::add_app(panel, &id, rule, hwnd, window, cx));
    // The Other tab's dialogs hand over a row with its item, which is added as any app is.
    let add_item: app_picker::items::Done =
        Rc::new(move |panel, rule, window, cx| workspace_editor::add_app(panel, &item_for, rule, None, window, cx));
    let add =
        app_picker::button(panel, &ws.windows, "In this workspace", add_app, Some((ws.name.clone(), add_item)), cx);
    let hint = ui::description("Drag an app onto another screen to move it there", p);
    rows.push(
        div()
            .flex()
            .items_center()
            .gap(px(tokens::SPACE_12))
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_12))
            .child(add)
            .child(hint)
            .into_any_element(),
    );
    let switching = sections::switch_section(panel, &ws, p, window, cx);
    let screens = display::display_section(panel, &ws, p, window, cx);
    let pictures = wallpaper::detail_section(panel, &ws, p, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(ui::SECTION_GAP))
        .flex_1()
        .min_w_0()
        .child(card(rows, p))
        .child(switching)
        .child(screens)
        .child(pictures)
}

/// The note at the top of the card when the workspace's last switch had problems (D713): it
/// goes when the workspace is switched again or its button is pressed.
fn problems_note(panel: &Panel, ws: &Workspace, p: Palette, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let (id, last) = panel.last_switch.as_ref()?;
    if *id != ws.id || panel.note_gone.as_ref() == Some(&(ws.id.clone(), last.at)) {
        return None;
    }
    let count = last.problems().len();
    if count == 0 {
        return None;
    }
    let at = last.at;
    let again = ui::secondary("switch-again", "Switch again", cx).on_click({
        let ws = ws.clone();
        cx.listener(move |panel, _, window, cx| {
            panel.note_gone = Some((ws.id.clone(), at));
            switch_to(panel, &ws, window, cx);
        })
    });
    let text = format!("{} had a problem the last time you switched", seam::workspace::report::apps(count));
    Some(
        div()
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_12))
            .child(ui::note(text, Some(again), p))
            .into_any_element(),
    )
}

/// The note above the apps of a one-screen workspace when some are on other screens (D788): a
/// switch leaves them where they are, and one button brings them to the workspace's screen.
fn other_screens_note(ws: &Workspace, panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let count = workspace_editor::rows_elsewhere(ws).len();
    let screens = panel.state.as_ref().map(|s| s.screens.as_slice()).unwrap_or_default();
    let number = screens.iter().find(|s| ws.scope.as_deref() == Some(s.id.as_str()))?.number;
    if count == 0 {
        return None;
    }
    let id = ws.id.clone();
    let move_them = ui::secondary("move-to-screen", format!("Move them to screen {number}"), cx)
        .on_click(cx.listener(move |panel, _, window, cx| workspace_editor::bring_to_screen(panel, &id, window, cx)));
    let text = workspace_editor::other_screens_note(count);
    Some(
        div()
            .px(px(tokens::SPACE_16))
            .py(px(tokens::SPACE_12))
            .child(ui::note(text, Some(move_them), p))
            .into_any_element(),
    )
}

/// The name, with Update from screen, the primary action and the more menu.
fn detail_header(
    panel: &mut Panel,
    ws: &Workspace,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let summary = summary(panel, ws);

    // A new or renamed workspace opens its name for editing.
    if panel.focus_name {
        let name = ws.name.clone();
        panel.name_input.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
        });
        panel.focus_name = false;
    }
    let title = if panel.naming {
        div().w(px(220.)).child(Input::new(&panel.name_input)).into_any_element()
    } else {
        text_style(div(), tokens::CARD_TITLE_STRONG).truncate().child(ws.name.clone()).into_any_element()
    };
    let update = ui::secondary("update-workspace", "Update from screen", cx).on_click({
        let ws = ws.clone();
        cx.listener(move |panel, _, window, cx| update_from_screen(panel, &ws, window, cx))
    });
    let primary = primary_action(panel, ws, cx);
    let more = more_button(panel, ws, cx);
    div()
        .flex()
        .items_center()
        .gap(px(tokens::SPACE_8))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_12))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(tokens::SPACE_2))
                .flex_1()
                .min_w_0()
                .child(title)
                .child(ui::description(summary, p)),
        )
        .child(div().flex_none().child(update))
        .child(div().flex_none().child(primary))
        .child(div().flex_none().child(more))
        .into_any_element()
}

/// The menu behind the ellipsis: rename, default, duplicate, open alongside, minimize, close, export,
/// import, delete.
fn more_button(panel: &Panel, ws: &Workspace, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let view = cx.entity().downgrade();
    let more_ws = ws.clone();
    let is_default = default_id(panel).as_deref() == Some(ws.id.as_str());
    let open = close::any_open(panel, ws);
    let has_closed = !workspace_editor::not_open_in(panel, ws).is_empty();
    ui::secondary("more-workspace", "", cx)
        .ghost()
        .icon(Icon::new(assets::IconName::Ellipsis))
        .accessibility_label(format!("More for {}", ws.name))
        .dropdown_menu(move |menu, _, _| {
            let (rename, copying, exporting, importing, deleting) =
                (view.clone(), view.clone(), view.clone(), view.clone(), view.clone());
            let (to_copy, to_export, id) = (more_ws.clone(), more_ws.clone(), more_ws.id.clone());
            let (alongside, alongside_id) = (view.clone(), more_ws.id.clone());
            let (defaulting, default_to) = (view.clone(), (!is_default).then(|| more_ws.id.clone()));
            let default_label = if is_default { "Stop being the default" } else { "Set as default" };
            // Only a workspace for all screens can be the default, so a one-screen one says why it can't.
            let for_one_screen = more_ws.scope.is_some();
            let menu = menu
                .item(PopupMenuItem::new("Rename").on_click(move |_, _, cx| {
                    let _ = rename.update(cx, start_naming);
                }))
                .item(if for_one_screen {
                    let why = "Only a workspace for all screens can be the default";
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .id("set-default")
                            .child(default_label)
                            .opacity(tokens::OPACITY_DISABLED)
                            .tooltip(move |window, cx| Tooltip::new(why).build(window, cx))
                    })
                    .disabled(true)
                } else {
                    PopupMenuItem::new(default_label).on_click(move |_, window, cx| {
                        let id = default_to.clone();
                        let _ = defaulting.update(cx, |panel, cx| set_default(panel, id, window, cx));
                    })
                })
                .item(PopupMenuItem::new("Duplicate").on_click(move |_, window, cx| {
                    let ws = to_copy.clone();
                    let _ = copying.update(cx, |panel, cx| duplicate(panel, &ws, window, cx));
                }))
                .item(PopupMenuItem::new("Open alongside").on_click(move |_, window, cx| {
                    let id = alongside_id.clone();
                    let _ = alongside.update(cx, |panel, cx| {
                        panel.command("workspace.switch", json!({ "id": id, "alongside": true }), window, cx);
                    });
                }));
            let menu = close::menu_items(menu, &view, &more_ws, open);
            let menu = if has_closed {
                let (removing, removing_id) = (view.clone(), more_ws.id.clone());
                menu.item(PopupMenuItem::new("Remove apps that aren't open").on_click(move |_, window, cx| {
                    let id = removing_id.clone();
                    let _ = removing.update(cx, |panel, cx| workspace_editor::remove_not_open(panel, &id, window, cx));
                }))
            } else {
                menu
            };
            menu.item(PopupMenuItem::new("Export…").on_click(move |_, window, cx| {
                let to_export = to_export.clone();
                let _ = exporting.update(cx, |panel, cx| export(panel, to_export, window, cx));
            }))
            .item(PopupMenuItem::new("Import…").on_click(move |_, window, cx| {
                let _ = importing.update(cx, |_, cx| import(window, cx));
            }))
            .item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| {
                let id = id.clone();
                let _ = deleting.update(cx, |panel, cx| delete(panel, &id, window, cx));
            }))
        })
}

/// "3 workspaces, last here 9 Nov", or where the desk was seen, for a desk's item in the copy menu.
fn copy_meta(count: usize, last_seen: u64) -> String {
    let workspaces = format!("{count} workspace{}", if count == 1 { "" } else { "s" });
    match seam::winutil::local_date(last_seen).filter(|_| last_seen != 0) {
        Some(date) => format!("{workspaces}, last here {}", seam::locale::month_day_local(date)),
        None => format!("{workspaces}, on another PC"),
    }
}

/// Copy another desk's workspaces onto this one. The first copy is shown, and Undo removes them all.
fn copy_from(panel: &mut Panel, from: String, name: String, window: &mut Window, cx: &mut Context<Panel>) {
    let screens = |sig: &str| panel.config.desks.get(sig).map_or(0, |d| d.screens.len());
    let fewer = screens(&desk_sig(panel)) < screens(&from);
    panel.call("workspace.copy_from_desk", json!({ "from": from }), window, cx, move |panel, result, window, cx| {
        let ids: Vec<String> = match &result {
            Ok(v) => follow::ids_in(v),
            Err(e) => {
                window.push_notification(refusal("Workspaces not copied", &error_text(e)), cx);
                return;
            }
        };
        panel.workspace = ids.first().cloned();
        panel.focus_workspace = panel.workspace.clone();
        panel.reload_config(window, cx);
        let title = format!("Copied {} workspace{} from {name}", ids.len(), if ids.len() == 1 { "" } else { "s" });
        let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            let rest = saved(panel).into_iter().filter(|v| workspace::parse(v).is_none_or(|w| !ids.contains(&w.id)));
            panel.workspace = None;
            save(panel, rest.collect(), window, cx);
        };
        let message = copied_words(fewer).to_string();
        panel.offer_undo_titled(Some(title), message, undo, window, cx);
    });
}

/// What the note says about the only desk with workspaces to copy.
fn copy_from_words(name: &str, count: usize, (there, here): (usize, usize)) -> String {
    match there {
        n if n == here => format!("{name} has {count} on the same number of screens"),
        1 => format!("{name} has {count} on 1 screen"),
        n => format!("{name} has {count} on {n} screens"),
    }
}

/// What the notice says about where the apps went, with fewer screens here than there or not.
fn copied_words(fewer: bool) -> &'static str {
    if fewer {
        "Each screen's apps went to the screen in the same place. Apps from a screen this desk doesn't have stay where they are"
    } else {
        "Each screen's apps went to the screen in the same place"
    }
}

/// What a button of the note does with the desk that is picked: its signature and its name.
type FromDesk = fn(&mut Panel, String, String, &mut Window, &mut Context<Panel>);

/// A button that does `act` with the only desk of `desks`, or one with a menu to pick from them.
/// `desks` have a signature, a name and what is known of them, and `label` ends in the desk's name.
fn from_desk_button(
    id: &'static str,
    label: &str,
    desks: Vec<(String, String, String)>,
    act: FromDesk,
    cx: &mut Context<Panel>,
) -> AnyElement {
    if let [(sig, name, _)] = desks.as_slice() {
        let (sig, name) = (sig.clone(), name.clone());
        return ui::secondary(id, format!("{label} {name}"), cx)
            .on_click(cx.listener(move |panel, _, window, cx| act(panel, sig.clone(), name.clone(), window, cx)))
            .into_any_element();
    }
    let view = cx.entity().downgrade();
    ui::secondary(id, format!("{label}…"), cx)
        .dropdown_menu(move |menu, _, _| {
            desks.iter().fold(menu.min_w(px(300.)).max_w(px(300.)), |menu, (sig, name, meta)| {
                let (view, sig, from_name) = (view.clone(), sig.clone(), name.clone());
                let (title, about) = (name.clone(), meta.clone());
                let item = PopupMenuItem::element(move |_, cx| {
                    let p = palette(cx);
                    div()
                        .flex()
                        .flex_col()
                        .child(text_style(div(), tokens::BODY).child(title.clone()))
                        .child(text_style(div(), tokens::CAPTION).text_color(p.text_muted).child(about.clone()))
                });
                menu.item(item.on_click(move |_, window, cx| {
                    let (sig, name) = (sig.clone(), from_name.clone());
                    let _ = view.update(cx, |panel, cx| act(panel, sig, name, window, cx));
                }))
            })
        })
        .into_any_element()
}

/// The note on an empty Workspaces page when another desk has workspaces to copy or use (D742).
/// Nothing happens until a button is pressed.
fn copy_note(panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let sig = desk_sig(panel);
    let here = panel.config.desks.get(&sig).map_or(0, |d| d.screens.len());
    let sources = workspace::copy_sources(&panel.config, &sig, here);
    let about = |sig: &String| {
        let desk = panel.config.desks.get(sig);
        let count = desk.map_or(0, |d| workspace::list(&d.workspaces).len());
        let name = desk.map(|d| d.name.clone()).unwrap_or_default();
        (sig.clone(), name, copy_meta(count, desk.map_or(0, |d| d.last_seen)))
    };
    let lead = "This desk has no workspaces yet.";
    let text = match sources.as_slice() {
        [] => return None,
        [only] => {
            let desk = panel.config.desks.get(only)?;
            let count = workspace::list(&desk.workspaces).len();
            format!("{lead} {}", copy_from_words(&desk.name, count, (desk.screens.len(), here)))
        }
        _ => format!("{lead} {} other desks have workspaces", sources.len()),
    };
    let to_copy = sources.iter().map(about).collect();
    let copy = from_desk_button("copy-workspaces", "Copy workspaces from", to_copy, copy_from, cx);
    let to_use: Vec<_> = workspace::follow_sources(&panel.config, &sig, here).iter().map(about).collect();
    if to_use.is_empty() {
        return Some(ui::note_with(text, Some(copy), p).into_any_element());
    }
    let follow = from_desk_button("use-workspaces", "Use the workspaces of", to_use, follow::start, cx);
    let caption = "Using them keeps both desks in step. Copying makes a separate set";
    let buttons = div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(px(tokens::SPACE_8))
        .max_w(px(NOTE_BUTTONS_WIDTH))
        .child(copy)
        .child(follow);
    Some(ui::note_captioned(text, Some(caption), Some(buttons.into_any_element()), p).into_any_element())
}

/// Where the workspaces of the other desks are, so an empty page never looks like a loss. With
/// `kin`, the desk this one was with other screens, that is the one it names.
fn still_saved(config: &seam::config::Config, here: &str, kin: Option<&str>) -> Option<String> {
    let others = config.desks.iter().filter(|(sig, d)| *sig != here && !workspace::list(&d.workspaces).is_empty());
    let (_, desk) = others.max_by_key(|(sig, d)| (kin == Some(sig.as_str()), d.last_seen))?;
    let name = if desk.name.is_empty() { "another desk" } else { &desk.name };
    Some(format!("Your other workspaces are still saved with {name}"))
}

fn empty_state(panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Div {
    let kin = panel.state.as_ref().and_then(|s| s.kin.as_ref()).map(|k| k.sig.as_str());
    let saved = still_saved(&panel.config, &desk_sig(panel), kin);
    let capture = ui::primary("capture-empty", "Capture current windows")
        .on_click(cx.listener(|panel, _, window, cx| capture(panel, window, cx)));
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(tokens::SPACE_12))
        .p(px(tokens::SPACE_32))
        .border_1()
        .border_dashed()
        .border_color(p.hairline_strong)
        .rounded(px(tokens::RADIUS_12))
        .child(text_style(div(), tokens::CARD_TITLE).child(format!("No workspaces for {} yet", panel.desk_name())))
        .children(saved.map(|line| ui::description(line, p)))
        .child(ui::description("Arrange your windows the way you like them, then capture them", p))
        .child(capture)
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let list = all(panel);
    let header = ui::page_header(
        "Workspaces",
        "Save which apps go in which zone, then switch with one shortcut",
        Some("Workspaces"),
        p,
        cx,
    );
    if list.is_empty() {
        // The whole setup of the desk this was goes before the workspaces of any desk.
        let note = keep_setup::note(panel, p, cx).or_else(|| copy_note(panel, p, cx));
        return div()
            .flex()
            .flex_col()
            .gap(px(ui::SECTION_GAP))
            .child(header)
            .children(follow::banner(panel, p, cx))
            .children(note)
            .child(empty_state(panel, p, cx))
            // The desk default needs no workspace.
            .children(wallpaper::page_sections(panel, p, window, cx));
    }
    let capture = ui::secondary("capture", "Capture current windows", cx)
        .on_click(cx.listener(|panel, _, window, cx| capture(panel, window, cx)));
    let rules: Vec<Rule> = list.iter().flat_map(|ws| ws.windows.iter().cloned()).collect();
    icons::request(panel, &rules, cx);
    let screens = panel.state.as_ref().map(|s| s.screens.clone()).unwrap_or_default();
    let default = default_id(panel);
    let current = selected(panel);
    // A workspace on show for the first time asks how its apps are doing.
    let known = panel.status.as_ref().map(|(id, _)| id.as_str());
    if current.as_ref().is_some_and(|c| known != Some(c.id.as_str())) && panel.asking_status.is_none() {
        panel.ask_status(cx);
    }
    let count = list.len();
    let cards: Vec<AnyElement> = list
        .iter()
        .enumerate()
        .map(|(i, ws)| {
            let picked = current.as_ref().is_some_and(|c| c.id == ws.id);
            // In use on any screen, and drifted when what is in use there says so.
            let held = held_on(panel, ws);
            let drifted = screens.iter().filter_map(|s| s.workspace.as_ref()).any(|w| w.id == ws.id && w.drifted);
            let moved = (!held.is_empty()).then(|| match (drifted, picked) {
                (false, _) => Moved::No,
                (true, true) => match moved_windows(panel, ws) {
                    0 => Moved::Some,
                    n => Moved::Count(n),
                },
                (true, false) => Moved::Some,
            });
            // An all-screens workspace that holds only some of the screens says which.
            let only = if ws.scope.is_none() && held.len() < screens.len() { held } else { Vec::new() };
            let focus = panel.focus_workspace.as_deref() == Some(ws.id.as_str());
            let default = default.as_deref() == Some(ws.id.as_str());
            let marks = Marks { picked, scope: scope_of(ws, &screens), active: moved, only, default, focus };
            list::item((i, count), ws, &panel.icons, marks, p, window, cx)
        })
        .collect();
    panel.focus_workspace = None;
    let sidebar = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(tokens::SPACE_8))
        .w(px(LIST_WIDTH))
        .children(cards)
        .child(list::new_empty(count.checked_sub(1), p, window, cx))
        .when(count >= 2, |d| {
            d.child(
                text_style(div(), tokens::LABEL)
                    .text_color(p.text_secondary)
                    .child("Drag to change the order. Add window to workspace 1 to 9 counts in this order"),
            )
        });
    let body = div().flex().items_start().gap(px(tokens::SPACE_16)).child(sidebar);
    let body = match current {
        Some(ws) => body.child(detail(panel, ws, window, cx)),
        None => body,
    };
    div()
        .flex()
        .flex_col()
        .gap(px(ui::SECTION_GAP))
        .child(header.child(capture))
        .children(follow::banner(panel, p, cx))
        .child(body)
        .child(sections::all_section(panel, p, window, cx))
        .children(wallpaper::page_sections(panel, p, window, cx))
}

#[cfg(test)]
mod tests {
    use super::{header_words, still_saved};
    use seam::config::{Config, Desk};
    use seam::state::{Screen, ScreenRect};
    use seam::workspace::{Rule, Target, Workspace};

    fn screen(number: u32, id: &str) -> Screen {
        Screen {
            number,
            id: id.into(),
            name: String::new(),
            primary: false,
            rect: ScreenRect::default(),
            layout: None,
            workspace: None,
        }
    }

    fn zone_row(monitor: &str) -> Rule {
        Rule { monitor: monitor.into(), target: Target::Zone { zone: 1, span_to: None }, ..Rule::default() }
    }

    #[test]
    fn an_empty_desk_says_where_the_other_workspaces_are() {
        let desk = |name: &str, count: usize, last_seen| Desk {
            name: name.into(),
            last_seen,
            workspaces: (0..count).map(|i| serde_json::json!({ "id": format!("{name}{i}"), "name": "W" })).collect(),
            ..Desk::default()
        };
        let mut config = Config::default();
        config.desks.insert("here".into(), desk("Here", 0, 9));
        config.desks.insert("empty".into(), desk("Empty", 0, 8));
        assert_eq!(still_saved(&config, "here", None), None);
        config.desks.insert("old".into(), desk("Default", 2, 5));
        let saved = |name: &str| Some(format!("Your other workspaces are still saved with {name}"));
        assert_eq!(still_saved(&config, "here", None), saved("Default"));
        // The last seen of several, or the one the note is about.
        config.desks.insert("office".into(), desk("Office", 1, 7));
        assert_eq!(still_saved(&config, "here", None), saved("Office"));
        assert_eq!(still_saved(&config, "here", Some("old")), saved("Default"));
    }

    #[test]
    fn the_header_counts_the_zones_of_its_screen_only() {
        let screens = [screen(1, "s1"), screen(2, "s2")];
        // Y is for screen 2 and keeps a zone row on screen 1.
        let ws = Workspace {
            windows: vec![zone_row("s1"), zone_row("s2")],
            scope: Some("s2".into()),
            ..Workspace::default()
        };
        assert_eq!(header_words(&ws, &screens, 0), "Screen 2 only. Zones on screen 2");
        // With no zone row on its screen, it counts the windows there.
        let rects = Workspace {
            windows: vec![zone_row("s1"), Rule { monitor: "s2".into(), ..Rule::default() }],
            scope: Some("s2".into()),
            ..Workspace::default()
        };
        assert_eq!(
            header_words(&rects, &screens, 1),
            "Screen 2 only. 1 window. 1 window isn't where this workspace puts it"
        );
        // All screens names every screen with a zone.
        let wide = Workspace { scope: None, ..ws };
        assert_eq!(header_words(&wide, &screens, 0), "Zones on screens 1 and 2");
        let gone = Workspace { scope: Some("s9".into()), ..wide };
        assert_eq!(header_words(&gone, &screens, 0), "Its screen isn't connected");
    }
}
