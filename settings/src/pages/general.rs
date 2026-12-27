//! App-wide things: startup, other apps and assistants, files.

use crate::pages::workspaces::{all, desk_sig};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, card, row, row_with, section, switch};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::*;
use seam::api::CallError;
use seam::autostart;
use seam::config::diff_patch;
use seam::config::folder::{FolderState, Problem};
use seam::config::{Config, RestoreApps, SignInMode, TrayClick};
use seam::package::{self, Startup};
use seam::workspace;
use serde_json::{Value, json};
use std::path::PathBuf;

pub mod backups;
mod folder;

fn export(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let dir = dirs_home();
    let chosen = cx.prompt_for_new_path(&dir, Some("seam-config.json"));
    panel.call("config.get", json!({}), window, cx, move |_, result, window, cx| {
        let mut config = match result {
            Ok(config) => config,
            Err(e) => return window.push_notification(refusal("Settings not exported", &error_text(&e)), cx),
        };
        // A settings file shouldn't point another PC at my folder.
        if let Some(fields) = config.as_object_mut() {
            fields.remove("config_folder");
            fields.remove("sync");
        }
        // Folders and pages say where I've been, so they stay on this PC (D330).
        let desks = config.get_mut("desks").and_then(Value::as_object_mut);
        for desk in desks.into_iter().flat_map(|d| d.values_mut()) {
            // Display presets name this PC's screens too.
            if let Some(fields) = desk.as_object_mut() {
                fields.remove("display_presets");
                // In the file each desk's workspaces are its own.
                fields.remove("workspaces_from");
            }
            if let Some(list) = desk.get_mut("workspaces").and_then(Value::as_array_mut) {
                // Startup commands stay on this PC too (D737).
                // So do display settings, which name this PC's screens by serial number.
                let kept = workspace::without_commands(&workspace::without_open_with(&workspace::without_places(list)));
                *list = workspace::unpaired(&workspace::display::without_display(&kept));
            }
        }
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let saved = serde_json::to_string_pretty(&config).map_err(std::io::Error::other);
            let saved = saved.and_then(|text| std::fs::write(&path, text));
            let _ = cx.update(|window, cx| match saved {
                Ok(()) => window.push_notification(Notification::new().message("Exported your settings"), cx),
                Err(e) => window.push_notification(refusal("Settings not exported", &e.to_string()), cx),
            });
        })
        .detach();
    });
}

fn dirs_home() -> PathBuf {
    std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), PathBuf::from)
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
        let parsed = read.and_then(|bytes| Config::from_import(&bytes));
        let _ = this.update_in(cx, move |this, window, cx| match parsed {
            Ok(next) => confirm_import(this, next, window, cx),
            Err(e) => window.push_notification(refusal("That file can't be imported", &e), cx),
        });
    })
    .detach();
}

fn confirm_import(panel: &Panel, next: Config, window: &mut Window, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    let about = if panel.config.config_folder.is_some() {
        "A copy of your current settings stays in the settings folder. Your other PCs get these settings too"
    } else {
        "A copy of your current settings stays in the settings folder"
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, next) = (view.clone(), next.clone());
        alert
            .title("Replace your settings?")
            .description(about)
            .ok_text("Import")
            .cancel_text("Cancel")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                let next = next.clone();
                // The tray backs up the settings first. Without that copy, nothing is imported.
                let _ = view.update(cx, |panel, cx| {
                    let reason = json!({ "reason": "import" });
                    panel.call("backup.create", reason, window, cx, move |panel, result, window, cx| match result {
                        Ok(_) => apply_import(panel, &next, window, cx),
                        Err(e) => window.push_notification(refusal("Nothing imported", &error_text(&e)), cx),
                    });
                });
                true
            })
    });
}

/// Replace every setting with the file's, and say so once the tray has taken them.
fn apply_import(panel: &mut Panel, next: &Config, window: &mut Window, cx: &mut Context<Panel>) {
    let (Ok(old), Ok(new)) = (serde_json::to_value(&panel.config), serde_json::to_value(next)) else { return };
    let patch = diff_patch(&old, &new);
    panel.call("config.patch", json!({ "patch": patch }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(_) => window.push_notification(Notification::new().message("Imported your settings"), cx),
            Err(e) => window.push_notification(refusal("Nothing imported", &error_text(&e)), cx),
        }
        panel.reload_config(window, cx);
    });
}

