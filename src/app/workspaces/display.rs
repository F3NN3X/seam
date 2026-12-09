//! A workspace's display settings on the tray's side: Update from screens reads them off the
//! screens, a switch puts them back before its windows move, and a desk's default workspace can
//! put them back when the desk's screens connect. What to change is `seam::workspace::display`'s
//! to decide; this reads, writes and keeps the order.
//!
//! A switch waits for its display settings. The display writes go on the display worker as one
//! set, and its end registers what waits to be kept, so the 15 s revert runs from then
//! (`displays`). Color profile, brightness and monitor controls follow on a thread of their own,
//! through their workers, for 20 s at most. The windows are placed once both are done and the
//! display refresh after the writes has run, so zones land on the new layout. A switch from the
//! Seam window is answered then, and only then can it show the Keep dialog, so when a change waits
//! the levels get 3 s and the dialog most of its 15 s.

use super::*;
use seam::display::color::ColorList;
use seam::display::history::{self, Draft, Source};
use seam::display::{BrightnessState, Change, Saved, ScreenView, Snapshot, ValuesView};
use seam::workspace::display::{
    self as wd, DisplaySettings, Item, Keep, Report, SavedScreen, Step as WriteStep, WorkerRead, Write,
};
use std::sync::Mutex as StdMutex;

pub(in crate::app) mod presets;

/// A switch's windows, waiting for its display settings to be on the screens.
pub(in crate::app) struct Deferred {
    workspace: Workspace,
    arrange_for: Option<Duration>,
    alongside: bool,
    via: Via,
    /// The `workspace.switch` that waits for what was set.
    reply: Option<Sender<Reply>>,
}

/// Display settings going on the screens: for a switch, whose windows wait, for a desk that
/// connected, or for a display preset, which move no window.
pub(in crate::app) struct DisplayJob {
    name: String,
    switch: Option<Deferred>,
    /// The Seam window asked, so it shows the Keep dialog itself.
    from_panel: bool,
    settings: DisplaySettings,
    asker: ddc::Asker,
    /// What the display writes did, once their worker is done.
    outcome: Option<displays::SetOutcome>,
    /// The display refresh after the writes has run.
    refreshed: bool,
    levels: Levels,
    /// A display preset's apply, which says what it did when it is done.
    preset: Option<presets::Applying>,
}

impl DisplayJob {
    fn new(
        name: &str,
        settings: DisplaySettings,
        switch: Option<Deferred>,
        from_panel: bool,
        asker: ddc::Asker,
    ) -> Self {
        DisplayJob {
            name: name.to_string(),
            switch,
            from_panel,
            settings,
            asker,
            outcome: None,
            refreshed: false,
            levels: Levels::Waiting,
            preset: None,
        }
    }
}

/// Color profile, brightness and monitor controls, after the display writes.
enum Levels {
    Waiting,
    Running,
    Done(Report),
}

/// What a capture of the screens' settings is saved into.
enum Saves {
    /// The workspace with this id.
    Workspace(String),
    Preset(presets::Save),
}

/// "Update from screens", read off the tray thread, for the tray thread to save.
struct Captured {
    sig: String,
    saves: Saves,
    screens: BTreeMap<String, SavedScreen>,
    failed: Vec<Item>,
    reply: Sender<Reply>,
}

static CAPTURED: StdMutex<Vec<Captured>> = StdMutex::new(Vec::new());
/// What the color profile, brightness and monitor controls did, until the tray thread takes it.
static LEVELS: StdMutex<Option<Report>> = StdMutex::new(None);

/// A workspace's display settings worker or capture finished.
pub(in crate::app) const WM_APP_DISPLAY_SET: u32 = WM_APP + 52;

const STILL_SETTING: &str = "The screens are still being set";

