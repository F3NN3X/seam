//! The Backups section: the copies Seam keeps of the settings, the one made with Back up now, and
//! putting one back.

use super::*;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use seam::config::backup::{Backup, Reason};
use seam::state::SaveProblem;
use semver::Version;

/// The backups shown until Show all.
const SHOWN: usize = 10;

/// Ask the tray for the backups, off the UI thread.
fn refresh(panel: &mut Panel, cx: &mut Context<Panel>) {
    let Some(client) = panel.client.clone() else { return };
    panel.asking_backups = true;
    let answer = cx.background_executor().spawn(async move { client.lock().ok()?.call("backup.list", json!({})).ok() });
    cx.spawn(async move |this, cx| {
        let list: Option<Vec<Backup>> = answer.await.and_then(|v| serde_json::from_value(v).ok());
        let _ = this.update(cx, |this, cx| {
            this.asking_backups = false;
            this.backups = Some(list.ok_or(()));
            cx.notify();
        });
    })
    .detach();
}

fn back_up_now(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("backup.create", json!({ "reason": "manual" }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(_) => window.push_notification(Notification::new().message("Backed up your settings"), cx),
            Err(e) => window.push_notification(refusal("Settings not backed up", &error_text(&e)), cx),
        }
        refresh(panel, cx);
    });
}

/// "8 Dec 2026, 11:47", from the local time the backup was made at.
pub fn when(made_at: &str) -> Option<String> {
    let number = |range: std::ops::Range<usize>| made_at.get(range)?.parse::<u32>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute) = (number(11..13)?, number(14..16)?);
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month = months.get(month.checked_sub(1)? as usize)?;
    Some(format!("{day} {month} {year}, {hour:02}:{minute:02}"))
}

/// Why it was made, and by which Seam.
fn what(backup: &Backup) -> String {
    let why = match (backup.reason, &backup.to_version) {
        (Reason::Update, Some(to)) => format!("Before update to {to}"),
        (Reason::Update, None) => "Before update".to_string(),
        (Reason::Import, _) => "Before import".to_string(),
        (Reason::Restore, _) => "Before restore".to_string(),
        (Reason::Schema, _) => "Before settings upgrade".to_string(),
        (Reason::Daily, _) => "Daily".to_string(),
        (Reason::Manual, _) => "Made by you".to_string(),
        (Reason::Unreadable, _) => "Kept when settings didn't load".to_string(),
        (Reason::Unknown, _) => "Made by a newer Seam".to_string(),
    };
    format!("{why} · Seam {}", backup.seam_version)
}

/// Made by a Seam newer than this one, which may have settings this one doesn't know.
fn by_newer(backup: &Backup) -> bool {
    let current = Version::parse(env!("CARGO_PKG_VERSION"));
    matches!((Version::parse(&backup.seam_version), current), (Ok(made), Ok(current)) if made > current)
}

/// Open the backups folder with this one selected.
fn show_in_folder(id: &str) {
    let file = package::settings_dir().join(seam::config::backup::DIR).join(id);
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn();
}

fn confirm_restore(panel: &Panel, backup: &Backup, window: &mut Window, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    let about = if panel.config.config_folder.is_some() {
        "Your current settings are backed up first. Your other PCs get these settings too"
    } else {
        "Your current settings are backed up first"
    };
    let newer = by_newer(backup).then_some("Made by a newer Seam, so settings this version doesn't know are left out");
    let id = backup.id.clone();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, id) = (view.clone(), id.clone());
        let description = div().flex().flex_col().gap(px(tokens::SPACE_8)).child(about).children(newer);
        alert
            .title("Restore this backup?")
            .description(description)
            .ok_text("Restore")
            .cancel_text("Cancel")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                let id = id.clone();
                let _ = view.update(cx, |panel, cx| restore(panel, id, window, cx));
                true
            })
    });
}

