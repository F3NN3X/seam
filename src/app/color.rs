//! Color profiles. Windows takes a moment to read or change what a screen has, and the tray
//! thread runs the mouse hook, so one worker does each request in turn and answers it itself.

use super::*;
use seam::display::color::{ColorList, Raw};
use seam::display::history::{self, Draft, Source};
use seam::display::icc;
use seam::display::wcs::{self, Target, Which};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::Receiver;

/// What the worker is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Work {
    List {
        id: String,
    },
    Add {
        id: String,
        path: String,
    },
    /// `source` is what asked, for the history.
    Default {
        id: String,
        file: String,
        hdr: bool,
        source: Source,
    },
    Remove {
        id: String,
        file: String,
    },
    Uninstall {
        file: String,
    },
    PerUser {
        id: String,
        on: bool,
    },
}

struct Job {
    work: Work,
    reply: Sender<Reply>,
}

static WORKER: OnceLock<Sender<Job>> = OnceLock::new();

fn run(queue: Receiver<Job>) {
    while let Ok(Job { work, reply }) = queue.recv() {
        let writes = !matches!(work, Work::List { .. });
        let done = do_work(&work);
        // A read is logged only when it fails.
        if writes || done.is_err() {
            let how = match &done {
                Ok(_) => "done".to_string(),
                Err(e) => format!("refused, {}", e.message),
            };
            log::info!("color: {work:?}: {how}");
        }
        let _ = reply.send(done);
    }
}

const NOT_ON: &str = "That screen isn't on";

fn do_work(work: &Work) -> Reply {
    let targets = wcs::targets();
    let find = |id: &str| targets.iter().find(|t| t.id.eq_ignore_ascii_case(id)).ok_or_else(|| NOT_ON.to_string());
    let done = |result: Result<serde_json::Value, String>| result.or_else(refused);
    let ok = |()| json!({ "ok": true });
    match work {
        Work::List { id } => done(find(id).and_then(list).map(|list| json!(list))),
        Work::Add { id, path } => done(find(id).and_then(|t| add(t, path))),
        Work::Default { id, file, hdr, source } => {
            done(find(id).and_then(|t| set_default(t, file, *hdr, *source)).map(ok))
        }
        Work::Remove { id, file } => done(find(id).and_then(|t| wcs::untie(t, file, Which::Sdr)).map(ok)),
        Work::Uninstall { file } => done(uninstall(&targets, file).map(ok)),
        Work::PerUser { id, on } => done(find(id).and_then(|t| wcs::set_per_user(t, *on)).map(ok)),
    }
}

/// Make a file the screen's default, and note an account default that changed in the history.
fn set_default(t: &Target, file: &str, hdr: bool, source: Source) -> Result<(), String> {
    // What it was, when it can be read; the HDR default isn't one the history keeps.
    let before = (!hdr).then(|| wcs::read(t).ok().map(|raw| raw.default_file().cloned().unwrap_or_default())).flatten();
    wcs::make_default(t, file, hdr)?;
    if let Some(before) = before.filter(|b| !b.eq_ignore_ascii_case(file)) {
        let (before, after) = (history::Value::Profile { file: before }, history::Value::Profile { file: file.into() });
        history::record(source, &[Draft { screen: t.id.clone(), before, after }]);
    }
    Ok(())
}

fn list(t: &Target) -> Result<ColorList, String> {
    let raw = wcs::read(t)?;
    Ok(ColorList { per_user: raw.per_user, profiles: raw.view(wcs::name_of), hdr_capable: t.hdr_capable })
}

/// Check a profile file, then add it to the screen, as its default if the screen had none.
fn add(t: &Target, path: &str) -> Result<serde_json::Value, String> {
    let path = PathBuf::from(path);
    let file = path.file_name().and_then(|f| f.to_str()).ok_or("That isn't a color profile file")?;
    let bytes = wcs::read_local(&path)?;
    icc::name_of(&bytes, file)?;
    // A default that couldn't be read is not a screen with none.
    let had_default = wcs::read(t)?.default_file().is_some();
    let file = wcs::add(t, &bytes, &path)?;
    if !had_default {
        wcs::make_default(t, &file, false)?;
    }
    Ok(json!({ "ok": true, "file": file }))
}

/// What a screen had of a profile, to give it back if the profile can't be taken out of Windows.
struct Had<'a> {
    screen: &'a Target,
    listed: bool,
    default: bool,
    per_user: bool,
    hdr: bool,
    hdr_default: bool,
}

