//! A desk that uses another desk's workspaces: starting it, stopping it, and what each desk says of it.

use super::*;

/// What a desk is called, for one the user may not have named.
fn name_of(panel: &Panel, sig: &str) -> String {
    let name = panel.config.desks.get(sig).map(|d| d.name.clone()).unwrap_or_default();
    if name.is_empty() { "Unnamed desk".into() } else { name }
}

/// The ids of its workspaces the tray answers a follow with.
pub(super) fn ids_in(answer: &Value) -> Vec<String> {
    answer["ids"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(String::from)).collect()
}

/// Use another desk's workspaces on this one from now on. Undo leaves this desk with none, and the
/// other as it was.
pub(super) fn start(panel: &mut Panel, from: String, name: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("workspace.follow_desk", json!({ "from": from }), window, cx, move |panel, result, window, cx| {
        let ids = match &result {
            Ok(answer) => ids_in(answer),
            Err(e) => {
                window.push_notification(refusal("Workspaces not changed", &error_text(e)), cx);
                return;
            }
        };
        panel.workspace = ids.first().cloned();
        panel.focus_workspace = panel.workspace.clone();
        panel.reload_config(window, cx);
        let sig = desk_sig(panel);
        let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            if still_on(panel, &sig, window, cx) {
                undo_start(panel, &ids, window, cx);
            }
        };
        let message = "Each desk keeps its own window places".to_string();
        panel.offer_undo_titled(Some(format!("Using the workspaces of {name}")), message, undo, window, cx);
    });
}

/// Whether the desk an Undo is for is still the connected one. The tray acts on the one that is, so
/// on another desk nothing is undone, and the user hears why.
fn still_on(panel: &Panel, sig: &str, window: &mut Window, cx: &mut Context<Panel>) -> bool {
    let same = desk_sig(panel) == sig;
    if !same {
        window.push_notification(refusal("Nothing undone", "Other screens are connected now"), cx);
    }
    same
}

/// Following ends first, so taking the workspaces off this desk doesn't take them off the other.
fn undo_start(panel: &mut Panel, ids: &[String], window: &mut Window, cx: &mut Context<Panel>) {
    let (ids, sig) = (ids.to_vec(), desk_sig(panel));
    panel.call("workspace.follow_desk", json!({ "from": null }), window, cx, move |panel, result, window, cx| {
        if let Err(e) = result {
            window.push_notification(refusal("Workspaces not changed", &error_text(&e)), cx);
            return;
        }
        // Another desk since: its workspaces aren't the ones to take away.
        if desk_sig(panel) != sig {
            return panel.reload_config(window, cx);
        }
        let rest = saved(panel).into_iter().filter(|v| workspace::parse(v).is_none_or(|w| !ids.contains(&w.id)));
        panel.workspace = None;
        save(panel, rest.collect(), window, cx);
    });
}

fn stop(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    let sig = desk_sig(panel);
    let from = panel.config.desks.get(&sig).and_then(|d| d.workspaces_from.clone());
    panel.call("workspace.follow_desk", json!({ "from": null }), window, cx, move |panel, result, window, cx| {
        panel.reload_config(window, cx);
        if let Err(e) = result {
            window.push_notification(refusal("Workspaces not changed", &error_text(&e)), cx);
            return;
        }
        let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            if !still_on(panel, &sig, window, cx) {
                return;
            }
            panel.call("workspace.follow_desk", json!({ "from": from }), window, cx, |panel, result, window, cx| {
                if let Err(e) = result {
                    window.push_notification(refusal("Workspaces not changed", &error_text(&e)), cx);
                }
                panel.reload_config(window, cx);
            });
        };
        panel.offer_undo("This desk now has its own workspaces".into(), undo, window, cx);
    });
}

/// The note on a desk that uses another desk's workspaces, or the line on one whose workspaces
/// other desks use.
pub(super) fn banner(panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let sig = desk_sig(panel);
    if let Some(from) = panel.config.desks.get(&sig).and_then(|d| d.workspaces_from.as_deref()) {
        let button = ui::secondary("stop-following", "Stop following", cx)
            .on_click(cx.listener(|panel, _, window, cx| stop(panel, window, cx)));
        return Some(ui::note(following_words(&name_of(panel, from)), Some(button), p).into_any_element());
    }
    let names: Vec<String> =
        workspace::followers(&panel.config, &sig).iter().map(|follower| name_of(panel, follower)).collect();
    let line = used_by_words(&names)?;
    Some(text_style(div(), tokens::CAPTION).text_color(p.text_secondary).child(line).into_any_element())
}

fn following_words(name: &str) -> String {
    format!(
        "This desk uses the workspaces of {name}. Changes to apps and settings are made there too. Window places are this desk's own"
    )
}

fn used_by_words(names: &[String]) -> Option<String> {
    match names {
        [] => None,
        [only] => Some(format!("Also used by {only}")),
        many => Some(format!("Also used by {} other desks", many.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::{ids_in, used_by_words};
    use serde_json::json;

    #[test]
    fn the_source_says_which_desks_use_its_workspaces() {
        assert_eq!(used_by_words(&[]), None);
        assert_eq!(used_by_words(&["Office".into()]).as_deref(), Some("Also used by Office"));
        assert_eq!(used_by_words(&["Office".into(), "TV".into()]).as_deref(), Some("Also used by 2 other desks"));
    }

    #[test]
    fn the_ids_are_read_from_the_answer() {
        assert_eq!(ids_in(&json!({ "ids": ["a", "b"] })), ["a", "b"]);
        assert!(ids_in(&json!({ "ok": true })).is_empty());
    }
}
