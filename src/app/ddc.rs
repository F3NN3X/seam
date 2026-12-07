//! Brightness and DDC/CI. A call to a screen takes 50 to 200 ms, and listing its codes seconds, and
//! the tray thread runs the mouse hook, so one worker makes every call, a request at a time, and
//! the command is answered when it is done.
//!
//! A slider sends many values a second. The worker takes what has queued while it was busy and
//! drops every value another one has replaced, so only the latest goes to the screen.

use super::*;
use seam::display::brightness::{Engine, Screens};
use seam::display::vcp::{self, SYSTEM_CODES};
use seam::display::{BrightnessState, CapsView, ControlView, PrefsChange, ScreenPrefs, ValuesView, ddc, identity};
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::mpsc::Receiver;

/// What the worker is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Work {
    Get,
    Set { id: Option<String>, level: u32 },
    Step { up: bool, step: u32 },
    Caps { id: String, refresh: bool },
    Values { id: String, all: bool },
    Code { id: String, code: u8, value: u32 },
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
                Finished { reply: job.reply, result: Ok(json!({ "ok": true, "superseded": true })), caps: None }
            } else {
                work(&mut engine, &mut no_codes, job)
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
    Finished { reply, result: refused(why), caps: None }
}

/// Do one request.
fn work(engine: &mut Engine, no_codes: &mut BTreeSet<String>, job: Job) -> Finished {
    let what =
        matches!(job.work, Work::Set { .. } | Work::Step { .. } | Work::Code { .. }).then(|| format!("{:?}", job.work));
    let done = do_work(engine, no_codes, job);
    if let Some(what) = what {
        let how = match &done.result {
            Ok(_) => "done".to_string(),
            Err(e) => format!("refused, {}", e.message),
        };
        log::info!("ddc: {what}: {how}");
    }
    done
}

fn do_work(engine: &mut Engine, no_codes: &mut BTreeSet<String>, job: Job) -> Finished {
    let Job { work, ctx, reply } = job;
    let (screens, keys) = ctx.screens();
    let prefs = |id: &str| screens.get(id).cloned();
    let done = |result: Result<Value, String>| match result {
        Ok(value) => Finished { reply: reply.clone(), result: Ok(value), caps: None },
        Err(why) => failed(reply.clone(), why),
    };
    let state = |views| Ok(json!(BrightnessState { screens: views }));
    match work {
        Work::Get => done(state(engine.read(&ctx.ids, &screens))),
        Work::Set { id, level } => done(engine.set(&ctx.ids, &screens, id.as_deref(), level).and_then(state)),
        Work::Step { up, step } => done(engine.step(&ctx.ids, &screens, up, step).and_then(state)),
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
            Finished { reply, result: Ok(json!(CapsView { id, answers, caps })), caps: kept }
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
    }
}

const NOT_CONNECTED: &str = "That screen isn't connected";

/// Send one code. A setting with a list takes one of its values, any other a %.
fn set_code(id: &str, prefs: &ScreenPrefs, code: u8, value: u32) -> Result<(), String> {
    // Power would put the screen to sleep in a way only its own button undoes.
    if SYSTEM_CODES.contains(&code) || code == vcp::VCP_POWER {
        return Err("Seam doesn't send that code".into());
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

    /// The tray's window, which a thread posts to when it is done.
    pub(super) fn owner(&self) -> isize {
        self.owner
    }

    /// Queue a request. `None` when the worker took it and will answer.
    fn send(&self, work: Work, reply: Sender<Reply>) -> Option<Reply> {
        if matches!(work, Work::Set { .. } | Work::Step { .. } | Work::Code { .. }) {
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

    /// Ask and wait for the answer, which the tray thread hands over. Never on the tray thread.
    pub(super) fn ask(&self, work: Work) -> Reply {
        let (reply, answer) = std::sync::mpsc::channel();
        if let Some(refusal) = self.send(work, reply) {
            return refusal;
        }
        answer.recv_timeout(ANSWER_WAITS).unwrap_or_else(|_| busy("The screens didn't answer in time"))
    }
}

/// A worker finished requests: keep the codes it read, and answer them.
pub(super) fn finished(app: &mut App) {
    let done = std::mem::take(&mut *finished_queue());
    for Finished { reply, result, caps } in done {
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
    change.apply(&mut prefs);
    log::info!("screen {key}: settings changed");
    app.cfg.screens.insert(key, prefs);
    app.cfg.repair_screens();
    persist(app);
    publish(app);
    Ok(json!({ "ok": true }))
}

/// The worker answered, or a screen's veil changed.
pub(super) fn answered(app: &mut App) {
    finished(app);
    seam::display::veil::sync(&app.mons);
}

/// "Raise brightness" and "Lower brightness", from a shortcut.
pub(super) fn step_from_key(app: &App, up: bool) {
    let (reply, _) = std::sync::mpsc::channel();
    let _ = ask(app, Work::Step { up, step: app.cfg.brightness_step }, reply);
}

/// "Turn displays off": every screen goes to sleep. Keys and buttons still down would wake them at
/// once, so it waits for their release first.
pub(super) fn displays_off() {
    log::info!("displays: turning off");
    let _ = std::thread::Builder::new().name("seam-displays-off".into()).spawn(|| {
        let held = || (1..=0xFE).any(|vk| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0);
        let start = Instant::now();
        while held() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_millis(300));
        // 2 is off, 1 is power saving, -1 is on.
        unsafe {
            let _ = PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
        }
    });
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
}
