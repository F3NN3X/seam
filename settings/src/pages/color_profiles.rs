//! Color profiles: the profiles tied to each screen. Add one, make one the default, take one off
//! the screen or out of Windows. Everything goes through the tray's `color.*` requests, which
//! answer from Windows' color system.

use super::screen_chips::{chips, chosen};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::{self, Choice, Row, card, row, section};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Disableable, Icon, WindowExt};
use gpui_kit::*;
use seam::display::ScreenView;
use seam::display::color::{ColorList, ProfileView, Scope};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What the tray said each screen has, by id. The panel's memory only.
#[derive(Default)]
pub struct Colors {
    pub lists: HashMap<String, ColorList>,
    /// The screens being asked about.
    asked: HashSet<String>,
}

/// Ask the tray for a screen's profiles.
fn load(panel: &mut Panel, id: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.colors.asked.insert(id.clone());
    panel.call("color.list", json!({ "id": id }), window, cx, move |panel, result, window, cx| {
        panel.colors.asked.remove(&id);
        match result {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<ColorList>(v) {
                    panel.colors.lists.insert(id, list);
                    cx.notify();
                }
            }
            Err(e) => window.push_notification(refusal("Color profiles not read", &error_text(&e)), cx),
        }
    });
}

/// Ask for the profiles of the screen the page shows, unless they are known or on their way.
pub fn ensure(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    // A screen that is off has no profiles to read.
    let Some(id) = chosen(panel).map(|at| &panel.display[at]).filter(|s| s.active).map(|s| s.id.clone()) else {
        return;
    };
    if !panel.colors.lists.contains_key(&id) && !panel.colors.asked.contains(&id) {
        load(panel, id, window, cx);
    }
}

/// Forget what was read, so the next look asks again.
pub fn forget(panel: &mut Panel) {
    panel.colors.lists.clear();
}

/// Ask the tray for one change to a screen, then read its profiles again. `then` runs when it was made.
fn send(
    panel: &Panel,
    screen: String,
    method: &'static str,
    params: Value,
    window: &mut Window,
    cx: &mut Context<Panel>,
    then: impl FnOnce(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) {
    panel.call(method, params, window, cx, move |panel, result, window, cx| {
        match result {
            Ok(_) => then(panel, window, cx),
            Err(e) => window.push_notification(refusal("Color profile not changed", &error_text(&e)), cx),
        }
        load(panel, screen, window, cx);
    });
}

/// Make a profile the screen's default, or with `hdr` its HDR profile, and offer to go back.
pub fn make_default(panel: &mut Panel, id: &str, file: &str, hdr: bool, window: &mut Window, cx: &mut Context<Panel>) {
    let list = panel.colors.lists.get(id).cloned().unwrap_or_default();
    let before = list.profiles.iter().find(|p| p.default && p.hdr == hdr).map(|p| p.file.clone());
    let was_per_user = list.per_user;
    let name = list.profiles.iter().find(|p| p.file == file).map_or(file, |p| p.name.as_str()).to_string();
    let number = panel.display.iter().find(|s| s.id == id).map_or(0, |s| s.number);
    let (screen, file) = (id.to_string(), file.to_string());
    let params = json!({ "id": id, "file": file, "hdr": hdr });
    send(panel, screen.clone(), "color.default", params, window, cx, move |panel, window, cx| {
        let what = if hdr { "the HDR profile" } else { "the default" };
        let said = format!("Made «{name}» {what} for screen {number}");
        let Some(before) = before.filter(|b| !b.eq_ignore_ascii_case(&file)) else {
            window.push_notification(Notification::new().message(said), cx);
            return;
        };
        let back = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            let params = json!({ "id": screen, "file": before, "hdr": hdr });
            // Making a default turns "use my settings" on, so going back turns it off if it was.
            let (id, off) = (screen.clone(), !hdr && !was_per_user);
            send(panel, screen.clone(), "color.default", params, window, cx, move |panel, window, cx| {
                if off {
                    send(
                        panel,
                        id.clone(),
                        "color.per_user",
                        json!({ "id": id, "on": false }),
                        window,
                        cx,
                        |_, _, _| {},
                    );
                }
            });
        };
        panel.offer_undo(said, back, window, cx);
    });
}

