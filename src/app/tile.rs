//! Tile this screen's windows on the main thread: starting it from a key, the tray
//! or the API, and the notice that offers Undo. The worker picks the windows and
//! the zones (`wincontrol::tile`). A layout picked on the Zones page moves the
//! screen's snapped windows and offers the same Undo.

use super::workspaces::{queue_window, set_screen_layout};
use super::*;
use wincontrol::tile::At;

/// Queue a tile. The worker answers an API client; a key or the tray hears of a
/// refusal in a notice.
pub(super) fn start_tile(app: &mut App, at: At, reply: Option<Sender<Reply>>) {
    let refusal = aside(app)
        .or_else(|| (!app.cfg.zones.enabled).then(|| "Zones are off".to_string()))
        .or_else(|| crate::switcher::switching().then(|| "A workspace switch is still running".to_string()));
    if let Some(why) = refusal {
        log::info!("tile screen: {why}");
        match reply {
            Some(tx) => {
                let _ = tx.send(refused(why));
            }
            None => {
                notify(app, "Tile windows", &why, BalloonAction::None);
            }
        }
        return;
    }
    queue_window(app, wincontrol::Task::Tile(at), snap::zoned(), reply);
}

/// Queue Save from windows, which only the API asks for. The worker answers.
pub(super) fn start_from_windows(app: &mut App, at: At, reply: Sender<Reply>) {
    let refusal = aside(app)
        .or_else(|| (!app.cfg.zones.enabled).then(|| "Zones are off".to_string()))
        .or_else(|| crate::switcher::switching().then(|| "A workspace switch is still running".to_string()));
    if let Some(why) = refusal {
        log::info!("save from windows: {why}");
        let _ = reply.send(refused(why));
        return;
    }
    queue_window(app, wincontrol::Task::FromWindows(at), Vec::new(), Some(reply));
}

/// The pointer's place, for a key.
pub(super) fn pointer() -> At {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    At::Point(pt.x, pt.y)
}

/// A tile, a pick or a split by a drag's keys finished: say what it did and keep
/// what Undo puts back, or say why nothing happened. Undo is a click on the notice,
/// as with a quick save.
pub(super) fn tile_finished(app: &mut App, result: Option<Result<wincontrol::tile::Done, wincontrol::Refusal>>) {
    match result {
        None => {}
        Some(Err((title, why))) => {
            notify(app, title, &why, BalloonAction::None);
        }
        Some(Ok(done)) => {
            let n = done.tiled;
            // Picking another tile is its own undo when no window moved, so stay quiet.
            if done.pick && n == 0 {
                log::info!("zones pick screen {}: no window to move", done.number);
                return;
            }
            let windows = if n == 1 { "window" } else { "windows" };
            let (title, body) = if let Some(turn) = &done.turn {
                let left = match done.left {
                    0 => String::new(),
                    left => format!("{left} left where they were. "),
                };
                match turn.verb {
                    Verb::Rotate if turn.across => {
                        log::info!("rotate windows across screens: {n} moved, {} left", done.left);
                        (format!("Rotated {n} {windows} across screens"), format!("{left}Click to undo"))
                    }
                    Verb::Rotate => {
                        log::info!("rotate windows screen {}: {n} moved, {} left", done.number, done.left);
                        (format!("Rotated {n} {windows} on screen {}", done.number), format!("{left}Click to undo"))
                    }
                    Verb::Reset => {
                        log::info!("reset sizes screen {}: {n} followed", done.number);
                        let body = format!("{n} {windows} followed. {left}Click to undo");
                        // A tiled screen has no layout to name, only its splits.
                        let title = match done.changed.as_ref().and_then(|c| c.now.as_ref()) {
                            Some(now) => format!("Reset to {}", seam::library::name_of(&app.cfg.custom_layouts, now)),
                            None => format!("Screen {}'s splits are even", done.number),
                        };
                        (title, body)
                    }
                }
            } else if done.pulled {
                (format!("Took the window out of screen {}'s layout", done.number), "Click to undo".to_string())
            } else if done.split {
                ("Split the zone".to_string(), "Click to undo".to_string())
            } else if done.pick {
                let title = format!("Screen {} has a new layout", done.number);
                let body = match done.left {
                    0 => format!("{n} {windows} moved to the new zones. Click to undo"),
                    left => format!("{n} {windows} moved to the new zones, {left} left where they were. Click to undo"),
                };
                log::info!("zones pick screen {}: {n} moved, {} left", done.number, done.left);
                (title, body)
            } else {
                let body = match done.left {
                    0 => "Click to undo".to_string(),
                    left => format!("{left} left where they were. Click to undo"),
                };
                log::info!("tile screen {}: {n} placed, {} left", done.number, done.left);
                (format!("Tiled {n} {windows} on screen {}", done.number), body)
            };
            let until = Instant::now() + QUICK_UNDO_FOR;
            app.tile_undo = Some(TileUndo {
                sig: app.sig.clone(),
                screen: done.screen,
                changed: done.changed,
                back: done.back,
                keep: done.keep,
                tree: done.turn.and_then(|t| t.tree),
                group: None,
                until,
            });
            // With the overlay up, Ctrl+Z is the undo, and a notice would only get in its way.
            if !quicklayout::is_open() {
                notify(app, &title, &body, BalloonAction::UndoTile);
            }
        }
    }
}

