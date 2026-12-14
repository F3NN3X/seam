//! Brightness by time of day, on the tray thread: the minute tick and the resume, which decide what is due.
//! Every read and write of a screen is the DDC worker's.

use super::*;
use seam::display::schedule::{Run, Ticks};
use seam::safe::{self, Auto};
use std::sync::atomic::Ordering;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// How long after a resume (or the start) the screens get their level: they answer DDC/CI slowly at first.
const APPLY_AFTER_MS: u32 = 8_000;

/// A nudge past the minute, so the tick lands in the minute it is for.
const PAST_THE_MINUTE_MS: u32 = 50;

/// The last minute the tick looked at.
static TICKS: Mutex<Ticks> = Mutex::new(Ticks::new());

/// (day of the month, minutes since midnight, milliseconds into the minute), local time.
pub(super) fn now() -> (u32, u32, u32) {
    let t = unsafe { GetLocalTime() };
    (
        u32::from(t.wDay),
        u32::from(t.wHour) * 60 + u32::from(t.wMinute),
        u32::from(t.wSecond) * 1000 + u32::from(t.wMilliseconds),
    )
}

/// The next tick, on the minute.
fn arm_tick(app: &App) {
    let into = now().2;
    unsafe { SetTimer(Some(app.hwnd), TIMER_SCHEDULE, 60_000 - into + PAST_THE_MINUTE_MS, None) };
}

/// Start ticking, and put the screens at the level for now once they answer.
pub(super) fn start(app: &App) {
    arm_tick(app);
    apply_later(app);
}

/// After a resume, or the start: wait for the screens, then apply.
pub(super) fn apply_later(app: &App) {
    if safe::stopped(Auto::Schedule) {
        return;
    }
    unsafe { SetTimer(Some(app.hwnd), TIMER_SCHEDULE_APPLY, APPLY_AFTER_MS, None) };
}

fn ask(app: &App, (glide, level, minute): (bool, u32, u32), retry: bool) {
    let (reply, _) = std::sync::mpsc::channel();
    // A refusal before the worker took it is a worker that couldn't start, which it logs.
    let _ = ddc::ask(app, ddc::Work::Schedule { glide, level, minute, retry }, reply);
}

/// The minute tick: a step that begins sets every screen, and between two steps of a smooth schedule the
/// screens glide.
pub(super) fn tick(app: &mut App) {
    arm_tick(app);
    // The ticks go on, to be looked at again once safe mode is left.
    if safe::stopped(Auto::Schedule) {
        return;
    }
    theme::tick(app);
    let (day, minute, _) = now();
    let Some(prev) = TICKS.lock().unwrap_or_else(|e| e.into_inner()).next(day, minute) else { return };
    // A step that didn't reach every screen at its own tick is asked again at this one, while it is
    // still the step in force.
    let retry = ddc::SCHEDULE_RETRY.swap(false, Ordering::Relaxed);
    match app.cfg.brightness_schedule.run(prev, minute) {
        Run::Idle if retry => apply_at(app, minute, true),
        Run::Idle => {}
        Run::Follow(level) => ask(app, (false, level, minute), false),
        Run::Glide(level) => ask(app, (true, level, minute), false),
    }
}

/// The level for `minute`, to every screen, when the schedule is on.
fn apply_at(app: &App, minute: u32, retry: bool) {
    let schedule = &app.cfg.brightness_schedule;
    if let Some(level) = schedule.target(minute).filter(|_| schedule.on) {
        ask(app, (false, level, minute), retry);
    }
}

/// `apply_now` when the screens answer after a start or a resume, which is the schedule's own and
/// not a hand's.
pub(super) fn apply_due(app: &mut App) {
    if !safe::stopped(Auto::Schedule) {
        apply_now(app);
        theme::resume(app);
    }
}

/// Every screen goes to the level for now, whatever a hand changed: the schedule was turned on, or the PC
/// woke. Steps missed in between aren't replayed.
pub(super) fn apply_now(app: &App) {
    apply_at(app, now().1, false);
}