fn restore(panel: &mut Panel, id: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("backup.restore", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(_) => window.push_notification(Notification::new().message("Restored your settings"), cx),
            Err(e) => window.push_notification(refusal("Nothing restored", &error_text(&e)), cx),
        }
        panel.reload_config(window, cx);
        refresh(panel, cx);
    });
}

/// A backup made by hand goes for good, so ask first.
fn confirm_delete(id: String, window: &mut Window, cx: &mut Context<Panel>) {
    let view = cx.entity().downgrade();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, id) = (view.clone(), id.clone());
        alert
            .title("Delete this backup?")
            .description("It can't be brought back")
            .ok_text("Delete")
            .cancel_text("Cancel")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                let id = id.clone();
                let _ = view.update(cx, |panel, cx| delete(panel, id, window, cx));
                true
            })
    });
}

fn delete(panel: &mut Panel, id: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("backup.delete", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(_) => window.push_notification(Notification::new().message("Deleted the backup"), cx),
            Err(e) => window.push_notification(refusal("Backup not deleted", &error_text(&e)), cx),
        }
        refresh(panel, cx);
    });
}

/// The `…` of a backup: restore it, show it, and delete one made by hand.
fn menu(i: usize, backup: &Backup, title: &str, cx: &mut Context<Panel>) -> AnyElement {
    let weak = cx.entity().downgrade();
    let backup = backup.clone();
    let menu = move |menu: PopupMenu, _: &mut Window, _: &mut Context<_>| {
        let (restoring, deleting) = (weak.clone(), weak.clone());
        let (to_restore, shown, to_delete) = (backup.clone(), backup.id.clone(), backup.id.clone());
        let menu = menu
            .item(PopupMenuItem::new("Restore this backup…").on_click(move |_, window, cx| {
                let backup = to_restore.clone();
                let _ = restoring.update(cx, |panel, cx| confirm_restore(panel, &backup, window, cx));
            }))
            .item(PopupMenuItem::new("Show in folder").on_click(move |_, _, _| show_in_folder(&shown)));
        if backup.reason != Reason::Manual {
            return menu;
        }
        menu.item(PopupMenuItem::new("Delete this backup").on_click(move |_, window, cx| {
            let id = to_delete.clone();
            let _ = deleting.update(cx, |_, cx| confirm_delete(id, window, cx));
        }))
    };
    ui::secondary(("backup-more", i), "", cx)
        .ghost()
        .icon(Icon::new(assets::IconName::Ellipsis))
        .accessibility_label(format!("More for the backup of {title}"))
        .dropdown_menu(menu)
        .into_any_element()
}

/// Once a visit, while the tray holds saves: nothing changed here is kept.
pub(super) fn warn_if_held(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let Some(state) = panel.state.as_ref().filter(|s| s.saves_held || s.save_problem.is_some()) else { return };
    if panel.saves_warned {
        return;
    }
    let why = match state.save_problem {
        None => "Changes aren't being saved because Seam couldn't keep a copy of your old settings",
        Some(SaveProblem::Unread) => {
            "Changes aren't being saved because Seam couldn't read your settings file. Restart Seam to try again"
        }
        Some(SaveProblem::Failed) => {
            "Changes aren't being saved because Seam couldn't write your settings file. It tries again every 30 seconds"
        }
    };
    panel.saves_warned = true;
    // After this frame: a notice can't be added while the window draws.
    window.defer(cx, move |window, cx| {
        window.push_notification(refusal("Settings not saved", why), cx);
    });
}

/// A line in the card that isn't a setting, such as the empty state.
fn line(child: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .min_h(px(tokens::SIZE_ROW))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(child)
        .into_any_element()
}