/// A screen's index from its Line Up number, or the one under the pointer.
fn screen_index(app: &App, number: Option<u32>) -> Option<usize> {
    match number {
        Some(n) => n.checked_sub(1).map(|i| i as usize),
        None => {
            let At::Point(x, y) = pointer() else { return None };
            Some(app.mons.iter().position(|m| m.rect.contains(x, y)).unwrap_or(0))
        }
    }
}

/// Open the quick layout overlay on a screen, by Line Up number or the one under
/// the pointer. With zones off, or with another window manager running, it still
/// opens and says so, since a pick is saved either way.
pub(super) fn open_quick_layout(app: &mut App, number: Option<u32>, from_api: bool) -> Result<(), String> {
    // The key opens it and closes it again.
    if !from_api && quicklayout::close_for_key() {
        return Ok(());
    }
    let at = screen_index(app, number);
    let mon = at.and_then(|i| app.mons.get(i)).ok_or("No such screen")?;
    let desk = app.cfg.desks.get(&app.sig).ok_or("This desk isn't saved yet")?;
    let now = desk.zones.get(&mon.id).and_then(zones::layout_of);
    let library = seam::library::entries(&app.cfg.custom_layouts);
    let note = aside(app).or_else(|| {
        (!app.cfg.zones.enabled).then(|| "Zones are off. A layout you pick is kept for when they are on".to_string())
    });
    // The window in use now is the one a pick treats as focused, not the overlay.
    if !quicklayout::is_open() {
        quicklayout::remember_focus(unsafe { GetForegroundWindow() });
    }
    quicklayout::show(quicklayout::Spec {
        number: at.map_or(1, |i| i as u32 + 1),
        screen: mon.id.clone(),
        rect: mon.rect,
        note,
        choices: quicklayout::choices(&library, &mon.id, now.as_ref()),
        now,
        tray: app.hwnd.0 as isize,
        from_api,
    });
    Ok(())
}

/// The overlay picked layouts: apply each as a click on the Zones page would. When
/// its answer comes, or it's refused or replaced, the overlay is told what the
/// screen has, so what it shows is the screen's and not what it asked for.
pub(super) fn apply_quick(app: &mut App) {
    let tray = app.hwnd.0 as isize;
    for pick in quicklayout::take_picks() {
        let Some(at) = app.mons.iter().position(|m| m.id == pick.screen) else { continue };
        let (reply, answer) = channel();
        let focused = Some(quicklayout::focus_before()).filter(|h| *h != 0);
        pick_layout(app, at as u32 + 1, pick.layout, focused, reply);
        let (screen, stamp) = (pick.screen, pick.stamp);
        std::thread::spawn(move || {
            let _ = answer.recv_timeout(Duration::from_secs(10));
            quicklayout::done(screen, stamp, tray);
        });
    }
    for (screen, stamp) in quicklayout::take_done() {
        let actual = app.cfg.desks.get(&app.sig).and_then(|d| d.zones.get(&screen)).and_then(zones::layout_of);
        quicklayout::settled(&screen, stamp, actual);
    }
}

