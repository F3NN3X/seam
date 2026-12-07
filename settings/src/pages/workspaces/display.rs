//! "Display settings" under a workspace: whether a switch sets the screens, what it keeps of them,
//! and Update from screens. The tray saves what the screens have and puts it back; this only
//! turns it on and off and picks what it keeps.

use super::{default_id, edit};
use crate::panel::{Panel, error_text, refusal};
use crate::theme::Palette;
use crate::theme::tokens::{self, text_style};
use crate::ui::{self, card, row, section, switch};
use gpui_kit::component::WindowExt;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use seam::display::ScreenView;
use seam::workspace::Workspace;
use seam::workspace::display::{ALL_KEEPS, DisplaySettings, Item, Keep, Report};
use serde_json::{Value, json};

/// The checklist's words for each kind of setting.
fn label(keep: Keep) -> &'static str {
    match keep {
        Keep::Active => "Screens on and off",
        Keep::Primary => "Main screen",
        Keep::Mode => "Resolution and refresh rate",
        Keep::Rotation => "Orientation",
        Keep::Scale => "Scale",
        Keep::Hdr => "HDR",
        Keep::ColorProfile => "Color profile",
        Keep::Brightness => "Brightness",
        Keep::Controls => "Monitor controls",
    }
}

/// "Display settings": the switch, and with it on, the checklist, what was saved and when, and
/// for the desk's default workspace whether it sets the screens when they connect.
pub(super) fn display_section(
    panel: &mut Panel,
    ws: &Workspace,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let view = cx.entity();
    let id = ws.id.clone();
    let settings = ws.display.clone().unwrap_or_default();
    let nothing_saved = settings.screens.is_empty();
    let on = switch("display-on", "Set screens when switching", settings.on, window, cx, {
        let (view, id) = (view.clone(), id.clone());
        move |on, window, cx| {
            let id = id.clone();
            view.update(cx, |panel, cx| {
                edit(panel, &id, window, cx, |ws| {
                    ws.display = Some(DisplaySettings { on, ..ws.display.take().unwrap_or_default() })
                });
                // On with nothing saved: it takes what the screens have now.
                if on && nothing_saved {
                    update_from_screens(panel, &id, window, cx);
                }
            });
        }
    });
    let mut rows: Vec<ui::Row> =
        vec![row("Set screens when switching", Some("Off leaves screens as they are".into()), on, p)];
    if settings.on {
        rows.push(checklist(&settings, &id, p, cx).into());
        let update = ui::secondary("display-update", "Update from screens", cx).on_click({
            let id = id.clone();
            cx.listener(move |panel, _, window, cx| update_from_screens(panel, &id, window, cx))
        });
        let numbers = saved_numbers(&settings, &panel.display);
        let kept = kept_at(settings.saved_at).map(Into::into);
        rows.push(row(saved_for(&numbers, nothing_saved), kept, update, p));
        if default_id(panel).as_deref() == Some(ws.id.as_str()) {
            let connect =
                switch("display-on-connect", "Also when these screens connect", settings.on_connect, window, cx, {
                    let id = id.clone();
                    move |on, window, cx| {
                        let id = id.clone();
                        view.update(cx, |panel, cx| {
                            edit(panel, &id, window, cx, |ws| {
                                ws.display =
                                    Some(DisplaySettings { on_connect: on, ..ws.display.take().unwrap_or_default() })
                            })
                        });
                    }
                });
            let about = "Sets these screens when this desk's screens are plugged in";
            rows.push(row("Also when these screens connect", Some(about.into()), connect, p));
        }
    }
    let shown = settings.on;
    let said = summary(&settings, &panel.display);
    let body = card(rows, p).within(false, move |group| {
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::SPACE_8))
            .child(group)
            .when(shown, |d| d.child(text_style(div(), tokens::LABEL).text_color(p.text_muted).child(said)))
    });
    section("Display settings", body, p)
}

/// "What this workspace keeps": the checklist, in two columns, row by row.
fn checklist(settings: &DisplaySettings, id: &str, p: Palette, cx: &mut Context<Panel>) -> AnyElement {
    let view = cx.entity();
    let mut lines = div().flex().flex_col().gap(px(10.));
    for (pair, keeps) in ALL_KEEPS.chunks(2).enumerate() {
        let mut line = div().flex().gap(px(tokens::SPACE_24));
        for (i, &keep) in keeps.iter().enumerate() {
            let (view, id) = (view.clone(), id.to_string());
            let check = Checkbox::new(("display-keep", pair * 2 + i))
                .label(label(keep))
                .checked(settings.keeps(keep))
                .on_click(move |on, window, cx| {
                    let (on, id) = (*on, id.clone());
                    view.update(cx, |panel, cx| {
                        edit(panel, &id, window, cx, |ws| {
                            let mut display = ws.display.take().unwrap_or_default();
                            display.keeps = ticked(&display.keeps, keep, on);
                            ws.display = Some(display);
                        })
                    });
                });
            line = line.child(div().flex_1().min_w_0().child(check));
        }
        if keeps.len() == 1 {
            line = line.child(div().flex_1());
        }
        lines = lines.child(line);
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_12))
        .child(ui::description("What this workspace keeps", p))
        .child(lines)
        .into_any_element()
}

