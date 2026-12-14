//! Presets on Screens: named sets of the screens' display settings, kept for this desk. A preset
//! is saved from the screens as they are, and applied without switching workspaces, from here, the
//! tray or a shortcut. The tray does the saving and the applying, through the same code a
//! workspace's display settings use, so a risky change still asks to be kept.

use super::refresh;
use crate::pages::workspaces;
use crate::panel::{Page, Panel, error_text, refusal};
use crate::theme::palette;
use crate::theme::tokens;
use crate::ui::{self, Row, card, row_with, section};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Disableable, Icon, WindowExt};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use seam::workspace::display::Report;
use seam::workspace::preset::{self, DisplayPreset, MAX_PRESETS};
use serde_json::json;

/// What the name field on the section is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Naming {
    /// The name of a preset saved from the screens as they are.
    New,
    /// A new name for the preset with this id.
    Rename(String),
}

/// This desk's presets, in the order they were saved. The Shortcuts page lists them too.
pub fn on_desk(panel: &Panel) -> Vec<DisplayPreset> {
    panel.config.desks.get(&workspaces::desk_sig(panel)).map(|d| d.display_presets.clone()).unwrap_or_default()
}

/// What the preset is called on the Shortcuts page, which "Set shortcut" filters to.
pub fn shortcut_title(name: &str) -> String {
    seam::shortcut_names::preset_title(name)
}

/// Set or clear a preset's shortcut. The tray registers it.
pub fn set_hotkey(panel: &mut Panel, id: &str, combo: Option<String>, window: &mut Window, cx: &mut Context<Panel>) {
    if let Some(next) = preset::changed(&on_desk(panel), id, |p| p.hotkey = combo) {
        store(panel, &next, window, cx);
    }
}

/// Send the desk's whole list, as the workspaces do.
fn store(panel: &mut Panel, list: &[DisplayPreset], window: &mut Window, cx: &mut Context<Panel>) {
    let sig = workspaces::desk_sig(panel);
    panel.patch(json!({ "desks": { sig: { "display_presets": list } } }), window, cx);
}

fn start_naming(panel: &mut Panel, naming: Naming, cx: &mut Context<Panel>) {
    panel.preset_naming = Some(naming);
    panel.focus_preset_name = true;
    cx.notify();
}

/// Enter or leaving the field keeps the name. An empty one drops it.
pub fn finish_naming(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    // Until the field has been filled in and focused it hasn't been used.
    if panel.preset_naming.is_none() || panel.focus_preset_name {
        return;
    }
    let naming = panel.preset_naming.take();
    let name = panel.preset_input.read(cx).value().trim().to_string();
    cx.notify();
    match naming {
        Some(Naming::New) if !name.is_empty() => save(panel, name, window, cx),
        Some(Naming::Rename(id)) if !name.is_empty() => rename(panel, &id, name, window, cx),
        _ => {}
    }
}

/// "Saved «Name»", from the tray's answer to a save or an update.
fn saved(
    panel: &mut Panel,
    result: Result<serde_json::Value, seam::api::CallError>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) {
    match result {
        Ok(value) => {
            let name = value["name"].as_str().unwrap_or_default();
            window.push_notification(Notification::new().message(format!("Saved «{name}»")), cx);
            if let Some(why) = first_unread(&value) {
                window.push_notification(refusal("Some display settings weren't read", &why), cx);
            }
        }
        Err(e) => window.push_notification(refusal("Preset not saved", &error_text(&e)), cx),
    }
    panel.reload_config(window, cx);
}

/// The first read that failed, in words.
fn first_unread(value: &serde_json::Value) -> Option<String> {
    let failed = value["failed"].as_array()?.first()?;
    let what = failed["what"].as_str().unwrap_or("A setting");
    let on = failed["screen"].as_u64().map(|n| format!(" of screen {n}")).unwrap_or_default();
    Some(format!("{what}{on}: {}", failed["why"].as_str().unwrap_or("Windows didn't say why")))
}

fn save(panel: &mut Panel, name: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.preset.save", json!({ "name": name }), window, cx, saved);
}

fn update(panel: &mut Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.preset.update", json!({ "id": id }), window, cx, saved);
}

fn rename(panel: &mut Panel, id: &str, name: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.preset.rename", json!({ "id": id, "name": name }), window, cx, |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Preset not renamed", &error_text(&e)), cx);
        }
        panel.reload_config(window, cx);
    });
}

/// Delete a preset, with Undo that puts it back where it was.
fn delete(panel: &mut Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    let before = on_desk(panel);
    let Some(at) = before.iter().position(|p| p.id == id) else { return };
    let gone = before[at].clone();
    panel.call("display.preset.delete", json!({ "id": id }), window, cx, move |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Preset not deleted", &error_text(&e)), cx);
            return;
        }
        panel.reload_config(window, cx);
        let name = gone.name.clone();
        let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            let mut now = on_desk(panel);
            if !now.iter().any(|p| p.id == gone.id) {
                // A name taken since gets a number, as a new preset's does.
                let name = preset::renamed_to(&now, &gone.id, &gone.name);
                now.insert(at.min(now.len()), DisplayPreset { name, ..gone.clone() });
                store(panel, &now, window, cx);
            }
        };
        panel.offer_undo(format!("Deleted «{name}»"), undo, window, cx);
    });
}

