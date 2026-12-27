//! Overview: what Seam is doing now on one page, and the few things that need you. It holds no settings of
//! its own. Each row shows a state, links to the page that owns it, and offers at most one quick action
//! that page has too.

use crate::pages::{keep_setup, night_and_timing, shortcuts, updates, workspaces};
use crate::panel::{Page, Panel, error_text, refusal};
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, card, section};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Icon, WindowExt};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use seam::package;
use seam::state::State;
use seam::updates::UpdateFile;
use serde_json::json;
use text::{Status, Tone};

mod text;

/// Where the text side of a row leads.
#[derive(Clone)]
enum Go {
    /// A page, and the row of it to scroll to.
    Page(Page, Option<&'static str>),
    /// Screens, with this screen chosen, by id.
    Screen(String),
    /// Workspaces, with this workspace chosen, by id.
    Workspace(String),
}

fn go(panel: &mut Panel, to: &Go, window: &mut Window, cx: &mut Context<Panel>) {
    match to {
        Go::Page(page, row) => panel.show(*page, *row, window, cx),
        Go::Screen(id) => {
            panel.display_screen = Some(id.clone());
            panel.show(Page::Screens, None, window, cx);
        }
        Go::Workspace(id) => {
            panel.workspace = Some(id.clone());
            panel.show(Page::Workspaces, None, window, cx);
        }
    }
}

/// One row of a card.
struct Line {
    /// Tells the row from its neighbours, for focus.
    key: String,
    title: AnyElement,
    about: Option<String>,
    /// Status, button, switch, in the order they are drawn.
    controls: Vec<AnyElement>,
    /// A chevron last, for a row with no button.
    chevron: bool,
    /// `None`: the row leads nowhere.
    to: Option<Go>,
}

impl Line {
    fn new(key: impl Into<String>, title: impl Into<SharedString>) -> Line {
        let title = text_style(div(), tokens::BODY).child(title.into()).into_any_element();
        Line { key: key.into(), title, about: None, controls: Vec::new(), chevron: false, to: None }
    }

    fn about(self, about: impl Into<String>) -> Line {
        let about = about.into();
        Line { about: (!about.is_empty()).then_some(about), ..self }
    }

    fn to(self, to: Go) -> Line {
        Line { to: Some(to), ..self }
    }

    fn control(mut self, control: impl IntoElement) -> Line {
        self.controls.push(control.into_any_element());
        self
    }

    fn chevron(self) -> Line {
        Line { chevron: true, ..self }
    }
}

fn dot_color(tone: Tone, p: Palette) -> Hsla {
    match tone {
        Tone::Positive => p.positive,
        Tone::Muted => p.text_muted,
        Tone::Negative => p.negative,
    }
}

/// A dot and its word.
fn status_of(status: Status, p: Palette) -> Div {
    status_word(status.word, dot_color(status.tone, p), status.filled, p)
}

fn status_word(word: impl Into<SharedString>, color: Hsla, filled: bool, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(tokens::SPACE_8))
        .child(ui::dot(color, filled))
        .child(text_style(div(), tokens::LABEL).text_color(p.text_secondary).child(word.into()))
}

