//! Display presets on the tray's side: saved from the screens as they are, and applied through the
//! same job a workspace's display settings go through, with no window moved. What to change is
//! `seam::workspace::preset`'s and `display`'s to decide; this keeps the list and starts the job.

use super::*;
use seam::workspace::preset::{self as presets, DisplayPreset, MAX_PRESETS, PRESET_KEEPS};

/// What a save of the screens makes of them.
pub(super) enum Save {
    /// A new preset with this name.
    New(String),
    /// The preset with this id, read again.
    Update(String),
}

/// An apply of a preset, for its job: who is told when it is done.
pub(super) struct Applying {
    reply: Option<Sender<Reply>>,
    /// Nobody else says what it did, so the tray does, in a balloon.
    say: bool,
    /// Why the job was refused before it began (a change waits to be kept, the worker is busy,
    /// Seam is quitting), so nothing was applied.
    refused: Option<String>,
}

impl Applying {
    pub(super) fn new(reply: Option<Sender<Reply>>, say: bool) -> Self {
        Applying { reply, say, refused: None }
    }

    pub(super) fn refuse(&mut self, why: String) {
        self.refused = Some(why);
    }

    /// The Seam window waits for the answer.
    pub(super) fn waited_for(&self) -> bool {
        self.reply.is_some()
    }
}

/// The title of every notice for a preset that wasn't applied.
const NOT_APPLIED: &str = "Preset not applied";

const NO_SUCH: &str = "no such display preset on this desk";

fn not_found() -> Reply {
    Err(RpcError::new(api::NOT_FOUND, NO_SUCH))
}

/// This desk's presets, in the order they were saved.
pub(in crate::app) fn desk_presets(app: &App) -> Vec<DisplayPreset> {
    app.cfg.desks.get(&app.sig).map(|d| d.display_presets.clone()).unwrap_or_default()
}

/// Make `list` the presets of desk `sig`. The shortcuts follow.
fn store(app: &mut App, sig: &str, list: &[DisplayPreset]) -> Reply {
    patch_config(app, &json!({ "desks": { sig: { "display_presets": list } } }))
}

/// `display.preset.list`
pub(in crate::app) fn list(app: &App) -> Reply {
    Ok(json!({ "presets": desk_presets(app) }))
}

/// `display.preset.save`: the screens as they are now, every line of the checklist but the monitor
/// controls. `None` when a
/// worker took it and will answer.
pub(in crate::app) fn save(app: &App, name: String, reply: Sender<Reply>) -> Option<Reply> {
    if desk_presets(app).len() >= MAX_PRESETS {
        return Some(refused(format!("A desk keeps up to {MAX_PRESETS} presets")));
    }
    read_into(app, &name, PRESET_KEEPS.to_vec(), Saves::Preset(Save::New(name.clone())), reply)
}

/// `display.preset.update`: read what the preset keeps off the screens again.
pub(in crate::app) fn update(app: &App, id: &str, reply: Sender<Reply>) -> Option<Reply> {
    let Some(preset) = desk_presets(app).into_iter().find(|p| p.id == id) else { return Some(not_found()) };
    read_into(app, &preset.name, PRESET_KEEPS.to_vec(), Saves::Preset(Save::Update(id.to_string())), reply)
}

/// `display.preset.rename`
pub(in crate::app) fn rename(app: &mut App, id: &str, name: &str) -> Reply {
    let list = desk_presets(app);
    let name = presets::renamed_to(&list, id, name);
    let Some(next) = presets::changed(&list, id, |p| p.name = name.clone()) else { return not_found() };
    let sig = app.sig.clone();
    store(app, &sig, &next).map(|_| json!({ "ok": true, "name": name }))
}

/// `display.preset.delete`
pub(in crate::app) fn delete(app: &mut App, id: &str) -> Reply {
    let list = desk_presets(app);
    if !list.iter().any(|p| p.id == id) {
        return not_found();
    }
    let sig = app.sig.clone();
    store(app, &sig, &presets::without(&list, id)).map(|_| json!({ "ok": true }))
}

