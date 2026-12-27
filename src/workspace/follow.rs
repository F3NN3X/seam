//! A desk that uses another desk's workspaces: which workspaces and apps there are is shared, and
//! where each one goes is each desk's own. The follower keeps a real list, so only the two steps
//! here, `pull` and `push`, know about following. Both work on the raw JSON, so keys this build
//! doesn't know stay in place on both desks.

use super::copy::{ScreenMap, copy_workspaces, place_row};
use super::*;
use crate::config::{Config, Desk};

/// The fields of a `Workspace` both desks share. Its rows are shared one by one.
const SHARED: &[&str] = &["name", "hotkey", "launch_missing", "other_windows", "open_windows", "show_all"];
/// The fields of a `Workspace` that are each desk's own.
#[cfg(test)]
const OWN: &[&str] = &["id", "source", "windows", "zones", "scope", "display"];
/// The fields of a row both desks share: which app it is and how it starts.
const ROW_SHARED: &[&str] = &[
    "exe",
    "aumid",
    "class",
    "title_hint",
    "launch",
    "delay_ms",
    "wait_for_window",
    "place",
    "open_with",
    "item",
    "off",
    "send_to",
];
/// The fields of a row that are each desk's own: where the window goes and how it is shown.
#[cfg(test)]
const ROW_OWN: &[&str] = &[
    "row_id",
    "monitor",
    "target",
    "normal_rect",
    "pin",
    "shown",
    "z",
    "focused",
    "size_px",
    "size_mm",
    "captured_on",
    "stack",
    "float",
];

/// Why a desk can't follow another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowError {
    /// No other desk has that signature, or it has no workspaces.
    NoSource,
    /// The connected desk has workspaces already.
    HasWorkspaces,
    /// The connected desk follows a desk already.
    Following,
    /// The other desk follows one itself.
    SourceFollows,
    /// Another desk follows the connected one.
    Followed,
    /// One of the desks was never connected by a Seam that remembers its screens.
    ScreensUnknown,
}

impl FollowError {
    pub fn message(self) -> &'static str {
        match self {
            FollowError::NoSource => "No such desk, or it has no workspaces",
            FollowError::HasWorkspaces => "This desk already has workspaces",
            FollowError::Following => "This desk already uses the workspaces of another desk",
            FollowError::SourceFollows => "That desk uses the workspaces of another desk",
            FollowError::Followed => "Another desk uses the workspaces of this desk",
            FollowError::ScreensUnknown => "That desk's screens aren't known yet",
        }
    }
}

/// The desks that use the workspaces of `sig`.
pub fn followers(cfg: &Config, sig: &str) -> Vec<String> {
    let follows = |d: &Desk| d.workspaces_from.as_deref() == Some(sig);
    cfg.desks.iter().filter(|(_, d)| follows(d)).map(|(sig, _)| sig.clone()).collect()
}

/// Whether `here` may follow `from`: another desk that is there, and one level only.
pub(super) fn may_link(cfg: &Config, here: &str, from: &str) -> Result<(), FollowError> {
    let source = cfg.desks.get(from).filter(|_| here != from).ok_or(FollowError::NoSource)?;
    if source.workspaces_from.is_some() {
        return Err(FollowError::SourceFollows);
    }
    if !followers(cfg, here).is_empty() {
        return Err(FollowError::Followed);
    }
    Ok(())
}

/// The desks whose workspaces the connected one could use, in the order `copy_sources` has them.
pub fn follow_sources(cfg: &Config, here: &str, here_count: usize) -> Vec<String> {
    let mut found = copy_sources(cfg, here, here_count);
    found.retain(|from| may_link(cfg, here, from).is_ok());
    found
}

/// The saved workspaces without what pairs them with another desk's.
pub fn unpaired(saved: &[Value]) -> Vec<Value> {
    let mut saved = without_row_ids(saved);
    for fields in saved.iter_mut().filter_map(Value::as_object_mut) {
        fields.remove("source");
    }
    saved
}

fn without_row_ids(saved: &[Value]) -> Vec<Value> {
    let mut saved = saved.to_vec();
    for ws in &mut saved {
        let rows = ws.get_mut("windows").and_then(Value::as_array_mut).into_iter().flatten();
        rows.filter_map(Value::as_object_mut).for_each(|row| {
            row.remove("row_id");
        });
    }
    saved
}

/// Whether two saved workspaces are the same but for what pairs them with another desk's, which
/// a save adds to a new row.
pub fn same_saved(a: &Value, b: &Value) -> bool {
    a == b || unpaired(std::slice::from_ref(a)) == unpaired(std::slice::from_ref(b))
}

