//! The Jump card: the shortcut, the preview's size and layout, and the look behind "More preview options".

use super::swatches;
use super::*;
use crate::pages::shortcuts::shortcut_row;
use crate::ui::Choice;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use seam::config::{JumpSettings, JumpStyle};
use seam::desk::Mon;
use seam::jump::{Layout, MAX_STYLE_PX, MIN_PREVIEW, Style};

/// The rows "More preview options" opens, and its key.
const MORE: &str = "More preview options";
const HIDDEN: [&str; 11] = [
    "Copy to Custom",
    "Background",
    "Border",
    "Border colour",
    "Border depth",
    "Padding",
    "Bezel",
    "Bezel colour",
    "Bezel depth",
    "Screen margin",
    "Screen colour",
];
const NEEDS_CUSTOM: &str = "Needs Custom style";
const LINE_UP_FIRST: &str = "Line up your screens to use this. Until then it shows Windows' arrangement";
/// The slot of the shortcut row, as the Shortcuts page numbers it.
const SHORTCUT_SLOT: usize = 956;
/// The largest the preview can be set to, in pixels.
const MAX_PREVIEW: (u32, u32) = (3200, 2400);
/// The width of the preview style Select.
const SELECT_WIDTH: f32 = 168.;

/// A number setting of Jump, one slider each, in the order of `Panel::jump_sliders`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Width,
    Height,
    Border,
    BorderDepth,
    Padding,
    Bezel,
    BezelDepth,
    Margin,
}

impl Field {
    pub const ALL: [Field; 8] = [
        Field::Width,
        Field::Height,
        Field::Border,
        Field::BorderDepth,
        Field::Padding,
        Field::Bezel,
        Field::BezelDepth,
        Field::Margin,
    ];

    /// The least and the most it takes, and the step between.
    fn range(self) -> (u32, u32, u32) {
        match self {
            Field::Width => (MIN_PREVIEW.0, MAX_PREVIEW.0, 10),
            Field::Height => (MIN_PREVIEW.1, MAX_PREVIEW.1, 10),
            _ => (0, MAX_STYLE_PX, 1),
        }
    }

    /// Its key in the config, inside `jump` (or inside `jump.custom` for a look's field).
    fn key(self) -> &'static str {
        match self {
            Field::Width => "preview_width_px",
            Field::Height => "preview_height_px",
            Field::Border => "border_px",
            Field::BorderDepth => "border_depth",
            Field::Padding => "padding_px",
            Field::Bezel => "bezel_px",
            Field::BezelDepth => "bezel_depth",
            Field::Margin => "margin_px",
        }
    }

    /// Whether it is a field of the Custom look.
    fn is_look(self) -> bool {
        !matches!(self, Field::Width | Field::Height)
    }

    /// Its value in `jump`, kept inside what the slider takes.
    pub fn get(self, jump: &JumpSettings) -> u32 {
        let value = match self {
            Field::Width => jump.preview_width_px,
            Field::Height => jump.preview_height_px,
            Field::Border => jump.custom.border_px,
            Field::BorderDepth => jump.custom.border_depth,
            Field::Padding => jump.custom.padding_px,
            Field::Bezel => jump.custom.bezel_px,
            Field::BezelDepth => jump.custom.bezel_depth,
            Field::Margin => jump.custom.margin_px,
        };
        let (least, most, _) = self.range();
        value.clamp(least, most)
    }

    fn set(self, jump: &mut JumpSettings, value: u32) {
        match self {
            Field::Width => jump.preview_width_px = value,
            Field::Height => jump.preview_height_px = value,
            Field::Border => jump.custom.border_px = value,
            Field::BorderDepth => jump.custom.border_depth = value,
            Field::Padding => jump.custom.padding_px = value,
            Field::Bezel => jump.custom.bezel_px = value,
            Field::BezelDepth => jump.custom.bezel_depth = value,
            Field::Margin => jump.custom.margin_px = value,
        }
    }

    /// The patch that sets it.
    fn patch(self, value: u32) -> Value {
        if self.is_look() {
            json!({ "jump": { "custom": { self.key(): value } } })
        } else {
            json!({ "jump": { self.key(): value } })
        }
    }
}