/// How long the color profile, brightness and monitor controls of a switch take at most. Past it
/// Seam stops asking the screens and the switch goes on with what was done.
const LEVELS_WITHIN: Duration = Duration::from_secs(20);
/// The same when the Seam window waits for the switch's answer to show the Keep dialog, so the
/// dialog has most of the 15 s, which count from the change.
const LEVELS_BEFORE_KEEP: Duration = Duration::from_secs(3);
const LATE: &str = "Seam stopped waiting for the screens";

/// How long a switch's levels get: short when a change waits to be kept and the Seam window can't
/// show it until the switch is answered.
fn levels_within(keep_waits_for_answer: bool) -> Duration {
    if keep_waits_for_answer { LEVELS_BEFORE_KEEP } else { LEVELS_WITHIN }
}

/// The display settings a switch to `ws` puts back: on, with something saved. The last session
/// has none.
fn wanted(ws: &Workspace) -> Option<&DisplaySettings> {
    ws.display.as_ref().filter(|d| d.on && !d.screens.is_empty() && ws.id != SESSION_ID)
}

/// A switch while another waits for its screens is refused: its windows would land first.
pub(super) fn still_setting(app: &App) -> Option<Reply> {
    app.display_job.is_some().then(|| busy(STILL_SETTING))
}

/// Start putting a switch's display settings on the screens, its windows to follow. `None` when
/// the workspace keeps none, or for Put windows back, which only puts windows back: the switch
/// goes on now. A `workspace.switch` that asked is answered once the windows start; anyone else is
/// answered now.
pub(super) fn defer_switch(
    app: &mut App,
    workspace: &Workspace,
    arrange_for: Option<Duration>,
    alongside: bool,
    via: Via,
) -> Option<Reply> {
    if via.put_back {
        return None;
    }
    let settings = wanted(workspace)?.clone();
    if seam::safe::stopped(seam::safe::Auto::Switch { from_panel: via.from_panel }) {
        log::info!("workspace {}: safe mode, its display settings are left", workspace.name);
        safe_mode::skipped_switch(app);
        return None;
    }
    let reply = app.switch_reply.take();
    let switch = Deferred { workspace: workspace.clone(), arrange_for, alongside, via, reply };
    start_set(app, &workspace.name, settings, Some(switch), via.from_panel);
    Some(Ok(json!({ "ok": true, "display": "setting" })))
}

/// The desk's screens were plugged in: its default workspace's display settings go on them, if
/// it keeps them for that. Its windows don't move. Never off a change Seam made itself.
pub(in crate::app) fn desk_connected(app: &mut App) {
    let Some(id) = app.cfg.desks.get(&app.sig).and_then(|d| d.default_workspace.clone()) else { return };
    let Some(ws) = desk_workspaces(app).into_iter().find(|w| w.id == id) else { return };
    let Some(settings) = wanted(&ws).filter(|d| d.on_connect).cloned() else { return };
    if seam::safe::stopped(seam::safe::Auto::OnConnect) {
        log::info!("workspace {}: the desk connected, safe mode leaves its screens", ws.name);
        return;
    }
    if displays::own_change() {
        log::info!("workspace {}: the screens changed by Seam's own hand, display settings left", ws.name);
        return;
    }
    if app.display_job.is_some() {
        log::info!("workspace {}: {STILL_SETTING}", ws.name);
        return;
    }
    log::info!("workspace {}: the desk connected, setting its screens", ws.name);
    start_set(app, &ws.name, settings, None, false);
}

fn start_set(app: &mut App, name: &str, settings: DisplaySettings, switch: Option<Deferred>, from_panel: bool) {
    start_job(app, DisplayJob::new(name, settings, switch, from_panel, ddc::Asker::of(app)));
}

/// Hand the display writes to the display worker. Refused, the job ends now with nothing set.
fn start_job(app: &mut App, mut job: DisplayJob) {
    log::info!("{}: setting the screens", job.name);
    let writes = job.settings.clone();
    let source = job.source();
    match displays::apply_set(app, move || run_set(&writes, source)) {
        None => app.display_job = Some(job),
        Some(refusal) => {
            let why = refusal.err().map_or_else(|| "Windows didn't say why".to_string(), |e| e.message);
            // Said outright: a stopped change or a levels thread that didn't start has the same item.
            if let Some(applying) = job.preset.as_mut() {
                applying.refuse(why.clone());
            }
            let report = Report { skipped: vec![stopped_item(why)], ..Report::default() };
            job.outcome = Some(displays::SetOutcome { report, changed: false });
            job.levels = Levels::Done(Report::default());
            finish(app, job);
        }
    }
}