/// The checklist with `keep` ticked or not, in the checklist's order.
fn ticked(keeps: &[Keep], keep: Keep, on: bool) -> Vec<Keep> {
    ALL_KEEPS.into_iter().filter(|k| if *k == keep { on } else { keeps.contains(k) }).collect()
}

/// Read what the workspace keeps off the screens and save it, through the tray.
fn update_from_screens(panel: &mut Panel, id: &str, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("workspace.capture_display", json!({ "id": id }), window, cx, |panel, result, window, cx| {
        match result {
            Ok(value) => {
                let failed: Vec<Item> = serde_json::from_value(value["failed"].clone()).unwrap_or_default();
                if let Some(why) = first_problem(&failed) {
                    window.push_notification(refusal("Some display settings weren't read", &why), cx);
                }
            }
            Err(e) => window.push_notification(refusal("Display settings not saved", &error_text(&e)), cx),
        }
        panel.reload_config(window, cx);
    });
}

/// A switch's answer: say what it couldn't set on the screens that are here.
pub(super) fn switched(value: &Value, window: &mut Window, cx: &mut Context<Panel>) {
    let Ok(report) = serde_json::from_value::<Report>(value["display"].clone()) else { return };
    let here: Vec<Item> = report.skipped.into_iter().filter(|i| i.screen.is_some()).collect();
    if let Some(why) = first_problem(&here) {
        window.push_notification(refusal("Some display settings weren't set", &why), cx);
    }
}