/// `zones.apply`: a pick of a layout the API names, by id or name, which has to be in
/// the library for the screen or a template. No name is no zones. A pick is a pick,
/// so zones off or another window manager only saves it.
pub(super) fn apply_layout(app: &mut App, number: Option<u32>, wanted: Option<String>, reply: Sender<Reply>) {
    let Some(at) = screen_index(app, number).filter(|i| *i < app.mons.len()) else {
        let _ = reply.send(Err(RpcError::new(api::NOT_FOUND, "no such screen")));
        return;
    };
    let Some(desk) = app.cfg.desks.get(&app.sig) else {
        let _ = reply.send(refused("This desk isn't saved yet"));
        return;
    };
    let device = &app.mons[at].id;
    let now = desk.zones.get(device).and_then(zones::layout_of);
    let offers = seam::library::offers(&app.cfg.custom_layouts, device, now.as_ref());
    let offer = match &wanted {
        None => offers.iter().find(|o| o.layout.is_none()),
        Some(wanted) => seam::library::find_offer(&offers, wanted),
    };
    let Some(offer) = offer else {
        let _ = reply.send(refused("no such layout for this screen"));
        return;
    };
    let layout = offer.layout.as_ref().map(|l| json!(l));
    pick_layout(app, at as u32 + 1, layout, None, reply);
}

/// A layout picked on the Zones page. With zones on, the screen's snapped windows
/// follow it into the new zones on the worker, and a notice offers Undo. Otherwise,
/// or for no zones, it is only saved, still with Undo while zones are on.
pub(super) fn pick_layout(
    app: &mut App,
    number: u32,
    layout: Option<Value>,
    focused: Option<isize>,
    reply: Sender<Reply>,
) {
    let Some(screen) = number.checked_sub(1).and_then(|i| app.mons.get(i as usize)).map(|m| m.id.clone()) else {
        let _ = reply.send(Err(RpcError::new(api::NOT_FOUND, "no such screen")));
        return;
    };
    let mut layout = match layout.map(|v| zones::layout_of(&v)) {
        None => None,
        Some(Some(layout)) => Some(layout),
        Some(None) => {
            let _ = reply.send(Err(RpcError::new(api::INVALID_PARAMS, "layout isn't a zone layout")));
            return;
        }
    };
    let Some(desk) = app.cfg.desks.get(&app.sig) else {
        let _ = reply.send(refused("This desk isn't saved yet"));
        return;
    };
    let before = desk.zones.get(&screen).and_then(zones::layout_of);
    if let Some(layout) = layout.as_mut() {
        seam::library::link(&mut app.cfg.custom_layouts, layout, None);
    }
    if layout == before {
        let _ = reply.send(Ok(json!({ "ok": true })));
        return;
    }
    // A tiled screen's windows stay in its tree; the pick is its own layout, for when tiling is off.
    let moving =
        aside(app).is_none() && app.cfg.zones.enabled && !crate::switcher::switching() && !snap::is_tiled(&screen);
    match layout {
        Some(layout) if moving => {
            let pick = wincontrol::tile::Pick { screen, layout, before, focused };
            queue_window(app, wincontrol::Task::Pick(Box::new(pick)), snap::zoned(), Some(reply));
        }
        layout => {
            if !set_screen_layout(app, &screen, layout.clone(), false) {
                let _ = reply.send(refused("This desk isn't saved yet"));
                return;
            }
            if moving {
                let done = wincontrol::tile::Done {
                    number: number as usize,
                    tiled: 0,
                    left: 0,
                    screen,
                    changed: Some(wincontrol::tile::Change { now: layout, before }),
                    back: Vec::new(),
                    keep: Vec::new(),
                    pick: true,
                    split: false,
                    pulled: false,
                    turn: None,
                };
                tile_finished(app, Some(Ok(done)));
            }
            let _ = reply.send(Ok(json!({ "ok": true })));
        }
    }
}

