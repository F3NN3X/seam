//! Refreshing what the tray knows about the screens and publishing it to API clients.

use super::*;

/// Re-read monitors, then relink.
pub(super) fn refresh(app: &mut App) {
    if overlay::is_active() {
        return;
    }
    let before: Vec<(String, seam::geom::Rect)> = app.mons.iter().map(|m| (m.id.clone(), m.rect)).collect();
    app.mons = monitors::enumerate();
    let moved =
        app.mons.len() != before.len() || app.mons.iter().zip(&before).any(|(m, b)| (&m.id, m.rect) != (&b.0, b.1));
    app.inactive = monitors::inactive().into_iter().map(|(id, name)| state::InactiveScreen { id, name }).collect();
    spotlight::screens_changed(&app.mons);
    // A veil follows its screen.
    seam::display::veil::sync(&app.mons);
    // A display change can make a window cover its screen, or stop it.
    standby_check(app);
    let sig = signature(app.mons.iter().map(|m| m.id.as_str()));
    let arrived = sig != app.sig && !app.mons.is_empty();
    // Seam's own start isn't a desk being plugged in; docking after every screen was gone is.
    let plugged = arrived && app.screens_seen;
    app.screens_seen |= !app.mons.is_empty();
    app.sig = sig;
    if arrived {
        app.following.arrived();
    }
    app.new_desk_shown = false;
    if arrived {
        // Seam's own start isn't a return. The burst of changes that follows must not clear it.
        app.return_put_back = plugged.then(|| app.cfg.workspaces_restore_on_return.then(Instant::now)).flatten();
    }
    if arrived {
        desk::note_active(&mut app.cfg, &app.sig, &app.mons, unix_now());
        persist(app);
        // Workspaces and their shortcuts belong to the desk.
        app.workspace = None;
        app.last_in_use = None;
        app.step_to = None;
        app.joining.clear();
        app.put_back_queue.clear();
        app.drifted.clear();
        app.drift_counts.clear();
        apply_hotkeys(app);
    }
    relink(app);
    // Where each screen is, for another desk to copy workspaces by.
    if desk::note_screens(&mut app.cfg, &app.sig, &app.mons, &app.links) {
        persist(app);
    }
    // The desk this one follows may have changed since it was last connected. Its screens are known now.
    if arrived && pull_followed(app) {
        forget_deleted(app);
        persist(app);
        apply_hotkeys(app);
    }
    // A screen that came, went, moved or changed size gets its picture again, at its new size (D794).
    if moved {
        wallpaper_screens(app, false);
    } else {
        wallpaper_sync(app, None);
    }
    if arrived {
        choose_in_use(app);
    }
    if plugged {
        desk_connected(app);
    }
    // New set of screens that's never been lined up: ask once. Only mark it
    // seen if the shell actually showed the prompt (it may not be up at login).
    // One that is a known desk with a screen replaced or removed says that instead.
    if keep_setup::offer(app)
        || new_screen(app)
            && notify(app, "New screen setup", "Click here to line up your screens.", BalloonAction::LineUp)
    {
        app.new_desk_shown = true;
        app.cfg.seen.push(app.sig.clone());
        persist(app);
    }
    warn_about_ease(app);
    update_tip(app);
    publish(app);
    if arrived {
        let name = app.cfg.desks.get(&app.sig).map(|d| d.name.as_str()).unwrap_or_default();
        api_server::broadcast("desk.changed", &json!({ "sig": app.sig, "name": name }));
    }
}

/// A set of screens Seam hasn't seen and would offer to line up: nothing lined up yet, asking
/// is on, the screens touch and this set hasn't been seen. The settings panel has the same rule.
pub(super) fn new_screen(app: &App) -> bool {
    app.links.is_empty() && app.cfg.ask_new_desks && has_neighbours(&app.mons) && !app.cfg.seen.contains(&app.sig)
}

