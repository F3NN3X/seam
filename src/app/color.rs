//! Color profiles. Windows takes a moment to read or change what a screen has, and the tray
//! thread runs the mouse hook, so one worker does each request in turn and answers it itself.

use super::*;
use seam::display::color::ColorList;
use seam::display::icc;
use seam::display::wcs::{self, Target};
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
        if writes {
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
    match work {
        Work::List { id } => done(Ok(match find(id) {
            Ok(t) => json!(list(t)),
            // A screen that is off has nothing tied to it.
            Err(_) => json!(ColorList::default()),
        })),
        Work::Add { id, path } => done(find(id).and_then(|t| add(t, path))),
        Work::Default { id, file, hdr } => {
            done(find(id).and_then(|t| wcs::make_default(t, file, *hdr)).map(|()| json!({ "ok": true })))
        }
        Work::Remove { id, file } => done(find(id).and_then(|t| wcs::untie(t, file)).map(|()| json!({ "ok": true }))),
        Work::Uninstall { file } => done(uninstall(&targets, file).map(|()| json!({ "ok": true }))),
        Work::PerUser { id, on } => {
            done(find(id).and_then(|t| wcs::set_per_user(t, *on)).map(|()| json!({ "ok": true })))
        }
    }
}

fn list(t: &Target) -> ColorList {
    let raw = wcs::read(t);
    ColorList { per_user: raw.per_user, profiles: raw.view(wcs::name_of), hdr_capable: t.hdr_capable }
}

/// Check a profile file, then add it to the screen, as its default if the screen had none.
fn add(t: &Target, path: &str) -> Result<serde_json::Value, String> {
    let path = PathBuf::from(path);
    let file = path.file_name().and_then(|f| f.to_str()).ok_or("That isn't a color profile file")?;
    let size = std::fs::metadata(&path).map_err(|_| "Seam couldn't read that file".to_string())?.len();
    if size > icc::MAX_BYTES {
        return Err("That file is too big to be a color profile".into());
    }
    let bytes = std::fs::read(&path).map_err(|_| "Seam couldn't read that file".to_string())?;
    icc::name_of(&bytes, file)?;
    let had_default = wcs::read(t).default_file().is_some();
    let file = wcs::add(t, &bytes, &path)?;
    if !had_default {
        wcs::make_default(t, &file, false)?;
    }
    Ok(json!({ "ok": true, "file": file }))
}

/// Take a profile out of Windows, unless more than one screen uses it. The one that does has it
/// taken off first.
fn uninstall(targets: &[Target], file: &str) -> Result<(), String> {
    let users: Vec<&Target> = targets.iter().filter(|t| wcs::read(t).uses(file)).collect();
    if users.len() > 1 {
        return Err("Another screen uses this profile".into());
    }
    for t in users {
        // One for every account stays tied, and removing the file will say if that is a problem.
        let _ = wcs::untie(t, file);
    }
    wcs::uninstall(file)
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