/// Put a preset on the screens. What it set and skipped is in the notice, and a change that waits
/// to be kept opens the Keep dialog as any other does.
fn apply(panel: &mut Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("display.preset.apply", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(value) => {
                let report = serde_json::from_value::<Report>(value["display"].clone()).unwrap_or_default();
                let (title, body) = preset::applied(value["name"].as_str().unwrap_or_default(), &report);
                window.push_notification(Notification::new().title(title).message(body), cx);
            }
            Err(e) => window.push_notification(refusal("Preset not applied", &error_text(&e)), cx),
        }
        refresh(panel, window, cx);
    });
}

/// Open Shortcuts at the preset's row.
fn show_shortcut(panel: &mut Panel, name: &str, window: &mut Window, cx: &mut Context<Panel>) {
    panel.show(Page::Shortcuts, None, window, cx);
    let title = shortcut_title(name);
    panel.shortcut_filter.update(cx, |input, cx| input.set_value(title, window, cx));
}

/// The menu behind the ellipsis of a preset's row.
fn more_button(preset: &DisplayPreset, i: usize, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let view = cx.entity().downgrade();
    let (id, name) = (preset.id.clone(), preset.name.clone());
    ui::secondary(("preset-more", i), "", cx)
        .ghost()
        .icon(Icon::new(assets::IconName::Ellipsis))
        .accessibility_label(format!("More for {name}"))
        .dropdown_menu(move |menu, _, _| {
            let (updating, renaming, shortcutting, deleting) = (view.clone(), view.clone(), view.clone(), view.clone());
            let (update_id, rename_id, delete_id) = (id.clone(), id.clone(), id.clone());
            let name = name.clone();
            menu.item(PopupMenuItem::new("Update from screens").on_click(move |_, window, cx| {
                let id = update_id.clone();
                let _ = updating.update(cx, |panel, cx| update(panel, &id, window, cx));
            }))
            .item(PopupMenuItem::new("Rename").on_click(move |_, _, cx| {
                let id = rename_id.clone();
                let _ = renaming.update(cx, |panel, cx| start_naming(panel, Naming::Rename(id), cx));
            }))
            .item(PopupMenuItem::new("Set shortcut").on_click(move |_, window, cx| {
                let name = name.clone();
                let _ = shortcutting.update(cx, |panel, cx| show_shortcut(panel, &name, window, cx));
            }))
            .item(PopupMenuItem::new("Delete").on_click(move |_, window, cx| {
                let id = delete_id.clone();
                let _ = deleting.update(cx, |panel, cx| delete(panel, &id, window, cx));
            }))
        })
}

fn preset_row(preset: &DisplayPreset, i: usize, p: crate::theme::Palette, cx: &mut Context<Panel>) -> Row {
    let id = preset.id.clone();
    let apply_button = ui::secondary(("preset-apply", i), "Apply", cx)
        .on_click(cx.listener(move |panel, _, window, cx| apply(panel, &id, window, cx)));
    let controls =
        div().flex().items_center().gap(px(tokens::SPACE_8)).child(apply_button).child(more_button(preset, i, cx));
    let about = ui::description(preset::summary(&preset.settings), p).into_any_element();
    row_with(preset.name.clone(), Some(about), controls)
}

/// The name field, in the place of a row.
fn naming_row(panel: &Panel) -> Row {
    div()
        .flex()
        .items_center()
        .min_h(px(tokens::SIZE_ROW))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(div().flex_1().min_w_0().child(Input::new(&panel.preset_input)))
        .into_any_element()
        .into()
}

/// The row at the end: the button that saves the screens as a preset.
fn save_row(count: usize, p: crate::theme::Palette, cx: &mut Context<Panel>) -> Row {
    let full = count >= MAX_PRESETS;
    let button = ui::secondary("preset-save", "Save current screens as preset", cx)
        .disabled(full)
        .when(full, |b| b.tooltip(format!("A desk keeps up to {MAX_PRESETS} presets")))
        .on_click(cx.listener(|panel, _, _, cx| start_naming(panel, Naming::New, cx)));
    let hint = (count == 0).then(|| ui::description("Save the screens' settings to put them back in one click", p));
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(tokens::SPACE_8))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_12))
        .children(hint)
        .child(button)
        .into_any_element()
        .into()
}

/// The Presets section: a row for each preset, and the button that saves the screens as a new one.
pub fn section_of(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> AnyElement {
    let p = palette(cx);
    let list = on_desk(panel);
    // A new or renamed preset opens its name for editing.
    if panel.focus_preset_name {
        let text = match &panel.preset_naming {
            Some(Naming::Rename(id)) => list.iter().find(|x| x.id == *id).map(|x| x.name.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        panel.preset_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        panel.focus_preset_name = false;
    }
    let mut rows: Vec<Row> = Vec::new();
    for (i, preset) in list.iter().enumerate() {
        let renaming = panel.preset_naming == Some(Naming::Rename(preset.id.clone()));
        rows.push(if renaming { naming_row(panel) } else { preset_row(preset, i, p, cx) });
    }
    rows.push(if panel.preset_naming == Some(Naming::New) { naming_row(panel) } else { save_row(list.len(), p, cx) });
    section("Presets", card(rows, p), p)
}
