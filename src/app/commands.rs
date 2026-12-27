//! API commands and the config patch, moved out of `app.rs`.

use super::*;

pub(super) fn refused(message: impl Into<String>) -> Reply {
    Err(RpcError::new(api::REFUSED, message))
}

pub(super) fn busy(message: &str) -> Reply {
    Err(RpcError::new(api::BUSY, message))
}

/// Bring a row's window to the front: restore it if it is minimized, then focus it through
/// the same helper a focus move uses, so the foreground lock doesn't hold it back.
pub(super) fn show_window(h: HWND) {
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
    }
    wincontrol::focus(h, true);
}

/// The screen a request names, or the tray's rule when it names none (D785).
fn on(screen: Option<u32>) -> OnScreen {
    screen.map_or(OnScreen::Unnamed, OnScreen::Number)
}

/// The panel's patch with its items checked and each startup command in it sealed, so none
/// reaches config.json in clear and none is one the panel didn't have (D736).
fn seal_items(patch: &mut Value) {
    let desks = patch.get_mut("desks").and_then(Value::as_object_mut);
    for desk in desks.into_iter().flat_map(|d| d.values_mut()) {
        if let Some(list) = desk.get_mut("workspaces").and_then(Value::as_array_mut) {
            workspace::seal_patch(list);
        }
        // The last session is a capture's, which never has an item.
        if let Some(session) = desk.get_mut("last_session").filter(|s| s.is_object()) {
            *session = workspace::without_items(std::slice::from_ref(session)).remove(0);
        }
    }
}

/// A patch that changes a row's item, compared with what is saved, leaves that row's window behind:
/// the next switch starts the new item (D733). Rows are compared in the order the list holds them.
fn forget_edited_items(app: &App, patch: &Value) {
    let desks = patch.get("desks").and_then(Value::as_object).into_iter().flatten();
    for (sig, desk) in desks {
        let (Some(sent), Some(saved)) = (desk.get("workspaces").and_then(Value::as_array), app.cfg.desks.get(sig))
        else {
            continue;
        };
        let old = workspace::list(&saved.workspaces);
        for new in workspace::list(sent) {
            let Some(before) = old.iter().find(|w| w.id == new.id) else { continue };
            let moves: Vec<Option<usize>> =
                (0..before.windows.len()).map(|i| (i < new.windows.len()).then_some(i)).collect();
            switcher::forget_edited(&new.id, &workspace::edited_items(&before.windows, &new.windows, &moves));
        }
    }
}

/// Merge a patch into the settings, keep it only if the result is a valid
/// config, and apply it live.
pub(super) fn patch_config(app: &mut App, patch: &Value) -> Reply {
    let mut next = match app.cfg.patched(patch) {
        Ok(c) => c,
        Err(e) => return refused(format!("That isn't a valid setting: {e}")),
    };
    if next.version != app.cfg.version {
        return refused("That config is from a different version of Seam");
    }
    app.following.patched(&app.cfg, &mut next);
    take_config(app, next);
    Ok(json!({ "ok": true }))
}

/// `backup.restore`: the config a backup holds becomes the whole config, as it would at start-up, and
/// everything that follows from it is applied as for a patch. This PC keeps its settings folder, and the
/// folder gets the restored shared part as it gets any change. Startup commands in it were sealed by
/// this user, so they stay usable.
pub(super) fn restore_config(app: &mut App, next: Config) -> Reply {
    let next = seam::config::backup::taken_over(next, &app.cfg);
    // A row whose item the backup changes starts its new item, as after an edit (D733).
    forget_edited_items(app, &serde_json::to_value(&next).unwrap_or_default());
    app.following.reloaded();
    take_config(app, next);
    api_server::broadcast_to_panels("config.reloaded", &json!({ "source": "backup" }));
    Ok(json!({ "ok": true }))
}

