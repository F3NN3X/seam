//! The Find the pointer card: the shortcut, the locator's triggers and look, and the click ripple.

use super::swatches;
use super::*;
use crate::pages::shortcuts::shortcut_row;
use crate::ui::Choice;
use seam::locate::{Look, Sensitivity};

/// The slot of the shortcut row, as the Shortcuts page numbers it.
const SHORTCUT_SLOT: usize = 957;
/// The width of the Selects.
const SELECT_WIDTH: f32 = 168.;
const NEEDS_SHAKE: &str = "Needs Show on shake";
const NEEDS_RIPPLE: &str = "Needs Show a ripple at clicks";

/// The name a sensitivity is kept under.
fn sensitivity_key(s: Sensitivity) -> &'static str {
    match s {
        Sensitivity::Low => "low",
        Sensitivity::Medium => "medium",
        Sensitivity::High => "high",
    }
}

/// A Select of named steps, keyed as the config keeps them, sending `{ "locate": { field: key } }`.
fn steps(
    id: &'static str,
    title: &'static str,
    options: [(&'static str, &'static str); 3],
    chosen: &str,
    field: &'static str,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let view = cx.entity();
    let options = options.map(|(key, label)| Choice::new(key, label)).to_vec();
    ui::select(id, title, options, chosen, SELECT_WIDTH, cx, move |key, window, cx| {
        let patch = json!({ "locate": { field: key } });
        view.update(cx, |panel, cx| panel.patch(patch, window, cx));
    })
}

/// A colour of the locator or the ripple, through the discs.
fn colour(
    id: &'static str,
    title: &'static str,
    field: &'static str,
    value: &str,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Stateful<Div> {
    let view = cx.entity();
    swatches::picker(id, title, Some(value), false, window, cx, move |value, window, cx| {
        if let Some(value) = value {
            let patch = json!({ "locate": { field: value } });
            view.update(cx, |panel, cx| panel.patch(patch, window, cx));
        }
    })
}

/// A switch that sends `{ "locate": { field: on } }`.
fn toggle(
    id: &'static str,
    title: &'static str,
    field: &'static str,
    on: bool,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Stateful<Div> {
    let view = cx.entity();
    switch(id, title, on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.patch(json!({ "locate": { field: on } }), window, cx));
    })
}

/// The Find the pointer card.
pub(super) fn card_of(panel: &mut Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Card {
    let set = panel.config.locate.clone();
    let view = cx.entity();
    let about = "Shows a ring or a dimmed screen where the pointer is";
    let mut rows = vec![shortcut_row(
        panel,
        "Find the pointer".into(),
        "locate".into(),
        panel.config.hotkeys.locate.as_ref(),
        (SHORTCUT_SLOT, Some(about.into())),
        cx,
    )];

    rows.push(row(
        "Show on shake",
        Some("Shake the pointer to find it".into()),
        toggle("locate-shake", "Show on shake", "shake", set.shake, window, cx),
        p,
    ));
    let sensitivity = steps(
        "locate-sensitivity",
        "Shake sensitivity",
        [("low", "Low"), ("medium", "Medium"), ("high", "High")],
        sensitivity_key(set.sensitivity_kind()),
        "sensitivity",
        cx,
    );
    let why = (!set.shake).then_some(NEEDS_SHAKE);
    rows.push(ui::dimmed(
        row("Shake sensitivity", Some("How little shaking it takes".into()), sensitivity, p),
        "locate-sensitivity-off",
        why,
    ));
    rows.push(row(
        "Show after a jump",
        Some("Shows where the pointer landed after Jump to a screen".into()),
        toggle("locate-after-jump", "Show after a jump", "after_jump", set.after_jump, window, cx),
        p,
    ));

    let looks = ui::segmented(
        "locate-look",
        "Locator look",
        &["Ring", "Dim screen"],
        usize::from(set.look_kind() == Look::Dim),
        window,
        cx,
        move |i, window, cx| {
            let patch = json!({ "locate": { "look": if i == 1 { "dim" } else { "ring" } } });
            view.update(cx, |panel, cx| panel.patch(patch, window, cx));
        },
    );
    rows.push(row("Locator look", Some("A ring, or a dimmed screen with a bright circle".into()), looks, p));
    let size = steps(
        "locate-size",
        "Locator size",
        [("small", "Small"), ("medium", "Medium"), ("large", "Large")],
        &set.size,
        "size",
        cx,
    );
    rows.push(row("Locator size", None, size, p));
    let time = steps(
        "locate-time",
        "Locator time",
        [("short", "Short"), ("medium", "Medium"), ("long", "Long")],
        &set.time,
        "time",
        cx,
    );
    rows.push(row("Locator time", Some("How long it stays".into()), time, p));
    rows.push(row(
        "Locator colour",
        None,
        colour("locate-colour", "Locator colour", "color", &set.color, window, cx),
        p,
    ));
    rows.push(row(
        "Show in recordings and streams",
        Some("Off keeps the ring, the dim and the ripple out of screen captures".into()),
        toggle(
            "locate-recorded",
            "Show in recordings and streams",
            "show_in_recordings",
            set.show_in_recordings,
            window,
            cx,
        ),
        p,
    ));

    rows.push(row(
        "Show a ripple at clicks",
        Some("A ring spreads from every left and right click".into()),
        toggle("locate-ripple", "Show a ripple at clicks", "ripple", set.ripple, window, cx),
        p,
    ));
    let why = (!set.ripple).then_some(NEEDS_RIPPLE);
    let left =
        colour("locate-ripple-left", "Left click colour", "ripple_left_color", &set.ripple_left_color, window, cx);
    let right =
        colour("locate-ripple-right", "Right click colour", "ripple_right_color", &set.ripple_right_color, window, cx);
    rows.push(ui::dimmed(row("Left click colour", None, left, p), "locate-ripple-left-off", why));
    rows.push(ui::dimmed(row("Right click colour", None, right, p), "locate-ripple-right-off", why));
    card(rows, p)
}

#[cfg(test)]
mod tests {
    use super::sensitivity_key;
    use seam::config::Config;
    use seam::locate::Sensitivity;
    use serde_json::json;

    #[test]
    fn every_key_the_card_sends_is_one_the_config_takes() {
        let config = Config::default();
        for (field, value) in [
            ("shake", json!(true)),
            ("sensitivity", json!("high")),
            ("after_jump", json!(true)),
            ("look", json!("dim")),
            ("size", json!("large")),
            ("time", json!("long")),
            ("color", json!("#000000")),
            ("show_in_recordings", json!(true)),
            ("ripple", json!(true)),
            ("ripple_left_color", json!("#808080")),
            ("ripple_right_color", json!("accent")),
        ] {
            let patched = config.patched(&json!({ "locate": { field: &value } })).unwrap();
            assert_eq!(serde_json::to_value(&patched.locate).unwrap()[field], value, "{field}");
        }
    }

    #[test]
    fn a_sensitivity_is_kept_under_the_name_the_config_reads_it_by() {
        for s in [Sensitivity::Low, Sensitivity::Medium, Sensitivity::High] {
            assert_eq!(Sensitivity::parse(sensitivity_key(s)), s);
        }
    }
}
