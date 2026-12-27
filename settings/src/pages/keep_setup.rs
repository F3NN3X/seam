//! The note on a desk with no setup of its own that is a known one with a screen replaced, removed
//! or added: use that desk's setup here, or start fresh. The tray says which desk it is.

use crate::pages::workspaces::{desk_sig, ids_in};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::Palette;
use crate::theme::tokens;
use crate::ui;
use gpui_kit::component::WindowExt;
use gpui_kit::*;
use seam::config::DeskScreen;
use seam::workspace::kin::{Change, Kin};
use serde_json::json;

const DONE: &str = "Your setup is on this desk now";

/// The note at the top of Overview, Displays, Zones and Workspaces, while the tray offers a setup.
pub fn note(panel: &Panel, p: Palette, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let kin = panel.state.as_ref()?.kin.clone()?;
    let screens = |sig: &str| panel.config.desks.get(sig).map(|d| d.screens.as_slice()).unwrap_or_default();
    let text = words(&kin, screens(&kin.sig), screens(&desk_sig(panel)));
    let from = kin.sig;
    let keep = ui::secondary("use-my-setup", "Use my setup here", cx)
        .on_click(cx.listener(move |panel, _, window, cx| keep(panel, from.clone(), window, cx)));
    let fresh = ui::secondary("start-fresh", "Start fresh", cx).on_click(
        cx.listener(|panel, _, window, cx| panel.command("desk.keep_setup", json!({ "from": null }), window, cx)),
    );
    let buttons =
        div().flex().flex_wrap().justify_end().gap(px(tokens::SPACE_8)).child(keep).child(fresh).into_any_element();
    Some(ui::note_with(text, Some(buttons), p).into_any_element())
}

/// Use the known desk's setup on this one. Undo names the desk the tray says it put the setup on, so
/// that is the one put back, whichever desk is connected by then.
fn keep(panel: &mut Panel, from: String, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("desk.keep_setup", json!({ "from": from }), window, cx, move |panel, result, window, cx| {
        let answer = match result {
            Ok(answer) => answer,
            Err(e) => {
                window.push_notification(refusal("Setup not used", &error_text(&e)), cx);
                return;
            }
        };
        let desk = answer["desk"].as_str().unwrap_or_default().to_string();
        panel.workspace = ids_in(&answer).first().cloned();
        panel.reload_config(window, cx);
        let undo = move |panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>| {
            panel.call("desk.keep_setup", json!({ "undo": desk }), window, cx, |panel, result, window, cx| {
                if let Err(e) = result {
                    window.push_notification(refusal("Nothing undone", &error_text(&e)), cx);
                }
                panel.reload_config(window, cx);
            });
        };
        if answer["line_up"] == true {
            panel.offer_undo_titled(Some(DONE.into()), "Line up the new screen next".into(), undo, window, cx);
        } else {
            panel.offer_undo(DONE.into(), undo, window, cx);
        }
    });
}

/// The names of the screens of `of` that aren't in `other`.
fn only_in<'a>(of: &'a [DeskScreen], other: &[DeskScreen]) -> Vec<&'a str> {
    let missing = of.iter().filter(|s| !other.iter().any(|o| o.id == s.id));
    missing.map(|s| if s.name.is_empty() { "A screen" } else { s.name.as_str() }).collect()
}

/// What changed, and where the setup is.
fn words(kin: &Kin, known: &[DeskScreen], here: &[DeskScreen]) -> String {
    let (gone, new) = (only_in(known, here), only_in(here, known));
    let what = match (kin.change, gone.as_slice(), new.as_slice()) {
        (Change::Replaced, [gone], [new]) => format!("{gone} was replaced by {new}"),
        (Change::Replaced, ..) => "A screen was replaced".into(),
        (Change::Removed, [gone], _) => format!("{gone} isn't connected"),
        (Change::Removed, many, _) => format!("{} screens aren't connected", many.len()),
        (Change::Added, _, [new]) => format!("{new} is new here"),
        (Change::Added, _, many) => format!("{} screens are new here", many.len()),
    };
    format!("{what}. Your setup is saved with {}", kin.name)
}

#[cfg(test)]
mod tests {
    use super::words;
    use seam::config::DeskScreen;
    use seam::workspace::kin::{Change, Kin};

    fn screens(names: &[&str]) -> Vec<DeskScreen> {
        names
            .iter()
            .map(|n| DeskScreen { id: format!("id-{n}"), name: n.to_string(), ..DeskScreen::default() })
            .collect()
    }

    fn said(change: Change, known: &[&str], here: &[&str]) -> String {
        words(&Kin { sig: "old".into(), name: "Default".into(), change }, &screens(known), &screens(here))
    }

    #[test]
    fn the_note_names_the_screens_that_changed_and_the_desk_with_the_setup() {
        assert_eq!(
            said(Change::Replaced, &["DELL", "IPS panel"], &["DELL", "RTK FHD HDR"]),
            "IPS panel was replaced by RTK FHD HDR. Your setup is saved with Default"
        );
        assert_eq!(
            said(Change::Removed, &["DELL", "IPS panel"], &["DELL"]),
            "IPS panel isn't connected. Your setup is saved with Default"
        );
        assert_eq!(
            said(Change::Removed, &["DELL", "IPS panel", "TV"], &["DELL"]),
            "2 screens aren't connected. Your setup is saved with Default"
        );
        assert_eq!(
            said(Change::Added, &["DELL"], &["DELL", "xbox"]),
            "xbox is new here. Your setup is saved with Default"
        );
        assert_eq!(
            said(Change::Added, &["DELL"], &["DELL", "xbox", "TV"]),
            "2 screens are new here. Your setup is saved with Default"
        );
    }

    #[test]
    fn a_screen_with_no_name_is_a_screen() {
        assert_eq!(
            said(Change::Replaced, &["DELL", ""], &["DELL", "TV"]),
            "A screen was replaced by TV. Your setup is saved with Default"
        );
    }
}