/// Seam reopening the apps turns Windows' Restart apps off, so ask first (D128).
/// Cancel leaves Windows reopening them.
fn confirm_seam_reopens(window: &mut Window, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let view = view.clone();
        alert
            .title("Turn off Windows' Restart apps?")
            .description(
                "Windows would also reopen apps at sign-in, so they'd open twice. Seam turns its setting off while Seam reopens them, and puts it back when you switch back or turn restore off.",
            )
            .ok_text("Turn it off")
            .cancel_text("Cancel")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                let _ = view.update(cx, |panel, cx| panel.patch(json!({ "restore_apps": "seam" }), window, cx));
                true
            })
    });
}

/// Open the settings folder: the chosen one when the settings are kept in one, else this PC's own.
fn open_folder(chosen: Option<&str>) {
    let dir = chosen.map_or_else(package::settings_dir, PathBuf::from);
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
}

/// Open this PC's settings folder with one of its files selected.
fn show_file(name: &str) {
    let file = package::settings_dir().join(name);
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn();
}

/// Where the settings are. The Store copy's live in its package folder.
fn folder_label(chosen: Option<&str>) -> String {
    if let Some(chosen) = chosen {
        return chosen.to_string();
    }
    let dir = package::settings_dir().display().to_string();
    match std::env::var("LOCALAPPDATA") {
        Ok(local) if package::is_packaged() => dir.replacen(&local, "%LOCALAPPDATA%", 1),
        _ => r"%APPDATA%\Seam".to_string(),
    }
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let view = cx.entity();

    let startup = startup_section(panel, &view, p, window, cx);
    let standing_by = standing_by_note(panel, p, cx);
    let folder_notes = folder::notes(panel, p, cx);
    let others = others_section(panel, &view, p, window, cx);
    let debug_log = switch(
        "debug-log",
        "Debug log",
        panel.config.debug_log,
        window,
        cx,
        setter(&view, |on| json!({ "debug_log": on })),
    );
    let files = files_section(panel, debug_log, p, cx);
    let backups = backups::section(panel, p, cx);
    backups::warn_if_held(panel, window, cx);
    let header = ui::page_title(
        "General",
        "How Seam starts, works with other apps, and where it keeps its files",
        Some("When you sign in"),
        p,
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(px(ui::SECTION_GAP))
        .child(header)
        .children(standing_by)
        .children(folder_notes)
        .child(startup)
        .child(others)
        .child(files)
        .child(backups)
        .child(
            text_style(div(), tokens::CAPTION)
                .text_color(p.text_muted)
                .child("Seam follows your Windows light or dark mode"),
        )
}

/// A switch's change handler that patches one boolean setting.
fn setter(view: &Entity<Panel>, patch: fn(bool) -> Value) -> impl Fn(bool, &mut Window, &mut App) + 'static + use<> {
    let view = view.clone();
    move |on: bool, window: &mut Window, cx: &mut App| {
        view.update(cx, |panel, cx| panel.patch(patch(on), window, cx));
    }
}

/// The Other apps and assistants section: the local API, then the assistants' rows.
fn others_section(
    panel: &Panel,
    view: &Entity<Panel>,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let connected = panel
        .state
        .as_ref()
        .map_or(0, |s| s.clients.iter().filter(|c| *c != "panel" && !c.starts_with(seam::api::MCP_CLIENT)).count());
    let api_about =
        format!("Stream Deck and tools on this PC can read status and switch workspaces. {connected} connected");
    let api = switch(
        "api-enabled",
        "Let other apps control Seam",
        panel.config.api.enabled,
        window,
        cx,
        setter(view, |on| json!({ "api": { "enabled": on } })),
    );
    let mut rows = vec![row("Let other apps control Seam", Some(api_about.into()), api, p)];
    rows.extend(super::assistants::rows(panel, view, window, cx));
    section("Other apps and assistants", card(rows, p), p)
}