/// The notice was clicked: give the screen back the layout it had before the tile
/// or the pick, if it still has the one they gave it, and put each window that is
/// still where it was set back where it was, while that's still within 8 s. A window
/// that was maximized is maximized again on that screen, once it is back.
pub(super) fn undo_tile(app: &mut App) {
    let Some(mut undo) = app.tile_undo.take() else { return };
    if Instant::now() > undo.until || undo.sig != app.sig {
        log::info!("tile screen: too late to undo");
        return;
    }
    if let Some(undone) = snap::tiling_undrop(&undo.screen, undo.until - QUICK_UNDO_FOR) {
        let how =
            if undone { "undone, every window has its tile back" } else { "the tiles changed since, so they stay" };
        log::info!("tile screen: {how}");
        return;
    }
    let (mut layout_back, changed, mut unsplit) = (false, undo.changed.is_some(), false);
    if let Some(change) = undo.changed {
        let desk = app.cfg.desks.get(&app.sig);
        let now = desk.and_then(|d| d.zones.get(&undo.screen)).and_then(zones::layout_of);
        if desk.is_some() && now == change.now {
            layout_back = set_screen_layout(app, &undo.screen, change.before, false);
        } else if let (Some(before), Some(after)) = (change.before, change.now) {
            // A split on a tiled screen changed its tree, not its saved layout: the tree takes its
            // splits back once the windows have landed, so it is never out of step with them.
            unsplit = snap::tiling_unsplit(&undo.screen, before.tree, &after.tree);
        }
    }
    // Where the screen kept another layout, the numbers are not the old layout's to give back.
    snap::rezone(if changed && !layout_back && !unsplit { Vec::new() } else { undo.keep });
    // A tiled screen's splits come back before its windows do, so they land in the right tiles.
    // When a handle or a window has changed them since, the windows stay in the tiles they are in.
    if let Some((before, after)) = undo.tree
        && !snap::tiling_restore(&undo.screen, before, after)
    {
        log::info!("tile screen: the splits changed since, so the windows stay in the tiles they are in");
        undo.back.clear();
    }
    let here = |b: &wincontrol::tile::Back| {
        let h = HWND(b.place.hwnd as *mut _);
        let (set, sized) = (b.set, seam::winutil::is_resizable(h));
        let near = |a: i32, b: i32| (a - b).abs() <= 4;
        seam::winutil::visible_rect(h)
            .is_some_and(|r| near(r.x, set.x) && near(r.y, set.y) && (!sized || (near(r.w, set.w) && near(r.h, set.h))))
    };
    let all = undo.back.len();
    let (pulled, rest): (Vec<_>, Vec<_>) = undo.back.into_iter().partition(|b| b.pulled.is_some());
    // A window a pull-out took out goes back when the layout has its zone again.
    for b in pulled.into_iter().filter(|_| layout_back) {
        if let Some(old) = b.pulled {
            snap::put_back(b.place, old);
        }
    }
    let back: Vec<_> =
        rest.into_iter().filter(here).map(|b| snap::Placement { maximize: b.maximized, ..b.place }).collect();
    // A group gets its old area back only with every window back in it.
    if let (Some((id, area)), true) = (undo.group, back.len() == all) {
        snap::adhoc_area(id, area);
    }
    snap::place_more(back);
    if unsplit {
        snap::tiling_resync();
    }
    log::info!("tile screen: undone");
}

/// The stacks changed: the state says so, and a drop that made a stack offers Undo,
/// which puts the window back where its drag began, as a split's notice does.
pub(super) fn stacks_changed(app: &mut App) {
    publish(app);
    let Some((screen, back)) = snap::take_joined() else { return };
    app.tile_undo = Some(TileUndo {
        sig: app.sig.clone(),
        screen,
        changed: None,
        back: vec![back],
        keep: Vec::new(),
        tree: None,
        group: None,
        until: Instant::now() + QUICK_UNDO_FOR,
    });
    notify(app, "Stacked the window", "Click to undo", BalloonAction::UndoTile);
}

/// Fit group to screen, for a window or the focused one: an ad-hoc group stretches
/// over its screen's work area, a loose window takes the work area, and a window in
/// zones fills its screen already. A notice offers Undo, as a tile's does; a key
/// hears of a refusal in a notice too.
pub(super) fn fit_group(app: &mut App, hwnd: Option<isize>, reply: Option<Sender<Reply>>) {
    let hwnd = hwnd.map_or_else(|| unsafe { GetForegroundWindow() }, |h| HWND(h as *mut _));
    let fitted = match aside(app).map_or_else(|| snap::fit(hwnd), Err) {
        Ok(fitted) => fitted,
        Err(why) => {
            log::info!("fit group: {why}");
            match reply {
                Some(tx) => {
                    let _ = tx.send(refused(why));
                }
                None => {
                    notify(app, "Fit group to screen", &why, BalloonAction::None);
                }
            }
            return;
        }
    };
    let n = fitted.back.len();
    let windows = if n == 1 { "window" } else { "windows" };
    let title = format!("Fitted {n} {windows} to screen {}", fitted.number);
    app.tile_undo = Some(TileUndo {
        sig: app.sig.clone(),
        screen: fitted.screen,
        changed: None,
        back: fitted.back,
        keep: Vec::new(),
        tree: None,
        group: fitted.group,
        until: Instant::now() + QUICK_UNDO_FOR,
    });
    if !quicklayout::is_open() {
        notify(app, &title, "Click to undo", BalloonAction::UndoTile);
    }
    if let Some(tx) = reply {
        let _ = tx.send(Ok(json!({ "ok": true })));
    }
}
