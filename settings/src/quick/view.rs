//! What the quick panel draws: groups of rows in a card, split by hairlines.

use super::model::{self, ScreenRow};
use super::{CONTEXT, Close, Quick, Slot, all_key, night_key};
use crate::pages::levels::{BRIGHTNESS, Key};
use crate::pages::monitor_controls::list_name;
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, Choice};
use gpui_kit::component::slider::Slider;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use seam::display::vcp::{VCP_COLOR_TEMP, VCP_MUTE};
use seam::display::{ControlView, code_name, known_value_name};

/// The width of a Select in a row.
const SELECT_WIDTH: f32 = 168.;

/// A group of rows under a section label, split by hairlines.
fn group(title: &'static str, rows: Vec<AnyElement>, p: Palette) -> AnyElement {
    let mut body = div().flex().flex_col();
    for (i, row) in rows.into_iter().enumerate() {
        body = body.child(div().when(i > 0, |d| d.border_t_1().border_color(p.hairline)).child(row));
    }
    ui::section(title, body, p)
}

/// A name on the left and a control on the right.
fn control_row(title: impl Into<SharedString>, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(tokens::SPACE_12))
        .min_h(px(tokens::SIZE_ROW))
        .py(px(tokens::SPACE_4))
        .child(text_style(div().flex_1().min_w_0().truncate(), tokens::BODY).child(title.into()))
        .child(div().flex().flex_none().items_center().child(control))
        .into_any_element()
}

/// What a control says in place of a value.
fn said(text: &'static str, p: Palette) -> Div {
    text_style(div(), tokens::LABEL).text_color(p.text_muted).child(text)
}

/// A plain label for a screen with no brightness.
fn screen_label(title: String, p: Palette) -> AnyElement {
    text_style(div().py(px(tokens::SPACE_8)), tokens::LABEL)
        .text_color(p.text_secondary)
        .child(title)
        .into_any_element()
}

/// A control's values by name, with the one it has now when it isn't one the screen lists.
fn options(code: u8, control: &ControlView, current: u32) -> Vec<Choice> {
    let mut options: Vec<Choice> =
        control.values.iter().enumerate().map(|(i, v)| Choice::new(v.to_string(), list_name(code, *v, i))).collect();
    if !control.values.iter().any(|v| u32::from(*v) == current) {
        let name = u8::try_from(current).ok().and_then(|v| known_value_name(code, v));
        options.push(Choice::new(current.to_string(), name.unwrap_or_else(|| "Other value".into())).muted().unlisted());
    }
    options
}

impl Quick {
    /// A refusal's reason, in `caption` under the rows it belongs to.
    fn caption(&self, slot: Slot, p: Palette) -> Option<AnyElement> {
        let reason = self.refused.get(&slot)?.clone();
        let line = text_style(div().py(px(tokens::SPACE_8)), tokens::CAPTION).text_color(p.text_secondary);
        Some(line.child(reason).into_any_element())
    }