impl DisplayJob {
    /// What the history says made it: a preset, a workspace's switch, or a desk that connected.
    fn source(&self) -> Source {
        match (&self.preset, &self.switch) {
            (Some(_), _) => Source::Preset,
            (None, Some(_)) => Source::Workspace,
            (None, None) => Source::Desk,
        }
    }
}

fn stopped_item(why: impl Into<String>) -> Item {
    Item { screen: None, key: String::new(), what: "screens".into(), why: Some(why.into()) }
}

/// The display worker, the levels or a capture finished, or (`refreshed`) the display refresh ran.
/// Once the display writes are done, what waits to be kept is shown and the levels start. A
/// switch's windows go once both are done and the refresh after the writes has run.
pub(in crate::app) fn display_settled(app: &mut App, refreshed: bool) {
    for done in std::mem::take(&mut *CAPTURED.lock().unwrap_or_else(|e| e.into_inner())) {
        save_capture(app, done);
    }
    let Some(job) = app.display_job.as_mut() else { return };
    let mut ask_keep = None;
    if job.outcome.is_none() {
        job.outcome = displays::take_set();
        if let Some(outcome) = &job.outcome {
            ask_keep = (!outcome.report.pending.is_empty()).then_some(job.from_panel);
            // The Seam window waits for the switch's answer before it can show the Keep dialog,
            // and the answer waits for the levels.
            let within = levels_within(ask_keep.is_some() && answers_panel(job));
            job.levels = start_levels(&job.settings, &job.asker, within, job.source());
        }
    }
    if job.outcome.is_some() && refreshed {
        job.refreshed = true;
    }
    if matches!(job.levels, Levels::Running)
        && let Some(report) = LEVELS.lock().unwrap_or_else(|e| e.into_inner()).take()
    {
        job.levels = Levels::Done(report);
    }
    let ready = match (&job.outcome, &job.levels) {
        (Some(outcome), Levels::Done(_)) => !outcome.changed || job.refreshed,
        _ => false,
    };
    if let Some(from_panel) = ask_keep {
        // The Seam window shows the Keep dialog on this. Closed, it opens on Screens to show it;
        // if it can't, the screens still go back after 15 s.
        if from_panel {
            api_server::broadcast_to_panels("display.outcome", &json!({ "outcome": "pending" }));
        } else {
            open_panel(app, Some("screens"));
        }
    }
    if ready && let Some(job) = app.display_job.take() {
        finish(app, job);
    }
}

/// The job is a switch or a preset from the Seam window, which waits for its answer.
fn answers_panel(job: &DisplayJob) -> bool {
    let waits =
        job.switch.as_ref().is_some_and(|s| s.reply.is_some()) || job.preset.as_ref().is_some_and(|p| p.waited_for());
    job.from_panel && waits
}

/// Color profile, brightness and monitor controls go on their workers, from a thread of its own.
fn start_levels(settings: &DisplaySettings, asker: &ddc::Asker, within: Duration, source: Source) -> Levels {
    if !wd::needs_workers(settings) {
        return Levels::Done(Report::default());
    }
    let (settings, asker, owner) = (settings.clone(), asker.clone(), asker.owner());
    let spawned = std::thread::Builder::new().name("seam-display-levels".into()).spawn(move || {
        let report = run_levels(&settings, &asker, within, source);
        *LEVELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
        unsafe {
            let _ = PostMessageW(Some(HWND(owner as *mut _)), WM_APP_DISPLAY_SET, WPARAM(0), LPARAM(0));
        }
    });
    match spawned {
        Ok(_) => Levels::Running,
        Err(_) => Levels::Done(Report {
            skipped: vec![stopped_item("Couldn't start setting the screens")],
            ..Report::default()
        }),
    }
}