/// The Startup section: Windows start-up, what happens at sign-in, new screens and the tray icon.
fn startup_section(
    panel: &Panel,
    view: &Entity<Panel>,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    // The Store copy asks Windows, which can keep the task off. Until it
    // answers, the switch can't be used.
    let packaged = package::is_packaged();
    let locked = packaged && panel.startup.is_none_or(Startup::locked);
    let blocked = packaged && panel.startup.is_some_and(Startup::locked);
    let start_on = if packaged { panel.startup.is_some_and(Startup::is_on) } else { autostart::is_enabled() };
    let start_with_windows = div().opacity(if locked { 0.5 } else { 1. }).child(switch(
        "autostart",
        "Start with Windows",
        start_on,
        window,
        cx,
        {
            let view = view.clone();
            move |on, _, cx| {
                if locked {
                    return;
                }
                if packaged {
                    view.update(cx, |panel, cx| panel.set_startup(on, cx));
                    return;
                }
                if let Ok(tray) = std::env::current_exe().map(|e| e.with_file_name("seam.exe")) {
                    autostart::set(on, &tray);
                }
                view.update(cx, |_, cx| cx.notify());
            }
        },
    ));
    let start_about = if blocked {
        "Turned off in Windows Settings, Startup apps"
    } else {
        "Seam waits in the tray after you sign in"
    };
    let offer = switch(
        "ask-new-desks",
        "Offer to line up new screens",
        panel.config.ask_new_desks,
        window,
        cx,
        setter(view, |on| json!({ "ask_new_desks": on })),
    );
    let tray_wheel = switch(
        "tray-wheel-brightness",
        "Scroll on the tray icon changes brightness",
        panel.config.tray_wheel_brightness,
        window,
        cx,
        setter(view, |on| json!({ "tray_wheel_brightness": on })),
    );
    let sig = desk_sig(panel);
    let sign_in = panel.config.desks.get(&sig).map(|d| d.choice()).unwrap_or_default();
    let workspaces = all(panel);
    let mode_at = match sign_in.mode {
        SignInMode::Nothing => 0,
        SignInMode::LastSession => 1,
        SignInMode::Workspace => 2,
    };
    let when = ui::segmented(
        "sign-in-mode",
        "When I sign in",
        &["Nothing", "Offer my last session", "Open a workspace"],
        mode_at,
        window,
        cx,
        {
            let (view, sig) = (view.clone(), sig.clone());
            move |i, window, cx| {
                let mode = ["nothing", "last_session", "workspace"][i.min(2)];
                let chosen = json!({ "mode": mode });
                if !sig.is_empty() {
                    let patch = json!({ "desks": { sig.clone(): { "sign_in": chosen } } });
                    view.update(cx, |panel, cx| panel.patch(patch, window, cx));
                }
            }
        },
    );
    let workspace_choice = workspace_choice(&sig, sign_in.workspace.clone(), workspaces, cx);
    let ask_first = switch("sign-in-ask", "Ask first", sign_in.ask, window, cx, {
        let (view, sig) = (view.clone(), sig.clone());
        move |on, window, cx| {
            let patch = json!({ "desks": { sig.clone(): { "sign_in": { "ask": on } } } });
            view.update(cx, |panel, cx| panel.patch(patch, window, cx));
        }
    });
    let seam_reopens = panel.config.restore_apps == RestoreApps::Seam;
    let offers_last = sign_in.mode == SignInMode::LastSession;
    let reopen_choice = ui::segmented(
        "restore-apps",
        "Who reopens the apps",
        &["Windows", "Seam"],
        usize::from(seam_reopens),
        window,
        cx,
        {
            let view = view.clone();
            move |i, window, cx| {
                // It only applies when Seam offers the last session, so it does nothing otherwise.
                if !offers_last {
                    return;
                }
                view.update(cx, |panel, cx| match i {
                    0 => panel.patch(json!({ "restore_apps": "windows" }), window, cx),
                    _ if panel.config.restore_apps != RestoreApps::Seam => confirm_seam_reopens(window, cx),
                    _ => {}
                })
            }
        },
    );
    let restart_note = (sign_in.mode == SignInMode::LastSession
        && seam_reopens
        && panel.state.as_ref().is_some_and(|s| s.restart_apps))
    .then(|| {
        let open = ui::secondary("open-sign-in-options", "Open Sign-in options", cx)
            .on_click(|_, _, cx| cx.open_url("ms-settings:signinoptions"));
        ui::note("Windows' Restart apps is on again, so apps may open twice", Some(open), p)
    });
    let clicking = match panel.config.tray_click {
        TrayClick::Open => 0,
        TrayClick::LineUp => 1,
        TrayClick::QuickPanel => 2,
    };
    let tray_click = ui::segmented(
        "tray-click",
        "Clicking the tray icon",
        &["Opens Seam", "Starts Line Up", "Opens the quick panel"],
        clicking,
        window,
        cx,
        {
            let view = view.clone();
            move |i, window, cx| {
                let value = ["open", "line_up", "quick_panel"][i.min(2)];
                view.update(cx, |panel, cx| panel.patch(json!({ "tray_click": value }), window, cx));
            }
        },
    );

    let mut startup_rows = vec![
        row("Start with Windows", Some(start_about.into()), start_with_windows, p),
        row(
            "When I sign in",
            Some(
                if sig.is_empty() {
                    "Waiting for Seam to report this desk"
                } else {
                    "What Seam does on this desk when it starts"
                }
                .into(),
            ),
            div().opacity(if sig.is_empty() { 0.5 } else { 1. }).child(when),
            p,
        ),
    ];
    if sign_in.mode == SignInMode::Workspace {
        startup_rows.push(row(
            "Workspace",
            Some("Switches to it like any workspace switch".into()),
            workspace_choice,
            p,
        ));
        startup_rows.push(row(
            "Ask first",
            Some("Shows a notice to click, and opens nothing until you do".into()),
            ask_first,
            p,
        ));
    }
    startup_rows.extend([
        ui::dimmed(
            row("Who reopens the apps", Some("Seam puts each window back either way".into()), reopen_choice, p),
            "restore-apps-row",
            (!offers_last).then_some("Applies when Seam offers your last session"),
        ),
        row("Offer to line up new screens", Some("Asks once when a screen Seam hasn't seen connects".into()), offer, p),
        row("Clicking the tray icon", Some("Right-click always shows the menu".into()), tray_click, p),
        row(
            "Scroll on the tray icon changes brightness",
            Some("Moves every screen by the brightness step, which is set on Shortcuts".into()),
            tray_wheel,
            p,
        ),
    ]);
    section(
        "Startup",
        card(startup_rows, p)
            .within(false, |card| div().flex().flex_col().gap(px(8.)).child(card).children(restart_note)),
        p,
    )
}

