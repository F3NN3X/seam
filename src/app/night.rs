//! Night light and the screen timeout: Windows' own settings. The DDC worker does these requests beside
//! the screens, so none of them runs on the tray thread, which runs the mouse hook.

use super::*;
use seam::display::nightlight::{self, Edit, Mode, Night, NightSchedule, NightView};
use seam::display::nightlight_reg::Real;
use seam::display::power;

/// Night light as Windows has it now. Reading the two values is quick, so the tray's menu does it too.
pub(super) fn current() -> Option<Night> {
    nightlight::read(&Real)
}

fn view(night: Night) -> Result<Value, String> {
    Ok(json!(NightView::of(Some(night))))
}

/// `night.state`.
pub(super) fn state() -> Result<Value, String> {
    Ok(json!(NightView::of(current())))
}

/// `night.set`: each change is read back, and the first one Windows doesn't take stops the rest.
pub(super) fn set(on: Option<bool>, strength: Option<u32>) -> Result<Value, String> {
    let mut night = None;
    for edit in on.map(Edit::On).into_iter().chain(strength.map(Edit::Strength)) {
        night = Some(nightlight::apply(&Real, edit)?);
    }
    night.map_or_else(state, view)
}

/// `night.toggle`, and the shortcut and the menu.
pub(super) fn toggle() -> Result<Value, String> {
    let on = current().ok_or(nightlight::NOT_SET_UP)?.on;
    view(nightlight::apply(&Real, Edit::On(!on))?)
}

/// `night.schedule`. The hours Windows keeps stay as they are unless some are given.
pub(super) fn schedule(mode: Mode, hours: Option<(u32, u32)>) -> Result<Value, String> {
    let now = current().ok_or(nightlight::NOT_SET_UP)?.schedule;
    let (start, end) = hours.unwrap_or((now.start, now.end));
    view(nightlight::apply(&Real, Edit::Schedule(NightSchedule { mode, start, end }))?)
}

/// `power.screen_off`.
pub(super) fn screen_off() -> Result<Value, String> {
    Ok(json!(power::read()?))
}

/// `power.set_screen_off`.
pub(super) fn set_screen_off(plugged_in: Option<u32>, on_battery: Option<u32>) -> Result<Value, String> {
    Ok(json!(power::write(plugged_in, on_battery)?))
}