/// Everything is on the screens: let the windows go, and say what was done.
fn finish(app: &mut App, job: DisplayJob) {
    let mut report = job.outcome.map(|o| o.report).unwrap_or_default();
    if let Levels::Done(levels) = job.levels {
        report.add(levels);
    }
    let (set, skipped, pending) = (report.set.len(), report.skipped.len(), report.pending.len());
    log::info!("{}: display settings: {set} set, {pending} waiting to be kept, {skipped} skipped", job.name);
    for item in &report.skipped {
        let on = item.screen.map_or_else(|| "a screen not connected".to_string(), |n| format!("screen {n}"));
        log::info!("display settings skipped: {} on {on}: {:?}", item.what, item.why);
    }
    if let Some(applying) = job.preset {
        return presets::finished(app, &job.name, &report, applying);
    }
    let Some(Deferred { workspace, arrange_for, alongside, via, reply }) = job.switch else { return };
    let mut answer = switch_windows(app, workspace, arrange_for, alongside, via);
    if let Ok(value) = answer.as_mut() {
        value["display"] = json!(report);
    }
    if let Some(reply) = reply {
        let _ = reply.send(answer);
    }
}

/// The screens as Windows has them now, read again on the worker.
fn screens_now() -> Vec<ScreenView> {
    let inactive: Vec<state::InactiveScreen> =
        monitors::inactive().into_iter().map(|(id, name)| state::InactiveScreen { id, name }).collect();
    seam::display::screens(&monitors::enumerate(), &inactive)
}

/// The display writes of a set, as they are made. `S` is what a write saw before it, a snapshot
/// of the screens.
struct Writes<S> {
    before: Option<S>,
    risky: Vec<(String, Change)>,
    /// Changes that don't wait, which a revert of the set leaves as they are.
    stay: Vec<(String, Change)>,
    /// What each write set, and whether it waits to be kept.
    drafts: Vec<(bool, Draft)>,
    /// A change that doesn't wait was made unsaved.
    unsaved: bool,
    changed: bool,
}

impl<S> Default for Writes<S> {
    fn default() -> Self {
        Writes { before: None, risky: Vec::new(), stay: Vec::new(), drafts: Vec::new(), unsaved: false, changed: false }
    }
}

impl<S> Writes<S> {
    /// Note what a write did: what it saw before and whether it changed anything, or why it
    /// failed. Whether it worked.
    fn record(
        &mut self,
        step: &WriteStep,
        change: Change,
        save: bool,
        done: Result<(S, bool), String>,
        report: &mut Report,
    ) -> bool {
        let (before, changed) = match done {
            Ok(done) => done,
            Err(why) => {
                report.skipped.push(step.item(Some(why)));
                return false;
            }
        };
        self.before.get_or_insert(before);
        if !changed {
            return true;
        }
        self.changed = true;
        if change.risky() {
            self.risky.push((step.id.clone(), change));
            report.pending.push(step.item(None));
        } else {
            self.stay.push((step.id.clone(), change));
            self.unsaved |= !save && change == Change::Primary;
            report.set.push(step.item(None));
        }
        true
    }
}

/// The display writes: each screen's orientation, mode, scale and HDR, then the main screen. On
/// the display worker, never the tray thread.
fn run_set(settings: &DisplaySettings, source: Source) -> displays::SetDone {
    let mut writes: Writes<Snapshot> = Writes::default();
    let mut report = Report::default();
    write_screens(settings, &mut writes, &mut report);
    // Nothing waits after all: what was made unsaved is saved now.
    if writes.risky.is_empty()
        && writes.unsaved
        && let Err(why) = seam::display::persist("", Saved::Ccd)
    {
        log::info!("display: couldn't save the main screen: {why}");
    }
    let mut before = writes.before;
    if let Some(before) = before.as_mut() {
        for (id, change) in &writes.stay {
            before.keep(id, *change);
        }
    }
    let unsaved = writes.unsaved && !writes.risky.is_empty();
    let all: Vec<Draft> = writes.drafts.iter().map(|(_, d)| d.clone()).collect();
    history::record(source, &all);
    let waiting = writes.drafts.into_iter().filter(|(risky, _)| *risky).map(|(_, d)| d).collect();
    displays::SetDone { before, risky: writes.risky, waiting, unsaved, changed: writes.changed, report }
}