/// The sliders, with the value each starts at.
pub fn sliders(cx: &mut Context<Panel>) -> [Entity<SliderState>; 8] {
    let start = JumpSettings::default();
    Field::ALL.map(|field| {
        let (least, most, step) = field.range();
        cx.new(|_| {
            SliderState::new()
                .min(least as f32)
                .max(most as f32)
                .step(step as f32)
                .default_value(field.get(&start) as f32)
        })
    })
}

/// The sliders show the value as they move and send it when let go.
pub fn subscriptions(
    sliders: &[Entity<SliderState>; 8],
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Subscription> {
    let one = |field: Field, slider: &Entity<SliderState>, window: &mut Window, cx: &mut Context<Panel>| {
        cx.subscribe_in(slider, window, move |this, _, event: &SliderEvent, window, cx| match event {
            SliderEvent::Change(value) => {
                field.set(&mut this.config_mut().jump, value.end() as u32);
                cx.notify();
            }
            SliderEvent::Release(value) => this.patch(field.patch(value.end() as u32), window, cx),
        })
    };
    Field::ALL.iter().zip(sliders).map(|(field, slider)| one(*field, slider, window, cx)).collect()
}

/// The patch for "Copy to Custom": the look in use becomes Custom's, and Custom is in use.
pub fn copy_to_custom(style: &str) -> Value {
    json!({ "jump": { "style": "custom", "custom": JumpStyle::preset(style) } })
}

/// The name a style is kept under.
fn style_key(style: Style) -> &'static str {
    match style {
        Style::Compact => "compact",
        Style::Bezelled => "bezelled",
        Style::Custom => "custom",
    }
}

/// A colour list of the look with the colour at `at` set: `Some` is a colour, `None` for the
/// second one is one colour only, and for the first it is left as it is.
fn colours_with(list: &[String], at: usize, value: Option<&str>) -> Vec<String> {
    let first = list.first().cloned();
    let second = list.get(1).cloned();
    match (at, value) {
        (0, Some(v)) => [Some(v.to_string()), second].into_iter().flatten().collect(),
        (0, None) => list.to_vec(),
        (_, Some(v)) => [first, Some(v.to_string())].into_iter().flatten().collect(),
        (_, None) => first.into_iter().collect(),
    }
}

/// Whether every screen Jump shows stands on the desk, so "As on your desk" can be used. It is
/// the screens that have a position in mm, as Jump keeps only the first of mirrored screens.
pub fn desk_lined_up(mons: &[Mon], desk: Option<&Desk>) -> bool {
    let placed = |mon: &Mon| {
        let mm = desk.and_then(|d| d.screens.iter().find(|s| s.id == mon.id)).and_then(|s| s.mm);
        mm.is_some_and(|m| m[2] > 0. && m[3] > 0.)
    };
    let mut seen: Vec<&Mon> = Vec::new();
    for mon in mons {
        if !seen.iter().any(|m| m.rect == mon.rect) {
            seen.push(mon);
        }
    }
    !seen.is_empty() && seen.into_iter().all(placed)
}

/// The "Show screens" line: what it does, or what it needs when the desk isn't lined up.
fn show_screens_about(layout: Layout, lined_up: bool) -> &'static str {
    if layout == Layout::Desk && !lined_up {
        LINE_UP_FIRST
    } else {
        "As Windows arranges them, or where they stand on your desk"
    }
}

/// A px or plain number a slider shows.
fn shown(value: u32, unit: bool) -> String {
    if unit { format!("{value} px") } else { value.to_string() }
}

