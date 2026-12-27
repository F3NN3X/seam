//! The pointer remap, Windows' cursor easing, Hide pointer while typing and Line Up.

use super::*;

pub(super) fn set_remap(app: &mut App, on: bool) {
    let turned_on = on && !app.cfg.enabled;
    app.cfg.enabled = on;
    persist(app);
    relink(app);
    if turned_on {
        warn_about_ease(app);
    }
    publish(app);
}

/// Turn wrapping the pointer at the edges of the desk on or off, or over with `None`, in the
/// config. Answers whether that changed it.
fn switch_wrap(cfg: &mut Config, on: Option<bool>) -> bool {
    let on = on.unwrap_or(!cfg.pointer.wrap.on);
    let changed = on != cfg.pointer.wrap.on;
    cfg.pointer.wrap.on = on;
    changed
}

/// `switch_wrap`, saved and put to work. Answers whether it is on now.
pub(super) fn set_wrap(app: &mut App, on: Option<bool>) -> bool {
    if switch_wrap(&mut app.cfg, on) {
        persist(app);
        relink(app);
        publish(app);
    }
    app.cfg.pointer.wrap.on
}

/// The shortcut turns wrap over, and a balloon says which way, as nothing else shows it.
pub(super) fn wrap_from_key(app: &mut App) {
    let (title, body) = match (set_wrap(app, None), remapping(app)) {
        (true, true) => ("Pointer wrap is on", "Move off an edge of the desk to come in at the opposite one"),
        (true, false) => ("Pointer wrap is on", "It works once Remap pointer at borders is on"),
        (false, _) => ("Pointer wrap is off", "The pointer stops at the edges of the desk"),
    };
    notify(app, title, body, BalloonAction::None);
}

/// The remap needs this Windows setting, so say so if it's off. Read again each
/// time, since it has no change event. While the panel is open it asks instead
/// and shows the setting on Displays, so the balloon is only for when it's closed.
pub(super) fn warn_about_ease(app: &mut App) {
    app.cursor_easing = ease::read();
    let panel_open = app.clients.iter().any(|c| c == "panel");
    if app.links.is_empty() || app.ease_warned || app.cursor_easing != Some(false) || panel_open {
        return;
    }
    log::info!("Ease cursor movement is off");
    app.ease_warned = notify(
        app,
        "Ease cursor movement is off",
        "Click to turn it on in Seam, or the pointer can stop at screen edges.",
        BalloonAction::OpenPanel("displays"),
    );
}

/// Turn on Windows' "Ease cursor movement between displays". Seam never turns it off.
pub(super) fn set_cursor_easing(app: &mut App, on: bool) -> Reply {
    if !on {
        return refused("Seam only turns Ease cursor movement on. Turn it off in Display settings");
    }
    let before = ease::read();
    let written = ease::turn_on();
    app.cursor_easing = ease::read();
    log::info!("cursor easing: {before:?} to {:?}, {written:?}", app.cursor_easing);
    if let Err(why) = written {
        publish(app);
        return refused(why);
    }
    // Nothing is left to ask about.
    if !app.cfg.cursor_easing_asked {
        app.cfg.cursor_easing_asked = true;
        persist(app);
    }
    // The broadcast waits on other apps' windows, so it stays off this thread.
    if std::thread::Builder::new().name("seam-easing".into()).spawn(ease::announce).is_err() {
        log::info!("cursor easing: couldn't start the broadcast");
    }
    publish(app);
    Ok(json!({ "on": app.cursor_easing }))
}

/// Set Windows' "Hide pointer while typing", on or off, and say what Windows kept.
pub(super) fn set_hide_pointer_typing(app: &mut App, on: bool) -> Reply {
    let before = pointer_hide::read();
    let written = pointer_hide::set(on);
    let after = pointer_hide::read();
    log::info!("hide pointer while typing: {before:?} to {after:?}, wanted {on}, {written:?}");
    // Announce even when it didn't stick, since the value may have changed.
    // The broadcast waits on other apps' windows, so it stays off this thread.
    if std::thread::Builder::new().name("seam-hide-typing".into()).spawn(pointer_hide::announce).is_err() {
        log::info!("hide pointer while typing: couldn't start the broadcast");
    }
    if let Err(why) = written {
        publish(app);
        return refused(why);
    }
    publish(app);
    Ok(json!({ "on": after }))
}

pub(super) fn start_lineup(app: &mut App) {
    // The screens are about to move under it, and it would put the hook in during the mode set.
    if aligning() {
        log::info!("line up not opened: the arrangement is being aligned");
        return;
    }
    let mons = monitors::enumerate();
    let sig = signature(mons.iter().map(|m| m.id.as_str()));
    let saved = app.cfg.desks.get(&sig).map(|d| d.borders.clone()).unwrap_or_default();
    if !overlay::start(app.hwnd, mons, &saved, app.keeps.glue(&sig), app.cfg.lineup_measure) {
        notify(
            app,
            "Nothing to line up",
            "Seam needs two or more screens that touch in the Windows arrangement.",
            BalloonAction::None,
        );
    }
}