    /// A row with a name, its % and a slider under them. The wheel over the slider moves it.
    fn level_row(
        &mut self,
        title: impl Into<SharedString>,
        key: Key,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let moved = {
            let key = key.clone();
            move |this: &mut Quick, value, _, window: &mut Window, cx: &mut Context<Quick>| {
                this.move_key(key.clone(), value, window, cx)
            }
        };
        let state = self.levels.slider(&key, moved, window, cx);
        let shown = self.levels.value(&key).unwrap_or(0);
        let wheel = {
            let key = key.clone();
            cx.listener(move |this, event: &ScrollEvent, window, cx| {
                let notches = this.wheel.turn(event.delta);
                let now = this.levels.value(&key).unwrap_or(0);
                let next = model::wheel_level(now, notches);
                // Only a wheel that moved the slider is used up: else it scrolls the card.
                if next != now {
                    this.levels.move_slider(&key, next, window, cx);
                    this.move_key(key.clone(), next, window, cx);
                    cx.stop_propagation();
                }
            })
        };
        let name = text_style(div().flex_1().min_w_0().truncate(), tokens::BODY).child(title.into());
        let value =
            ui::tabular(text_style(div(), tokens::LABEL).text_color(p.text_secondary).child(format!("{shown}%")));
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::SPACE_4))
            .py(px(tokens::SPACE_8))
            .child(div().flex().items_center().justify_between().gap(px(tokens::SPACE_8)).child(name).child(value))
            .child(div().on_scroll(wheel).child(Slider::new(&state).horizontal().w_full().accessibility_label(label)))
            .into_any_element()
    }

    /// The slider moved: the Night light one is sent as Night light, the others as brightness or a control.
    fn move_key(&mut self, key: Key, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        if key == night_key() {
            self.move_strength(value, window, cx);
        } else {
            self.move_level(key, value, window, cx);
        }
    }

    /// A chosen control, as Monitor controls draws it: a switch for Mute, a Select for a list, else a slider.
    fn control(&mut self, id: &str, code: u8, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let title = code_name(code);
        let Some(read) = self.values.get(id) else { return control_row(title, said("Reading…", p)) };
        let Some(control) = read.iter().find(|c| c.code == code).cloned() else {
            return control_row(title, said("No answer", p));
        };
        let Some(current) = control.current else { return control_row(title, said("No answer", p)) };
        let element_id = ElementId::Name(format!("quick-{id}-{code}").into());
        let view = cx.entity();
        let owner = id.to_string();
        if code == VCP_MUTE {
            // 1 is muted and 2 is sound on.
            let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
                let owner = owner.clone();
                view.update(cx, |this, cx| this.pick_value(owner, code, if on { 1 } else { 2 }, window, cx));
            };
            return control_row(title.clone(), ui::switch(element_id, title, current == 1, window, cx, toggle));
        }
        if !control.values.is_empty() {
            let select = ui::select(
                element_id,
                title.clone(),
                options(code, &control, current),
                &current.to_string(),
                SELECT_WIDTH,
                cx,
                move |key, window, cx| {
                    let Ok(value) = key.parse::<u32>() else { return };
                    let owner = owner.clone();
                    view.update(cx, |this, cx| this.pick_value(owner, code, value, window, cx));
                },
            );
            return control_row(title, select);
        }
        self.level_row(title.clone(), (id.to_string(), u16::from(code)), title, window, cx)
    }

    /// One screen's rows: its brightness, its chosen controls, and Switch input.
    fn screen_rows(&mut self, row: &ScreenRow, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = palette(cx);
        let mut rows = Vec::new();
        if row.brightness.is_some() {
            rows.push(self.level_row(
                row.label(),
                (row.id.clone(), BRIGHTNESS),
                format!("Brightness, screen {}", row.number),
                window,
                cx,
            ));
        } else {
            rows.push(screen_label(row.label(), p));
        }
        for code in &row.codes {
            rows.push(self.control(&row.id, *code, window, cx));
        }
        if row.wake {
            let id = row.id.clone();
            let button = ui::secondary(ElementId::Name(format!("quick-wake-{id}").into()), "Wake screen", cx)
                .on_click(cx.listener(move |this, _, window, cx| this.wake_screen(id.clone(), window, cx)));
            rows.push(div().py(px(tokens::SPACE_8)).child(button).into_any_element());
        }
        rows.extend(self.caption(Slot::Screen(row.id.clone()), p));
        if row.pair {
            let id = row.id.clone();
            let button = ui::secondary(ElementId::Name(format!("quick-input-{id}").into()), "Switch input", cx)
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, window, cx| this.switch_input(id.clone(), window, cx)
                }));
            rows.push(div().py(px(tokens::SPACE_8)).child(button).into_any_element());
            rows.extend(self.caption(Slot::Input(id), p));
        }
        rows
    }

    fn brightness_group(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let mut rows = Vec::new();
        if model::all_screens_level(&self.rows).is_some() {
            rows.push(self.level_row("All screens", all_key(), "Brightness of all screens", window, cx));
            rows.extend(self.caption(Slot::All, p));
        }
        for row in self.rows.clone() {
            rows.extend(self.screen_rows(&row, window, cx));
        }
        group("Brightness", rows, p)
    }

    fn night_group(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = palette(cx);
        let night = self.night?;
        let view = cx.entity();
        let toggle = move |on: bool, window: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| this.set_night(on, window, cx));
        };
        let switch = ui::switch("quick-night", "Night light", night.on, window, cx, toggle);
        let mut rows = vec![
            control_row("Night light", switch),
            self.level_row("Strength", night_key(), "Night light strength", window, cx),
        ];
        rows.extend(self.caption(Slot::Night, p));
        if self.rows.iter().any(|r| r.codes.contains(&VCP_COLOR_TEMP)) {
            let line = text_style(div().py(px(tokens::SPACE_8)), tokens::CAPTION).text_color(p.text_secondary);
            rows.push(
                line.child("Night light and a screen's own color temperature both change how warm the picture looks")
                    .into_any_element(),
            );
        }
        Some(group("Night light", rows, p))
    }

    fn workspace_group(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.workspaces.is_empty() {
            return None;
        }
        let p = palette(cx);
        let active = model::active_workspace(&self.workspaces).unwrap_or("").to_string();
        let mut options: Vec<Choice> =
            self.workspaces.iter().map(|w| Choice::new(w.id.clone(), w.name.clone())).collect();
        if active.is_empty() {
            options.push(Choice::new("", "None").muted().unlisted());
        }
        let view = cx.entity();
        let pick = move |id: &str, window: &mut Window, cx: &mut App| {
            let id = id.to_string();
            view.update(cx, |this, cx| this.switch_workspace(id, window, cx));
        };
        let select = ui::select("quick-workspace", "Workspace", options, &active, SELECT_WIDTH, cx, pick);
        let mut rows = vec![control_row("Workspace", select)];
        rows.extend(self.caption(Slot::Workspace, p));
        Some(group("Workspace", rows, p))
    }

    /// Turn displays off at the left, Open settings at the right, under a hairline.
    fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let off = ui::secondary("quick-off", "Turn displays off", cx)
            .on_click(cx.listener(|this, _, window, cx| this.displays_off(window, cx)));
        let settings = ui::secondary("quick-settings", "Open settings", cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(tokens::SPACE_12))
            .border_t_1()
            .border_color(p.hairline)
            .child(off)
            .child(settings)
            .into_any_element()
    }
}

impl Render for Quick {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(cx);
        let p = palette(cx);
        let mut groups = Vec::new();
        if !self.rows.is_empty() {
            groups.push(self.brightness_group(window, cx));
        }
        groups.extend(self.night_group(window, cx));
        groups.extend(self.workspace_group(cx));
        // The frame's measure of what is drawn: the window is fitted to it on the next render.
        let natural = self.natural.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let height = f32::from(bounds.size.height);
                if (natural.get() - height).abs() >= 1. {
                    natural.set(height);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let content = div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(tokens::SPACE_16))
            .p(px(tokens::SPACE_12))
            .child(measure)
            .children(groups)
            .child(self.footer(cx));
        let card = div()
            .id("quick-card")
            .size_full()
            .overflow_y_scroll()
            .bg(p.surface_card)
            .border_1()
            .border_color(p.hairline)
            .rounded(px(tokens::RADIUS_12))
            .child(content);
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Close, window, cx| this.close(window, cx)))
            .size_full()
            .child(card)
    }
}
