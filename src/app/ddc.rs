//! Brightness and DDC/CI. A call to a screen takes 50 to 200 ms, and listing its codes seconds, and
//! the tray thread runs the mouse hook, so one worker makes every call, a request at a time, and
//! the command is answered when it is done.
//!
//! A slider sends many values a second. The worker takes what has queued while it was busy and
//! drops every value another one has replaced, so only the latest goes to the screen.

use super::*;
use seam::display::brightness::{Engine, Screens};
use seam::display::nightlight::Mode;
use seam::display::schedule::{Holds, clock};
use seam::display::vcp::{self, POWER_ON, SYSTEM_CODES, VCP_INPUT, VCP_POWER};
use seam::display::{
    BrightnessState, BrightnessView, CapsView, ControlView, PrefsChange, ScreenPrefs, ValuesView, ddc, identity,
    next_input,
};
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::Receiver;

/// What the worker is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Work {
    Get,
    Set {
        id: Option<String>,
        level: u32,
    },
    Step {
        up: bool,
        step: u32,
    },
    Caps {
        id: String,
        refresh: bool,
    },
    Values {
        id: String,
        all: bool,
    },
    Code {
        id: String,
        code: u8,
        value: u32,
    },
    /// The screen goes to the other input of its pair.
    SwitchInput {
        id: String,
        /// From a shortcut or the tray menu, which have no one to answer: a failure is shown in a balloon.
        announce: bool,
    },
    /// What brightness by time of day does at this minute: every screen goes to `level` (a step begins), or
    /// the screens that no hand holds glide to it.
    Schedule {
        glide: bool,
        level: u32,
        minute: u32,
        /// The second try of a step that didn't reach every screen.
        retry: bool,
    },
    NightState,
    NightSet {
        on: Option<bool>,
        strength: Option<u32>,
    },
    NightToggle {
        /// From a shortcut or the tray menu: a failure is shown in a balloon.
        announce: bool,
    },
    NightSchedule {
        mode: Mode,
        hours: Option<(u32, u32)>,
    },
    ScreenOff,
    SetScreenOff {
        plugged_in: Option<u32>,
        on_battery: Option<u32>,
    },
}

/// The screens when a request was made: every id (those in use first), and what Seam keeps for
/// each screen by key.
#[derive(Clone)]
struct Ctx {
    ids: Vec<String>,
    by_key: BTreeMap<String, ScreenPrefs>,
}

impl Ctx {
    /// What Seam keeps for each screen, by id.
    fn screens(&self) -> (Screens, BTreeMap<String, String>) {
        let keys = identity::keys_of(self.ids.iter().map(String::as_str));
        let screens = keys.iter().map(|(id, key)| (id.clone(), self.by_key.get(key).cloned().unwrap_or_default()));
        (screens.collect(), keys)
    }
}

struct Job {
    work: Work,
    ctx: Ctx,
    reply: Sender<Reply>,
}

/// A request that is done, for the tray thread to answer. A list of codes it read is kept in the
/// config first.
struct Finished {
    reply: Sender<Reply>,
    result: Reply,
    caps: Option<(String, BTreeMap<u8, Vec<u8>>)>,
    /// A failure the tray tells the user of, with this title.
    announce: Option<&'static str>,
}

static WORKER: OnceLock<Sender<Job>> = OnceLock::new();
static FINISHED: Mutex<Vec<Finished>> = Mutex::new(Vec::new());

fn finished_queue() -> std::sync::MutexGuard<'static, Vec<Finished>> {
    FINISHED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Which jobs a later one replaces: a value for the same screen (or for every screen) and code. A
/// step is relative, so it is never dropped.
fn superseded(work: &[&Work]) -> Vec<bool> {
    let replaces = |later: &Work, earlier: &Work| match (earlier, later) {
        (Work::Set { id: Some(a), .. }, Work::Set { id: Some(b), .. }) => a == b,
        (Work::Set { .. }, Work::Set { id: None, .. }) => true,
        (Work::Code { id: a, code: x, .. }, Work::Code { id: b, code: y, .. }) => a == b && x == y,
        _ => false,
    };
    (0..work.len()).map(|i| work[i + 1..].iter().any(|later| replaces(later, work[i]))).collect()
}

/// Steps that follow each other become one, with their net change: a held key queues many, and
/// they would go on running after it is let go. Every step but the last of a run is dropped.
fn merge_steps(batch: &mut [Work]) -> Vec<bool> {
    let mut dropped = vec![false; batch.len()];
    let mut i = 0;
    while i < batch.len() {
        let mut end = i;
        let mut net = 0i64;
        while let Some(Work::Step { up, step }) = batch.get(end) {
            net += if *up { i64::from(*step) } else { -i64::from(*step) };
            end += 1;
        }
        if end - i > 1 {
            dropped[i..end - 1].fill(true);
            batch[end - 1] = Work::Step { up: net >= 0, step: net.unsigned_abs().min(100) as u32 };
        }
        i = end.max(i + 1);
    }
    dropped
}

