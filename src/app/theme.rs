//! Windows' light and dark mode by time of day or with Night light, on the tray thread: the minute tick and
//! the resume ask what is due, and a short thread reads Night light, writes the registry and tells Windows,
//! so neither the registry nor the broadcast holds up the mouse hook.

use super::*;
use seam::display::marker;
use seam::display::nightlight;
use seam::display::nightlight_reg::Real as NightLight;
use seam::display::theme::{self, Look, Mode, Part, Switch, ThemeSchedule, ThemeState};
use seam::display::theme_reg::Real;
use seam::safe::{self, Auto};
use seam::winver;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// The look the last tick wanted. One job at a time: the job holds it from the Night light read to the write.
static SWITCH: Mutex<Switch> = Mutex::new(Switch::new());

/// Whether `SWITCH` was given the look an earlier run applied.
static RESTORED: AtomicBool = AtomicBool::new(false);

/// The last try failed, and the log says so.
static FAILING: AtomicBool = AtomicBool::new(false);

/// What Windows had for apps and system after the last job or colour change, so a snapshot reads no registry.
static LOOKS: Mutex<(Option<Look>, Option<Look>)> = Mutex::new((None, None));

/// Whether the schedule is in a state to change anything: safe mode, Seam paused or stepped aside for a game, and
/// a contrast theme in use all leave Windows as it is.
fn held() -> bool {
    safe::stopped(Auto::Schedule) || standby::reason().is_some() || winver::high_contrast()
}

/// The look an earlier run applied, kept beside the other files of this PC.
fn saved_path() -> std::path::PathBuf {
    marker::beside("theme.json")
}

/// The look an earlier run applied, and the schedule it came from.
#[derive(Serialize, Deserialize)]
struct Saved {
    look: Look,
    schedule: ThemeSchedule,
}

/// The look applied before, when the same schedule applied it: one from another schedule, or a file that is
/// missing or unreadable, says nothing.
fn saved(schedule: &ThemeSchedule) -> Option<Look> {
    let saved: Saved = serde_json::from_slice(&std::fs::read(saved_path()).ok()?).ok()?;
    (saved.schedule == *schedule).then_some(saved.look)
}

fn save(look: Look, schedule: ThemeSchedule) {
    let text = serde_json::to_string(&Saved { look, schedule }).unwrap_or_default();
    if let Err(why) = marker::write_text(&saved_path(), &text) {
        log::info!("light and dark mode: couldn't note the look: {why}");
    }
}

/// Read what Windows has for the two parts, for `state`.
pub(super) fn refresh_looks() {
    let looks = (theme::read(&Real, Part::Apps), theme::read(&Real, Part::System));
    *LOOKS.lock().unwrap_or_else(|e| e.into_inner()) = looks;
}

/// The minute tick: the look changes when the one wanted did, and the page hears of the next switch.
pub(super) fn tick(app: &mut App) {
    if app.cfg.theme_schedule.mode == Mode::Off {
        return;
    }
    run(app, false);
    publish(app);
}

/// The PC woke or Seam started: the look changes if the one wanted is not the one applied last, so a look
/// chosen by hand since stays.
pub(super) fn resume(app: &mut App) {
    run(app, false);
    publish(app);
}

/// The schedule was turned on or changed: the look for now, whatever a hand changed.
pub(super) fn apply_now(app: &App) {
    run(app, true);
}

fn run(app: &App, force: bool) {
    let schedule = app.cfg.theme_schedule;
    if schedule.mode == Mode::Off {
        return;
    }
    let (held, minute) = (held(), schedule::now().1);
    let job = move || job(schedule, minute, force, held);
    if let Err(e) = std::thread::Builder::new().name("seam-theme".into()).spawn(job) {
        log::info!("light and dark mode: couldn't start a thread: {e}");
    }
}

fn job(schedule: ThemeSchedule, minute: u32, force: bool, held: bool) {
    refresh_looks();
    set(schedule, minute, force, held);
    refresh_looks();
}

/// Decide the look and set it, with the switch held the whole time.
fn set(schedule: ThemeSchedule, minute: u32, force: bool, held: bool) {
    let mut switch = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    if !RESTORED.swap(true, Ordering::SeqCst) {
        switch.restore(saved(&schedule));
    }
    if held {
        // A forced look that waits is set by the first tick after.
        if force {
            switch.forget();
        }
        return;
    }
    let night_on = (schedule.mode == Mode::NightLight).then(|| nightlight::read(&NightLight).map(|n| n.on)).flatten();
    let want = schedule.wanted(night_on, minute);
    let due = if force { switch.now(want) } else { switch.due(want) };
    let Some(look) = due else { return };
    match theme::apply(&Real, schedule.change, look) {
        Ok(applied) => {
            if applied == theme::Applied::Changed {
                log::info!("light and dark mode: {look:?}");
            }
            save(look, schedule);
            FAILING.store(false, Ordering::SeqCst);
        }
        Err(why) => {
            // Tried again every minute, so said once until it works.
            if !FAILING.swap(true, Ordering::SeqCst) {
                log::info!("light and dark mode: {why}");
            }
            switch.forget();
        }
    }
}

/// `state.theme`: what Windows has and the next switch, while the schedule is on.
pub(super) fn state(app: &App) -> Option<ThemeState> {
    let schedule = app.cfg.theme_schedule;
    let (apps, system) = *LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    (schedule.mode != Mode::Off).then(|| ThemeState {
        apps,
        system,
        contrast: winver::high_contrast(),
        next: schedule.next(schedule::now().1),
    })
}