/// Make `next` the config and apply what changed.
fn take_config(app: &mut App, mut next: Config) {
    next.layouts.clear();
    // What Windows' Restart apps was before Seam changed it is the tray's to keep.
    next.restore_apps_saved = app.cfg.restore_apps_saved;
    let remap_turned_on = next.enabled && !app.cfg.enabled;
    let schedule_turned_on = next.brightness_schedule.on && !app.cfg.brightness_schedule.on;
    let theme_changed = app.cfg.theme_schedule.needs_apply(&next.theme_schedule);
    let wallpapers_were = app.cfg.wallpapers_enabled;
    app.cfg = next;
    pull_followed(app);
    forget_deleted(app);
    sync_restart_apps(app);
    persist(app);
    log::apply(app.cfg.debug_log);
    standby_configure(app);
    apply_hotkeys(app);
    relink(app);
    arm(app);
    if remap_turned_on {
        warn_about_ease(app);
    }
    wallpaper_turned(app, wallpapers_were);
    // Turned on, the schedule sets the level for now at once.
    if schedule_turned_on {
        schedule::apply_now(app);
    }
    if theme_changed {
        theme::apply_now(app);
    }
    publish(app);
    arm_auto_install(app);
}

/// Mode sets can stall input for seconds, so this runs off the main thread with
/// the hook removed. Windows may silently remove a hook that stalls.
pub(super) fn start_align(app: &mut App, reply: Sender<Reply>) -> Option<Reply> {
    if overlay::is_active() {
        return Some(busy("Line Up is open"));
    }
    let mut slot = ALIGNING.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return Some(busy("Already aligning the arrangement"));
    }
    *slot = Some(Aligning { reply, result: None });
    drop(slot);
    hook::enable(false);
    let (mons, links) = (app.mons.clone(), app.links.clone());
    let hwnd = app.hwnd.0 as isize;
    let spawned = std::thread::Builder::new().name("seam-align".into()).spawn(move || {
        let result = arrange::align(&mons, &links);
        if let Some(job) = ALIGNING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            job.result = Some(result);
        }
        let hwnd = HWND(hwnd as *mut _);
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_ALIGNED, WPARAM(0), LPARAM(0));
        }
    });
    if spawned.is_err() {
        ALIGNING.lock().unwrap_or_else(|e| e.into_inner()).take();
        arm_hook(app);
        return Some(busy("Couldn't start the arrangement change"));
    }
    None
}

pub(super) fn align_finished(app: &mut App) {
    let Some(job) = ALIGNING.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let result = job.result.unwrap_or_else(|| Err("The arrangement change stopped".into()));
    log::info!("arrangement result: {result:?}");
    let message = result.as_ref().err().cloned().unwrap_or_default();
    app.last_align = Some(AlignResult { ok: result.is_ok(), message: message.clone() });
    refresh(app);
    let _ = job.reply.send(if result.is_ok() { Ok(json!({ "ok": true })) } else { refused(message) });
}

/// Hand a request about the screens to the brightness worker, which answers it.
fn ask_screens(app: &App, work: ddc::Work, reply: Sender<Reply>) {
    if let Some(refusal) = ddc::ask(app, work, reply.clone()) {
        let _ = reply.send(refusal);
    }
}

/// Hand a request about color profiles to their worker, which answers it.
fn ask_color(work: color::Work, reply: Sender<Reply>) {
    if let Some(refusal) = color::ask(work, reply.clone()) {
        let _ = reply.send(refusal);
    }
}