/// The worker: waits for a request, takes the ones queued behind it, and does them in turn.
fn run(owner: isize, queue: Receiver<Job>) {
    let mut engine = Engine::default();
    // Screens that answered a request for their codes with none: not asked again until told to.
    let mut no_codes = BTreeSet::new();
    let mut holds = Holds::default();
    while let Ok(first) = queue.recv() {
        let mut batch = vec![first];
        batch.extend(queue.try_iter());
        let mut works: Vec<Work> = batch.iter().map(|job| job.work.clone()).collect();
        let merged = merge_steps(&mut works);
        for (job, work) in batch.iter_mut().zip(&works) {
            job.work.clone_from(work);
        }
        let stale = superseded(&works.iter().collect::<Vec<_>>());
        let stale = stale.into_iter().zip(merged).map(|(a, b)| a || b);
        for (job, stale) in batch.into_iter().zip(stale) {
            let done = if stale {
                log::info!("ddc: {:?}: dropped, a newer one replaced it", job.work);
                Finished {
                    reply: job.reply,
                    result: Ok(json!({ "ok": true, "superseded": true })),
                    caps: None,
                    announce: None,
                }
            } else {
                work(&mut engine, &mut no_codes, &mut holds, job)
            };
            finished_queue().push(done);
            unsafe {
                let _ = PostMessageW(Some(HWND(owner as *mut _)), WM_APP_DDC, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn failed(reply: Sender<Reply>, why: impl Into<String>) -> Finished {
    let why = why.into();
    log::info!("ddc: {why}");
    Finished { reply, result: refused(why), caps: None, announce: None }
}

/// Do one request.
fn work(engine: &mut Engine, no_codes: &mut BTreeSet<String>, holds: &mut Holds, job: Job) -> Finished {
    let what = matches!(
        job.work,
        Work::Set { .. }
            | Work::Step { .. }
            | Work::Code { .. }
            | Work::SwitchInput { .. }
            | Work::NightSet { .. }
            | Work::NightToggle { .. }
            | Work::NightSchedule { .. }
            | Work::SetScreenOff { .. }
    )
    .then(|| format!("{:?}", job.work));
    let announce = match job.work {
        Work::SwitchInput { announce: true, .. } => Some("Input not switched"),
        Work::NightToggle { announce: true } => Some("Night light not changed"),
        _ => None,
    };
    let mut done = do_work(engine, no_codes, holds, job);
    if done.result.is_err() {
        done.announce = announce;
    }
    if let Some(what) = what {
        let how = match &done.result {
            Ok(_) => "done".to_string(),
            Err(e) => format!("refused, {}", e.message),
        };
        log::info!("ddc: {what}: {how}");
    }
    done
}

fn do_work(engine: &mut Engine, no_codes: &mut BTreeSet<String>, holds: &mut Holds, job: Job) -> Finished {
    let Job { work, ctx, reply } = job;
    let (screens, keys) = ctx.screens();
    let prefs = |id: &str| screens.get(id).cloned();
    let done = |result: Result<Value, String>| match result {
        Ok(value) => Finished { reply: reply.clone(), result: Ok(value), caps: None, announce: None },
        Err(why) => failed(reply.clone(), why),
    };
    let state = |views| Ok(json!(BrightnessState { screens: views }));
    match work {
        Work::Get => done(state(engine.read(&ctx.ids, &screens))),
        Work::Set { id, level } => {
            let set = engine.set(&ctx.ids, &screens, id.as_deref(), level);
            if let Ok(views) = &set {
                hold_by_hand(holds, views, id.as_deref());
            }
            done(set.and_then(state))
        }
        Work::Step { up, step } => {
            let stepped = engine.step(&ctx.ids, &screens, up, step);
            if let Ok(views) = &stepped {
                hold_by_hand(holds, views, None);
            }
            done(stepped.and_then(state))
        }
        Work::Schedule { glide, level, minute, retry } => {
            let run = (glide, level, minute, retry);
            done(scheduled(engine, holds, (&ctx.ids, &screens), run).map(|()| json!({ "ok": true })))
        }
        Work::NightState => done(night::state()),
        Work::NightSet { on, strength } => done(night::set(on, strength)),
        Work::NightToggle { .. } => done(night::toggle()),
        Work::NightSchedule { mode, hours } => done(night::schedule(mode, hours)),
        Work::ScreenOff => done(night::screen_off()),
        Work::SetScreenOff { plugged_in, on_battery } => done(night::set_screen_off(plugged_in, on_battery)),
        Work::Caps { id, refresh } => {
            let Some(prefs) = prefs(&id) else { return failed(reply, NOT_CONNECTED) };
            // Reading takes seconds, so what was read is kept until it is asked for again.
            if !refresh && (!prefs.caps.is_empty() || no_codes.contains(&id)) {
                return done(Ok(json!(CapsView { id, answers: !prefs.blocked, caps: prefs.caps })));
            }
            // A list that failed to read doesn't replace the one kept.
            let (answers, caps, kept) = match ddc::caps(&id, &prefs) {
                Ok(caps) => {
                    no_codes.remove(&id);
                    (true, caps.clone(), Some((keys[&id].clone(), caps)))
                }
                Err(ddc::DdcError::NoCaps) => {
                    no_codes.insert(id.clone());
                    (true, prefs.caps.clone(), None)
                }
                Err(ddc::DdcError::NoReply | ddc::DdcError::Refused) => (true, prefs.caps.clone(), None),
                Err(_) => (false, prefs.caps.clone(), None),
            };
            Finished { reply, result: Ok(json!(CapsView { id, answers, caps })), caps: kept, announce: None }
        }
        Work::Values { id, all } => {
            let Some(prefs) = prefs(&id) else { return failed(reply, NOT_CONNECTED) };
            let codes = vcp::shown_codes(&prefs.caps, &prefs.extra_codes, prefs.brightness_code(), all);
            done(ddc::values(&id, &prefs, &codes).map_err(|e| e.to_string()).map(|read| {
                let values = read
                    .into_iter()
                    .map(|(code, r)| ControlView {
                        code,
                        current: r.map(|v| v.0),
                        max: r.map(|v| v.1),
                        values: prefs.caps.get(&code).cloned().unwrap_or_default(),
                    })
                    .collect();
                json!(ValuesView { id: id.clone(), values })
            }))
        }
        Work::Code { id, code, value } => {
            let Some(prefs) = prefs(&id) else { return failed(reply, NOT_CONNECTED) };
            done(set_code(&id, &prefs, code, value).map(|()| json!({ "ok": true })))
        }
        Work::SwitchInput { id, .. } => {
            let Some(prefs) = prefs(&id) else { return failed(reply, NOT_CONNECTED) };
            done(switch_input(&id, &keys[&id], &prefs))
        }
    }
}

/// Seam changed these screens' brightness outside the schedule, one screen or every one: the schedule leaves
/// them alone until its next step.
fn hold_by_hand(holds: &mut Holds, views: &[BrightnessView], only: Option<&str>) {
    for view in views.iter().filter(|v| v.level.is_some() && only.is_none_or(|id| id == v.id)) {
        holds.hold(&view.id);
    }
}

/// A step that didn't reach every screen (one asleep or busy) is asked again at the next tick, once.
pub(super) static SCHEDULE_RETRY: AtomicBool = AtomicBool::new(false);

/// Do what the schedule decided at `minute`. A step sets every screen and clears the holds. Between two
/// steps the screens are read, one a hand changed on the monitor is held, and the rest that have moved are
/// set; a glide to the level every screen already has reads nothing. A screen without brightness isn't
/// asked. `retry` is the second try of a step, which isn't tried a third time: it goes as a glide does, so
/// only the screens that missed the step are set and what a hand changed since stays held.
fn scheduled(
    engine: &mut Engine,
    holds: &mut Holds,
    (ids, screens): (&[String], &Screens),
    (glide, level, minute, retry): (bool, u32, u32, bool),
) -> Result<(), String> {
    // What a screen reads back after `level` was sent to it, which a narrow brightness range changes.
    let round = |id: &str, pct: u32| {
        let range = screens.get(id).map(|p| p.range).unwrap_or_default();
        range.to_slider(range.to_hw(pct))
    };
    let how = match (glide, retry) {
        (true, _) => "glide",
        (false, true) => "step again",
        (false, false) => "step",
    };
    let mut failed = false;
    let (set, levels) = if glide || retry {
        if !holds.moving(level) {
            return Ok(());
        }
        let read = engine.read(ids, screens);
        let levels: Vec<(String, u32)> = read.iter().filter_map(|v| Some((v.id.clone(), v.level?))).collect();
        let mut set = Vec::new();
        for id in holds.glide(level, &levels, round) {
            match engine.set(ids, screens, Some(&id), level) {
                Ok(_) => set.push(id),
                Err(why) => {
                    failed = true;
                    log::info!("schedule: {} {how} to {level}%: {id}: {why}", clock(minute));
                }
            }
        }
        (set, levels)
    } else {
        holds.follow();
        match engine.set(ids, screens, None, level) {
            Ok(views) => {
                let with_level = views.iter().filter(|v| v.level.is_some());
                failed = with_level.clone().any(|v| v.level != Some(level));
                let set: Vec<String> = views.iter().filter(|v| v.level == Some(level)).map(|v| v.id.clone()).collect();
                if failed {
                    log::info!("schedule: {} {how} to {level}%: not every screen took it", clock(minute));
                }
                let levels = views.iter().filter_map(|v| Some((v.id.clone(), v.level?))).collect();
                (set, levels)
            }
            Err(why) => {
                SCHEDULE_RETRY.store(!retry, Ordering::Relaxed);
                log::info!("schedule: {} {how} to {level}%: {why}", clock(minute));
                return Err(why);
            }
        }
    };
    for id in &set {
        holds.sent(id, round(id, level));
    }
    if holds.plateau(ids, &levels, failed) {
        holds.reached(level);
    }
    if !glide {
        SCHEDULE_RETRY.store(failed && !retry, Ordering::Relaxed);
    }
    if !set.is_empty() {
        log::info!("schedule: {} {how}, {level}% on {}", clock(minute), set.join(", "));
    }
    Ok(())
}

/// Read the input the screen shows and send the other one of its pair. A failed read goes to the
/// first. The screen may drop out of Windows once it shows another input, so the log says which
/// screen it was, to line up with the desk change that follows.
fn switch_input(id: &str, key: &str, prefs: &ScreenPrefs) -> Result<Value, String> {
    let pair = prefs.inputs.ok_or("That screen has no pair of inputs")?;
    prefs.check_inputs(pair)?;
    let shown = ddc::values(id, prefs, &[VCP_INPUT]).ok().and_then(|read| read.first().and_then(|(_, v)| *v));
    let to = next_input(pair, shown.map(|(current, _)| current));
    let result = set_code(id, prefs, VCP_INPUT, u32::from(to));
    let name = vcp::value_name(VCP_INPUT, to);
    log::info!("input: screen {key} ({id}), showed {:?}, going to {to:#04x} {name}: {result:?}", shown.map(|v| v.0));
    result?;
    Ok(json!({ "ok": true, "input": to, "name": name }))
}

/// A connected screen that keeps a pair of inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Paired {
    pub id: String,
    /// What its settings are kept under.
    pub key: String,
    /// Line Up number, from 1.
    pub number: usize,
    pub name: String,
    pub hotkey: Option<String>,
}

impl Paired {
    /// "Screen 1, PG32UCDM", as the tray menu lists it.
    pub fn label(&self) -> String {
        match self.name.trim() {
            "" => format!("Screen {}", self.number),
            name => format!("Screen {}, {name}", self.number),
        }
    }
}

/// The screens in `screens` (id and name, in Line Up order) that keep a pair, most `INPUT_KEYS`.
fn paired_of(
    screens: &[(&str, &str)],
    keys: &BTreeMap<String, String>,
    kept: &BTreeMap<String, ScreenPrefs>,
) -> Vec<Paired> {
    let paired = screens.iter().enumerate().filter_map(|(i, (id, name))| {
        let key = keys.get(*id)?;
        let prefs = kept.get(key).filter(|p| p.inputs.is_some())?;
        let (id, key, name) = (id.to_string(), key.clone(), name.to_string());
        Some(Paired { id, key, number: i + 1, name, hotkey: prefs.input_hotkey.clone() })
    });
    paired.take(INPUT_KEYS).collect()
}

/// The connected screens that keep a pair of inputs, for their shortcuts and the tray menu.
pub(super) fn paired_screens(app: &App) -> Vec<Paired> {
    if !app.cfg.screens.values().any(|p| p.inputs.is_some()) {
        return Vec::new();
    }
    // The same screens the worker keys by, so twins are numbered alike.
    let ids = app.mons.iter().map(|m| m.id.as_str()).chain(app.inactive.iter().map(|s| s.id.as_str()));
    let keys = identity::keys_of(ids);
    let screens: Vec<(&str, &str)> = app.mons.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    paired_of(&screens, &keys, &app.cfg.screens)
}

/// Whether a shortcut id is one of the screens' input keys, which sit above the workspaces'.
pub(super) fn is_input_key(id: i32) -> bool {
    (HOTKEY_INPUT..HOTKEY_INPUT + INPUT_KEYS as i32).contains(&id)
}

/// Whether a shortcut id is one of the workspaces', which run up to the screens' input keys.
pub(super) fn is_workspace_key(id: i32) -> bool {
    (HOTKEY_WORKSPACE..HOTKEY_INPUT).contains(&id)
}

/// Whether a menu id is one of the workspaces', which run up to the Switch input items.
pub(super) fn is_workspace_menu(id: usize) -> bool {
    (ID_WORKSPACE..ID_INPUT).contains(&id)
}

/// Whether a menu id is one of the Switch input items.
pub(super) fn is_input_menu(id: usize) -> bool {
    (ID_INPUT..ID_INPUT + INPUT_KEYS).contains(&id)
}

/// "Switch input", from a shortcut or the tray menu: the screen with this key goes to the other
/// input of its pair, asked for off the tray thread and not answered to anyone.
pub(super) fn switch_from_key(app: &mut App, key: &str) {
    let Some(screen) = paired_screens(app).into_iter().find(|s| s.key == key) else { return };
    let (reply, _) = std::sync::mpsc::channel();
    // A refusal before the worker took it (busy, not connected) says why too.
    if let Some(Err(e)) = ask(app, Work::SwitchInput { id: screen.id, announce: true }, reply) {
        notify(app, "Input not switched", &e.message, BalloonAction::None);
    }
}

/// "Turn Night light on or off", from a shortcut or the tray menu: asked for off the tray thread and not
/// answered to anyone, so a failure is shown in a balloon.
pub(super) fn night_from_key(app: &mut App) {
    let (reply, _) = std::sync::mpsc::channel();
    // A refusal before the worker took it says why too.
    if let Some(Err(e)) = ask(app, Work::NightToggle { announce: true }, reply) {
        notify(app, "Night light not changed", &e.message, BalloonAction::None);
    }
}

const NOT_CONNECTED: &str = "That screen isn't connected";

/// Send one code. A setting with a list takes one of its values, any other a %.
fn set_code(id: &str, prefs: &ScreenPrefs, code: u8, value: u32) -> Result<(), String> {
    if SYSTEM_CODES.contains(&code) {
        return Err("Seam doesn't send that code".into());
    }
    // Any power value but on would put the screen to sleep in a way only its own button undoes.
    if code == VCP_POWER {
        if value != POWER_ON || !prefs.allows(code, value) {
            return Err("Seam only sends power to wake a screen that lists it".into());
        }
        return Ok(ddc::set_value(id, prefs, code, value)?);
    }
    if prefs.discrete(code) {
        if !prefs.allows(code, value) {
            return Err("The screen doesn't list that value for this setting".into());
        }
        return Ok(ddc::set_value(id, prefs, code, value)?);
    }
    if value > 100 {
        return Err("This setting takes a value from 0 to 100".into());
    }
    Ok(ddc::set_percent(id, prefs, code, value)?)
}

/// Queue a request for the worker. `None` when it took it and will answer.
pub(super) fn ask(app: &App, work: Work, reply: Sender<Reply>) -> Option<Reply> {
    Asker::of(app).send(work, reply)
}

/// How long a thread off the tray's waits for the worker's answer.
const ANSWER_WAITS: Duration = Duration::from_secs(20);

/// What asking the worker needs of the tray, taken when it is made, so a thread off the tray's
/// can ask too: the screens then, and the window the worker tells it is done.
#[derive(Clone)]
pub(super) struct Asker {
    ctx: Ctx,
    owner: isize,
}

impl Asker {
    pub(super) fn of(app: &App) -> Asker {
        let ctx = Ctx {
            ids: app.mons.iter().map(|m| m.id.clone()).chain(app.inactive.iter().map(|s| s.id.clone())).collect(),
            by_key: app.cfg.screens.clone(),
        };
        Asker { ctx, owner: app.hwnd.0 as isize }
    }

    /// One that knows no screens and posts to no window, for a test of what is built around it.
    #[cfg(test)]
    pub(in crate::app) fn idle() -> Asker {
        Asker { ctx: Ctx { ids: Vec::new(), by_key: BTreeMap::new() }, owner: 0 }
    }

    /// The tray's window, which a thread posts to when it is done.
    pub(super) fn owner(&self) -> isize {
        self.owner
    }

    /// Queue a request. `None` when the worker took it and will answer.
    fn send(&self, work: Work, reply: Sender<Reply>) -> Option<Reply> {
        if matches!(work, Work::Set { .. } | Work::Step { .. } | Work::Code { .. } | Work::SwitchInput { .. }) {
            log::info!("ddc: asked {work:?}");
        }
        let owner = self.owner;
        let queue = WORKER.get_or_init(|| {
            let (queue, jobs) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new().name("seam-ddc".into()).spawn(move || run(owner, jobs));
            queue
        });
        let job = Job { work, ctx: self.ctx.clone(), reply };
        queue.send(job).is_err().then(|| busy("Couldn't start asking the screens"))
    }

    /// Ask and wait for the answer, which the tray thread hands over, never past `until`. Never on
    /// the tray thread.
    pub(super) fn ask(&self, work: Work, until: Option<Instant>) -> Reply {
        let (reply, answer) = std::sync::mpsc::channel();
        if let Some(refusal) = self.send(work, reply) {
            return refusal;
        }
        let waits =
            until.map_or(ANSWER_WAITS, |until| until.saturating_duration_since(Instant::now()).min(ANSWER_WAITS));
        answer.recv_timeout(waits).unwrap_or_else(|_| busy("The screens didn't answer in time"))
    }
}

/// A worker finished requests: keep the codes it read, and answer them.
pub(super) fn finished(app: &mut App) {
    let done = std::mem::take(&mut *finished_queue());
    for Finished { reply, result, caps, announce } in done {
        if let (Some(title), Err(e)) = (announce, &result) {
            notify(app, title, &e.message, BalloonAction::None);
        }
        if let Some((key, caps)) = caps
            && app.cfg.screens.get(&key).is_none_or(|p| p.caps != caps)
        {
            app.cfg.screens.entry(key).or_default().caps = caps;
            app.cfg.repair_screens();
            persist(app);
            publish(app);
        }
        let _ = reply.send(result);
    }
}

/// `screen.prefs`: change what Seam keeps for a screen.
pub(super) fn set_prefs(app: &mut App, key: String, change: &PrefsChange) -> Reply {
    let mut prefs = app.cfg.screens.get(&key).cloned().unwrap_or_default();
    // A pair is of inputs the screen lists, which Seam knows from the list it kept.
    if let Some(Some(pair)) = change.inputs
        && let Err(why) = prefs.check_inputs(pair)
    {
        return refused(why);
    }
    change.apply(&mut prefs);
    log::info!("screen {key}: settings changed");
    app.cfg.screens.insert(key, prefs);
    app.cfg.repair_screens();
    persist(app);
    // A shortcut for a screen's inputs comes and goes with them.
    apply_hotkeys(app);
    publish(app);
    Ok(json!({ "ok": true }))
}

/// The worker answered, or a screen's veil changed.
pub(super) fn answered(app: &mut App) {
    finished(app);
    seam::display::veil::sync(&app.mons);
}

/// Notches the wheel over the tray icon turned that the screens haven't been asked for yet, raising as positive.
static WHEEL_NOTCHES: AtomicI32 = AtomicI32::new(0);
/// The timer that asks for them is running.
static WHEEL_TIMED: AtomicBool = AtomicBool::new(false);
/// How long the wheel's notches add up before the screens are asked, so a fast wheel is one request.
const WHEEL_GAP_MS: u32 = 100;

/// The wheel over the tray icon turned `notches`: keep them, and have a timer ask for them in a moment.
pub(super) fn wheel_turned(hwnd: HWND, notches: i32) {
    WHEEL_NOTCHES.fetch_add(notches, Ordering::SeqCst);
    if !WHEEL_TIMED.swap(true, Ordering::SeqCst) {
        unsafe {
            SetTimer(Some(hwnd), TIMER_TRAY_WHEEL, WHEEL_GAP_MS, None);
        }
    }
}

/// What the screens show, in %: the average of those with a level.
fn shown_level(views: &[BrightnessView]) -> Option<u32> {
    let levels: Vec<u32> = views.iter().filter_map(|v| v.level).collect();
    let count = u32::try_from(levels.len()).ok().filter(|n| *n > 0)?;
    Some((levels.iter().sum::<u32>() + count / 2) / count)
}

/// The wheel's notches have added up: step brightness by the step of the keys for each, off the tray thread,
/// and tell the tray the level when the screens answer.
pub(super) fn wheel_due(app: &mut App) {
    WHEEL_TIMED.store(false, Ordering::SeqCst);
    let net = WHEEL_NOTCHES.swap(0, Ordering::SeqCst);
    if net == 0 || standby::paused() || !app.cfg.tray_wheel_brightness {
        return;
    }
    let step = app.cfg.brightness_step.saturating_mul(net.unsigned_abs()).min(100);
    let asker = Asker::of(app);
    let owner = asker.owner();
    let _ = std::thread::Builder::new().name("seam-tray-wheel".into()).spawn(move || {
        let answer = asker.ask(Work::Step { up: net > 0, step }, None);
        let state = answer.ok().and_then(|v| serde_json::from_value::<BrightnessState>(v).ok());
        if let Some(level) = state.and_then(|s| shown_level(&s.screens)) {
            unsafe {
                let _ = PostMessageW(Some(HWND(owner as *mut _)), WM_APP_TRAY_LEVEL, WPARAM(level as usize), LPARAM(0));
            }
        }
    });
}

/// "Raise brightness" and "Lower brightness", from a shortcut.
pub(super) fn step_from_key(app: &App, up: bool) {
    let (reply, _) = std::sync::mpsc::channel();
    let _ = ask(app, Work::Step { up, step: app.cfg.brightness_step }, reply);
}

/// A "Turn displays off" is waiting for the keys to be let go.
static TURNING_OFF: AtomicBool = AtomicBool::new(false);

/// "Turn displays off": every screen goes to sleep. Keys and buttons still down would wake them at
/// once, so it waits for their release first. One at a time: another while one waits does nothing.
pub(super) fn displays_off() {
    if TURNING_OFF.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("displays: turning off");
    let spawned = std::thread::Builder::new().name("seam-displays-off".into()).spawn(|| {
        let held =
            || mousewatch::shortcut_held() || (1..=0xFE).any(|vk| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0);
        let start = Instant::now();
        while held() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_millis(300));
        // 2 is off, 1 is power saving, -1 is on.
        unsafe {
            let _ = PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
        }
        TURNING_OFF.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        TURNING_OFF.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: Option<&str>, level: u32) -> Work {
        Work::Set { id: id.map(String::from), level }
    }

    fn code(id: &str, code: u8, value: u32) -> Work {
        Work::Code { id: id.into(), code, value }
    }

    #[test]
    fn only_the_latest_value_for_a_screen_is_sent() {
        let jobs = [set(Some("a"), 10), set(Some("b"), 20), set(Some("a"), 30), set(Some("a"), 40)];
        assert_eq!(superseded(&jobs.iter().collect::<Vec<_>>()), [true, false, true, false]);
    }

    #[test]
    fn a_value_for_every_screen_replaces_those_before_it() {
        let jobs = [set(Some("a"), 10), set(None, 20), set(Some("a"), 30), set(None, 40)];
        assert_eq!(superseded(&jobs.iter().collect::<Vec<_>>()), [true, true, true, false]);
    }

    #[test]
    fn a_code_is_replaced_only_by_the_same_code_of_the_same_screen() {
        let jobs = [code("a", 0x12, 1), code("a", 0x16, 2), code("b", 0x12, 3), code("a", 0x12, 4)];
        assert_eq!(superseded(&jobs.iter().collect::<Vec<_>>()), [true, false, false, false]);
    }

    #[test]
    fn the_level_the_wheel_shows_is_the_average_of_the_screens_with_one() {
        let view = |level| BrightnessView { id: "a".into(), level, how: seam::display::How::Ddc };
        assert_eq!(shown_level(&[view(Some(40)), view(None), view(Some(61))]), Some(51));
        assert_eq!(shown_level(&[view(None)]), None);
        assert_eq!(shown_level(&[]), None);
    }

    #[test]
    fn steps_and_reads_are_never_dropped() {
        let jobs = [
            Work::Step { up: true, step: 10 },
            Work::Step { up: true, step: 10 },
            Work::Get,
            Work::Caps { id: "a".into(), refresh: false },
            set(None, 5),
            Work::Get,
        ];
        assert_eq!(superseded(&jobs.iter().collect::<Vec<_>>()), [false; 6]);
    }

    #[test]
    fn a_setting_with_a_list_takes_only_a_value_from_it() {
        let prefs = ScreenPrefs { caps: BTreeMap::from([(0x60, vec![0x0F, 0x11])]), ..ScreenPrefs::default() };
        assert!(set_code("m", &prefs, 0x60, 0x12).is_err());
        assert!(set_code("m", &prefs, 0x12, 101).is_err());
        assert!(set_code("m", &prefs, 0x02, 1).is_err());
        // Power is refused, listed or not.
        let power = ScreenPrefs { caps: BTreeMap::from([(0xD6, vec![1, 5])]), ..ScreenPrefs::default() };
        assert!(set_code("m", &power, 0xD6, 5).is_err() && set_code("m", &prefs, 0xD6, 50).is_err());
        // Only waking is sent, and only to a screen that lists it.
        assert!(set_code("m", &prefs, 0xD6, 1).is_err() && set_code("m", &power, 0xD6, 4).is_err());
    }

    #[test]
    fn steps_that_follow_each_other_become_their_net_change() {
        let step = |up| Work::Step { up, step: 10 };
        let mut batch = [step(true), step(true), step(false), set(Some("a"), 5), step(false), step(false)];
        assert_eq!(merge_steps(&mut batch), [true, true, false, false, true, false]);
        assert_eq!(batch[2], Work::Step { up: true, step: 10 });
        assert_eq!(batch[5], Work::Step { up: false, step: 20 });
        // A lone step stays as it is.
        let mut one = [step(false)];
        assert_eq!(merge_steps(&mut one), [false]);
        assert_eq!(one[0], Work::Step { up: false, step: 10 });
    }

    #[test]
    fn a_screen_is_paired_when_it_is_connected_and_keeps_a_pair() {
        let kept = BTreeMap::from([
            ("A/1".to_string(), ScreenPrefs { inputs: Some((0x0F, 0x11)), ..ScreenPrefs::default() }),
            ("B/2".to_string(), ScreenPrefs { blocked: true, ..ScreenPrefs::default() }),
            (
                "C/3".to_string(),
                ScreenPrefs { inputs: Some((1, 3)), input_hotkey: Some("Ctrl+Alt+I".into()), ..ScreenPrefs::default() },
            ),
            // Kept, but not connected.
            ("D/4".to_string(), ScreenPrefs { inputs: Some((1, 3)), ..ScreenPrefs::default() }),
        ]);
        let keys: BTreeMap<String, String> =
            [("a", "A/1"), ("b", "B/2"), ("c", "C/3")].map(|(id, k)| (id.to_string(), k.to_string())).into();
        let got = paired_of(&[("a", "PG32UCDM"), ("b", "LG TV"), ("c", "U2723")], &keys, &kept);
        assert_eq!(got.iter().map(|s| (s.number, s.key.as_str())).collect::<Vec<_>>(), [(1, "A/1"), (3, "C/3")]);
        assert_eq!((got[0].label(), got[1].hotkey.as_deref()), ("Screen 1, PG32UCDM".to_string(), Some("Ctrl+Alt+I")));
        assert!(paired_of(&[], &keys, &kept).is_empty());
        // A screen with no name still reads right.
        assert_eq!(paired_of(&[("c", " ")], &keys, &kept)[0].label(), "Screen 1");
    }

    #[test]
    fn only_so_many_screens_get_a_shortcut() {
        let kept = BTreeMap::from([("K".to_string(), ScreenPrefs { inputs: Some((1, 3)), ..ScreenPrefs::default() })]);
        let ids: Vec<String> = (0..INPUT_KEYS + 5).map(|n| n.to_string()).collect();
        let keys: BTreeMap<String, String> = ids.iter().map(|id| (id.clone(), "K".to_string())).collect();
        let screens: Vec<(&str, &str)> = ids.iter().map(|id| (id.as_str(), "x")).collect();
        assert_eq!(paired_of(&screens, &keys, &kept).len(), INPUT_KEYS);
    }

    #[test]
    fn the_input_range_and_the_workspace_range_never_swallow_each_other() {
        let workspace = is_workspace_key;
        assert!(workspace(HOTKEY_WORKSPACE) && workspace(HOTKEY_INPUT - 1) && !workspace(HOTKEY_INPUT));
        assert!(is_input_key(HOTKEY_INPUT) && is_input_key(HOTKEY_INPUT + INPUT_KEYS as i32 - 1));
        assert!(!is_input_key(HOTKEY_INPUT + INPUT_KEYS as i32) && !is_input_key(HOTKEY_WORKSPACE));
        // No workspace slot is an input slot, and the other way round.
        assert!((HOTKEY_WORKSPACE..HOTKEY_INPUT).all(|id| !is_input_key(id)));
        assert!((HOTKEY_INPUT..HOTKEY_INPUT + INPUT_KEYS as i32).all(|id| !workspace(id)));
        // The tray menu: the workspaces' ids stop where the inputs' start.
        assert!(is_input_menu(ID_INPUT) && !is_input_menu(ID_WORKSPACE) && !is_input_menu(ID_INPUT + INPUT_KEYS));
        assert!((ID_WORKSPACE..ID_INPUT + INPUT_KEYS).all(|id| is_workspace_menu(id) != is_input_menu(id)));
    }

    #[test]
    fn the_preset_ranges_overlap_no_other_shortcut_or_menu_range() {
        let keys = HOTKEY_PRESET..HOTKEY_PRESET + PRESET_KEYS as i32;
        assert!(keys.clone().all(|id| !is_workspace_key(id) && !is_input_key(id)));
        assert!(keys.start >= HOTKEY_INPUT + INPUT_KEYS as i32);
        let menu = ID_PRESET..ID_PRESET + PRESET_KEYS;
        assert!(menu.clone().all(|id| !is_workspace_menu(id) && !is_input_menu(id)));
        assert!(!menu.contains(&ID_NIGHT_LIGHT) && !menu.contains(&ID_RESET_SCREENS));
        assert!(menu.start > ID_RESET_SCREENS);
    }

    #[test]
    fn a_change_made_in_seam_holds_the_screens_it_set_and_no_others() {
        let view = |id: &str, level| BrightnessView { id: id.into(), level, how: seam::display::How::Ddc };
        let views = [view("a", Some(30)), view("b", Some(30)), view("c", None)];
        let still = |holds: &mut Holds| holds.glide(50, &[("a".to_string(), 30), ("b".to_string(), 30)], |_, l| l);
        let mut every = Holds::default();
        hold_by_hand(&mut every, &views, None);
        assert!(still(&mut every).is_empty());
        let mut one = Holds::default();
        hold_by_hand(&mut one, &views, Some("a"));
        assert_eq!(still(&mut one), ["b"]);
        // A screen without brightness is never held.
        let mut none = Holds::default();
        hold_by_hand(&mut none, &views, Some("c"));
        assert_eq!(still(&mut none), ["a", "b"]);
    }

    #[test]
    fn night_light_and_the_screen_timeout_are_never_dropped_for_a_newer_request() {
        let jobs = [
            Work::NightSet { on: Some(true), strength: None },
            Work::NightSet { on: Some(false), strength: None },
            Work::NightToggle { announce: false },
            Work::Schedule { glide: true, level: 5, minute: 1, retry: false },
            Work::Schedule { glide: true, level: 6, minute: 2, retry: false },
        ];
        assert_eq!(superseded(&jobs.iter().collect::<Vec<_>>()), [false; 5]);
    }

    #[test]
    fn a_switch_needs_a_pair_the_screen_lists() {
        let none = ScreenPrefs::default();
        assert_eq!(switch_input("m", "k", &none), Err("That screen has no pair of inputs".to_string()));
        let unlisted = ScreenPrefs { inputs: Some((0x0F, 0x11)), ..ScreenPrefs::default() };
        assert_eq!(switch_input("m", "k", &unlisted), Err("That screen doesn't list that input".to_string()));
    }
}