/// The text side as one link: Tab reaches it, and Space and Enter follow it.
fn link(
    key: &str,
    label: String,
    to: Go,
    text: Div,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> AnyElement {
    let id = ElementId::Name(format!("overview-{key}").into());
    let focus = ui::item_focus(id.clone(), window, cx);
    let again = to.clone();
    div()
        .id(id)
        .track_focus(&focus)
        .tab_index(0)
        .role(Role::Link)
        .aria_label(label)
        .flex_1()
        .min_w_0()
        .p(px(tokens::SPACE_4))
        .m(px(-tokens::SPACE_4))
        .rounded(px(tokens::RADIUS_6))
        .cursor_pointer()
        .hover(|d| ui::lit(d, p.surface_raised, p))
        .active(|d| ui::lit(d, p.surface_sidebar, p))
        .when(ui::focused(&focus, window), |d| ui::focus_ring(d, tokens::RADIUS_6, 0., p))
        .on_click(cx.listener(move |panel, _, window, cx| go(panel, &to, window, cx)))
        .on_key_down(cx.listener(move |panel, e: &KeyDownEvent, window, cx| {
            if matches!(e.keystroke.key.as_str(), "space" | "enter") {
                go(panel, &again, window, cx);
            }
        }))
        .child(text)
        .into_any_element()
}

/// A row as a card draws it: the text, then the controls `SPACE_16` away.
fn line(l: Line, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> AnyElement {
    let height = if l.about.is_some() { tokens::SIZE_ROW_2 } else { tokens::SIZE_ROW };
    let mut text = div().flex().flex_col().gap(px(tokens::SPACE_2)).flex_1().min_w_0().child(l.title);
    if let Some(about) = &l.about {
        text = text.child(ui::description(about.clone(), p));
    }
    let text = match l.to {
        Some(to) => link(&l.key, l.key.clone(), to, text, p, window, cx),
        None => text.into_any_element(),
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(tokens::SPACE_16))
        .min_h(px(height))
        .px(px(tokens::SPACE_16))
        .py(px(tokens::SPACE_8))
        .child(text)
        .child(
            div().flex().flex_none().items_center().gap(px(tokens::SPACE_8)).children(l.controls).when(
                l.chevron,
                |d| {
                    d.child(
                        Icon::new(assets::IconName::ChevronRight).size(px(tokens::SIZE_ICON)).text_color(p.text_muted),
                    )
                },
            ),
        )
        .into_any_element()
}

pub fn render(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) -> impl IntoElement + use<> {
    let p = palette(cx);
    let header = ui::page_header("Overview", "What Seam is doing now, and what needs you", None, p, cx);
    let page = div().flex().flex_col().gap(px(ui::SECTION_GAP)).child(header);
    let Some(state) = panel.state.clone() else {
        // Still connecting: the header alone, until the first try has an answer.
        if !panel.link_tried {
            return page;
        }
        let start =
            ui::primary("start-overview", "Start").on_click(cx.listener(|_, _, _, cx| crate::restart_panel(cx)));
        return page.child(ui::note("Seam isn't running. Start it to see this page", Some(start), p));
    };
    let sections = [
        needs_section(panel, &state, p, window, cx),
        workspace_section(&state, p, window, cx),
        pointer_section(panel, &state, p, window, cx),
        screens_section(panel, &state, p, window, cx),
        night_section(panel, p, window, cx),
        seam_section(panel, &state, p, window, cx),
    ];
    page.children(keep_setup::note(panel, p, cx)).children(sections.into_iter().flatten())
}

/// Needs you: only while a row applies.
fn needs_section(
    panel: &Panel,
    state: &State,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let needs = text::needs(state, panel.new_screen());
    if needs.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    for (i, need) in needs.iter().enumerate() {
        let words = text::describe(need, state, &|action| shortcuts::title_of(panel, action));
        let mut row =
            Line::new(format!("need-{i}"), words.title).about(words.about).to(Go::Page(words.page, words.within));
        if let Some(word) = words.status {
            row = row.control(status_of(Status { word, tone: Tone::Negative, filled: false }, p)).chevron();
        }
        if let Some(label) = words.button {
            // The button does what the row says: leaves safe mode, or lines up the new screen.
            let (method, params) = match need {
                text::Need::SafeMode => ("app.safe_mode", json!({ "on": false })),
                _ => ("lineup.start", json!({})),
            };
            let button = ui::secondary(format!("overview-need-{i}"), label, cx)
                .on_click(cx.listener(move |panel, _, window, cx| panel.command(method, params.clone(), window, cx)));
            row = row.control(button);
        }
        rows.push(line(row, p, window, cx));
    }
    Some(section("Needs you", card(rows, p), p))
}

/// One row for each workspace in use, or a note that none is.
fn workspace_section(state: &State, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let groups = text::in_use(state);
    if groups.is_empty() {
        let capture = ui::secondary("overview-capture", "Capture current windows", cx)
            .on_click(cx.listener(|panel, _, window, cx| capture(panel, window, cx)));
        let note =
            "No workspace is in use. Capture the windows you have open and Seam puts them back with one shortcut";
        return Some(section("Workspace", ui::note(note, Some(capture), p), p));
    }
    let total = state.screens.len();
    let mut rows = Vec::new();
    for group in groups {
        let in_use = text::screens_phrase(&group.screens, total);
        let about = text::workspace_line(&in_use, group.drifted, group.moved, group.not_open);
        let mut row = Line::new(format!("workspace-{}", group.id), group.name.clone())
            .about(about)
            .to(Go::Workspace(group.id.clone()))
            .control(status_of(text::workspace_status(group.drifted), p));
        if group.drifted {
            // A workspace in use on every screen puts all of them back, one on some screens just the first.
            let screen = (group.screens.len() != total).then(|| group.screens.first().copied()).flatten();
            let moved = group.moved.unwrap_or(0);
            let button = ui::secondary(format!("overview-put-back-{}", group.id), "Put windows back", cx).on_click(
                cx.listener(move |panel, _, window, cx| workspaces::put_back(panel, screen, moved, window, cx)),
            );
            row = row.control(button);
        } else {
            row = row.chevron();
        }
        rows.push(line(row, p, window, cx));
    }
    Some(section("Workspace", card(rows, p), p))
}

/// "Capture current windows" with nothing in use: the tray saves them as a workspace and Overview shows it.
fn capture(panel: &mut Panel, window: &mut Window, cx: &mut Context<Panel>) {
    panel.call("workspace.capture", json!({}), window, cx, |panel, result, window, cx| match result {
        Ok(done) => {
            panel.workspace = done["id"].as_str().map(String::from);
            panel.reload_config(window, cx);
            window.push_notification(Notification::new().message("Saved your windows as a workspace"), cx);
        }
        Err(e) => window.push_notification(refusal("Nothing captured", &error_text(&e)), cx),
    });
}

fn pointer_section(
    panel: &Panel,
    state: &State,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let remap = text::remap_row(state, panel.config.enabled);
    let mut row = Line::new("remap", "Remap pointer at borders")
        .about(remap.about)
        .to(Go::Page(remap.page, None))
        .control(status_of(remap.status, p));
    if let Some(label) = remap.button {
        let enabled = panel.config.enabled;
        let button = ui::secondary("overview-remap", label, cx).on_click(cx.listener(move |panel, _, window, cx| {
            panel.command("remap.set", json!({ "on": !enabled }), window, cx);
        }));
        row = row.control(button);
    } else {
        row = row.chevron();
    }
    let mut rows = vec![line(row, p, window, cx)];
    let zones_on = state.zones == seam::state::Zones::On;
    let view = cx.entity();
    let toggle = ui::switch("overview-zones", "Zones", zones_on, window, cx, move |on, window, cx| {
        view.update(cx, |panel, cx| panel.command("zones.set", json!({ "on": on }), window, cx));
    });
    let zones = Line::new("zones", "Zones")
        .about("Hold Shift while you drag a window to drop it into a zone")
        .to(Go::Page(Page::Zones, None))
        .control(toggle);
    rows.push(line(zones, p, window, cx));
    if let Some(other) = &state.wm.other_wm {
        let about = format!(
            "{} is running, so Seam steps aside for snapping and window moves",
            seam::state::other_wm_title(other)
        );
        let row = Line::new("other-wm", "Another window manager is running")
            .about(about)
            .to(Go::Page(Page::Windows, None))
            .chevron();
        rows.push(line(row, p, window, cx));
    }
    Some(section("Pointer", card(rows, p), p))
}

/// One row for each screen, in number order, then the ones Windows has turned off.
fn screens_section(
    panel: &Panel,
    state: &State,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    if state.screens.is_empty() && state.screens_inactive.is_empty() {
        return None;
    }
    let desk_workspace = state.workspace.as_ref().map(|w| w.id.as_str());
    let mut screens: Vec<_> = state.screens.iter().collect();
    screens.sort_by_key(|s| s.number);
    let mut rows = Vec::new();
    for screen in screens {
        let shown = panel.display.iter().find(|d| d.id == screen.id);
        let odd = screen.workspace.as_ref().filter(|w| Some(w.id.as_str()) != desk_workspace).map(|w| w.name.as_str());
        let about = text::screen_line(shown.and_then(|d| d.mode), shown.and_then(|d| d.hdr), odd);
        let main = if screen.primary { ", main" } else { "" };
        let title = text_style(div(), tokens::BODY)
            .flex()
            .gap(px(tokens::SPACE_4))
            .child(div().text_color(p.text_muted).child(screen.number.to_string()))
            .child(format!("{}{main}", screen.name))
            .into_any_element();
        let mut row = Line::new(format!("screen-{}", screen.id), "").about(about).to(Go::Screen(screen.id.clone()));
        row.title = title;
        match text::tiling_word(&state.tiling, screen.number) {
            Some(word) => row = row.control(status_word(word, p.positive, true, p)),
            None => row = row.chevron(),
        }
        let number = screen.number;
        // Hovering a row flashes its number on the real screen, as clicking a screen on the Displays map does.
        let hover = cx.listener(move |panel, hovered: &bool, window, cx| {
            if *hovered {
                panel.command("screen.identify", json!({ "number": number }), window, cx);
            }
        });
        let element = line(row, p, window, cx);
        rows.push(div().id(("overview-screen", number as usize)).on_hover(hover).child(element).into_any_element());
    }
    for off in &state.screens_inactive {
        let title = if off.name.is_empty() { "A screen".to_string() } else { off.name.clone() };
        let mut row = Line::new(format!("off-{}", off.id), "").about(format!("{title} is turned off in Windows"));
        row.title = text_style(div(), tokens::BODY).text_color(p.text_muted).child(title).into_any_element();
        rows.push(line(row, p, window, cx));
    }
    Some(section("Screens", card(rows, p), p))
}

/// Night light, when Windows has it set up, and Brightness by time of day.
fn night_section(panel: &Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Option<AnyElement> {
    let mut rows = Vec::new();
    if let Some(night) = night_and_timing::night(panel).and_then(|n| text::night_row(&n)) {
        let button = ui::secondary("overview-night", night.button, cx)
            .on_click(cx.listener(|panel, _, window, cx| night_and_timing::toggle_night(panel, window, cx)));
        let row = Line::new("night", "Night light")
            .about(night.about)
            .to(Go::Page(Page::NightAndTiming, None))
            .control(status_of(night.status, p))
            .control(button);
        rows.push(line(row, p, window, cx));
    }
    let schedule = &panel.config.brightness_schedule;
    let (status, about) = text::brightness_row(schedule.on, &schedule.steps);
    let row = Line::new("brightness", "Brightness by time of day")
        .about(about)
        .to(Go::Page(Page::NightAndTiming, None))
        .control(status_of(status, p))
        .chevron();
    rows.push(line(row, p, window, cx));
    Some(section("Night and brightness", card(rows, p), p))
}

/// The Update row, while an update is ready, available or on its way. Not for the Store copy, which the Store updates.
fn update_line(panel: &Panel, p: Palette, window: &mut Window, cx: &mut Context<Panel>) -> Option<AnyElement> {
    use updates::UpdateUi;
    if package::is_packaged() {
        return None;
    }
    let neutral = |word| status_word(word, p.text_muted, true, p);
    let (version, about, control) = match &panel.update_ui {
        UpdateUi::Downloading { version, .. } => (version.clone(), "", neutral("Downloading")),
        UpdateUi::Installing(version) => (version.clone(), "", neutral("Installing")),
        UpdateUi::Idle => {
            let UpdateFile { available: Some(version), ready, error: None, .. } = &panel.update_file else {
                return None;
            };
            if version == env!("CARGO_PKG_VERSION") {
                return None;
            }
            let (about, status) = text::update_row(*ready);
            let (ready, install) = (*ready, version.clone());
            let button = if ready {
                ui::secondary("overview-install", "Install and restart", cx).on_click(
                    cx.listener(move |panel, _, window, cx| updates::install_now(panel, install.clone(), window, cx)),
                )
            } else {
                let page = crate::update::release_page(version);
                ui::secondary("overview-download", "Download", cx).on_click(move |_, _, cx| cx.open_url(&page))
            };
            let control =
                div().flex().items_center().gap(px(tokens::SPACE_8)).child(status_of(status, p)).child(button);
            (version.clone(), about, control)
        }
        _ => return None,
    };
    let row =
        Line::new("update", format!("Seam {version}")).about(about).to(Go::Page(Page::About, None)).control(control);
    Some(line(row, p, window, cx))
}

/// The update, the settings folder, other apps and, while it is on, Spotlight.
fn seam_section(
    panel: &Panel,
    state: &State,
    p: Palette,
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Option<AnyElement> {
    let mut rows: Vec<AnyElement> = update_line(panel, p, window, cx).into_iter().collect();
    let folder = Line::new("folder", "Settings folder")
        .about(text::folder_line(state.config_sync.state))
        .to(Go::Page(Page::General, Some("Settings folder")))
        .chevron();
    rows.push(line(folder, p, window, cx));
    let connected = state.clients.iter().filter(|c| *c != "panel" && !c.starts_with(seam::api::MCP_CLIENT)).count();
    if connected > 0 {
        let apps = Line::new("assistants", "Other apps and assistants")
            .about(format!("{connected} connected"))
            .to(Go::Page(Page::General, None))
            .chevron();
        rows.push(line(apps, p, window, cx));
    }
    if state.spotlight {
        let spotlight = Line::new("spotlight", "Spotlight")
            .about("Dimming everything but the focused window")
            .to(Go::Page(Page::Windows, None))
            .control(status_of(Status { word: "On", tone: Tone::Positive, filled: true }, p));
        rows.push(line(spotlight, p, window, cx));
    }
    Some(section("Seam", card(rows, p), p))
}
