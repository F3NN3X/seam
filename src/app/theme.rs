//! Windows' light and dark mode by time of day or with Night light, on the tray thread: the minute tick and
//! the resume ask what is due, and a short thread reads Night light, writes the registry and tells Windows,
//! so neither the registry nor the broadcast holds up the mouse hook.

use super::*;
use seam::display::nightlight;
use seam::display::nightlight_reg::Real as NightLight;
use seam::display::theme::{self, Mode, Part, Switch, ThemeSchedule, ThemeState};
use seam::display::theme_reg::Real;
use seam::safe::{self, Auto};
use seam::winver;

/// The look the last tick wanted. One job at a time: the job holds it from the Night light read to the write.
static SWITCH: Mutex<Switch> = Mutex::new(Switch::new());

/// Whether the schedule is in a state to change anything: safe mode, Seam paused or stepped aside for a game, and
/// a contrast theme in use all leave Windows as it is.
fn held() -> bool {
    safe::stopped(Auto::Schedule) || standby::reason().is_some() || winver::high_contrast()
}

/// The minute tick: the look changes when the one wanted did.
pub(super) fn tick(app: &App) {
    run(app, false);
}

/// The schedule was turned on or changed, or the PC woke: the look for now, whatever a hand changed.
pub(super) fn apply_now(app: &App) {
    run(app, true);
}

fn run(app: &App, force: bool) {
    let schedule = app.cfg.theme_schedule;
    if schedule.mode == Mode::Off || held() {
        return;
    }
    let minute = schedule::now().1;
    let job = move || job(schedule, minute, force);
    if let Err(e) = std::thread::Builder::new().name("seam-theme".into()).spawn(job) {
        log::info!("light and dark mode: couldn't start a thread: {e}");
    }
}

fn job(schedule: ThemeSchedule, minute: u32, force: bool) {
    let mut switch = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    let night_on = (schedule.mode == Mode::NightLight).then(|| nightlight::read(&NightLight).map(|n| n.on)).flatten();
    let want = schedule.wanted(night_on, minute);
    let due = if force { switch.now(want) } else { switch.due(want) };
    let Some(look) = due else { return };
    match theme::apply(&Real, schedule.change, look) {
        Ok(theme::Applied::Changed) => log::info!("light and dark mode: {look:?}"),
        Ok(theme::Applied::Already) => {}
        Err(why) => log::info!("light and dark mode: {why}"),
    }
}

/// `state.theme`: what Windows has and the next switch, while the schedule is on.
pub(super) fn state(app: &App) -> Option<ThemeState> {
    let schedule = app.cfg.theme_schedule;
    (schedule.mode != Mode::Off).then(|| ThemeState {
        apps: theme::read(&Real, Part::Apps),
        system: theme::read(&Real, Part::System),
        contrast: winver::high_contrast(),
        next: schedule.next(schedule::now().1),
    })
}

/// Whether a change of config needs the look set at once: the schedule is on, and it isn't what it was.
pub(super) fn changed(was: &ThemeSchedule, now: &ThemeSchedule) -> bool {
    was != now && now.mode != Mode::Off
}