pub(super) fn lineup_done(app: &mut App, accepted: bool) {
    snap::line_up_ended();
    if let (true, Some(res)) = (accepted, overlay::take_result()) {
        let mons = monitors::enumerate();
        let sig = signature(mons.iter().map(|m| m.id.as_str()));
        let links = resolve(&mons, Some(&res));
        desk::note_active(&mut app.cfg, &sig, &mons, unix_now());
        if let Some(desk) = app.cfg.desks.get_mut(&sig) {
            desk.borders = res;
            desk.lined_up_at = Some(unix_now());
        }
        app.keeps.lined_up(&sig);
        if !app.cfg.seen.contains(&sig) {
            app.cfg.seen.push(sig);
        }
        app.cfg.enabled = true;
        persist(app);
        // A mode set can stall input for seconds; never let it run under the
        // hook, or Windows may silently remove it.
        hook::enable(false);
        let msg = if app.cfg.align_arrangement {
            let res = arrange::align(&mons, &links);
            log::info!("arrangement result: {res:?}");
            let message = res.as_ref().err().cloned().unwrap_or_default();
            app.last_align = Some(AlignResult { ok: res.is_ok(), message });
            match res {
                Ok(_) => "The pointer now crosses where your screens meet.".to_string(),
                Err(e) => format!("Pointer remap is on. Windows arrangement unchanged. {e}."),
            }
        } else {
            log::info!("arrangement skipped: setting is off");
            "The pointer now crosses where your screens meet.".to_string()
        };
        refresh(app);
        // The borders are saved, so the screens stand where Line Up put them (D808).
        wallpaper_sync(app, None);
        notify(app, "Screens lined up", &msg, BalloonAction::None);
        api_server::broadcast("lineup.finished", &json!({ "saved": true }));
    } else {
        refresh(app);
        api_server::broadcast("lineup.finished", &json!({ "saved": false }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::geom::Side;
    use seam::config::PointerWrap;

    #[test]
    fn switching_wrap_turns_it_over_or_sets_it_and_says_when_it_changed() {
        let mut cfg = Config::default();
        assert!(switch_wrap(&mut cfg, None) && cfg.pointer.wrap.on);
        assert!(!switch_wrap(&mut cfg, Some(true)) && cfg.pointer.wrap.on);
        assert!(switch_wrap(&mut cfg, None) && !cfg.pointer.wrap.on);
        assert!(!switch_wrap(&mut cfg, Some(false)) && !cfg.pointer.wrap.on);
        // The rest of the setting stays as it was.
        cfg.pointer.wrap.ways = "up_down".into();
        switch_wrap(&mut cfg, Some(true));
        assert_eq!(cfg.pointer.wrap.ways, "up_down");
    }

    #[test]
    fn the_hook_is_in_only_when_wanted_and_never_during_an_alignment() {
        let plain = Config::default().pointer;
        let mut resist = plain.clone();
        resist.edge_resistance_px = 60;
        let mut wrap = plain.clone();
        wrap.wrap.on = true;
        // Borders are enough on their own, and edge resistance or wrap once there are two screens.
        assert!(hook_wanted(true, false, 2, true, &plain));
        assert!(!hook_wanted(true, false, 2, false, &plain));
        for pointer in [&resist, &wrap] {
            assert!(hook_wanted(true, false, 2, false, pointer));
            assert!(!hook_wanted(true, false, 1, false, pointer));
        }
        for pointer in [&plain, &resist, &wrap] {
            // Off or paused, and while the screens are being moved.
            assert!(!hook_wanted(false, false, 2, true, pointer));
            assert!(!hook_wanted(true, true, 2, true, pointer));
        }
    }

    #[test]
    fn an_alignment_counts_only_until_the_screens_have_moved() {
        let set = |job| *ALIGNING.lock().unwrap() = job;
        assert!(!aligning());
        let (reply, _answer) = channel();
        set(Some(Aligning { reply: reply.clone(), result: None }));
        assert!(aligning());
        // Done, and only waiting for the tray to answer, as while its menu is open.
        set(Some(Aligning { reply, result: Some(Ok(true)) }));
        assert!(!aligning());
        set(None);
    }

    fn mon(i: usize, rect: Rect) -> Mon {
        Mon {
            id: format!("m{i}"),
            gdi: String::new(),
            name: String::new(),
            named: false,
            rect,
            raw_dpi: 96.0,
            primary: i == 0,
        }
    }

    #[test]
    fn the_wrap_table_follows_the_setting_and_keeps_out_of_the_overview_corner() {
        let mons = [mon(0, Rect::new(0, 0, 1000, 1000)), mon(1, Rect::new(1000, 0, 1000, 1000))];
        let wrap = PointerWrap { on: true, ways: "up_down".into(), hold: "ctrl".into() };
        let spot = mousewatch::Spot { left: 0, top: 0, right: 4, bottom: 4 };
        let table = wrap_of(&wrap, &mons, &[], &[spot]);
        assert!(!table.spans.is_empty());
        assert!(table.spans.iter().all(|s| matches!(s.side, Side::Top | Side::Bottom)));
        assert_eq!(table.keep_out, [Rect::new(0, 0, 4, 4)]);
        assert_eq!(table.key, crate::layout::WrapKey::Ctrl);
        // With the corner off there are no spots, and a name it doesn't know reads as the default.
        let wrap = PointerWrap { on: true, ways: "sideways".into(), hold: "alt".into() };
        let table = wrap_of(&wrap, &mons, &[], &[]);
        assert!(table.keep_out.is_empty());
        assert!(table.spans.iter().any(|s| s.side == Side::Left) && table.spans.iter().any(|s| s.side == Side::Top));
        assert_eq!(table.key, crate::layout::WrapKey::None);
    }
}