fn write_screens(settings: &DisplaySettings, writes: &mut Writes<Snapshot>, report: &mut Report) {
    let now = screens_now();
    report.skipped.extend(wd::missing(settings, &now));
    let plan = wd::on_screens(settings, &now);
    report.skipped.extend(plan.skipped.iter().cloned());
    // With a change that waits to be kept, nothing is saved until it is.
    let risky = plan.steps.iter().any(|s| s.write.risky());
    if risky {
        displays::mark(hdr_before(&plan.steps, &now));
    }
    let mut unturned: Vec<String> = Vec::new();
    for (i, step) in plan.steps.iter().enumerate() {
        let Write::Display(change) = step.write else { continue };
        if wd::needs_turn(&plan.steps, i, &unturned) {
            report.skipped.push(step.item(Some(wd::NOT_TURNED.into())));
            continue;
        }
        let save = !change.risky() && !risky;
        let applied = seam::display::apply_as(&step.id, change, save);
        if let Some(draft) = applied.as_ref().ok().and_then(|a| a.moved.clone()) {
            writes.drafts.push((change.risky(), draft));
        }
        let done = applied.map(|a| (a.before, a.changed));
        if !writes.record(step, change, save, done, report) && matches!(change, Change::Rotation(_)) {
            unturned.push(step.id.clone());
        }
    }
}

/// Each screen a set turns HDR on or off on, and whether HDR was on before it.
fn hdr_before(steps: &[WriteStep], now: &[ScreenView]) -> Vec<(String, bool)> {
    let hdr = steps.iter().filter(|s| matches!(s.write, Write::Display(Change::Hdr(_))));
    let was = |id: &str| now.iter().find(|s| s.id.eq_ignore_ascii_case(id)).and_then(|s| s.hdr);
    hdr.filter_map(|s| Some((s.id.clone(), was(&s.id)?))).collect()
}

/// What asks the brightness and color workers, and when it stops asking: never, for a capture.
#[derive(Clone, Copy)]
struct Asks<'a> {
    asker: &'a ddc::Asker,
    until: Option<Instant>,
    /// What the history says made a color profile change.
    source: Source,
}

impl Asks<'_> {
    fn late(&self) -> bool {
        self.until.is_some_and(|until| Instant::now() >= until)
    }

    fn ddc(&self, work: ddc::Work) -> Reply {
        if self.late() {
            return busy(LATE);
        }
        self.asker.ask(work, self.until)
    }

    fn color(&self, work: color::Work) -> Reply {
        if self.late() {
            return busy(LATE);
        }
        color::ask_and_wait(work, self.until)
    }
}

/// Color profile, brightness and monitor controls, on their workers, for the screens in use. After
/// `within`, what is left is skipped.
fn run_levels(settings: &DisplaySettings, asker: &ddc::Asker, within: Duration, source: Source) -> Report {
    let asks = Asks { asker, until: Some(Instant::now() + within), source };
    let now = screens_now();
    let saved = |s: &ScreenView| s.active && settings.screens.contains_key(&s.key);
    let (read, _) = read_workers(&settings.keeps, &now, &saved, asks);
    let plan = wd::on_workers(settings, &now, &read);
    let mut report = Report { skipped: plan.skipped, ..Report::default() };
    let mut left = 0;
    for step in &plan.steps {
        if asks.late() {
            left += 1;
            report.skipped.push(step.item(Some(LATE.into())));
            continue;
        }
        match write_on_worker(step, asks) {
            Ok(()) => report.set.push(step.item(None)),
            Err(why) => report.skipped.push(step.item(Some(why))),
        }
    }
    if asks.late() {
        log::info!("display settings: stopped waiting for the screens after {within:?}, {left} writes left");
    }
    report
}