/// The menu that picks the workspace to open at sign-in.
fn workspace_choice(
    sig: &str,
    current: Option<String>,
    workspaces: Vec<workspace::Workspace>,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let shown = workspaces.iter().find(|w| Some(&w.id) == current.as_ref());
    let label = shown.map_or_else(|| "Choose a workspace".to_string(), |w| w.name.clone());
    let weak = cx.entity().downgrade();
    let sig = sig.to_string();
    let menu = move |mut menu: gpui_kit::component::menu::PopupMenu, _: &mut Window, _: &mut Context<_>| {
        for w in &workspaces {
            let (weak, sig, id) = (weak.clone(), sig.clone(), w.id.clone());
            let checked = current.as_deref() == Some(w.id.as_str());
            menu = menu.item(PopupMenuItem::new(w.name.clone()).checked(checked).on_click(move |_, window, cx| {
                let patch = json!({ "desks": { sig.clone(): { "sign_in": { "workspace": id.clone() } } } });
                let _ = weak.update(cx, |panel, cx| panel.patch(patch, window, cx));
            }));
        }
        menu
    };
    ui::secondary("sign-in-workspace", label.clone(), cx)
        .dropdown_caret(true)
        .accessibility_label(format!("Workspace to open: {label}"))
        .dropdown_menu(menu)
        .into_any_element()
}

/// Paused or waiting for a full-screen app, in words, with the way out of a pause.
fn standing_by_note(panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Option<Div> {
    panel.state.as_ref().and_then(|s| {
        if s.paused {
            let resume = ui::secondary("resume-seam", "Resume", cx).on_click(cx.listener(|this, _, window, cx| {
                this.command("seam.pause", json!({ "on": false }), window, cx);
            }));
            Some(ui::note("Paused. Resume to bring back shortcuts, snapping and the pointer remap", Some(resume), p))
        } else {
            s.stepped_aside.then(|| ui::note("Stepped aside for a full-screen app", None, p))
        }
    })
}

/// The Files and troubleshooting section, around the debug log switch.
fn files_section(panel: &Panel, debug_log: Stateful<Div>, p: Palette, cx: &mut Context<Panel>) -> AnyElement {
    section(
        "Files and troubleshooting",
        card(
            vec![
                row_with("Settings folder", Some(folder::about(panel, p, cx)), folder::control(panel, cx)),
                row("Debug log", Some("Writes remaps and screen changes to seam.log".into()), debug_log, p),
            ],
            p,
        ),
        p,
    )
}
