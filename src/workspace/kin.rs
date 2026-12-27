//! A bare desk that is a known one with a screen replaced, taken away or added: which desk that is,
//! what of its setup this one takes over, and how that is undone. The known desk only ever gives:
//! nothing of its setup is changed here, so it is as it was if the screen comes back.

use super::copy::ScreenMap;
use super::follow::{Following, followers, may_link};
use super::*;
use crate::config::{Config, Desk, DeskScreen, SavedBorder, SignInMode, WallpaperSet};
use crate::geom::{EdgeMap, Rect, facing, touching};
use std::cmp::Reverse;

/// How the connected screens differ from a known desk's, the one preferred first among desks with as
/// many screens in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// As many screens, and exactly one is another.
    Replaced,
    /// The known desk has these and more.
    Removed,
    /// These are the known desk's and more.
    Added,
}

/// The known desk the connected one looks like.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kin {
    pub sig: String,
    pub name: String,
    pub change: Change,
}

impl Kin {
    /// The tray's notice, as its title and body. None for an added screen, which a stream adds each time.
    pub fn notice(&self) -> Option<(&'static str, String)> {
        let title = match self.change {
            Change::Replaced => "Screen replaced",
            Change::Removed => "Screen removed",
            Change::Added => return None,
        };
        Some((title, format!("Your setup is saved with {}. Click to use it here", self.name)))
    }
}

/// The part of a device path after the model, which is where the screen is plugged in:
/// `5&1d2c24af&0&UID4352`.
fn connector(id: &str) -> Option<&str> {
    id.split('#').nth(2).filter(|c| !c.is_empty())
}

fn has(screens: &[DeskScreen], id: &str) -> bool {
    screens.iter().any(|s| s.id == id)
}

/// How `here` differs from `known`, and for a replaced screen whether the new one is on the same connector.
fn change_of(here: &[DeskScreen], known: &[DeskScreen]) -> Option<(Change, bool)> {
    let common = here.iter().filter(|s| has(known, &s.id)).count();
    if common == 0 {
        return None;
    }
    if here.len() == known.len() && common + 1 == here.len() {
        let new = here.iter().find(|s| !has(known, &s.id))?;
        let old = known.iter().find(|s| !has(here, &s.id))?;
        let same = matches!((connector(&new.id), connector(&old.id)), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b));
        return Some((Change::Replaced, same));
    }
    match (common == here.len(), common == known.len()) {
        (true, false) => Some((Change::Removed, false)),
        (false, true) => Some((Change::Added, false)),
        _ => None,
    }
}

/// The desk has no setup of its own: no workspaces, zones, margins, wallpaper or display presets.
pub fn bare(desk: &Desk) -> bool {
    desk.workspaces.is_empty()
        && desk.workspaces_from.is_none()
        && desk.zones.is_empty()
        && desk.margins.is_empty()
        && desk.wallpaper.is_empty()
        && desk.display_presets.is_empty()
}

/// Which screen here takes what each of the known desk's screens has, for the screens that have one.
fn carried(change: Change, known: &[DeskScreen], here: &[DeskScreen]) -> BTreeMap<String, String> {
    match change {
        // All but one are on both, so the one left over takes the place of the one that went.
        Change::Replaced => ScreenMap::between(known, here).map(|m| m.to).unwrap_or_default(),
        Change::Removed | Change::Added => {
            known.iter().filter(|s| has(here, &s.id)).map(|s| (s.id.clone(), s.id.clone())).collect()
        }
    }
}

/// Something of the known desk's setup would come over.
fn worth_keeping(known: &Desk, screens: &BTreeMap<String, String>) -> bool {
    let on = |id: &String| screens.contains_key(id);
    !list(&known.workspaces).is_empty()
        || !known.display_presets.is_empty()
        || known.wallpaper.span.is_some()
        || known.wallpaper.screens.keys().any(on)
        || known.zones.keys().any(on)
        || known.margins.keys().any(on)
}

/// The known desk that the bare desk `here` is with a screen replaced, removed or added.
pub fn find(cfg: &Config, here: &str) -> Option<Kin> {
    let desk = cfg.desks.get(here).filter(|d| bare(d) && !d.screens.is_empty())?;
    let known = cfg.desks.iter().filter(|(sig, _)| sig.as_str() != here);
    let found = known.filter_map(|(sig, d)| {
        let (change, same_connector) = change_of(&desk.screens, &d.screens)?;
        if !worth_keeping(d, &carried(change, &d.screens, &desk.screens)) {
            return None;
        }
        let common = desk.screens.iter().filter(|s| has(&d.screens, &s.id)).count();
        Some(((Reverse(common), change, !same_connector, Reverse(d.last_seen), sig), &d.name))
    });
    let ((_, change, .., sig), name) = found.min()?;
    let name = if name.is_empty() { "Unnamed desk".into() } else { name.clone() };
    Some(Kin { sig: sig.clone(), name, change })
}

