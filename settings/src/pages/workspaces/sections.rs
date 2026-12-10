//! The two sections under a workspace: what happens when you switch to it, and what holds for all.

use super::edit;
use crate::pages::shortcuts::shortcut_row;
use crate::pages::workspace_editor;
use crate::panel::{Panel, error_text, refusal};
use crate::theme::Palette;
use crate::theme::tokens;
use crate::ui::{self, Choice, Row, card, row, section, segmented, switch};
use gpui_kit::component::WindowExt;
use gpui_kit::*;
use seam::config::ClosedApps;
use seam::state::Screen;
use seam::workspace::{self, OpenWindows, OtherWindows, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What Update from screen can do with an app that isn't open, in the order the
/// Segmented shows them.
pub(super) const CLOSED_CHOICES: [(ClosedApps, &str); 3] =
    [(ClosedApps::Keep, "Keep"), (ClosedApps::TurnOff, "Turn off"), (ClosedApps::Remove, "Remove")];

/// Slot of the shortcut row's buttons, past the Shortcuts page's own.
const SHORTCUT_SLOT: usize = 7000;

/// "When you switch to «Name»": its shortcut, and what a switch starts, shows and leaves alone.
pub(super) fn switch_section(
    panel: &mut Panel,
    ws: &Workspace,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let view = cx.entity();
    let action = format!("workspace:{}", ws.id);
    let about = format!("Switch to {} from anywhere in Windows", ws.name);
    let shortcut = shortcut_row(panel, "Shortcut".into(), action, ws.hotkey.as_ref(), (SHORTCUT_SLOT, Some(about)), cx);
    let id = ws.id.clone();
    let start_missing = switch("start-missing", "Start missing apps", ws.launch_missing, window, cx, {
        let (view, id) = (view.clone(), id.clone());
        move |on, window, cx| {
            let id = id.clone();
            view.update(cx, |panel, cx| edit(panel, &id, window, cx, |ws| ws.launch_missing = on));
        }
    });
    let show_all = switch("show-all", "Bring back minimized windows", ws.show_all, window, cx, {
        let (view, id) = (view.clone(), id.clone());
        move |on, window, cx| {
            let id = id.clone();
            view.update(cx, |panel, cx| edit(panel, &id, window, cx, |ws| ws.show_all = on));
        }
    });
    let open_selected = usize::from(ws.open_windows == OpenWindows::Leave);
    let open = segmented(
        "open-windows",
        "Windows already open",
        &["Move back", "Leave where they are"],
        open_selected,
        window,
        cx,
        {
            let (view, id) = (view.clone(), id.clone());
            move |i, window, cx| {
                let id = id.clone();
                let mode = [OpenWindows::Move, OpenWindows::Leave][i.min(1)];
                view.update(cx, |panel, cx| edit(panel, &id, window, cx, |ws| ws.open_windows = mode));
            }
        },
    );
    let selected = match ws.other_windows {
        OtherWindows::Leave => 0,
        OtherWindows::Minimize => 1,
        OtherWindows::Close => 2,
    };
    let others = segmented(
        "other-windows",
        "Other windows",
        &["Leave", "Minimize", "Close"],
        selected,
        window,
        cx,
        move |i, window, cx| {
            let id = id.clone();
            let mode = [OtherWindows::Leave, OtherWindows::Minimize, OtherWindows::Close][i.min(2)];
            view.update(cx, |panel, cx| edit(panel, &id, window, cx, |ws| ws.other_windows = mode));
        },
    );
    let screens = panel.state.as_ref().map(|s| s.screens.clone()).unwrap_or_default();
    // A one-screen desk has nothing to choose, unless a scope was set elsewhere (brief J).
    let scope_row = (screens.len() > 1 || ws.scope.is_some()).then(|| scope_row(ws, &screens, p, cx));
    let mut rows: Vec<ui::Row> = scope_row.into_iter().collect();
    rows.extend([
        shortcut,
        row("Start missing apps", Some("Apps that aren't open start, in the order above".into()), start_missing, p),
        row(
            "Windows already open",
            Some("New windows always go to their place. Put windows back moves every window".into()),
            open,
            p,
        ),
        row(
            "Bring back minimized windows",
            Some("A window saved minimized comes back, in its place".into()),
            show_all,
            p,
        ),
        row("Other windows", Some("Close asks each app first, so it can save".into()), others, p),
    ]);
    rows.extend(workspace_editor::zones_section(panel, ws, window, cx).into_iter().map(Row::from));
    section(format!("When you switch to {}", ws.name), card(rows, p), p)
}

/// The Select's key for All screens.
const ALL_SCREENS: &str = "";

/// The Screens Select's items: All screens, then each screen by its Line Up number and name.
/// The second is whether the workspace's screen isn't connected, which shows as the value only.
fn scope_options(screens: &[Screen], scope: Option<&str>) -> (Vec<(String, String)>, bool) {
    let name = |s: &Screen| match s.name.is_empty() {
        true => format!("Screen {}", s.number),
        false => format!("Screen {}, {}", s.number, s.name),
    };
    let items = std::iter::once((ALL_SCREENS.to_string(), "All screens".to_string()))
        .chain(screens.iter().map(|s| (s.id.clone(), name(s))))
        .collect();
    (items, scope.is_some_and(|id| screens.iter().all(|s| s.id != id)))
}

/// "Screens": All screens, or the one screen a switch to the workspace changes (D781).
fn scope_row(ws: &Workspace, screens: &[Screen], p: Palette, cx: &mut Context<Panel>) -> Row {
    let view = cx.entity();
    let current = ws.scope.clone().unwrap_or_default();
    let (items, gone) = scope_options(screens, ws.scope.as_deref());
    let not_connected = gone.then(|| Choice::new(current.clone(), "Screen not connected").muted().unlisted());
    let choices: Vec<Choice> = items.into_iter().map(|(k, l)| Choice::new(k, l)).chain(not_connected).collect();
    let id = ws.id.clone();
    let pick = move |key: &str, window: &mut Window, cx: &mut App| {
        let scope = (key != ALL_SCREENS).then(|| key.to_string());
        let id = id.clone();
        view.update(cx, |panel, cx| edit(panel, &id, window, cx, |ws| ws.scope = scope));
    };
    let select = ui::select("workspace-scope", "Screens", choices, &current, SCOPE_WIDTH, cx, pick);
    row("Screens", Some(format!("Which screens a switch to {} changes", ws.name).into()), select, p)
}

/// Wide enough for "Screen 1" and a screen's name.
const SCOPE_WIDTH: f32 = 240.;

/// The one switch for every workspace: put apps in place when they open (§11.1).
fn auto_apply_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let on = panel.config.auto_apply;
    let toggle = switch("auto-apply", "Put apps in place when they open", on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| {
            panel.config_mut().auto_apply = on;
            cx.notify();
            panel.call("autoapply.set", json!({ "on": on }), window, cx, |panel, result, window, cx| {
                if let Err(e) = result {
                    window.push_notification(refusal("Setting left as it was", &error_text(&e)), cx);
                }
                panel.reload_config(window, cx);
            });
        });
    });
    let about = "A window that opens goes where the active workspace puts it, once";
    row("Put apps in place when they open", Some(about.into()), toggle, p)
}

