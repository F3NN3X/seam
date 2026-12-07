//! Color profiles. Windows takes a moment to read or change what a screen has, and the tray
//! thread runs the mouse hook, so one worker does each request in turn and answers it itself.

use super::*;
use seam::display::color::ColorList;
use seam::display::icc;
use seam::display::wcs::{self, Target, Which};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::Receiver;

/// What the worker is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Work {
    List { id: String },
    Add { id: String, path: String },
    Default { id: String, file: String, hdr: bool },
    Remove { id: String, file: String },
    Uninstall { file: String },
    PerUser { id: String, on: bool },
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
        Work::Default { id, file, hdr } => done(find(id).and_then(|t| wcs::make_default(t, file, *hdr)).map(ok)),
        Work::Remove { id, file } => done(find(id).and_then(|t| wcs::untie(t, file, Which::Sdr)).map(ok)),
        Work::Uninstall { file } => done(uninstall(&targets, file).map(ok)),
        Work::PerUser { id, on } => done(find(id).and_then(|t| wcs::set_per_user(t, *on)).map(ok)),
    }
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

/// Take a profile out of Windows, if it is a screen profile that no more than one screen uses and
/// that isn't set for every account. The screen that has it has it taken off first, and gets it back
/// if the file can't be deleted.
fn uninstall(targets: &[Target], file: &str) -> Result<(), String> {
    wcs::installed_name(file)?;
    const EVERYONE: &str = "That profile is set for every account, and only Windows can remove it";
    let same = |f: &String| f.eq_ignore_ascii_case(file);
    let mut users = Vec::new();
    for t in targets {
        let raw = wcs::read(t)?;
        if raw.system.iter().chain(raw.system_default.iter()).any(same) {
            return Err(EVERYONE.into());
        }
        if raw.uses(file) {
            users.push((t, raw.user_default.iter().any(same), raw.hdr.iter().any(same)));
        }
    }
    if users.len() > 1 {
        return Err("Another screen uses this profile".into());
    }
    if wcs::used_elsewhere(targets, file).map_err(|why| format!("Seam couldn't check the other screens: {why}"))? {
        return Err("A screen that isn't on uses this profile".into());
    }
    for (t, ..) in &users {
        wcs::untie(t, file, Which::Both)?;
    }
    wcs::uninstall(file).inspect_err(|_| {
        for (t, default, hdr) in &users {
            let back = wcs::tie(t, file, false)
                .and_then(|()| if *default { wcs::make_default(t, file, false) } else { Ok(()) })
                .and_then(|()| if *hdr { wcs::tie(t, file, true) } else { Ok(()) });
            if let Err(why) = back {
                log::info!("color: couldn't give {file} back to {}: {why}", t.id);
            }
        }
    })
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
