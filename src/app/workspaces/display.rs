//! A workspace's display settings on the tray's side: Update from screens reads them off the
//! screens, a switch puts them back before its windows move, and a desk's default workspace can
//! put them back when the desk's screens connect. What to change is `seam::workspace::display`'s
//! to decide; this reads, writes and keeps the order.
//!
//! A switch waits for its display settings. The display writes go on the display worker as one
//! set, and its end registers what waits to be kept, so the 15 s revert runs from then
//! (`displays`). Color profile, brightness and monitor controls follow on a thread of their own,
//! through their workers. The windows are placed once both are done and the display refresh after
//! the writes has run, so zones land on the new layout.

use super::*;
use seam::display::color::ColorList;
use seam::display::{BrightnessState, Change, Saved, ScreenView, Snapshot, ValuesView};
use seam::workspace::display::{
    self as wd, DisplaySettings, Item, Keep, Report, SavedScreen, Step as WriteStep, WorkerRead, Write,
};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex as StdMutex;

/// A switch's windows, waiting for its display settings to be on the screens.
pub(in crate::app) struct Deferred {
    workspace: Workspace,
    arrange_for: Option<Duration>,
    alongside: bool,
    via: Via,
    /// The `workspace.switch` that waits for what was set.
    reply: Option<Sender<Reply>>,
}

/// Display settings going on the screens: for a switch, whose windows wait, or for a desk that
/// connected, which moves no window.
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
}

/// Color profile, brightness and monitor controls, after the display writes.
enum Levels {
    Waiting,
    Running,
    Done(Report),
}

/// "Update from screens", read off the tray thread, for the tray thread to save.
struct Captured {
    sig: String,
    id: String,
    screens: BTreeMap<String, SavedScreen>,
    failed: Vec<Item>,
    reply: Sender<Reply>,
}

static CAPTURED: StdMutex<Vec<Captured>> = StdMutex::new(Vec::new());
/// What the color profile, brightness and monitor controls did, until the tray thread takes it.
static LEVELS: StdMutex<Option<Report>> = StdMutex::new(None);

/// A workspace's display settings worker or capture finished.
pub(in crate::app) const WM_APP_DISPLAY_SET: u32 = WM_APP + 52;

const STILL_SETTING: &str = "The screens are still being set for the last switch";
const STOPPED: &str = "The change to the screens stopped";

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

