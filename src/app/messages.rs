//! The tray window's message handler.

use super::*;

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_APP_TRAY => {
                on_tray_event(hwnd, wparam, lparam);
                LRESULT(0)
            }
            m if m == WM_APP + 10 => {
                with_app(show_menu);
                LRESULT(0)
            }
            m if m == WM_APP + 12 => {
                with_app(|a| tray_click(a, wparam));
                LRESULT(0)
            }
            // Needs no `App`, so a menu that is open doesn't drop the key that gets a screen back.
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_RESET_SCREENS => {
                displays::reset_from_key(hwnd);
                LRESULT(0)
            }
            // Kept while Seam stands by, like Reset screens: it gets the pointer out of a game.
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_JUMP => {
                with_app(|a| jump::open_jump(a, true, false));
                LRESULT(0)
            }
            crate::locate_win::WM_APP_LOCATE => {
                let at = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                with_app(|a| locate::requested(a, wparam.0, at));
                LRESULT(0)
            }
            WM_HOTKEY => {
                on_hotkey(wparam.0 as i32);
                LRESULT(0)
            }
            WM_APP_STANDBY => {
                if with_app(standby_check).is_none() {
                    SetTimer(Some(hwnd), standby::TIMER_STANDBY, 50, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == standby::TIMER_STANDBY => {
                if with_app(standby_check).is_some() {
                    let _ = KillTimer(Some(hwnd), standby::TIMER_STANDBY);
                }
                LRESULT(0)
            }
            WM_APP_SWITCHED => {
                with_app(switched);
                LRESULT(0)
            }
            WM_APP_SWITCH_STARTING => {
                with_app(starting);
                LRESULT(0)
            }
            WM_APP_SWITCH_STARTED => {
                with_app(|a| started(a, wparam.0 as u64));
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_STARTING => {
                with_app(starting_due);
                LRESULT(0)
            }
            WM_APP_CAPTURED => {
                with_app(captured);
                LRESULT(0)
            }
            WM_APP_CLOSED => {
                with_app(closed);
                LRESULT(0)
            }
            WM_APP_WS_MOVED => {
                with_app(|a| ws_moved(a, wparam.0 as u32));
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_DRIFT => {
                if with_app(drift_due).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_DRIFT);
                }
                LRESULT(0)
            }
            WM_APP_DRIFT => {
                with_app(drift_checked);
                LRESULT(0)
            }
            WM_APP_SHOW_ROW => {
                show_window(HWND(wparam.0 as *mut _));
                LRESULT(0)
            }
            WM_APP_ROWS_REFRESHED => {
                with_app(refreshed);
                LRESULT(0)
            }
            WM_APP_SENT => {
                with_app(sent_to_join);
                LRESULT(0)
            }
            WM_APP_DETECTED => {
                with_app(detected_in_use);
                LRESULT(0)
            }
            WM_APP_SESSION => {
                with_app(session_captured);
                LRESULT(0)
            }
            WM_APP_WINDOWS_CHANGED => {
                snap::tiling_pins();
                with_app(|a| windows_changed(a));
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_SESSION => {
                if with_app(start_session_capture).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_SESSION);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_SESSION_OFFER => {
                if with_app(sign_in_tick).unwrap_or(false) {
                    let _ = KillTimer(Some(hwnd), TIMER_SESSION_OFFER);
                }
                LRESULT(0)
            }
            wm::WM_APP_PIN_CLOSED => {
                with_app(pin_closed);
                LRESULT(0)
            }
            WM_QUERYENDSESSION => {
                with_app(query_end_session);
                LRESULT(1)
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    seam::safe::clean();
                    displays::settle_before_exit(displays::SIGN_OUT_WAITS);
                    with_app(end_session);
                } else {
                    // The sign-out was called off.
                    with_app(|a| a.session_ending = false);
                }
                LRESULT(0)
            }
            WM_APP_API => {
                if with_app(drain_api).is_none() {
                    SetTimer(Some(hwnd), TIMER_API, 250, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_API => {
                if with_app(drain_api).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_API);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_STATE => {
                let _ = KillTimer(Some(hwnd), TIMER_STATE);
                with_app(send_state_event);
                LRESULT(0)
            }
            quicklayout::WM_APP_QUICK_LAYOUT => {
                if with_app(tile::apply_quick).is_none() {
                    SetTimer(Some(hwnd), TIMER_QUICK, 50, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_QUICK => {
                if with_app(tile::apply_quick).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_QUICK);
                }
                LRESULT(0)
            }
            snap::WM_APP_STACKS => {
                with_app(stacks_changed);
                LRESULT(0)
            }
            snap::WM_APP_STACKS_FOUND => {
                snap::stacks_found();
                LRESULT(0)
            }
            crate::overview_win::WM_APP_OVERVIEW => {
                if with_app(overview::overview_moves) != Some(true) {
                    SetTimer(Some(hwnd), TIMER_OVERVIEW, 50, None);
                }
                LRESULT(0)
            }
            mousewatch::WM_APP_CORNER => {
                with_app(overview::corner_rest);
                LRESULT(0)
            }
            mousewatch::WM_APP_WHEEL => {
                let (left, lag) = mousewatch::wheel_of(wparam.0);
                let at = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                with_app(|a| tiling::wheel(a, left, at, lag));
                LRESULT(0)
            }
            mousewatch::WM_APP_TRAY_WHEEL => {
                ddc::wheel_turned(hwnd, wparam.0 as i16 as i32);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_TRAY_WHEEL => {
                if with_app(ddc::wheel_due).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_TRAY_WHEEL);
                }
                LRESULT(0)
            }
            WM_APP_TRAY_LEVEL => {
                with_app(|a| show_wheel_level(a, wparam.0 as u32));
                SetTimer(Some(hwnd), TIMER_TRAY_TIP, 2_000, None);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_TRAY_TIP => {
                let _ = KillTimer(Some(hwnd), TIMER_TRAY_TIP);
                with_app(update_tip);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_OVERVIEW => {
                if with_app(overview::overview_moves) == Some(true) {
                    let _ = KillTimer(Some(hwnd), TIMER_OVERVIEW);
                }
                LRESULT(0)
            }
            crate::tiler::WM_APP_TILING => {
                // Busy elsewhere: the events stay with the worker's queue, and a timer tries again.
                if with_app(tiling::tiling_events) != Some(true) {
                    SetTimer(Some(hwnd), TIMER_TILING, 50, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_TILING => {
                if with_app(tiling::tiling_events) == Some(true) {
                    let _ = KillTimer(Some(hwnd), TIMER_TILING);
                }
                LRESULT(0)
            }
            crate::dragkeys::WM_APP_DRAG_KEY => {
                snap::drag_key(wparam.0 as u32, lparam.0 as u64);
                LRESULT(0)
            }
            altdrag::WM_APP_ALT_DRAG => {
                snap::alt_drag(HWND(lparam.0 as *mut _), wparam.0 == 1);
                LRESULT(0)
            }
            dividers::WM_APP_DIVIDER => {
                if with_app(share::divider_choice).is_none() {
                    SetTimer(Some(hwnd), TIMER_DIVIDER, 50, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_DIVIDER => {
                if with_app(share::divider_choice).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_DIVIDER);
                }
                LRESULT(0)
            }
            WM_APP_ALIGNED => {
                // Busy (menu open): the hook and the answer wait for the timer.
                if with_app(align_finished).is_none() {
                    SetTimer(Some(hwnd), TIMER_ALIGNED, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_ALIGNED => {
                if with_app(align_finished).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_ALIGNED);
                }
                LRESULT(0)
            }
            WM_APP_DISPLAYED => {
                displays::written(hwnd);
                // Busy elsewhere (menu open): the event is sent when the timer comes.
                if with_app(send_state_event).is_none() {
                    SetTimer(Some(hwnd), TIMER_STATE, 100, None);
                }
                // A workspace's display settings may be on the screens now.
                if with_app(|a| display_settled(a, false)).is_none() {
                    SetTimer(Some(hwnd), TIMER_DISPLAY_SET, 100, None);
                }
                LRESULT(0)
            }
            WM_APP_RESET => {
                if with_app(displays::announce_reset).is_none() {
                    SetTimer(Some(hwnd), TIMER_RESET_NOTE, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_SAFE_STABLE => {
                let _ = KillTimer(Some(hwnd), TIMER_SAFE_STABLE);
                seam::safe::stable();
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_RESET_NOTE => {
                if with_app(displays::announce_reset).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_RESET_NOTE);
                }
                LRESULT(0)
            }
            WM_APP_DISPLAY_SET => {
                if with_app(|a| display_settled(a, false)).is_none() {
                    SetTimer(Some(hwnd), TIMER_DISPLAY_SET, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_DISPLAY_SET => {
                if with_app(|a| display_settled(a, false)).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_DISPLAY_SET);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_DISPLAY => {
                // Needs no `App`, so a menu that is open doesn't hold the screens back. A write
                // still running: look again soon.
                if displays::timed_out(hwnd) {
                    let _ = KillTimer(Some(hwnd), TIMER_DISPLAY);
                } else {
                    SetTimer(Some(hwnd), TIMER_DISPLAY, 250, None);
                }
                LRESULT(0)
            }
            WM_APP_DDC | seam::display::veil::WM_APP_VEILS => {
                // Busy elsewhere: a timer tries again.
                if with_app(ddc_answered).is_none() {
                    SetTimer(Some(hwnd), TIMER_DDC, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_DDC => {
                if with_app(ddc_answered).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_DDC);
                }
                LRESULT(0)
            }
            seam::wallpaper::worker::WM_APP_WALLPAPER => {
                // Busy elsewhere: the reports wait with the worker, and a timer tries again.
                if with_app(wallpaper_reported).is_none() {
                    SetTimer(Some(hwnd), TIMER_WALLPAPER, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_WALLPAPER => {
                if with_app(wallpaper_reported).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_WALLPAPER);
                }
                LRESULT(0)
            }
            sync::WM_APP_SYNC => {
                with_app(sync::incoming);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == sync::TIMER_SYNC => {
                with_app(sync::incoming);
                LRESULT(0)
            }
            WM_APP_UPDATE => {
                with_app(update_read);
                LRESULT(0)
            }
            WM_APP_REFIT => {
                snap::refit_found();
                LRESULT(0)
            }
            WM_APP_REFIT_DONE => {
                with_app(refit_ended);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_RESTORE_OFFER => {
                with_app(restore_look);
                LRESULT(0)
            }
            snap::WM_APP_SWAP_LOOK => {
                snap::look_ready();
                LRESULT(0)
            }
            wincontrol::WM_APP_WINDOW => {
                // Busy elsewhere: the plan stays where it is, with its layout and its Undo, and a timer tries again.
                if with_app(window_planned).is_none() {
                    SetTimer(Some(hwnd), TIMER_WINDOW, 100, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_WINDOW => {
                // A plan an API client waits for is dropped after a while, and the client told. Splits, Undo and edge saves wait until they run.
                wincontrol::refuse_stale(WINDOW_WAIT);
                if with_app(window_planned).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_WINDOW);
                }
                LRESULT(0)
            }
            wm::WM_APP_WM => {
                if with_app(other_wm_changed).is_none() {
                    SetTimer(Some(hwnd), TIMER_OTHER_WM, 250, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_OTHER_WM => {
                if with_app(other_wm_changed).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_OTHER_WM);
                }
                LRESULT(0)
            }
            // The work area changed, which is what a scaling change or a moved taskbar does.
            // Windows' accent colour changed, which the focus border follows.
            WM_DWMCOLORIZATIONCOLORCHANGED => {
                wm::accent_changed();
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                if wparam.0 == SPI_SETWORKAREA.0 as usize {
                    snap::work_area_changed();
                    snap::display_changed();
                }
                // Seam's own pictures send this too; the worker tells them apart (D799).
                if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize {
                    with_app(|a| wallpaper_changed_outside(a));
                }
                // The colours changed, which is what switching the taskbar light or dark sends.
                if lparam.0 != 0 && PCWSTR(lparam.0 as *const u16).to_string().is_ok_and(|s| s == "ImmersiveColorSet") {
                    with_app(|a| {
                        theme_changed(a);
                        // The look may be the schedule's own switch, or a hand's.
                        if a.cfg.theme_schedule.mode != seam::display::theme::Mode::Off {
                            theme::refresh_looks();
                            publish(a);
                        }
                    });
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_APP_SNAP_BLOCKED => {
                let who = snap::take_blocked_app().unwrap_or_else(|| "This app".into());
                let body = format!(
                    "{who} runs as administrator, so Windows won't let Seam move it. Click for how to manage it"
                );
                with_app(|a| notify(a, "Seam", &body, BalloonAction::OpenPanel("help")));
                LRESULT(0)
            }
            crate::cycle_win::WM_APP_CYCLE_SKIPPED => {
                let who = crate::cycle_win::take_skipped_app().unwrap_or_else(|| "This app".into());
                let body = format!(
                    "{who} has windows that run as administrator, so Windows won't let Seam switch to them. Click for how to manage it"
                );
                with_app(|a| notify(a, "Seam", &body, BalloonAction::OpenPanel("help")));
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_UPDATE => {
                SetTimer(Some(hwnd), TIMER_UPDATE, UPDATE_CHECK_EVERY_MS, None);
                if with_app(|a| a.cfg.updates.auto_check).unwrap_or(false) {
                    check_for_updates(hwnd);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_AUTO_INSTALL => {
                with_app(auto_install);
                LRESULT(0)
            }
            WM_APP_LINEUP => {
                with_app(start_lineup);
                LRESULT(0)
            }
            overlay::WM_APP_CALIB_DONE => {
                with_app(|a| lineup_done(a, wparam.0 != 0));
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                on_display_change(hwnd, lparam);
                LRESULT(0)
            }
            WM_POWERBROADCAST => {
                if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize {
                    log::info!("resumed from sleep");
                    restore::CHANGE_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
                    with_app(cancel_restore_offer);
                    SetTimer(Some(hwnd), TIMER_REFRESH, 1500, None);
                    snap::display_changed();
                    // The screens answer DDC/CI slowly at first, so the schedule waits a few seconds.
                    with_app(|a| schedule::apply_later(a));
                }
                LRESULT(1)
            }
            WM_TIMER if wparam.0 == TIMER_SCHEDULE => {
                // A menu that is open holds the tick back a second; the tick sets the next one itself.
                if with_app(schedule::tick).is_none() {
                    SetTimer(Some(hwnd), TIMER_SCHEDULE, 1000, None);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_SCHEDULE_APPLY => {
                if with_app(schedule::apply_due).is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_SCHEDULE_APPLY);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_REARM => {
                hook::log_stats();
                if !overlay::is_active() {
                    with_app(|a| arm_hook(a));
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_REFRESH => {
                // If the app is busy (menu open), keep the timer and try again.
                let refreshed = with_app(|a| {
                    settle_restore_offer(a);
                    refresh(a);
                    displays::forget_stale(&a.mons);
                    // A switch's windows that waited for its display settings go on the new layout.
                    display_settled(a, true);
                });
                if refreshed.is_some() {
                    let _ = KillTimer(Some(hwnd), TIMER_REFRESH);
                    with_app(arm_restore_offer);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                on_destroy();
                LRESULT(0)
            }
            m if with_app(|a| a.taskbar_created == m).unwrap_or(false) => {
                // Explorer (re)started: put the icon back, and retry a prompt
                // that couldn't be shown earlier.
                with_app(|a| {
                    add_icon(a);
                    refresh(a);
                    // Windows keeps the paths, but the cache may have been cleaned meanwhile.
                    wallpaper_screens(a, true);
                });
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// A tray icon event: the menu and clicks are posted on, a balloon click runs its action.
/// The icon's anchor point comes in `wparam`, and is passed on with a click.
unsafe fn on_tray_event(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    unsafe {
        let event = (lparam.0 & 0xffff) as u32;
        match event {
            WM_CONTEXTMENU | WM_RBUTTONUP => {
                // The menu runs a nested loop; take the app out of the cell
                // only through with_app, and do it after this message returns.
                let _ = PostMessageW(Some(hwnd), WM_APP + 10, WPARAM(0), LPARAM(0));
            }
            NIN_SELECT | NIN_KEYSELECT => {
                let _ = PostMessageW(Some(hwnd), WM_APP + 12, wparam, LPARAM(0));
            }
            WM_MOUSEMOVE => {
                with_app(icon_hovered);
            }
            NIN_BALLOONUSERCLICK => on_balloon_click(hwnd),
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => {
                with_app(balloon_faded);
            }
            _ => {}
        }
    }
}

unsafe fn on_balloon_click(hwnd: HWND) {
    unsafe {
        let click = with_app(|a| std::mem::replace(&mut a.balloon_action, BalloonAction::None));
        match click {
            Some(BalloonAction::LineUp) => {
                let _ = PostMessageW(Some(hwnd), WM_APP_LINEUP, WPARAM(0), LPARAM(0));
            }
            Some(BalloonAction::OpenPanel(page)) => {
                with_app(|a| open_panel(a, Some(page)));
            }
            Some(BalloonAction::Reopen) => {
                with_app(reopen_closed);
            }
            Some(BalloonAction::UndoQuickSave) => {
                with_app(undo_quick_save);
            }
            Some(BalloonAction::KeepSetup) => {
                with_app(keep_setup::offered);
            }
            Some(BalloonAction::UndoKeepSetup) => {
                with_app(keep_setup::undo_offered);
            }
            Some(BalloonAction::UndoMinimize) => {
                with_app(undo_minimize);
            }
            Some(BalloonAction::UndoTile) => {
                with_app(undo_tile);
            }
            Some(BalloonAction::UndoFree) => {
                with_app(tiling::undo_free);
            }
            Some(BalloonAction::LeaveSafeMode) => {
                with_app(safe_mode::leave);
            }
            Some(BalloonAction::CancelSwitch) => {
                switcher::cancel();
            }
            Some(BalloonAction::OpenSwitched) => {
                with_app(open_switched);
            }
            Some(BalloonAction::OpenWorkspace) => {
                with_app(open_offered);
            }
            Some(BalloonAction::RestoreAfterScreens) => {
                with_app(restore_offered);
            }
            Some(BalloonAction::RestoreSession) => {
                with_app(|a| {
                    if let Some(Err(e)) = a.session_offer.take().map(|s| restore_session(a, s)) {
                        log::info!("last session: {}", e.message);
                    }
                });
            }
            _ => {}
        }
    }
}

unsafe fn on_hotkey(id: i32) {
    unsafe {
        match id {
            HOTKEY_LINE_UP => {
                with_app(start_lineup);
            }
            HOTKEY_PAUSE => {
                with_app(|a| set_remap(a, !a.cfg.enabled));
            }
            HOTKEY_PAUSE_SEAM => {
                with_app(|a| set_paused(a, None));
            }
            HOTKEY_LOCATE => {
                with_app(locate::show);
            }
            HOTKEY_POINTER_WRAP => {
                with_app(wrap_from_key);
            }
            id @ (HOTKEY_BRIGHTNESS_UP | HOTKEY_BRIGHTNESS_DOWN) => {
                with_app(|a| ddc::step_from_key(a, id == HOTKEY_BRIGHTNESS_UP));
            }
            HOTKEY_DISPLAYS_OFF => ddc::displays_off(),
            HOTKEY_NIGHT_LIGHT => {
                with_app(ddc::night_from_key);
            }
            id @ (HOTKEY_NEXT_ZONE | HOTKEY_PREV_ZONE) => {
                if let Err(why) = snap::move_foreground(id == HOTKEY_NEXT_ZONE) {
                    log::info!("zone hotkey: {why}");
                }
            }
            HOTKEY_CAPTURE => {
                with_app(|a| start_capture(a, None, None, None, None, None));
            }
            id @ (HOTKEY_PIN_TOP | HOTKEY_PIN_STICKY) => {
                let kind = if id == HOTKEY_PIN_TOP { PinKind::Top } else { PinKind::Sticky };
                wm::pin(kind, None, GetForegroundWindow().0 as isize, None);
            }
            HOTKEY_RELEASE => wm::release(None),
            HOTKEY_SNAP_BACK => {
                if let Some(Err(e)) = with_app(|a| snap_back(a, OnScreen::Pointer, false, Via::local())) {
                    log::info!("snap back hotkey: {}", e.message);
                }
            }
            HOTKEY_SWITCH_BACK => {
                with_app(|a| {
                    if let Err(e) = switch_back(a, OnScreen::Pointer, false, Via::local()) {
                        log::info!("switch back hotkey: {}", e.message);
                        notify(a, "Switch back", &e.message, BalloonAction::None);
                    }
                });
            }
            id @ (HOTKEY_WORKSPACE_NEXT | HOTKEY_WORKSPACE_PREV) => {
                let (dir, title) = if id == HOTKEY_WORKSPACE_NEXT {
                    (Step::Next, "Next workspace")
                } else {
                    (Step::Previous, "Previous workspace")
                };
                with_app(|a| {
                    if let Err(e) = step(a, dir, OnScreen::Pointer, false, Via::local()) {
                        log::info!("workspace step hotkey: {}", e.message);
                        notify(a, title, &e.message, BalloonAction::None);
                    }
                });
            }
            id @ (HOTKEY_ADD_TO_NEXT | HOTKEY_ADD_TO_PREV) => {
                let dir = if id == HOTKEY_ADD_TO_NEXT { Step::Next } else { Step::Previous };
                with_app(|a| step_add(a, dir));
            }
            HOTKEY_CLOSE_WORKSPACE => {
                with_app(|a| start_close_here(a, "Close this workspace", Ask::List, OnScreen::Pointer));
            }
            HOTKEY_MINIMIZE_WORKSPACE => {
                with_app(|a| start_close_here(a, "Minimize this workspace", Ask::Minimize, OnScreen::Pointer));
            }
            HOTKEY_FOCUS_ONLY => {
                with_app(|a| start_focus_only(a, FocusScope::Screen, None));
            }
            HOTKEY_SPOTLIGHT => {
                with_app(|a| set_spotlight(a, None));
            }
            HOTKEY_QUICK_SAVE => {
                if let Some(Some(Err(e))) = with_app(|a| quick_save(a, OnScreen::Pointer, None)) {
                    log::info!("quick save hotkey: {}", e.message);
                }
            }
            HOTKEY_TILE_SCREEN => {
                with_app(|a| start_tile(a, tile::pointer(), None));
            }
            HOTKEY_FIT_GROUP => {
                with_app(|a| fit_group(a, None, None));
            }
            id @ (HOTKEY_STACK_NEXT | HOTKEY_STACK_PREV) => {
                if let Err(why) = snap::stack_cycle(GetForegroundWindow(), id == HOTKEY_STACK_NEXT, false) {
                    log::info!("stack hotkey: {why}");
                }
            }
            id @ (HOTKEY_CYCLE_NEXT | HOTKEY_CYCLE_PREV) => {
                with_app(|a| cycle::press(a, id == HOTKEY_CYCLE_PREV));
            }
            HOTKEY_FLOAT_TILE => tiling::float_or_tile(),
            HOTKEY_NEXT_LAYOUT => {
                with_app(tiling::next_layout);
            }
            HOTKEY_FILL_SCREEN => tiling::fill_screen(),
            HOTKEY_SHOW_SHORTCUTS => {
                with_app(|a| sheet::open_sheet(a, true, false));
            }
            HOTKEY_OVERVIEW => {
                with_app(|a| overview::open_overview(a, true, false));
            }
            HOTKEY_FREE_TILING => {
                with_app(|a| tiling::free_tiling(a, None, None));
            }
            id @ (HOTKEY_ROTATE | HOTKEY_ROTATE_BACK) => {
                with_app(|a| turn::start_turn(a, Verb::Rotate, None, id == HOTKEY_ROTATE, None));
            }
            id @ (HOTKEY_ROTATE_SCREENS | HOTKEY_ROTATE_SCREENS_BACK) => {
                with_app(|a| turn::start_across(a, id == HOTKEY_ROTATE_SCREENS_BACK, None));
            }
            HOTKEY_RESET_SIZES => {
                with_app(|a| turn::start_turn(a, Verb::Reset, None, true, None));
            }
            id @ (HOTKEY_SCROLL_LEFT | HOTKEY_SCROLL_RIGHT) => {
                with_app(|a| tiling::scroll(a, None, id == HOTKEY_SCROLL_LEFT, None));
            }
            HOTKEY_COLUMN_LEFT => tiling::column(Some(true)),
            HOTKEY_COLUMN_RIGHT => tiling::column(Some(false)),
            HOTKEY_COLUMN_WIDTH => tiling::column(None),
            id if (HOTKEY_ADD_TO..HOTKEY_ADD_TO + ADD_TO_KEYS).contains(&id) => {
                with_app(|a| start_add_window(a, Which::Number((id - HOTKEY_ADD_TO) as usize + 1), None, None));
            }
            HOTKEY_DIVIDER_MENU => {
                if let Err(why) = snap::size_menu(GetForegroundWindow()) {
                    log::info!("size menu hotkey: {why}");
                }
            }
            HOTKEY_QUICK_LAYOUT => {
                if let Some(Err(why)) = with_app(|a| tile::open_quick_layout(a, None, false)) {
                    log::info!("quick layout hotkey: {why}");
                }
            }
            id @ (HOTKEY_GROW | HOTKEY_SHRINK | HOTKEY_PRIORITY) => {
                let verb = match id {
                    HOTKEY_GROW => GroupVerb::Grow(None),
                    HOTKEY_SHRINK => GroupVerb::Shrink(None),
                    _ => GroupVerb::Priority,
                };
                with_app(|a| start_group(a, verb, None));
            }
            id if (HOTKEY_WINDOW..HOTKEY_WINDOW + WINDOW_KEYS).contains(&id) => {
                with_app(|a| {
                    let (verb, dir, _) = a.cfg.hotkeys.directional()[(id - HOTKEY_WINDOW) as usize];
                    if let (Some(verb), Some(dir)) = (WindowVerb::parse(verb), Dir::parse(dir)) {
                        start_window(a, verb, dir, None);
                    }
                });
            }
            slot if ddc::is_input_key(slot) => {
                with_app(|a| {
                    let action = a.bound.iter().find(|(id, ..)| *id == slot).map(|(_, action, _)| action.clone());
                    if let Some(key) = action.as_deref().and_then(|action| action.strip_prefix("input:")) {
                        ddc::switch_from_key(a, key);
                    }
                });
            }
            slot if (HOTKEY_PRESET..HOTKEY_PRESET + PRESET_KEYS as i32).contains(&slot) => {
                with_app(|a| {
                    let action = a.bound.iter().find(|(id, ..)| *id == slot).map(|(_, action, _)| action.clone());
                    if let Some(id) = action.as_deref().and_then(|action| action.strip_prefix("preset:")) {
                        presets::apply_from_key(a, id);
                    }
                });
            }
            slot if ddc::is_workspace_key(slot) => {
                with_app(|a| {
                    let action = a.bound.iter().find(|(id, ..)| *id == slot).map(|(_, action, _)| action.clone());
                    let id = action.as_deref().and_then(|action| action.strip_prefix("workspace:"));
                    if let Some(Err(e)) = id.map(|id| start_switch(a, Some(id), None, false, Via::local())) {
                        log::info!("workspace hotkey: {}", e.message);
                    }
                });
            }
            _ => {}
        }
    }
}

unsafe fn on_display_change(hwnd: HWND, lparam: LPARAM) {
    unsafe {
        log::info!(
            "display change: {}x{}, overlay active: {}",
            lparam.0 & 0xffff,
            (lparam.0 >> 16) & 0xffff,
            overlay::is_active()
        );
        // Screens changed under us: a half-finished line-up no longer applies.
        if overlay::is_active() {
            overlay::cancel();
        }
        restore::CHANGE_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
        with_app(cancel_restore_offer);
        // Another screen may be on a connector, so what was read of its modes is stale.
        seam::display::forget_modes();
        // One that follows Seam's own change is part of it.
        displays::display_changed();
        SetTimer(Some(hwnd), TIMER_REFRESH, 800, None);
        snap::display_changed();
    }
}

unsafe fn on_destroy() {
    unsafe {
        // Every orderly exit comes through here: a quit, an update, a restart for the Seam window.
        seam::safe::clean();
        hook::enable(false);
        // A change that wasn't kept goes back first: nothing else can after Seam is gone.
        displays::settle_before_exit(displays::QUIT_WAITS);
        // The software dimming goes with Seam.
        seam::display::veil::clear();
        // One second for the whole quit: the pins, the tiled windows and the parked ones share it.
        let until = Instant::now() + Duration::from_secs(1);
        let mut wallpaper_back = None;
        if with_app(|a| a.release_on_exit).unwrap_or(false) {
            // Asked first, so the worker puts mine back while the rest of the quit runs (D798).
            wallpaper_back = with_app(wallpaper_quit).flatten();
            wm::release_before_exit();
            // A quit the user asked for, the same signal as pins: not an update, a crash or a sign-out.
            if with_app(|a| a.cfg.zones.tiling_free_on_quit).unwrap_or(false) {
                snap::tiling_free_for_quit(until);
                // As Free all windows does: tiling is off there when Seam starts again.
                with_app(|a| {
                    if let Some(desk) = a.cfg.desks.get_mut(&a.sig) {
                        seam::config::clear_tiling(&mut desk.tiling);
                    }
                    persist(a);
                });
            }
        }
        // No window stays parked off every screen once Seam is gone, whatever the quit.
        snap::tiling_unpark_for_quit(until);
        snap::shutdown();
        altdrag::stop();
        mousewatch::stop();
        spotlight::stop();
        crate::overview_win::shutdown();
        crate::jump_win::shutdown();
        crate::locate_win::shutdown();
        crate::sheet_win::shutdown();
        // What's left of the second. Without an answer in time the journal stays for the next start.
        if let Some(back) = wallpaper_back
            && back.recv_timeout(until.saturating_duration_since(Instant::now())) != Ok(true)
        {
            log::info!("wallpaper: your own didn't go back before quitting, so the record stays");
        }
        with_app(|a| {
            let nid = tray_data(a);
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if let Some(saver) = a.saver.take() {
                saver.finish();
            }
        });
        // Last, so the tray icon doesn't linger while the hook waits for a release.
        altdrag::shutdown();
        PostQuitMessage(0);
    }
}