/// Run one command and answer it, unless a worker will answer it later.
pub(super) fn run_command(app: &mut App, queued: Queued) {
    let Queued { command, reply, panel, client, assistant, .. } = queued;
    let result = match command {
        Command::WorkspaceCreate { name } => create_workspace(app, &client, assistant, &name),
        Command::WorkspaceEdit { id, edit } => edit_workspace(app, &client, &id, &edit),
        Command::ArrangementAlign => {
            if let Some(refusal) = start_align(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayState => {
            if let Some(refusal) = displays::state(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplaySet { id, change } => {
            if let Some(refusal) = displays::set(app, id, change, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayKeep => {
            if let Some(refusal) = displays::keep(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayRevert => {
            if let Some(refusal) = displays::revert(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayUndo => {
            if let Some(refusal) = displays::undo(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::SafeModeLeave => {
            safe_mode::leave(app);
            let _ = reply.send(Ok(json!({ "ok": true })));
            return;
        }
        Command::DisplayHistory => {
            if let Some(refusal) = displays::history(app, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayHistoryRevert { id } => {
            if let Some(refusal) = displays::revert_entry(app, id, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayReset => {
            if let Some(refusal) = displays::reset(app.hwnd, Some(reply.clone())) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::DisplayPresetList => presets::list(app),
        Command::DisplayPresetSave { name } => match presets::save(app, name, reply.clone()) {
            Some(refusal) => refusal,
            None => return,
        },
        Command::DisplayPresetUpdate { id } => match presets::update(app, &id, reply.clone()) {
            Some(refusal) => refusal,
            None => return,
        },
        Command::DisplayPresetRename { id, name } => presets::rename(app, &id, &name),
        Command::DisplayPresetDelete { id } => presets::delete(app, &id),
        Command::DisplayPresetApply { id } => match presets::apply(app, &id, panel, Some(reply.clone()), false) {
            Some(refusal) => refusal,
            None => return,
        },
        Command::BrightnessGet => return ask_screens(app, ddc::Work::Get, reply),
        Command::BrightnessSet { id, level } => return ask_screens(app, ddc::Work::Set { id, level }, reply),
        Command::BrightnessStep { up } => {
            let step = app.cfg.brightness_step;
            return ask_screens(app, ddc::Work::Step { up, step }, reply);
        }
        Command::NightState => return ask_screens(app, ddc::Work::NightState, reply),
        Command::NightSet { on, strength } => return ask_screens(app, ddc::Work::NightSet { on, strength }, reply),
        Command::NightToggle => return ask_screens(app, ddc::Work::NightToggle { announce: false }, reply),
        Command::NightSchedule { mode, hours } => {
            return ask_screens(app, ddc::Work::NightSchedule { mode, hours }, reply);
        }
        Command::ScreenOffGet => return ask_screens(app, ddc::Work::ScreenOff, reply),
        Command::ScreenOffSet { plugged_in, on_battery } => {
            return ask_screens(app, ddc::Work::SetScreenOff { plugged_in, on_battery }, reply);
        }
        Command::DdcCaps { id, refresh } => return ask_screens(app, ddc::Work::Caps { id, refresh }, reply),
        Command::DdcValues { id, all } => return ask_screens(app, ddc::Work::Values { id, all }, reply),
        Command::DdcSet { id, code, value } => return ask_screens(app, ddc::Work::Code { id, code, value }, reply),
        Command::InputSwitch { screen } => {
            let id = match &screen {
                api::ScreenRef::Number(n) => app.mons.get(*n as usize - 1).map(|m| m.id.clone()),
                api::ScreenRef::Id(id) => app.mons.iter().find(|m| &m.id == id).map(|m| m.id.clone()),
            };
            let Some(id) = id else {
                let _ = reply.send(Err(RpcError::new(api::NOT_FOUND, "That screen isn't connected")));
                return;
            };
            return ask_screens(app, ddc::Work::SwitchInput { id, announce: false }, reply);
        }
        Command::ColorList { id } => return ask_color(color::Work::List { id }, reply),
        Command::ColorAdd { id, path } => return ask_color(color::Work::Add { id, path }, reply),
        Command::ColorDefault { id, file, hdr } => {
            return ask_color(
                color::Work::Default { id, file, hdr, source: seam::display::history::Source::Screens },
                reply,
            );
        }
        Command::ColorRemove { id, file } => return ask_color(color::Work::Remove { id, file }, reply),
        Command::ColorUninstall { file } => return ask_color(color::Work::Uninstall { file }, reply),
        Command::ColorPerUser { id, on } => return ask_color(color::Work::PerUser { id, on }, reply),
        Command::DisplaysOff => {
            ddc::displays_off();
            Ok(json!({ "ok": true }))
        }
        Command::ScreenPrefs { key, change } => ddc::set_prefs(app, key, &change),
        Command::ScreenTile(Some(number)) if number.checked_sub(1).and_then(|i| app.mons.get(i as usize)).is_none() => {
            Err(RpcError::new(api::NOT_FOUND, "no such screen"))
        }
        // Answered once the setting is made, which may wait to know the desktop in front.
        Command::TilingSet { number, on, family } => {
            tiling::set_tiling(app, number, on, family, Some(reply));
            return;
        }
        Command::TilingFree(number) => {
            tiling::free_tiling(app, number, Some(reply));
            return;
        }
        Command::TilingScroll { number, left } => {
            tiling::scroll(app, number, left, Some(reply));
            return;
        }
        Command::ScreenRotate { number, back } => {
            turn::start_turn(app, Verb::Rotate, number, !back, Some(reply));
            return;
        }
        Command::ScreensRotateWindows { back } => {
            turn::start_across(app, back, Some(reply));
            return;
        }
        Command::ScreenResetSizes(number) => {
            turn::start_turn(app, Verb::Reset, number, true, Some(reply));
            return;
        }
        Command::ScreenTile(number) => {
            let at = number.map_or_else(tile::pointer, |n| At::Screen(n as usize));
            start_tile(app, at, Some(reply));
            return;
        }
        Command::ZonesFromWindows(Some(number))
            if number.checked_sub(1).and_then(|i| app.mons.get(i as usize)).is_none() =>
        {
            Err(RpcError::new(api::NOT_FOUND, "no such screen"))
        }
        Command::ZonesPick { number, layout } => {
            tile::pick_layout(app, number, layout, None, reply);
            return;
        }
        Command::ZonesApply { number, layout } => {
            tile::apply_layout(app, number, layout, reply);
            return;
        }
        Command::ZonesFromWindows(number) => {
            let at = number.map_or_else(tile::pointer, |n| At::Screen(n as usize));
            tile::start_from_windows(app, at, reply);
            return;
        }
        Command::Window(verb, dir) => {
            start_window(app, verb, dir, Some(reply));
            return;
        }
        Command::WindowFocusOnly(scope) => {
            start_focus_only(app, scope, Some(reply));
            return;
        }
        Command::WindowGroup(verb) => {
            start_group(app, verb, Some(reply));
            return;
        }
        Command::WindowShare { hwnd, axis, fraction } => {
            share::start_share(app, hwnd, GroupVerb::Share { axis, fraction, side: None }, Some(reply));
            return;
        }
        Command::WindowFit { hwnd } => {
            fit_group(app, hwnd, Some(reply));
            return;
        }
        Command::WindowPin { kind, on } => {
            wm::pin(kind, on, unsafe { GetForegroundWindow() }.0 as isize, Some(reply));
            return;
        }
        Command::WmRelease => {
            wm::release(Some(reply));
            return;
        }
        Command::WorkspaceStatus { id } => match desk_workspaces(app).into_iter().find(|w| w.id == id) {
            Some(ws) => {
                live::answer_status(live_of(app, ws), reply);
                return;
            }
            None => Err(RpcError::new(api::NOT_FOUND, "no such workspace on this desk")),
        },
        Command::WorkspaceShowRow { id, row } => match desk_workspaces(app).into_iter().find(|w| w.id == id) {
            Some(ws) => {
                live::answer_show_row(live_of(app, ws), row, app.hwnd.0 as isize, reply);
                return;
            }
            None => Err(RpcError::new(api::NOT_FOUND, "no such workspace on this desk")),
        },
        Command::WorkspaceCancel => Ok(json!({ "cancelled": switcher::cancel() })),
        Command::WorkspaceLastSwitch { id } => Ok(last_switch(app, &id)),
        Command::WorkspaceQuickSave { screen } => {
            if let Some(refusal) = quick_save(app, on(screen), Some(reply.clone())) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceWindows { id, others } => {
            let from = (Some(reply.clone()), client.as_str());
            if let Some(refusal) =
                start_close(app, (Some(&id), OnScreen::Unnamed), (Ask::List, Vec::new(), others), from)
            {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceClose { id, hwnds, others } => {
            let from = (Some(reply.clone()), client.as_str());
            if let Some(refusal) = start_close(app, (Some(&id), OnScreen::Unnamed), (Ask::Close, hwnds, others), from) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceMinimize { id, screen } => {
            let from = (Some(reply.clone()), client.as_str());
            if let Some(refusal) =
                start_close(app, (id.as_deref(), on(screen)), (Ask::Minimize, Vec::new(), false), from)
            {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceMinimizeUndo if undo_minimize(app) => Ok(json!({ "ok": true })),
        Command::WorkspaceMinimizeUndo => refused("Nothing to undo"),
        Command::WorkspaceAddWindow { id, number, hwnd } => {
            let which = match id {
                Some(id) => Which::Id(id),
                None => Which::Number(number.unwrap_or(0) as usize),
            };
            start_add_window(app, which, hwnd, Some(reply));
            return;
        }
        Command::WorkspaceCapture { name, into, save: Some(save), .. } => {
            if let Some(refusal) = save_preview(app, (name, into), save, (reply.clone(), panel)) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceCapture { name, into, row, pick, save: None } => {
            let refusal = start_capture(app, name, into, row, pick, Some(reply.clone()));
            if let Some(job) = app.capturing.as_mut().filter(|_| refusal.is_none()) {
                job.from_panel = panel;
            }
            if let Some(refusal) = refusal {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::WorkspaceCapturePreview { into } => {
            if let Some(refusal) = start_preview(app, into, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::ConfigSetFolder { path, take } => {
            sync::set_folder(app, path, take, reply);
            return;
        }
        Command::WorkspaceSwitch { id, name, alongside } => {
            // A switch that sets the screens first takes the reply, and answers once they are set.
            app.switch_reply = Some(reply.clone());
            // The Seam window shows what a switch did, so one asked for while it isn't on screen
            // (the quick panel closes with its switch) goes the way a shortcut's does.
            let via = if panel && !crate::tray::panel_visible() { Via::local() } else { Via::api(panel) };
            let result = start_switch(app, id.as_deref(), name.as_deref(), alongside, via);
            if app.switch_reply.take().is_none() {
                return;
            }
            result
        }
        Command::WorkspaceCaptureDisplay { id } => {
            if let Some(refusal) = capture_display(app, &id, reply.clone()) {
                let _ = reply.send(refusal);
            }
            return;
        }
        Command::PointerJump(Some(target)) => jump::jump_now(app, target, assistant),
        other => command_result(app, other, panel),
    };
    let _ = reply.send(result);
}

/// The commands the tray thread answers itself, without handing the reply on.
fn command_result(app: &mut App, command: Command, panel: bool) -> Reply {
    let ok = || Ok(json!({ "ok": true }));
    match command {
        Command::ConfigPatch(mut patch) => {
            seal_items(&mut patch);
            forget_edited_items(app, &patch);
            patch_config(app, &patch)
        }
        Command::ConfigRestored(restored) => match serde_json::from_value::<Config>(restored) {
            Ok(next) => restore_config(app, next),
            Err(e) => refused(format!("That backup can't be used: {e}")),
        },
        Command::RemapSet(on) => {
            set_remap(app, on);
            Ok(json!({ "on": on }))
        }
        Command::ZonesSet(on) => {
            app.cfg.zones.enabled = on;
            persist(app);
            snap::update(app.hwnd, &app.cfg, &app.sig, &app.mons, aside(app).as_deref());
            publish(app);
            Ok(json!({ "on": on }))
        }
        Command::LineupStart if overlay::is_active() => busy("Line Up is already open"),
        Command::LineupStart if aligning() => busy("Already aligning the arrangement"),
        Command::LineupStart => {
            start_lineup(app);
            ok()
        }
        Command::ZonesQuick(Some(number)) if number.checked_sub(1).and_then(|i| app.mons.get(i as usize)).is_none() => {
            Err(RpcError::new(api::NOT_FOUND, "no such screen"))
        }
        Command::ZonesQuick(number) => match tile::open_quick_layout(app, number, true) {
            Ok(()) => ok(),
            Err(why) => refused(why),
        },
        Command::OverviewShow => {
            overview::open_overview(app, false, true);
            ok()
        }
        Command::ShortcutsShow => {
            sheet::open_sheet(app, false, true);
            ok()
        }
        Command::PointerJump(None) => {
            jump::open_jump(app, false, true);
            Ok(json!({ "shown": true }))
        }
        Command::PointerLocate => Ok(json!({ "shown": locate::show(app) })),
        Command::ScreenIdentify(number) => match number.checked_sub(1).and_then(|i| app.mons.get(i as usize)) {
            Some(mon) => {
                identify::show(number, mon.rect);
                ok()
            }
            None => Err(RpcError::new(api::NOT_FOUND, "no such screen")),
        },
        Command::LayoutShow(view) => {
            showlayout::show(view, &app.mons, &app.links);
            ok()
        }
        Command::PanelOpen(page) if open_panel(app, page.as_deref()) => ok(),
        Command::PanelOpen(_) => refused("seam-settings.exe needs to be next to seam.exe"),
        Command::AppQuit => {
            // The updater and the Store copy ask without the panel's token.
            app.release_on_exit = panel && app.install_started.is_none();
            unsafe {
                let _ = PostMessageW(Some(app.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            ok()
        }
        Command::UpdateReady if app.packaged => refused("The Store updates Seam"),
        Command::UpdateReady => {
            read_update_state(app);
            ok()
        }
        Command::ZoneMove(dir) => match snap::move_foreground(dir == api::Dir::Next) {
            Ok(()) => ok(),
            Err(why) => refused(why),
        },
        Command::WindowSpotlight(on) => {
            let now = set_spotlight(app, on);
            Ok(json!({ "on": now, "resumes": app.spotlight_resume }))
        }
        Command::SeamPause(on) => Ok(json!({ "paused": set_paused(app, on) })),
        Command::PointerWrap(on) => Ok(json!({ "on": set_wrap(app, on) })),
        Command::WindowUngroup { hwnd } => share::take_out(hwnd),
        Command::WindowStack { hwnd, on } => {
            let h = hwnd.map_or_else(|| unsafe { GetForegroundWindow() }, |h| HWND(h as *mut _));
            match snap::stack_set(h, on) {
                Ok(windows) => Ok(json!({ "on": on, "windows": windows })),
                Err(why) => refused(why),
            }
        }
        Command::WindowStackCycle(next) => match snap::stack_cycle(unsafe { GetForegroundWindow() }, next, true) {
            Ok((hwnd, position, windows)) => Ok(json!({ "hwnd": hwnd, "position": position, "windows": windows })),
            Err(why) => refused(why),
        },
        Command::WindowCycle { back } => {
            cycle::press(app, back);
            Ok(json!({ "ok": true }))
        }
        Command::SessionRestore => match saved_session(app) {
            Some(session) => restore_session(app, session.workspace()),
            None => Err(RpcError::new(api::NOT_FOUND, "No last session is saved for this desk")),
        },
        Command::WorkspaceMove { id, to } => move_workspace(app, &id, to),
        Command::WorkspaceCopyFromDesk { from } => copy_from_desk(app, &from),
        Command::WorkspaceFollowDesk { from } => follow_desk(app, from.as_deref()),
        Command::DeskKeepSetup(ask) => keep_setup::answer(app, &ask),
        Command::WorkspaceUpdate { id, workspace } => update_from_panel(app, &id, workspace),
        Command::WorkspaceSnapBack { alongside, screen } => snap_back(app, on(screen), alongside, Via::api(panel)),
        Command::WorkspaceSwitchBack { alongside, screen } => switch_back(app, on(screen), alongside, Via::api(panel)),
        Command::WorkspaceStep { direction, alongside } => {
            step(app, direction, OnScreen::Unnamed, alongside, Via::api(panel))
        }
        Command::WorkspaceSetDefault(id) => set_default(app, id),
        Command::WallpaperSet { workspace, screen, path, fit } => wallpaper_set(app, workspace, screen, path, fit),
        Command::WallpaperAcross { workspace, path, fit } => wallpaper_across(app, workspace, path, fit),
        Command::WallpaperState => Ok(wallpaper_state(app)),
        Command::CursorEasingSet(on) => set_cursor_easing(app, on),
        Command::HidePointerTypingSet(on) => set_hide_pointer_typing(app, on),
        Command::AutoApplySet(on) => {
            app.cfg.auto_apply = on;
            persist(app);
            sync_live(app);
            publish(app);
            Ok(json!({ "on": on }))
        }
        // Answered on the client's own thread.
        _ => Err(RpcError::new(api::METHOD_NOT_FOUND, "not a tray command")),
    }
}

pub(super) fn drain_api(app: &mut App) {
    if let Some(names) = api_server::take_client_names() {
        app.clients = names;
        publish(app);
    }
    for queued in api_server::take_commands() {
        run_command(app, queued);
    }
}