/// Save what a capture read into its preset, as the preset is now. Screens saved before that
/// aren't connected now stay.
pub(super) fn saved(
    app: &mut App,
    sig: String,
    save: Save,
    screens: BTreeMap<String, SavedScreen>,
    failed: Vec<Item>,
    reply: Sender<Reply>,
) {
    let Some(desk) = app.cfg.desks.get(&sig) else {
        let _ = reply.send(refused("This desk has no presets"));
        return;
    };
    if screens.is_empty() {
        let _ = reply.send(refused("No screen is in use to save"));
        return;
    }
    let list = desk.display_presets.clone();
    let count = screens.len();
    let (next, kept) = match save {
        Save::New(_) if list.len() >= MAX_PRESETS => {
            let _ = reply.send(refused(format!("A desk keeps up to {MAX_PRESETS} presets")));
            return;
        }
        Save::New(name) => {
            let keeps = PRESET_KEEPS.to_vec();
            let settings = DisplaySettings { keeps, screens, saved_at: unix_now(), ..DisplaySettings::default() };
            let made = presets::new_preset(&list, &name, settings);
            let kept = (made.id.clone(), made.name.clone());
            (Some([list, vec![made]].concat()), kept)
        }
        Save::Update(id) => {
            let next = presets::updated(&list, &id, &screens, unix_now());
            let name = list.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
            (next, (id, name))
        }
    };
    let Some(next) = next else {
        let _ = reply.send(not_found());
        return;
    };
    let (id, name) = kept;
    let answer = store(app, &sig, &next).map(|_| {
        log::info!("display preset {name}: {count} screens' settings saved, {} reads failed", failed.len());
        json!({ "ok": true, "id": id, "name": name, "screens": count, "failed": failed })
    });
    let _ = reply.send(answer);
}

/// The job that puts a preset's settings on the screens: built as a workspace switch's is, with no
/// windows waiting on it.
pub(super) fn job_for(preset: &DisplayPreset, asker: ddc::Asker, from_panel: bool, applying: Applying) -> DisplayJob {
    let mut job = DisplayJob::new(&preset.name, preset.to_apply(), None, from_panel, asker);
    job.preset = Some(applying);
    job
}

const SAFE_MODE: &str =
    "Seam is in safe mode, so it isn't changing your screens. Leave safe mode, or apply it from the Seam window";

/// `display.preset.apply`, a shortcut or the tray menu. `reply` is answered when the screens are
/// set; `say` has the tray say what it did, for a call nobody waits on. `None` when it started.
pub(in crate::app) fn apply(
    app: &mut App,
    id: &str,
    from_panel: bool,
    reply: Option<Sender<Reply>>,
    say: bool,
) -> Option<Reply> {
    let Some(preset) = desk_presets(app).into_iter().find(|p| p.id == id) else { return Some(not_found()) };
    // From a shortcut, the tray or another app a preset is an automatic write; the Seam window's is the user's own.
    if seam::safe::stopped(seam::safe::Auto::Switch { from_panel }) {
        log::info!("display preset {id}: safe mode, not applied");
        return Some(refused(SAFE_MODE));
    }
    if let Some(refusal) = still_setting(app) {
        return Some(refusal);
    }
    let job = job_for(&preset, ddc::Asker::of(app), from_panel, Applying::new(reply, say));
    start_job(app, job);
    None
}

/// A shortcut or the tray menu: apply the preset and say what it did.
pub(in crate::app) fn apply_from_key(app: &mut App, id: &str) {
    if let Some(Err(e)) = apply(app, id, false, None, true) {
        log::info!("display preset: {}", e.message);
        // Refused by safe mode, the click leaves it, as the switch's notice does.
        let click = if e.message == SAFE_MODE { BalloonAction::LeaveSafeMode } else { BalloonAction::None };
        notify(app, NOT_APPLIED, &e.message, click);
    }
}

/// The screens are set: answer whoever waits, and say it when nobody else does.
pub(super) fn finished(app: &mut App, name: &str, report: &Report, applying: Applying) {
    let Applying { reply, say, refused: why } = applying;
    let notice = match &why {
        Some(why) => (NOT_APPLIED.to_string(), why.clone()),
        None => presets::applied(name, report),
    };
    if let Some(reply) = reply {
        let _ = reply.send(answer(name, report, why));
    }
    if say {
        notify(app, &notice.0, &notice.1, BalloonAction::None);
    }
}

/// What a call that waited for the apply is told: the refusal when the job never began, else what
/// was done. Decided by what the job said, never by what its report looks like.
fn answer(name: &str, report: &Report, refusal: Option<String>) -> Reply {
    match refusal {
        Some(why) => Err(RpcError::new(api::REFUSED, why)),
        None => Ok(json!({ "ok": true, "name": name, "display": report })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_job_that_said_it_was_refused_is_answered_as_refused() {
        // The same item a refused job has: no screen, no key.
        let stopped = Item { screen: None, key: String::new(), what: "screens".into(), why: Some("Stopped".into()) };
        let report = Report { skipped: vec![stopped], ..Report::default() };
        // A change to the screens that stopped midway has it too, and did run.
        let ran = answer("Night", &report, None).unwrap();
        assert_eq!(ran["ok"], true);
        assert_eq!(ran["display"]["skipped"][0]["what"], "screens");
        let refused = answer("Night", &report, Some("Keep or undo the last change first".into())).unwrap_err();
        assert_eq!((refused.code, refused.message.as_str()), (api::REFUSED, "Keep or undo the last change first"));
        // A refusal says what it is, and the job takes it from the worker's reason.
        let mut applying = Applying::new(None, false);
        assert!(applying.refused.is_none());
        applying.refuse("Seam is quitting".into());
        assert_eq!(applying.refused.as_deref(), Some("Seam is quitting"));
    }
}