impl Had<'_> {
    fn of<'a>(screen: &'a Target, raw: &Raw, file: &str) -> Had<'a> {
        let same = |f: &String| f.eq_ignore_ascii_case(file);
        Had {
            screen,
            listed: raw.user.iter().any(same),
            default: raw.user_default.iter().any(same),
            per_user: raw.per_user,
            hdr: raw.hdr.iter().any(same),
            hdr_default: raw.hdr_default.iter().any(same),
        }
    }

    /// Put back what can be: the association, the default, the HDR ones and the per-user switch. Where
    /// the profile stood in the list can't be.
    fn give_back(&self, file: &str) {
        let t = self.screen;
        let put = |what: &str, done: Result<(), String>| {
            if let Err(why) = done {
                log::info!("color: couldn't give {file} back to {} ({what}): {why}", t.id);
            }
        };
        if self.listed {
            put("tie", wcs::tie(t, file, false));
            if self.default {
                put("default", wcs::make_default(t, file, false));
            }
            if !self.per_user {
                put("per user", wcs::set_per_user(t, false));
            }
        }
        if self.hdr {
            put("HDR tie", wcs::tie(t, file, true));
            if self.hdr_default {
                put("HDR default", wcs::make_default(t, file, true));
            }
        }
    }
}

/// Take a profile out of Windows, if it is a screen profile that no more than one screen uses, that
/// isn't set for every account, and that the registry doesn't tie to any other screen, plugged in or
/// not. The screen that has it has it taken off first, and the profile is read for again before the
/// file goes; whatever stops it gets the screen its profile back.
fn uninstall(targets: &[Target], file: &str) -> Result<(), String> {
    wcs::installed_name(file)?;
    const EVERYONE: &str = "That profile is set for every account, and only Windows can remove it";
    let same = |f: &String| f.eq_ignore_ascii_case(file);
    let mut had = Vec::new();
    for t in targets {
        let raw = wcs::read(t)?;
        if raw.system.iter().chain(raw.system_default.iter()).any(same) {
            return Err(EVERYONE.into());
        }
        if raw.uses(file) {
            had.push(Had::of(t, &raw, file));
        }
    }
    if had.len() > 1 {
        return Err("Another screen uses this profile".into());
    }
    let unchecked = |why: String| format!("Seam couldn't check the other screens: {why}");
    let mine: Vec<String> = had.iter().map(|h| h.screen.registry_id()).collect();
    for hit in wcs::tied_in_registry(file).map_err(unchecked)? {
        if hit.system {
            return Err(EVERYONE.into());
        }
        if !mine.iter().any(|m| m.eq_ignore_ascii_case(&hit.id)) {
            let active = targets.iter().any(|t| t.registry_id().eq_ignore_ascii_case(&hit.id));
            return Err(if active {
                "Another screen uses this profile"
            } else {
                "A screen that isn't on uses this profile"
            }
            .into());
        }
    }
    let give_back = |had: &[Had]| had.iter().for_each(|h| h.give_back(file));
    for h in &had {
        if let Err(why) = wcs::untie(h.screen, file, Which::Both) {
            give_back(&had);
            return Err(why);
        }
    }
    // Windows is asked again: a call that said it took the profile off may not have.
    let mut still = wcs::tied_in_registry(file).map_err(unchecked).map(|hits| !hits.is_empty());
    for t in targets {
        still = still.and_then(|now| Ok(now || wcs::read(t)?.uses(file)));
    }
    match still {
        Ok(false) => {}
        other => {
            give_back(&had);
            return Err(other.err().unwrap_or_else(|| "Windows still lists that profile for a screen".into()));
        }
    }
    wcs::uninstall(file).inspect_err(|_| give_back(&had))
}

/// Ask the worker and wait for its answer, 20 s at most and never past `until`. Never on the tray
/// thread.
pub(super) fn ask_and_wait(work: Work, until: Option<Instant>) -> Reply {
    let (reply, answer) = std::sync::mpsc::channel();
    if let Some(refusal) = ask(work, reply) {
        return refusal;
    }
    let waits = Duration::from_secs(20);
    let waits = until.map_or(waits, |until| until.saturating_duration_since(Instant::now()).min(waits));
    answer.recv_timeout(waits).unwrap_or_else(|_| busy("Windows didn't answer in time"))
}

/// Queue a request for the worker. `None` when it took it and will answer.
pub(super) fn ask(work: Work, reply: Sender<Reply>) -> Option<Reply> {
    if !matches!(work, Work::List { .. }) {
        log::info!("color: asked {work:?}");
    }
    let queue = WORKER.get_or_init(|| {
        let (queue, jobs) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("seam-color".into()).spawn(move || run(jobs));
        queue
    });
    queue.send(Job { work, reply }).is_err().then(|| busy("Couldn't start asking Windows about color profiles"))
}