fn message(reply: Reply) -> Result<Value, String> {
    reply.map_err(|e| e.message)
}

/// One write on the brightness or color worker.
fn write_on_worker(step: &WriteStep, asks: Asks) -> Result<(), String> {
    let id = step.id.clone();
    let done = match &step.write {
        Write::Brightness(level) => asks.ddc(ddc::Work::Set { id: Some(id), level: *level }),
        Write::Control(code, value) => asks.ddc(ddc::Work::Code { id, code: *code, value: *value }),
        Write::ColorProfile(file) => {
            asks.color(color::Work::Default { id, file: file.clone(), hdr: false, source: asks.source })
        }
        Write::Display(_) => return Ok(()),
    };
    message(done).map(drop)
}

/// What the brightness and color workers read of the screens `which` picks, for what `keeps`
/// ticks, and each read that failed.
fn read_workers(
    keeps: &[Keep],
    now: &[ScreenView],
    which: &dyn Fn(&ScreenView) -> bool,
    asks: Asks,
) -> (BTreeMap<String, WorkerRead>, Vec<Item>) {
    let picked: Vec<&ScreenView> = now.iter().filter(|s| which(s)).collect();
    let mut read: BTreeMap<String, WorkerRead> = picked.iter().map(|s| (s.id.clone(), WorkerRead::default())).collect();
    let mut failed = Vec::new();
    let fail = |s: &ScreenView, what: &str, why: String| Item {
        screen: Some(s.number),
        key: s.key.clone(),
        what: what.into(),
        why: Some(why),
    };
    if keeps.contains(&Keep::Brightness) && !picked.is_empty() {
        let state = message(asks.ddc(ddc::Work::Get))
            .and_then(|v| serde_json::from_value::<BrightnessState>(v).map_err(|e| e.to_string()));
        for s in &picked {
            let level = match &state {
                Ok(state) => state
                    .screens
                    .iter()
                    .find(|b| b.id == s.id)
                    .and_then(|b| b.level)
                    .ok_or_else(|| "Seam can't read this screen's brightness".to_string()),
                Err(why) => Err(why.clone()),
            };
            match level {
                Ok(level) => read.entry(s.id.clone()).or_default().brightness = Some(level),
                Err(why) => failed.push(fail(s, "brightness", why)),
            }
        }
    }
    for s in &picked {
        if keeps.contains(&Keep::ColorProfile) {
            let list = message(asks.color(color::Work::List { id: s.id.clone() }))
                .and_then(|v| serde_json::from_value::<ColorList>(v).map_err(|e| e.to_string()));
            match list {
                Ok(list) => {
                    let default = list.profiles.into_iter().find(|p| p.default && !p.hdr).map(|p| p.file);
                    read.entry(s.id.clone()).or_default().color_profile = default;
                }
                Err(why) => failed.push(fail(s, "color profile", why)),
            }
        }
        if keeps.contains(&Keep::Controls) {
            let values = message(asks.ddc(ddc::Work::Values { id: s.id.clone(), all: false }))
                .and_then(|v| serde_json::from_value::<ValuesView>(v).map_err(|e| e.to_string()));
            match values {
                Ok(view) => {
                    let vcp = view
                        .values
                        .iter()
                        .filter_map(|c| Some((c.code, wd::control_value(c.current?, c.max, !c.values.is_empty()))));
                    read.entry(s.id.clone()).or_default().vcp = vcp.collect();
                }
                Err(why) => failed.push(fail(s, "monitor controls", why)),
            }
        }
    }
    (read, failed)
}