/// The file picker, then `color.add` with what was picked. It can't filter by extension, so the tray
/// checks the file.
fn choose(id: String, window: &mut Window, cx: &mut Context<Panel>) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Choose color profile".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        let Some(path) = paths.first().map(|p| p.display().to_string()) else { return };
        let _ = this.update_in(cx, move |panel, window, cx| {
            let params = json!({ "id": id, "path": path });
            send(panel, id.clone(), "color.add", params, window, cx, |_, _, _| {});
        });
    })
    .detach();
}

/// Open the color folder with the profile's file selected.
fn show_in_folder(file: &str) {
    let Some(path) = seam::display::wcs::directory().map(|d| d.join(file)) else { return };
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
}

/// The dialog that asks before a profile is deleted from Windows.
fn ask_to_uninstall(id: String, file: String, name: String, window: &mut Window, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    window.open_dialog(cx, move |dialog, _, cx| {
        let p = palette(cx);
        let (view, id, file) = (view.clone(), id.clone(), file.clone());
        dialog
            .w(px(420.))
            .title(format!("Remove «{name}» from Windows?"))
            .child(text_style(div(), tokens::BODY).text_color(p.text_secondary).child(
                "Windows deletes the file, also for other accounts on this PC that use it. Seam can't bring it back",
            ))
            .footer(
                DialogFooter::new()
                    .child(DialogClose::new().trigger(|b| b.label("Keep profile")))
                    .child(DialogAction::new().child(ui::primary("color-uninstall-ok", "Remove profile"))),
            )
            .on_ok(move |_, window, cx| {
                let (id, file) = (id.clone(), file.clone());
                let _ = view.update(cx, |panel, cx| {
                    let params = json!({ "file": file });
                    send(panel, id, "color.uninstall", params, window, cx, |_, _, _| {});
                });
                true
            })
    });
}

fn value(text: &'static str, p: crate::theme::Palette) -> Div {
    text_style(div(), tokens::BODY).text_color(p.text_secondary).child(text)
}

/// The `…` menu of a profile.
fn more(i: usize, profile: &ProfileView, screen: &ScreenView, cx: &mut Context<Panel>) -> AnyElement {
    let weak = cx.entity().downgrade();
    let (file, name, id) = (profile.file.clone(), profile.name.clone(), screen.id.clone());
    let own = profile.scope == Scope::User;
    ui::secondary(("color-more", i), "", cx)
        .ghost()
        .icon(Icon::new(assets::IconName::Ellipsis))
        .accessibility_label(format!("More for {}", profile.name))
        .dropdown_menu(move |menu, _, _| {
            let (shown, off, gone) = (file.clone(), file.clone(), file.clone());
            let (weak_off, weak_gone) = (weak.clone(), weak.clone());
            let (id_off, id_gone, name) = (id.clone(), id.clone(), name.clone());
            let menu = menu.item(PopupMenuItem::new("Show in folder").on_click(move |_, _, _| show_in_folder(&shown)));
            // A profile Windows sets for every account is taken off by Windows only.
            let menu = if own {
                menu.item(PopupMenuItem::new("Remove from this screen").on_click(move |_, window, cx| {
                    let (id, file) = (id_off.clone(), off.clone());
                    let _ = weak_off.update(cx, |panel, cx| {
                        let params = json!({ "id": id, "file": file });
                        send(panel, id, "color.remove", params, window, cx, |_, _, _| {});
                    });
                }))
            } else {
                menu
            };
            menu.item(PopupMenuItem::new("Remove from Windows").on_click(move |_, window, cx| {
                let (id, file, name) = (id_gone.clone(), gone.clone(), name.clone());
                let _ = weak_gone.update(cx, |_, cx| ask_to_uninstall(id, file, name, window, cx));
            }))
        })
        .into_any_element()
}

fn profile_row(
    i: usize,
    profile: &ProfileView,
    screen: &ScreenView,
    view: &Entity<Panel>,
    cx: &mut Context<Panel>,
) -> Row {
    let p = palette(cx);
    let whose = match profile.scope {
        Scope::User => "for you",
        Scope::System => "for everyone",
    };
    let about = format!("{}, {whose}", profile.file);
    let state = if profile.default {
        value("Default", p).into_any_element()
    } else {
        let (view, id, file) = (view.clone(), screen.id.clone(), profile.file.clone());
        ui::secondary(("color-default", i), "Make default", cx)
            .on_click(move |_, window, cx| {
                let (id, file) = (id.clone(), file.clone());
                view.update(cx, |panel, cx| make_default(panel, &id, &file, false, window, cx));
            })
            .into_any_element()
    };
    let control = div().flex().items_center().gap(px(tokens::SPACE_8)).child(state).child(more(i, profile, screen, cx));
    row(profile.name.clone(), Some(about.into()), control, p)
}

