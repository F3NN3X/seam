//! Night light and the screen timeout: Windows' own settings. The DDC worker does these requests beside
//! the screens, so none of them runs on the tray thread, which runs the mouse hook.

use super::*;
use seam::display::nightlight::{self, Edit, Mode, Night, NightSchedule, NightView};
use seam::display::nightlight_reg::Real;
use seam::display::power;

/// Night light as the worker last saw it, for the tray's menu, which must not read the registry itself.
static SEEN: Mutex<Option<Night>> = Mutex::new(None);

pub(super) fn seen() -> Option<Night> {
    *SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Night light as Windows has it now, and kept for the menu. Worker only.
fn current() -> Option<Night> {
    let night = nightlight::read(&Real);
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = night;
    night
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
    let before = nightlight::require(&Real)?;
    let edits = on.map(Edit::On).into_iter().chain(strength.map(Edit::Strength));
    let mut night = None;
    let mut done = Vec::new();
    for edit in edits {
        match nightlight::apply(&Real, edit) {
            Ok(n) => {
                night = Some(n);
                done.push(edit);
            }
            Err(why) => {
                // All or nothing: what was changed goes back.
                for edit in done {
                    let undo = match edit {
                        Edit::On(_) => Edit::On(before.on),
                        Edit::Strength(_) => Edit::Strength(before.strength),
                        other => other,
                    };
                    let _ = nightlight::apply(&Real, undo);
                }
                current();
                return Err(why);
            }
        }
    }
    current();
    night.map_or_else(state, view)
}

/// `night.toggle`, and the shortcut and the menu.
pub(super) fn toggle() -> Result<Value, String> {
    let on = nightlight::require(&Real)?.on;
    let night = nightlight::apply(&Real, Edit::On(!on));
    current();
    view(night?)
}

/// `night.schedule`. The hours Windows keeps stay as they are unless some are given.
pub(super) fn schedule(mode: Mode, hours: Option<(u32, u32)>) -> Result<Value, String> {
    let now = nightlight::require(&Real)?.schedule;
    let (start, end) = hours.unwrap_or((now.start, now.end));
    let night = nightlight::apply(&Real, Edit::Schedule(NightSchedule { mode, start, end }));
    current();
    view(night?)
}

/// `power.screen_off`.
pub(super) fn screen_off() -> Result<Value, String> {
    Ok(json!(power::read()?))
}

/// `power.set_screen_off`.
pub(super) fn set_screen_off(plugged_in: Option<u32>, on_battery: Option<u32>) -> Result<Value, String> {
    Ok(json!(power::write(plugged_in, on_battery)?))
}