/// Hand the display writes to the display worker. Refused, the job ends now with nothing set.
fn start_set(app: &mut App, name: &str, settings: DisplaySettings, switch: Option<Deferred>, from_panel: bool) {
    let asker = ddc::Asker::of(app);
    log::info!("workspace {name}: setting the screens");
    let writes = settings.clone();
    let mut job = DisplayJob {
        name: name.to_string(),
        switch,
        from_panel,
        settings,
        asker,
        outcome: None,
        refreshed: false,
        levels: Levels::Waiting,
    };
    match displays::apply_set(app, move || run_set(&writes)) {
        None => app.display_job = Some(job),
        Some(refusal) => {
            let why = refusal.err().map_or_else(String::new, |e| e.message);
            let report = Report { skipped: vec![stopped_item(why)], ..Report::default() };
            job.outcome = Some(displays::SetOutcome { report, changed: false });
            job.levels = Levels::Done(Report::default());
            finish(app, job);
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
            job.levels = start_levels(&job.settings, &job.asker);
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

/// Color profile, brightness and monitor controls go on their workers, from a thread of its own.
fn start_levels(settings: &DisplaySettings, asker: &ddc::Asker) -> Levels {
    if !wd::needs_workers(settings) {
        return Levels::Done(Report::default());
    }
    let (settings, asker, owner) = (settings.clone(), asker.clone(), asker.owner());
    let spawned = std::thread::Builder::new().name("seam-display-levels".into()).spawn(move || {
        let report = catch_unwind(AssertUnwindSafe(|| run_levels(&settings, &asker))).unwrap_or_else(|_| {
            log::info!("display settings: the color and brightness part stopped");
            Report { skipped: vec![stopped_item(STOPPED)], ..Report::default() }
        });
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
    log::info!("workspace {}: display settings: {set} set, {pending} waiting to be kept, {skipped} skipped", job.name);
    for item in &report.skipped {
        let on = item.screen.map_or_else(|| "a screen not connected".to_string(), |n| format!("screen {n}"));
        log::info!("display settings skipped: {} on {on}: {:?}", item.what, item.why);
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
    /// A change that doesn't wait was made unsaved.
    unsaved: bool,
    changed: bool,
}

impl<S> Default for Writes<S> {
    fn default() -> Self {
        Writes { before: None, risky: Vec::new(), stay: Vec::new(), unsaved: false, changed: false }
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
/// the display worker, never the tray thread. A panic part way still hands over what was written,
/// so what waits to be kept goes back.
fn run_set(settings: &DisplaySettings) -> displays::SetDone {
    let mut writes: Writes<Snapshot> = Writes::default();
    let mut report = Report::default();
    if catch_unwind(AssertUnwindSafe(|| write_screens(settings, &mut writes, &mut report))).is_err() {
        log::info!("display settings: the display writes stopped");
        report.skipped.push(stopped_item(STOPPED));
    }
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
    displays::SetDone { before, risky: writes.risky, unsaved, changed: writes.changed, report }
}

fn write_screens(settings: &DisplaySettings, writes: &mut Writes<Snapshot>, report: &mut Report) {
    let now = screens_now();
    report.skipped.extend(wd::missing(settings, &now));
    let plan = wd::on_screens(settings, &now);
    report.skipped.extend(plan.skipped.iter().cloned());
    // With a change that waits to be kept, nothing is saved until it is.
    let risky = plan.steps.iter().any(|s| s.write.risky());
    let mut unturned: Vec<String> = Vec::new();
    for (i, step) in plan.steps.iter().enumerate() {
        let Write::Display(change) = step.write else { continue };
        if wd::needs_turn(&plan.steps, i, &unturned) {
            report.skipped.push(step.item(Some(wd::NOT_TURNED.into())));
            continue;
        }
        let save = !change.risky() && !risky;
        let done = seam::display::apply_as(&step.id, change, save).map(|a| (a.before, a.changed));
        if !writes.record(step, change, save, done, report) && matches!(change, Change::Rotation(_)) {
            unturned.push(step.id.clone());
        }
    }
}

/// Color profile, brightness and monitor controls, on their workers, for the screens in use.
fn run_levels(settings: &DisplaySettings, asker: &ddc::Asker) -> Report {
    let now = screens_now();
    let saved = |s: &ScreenView| s.active && settings.screens.contains_key(&s.key);
    let (read, _) = read_workers(&settings.keeps, &now, &saved, asker);
    let plan = wd::on_workers(settings, &now, &read);
    let mut report = Report { skipped: plan.skipped, ..Report::default() };
    for step in &plan.steps {
        match write_on_worker(step, asker) {
            Ok(()) => report.set.push(step.item(None)),
            Err(why) => report.skipped.push(step.item(Some(why))),
        }
    }
    report
}

fn message(reply: Reply) -> Result<Value, String> {
    reply.map_err(|e| e.message)
}

/// One write on the brightness or color worker.
fn write_on_worker(step: &WriteStep, asker: &ddc::Asker) -> Result<(), String> {
    let id = step.id.clone();
    let done = match &step.write {
        Write::Brightness(level) => asker.ask(ddc::Work::Set { id: Some(id), level: *level }),
        Write::Control(code, value) => asker.ask(ddc::Work::Code { id, code: *code, value: *value }),
        Write::ColorProfile(file) => color::ask_and_wait(color::Work::Default { id, file: file.clone(), hdr: false }),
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
    asker: &ddc::Asker,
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
        let state = message(asker.ask(ddc::Work::Get))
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
            let list = message(color::ask_and_wait(color::Work::List { id: s.id.clone() }))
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
            let values = message(asker.ask(ddc::Work::Values { id: s.id.clone(), all: false }))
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
    let (mons, inactive, asker) = (app.mons.clone(), app.inactive.clone(), ddc::Asker::of(app));
    let (sig, id, owner) = (app.sig.clone(), id.to_string(), app.hwnd.0 as isize);
    log::info!("workspace {}: reading the screens' settings", ws.name);
    let answer = reply.clone();
    let spawned = std::thread::Builder::new().name("seam-display-capture".into()).spawn(move || {
        let now = seam::display::screens(&mons, &inactive);
        let (read, failed) = read_workers(&keeps, &now, &|s| s.active, &asker);
        let screens = wd::capture(&keeps, &BTreeMap::new(), &now, &read);
        CAPTURED.lock().unwrap_or_else(|e| e.into_inner()).push(Captured { sig, id, screens, failed, reply: answer });
        unsafe {
            let _ = PostMessageW(Some(HWND(owner as *mut _)), WM_APP_DISPLAY_SET, WPARAM(0), LPARAM(0));
        }
    });
    spawned.is_err().then(|| busy("Couldn't read the screens"))
}

/// Save what a capture read into its workspace, as it is now: an edit meanwhile keeps its
/// switches and checklist. Screens saved before that aren't connected now stay.
fn save_capture(app: &mut App, done: Captured) {
    let Captured { sig, id, screens, failed, reply } = done;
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
}