/// The Jump card.
pub(super) fn card_of(panel: &mut Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Card {
    let open = panel.disclosure_open(MORE, &HIDDEN);
    let view = cx.entity();
    let jump = panel.config.jump.clone();
    // The sliders follow the settings when something else changed them.
    for (field, state) in Field::ALL.iter().zip(&panel.jump_sliders) {
        let value = field.get(&jump) as f32;
        if state.read(cx).value().end() != value {
            state.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }
    let slider = |field: Field, title: &'static str, unit: bool, enabled: bool| {
        let state = &panel.jump_sliders[Field::ALL.iter().position(|f| *f == field).unwrap_or(0)];
        ui::slider_with_value(state, shown(field.get(&jump), unit), enabled, title, p)
    };

    let about = "Shows every screen. Click one or press its number to put the pointer there";
    let mut rows = vec![
        shortcut_row(
            panel,
            "Jump to a screen".into(),
            "jump".into(),
            panel.config.hotkeys.jump.as_ref(),
            (SHORTCUT_SLOT, Some(about.into())),
            cx,
        ),
        row(
            "Preview width",
            Some("Largest width of the preview".into()),
            slider(Field::Width, "Preview width", true, true),
            p,
        ),
        row(
            "Preview height",
            Some("Largest height of the preview".into()),
            slider(Field::Height, "Preview height", true, true),
            p,
        ),
    ];

    let lined_up = desk_lined_up(&panel.mons, panel.state.as_ref().and_then(|s| panel.config.desks.get(&s.desk.sig)));
    let layout = switch_layout(&jump, window, cx, {
        let view = view.clone();
        move |name, window, cx| {
            view.update(cx, |panel, cx| panel.patch(json!({ "jump": { "layout": name } }), window, cx))
        }
    });
    rows.push(row("Show screens", Some(show_screens_about(jump.layout_kind(), lined_up).into()), layout, p));

    let styles = [("compact", "Compact"), ("bezelled", "Bezelled"), ("custom", "Custom")]
        .map(|(key, label)| Choice::new(key, label))
        .to_vec();
    let style = ui::select("jump-style", "Preview style", styles, style_key(jump.style_kind()), SELECT_WIDTH, cx, {
        let view = view.clone();
        move |key, window, cx| {
            let patch = json!({ "jump": { "style": key } });
            view.update(cx, |panel, cx| panel.patch(patch, window, cx));
        }
    });
    rows.push(row("Preview style", None, style, p));

    let free = switch("jump-free-game-pointer", "Free a game's pointer", jump.free_game_pointer, window, cx, {
        let view = view.clone();
        move |on, window, cx| {
            view.update(cx, |panel, cx| panel.patch(json!({ "jump": { "free_game_pointer": on } }), window, cx));
        }
    });
    rows.push(row(
        "Free a game's pointer",
        Some("Switch to the window under the pointer, so a game can't hold it on its screen".into()),
        free,
        p,
    ));

    rows.push(ui::disclosure_row(
        "more-preview-options",
        MORE,
        "Colours, borders and bezels for Custom",
        open,
        window,
        cx,
        move |_, cx| {
            view.update(cx, |panel, cx| {
                panel.toggle_disclosure(MORE);
                cx.notify();
            })
        },
    ));
    if open {
        rows.extend(custom_rows(panel, &jump, p, window, cx));
    }
    card(rows, p)
}

/// "Show screens": Windows' arrangement or the desk.
fn switch_layout(
    jump: &JumpSettings,
    window: &mut Window,
    cx: &mut App,
    change: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let names = ["windows", "desk"];
    let selected = usize::from(jump.layout_kind() == Layout::Desk);
    ui::segmented(
        "jump-layout",
        "Show screens",
        &["As Windows arranges them", "As on your desk"],
        selected,
        window,
        cx,
        move |i, window, cx| change(names[i.min(1)], window, cx),
    )
}

/// The rows "More preview options" opens: Copy to Custom, then the Custom look's own, which are
/// dimmed while another style is in use.
fn custom_rows(
    panel: &Panel,
    jump: &JumpSettings,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Row> {
    let view = cx.entity();
    let style = jump.style_kind();
    let custom = style == Style::Custom;
    let why = (!custom).then_some(NEEDS_CUSTOM);
    let look = &jump.custom;
    let slider = |field: Field, title: &'static str, unit: bool| {
        let state = &panel.jump_sliders[Field::ALL.iter().position(|f| *f == field).unwrap_or(0)];
        ui::slider_with_value(state, shown(field.get(jump), unit), custom, title, p)
    };
    let copy = ui::secondary("jump-copy-to-custom", "Copy to Custom", cx)
        .disabled(custom)
        .when(custom, |b| b.tooltip("Already using Custom"))
        .on_click({
            let view = view.clone();
            move |_, window, cx| {
                let patch = copy_to_custom(style_key(style));
                view.update(cx, |panel, cx| panel.patch(patch, window, cx));
            }
        });

    // One colour of the look, through the discs: `field` is the key inside `custom`.
    let colour =
        |id: &'static str, title: &'static str, field: &'static str, value: &str, window: &mut Window, cx: &mut App| {
            let view = view.clone();
            swatches::picker(id, title, Some(value), false, window, cx, move |value, window, cx| {
                if let (true, Some(value)) = (custom, value) {
                    let patch = json!({ "jump": { "custom": { field: value } } });
                    view.update(cx, |panel, cx| panel.patch(patch, window, cx));
                }
            })
        };
    // A colour and a second one that can be none, as a list kept under `field`.
    let pair = |ids: (&'static str, &'static str),
                title: &'static str,
                field: &'static str,
                list: &[String],
                window: &mut Window,
                cx: &mut App| {
        let discs = |at: usize, id: &'static str, window: &mut Window, cx: &mut App| {
            let (view, list, current) = (view.clone(), list.to_vec(), list.get(at).cloned());
            swatches::picker(id, title, current.as_deref(), at == 1, window, cx, move |value, window, cx| {
                if custom && !(at == 0 && value.is_none()) {
                    let next = colours_with(&list, at, value);
                    let patch = json!({ "jump": { "custom": { field: next } } });
                    view.update(cx, |panel, cx| panel.patch(patch, window, cx));
                }
            })
        };
        let (first, second) = (discs(0, ids.0, window, cx), discs(1, ids.1, window, cx));
        div().flex().flex_col().gap(px(tokens::SPACE_4)).child(first).child(second)
    };

    let dim = |row: Row, id: &'static str| ui::dimmed(row, id, why);
    vec![
        row("Copy to Custom", Some("Start Custom from the style in use".into()), copy, p),
        dim(
            row(
                "Background",
                Some("One colour fills it, two make a gradient".into()),
                pair(
                    ("jump-background", "jump-background-2"),
                    "Background",
                    "background",
                    &look.background,
                    window,
                    cx,
                ),
                p,
            ),
            "jump-background-off",
        ),
        dim(row("Border", None, slider(Field::Border, "Border", true), p), "jump-border-off"),
        dim(
            row(
                "Border colour",
                None,
                colour("jump-border-colour", "Border colour", "border_color", &look.border_color, window, cx),
                p,
            ),
            "jump-border-colour-off",
        ),
        dim(row("Border depth", None, slider(Field::BorderDepth, "Border depth", false), p), "jump-border-depth-off"),
        dim(
            row("Padding", Some("Space inside the border".into()), slider(Field::Padding, "Padding", true), p),
            "jump-padding-off",
        ),
        dim(row("Bezel", None, slider(Field::Bezel, "Bezel", true), p), "jump-bezel-off"),
        dim(
            row(
                "Bezel colour",
                None,
                colour("jump-bezel-colour", "Bezel colour", "bezel_color", &look.bezel_color, window, cx),
                p,
            ),
            "jump-bezel-colour-off",
        ),
        dim(row("Bezel depth", None, slider(Field::BezelDepth, "Bezel depth", false), p), "jump-bezel-depth-off"),
        dim(
            row("Screen margin", Some("Space between screens".into()), slider(Field::Margin, "Screen margin", true), p),
            "jump-margin-off",
        ),
        dim(
            row(
                "Screen colour",
                Some("Shown until the picture is ready".into()),
                pair(
                    ("jump-screen-colour", "jump-screen-colour-2"),
                    "Screen colour",
                    "screen_color",
                    &look.screen_color,
                    window,
                    cx,
                ),
                p,
            ),
            "jump-screen-colour-off",
        ),
    ]
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it holds the kit's glob, whose `test` replaces the std attribute.
    use super::swatches::ACCENT;
    use super::{
        Desk, Field, JumpSettings, JumpStyle, LINE_UP_FIRST, Layout, Mon, colours_with, copy_to_custom, desk_lined_up,
        show_screens_about, shown,
    };
    use seam::config::{Config, DeskScreen};
    use seam::geom::Rect;
    use serde_json::json;

    fn mon(id: &str, left: i32) -> Mon {
        let rect = Rect { left, top: 0, right: left + 1920, bottom: 1080 };
        Mon { id: id.into(), gdi: String::new(), name: String::new(), named: false, rect, raw_dpi: 0., primary: false }
    }

    fn desk(mm: &[(&str, Option<[f32; 4]>)]) -> Desk {
        let screens = mm.iter().map(|(id, mm)| DeskScreen { id: id.to_string(), mm: *mm, ..Default::default() });
        Desk { screens: screens.collect(), ..Default::default() }
    }

    #[test]
    fn a_slider_keeps_what_it_shows_inside_its_range() {
        let mut jump = JumpSettings { preview_width_px: 5, preview_height_px: 99_999, ..Default::default() };
        jump.custom.border_px = 400;
        assert_eq!(Field::Width.get(&jump), 160);
        assert_eq!(Field::Height.get(&jump), 2400);
        assert_eq!(Field::Border.get(&jump), 25);
    }

    #[test]
    fn a_field_writes_to_its_own_place() {
        let mut jump = JumpSettings::default();
        Field::Width.set(&mut jump, 800);
        Field::Margin.set(&mut jump, 7);
        assert_eq!((jump.preview_width_px, jump.custom.margin_px), (800, 7));
        assert_eq!(Field::Width.patch(800), json!({ "jump": { "preview_width_px": 800 } }));
        assert_eq!(Field::Bezel.patch(3), json!({ "jump": { "custom": { "bezel_px": 3 } } }));
    }

    #[test]
    fn every_field_has_a_key_the_config_takes() {
        let config = Config::default();
        for field in Field::ALL {
            let patched = config.patched(&field.patch(field.range().1)).unwrap();
            assert_eq!(field.get(&patched.jump), field.range().1, "{field:?}");
        }
    }

    #[test]
    fn copy_to_custom_takes_the_look_in_use_and_switches_to_custom() {
        for style in ["compact", "bezelled"] {
            let config = Config::default().patched(&copy_to_custom(style)).unwrap();
            assert_eq!(config.jump.style, "custom");
            assert_eq!(config.jump.custom, JumpStyle::preset(style));
        }
        assert_ne!(JumpStyle::preset("compact"), JumpStyle::preset("bezelled"));
    }

    #[test]
    fn a_second_colour_is_added_or_dropped_and_the_first_stays_a_colour() {
        let two = vec!["#0D57D2".to_string(), "#0344C0".to_string()];
        assert_eq!(colours_with(&two, 1, None), ["#0D57D2"]);
        assert_eq!(colours_with(&two, 1, Some(ACCENT)), ["#0D57D2", "accent"]);
        assert_eq!(colours_with(&two, 0, Some("#000000")), ["#000000", "#0344C0"]);
        assert_eq!(colours_with(&two[..1], 1, Some("#000000")), ["#0D57D2", "#000000"]);
        assert_eq!(colours_with(&two, 0, None), two);
    }

    #[test]
    fn the_desk_is_lined_up_when_every_screen_has_a_size_in_mm() {
        let mons = [mon("a", 0), mon("b", 1920)];
        let placed = Some([0., 0., 600., 340.]);
        assert!(desk_lined_up(&mons, Some(&desk(&[("a", placed), ("b", placed)]))));
        assert!(!desk_lined_up(&mons, Some(&desk(&[("a", placed), ("b", None)]))));
        assert!(!desk_lined_up(&mons, Some(&desk(&[("a", placed), ("b", Some([0., 0., 0., 0.]))]))));
        assert!(!desk_lined_up(&mons, None));
        assert!(!desk_lined_up(&[], Some(&desk(&[]))));
    }

    #[test]
    fn a_mirrored_screen_needs_no_position_of_its_own() {
        let mons = [mon("a", 0), mon("mirror", 0)];
        assert!(desk_lined_up(&mons, Some(&desk(&[("a", Some([0., 0., 600., 340.]))]))));
    }

    #[test]
    fn show_screens_says_what_the_desk_needs_only_when_it_is_chosen() {
        assert_eq!(show_screens_about(Layout::Desk, false), LINE_UP_FIRST);
        assert_ne!(show_screens_about(Layout::Desk, true), LINE_UP_FIRST);
        assert_ne!(show_screens_about(Layout::Windows, false), LINE_UP_FIRST);
    }

    #[test]
    fn a_depth_shows_a_plain_number_and_a_size_pixels() {
        assert_eq!(shown(3, false), "3");
        assert_eq!(shown(3, true), "3 px");
    }
}