pub(super) fn snapshot(app: &App) -> Snapshot {
    let desk = app.cfg.desks.get(&app.sig);
    let desk_zones = desk.map(|d| &d.zones);
    let list = desk.map(|d| workspace::list(&d.workspaces)).unwrap_or_default();
    let named = |id: Option<&str>| {
        let w = list.iter().find(|w| Some(w.id.as_str()) == id)?;
        let drifted = app.drifted.get(&w.id).copied().unwrap_or(false);
        let (moved, not_open) = app.drift_counts.get(&w.id).map_or((None, None), |(m, n)| (Some(*m), Some(*n)));
        Some(WorkspaceRef { id: w.id.clone(), name: w.name.clone(), drifted, moved, not_open })
    };
    let screens = app.mons.iter().enumerate().map(|(i, m)| Screen {
        number: i as u32 + 1,
        id: m.id.clone(),
        name: m.name.clone(),
        primary: m.primary,
        rect: ScreenRect { x: m.rect.left, y: m.rect.top, w: m.rect.width(), h: m.rect.height() },
        layout: seam::library::layout_id(desk_zones.and_then(|z| z.get(&m.id)).and_then(zones::layout_of).as_ref()),
        workspace: named(desk.and_then(|d| workspace::in_use_on(d, &m.id))),
    });
    let saved_name = desk.map(|d| d.name.clone()).filter(|n| !n.is_empty());
    // The one the tray and the API mean with no screen named (D785).
    let workspace = named(meant(app, None).as_deref());
    let session = saved_session(app).map(|s| SessionRef { saved_at: s.saved_at, windows: s.windows.len() });
    let stack = |s: snap::StackInfo| {
        let screen = app.mons.iter().position(|m| m.id == s.screen)? as u32 + 1;
        let span_to = (s.to != s.from).then_some(s.to as u32 + 1);
        Some(StackRef { screen, zone: s.from as u32 + 1, span_to, windows: s.windows, top: s.top })
    };
    let backup = seam::config::backup::health();
    let state = State {
        workspace,
        session,
        seam_version: env!("CARGO_PKG_VERSION").into(),
        packaged: app.packaged,
        update: app.update.clone(),
        remap: Remap::of(app.cfg.enabled, app.links.len()),
        zones: if app.cfg.zones.enabled { state::Zones::On } else { state::Zones::Off },
        spotlight: spotlight::is_on(),
        paused: standby::paused(),
        stepped_aside: standby::reason() == Some(standby::Standby::FullScreen),
        wm: WmState {
            other_wm: app.other_wm.map(String::from),
            manual_other_wm: app.cfg.windows.other_wm,
            focus_border: app.cfg.windows.focus_border,
            focus_color: app.cfg.windows.focus_color.clone(),
            pin_color: app.cfg.windows.pin_color.clone(),
        },
        desk: DeskRef { sig: app.sig.clone(), name: saved_name.unwrap_or_else(|| desk::default_name(&app.mons)) },
        screens: screens.collect(),
        screens_inactive: app.inactive.clone(),
        borders: desk::border_states(&app.mons, &app.links),
        hotkey_errors: app.hotkey_errors.clone(),
        last_align: app.last_align.clone(),
        clients: app.clients.clone(),
        restart_apps: app.restart_apps,
        windows_cursor_easing: app.cursor_easing,
        windows_hide_pointer_typing: pointer_hide::read(),
        stacks: snap::stacks().into_iter().filter_map(stack).collect(),
        tiling: tiling::tiling_state(app),
        config_sync: state::ConfigSync { state: seam::config::folder::state() },
        saves_held: Config::saves_held(),
        save_problem: Config::save_problem(),
        stepped_aside_for: standby::full_screen_app(),
        backup_failed: backup.failed,
        last_backup: backup.last_good,
        safe_mode: seam::safe::is_on(),
        theme: theme::state(app),
        kin: keep_setup::kin(app),
    };
    Snapshot { state, config: serde_json::to_value(&app.cfg).unwrap_or_default() }
}

/// Tell API clients what the tray is doing now.
pub(super) fn publish(app: &mut App) {
    if api_server::publish(snapshot(app), &app.cfg.api) {
        send_state_event(app);
    }
}

/// At most one `state.changed` per 100 ms. The last change always goes out,
/// because the timer sends whatever the state is by then.
pub(super) fn send_state_event(app: &mut App) {
    if app.last_state_event.is_some_and(|sent| sent.elapsed() < STATE_EVENT_GAP) {
        unsafe { SetTimer(Some(app.hwnd), TIMER_STATE, STATE_EVENT_GAP.as_millis() as u32, None) };
        return;
    }
    app.last_state_event = Some(Instant::now());
    let state = serde_json::to_value(snapshot(app).state).unwrap_or_default();
    api_server::broadcast("state.changed", &state);
}