/// What the tray knows of the connected screens beyond the config.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// The name Seam gives this desk by itself, which the known desk's replaces.
    pub default_name: &'a str,
    /// The identity keys of the connected screens: the only ones whose display settings come over.
    pub keys: &'a HashSet<String>,
}

/// Why a setup isn't taken over, or a takeover isn't undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepError {
    /// The connected desk has a setup of its own.
    NotBare,
    /// The desk named isn't the one `find` finds.
    NotTheMatch,
    /// Nothing was taken over on that desk, or it was undone, or the desk was forgotten.
    NothingToUndo,
    /// The desk was changed since.
    Changed,
}

impl KeepError {
    pub fn message(self) -> &'static str {
        match self {
            KeepError::NotBare => "This desk already has a setup of its own",
            KeepError::NotTheMatch => "That desk isn't this one with other screens",
            KeepError::NothingToUndo => "There is nothing to undo on that desk",
            KeepError::Changed => "The desk changed since",
        }
    }
}

/// A setup that was taken over, for its Undo. It names its desk, so it never acts on another.
#[derive(Clone, Debug)]
pub struct Kept {
    pub here: String,
    pub change: Change,
    /// The workspaces the desk has now.
    pub ids: Vec<String>,
    /// The pairs of screens here that were glued on the known desk and have no border yet, which Line Up
    /// offers as glued: a border is saved only once it is measured.
    pub glue: Vec<(String, String)>,
    before: Desk,
    after: Desk,
}

/// The bare desk `here` takes over the setup of `from`. A replaced screen is taken as for good, so
/// everything is copied; else the desk follows the other's workspaces where it may. Workspaces that
/// are shared with another desk already stay shared, whatever changed. The windows, what is in use
/// and the last session are left alone.
pub fn keep(
    cfg: &mut Config,
    following: &mut Following,
    here: &str,
    from: &str,
    facts: Facts,
    mut new_id: impl FnMut(&[String]) -> String,
) -> Result<Kept, KeepError> {
    let before = cfg.desks.get(here).filter(|d| bare(d)).ok_or(KeepError::NotBare)?.clone();
    let change = find(cfg, here).filter(|k| k.sig == from).ok_or(KeepError::NotTheMatch)?.change;
    let source = cfg.desks.get(from).ok_or(KeepError::NotTheMatch)?.clone();
    let screens = carried(change, &source.screens, &before.screens);

    let old: Vec<String> = list(&source.workspaces).into_iter().map(|w| w.id).collect();
    let mut ids = Vec::new();
    if !old.is_empty() {
        let share =
            source.workspaces_from.is_none() && (change != Change::Replaced || !followers(cfg, from).is_empty());
        let followed = share.then(|| following.follow(cfg, here, from, &mut new_id).ok());
        ids = match followed.flatten() {
            Some(ids) => ids,
            None => copy_between(cfg, from, here, &mut new_id).map_err(|_| KeepError::NotTheMatch)?,
        };
        share_as(cfg, here, &source);
    }
    // Both list the workspaces this build can read, in the source's order.
    let new_of: BTreeMap<String, String> = old.into_iter().zip(ids.iter().cloned()).collect();

    let taken: Vec<String> = cfg.desks.iter().filter(|(sig, _)| *sig != here).map(|(_, d)| d.name.clone()).collect();
    let desk = cfg.desks.get_mut(here).ok_or(KeepError::NotBare)?;
    take_setup(desk, &source, &screens, &new_of, facts);
    let glue = take_edges(desk, &source, &screens);
    if !source.name.is_empty() && unnamed(desk, facts.default_name) {
        desk.name = unique_name(&source.name, &taken);
    }
    // A desk that shares another's workspaces has what is new there at once.
    following.reloaded();
    following.pull(cfg, here, new_id);
    let desk = cfg.desks.get_mut(here).ok_or(KeepError::NotBare)?;
    let now = list(&desk.workspaces);
    keep_valid(desk, &now);
    crate::wallpaper::keep_valid(desk, &now);
    let ids = now.into_iter().map(|w| w.id).collect();
    Ok(Kept { here: here.to_string(), change, ids, glue, before, after: desk.clone() })
}