impl Workspace {
    /// The workspace as one of its own, for a duplicate, an export or an import.
    pub fn unpair(&mut self) {
        self.source = None;
        self.windows.iter_mut().for_each(|r| r.row_id = None);
    }
}

/// An edit of `old` keeps what pairs it with another desk's workspace, whatever a client sent: a
/// row sent without its id gets it back from the row it equals.
pub fn keep_pairs(old: &Workspace, new: &mut Workspace) {
    new.source.clone_from(&old.source);
    let mut used: HashSet<String> = new.windows.iter().filter_map(|r| r.row_id.clone()).collect();
    for row in new.windows.iter_mut().filter(|r| r.row_id.is_none()) {
        let same = |o: &&Rule| {
            o.row_id.as_ref().is_some_and(|id| !used.contains(id)) && Rule { row_id: None, ..(*o).clone() } == *row
        };
        let id = old.windows.iter().find(same).and_then(|o| o.row_id.clone());
        used.extend(id.clone());
        row.row_id = id;
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn rows_of(ws: &Value) -> &[Value] {
    ws.get("windows").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn set(v: &mut Value, key: &str, value: Value) {
    if let Some(fields) = v.as_object_mut() {
        fields.insert(key.into(), value);
    }
}

/// `keys` of `to` become what they are in `from`, and one `from` leaves out goes.
fn share(from: &Value, to: &mut Value, keys: &[&str]) {
    let Some(fields) = to.as_object_mut() else { return };
    for key in keys {
        match from.get(*key) {
            Some(value) => {
                fields.insert((*key).into(), value.clone());
            }
            None => {
                fields.remove(*key);
            }
        }
    }
}

/// What a row starts, so a row that lost its id is found again.
fn app_of(row: &Value) -> String {
    ["exe", "aumid", "class", "item"].map(|k| row.get(k).map_or_else(String::new, Value::to_string)).join("\u{1}")
}

/// Give each row of a workspace that has no id, or an earlier row's, one of its own that isn't in
/// `other` either. The same rows get the same ids on every PC, so two that share a settings folder
/// agree.
fn give_row_ids(ws: &mut Value, source_id: &str, other: &HashSet<String>) {
    let mut taken = HashSet::new();
    let without: Vec<usize> = rows_of(ws)
        .iter()
        .enumerate()
        .filter(|(_, row)| !text(row, "row_id").is_some_and(|id| taken.insert(id.to_string())))
        .map(|(i, _)| i)
        .collect();
    taken.extend(other.iter().cloned());
    let Some(rows) = ws.get_mut("windows").and_then(Value::as_array_mut) else { return };
    for i in without {
        let app = app_of(&rows[i]);
        let id = (0u32..)
            .map(|n| format!("r_{:08x}", stamp_key(&format!("{source_id}\u{1}{app}\u{1}{n}"))))
            .find(|id| !taken.contains(id))
            .unwrap_or_default();
        taken.insert(id.clone());
        set(&mut rows[i], "row_id", Value::String(id));
    }
}

fn row_ids(ws: &Value) -> HashSet<String> {
    rows_of(ws).iter().filter_map(|r| text(r, "row_id")).map(String::from).collect()
}

/// Rows without an id take the one of a row of the same app on the other desk that no row here has,
/// in order: a client that doesn't know the ids sent them back without.
fn adopt_row_ids(ws: &mut Value, other: &Value) {
    let mine = row_ids(ws);
    let mut free: Vec<(String, String)> = rows_of(other)
        .iter()
        .filter_map(|r| Some((app_of(r), text(r, "row_id")?.to_string())))
        .filter(|(_, id)| !mine.contains(id))
        .collect();
    let rows = ws.get_mut("windows").and_then(Value::as_array_mut).into_iter().flatten();
    for row in rows.filter(|r| text(r, "row_id").is_none()) {
        let app = app_of(row);
        if let Some(at) = free.iter().position(|(a, _)| *a == app) {
            set(row, "row_id", Value::String(free.remove(at).1));
        }
    }
}

/// `to` takes over what is shared of `from`: its fields, and its rows in their order. A row `to`
/// has keeps its place there, one it hasn't is placed through `map`, or is what `before` says it
/// was there. Rows `from` doesn't have go. Both have their row ids.
fn take_over(from: &Value, to: &mut Value, map: &ScreenMap, before: &dyn Fn(&str) -> Option<Value>) {
    share(from, to, SHARED);
    let old = rows_of(to).to_vec();
    let of = |id: &str| old.iter().find(|r| text(r, "row_id") == Some(id));
    let is_focused = |r: &Value| r.get("focused").and_then(Value::as_bool) == Some(true);
    let kept = |r: &&Value| rows_of(from).iter().any(|f| text(f, "row_id") == text(r, "row_id"));
    let mut focused = old.iter().filter(kept).any(is_focused);
    let mut rows = Vec::with_capacity(rows_of(from).len());
    for row in rows_of(from) {
        let id = text(row, "row_id").unwrap_or_default();
        if let Some(mine) = of(id) {
            let mut mine = mine.clone();
            share(row, &mut mine, ROW_SHARED);
            rows.push(mine);
            continue;
        }
        let mut new = match before(id) {
            Some(mut was) => {
                share(row, &mut was, ROW_SHARED);
                was
            }
            None => {
                let mut new = row.clone();
                if let Some(fields) = new.as_object_mut() {
                    place_row(fields, map);
                }
                new
            }
        };
        // At most one row has the focus, and it stays with the one that had it.
        if is_focused(&new) {
            if focused {
                set(&mut new, "focused", Value::Bool(false));
            }
            focused = true;
        }
        rows.push(new);
    }
    if !(rows.is_empty() && to.get("windows").is_none()) {
        set(to, "windows", Value::Array(rows));
    }
}

/// Every workspace id of every desk, as ids are unique across them.
fn all_ids(cfg: &Config) -> Vec<String> {
    cfg.desks.values().flat_map(|d| &d.workspaces).filter_map(|w| text(w, "id")).map(String::from).collect()
}

/// A workspace of `from` as a new one for the other desk, placed through `map`.
fn arriving(from: &Value, map: &ScreenMap, id: String) -> Option<Value> {
    let mut new = copy_workspaces(std::slice::from_ref(from), map, &[], || id.clone()).pop()?;
    if let Some(fields) = new.as_object_mut() {
        fields.remove("source");
    }
    Some(new)
}

/// The follower's list takes over what the source's has now. `None` when the screens of one of the
/// desks aren't known, which leaves everything as it was.
fn pull(cfg: &mut Config, here: &str, from: &str, new_id: &mut dyn FnMut(&[String]) -> String) -> Option<()> {
    let (mine, source) = (cfg.desks.get(here)?, cfg.desks.get(from)?);
    let map = ScreenMap::between(&source.screens, &mine.screens)?;
    let mut theirs = source.workspaces.clone();
    let mut left: Vec<Option<Value>> = mine.workspaces.iter().cloned().map(Some).collect();
    let mut ids = all_ids(cfg);
    let mut list = Vec::with_capacity(theirs.len());
    for ws in &mut theirs {
        let Some(id) = text(ws, "id").map(String::from) else { continue };
        let paired = left.iter_mut().find(|w| w.as_ref().is_some_and(|w| text(w, "source") == Some(&id)));
        let paired = paired.and_then(Option::take);
        // One this build can't read is another Seam's to change, so its pair stays as it is.
        if parse(ws).is_none() {
            list.extend(paired);
            continue;
        }
        give_row_ids(ws, &id, &HashSet::new());
        match paired {
            Some(mut mine) => {
                if parse(&mine).is_some() {
                    adopt_row_ids(&mut mine, ws);
                    take_over(ws, &mut mine, &map, &|_| None);
                }
                list.push(mine);
            }
            None => {
                let new = new_id(&ids);
                ids.push(new.clone());
                let Some(mut new) = arriving(ws, &map, new) else { continue };
                set(&mut new, "source", Value::String(id));
                list.push(new);
            }
        }
    }
    // One the source no longer has goes. One that never was there waits for the next push.
    list.extend(left.into_iter().flatten().filter(|w| text(w, "source").is_none() || parse(w).is_none()));
    cfg.desks.get_mut(here)?.workspaces = list;
    cfg.desks.get_mut(from)?.workspaces = theirs;
    Some(())
}

/// What was taken off the source, as it was there, so an Undo on the follower brings it back with
/// the places it had.
#[derive(Clone, Debug, Default)]
struct Removed {
    /// By the workspace's id.
    workspaces: BTreeMap<String, Value>,
    /// By the workspace's id and the row's.
    rows: BTreeMap<(String, String), Value>,
}

impl Removed {
    fn note_rows(&mut self, id: &str, old: &Value, new: &Value) {
        let now = row_ids(new);
        for row in rows_of(old) {
            if let Some(row_id) = text(row, "row_id").filter(|r| !now.contains(*r)) {
                self.rows.insert((id.to_string(), row_id.to_string()), row.clone());
            }
        }
    }
}

/// The source's list takes over what the follower's has now.
fn push(
    cfg: &mut Config,
    here: &str,
    from: &str,
    removed: &mut Removed,
    new_id: &mut dyn FnMut(&[String]) -> String,
) -> Option<()> {
    let (mine, source) = (cfg.desks.get(here)?, cfg.desks.get(from)?);
    let map = ScreenMap::between(&mine.screens, &source.screens)?;
    let mut list = mine.workspaces.clone();
    let mut left: Vec<Option<Value>> = source.workspaces.iter().cloned().map(Some).collect();
    let mut ids = all_ids(cfg);
    let mut theirs = Vec::with_capacity(list.len());
    for ws in &mut list {
        let named = text(ws, "source").map(String::from);
        let paired =
            left.iter_mut().find(|w| w.as_ref().is_some_and(|w| named.is_some() && text(w, "id") == named.as_deref()));
        let paired = paired.and_then(Option::take);
        if parse(ws).is_none() || paired.as_ref().is_some_and(|w| parse(w).is_none()) {
            theirs.extend(paired);
            continue;
        }
        // One that was taken off it, or never was on it.
        let back = named.filter(|id| paired.is_some() || !ids.contains(id));
        let id = back.unwrap_or_else(|| new_id(&ids));
        ids.push(id.clone());
        let old = paired.or_else(|| removed.workspaces.remove(&id));
        if let Some(old) = &old {
            adopt_row_ids(ws, old);
        }
        give_row_ids(ws, &id, &old.as_ref().map(row_ids).unwrap_or_default());
        set(ws, "source", Value::String(id.clone()));
        let new = match old {
            Some(old) => {
                let mut new = old.clone();
                let before = |row: &str| removed.rows.get(&(id.clone(), row.to_string())).cloned();
                take_over(ws, &mut new, &map, &before);
                removed.note_rows(&id, &old, &new);
                Some(new)
            }
            None => arriving(ws, &map, id),
        };
        theirs.extend(new);
    }
    for old in left.into_iter().flatten() {
        match text(&old, "id").map(String::from) {
            Some(id) if parse(&old).is_some() => {
                removed.workspaces.insert(id, old);
            }
            _ => theirs.push(old),
        }
    }
    cfg.desks.get_mut(here)?.workspaces = list;
    cfg.desks.get_mut(from)?.workspaces = theirs;
    Some(())
}

/// What "Stop following" changed, for its Undo.
#[derive(Clone, Debug)]
struct Stopped {
    here: String,
    from: String,
    mine: Vec<Value>,
    theirs: Vec<Value>,
}

/// `here` keeps its list and no longer follows. The source loses its row ids with its last follower.
fn release(cfg: &mut Config, here: &str) -> Option<Stopped> {
    let desk = cfg.desks.get_mut(here)?;
    let from = desk.workspaces_from.take()?;
    let mine = std::mem::take(&mut desk.workspaces);
    desk.workspaces = unpaired(&mine);
    let last = followers(cfg, &from).is_empty();
    let theirs = cfg.desks.get_mut(&from).map(|source| {
        let theirs = source.workspaces.clone();
        if last {
            source.workspaces = without_row_ids(&theirs);
        }
        theirs
    });
    Some(Stopped { here: here.to_string(), from, mine, theirs: theirs.unwrap_or_default() })
}

/// A workspace a patch puts back on `sig`, a follower that isn't connected, after the source lost it
/// too: it no longer pairs with one there, so the next pull keeps it and the next push gives it back.
fn came_back_alone(was: &Config, next: &mut Config, sig: &str, from: &str) {
    let ids = |list: &[Value], key: &str| -> HashSet<String> {
        list.iter().filter_map(|w| text(w, key)).map(String::from).collect()
    };
    let there = next.desks.get(from).map(|d| ids(&d.workspaces, "id")).unwrap_or_default();
    let had = was.desks.get(sig).map(|d| ids(&d.workspaces, "id")).unwrap_or_default();
    let Some(desk) = next.desks.get_mut(sig) else { return };
    for ws in &mut desk.workspaces {
        let new = text(ws, "id").is_some_and(|id| !had.contains(id));
        if new && text(ws, "source").is_some_and(|id| !there.contains(id)) {
            *ws = unpaired(std::slice::from_ref(ws)).remove(0);
        }
    }
}

/// What the tray remembers of following while it runs. Nothing of it is saved.
#[derive(Debug, Default)]
pub struct Following {
    /// The desk whose list was pulled. Until then nothing is pushed, so a list that is behind
    /// never replaces a newer one on the source.
    pulled: Option<String>,
    /// The follower's list and the source's as they were last in step, to see which one changed.
    in_step: (Vec<Value>, Vec<Value>),
    removed: Removed,
    stopped: Option<Stopped>,
    /// Desks that were forgotten, and the ones that followed them, as they were.
    forgotten: BTreeMap<String, Desk>,
}

impl Following {
    /// Another desk is connected.
    pub fn arrived(&mut self) {
        self.pulled = None;
        self.removed = Removed::default();
        self.stopped = None;
    }

    /// The whole config was read again, so the source may be newer than the follower's list.
    pub fn reloaded(&mut self) {
        self.pulled = None;
    }

    /// Source to follower, for the connected desk, once until the next `arrived` or `reloaded`. A
    /// desk whose source is gone, or follows one itself, keeps what it has and stops following.
    /// Returns whether the config changed.
    pub fn pull(&mut self, cfg: &mut Config, here: &str, mut new_id: impl FnMut(&[String]) -> String) -> bool {
        if self.pulled.as_deref() == Some(here) {
            return false;
        }
        let Some(from) = cfg.desks.get(here).and_then(|d| d.workspaces_from.clone()) else { return false };
        // A desk that is itself followed can only come from two PCs that chose at once: the one that
        // follows it stops, when it is connected.
        if !cfg.desks.get(&from).is_some_and(|d| here != from && d.workspaces_from.is_none()) {
            return release(cfg, here).is_some();
        }
        let before = (cfg.desks[here].workspaces.clone(), cfg.desks[&from].workspaces.clone());
        if pull(cfg, here, &from, &mut new_id).is_none() {
            return false;
        }
        self.pulled = Some(here.to_string());
        self.note_in_step(cfg, here, &from);
        // One the source never had, or lost before an Undo here, goes to it with the next save.
        if cfg.desks[here].workspaces.iter().any(|w| text(w, "source").is_none() && parse(w).is_some()) {
            self.in_step.0.clear();
        }
        before != (cfg.desks[here].workspaces.clone(), cfg.desks[&from].workspaces.clone())
    }

    fn note_in_step(&mut self, cfg: &Config, here: &str, from: &str) {
        self.in_step = (cfg.desks[here].workspaces.clone(), cfg.desks[from].workspaces.clone());
    }

    /// Follower to source, before each save. Nothing until the connected desk was pulled. When only the
    /// source changed since, as by an Undo from while it was connected, the follower takes that over.
    pub fn push(&mut self, cfg: &mut Config, here: &str, mut new_id: impl FnMut(&[String]) -> String) {
        if self.pulled.as_deref() != Some(here) {
            return;
        }
        let Some(from) = cfg.desks.get(here).and_then(|d| d.workspaces_from.clone()) else { return };
        let Some(source) = cfg.desks.get(&from).filter(|d| d.workspaces_from.is_none()) else { return };
        let mine_changed = cfg.desks[here].workspaces != self.in_step.0;
        let theirs_changed = source.workspaces != self.in_step.1;
        let done = match (mine_changed, theirs_changed) {
            (false, false) => return,
            (false, true) => pull(cfg, here, &from, &mut new_id),
            (true, _) => push(cfg, here, &from, &mut self.removed, &mut new_id),
        };
        if done.is_some() {
            self.note_in_step(cfg, here, &from);
        }
    }

    /// The connected desk `here`, which has none, uses the workspaces of `from` from now on. Right
    /// after it stopped using them, it goes on as it was. Answers the ids of its workspaces.
    pub fn follow(
        &mut self,
        cfg: &mut Config,
        here: &str,
        from: &str,
        new_id: impl FnMut(&[String]) -> String,
    ) -> Result<Vec<String>, FollowError> {
        if cfg.desks.get(here).is_some_and(|d| d.workspaces_from.is_some()) {
            return Err(FollowError::Following);
        }
        may_link(cfg, here, from)?;
        if !self.resume(cfg, here, from) {
            let desk = |sig: &str| cfg.desks.get(sig);
            if desk(from).is_none_or(|d| list(&d.workspaces).is_empty()) {
                return Err(FollowError::NoSource);
            }
            if desk(here).is_some_and(|d| !list(&d.workspaces).is_empty()) {
                return Err(FollowError::HasWorkspaces);
            }
            if [here, from].iter().any(|sig| desk(sig).is_none_or(|d| d.screens.is_empty())) {
                return Err(FollowError::ScreensUnknown);
            }
            if let Some(desk) = cfg.desks.get_mut(here) {
                desk.workspaces_from = Some(from.to_string());
            }
        }
        self.pulled = None;
        self.pull(cfg, here, new_id);
        Ok(cfg.desks.get(here).map(|d| list(&d.workspaces)).unwrap_or_default().into_iter().map(|w| w.id).collect())
    }

    /// Undo of `stop`, while neither desk's workspaces changed since.
    fn resume(&mut self, cfg: &mut Config, here: &str, from: &str) -> bool {
        let Some(was) = self.stopped.take().filter(|s| s.here == here && s.from == from) else { return false };
        let now = |sig: &str| cfg.desks.get(sig).map(|d| unpaired(&d.workspaces));
        if now(here) != Some(unpaired(&was.mine)) || now(from) != Some(unpaired(&was.theirs)) {
            return false;
        }
        if let Some(desk) = cfg.desks.get_mut(here) {
            desk.workspaces = was.mine;
            desk.workspaces_from = Some(was.from);
        }
        if let Some(desk) = cfg.desks.get_mut(from) {
            desk.workspaces = was.theirs;
        }
        true
    }

    /// `here` keeps its workspaces as its own. False when it follows no desk.
    pub fn stop(&mut self, cfg: &mut Config, here: &str) -> bool {
        self.stopped = release(cfg, here);
        self.pulled = None;
        self.stopped.is_some()
    }

    /// `here`, connected or not, no longer follows, with no way back: an Undo takes its workspaces away.
    pub(super) fn end(&mut self, cfg: &mut Config, here: &str) {
        release(cfg, here);
        if self.pulled.as_deref() == Some(here) {
            self.pulled = None;
        }
    }

    /// A patch made `next` of `was`. It can end following and never start it. The followers of a
    /// desk it forgets keep what they have, and follow again when its Undo brings the desk back.
    pub fn patched(&mut self, was: &Config, next: &mut Config) {
        let sigs: Vec<String> = next.desks.keys().cloned().collect();
        for sig in &sigs {
            let before = was.desks.get(sig).and_then(|d| d.workspaces_from.clone());
            let Some(desk) = next.desks.get_mut(sig) else { continue };
            if before.is_some() && desk.workspaces_from.is_none() {
                desk.workspaces_from = before;
                release(next, sig);
                continue;
            }
            desk.workspaces_from = before;
            if let Some(from) = desk.workspaces_from.clone()
                && self.pulled.as_ref() != Some(sig)
            {
                came_back_alone(was, next, sig, &from);
                continue;
            }
            let Some(desk) = next.desks.get_mut(sig) else { continue };
            if desk.workspaces_from.is_none() {
                // An Undo from while it followed names workspaces it no longer pairs with.
                desk.workspaces.iter_mut().filter_map(Value::as_object_mut).for_each(|ws| {
                    ws.remove("source");
                });
            }
        }
        let gone: Vec<&String> = was.desks.keys().filter(|sig| !next.desks.contains_key(*sig)).collect();
        if !gone.is_empty() {
            self.forgotten.clear();
        }
        for sig in gone {
            for sig in followers(was, sig).iter().chain([sig]) {
                self.forgotten.extend(was.desks.get(sig).map(|d| (sig.clone(), d.clone())));
            }
            for sig in followers(next, sig) {
                release(next, &sig);
            }
        }
        if sigs.iter().any(|sig| !was.desks.contains_key(sig) && self.forgotten.contains_key(sig)) {
            self.came_back(was, next);
        }
    }

    fn came_back(&mut self, was: &Config, next: &mut Config) {
        for (sig, before) in &self.forgotten {
            let Some(from) = before.workspaces_from.as_deref() else { continue };
            if may_link(next, sig, from).is_err() || (was.desks.contains_key(sig) && was.desks.contains_key(from)) {
                continue;
            }
            // Its workspaces changed since: they are its own now.
            let Some(desk) = next.desks.get_mut(sig) else { continue };
            if desk.workspaces_from.is_none() && unpaired(&desk.workspaces) == unpaired(&before.workspaces) {
                desk.workspaces.clone_from(&before.workspaces);
                desk.workspaces_from = Some(from.to_string());
                self.pulled = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