/// The first problem in words, and how many more there are.
fn first_problem(items: &[Item]) -> Option<String> {
    let first = items.first()?;
    let what = capitalized(&first.what);
    let on = first.screen.map(|n| format!(" of screen {n}")).unwrap_or_default();
    let why = first.why.as_deref().unwrap_or("Windows didn't say why");
    let more = match items.len() - 1 {
        0 => String::new(),
        1 => ", and 1 more".to_string(),
        n => format!(", and {n} more"),
    };
    Some(format!("{what}{on}: {why}{more}"))
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The numbers the screens saved have now, in order. A saved screen that isn't connected has none.
fn saved_numbers(settings: &DisplaySettings, now: &[ScreenView]) -> Vec<u32> {
    let mut numbers: Vec<u32> =
        now.iter().filter(|s| settings.screens.contains_key(&s.key)).map(|s| s.number).collect();
    numbers.sort_unstable();
    numbers
}

/// "Saved for screens 1, 2 and 3".
fn saved_for(numbers: &[u32], nothing_saved: bool) -> String {
    let listed: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match listed.as_slice() {
        [] if nothing_saved => "Nothing saved yet".into(),
        [] => "Saved for screens that aren't connected".into(),
        [one] => format!("Saved for screen {one}"),
        [rest @ .., last] => format!("Saved for screens {} and {last}", rest.join(", ")),
    }
}

/// "Kept 7 Dec at 21:14", in local time, the date as the desks have theirs.
fn kept_at(unix: u64) -> Option<String> {
    if unix == 0 {
        return None;
    }
    let date = seam::winutil::local_date(unix).map(seam::locale::month_day_local)?;
    let (hour, minute) = seam::winutil::local_clock(unix)?;
    Some(format!("Kept {date} at {hour:02}:{minute:02}"))
}

/// What the workspace sets, in a sentence, from what was saved for the screens that are here:
/// the screens it turns off first, then each one's refresh rate, HDR and brightness.
fn summary(settings: &DisplaySettings, now: &[ScreenView]) -> String {
    const MISSING: &str = "Missing screens are skipped";
    let kept = |k| settings.keeps(k);
    let mut saved: Vec<_> = now.iter().filter_map(|s| Some((s.number, settings.screens.get(&s.key)?))).collect();
    let off = |s: &seam::workspace::display::SavedScreen| kept(Keep::Active) && s.active == Some(false);
    saved.sort_by_key(|(n, s)| (!off(s), *n));
    let mut parts: Vec<String> = Vec::new();
    for (n, s) in saved {
        let name = if parts.is_empty() { format!("Screen {n}") } else { n.to_string() };
        if off(s) {
            parts.push(format!("{name} off"));
            continue;
        }
        let mut main = Vec::new();
        if let Some(hz) = s.refresh.filter(|_| kept(Keep::Mode)) {
            main.push(format!("at {hz} Hz"));
        }
        if let Some(hdr) = s.hdr.filter(|_| kept(Keep::Hdr)) {
            main.push(format!("with HDR {}", if hdr { "on" } else { "off" }));
        }
        let mut more = Vec::new();
        if let Some(pct) = s.scale.filter(|_| kept(Keep::Scale)) {
            more.push(format!("scale {pct}%"));
        }
        if let Some(level) = s.brightness.filter(|_| kept(Keep::Brightness)) {
            more.push(format!("brightness {level}%"));
        }
        let text = match (main.is_empty(), more.is_empty()) {
            (true, true) => continue,
            (true, false) => format!("{name} with {}", more.join(", ")),
            (false, true) => format!("{name} {}", main.join(" ")),
            (false, false) => format!("{name} {}, {}", main.join(" "), more.join(", ")),
        };
        parts.push(text);
    }
    if parts.is_empty() { MISSING.into() } else { format!("{}. {MISSING}", parts.join(", ")) }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it would bring in gpui's own `test` attribute.
    use super::{DisplaySettings, Item, Keep, ScreenView, first_problem, saved_for, saved_numbers, summary, ticked};
    use seam::workspace::display::SavedScreen;
    use std::collections::BTreeMap;

    fn screen(number: u32, key: &str) -> ScreenView {
        ScreenView {
            id: format!("id{number}"),
            key: key.into(),
            number,
            name: String::new(),
            primary: false,
            active: true,
            mode: None,
            resolutions: Vec::new(),
            recommended: None,
            rotation: 0,
            scale: None,
            hdr: None,
        }
    }

    fn settings(screens: &[(&str, SavedScreen)]) -> DisplaySettings {
        let screens: BTreeMap<String, SavedScreen> =
            screens.iter().map(|(k, s)| ((*k).to_string(), s.clone())).collect();
        DisplaySettings { on: true, screens, ..DisplaySettings::default() }
    }

    #[test]
    fn the_summary_says_what_is_set_on_the_screens_here() {
        let one = SavedScreen { refresh: Some(240), hdr: Some(true), brightness: Some(100), ..SavedScreen::default() };
        let three = SavedScreen { active: Some(false), ..SavedScreen::default() };
        let gone = SavedScreen { active: Some(false), ..SavedScreen::default() };
        let s = settings(&[("A", one), ("C", three), ("GONE", gone)]);
        let now = [screen(1, "A"), screen(2, "B"), screen(3, "C")];
        assert_eq!(
            summary(&s, &now),
            "Screen 3 off, 1 at 240 Hz with HDR on, brightness 100%. Missing screens are skipped"
        );
        // What isn't ticked isn't said.
        let unticked = DisplaySettings { keeps: vec![Keep::Brightness], ..s };
        assert_eq!(summary(&unticked, &now), "Screen 1 with brightness 100%. Missing screens are skipped");
        assert_eq!(summary(&settings(&[]), &now), "Missing screens are skipped");
    }

    #[test]
    fn saved_screens_are_counted_by_their_numbers_now() {
        let s =
            settings(&[("A", SavedScreen::default()), ("C", SavedScreen::default()), ("GONE", SavedScreen::default())]);
        let now = [screen(2, "A"), screen(1, "B"), screen(3, "C")];
        assert_eq!(saved_numbers(&s, &now), vec![2, 3]);
        assert_eq!(saved_for(&[1, 2, 3], false), "Saved for screens 1, 2 and 3");
        assert_eq!(saved_for(&[2, 3], false), "Saved for screens 2 and 3");
        assert_eq!(saved_for(&[1], false), "Saved for screen 1");
        assert_eq!(saved_for(&[], false), "Saved for screens that aren't connected");
        assert_eq!(saved_for(&[], true), "Nothing saved yet");
    }

    #[test]
    fn ticking_keeps_the_checklist_in_its_order() {
        assert_eq!(ticked(&[Keep::Hdr], Keep::Active, true), vec![Keep::Active, Keep::Hdr]);
        assert_eq!(ticked(&[Keep::Active, Keep::Hdr], Keep::Active, false), vec![Keep::Hdr]);
    }

    #[test]
    fn a_problem_names_its_screen_and_how_many_more_there_are() {
        let item =
            |n| Item { screen: Some(n), key: "A".into(), what: "brightness".into(), why: Some("No answer".into()) };
        assert_eq!(first_problem(&[item(2)]).unwrap(), "Brightness of screen 2: No answer");
        assert_eq!(
            first_problem(&[item(2), item(3), item(1)]).unwrap(),
            "Brightness of screen 2: No answer, and 2 more"
        );
        assert_eq!(first_problem(&[]), None);
    }
}