/// The copies `here` has just got follow the desk that `source`, where they come from, follows. They
/// are paired as the ones there are, so each keeps the place it has.
fn share_as(cfg: &mut Config, here: &str, source: &Desk) {
    let Some(from) = source.workspaces_from.as_deref().filter(|from| may_link(cfg, here, from).is_ok()) else { return };
    let Some(desk) = cfg.desks.get_mut(here) else { return };
    // Both are in the same order, without the ones this build can't read.
    for (new, old) in desk.workspaces.iter_mut().zip(source.workspaces.iter().filter(|w| parse(w).is_some())) {
        pair_as(new, old, "source");
        let rows = new.get_mut("windows").and_then(Value::as_array_mut).into_iter().flatten();
        let old_rows = old.get("windows").and_then(Value::as_array).into_iter().flatten();
        rows.zip(old_rows).for_each(|(new, old)| pair_as(new, old, "row_id"));
    }
    desk.workspaces_from = Some(from.to_string());
}

fn pair_as(new: &mut Value, old: &Value, key: &str) {
    if let (Some(fields), Some(id)) = (new.as_object_mut(), old.get(key)) {
        fields.insert(key.into(), id.clone());
    }
}

/// The desk still has a name Seam gave it.
fn unnamed(desk: &Desk, default_name: &str) -> bool {
    desk.name.is_empty() || desk.name == default_name || desk.name == Desk::placeholder(desk.screens.len())
}

/// Everything of `source` but the workspaces themselves and the name, each screen's on the one that
/// `screens` gives it. What this desk has already stays.
fn take_setup(
    desk: &mut Desk,
    source: &Desk,
    screens: &BTreeMap<String, String>,
    new_of: &BTreeMap<String, String>,
    facts: Facts,
) {
    let new_id = |id: &Option<String>| id.as_ref().and_then(|id| new_of.get(id)).cloned();
    let pictures = |set: &WallpaperSet| WallpaperSet { screens: moved(&set.screens, screens), span: set.span.clone() };

    let (borders, own) = (holding(source, desk), std::mem::take(&mut desk.borders));
    let open = |b: &SavedBorder| !own.iter().any(|o| o.is_between(&b.a, &b.b));
    let borders: Vec<SavedBorder> = borders.into_iter().filter(open).collect();
    if desk.lined_up_at.is_none() && !borders.is_empty() {
        desk.lined_up_at = source.lined_up_at;
    }
    desk.borders = own.into_iter().chain(borders).collect();

    desk.zones = moved(&source.zones, screens);
    desk.margins = moved(&source.margins, screens);
    // Margins move the windows of a screen that is tiled already, and keeping a setup moves none.
    let tiled = |screen: &String| desk.tiling.get(screen).is_some_and(|t| !t.desktops.is_empty());
    desk.margins.retain(|screen, _| !tiled(screen));
    for (screen, tiling) in moved(&source.tiling, screens) {
        desk.tiling.entry(screen).or_insert(tiling);
    }

    desk.wallpaper = pictures(&source.wallpaper);
    let of_workspaces = source.workspace_wallpapers.iter();
    desk.workspace_wallpapers =
        of_workspaces.filter_map(|(id, set)| Some((new_of.get(id)?.clone(), pictures(set)))).collect();
    if desk.screen_gap_mm == 0 {
        desk.screen_gap_mm = source.screen_gap_mm;
    }

    desk.display_presets.clone_from(&source.display_presets);
    for preset in &mut desk.display_presets {
        preset.settings.screens.retain(|key, _| facts.keys.contains(key));
    }
    for ws in &source.workspaces {
        let (Some(old), Some(display)) = (ws["id"].as_str(), ws.get("display")) else { continue };
        let Some(new) = new_of.get(old) else { continue };
        let copy = desk.workspaces.iter_mut().find(|w| w["id"] == new.as_str()).and_then(Value::as_object_mut);
        if let Some(copy) = copy {
            copy.insert("display".into(), display_here(display, facts.keys));
        }
    }

    if desk.default_workspace.is_none() {
        desk.default_workspace = new_id(&source.default_workspace);
    }
    if desk.sign_in.is_none() {
        let mut choice = source.sign_in.clone();
        if let Some(choice) = &mut choice {
            choice.workspace = new_id(&choice.workspace);
        }
        let opens_none = |c: &crate::config::SignIn| c.mode == SignInMode::Workspace && c.workspace.is_none();
        desk.sign_in = choice.filter(|c| !opens_none(c));
    }
}