pub(super) fn section(panel: &mut Panel, p: Palette, cx: &mut Context<Panel>) -> AnyElement {
    if panel.backups.is_none() && !panel.asking_backups {
        refresh(panel, cx);
    }
    let back_up = ui::secondary("back-up-now", "Back up now", cx)
        .on_click(cx.listener(|panel, _, window, cx| back_up_now(panel, window, cx)));
    let failed = matches!(panel.backups, Some(Err(())));
    let list = panel.backups.clone().and_then(Result::ok).unwrap_or_default();
    let shown = if panel.all_backups { list.len() } else { list.len().min(SHOWN) };
    let mut rows: Vec<ui::Row> = list
        .iter()
        .take(shown)
        .enumerate()
        .map(|(i, backup)| {
            let title = when(&backup.made_at).unwrap_or_else(|| backup.id.clone());
            let more = menu(i, backup, &title, cx);
            row(title, Some(what(backup).into()), more, p)
        })
        .collect();
    if list.len() > shown {
        let show_all = ui::secondary("backups-show-all", "Show all", cx).ghost().small().on_click(cx.listener(
            |panel, _, _, cx| {
                panel.all_backups = true;
                cx.notify();
            },
        ));
        rows.push(line(show_all).into());
    }
    if failed {
        rows.push(line(ui::description("Backups can't be shown right now", p)).into());
    } else if matches!(&panel.backups, Some(Ok(list)) if list.is_empty()) {
        rows.push(line(ui::description("No backups yet", p)).into());
    }
    let about = ui::description(
        "Seam keeps a copy of your settings before each update, import and restore, and one a day for a week",
        p,
    );
    let listed = !rows.is_empty();
    let body =
        div().flex().flex_col().gap(px(tokens::SPACE_8)).child(about).when(listed, |body| body.child(card(rows, p)));
    ui::section_with("Backups", None, Some(back_up.into_any_element()), body, p)
}

#[cfg(test)]
mod tests {
    use super::{Backup, Reason, by_newer, what, when};

    fn made(reason: Reason, to_version: Option<&str>, seam_version: &str) -> Backup {
        Backup {
            id: "2026-12-08_114703_manual.json".into(),
            made_at: "2026-12-08T11:47:03+01:00".into(),
            seam_version: seam_version.into(),
            reason,
            to_version: to_version.map(str::to_string),
            size: 10,
        }
    }

    #[test]
    fn a_backup_is_shown_by_its_local_time_and_why_it_was_made() {
        assert_eq!(when("2026-12-08T11:47:03+01:00").as_deref(), Some("8 Dec 2026, 11:47"));
        assert_eq!(when("2027-01-31T09:05:00-05:00").as_deref(), Some("31 Jan 2027, 09:05"));
        assert_eq!(when("yesterday"), None);
        assert_eq!(when("2026-13-08T11:47:03+01:00"), None);
        let cases = [
            (Reason::Update, Some("0.11.1"), "Before update to 0.11.1 · Seam 0.11.0"),
            (Reason::Import, None, "Before import · Seam 0.11.0"),
            (Reason::Restore, None, "Before restore · Seam 0.11.0"),
            (Reason::Schema, None, "Before settings upgrade · Seam 0.11.0"),
            (Reason::Daily, None, "Daily · Seam 0.11.0"),
            (Reason::Manual, None, "Made by you · Seam 0.11.0"),
            (Reason::Unreadable, None, "Kept when settings didn't load · Seam 0.11.0"),
            (Reason::Unknown, None, "Made by a newer Seam · Seam 0.11.0"),
        ];
        for (reason, to, shown) in cases {
            assert_eq!(what(&made(reason, to, "0.11.0")), shown);
        }
    }

    #[test]
    fn only_a_backup_from_a_newer_seam_says_so() {
        assert!(by_newer(&made(Reason::Manual, None, "99.0.0")));
        assert!(!by_newer(&made(Reason::Manual, None, env!("CARGO_PKG_VERSION"))));
        assert!(!by_newer(&made(Reason::Manual, None, "0.1.0")));
        assert!(!by_newer(&made(Reason::Manual, None, "not a version")));
    }
}