/// `workspace.capture_display`: read what the workspace keeps off the screens, on a worker, and
/// save it. `None` when the worker took it and will answer.
pub(in crate::app) fn capture_display(app: &App, id: &str, reply: Sender<Reply>) -> Option<Reply> {
    let Some(ws) = desk_workspaces(app).into_iter().find(|w| w.id == id) else {
        return Some(Err(RpcError::new(api::NOT_FOUND, "no such workspace on this desk")));
    };
    let keeps = ws.display.unwrap_or_default().keeps;
    read_into(app, &ws.name, keeps, Saves::Workspace(id.to_string()), reply)
}

/// Read what `keeps` ticks off the screens, on a worker, for the tray thread to save into `saves`.
/// `None` when the worker took it and will answer.
fn read_into(app: &App, name: &str, keeps: Vec<Keep>, saves: Saves, reply: Sender<Reply>) -> Option<Reply> {
    let (mons, inactive, asker) = (app.mons.clone(), app.inactive.clone(), ddc::Asker::of(app));
    let (sig, owner) = (app.sig.clone(), app.hwnd.0 as isize);
    log::info!("{name}: reading the screens' settings");
    let answer = reply.clone();
    let spawned = std::thread::Builder::new().name("seam-display-capture".into()).spawn(move || {
        let now = seam::display::screens(&mons, &inactive);
        let (read, failed) =
            read_workers(&keeps, &now, &|s| s.active, Asks { asker: &asker, until: None, source: Source::Workspace });
        let screens = wd::capture(&keeps, &BTreeMap::new(), &now, &read);
        let done = Captured { sig, saves, screens, failed, reply: answer };
        CAPTURED.lock().unwrap_or_else(|e| e.into_inner()).push(done);
        unsafe {
            let _ = PostMessageW(Some(HWND(owner as *mut _)), WM_APP_DISPLAY_SET, WPARAM(0), LPARAM(0));
        }
    });
    spawned.is_err().then(|| busy("Couldn't read the screens"))
}