/// How the pointer is held at the borders of `source`, for the same borders here: a new screen is a
/// new border, but it stands where the old one did. A border lined up here already is glued if it was,
/// and one that wasn't on the desk still isn't. Answers the glued pairs that have no border here yet.
fn take_edges(desk: &mut Desk, source: &Desk, screens: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let mut glue = Vec::new();
    for old in source.borders.iter().filter(|b| b.glued || b.not_on_desk) {
        let (Some(a), Some(b)) = (screens.get(&old.a), screens.get(&old.b)) else { continue };
        let (Some(ra), Some(rb)) = (rect_of(desk, a), rect_of(desk, b)) else { continue };
        let touch = touching(&ra, &rb);
        if touch.is_some_and(|side| side != old.side) || !facing(&ra, &rb, old.side) {
            continue;
        }
        match desk.borders.iter_mut().find(|n| n.is_between(a, b)) {
            Some(own) => own.glued |= old.glued && !old.not_on_desk && !own.not_on_desk,
            // Nothing was measured, so the map only stands in for one, as in "Not on my desk".
            None if old.not_on_desk && touch.is_some() => desk.borders.push(SavedBorder {
                a: a.clone(),
                b: b.clone(),
                side: old.side,
                map: EdgeMap { s: 1.0, o: 0.0 },
                glued: false,
                not_on_desk: true,
            }),
            None if !old.not_on_desk => glue.push((a.clone(), b.clone())),
            None => {}
        }
    }
    glue
}

fn rect_of(desk: &Desk, id: &str) -> Option<Rect> {
    let [x, y, w, h] = desk.screens.iter().find(|s| s.id == id)?.rect;
    Some(Rect::new(x, y, w, h))
}

/// What is saved for each screen, for the one that takes it. A screen with none is left out.
fn moved<T: Clone>(saved: &BTreeMap<String, T>, screens: &BTreeMap<String, String>) -> BTreeMap<String, T> {
    saved.iter().filter_map(|(screen, v)| Some((screens.get(screen)?.clone(), v.clone()))).collect()
}

/// A workspace's `display` block with the settings of the connected screens only: another panel
/// can't be assumed to take the ones of the screen it replaced.
fn display_here(display: &Value, keys: &HashSet<String>) -> Value {
    let mut display = display.clone();
    if let Some(screens) = display.get_mut("screens").and_then(Value::as_object_mut) {
        screens.retain(|key, _| keys.contains(key));
    }
    display
}

/// The borders of `source` that hold on `here` as well: between two screens that are on both, stand
/// the same way round, still touch, and have as many pixels as when they were lined up.
fn holding(source: &Desk, here: &Desk) -> Vec<SavedBorder> {
    let holds = |b: &&SavedBorder| {
        let same_size = |id: &str| {
            let (was, now) = (rect_of(source, id)?, rect_of(here, id)?);
            ((was.width(), was.height()) == (now.width(), now.height())).then_some(now)
        };
        let (Some(a), Some(c)) = (same_size(&b.a), same_size(&b.b)) else { return false };
        match touching(&a, &c) {
            Some(side) => side == b.side,
            // A glued pair has its gap in Windows only.
            None => b.glued && facing(&a, &c, b.side),
        }
    };
    source.borders.iter().filter(holds).cloned().collect()
}

/// Put the desk a setup was taken over on back to how it was, connected or not. It isn't when the
/// desk changed since, so nothing made there meanwhile is lost.
pub fn undo(cfg: &mut Config, following: &mut Following, kept: &Kept) -> Result<(), KeepError> {
    let here = kept.here.as_str();
    let now = cfg.desks.get(here).ok_or(KeepError::NothingToUndo)?;
    let without_pairs = |desk: Desk| Desk { workspaces: unpaired(&desk.workspaces), ..desk };
    if without_pairs(on_top_of(&kept.after, now)) != without_pairs(now.clone()) {
        return Err(KeepError::Changed);
    }
    let back = on_top_of(&kept.before, now);
    // Following ends first, so taking the workspaces off this desk doesn't take them off the other.
    following.end(cfg, here);
    if let Some(desk) = cfg.desks.get_mut(here) {
        *desk = back;
        let left = list(&desk.workspaces);
        keep_valid(desk, &left);
    }
    Ok(())
}

/// The setup of `setup` with what Seam itself notes of the desk while it runs as `now` has it.
fn on_top_of(setup: &Desk, now: &Desk) -> Desk {
    Desk {
        last_seen: now.last_seen,
        screens: now.screens.clone(),
        last_session: now.last_session.clone(),
        active_workspace: now.active_workspace.clone(),
        previous_workspace: now.previous_workspace.clone(),
        screen_in_use: now.screen_in_use.clone(),
        ..setup.clone()
    }
}

#[cfg(test)]
mod tests;