/// "Offer to restore after screens change" (D746): this PC's own, off until it is turned on.
fn offer_restore_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let title = "Offer to restore after screens change";
    let on = panel.config.workspaces_offer_restore;
    let toggle = switch("offer-restore", title, on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.patch(json!({ "workspaces_offer_restore": on }), window, cx));
    });
    let about =
        "When screens are plugged in or out, or the PC wakes, Seam asks before putting the workspace's windows back";
    row(title, Some(about.into()), toggle, p)
}

/// "Put windows back when screens return": this PC's own, on unless it is turned off.
fn restore_on_return_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let title = "Put windows back when screens return";
    let on = panel.config.workspaces_restore_on_return;
    let toggle = switch("restore-on-return", title, on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.patch(json!({ "workspaces_restore_on_return": on }), window, cx));
    });
    let about =
        "After a remote or streaming session, or when you dock again, the workspace's windows go back where they were";
    row(title, Some(about.into()), toggle, p)
}

/// "Show the workspace name when I switch" (D770): on unless it is turned off.
fn switch_label_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let title = "Show the workspace name when I switch";
    let on = panel.config.workspaces_switch_label;
    let toggle = switch("switch-label", title, on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.patch(json!({ "workspaces_switch_label": on }), window, cx));
    });
    row(title, Some("A short label appears on each screen the switch changed".into()), toggle, p)
}