/// Save what a capture read into its workspace, as it is now: an edit meanwhile keeps its
/// switches and checklist. Screens saved before that aren't connected now stay.
fn save_capture(app: &mut App, done: Captured) {
    let Captured { sig, saves, screens, failed, reply } = done;
    let id = match saves {
        Saves::Workspace(id) => id,
        Saves::Preset(save) => return presets::saved(app, sig, save, screens, failed, reply),
    };
    let Some(desk) = app.cfg.desks.get(&sig) else {
        let _ = reply.send(refused("This desk has no workspaces"));
        return;
    };
    let mut found = None;
    let list: Vec<Value> = desk
        .workspaces
        .iter()
        .map(|v| match workspace::parse(v).filter(|w| w.id == id) {
            Some(mut ws) => {
                let mut display = ws.display.take().unwrap_or_default();
                display.screens.extend(screens.clone());
                display.saved_at = unix_now();
                ws.display = Some(display);
                found = Some(ws.name.clone());
                workspace::to_value(&ws)
            }
            None => v.clone(),
        })
        .collect();
    let Some(name) = found else {
        let _ = reply.send(Err(RpcError::new(api::NOT_FOUND, "no such workspace on this desk")));
        return;
    };
    let answer = patch_config(app, &json!({ "desks": { sig: { "workspaces": list } } })).map(|_| {
        log::info!("workspace {name}: {} screens' settings saved, {} reads failed", screens.len(), failed.len());
        json!({ "ok": true, "screens": screens.len(), "failed": failed })
    });
    let _ = reply.send(answer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(write: Write) -> WriteStep {
        WriteStep { id: "a".into(), key: "A/1".into(), number: 1, write }
    }

    #[test]
    fn a_set_notes_what_waits_what_stays_and_what_was_made_unsaved() {
        let mut writes: Writes<u8> = Writes::default();
        let mut report = Report::default();
        let hdr = Change::Hdr(true);
        assert!(writes.record(&step(Write::Display(hdr)), hdr, false, Ok((1, true)), &mut report));
        // Only the first write's snapshot is the set's.
        assert!(writes.record(
            &step(Write::Display(Change::Primary)),
            Change::Primary,
            false,
            Ok((2, true)),
            &mut report
        ));
        let scale = Change::Scale(150);
        assert!(writes.record(&step(Write::Display(scale)), scale, false, Ok((3, false)), &mut report));
        let turn = Change::Rotation(90);
        assert!(!writes.record(&step(Write::Display(turn)), turn, false, Err("No".into()), &mut report));
        assert_eq!(writes.before, Some(1));
        assert_eq!(writes.risky, vec![("a".to_string(), hdr)]);
        assert_eq!(writes.stay, vec![("a".to_string(), Change::Primary)]);
        assert!(writes.unsaved && writes.changed);
        assert_eq!((report.pending.len(), report.set.len(), report.skipped.len()), (1, 1, 1));
        // Saved at once, a main screen isn't left unsaved.
        let mut saved: Writes<u8> = Writes::default();
        saved.record(&step(Write::Display(Change::Primary)), Change::Primary, true, Ok((1, true)), &mut report);
        assert!(!saved.unsaved);
    }

    #[test]
    fn a_preset_job_is_built_as_a_switchs_is_with_no_windows_waiting() {
        let mut preset =
            seam::workspace::preset::DisplayPreset { id: "ws_1".into(), name: "Night".into(), ..Default::default() };
        preset.settings.on_connect = true;
        let applying = presets::Applying::new(None, true);
        let job = presets::job_for(&preset, ddc::Asker::idle(), true, applying);
        let same = DisplayJob::new("Night", preset.to_apply(), None, true, ddc::Asker::idle());
        assert_eq!((&job.name, &job.settings, job.from_panel), (&same.name, &same.settings, same.from_panel));
        // No window waits, nothing is set yet, and the settings are on without "when connected".
        assert!(job.switch.is_none() && job.outcome.is_none() && !job.refreshed);
        assert!(matches!(job.levels, Levels::Waiting));
        assert!(job.settings.on && !job.settings.on_connect);
        assert!(job.preset.is_some_and(|p| !p.waited_for()));
        // The Seam window waits for a preset it asked for, as for a switch, to show the Keep dialog.
        let asked = presets::job_for(
            &preset,
            ddc::Asker::idle(),
            true,
            presets::Applying::new(Some(std::sync::mpsc::channel().0), false),
        );
        assert!(answers_panel(&asked));
        let key = presets::job_for(&preset, ddc::Asker::idle(), false, presets::Applying::new(None, true));
        assert!(!answers_panel(&key));
    }

    #[test]
    fn the_levels_are_short_only_when_the_seam_window_waits_to_show_the_keep_dialog() {
        assert_eq!(levels_within(true), Duration::from_secs(3));
        assert_eq!(levels_within(false), Duration::from_secs(20));
        // The dialog still has most of the 15 s.
        assert!(seam::display::REVERT_AFTER.saturating_sub(levels_within(true)) >= Duration::from_secs(10));
    }

    #[test]
    fn the_marker_keeps_the_hdr_of_each_screen_the_set_turns_hdr_on_or_off_on() {
        let screen = |id: &str, hdr| ScreenView {
            id: id.into(),
            key: id.to_uppercase(),
            number: 1,
            name: String::new(),
            primary: false,
            active: true,
            mode: None,
            resolutions: Vec::new(),
            recommended: None,
            rotation: 0,
            scale: None,
            hdr,
            edid: None,
        };
        let now = [screen("a", Some(false)), screen("b", Some(true)), screen("c", None)];
        let on = |id: &str, write| WriteStep { id: id.into(), key: String::new(), number: 1, write };
        let steps = [
            on("A", Write::Display(Change::Hdr(true))),
            on("b", Write::Display(Change::Rotation(90))),
            on("c", Write::Display(Change::Hdr(true))),
        ];
        // b's HDR isn't changed, and c has none to put back.
        assert_eq!(hdr_before(&steps, &now), vec![("A".to_string(), false)]);
    }
}