/// The HDR profile's Select: any profile the screen has, the HDR ones first.
fn hdr_row(screen: &ScreenView, list: &ColorList, view: &Entity<Panel>, cx: &mut Context<Panel>) -> Row {
    let p = palette(cx);
    let mut seen = HashSet::new();
    let ordered = list.profiles.iter().filter(|p| p.hdr).chain(list.profiles.iter().filter(|p| !p.hdr));
    let mut options: Vec<Choice> =
        ordered.filter(|p| seen.insert(p.file.clone())).map(|p| Choice::new(p.file.clone(), p.name.clone())).collect();
    options.push(Choice::new("", "Windows HDR default").unlisted());
    let now = list.profiles.iter().find(|p| p.hdr && p.default).map_or("", |p| p.file.as_str());
    let (view, id) = (view.clone(), screen.id.clone());
    let pick = ui::select("color-hdr", "HDR color profile", options, now, 240., cx, move |key, window, cx| {
        let id = id.clone();
        view.update(cx, |panel, cx| make_default(panel, &id, key, true, window, cx));
    });
    row("HDR color profile", Some("Used while HDR is on".into()), pick, p)
}

fn options(
    screen: &ScreenView,
    list: &ColorList,
    view: &Entity<Panel>,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let p = palette(cx);
    let (switch_view, id) = (view.clone(), screen.id.clone());
    let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
        let id = id.clone();
        switch_view.update(cx, |panel, cx| {
            let params = json!({ "id": id, "on": on });
            send(panel, id, "color.per_user", params, window, cx, |_, _, _| {});
        });
    };
    let switch = ui::switch("color-per-user", "Use my settings for this screen", list.per_user, window, cx, toggle);
    let about = "Off uses the profiles Windows picks for every account";
    let mut rows = vec![row("Use my settings for this screen", Some(about.into()), switch, p)];
    if list.hdr_capable {
        rows.push(hdr_row(screen, list, view, cx));
    }
    section("Options", card(rows, p), p)
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let at = chosen(panel);
    let screen = at.map(|i| panel.display[i].clone());
    let shown = screen.as_ref().map(|s| s.id.clone());
    let add = ui::primary("color-add", "Add profile").disabled(screen.as_ref().is_none_or(|s| !s.active)).on_click(
        cx.listener(move |_, _, window, cx| {
            if let Some(id) = shown.clone() {
                choose(id, window, cx);
            }
        }),
    );
    let header = ui::page_header(
        "Color profiles",
        "Windows uses the default profile to show colors on a screen",
        Some("Color profiles"),
        p,
        cx,
    )
    .child(div().flex_none().child(add));
    let body = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    let (Some(at), Some(screen)) = (at, screen) else {
        return body.child(ui::description("Start Seam to see the screens", p));
    };
    let body = body.child(chips("color-pick", panel, at, ensure, window, cx));
    if !screen.active {
        return body.child(ui::note("Turn it on to change its settings", None, p));
    }
    let Some(list) = panel.colors.lists.get(&screen.id).cloned() else { return body };
    let view = cx.entity();
    // In the tray's order, which doesn't follow the default: a row that moved on Make default would put
    // the next row's Make default under the pointer.
    let shown: Vec<&ProfileView> = list.profiles.iter().filter(|p| !p.hdr).collect();
    if shown.is_empty() {
        let add = ui::primary("color-add-empty", "Add profile").on_click({
            let id = screen.id.clone();
            cx.listener(move |_, _, window, cx| choose(id.clone(), window, cx))
        });
        let empty =
            ui::note("Windows uses its own profile for this screen. Add one to change how colors look", Some(add), p);
        return body.child(empty).child(options(&screen, &list, &view, window, cx));
    }
    let rows: Vec<Row> =
        shown.iter().enumerate().map(|(i, profile)| profile_row(i, profile, &screen, &view, cx)).collect();
    body.child(card(rows, p)).child(options(&screen, &list, &view, window, cx))
}