/// "Remember folders and pages" (D330), and while some are still saved, the button that
/// forgets them on every desk.
fn places_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let on = panel.config.workspaces_remember_places;
    let title = "Remember folders and pages";
    let toggle = switch("remember-places", title, on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.patch(json!({ "workspaces_remember_places": on }), window, cx));
    });
    let with_places = |panel: &Panel| -> BTreeMap<String, Vec<Value>> {
        let desks = panel.config.desks.iter().filter(|(_, d)| workspace::has_places(&d.workspaces));
        desks.map(|(sig, d)| (sig.clone(), workspace::without_places(&d.workspaces))).collect()
    };
    let forget = (!with_places(panel).is_empty()).then(|| {
        ui::secondary("forget-places", "Forget saved", cx).on_click(cx.listener(move |panel, _, window, cx| {
            let desks: serde_json::Map<String, Value> =
                with_places(panel).into_iter().map(|(sig, list)| (sig, json!({ "workspaces": list }))).collect();
            panel.patch(json!({ "desks": desks }), window, cx);
        }))
    });
    let about = "Explorer opens the same folder and browsers the same page when a workspace starts them";
    row(
        title,
        Some(about.into()),
        div().flex().items_center().gap(px(tokens::SPACE_12)).children(forget).child(toggle),
        p,
    )
}

/// "Apps that aren't open": what each one starts at in Update from screen's list.
fn closed_row(panel: &Panel, window: &mut Window, cx: &mut Context<Panel>) -> Row {
    let p = crate::theme::palette(cx);
    let view = cx.entity();
    let title = "Apps that aren't open";
    let selected = CLOSED_CHOICES.iter().position(|(choice, _)| *choice == panel.config.closed_apps()).unwrap_or(0);
    let labels: Vec<&'static str> = CLOSED_CHOICES.iter().map(|(_, label)| *label).collect();
    let choose = segmented("update-closed", title, &labels, selected, window, cx, move |i, window, cx| {
        let choice = CLOSED_CHOICES[i.min(CLOSED_CHOICES.len() - 1)].0;
        view.update(cx, |panel, cx| panel.patch(choice.patch(), window, cx));
    });
    let about = "What Update from screen picks for each one first. You choose for each app when you update";
    row(title, Some(about.into()), choose, p)
}

/// "All workspaces": what holds whichever one is in use.
pub(super) fn all_section(panel: &Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> AnyElement {
    let rows = vec![
        auto_apply_row(panel, window, cx),
        switch_label_row(panel, window, cx),
        offer_restore_row(panel, window, cx),
        restore_on_return_row(panel, window, cx),
        places_row(panel, window, cx),
        closed_row(panel, window, cx),
    ];
    section("All workspaces", card(rows, p), p)
}

#[cfg(test)]
mod tests {
    use super::{Screen, scope_options};
    use serde_json::json;

    fn screen(number: u32, id: &str, name: &str) -> Screen {
        serde_json::from_value(json!({ "number": number, "id": id, "name": name, "primary": false })).expect("a screen")
    }

    #[test]
    fn the_screens_select_names_each_screen_and_keeps_an_unconnected_one_as_the_value() {
        let screens = [screen(1, "a", "PG32UCDM"), screen(2, "b", "")];
        let (items, gone) = scope_options(&screens, None);
        let labels: Vec<&str> = items.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["All screens", "Screen 1, PG32UCDM", "Screen 2"]);
        assert_eq!(items[2].0, "b");
        assert!(!gone);
        assert!(!scope_options(&screens, Some("b")).1);
        assert!(scope_options(&screens, Some("unplugged")).1);
    }
}
