//! Tray app: owns config, tracks monitor changes, runs the hook and the overlay.

mod color;
mod commands;
mod cycle;
mod ddc;
mod displays;
mod escape;
mod jump;
mod keep_setup;
mod locate;
mod messages;
mod night;
mod overview;
mod pause;
mod pointer;
mod report;
mod restore;
mod safe_mode;
mod save_loop;
mod schedule;
mod session;
mod share;
mod sheet;
mod signin;
mod start;
mod sync;
mod theme;
mod tile;
mod tiling;
mod tray_icon;
mod turn;
mod update;
mod wallpapers;
mod workspaces;

use crate::api_server::{self, Queued};
use crate::config::{Config, MAX_EDGE_RESISTANCE_PX, MAX_GLUE_PUSH_PX, signature};
use crate::desk::{self, has_neighbours, resolve};
use crate::hook;
use crate::layout::{Link, Live, Ways, Wrap, WrapKey, wrap_spans};
use crate::live::{WM_APP_DETECTED, WM_APP_DRIFT, WM_APP_SENT, WM_APP_SHOW_ROW};
use crate::log;
use crate::monitors::{self, Mon};
use crate::snap::{self, WM_APP_REFIT, WM_APP_REFIT_DONE, WM_APP_SNAP_BLOCKED};
use crate::standby::{self, WM_APP_STANDBY};
use crate::switcher::{
    self, AppRules, CaptureJob, LiveWorkspace, Screen as SwitchScreen, SwitchJob, WM_APP_CAPTURED, WM_APP_CLOSED,
    WM_APP_ROWS_REFRESHED, WM_APP_SESSION, WM_APP_SWITCH_STARTED, WM_APP_SWITCH_STARTING, WM_APP_SWITCHED,
};
use crate::tray::{CLASS, WM_APP_API, WM_APP_LINEUP, WM_APP_WINDOWS_CHANGED};
use crate::wm::{Pinned, WM_APP_WS_MOVED};
use crate::{
    altdrag, arrange, dividers, ease, focus_only, hotkey, identify, live, locate_win, mousewatch, overlay,
    pointer_hide, quicklayout, showlayout, spotlight, switch_label, wincontrol, wm,
};
use commands::{align_finished, busy, drain_api, patch_config, refused, show_window};
use ddc::answered as ddc_answered;
use messages::wndproc;
use pause::{set_paused, standby_check, standby_configure};
use pointer::{
    lineup_done, set_cursor_easing, set_hide_pointer_typing, set_remap, set_wrap, start_lineup, warn_about_ease,
    wrap_from_key,
};
use report::{publish, refresh, send_state_event, snapshot};
use restore::{
    arm_restore_offer, balloon_faded, cancel_restore_offer, refit_ended, restore_checked, restore_look,
    restore_offered, settle_restore_offer,
};
use seam::api::{self, Client, Command, FocusScope, GroupVerb, PinKind, Reply, RpcError, WindowVerb};
use seam::config::{ClosedApps, RestoreApps, TrayClick, Turn};
use seam::direction::Dir;
use seam::state::{
    self, AlignResult, DeskRef, HotkeyError, Remap, Screen, ScreenRect, SessionRef, Snapshot, StackRef, State,
    UpdateState, WmState, WorkspaceRef,
};
use seam::workspace::{self, Rule, SESSION_ID, Session, Step, Workspace};
use seam::zones;
use seam::{autostart, install, package, process, quickpanel, restart_apps, updates};
use serde_json::{Value, json};
use session::{
    check_restart_apps, end_session, offer_session, pin_closed, query_end_session, reopen_closed, restore_session,
    saved_session, session_captured, start_session_capture, sync_restart_apps, windows_changed,
};
use signin::{SignInRun, arm, begin, cancel_sign_in, open_offered, sign_in_tick};
pub use start::run;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tile::{fit_group, stacks_changed, start_tile, tile_finished, undo_tile};
use tray_icon::{
    TrayIcons, add_icon, clear_balloon, notify, show_menu, show_wheel_level, theme_changed, tray_data, update_tip,
};
use update::{
    arm_auto_install, auto_install, check_for_updates, clean_up_after_update, read_update_state, update_read,
};
use wallpapers::{
    Wallpapers, wallpaper_across, wallpaper_changed_outside, wallpaper_quit, wallpaper_reported, wallpaper_screens,
    wallpaper_set, wallpaper_state, wallpaper_switched, wallpaper_sync, wallpaper_turned,
};
use wincontrol::tile::{At, Verb};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, HOT_KEY_MODIFIERS, LASTINPUTINFO, RegisterHotKey, UnregisterHotKey,
    VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};
use workspaces::{Ask, Closing, Minimized, closed, start_close, start_close_here, undo_minimize};
use workspaces::{OnScreen, Via, copy_from_desk, follow_desk, move_workspace, pull_followed, step, step_add};
use workspaces::{WM_APP_DISPLAY_SET, capture_display, desk_connected, display_settled, presets};
use workspaces::{Which, create_workspace, edit_workspace, start_add_window, start_group, window_planned};
use workspaces::{
    apply_hotkeys, aside, capture_job, captured, choose_in_use, desk_workspaces, detected_in_use, drift_checked,
    drift_due, forget_deleted, live_of, migrate_hotkeys, other_wm_changed, quick_save, refreshed, set_default,
    set_spotlight, show_spotlight, snap_back, start_capture, start_focus_only, start_switch, start_switch_job,
    start_window, switch_back, switched, sync_live, undo_quick_save, update_from_panel, ws_moved,
};
use workspaces::{in_use_ids, meant, next_put_back, put_back_all, switch_back_id};
use workspaces::{last_switch, open_switched, sent_to_join, started, starting, starting_due};
use workspaces::{save_preview, start_preview};

const WM_APP_TRAY: u32 = WM_APP + 1;
/// A worker finished `arrangement.align`.
const WM_APP_ALIGNED: u32 = WM_APP + 11;
/// A worker read the updater's state file.
const WM_APP_UPDATE: u32 = WM_APP + 13;
/// A worker finished a change to the screens.
const WM_APP_DISPLAYED: u32 = WM_APP + 49;
/// The brightness worker finished a request.
const WM_APP_DDC: u32 = WM_APP + 51;
/// A reset of the screens is done and has a line to show.
const WM_APP_RESET: u32 = WM_APP + 54;
/// The wheel over the tray icon changed brightness: wparam is the level now, in %.
const WM_APP_TRAY_LEVEL: u32 = WM_APP + 57;
const TIMER_REFRESH: usize = 1;
/// The minute tick of brightness by time of day.
const TIMER_SCHEDULE: usize = 47;
/// Applies the schedule's level once the screens answer, after a resume or the start.
const TIMER_SCHEDULE_APPLY: usize = 48;
/// Retries the quick layout overlay's picks the app was too busy for (menu open).
const TIMER_QUICK: usize = 40;
/// Retries taking smart tiling's events the app was too busy for (menu open).
const TIMER_TILING: usize = 42;
/// Retries a divider menu's choice the app was too busy for (menu open).
const TIMER_DIVIDER: usize = 41;
/// Retries the overview's moves the snapping was too busy for (menu open).
const TIMER_OVERVIEW: usize = 43;
/// Retries taking the wallpaper worker's reports the app was too busy for (menu open).
const TIMER_WALLPAPER: usize = 44;
/// Retries taking the brightness worker's answers, and the veils, the app was too busy for (menu open).
const TIMER_DDC: usize = 45;
/// Retries what a workspace's display settings did that the app was too busy for (menu open).
const TIMER_DISPLAY_SET: usize = 46;
/// Windows silently removes low-level hooks that ever time out, so re-arm periodically.
const TIMER_REARM: usize = 2;
/// Retries API commands the app was too busy for (menu open).
const TIMER_API: usize = 4;
/// Sends a `state.changed` that came too soon after the last one.
const TIMER_STATE: usize = 5;
const STATE_EVENT_GAP: Duration = Duration::from_millis(100);
/// Starts the update check, 2 minutes after launch and then every 24 hours.
const TIMER_UPDATE: usize = 6;
/// Retries an automatic install until the PC is idle.
const TIMER_AUTO_INSTALL: usize = 7;
/// Retries taking in another window manager's news the app was too busy for (menu open).
const TIMER_OTHER_WM: usize = 8;
/// Saves the last session a while after Seam last pinned, placed or switched (D120).
const TIMER_SESSION: usize = 9;
const SESSION_SAVE_AFTER_MS: u32 = 30_000;
/// Offers the last session once the desktop has settled after sign-in.
const TIMER_SESSION_OFFER: usize = 10;
const SESSION_OFFER_AFTER_MS: u32 = 5_000;
/// Tries to show the offer while the shell isn't ready for notifications yet.
const SESSION_OFFER_TRIES: u8 = 12;
/// Looks whether the active workspace drifted, a moment after its windows last moved
/// or it was switched to, so a drag or a switch is checked once.
const TIMER_DRIFT: usize = 11;
const DRIFT_AFTER_MS: u32 = 400;
/// Retries window control's plan that the app was too busy for.
const TIMER_WINDOW: usize = 13;
/// A switch has been starting apps long enough to say so.
const TIMER_STARTING: usize = 14;
/// Looks whether the workspace in use needs the restore offer, once the screens have settled.
const TIMER_RESTORE_OFFER: usize = 15;
/// A change to the screens wasn't kept in time: put them back.
const TIMER_DISPLAY: usize = 17;
/// Retries the "Screens reset" notice the app was too busy for (menu open).
const TIMER_RESET_NOTE: usize = 49;
/// This run has lasted a minute, so stopping later says nothing of how it started (safe mode).
const TIMER_SAFE_STABLE: usize = 50;
/// Adds up the wheel over the tray icon for a moment, so the screens are asked once.
const TIMER_TRAY_WHEEL: usize = 51;
/// Puts the tray icon's tip back after it showed the brightness the wheel set.
const TIMER_TRAY_TIP: usize = 52;
/// An alignment finished while the app was busy (menu open).
const TIMER_ALIGNED: usize = 53;
/// How long after the refresh, with Keep windows in their zones off.
const RESTORE_OFFER_AFTER_MS: u32 = 3_000;
/// The same with it on, in case its run never ends: normally its end starts the look.
const RESTORE_OFFER_FALLBACK_MS: u32 = 10_000;
/// How long the answer of the live check counts for the restore offer.
const RESTORE_CHECK_FOR: Duration = Duration::from_secs(10);
/// How long after a desk arrives its windows are put back without asking: a return's display changes come in a burst.
const RETURN_PUT_BACK_FOR: Duration = Duration::from_secs(30);
/// How long a plan an API client waits for is kept for the app before it is dropped.
const WINDOW_WAIT: Duration = Duration::from_secs(2);
/// How long the end of a Windows session waits for the last session's capture.
const SESSION_END_WAIT: Duration = Duration::from_secs(2);
/// How long a restore whose apps Windows reopens waits for their windows (D128).
const ARRANGE_WAIT: Duration = Duration::from_secs(60);
const FIRST_UPDATE_CHECK_MS: u32 = 2 * 60 * 1000;
const UPDATE_CHECK_EVERY_MS: u32 = 24 * 60 * 60 * 1000;
const AUTO_INSTALL_RETRY_MS: u32 = 60 * 1000;
const IDLE_BEFORE_INSTALL_MS: u32 = 2 * 60 * 1000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long the Store copy waits for a GitHub copy it asked to quit.
const TAKE_OVER_WAIT_MS: u32 = 25_000;
const HOTKEY_LINE_UP: i32 = 1;
const HOTKEY_PAUSE: i32 = 2;
const HOTKEY_NEXT_ZONE: i32 = 3;
const HOTKEY_PREV_ZONE: i32 = 4;
const HOTKEY_CAPTURE: i32 = 5;
const HOTKEY_PIN_TOP: i32 = 6;
const HOTKEY_PIN_STICKY: i32 = 7;
const HOTKEY_RELEASE: i32 = 8;
const HOTKEY_SNAP_BACK: i32 = 9;
/// The twelve directional shortcuts, in `Hotkeys::directional` order, from here up.
const HOTKEY_WINDOW: i32 = 10;
const WINDOW_KEYS: i32 = 12;
/// After the directional ones.
const HOTKEY_QUICK_SAVE: i32 = 22;
/// Grow, shrink and Priority on the focused window's group of zones.
const HOTKEY_GROW: i32 = 30;
const HOTKEY_SHRINK: i32 = 31;
const HOTKEY_PRIORITY: i32 = 32;
const HOTKEY_SWITCH_BACK: i32 = 23;
/// Close this workspace and Minimize this workspace, on the workspace in use.
const HOTKEY_CLOSE_WORKSPACE: i32 = 24;
const HOTKEY_MINIMIZE_WORKSPACE: i32 = 25;
const HOTKEY_TILE_SCREEN: i32 = 50;
const HOTKEY_QUICK_LAYOUT: i32 = 55;
const HOTKEY_FOCUS_ONLY: i32 = 40;
const HOTKEY_SPOTLIGHT: i32 = 41;
/// The size menu: share or take out the focused snapped window.
const HOTKEY_DIVIDER_MENU: i32 = 60;
/// Raise and lower the brightness of every screen, and turn the displays off.
const HOTKEY_BRIGHTNESS_UP: i32 = 26;
const HOTKEY_BRIGHTNESS_DOWN: i32 = 27;
const HOTKEY_DISPLAYS_OFF: i32 = 28;
/// Turn Night light on or off.
const HOTKEY_NIGHT_LIGHT: i32 = 29;
/// Put the screens back: the change that waits to be kept, or what Windows has saved.
const HOTKEY_RESET_SCREENS: i32 = 98;
/// Jump to a screen: the preview of every screen, to put the pointer on one.
const HOTKEY_JUMP: i32 = 99;
/// Find the pointer: show the locator where it is.
const HOTKEY_LOCATE: i32 = 42;
/// Turn wrapping the pointer at the edges of the desk on or off.
const HOTKEY_POINTER_WRAP: i32 = 33;
/// Next and previous window of the focused window's app.
const HOTKEY_CYCLE_NEXT: i32 = 78;
const HOTKEY_CYCLE_PREV: i32 = 79;
/// Show Seam's shortcuts: the sheet of the ones that are set.
const HOTKEY_SHOW_SHORTCUTS: i32 = 37;
/// Pause or resume everything Seam does.
const HOTKEY_PAUSE_SEAM: i32 = 65;
/// Stretch the focused window's group to fill its screen.
const HOTKEY_FIT_GROUP: i32 = 66;
/// The next or previous window of the focused window's stack goes on top.
const HOTKEY_STACK_NEXT: i32 = 70;
const HOTKEY_STACK_PREV: i32 = 71;
/// Smart tiling: float or tile the focused window, and Free all windows on the screen under the pointer.
const HOTKEY_FLOAT_TILE: i32 = 72;
const HOTKEY_FREE_TILING: i32 = 73;
/// Smart tiling: the next layout on the screen under the pointer, and fill the screen with the focused window.
const HOTKEY_NEXT_LAYOUT: i32 = 43;
const HOTKEY_FILL_SCREEN: i32 = 44;
/// The overview of every window.
const HOTKEY_OVERVIEW: i32 = 74;
/// Rotate windows and Reset sizes on the screen under the pointer. Rotate windows
/// has the same key with Shift added for the other way, from the next id.
const HOTKEY_ROTATE: i32 = 75;
const HOTKEY_RESET_SIZES: i32 = 76;
const HOTKEY_ROTATE_BACK: i32 = 77;
/// Rotate windows across screens, and the same key with Shift added for the other way.
const HOTKEY_ROTATE_SCREENS: i32 = 34;
const HOTKEY_ROTATE_SCREENS_BACK: i32 = 35;
/// "Add window to workspace" 1 to 9, from here up.
const HOTKEY_ADD_TO: i32 = 80;
const ADD_TO_KEYS: i32 = 9;
/// Scrolling: Scroll left and right, Move column left and right, and Column width.
const HOTKEY_SCROLL_LEFT: i32 = 89;
const HOTKEY_SCROLL_RIGHT: i32 = 90;
const HOTKEY_COLUMN_LEFT: i32 = 91;
const HOTKEY_COLUMN_RIGHT: i32 = 92;
const HOTKEY_COLUMN_WIDTH: i32 = 93;
/// Switch to the next or previous workspace, from the one in use.
const HOTKEY_WORKSPACE_NEXT: i32 = 94;
const HOTKEY_WORKSPACE_PREV: i32 = 95;
/// Move the focused window's row to the next or previous workspace.
const HOTKEY_ADD_TO_NEXT: i32 = 96;
const HOTKEY_ADD_TO_PREV: i32 = 97;
/// One hotkey id per workspace on the desk, from here up.
const HOTKEY_WORKSPACE: i32 = 100;
/// One hotkey id per screen with an input pair, from here up to `INPUT_KEYS` of them. Far above the
/// workspaces', which stop below it, so the two ranges never meet.
const HOTKEY_INPUT: i32 = 10_000;
const INPUT_KEYS: usize = 64;
/// One hotkey id per display preset on the desk, from here up to `PRESET_KEYS` of them, above the
/// screens' input keys.
const HOTKEY_PRESET: i32 = 11_000;
const PRESET_KEYS: usize = seam::workspace::preset::MAX_PRESETS;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

const ID_LINEUP: usize = 1;
const ID_ENABLED: usize = 2;
const ID_RELEASE: usize = 3;
/// The overview of every window.
const ID_OVERVIEW: usize = 4;
const ID_OPEN: usize = 6;
/// Minimize or close the windows of the workspace in use.
const ID_MINIMIZE_WS: usize = 7;
const ID_CLOSE_WS: usize = 8;
/// Snap back to the workspace in use.
const ID_PUT_BACK: usize = 5;
const ID_QUIT: usize = 9;
const ID_SWITCH_BACK: usize = 10;
/// Pause or resume everything Seam does.
const ID_PAUSE_SEAM: usize = 12;
/// Tile with one screen, or with several when the submenu couldn't be made.
const ID_TILE: usize = 11;
/// Menu ids of Free all windows, one per tiled screen from here, up to screen 7.
const ID_FREE_TILING: usize = 13;
const FREE_TILING_MAX: usize = 7;
/// Menu ids of the screens in the Tile windows submenu, from here up to the workspaces.
const ID_TILE_SCREEN: usize = 20;
/// Menu ids of the workspaces in the submenu, from here up to the screens' inputs.
const ID_WORKSPACE: usize = 100;
/// Menu ids of the screens in the Switch input submenu, from here up, `INPUT_KEYS` at most.
const ID_INPUT: usize = 10_000;
/// Turn Night light on or off, above the Switch input items.
const ID_NIGHT_LIGHT: usize = 20_000;
/// Put the screens back, below Night light.
const ID_RESET_SCREENS: usize = 20_001;
/// Menu ids of the presets in the Display presets submenu, from here up, `PRESET_KEYS` at most.
const ID_PRESET: usize = 21_000;
/// End safe mode, in the status lines' place at the top while it lasts.
const ID_LEAVE_SAFE: usize = 20_002;
/// Jump to a screen, below Reset screens.
const ID_JUMP: usize = 20_003;
/// Wrap the pointer at the edges, checked while it is on, below the remap.
const ID_POINTER_WRAP: usize = 20_004;
/// Show shortcuts, below Jump to a screen.
const ID_SHOW_SHORTCUTS: usize = 20_011;

/// What clicking a balloon does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BalloonAction {
    None,
    LineUp,
    OpenPanel(&'static str),
    /// Start the app of the pinned window that closed (D119).
    Reopen,
    /// Open the workspace offered at sign-in.
    OpenWorkspace,
    /// Stop the switch that is starting apps (D716).
    CancelSwitch,
    /// Open the Seam window on the workspace last switched, to see what went wrong.
    OpenSwitched,
    /// Restore the last session offered at sign-in (D120).
    RestoreSession,
    /// Put back the workspace in use after the screens changed (D748).
    RestoreAfterScreens,
    /// Use the setup of the desk this one was with other screens.
    KeepSetup,
    /// Put the desk that took that setup over back to how it was.
    UndoKeepSetup,
    /// Put back what the last quick save changed.
    UndoQuickSave,
    /// Put back the windows and layout of the last tile.
    UndoTile,
    /// Tile again the windows the last Free all let go.
    UndoFree,
    /// Restore the windows the last Minimize this workspace took.
    UndoMinimize,
    /// End safe mode, after the start that began in it.
    LeaveSafeMode,
}

/// How long after a failed write the saver tries again.
const SAVE_RETRY: Duration = Duration::from_secs(30);

/// Writes config.json on its own thread, so the main thread never does file I/O. With the settings
/// in a synced folder it writes the shared part there too. Each save carries the generation of
/// the folder's file it was made from (see `folder::generation`).
struct Saver {
    queue: Sender<(Config, u64)>,
    thread: JoinHandle<()>,
}

impl Saver {
    fn start(hwnd: isize) -> Option<Saver> {
        let (queue, saves) = channel::<(Config, u64)>();
        let spawned = std::thread::Builder::new().name("seam-save".into()).spawn(move || {
            save_loop::run(&saves, SAVE_RETRY, |latest, generation| {
                // The daily backup, the save and the settings folder, unless saves are held for a file
                // Seam couldn't keep a copy of. The Seam window is told once they go on again.
                // A backup that failed, or that works again, is told the same way, and so is a write
                // that starts failing or works again.
                let held = Config::saves_held();
                let problem = Config::save_problem();
                let backups = seam::config::backup::health();
                let turn = latest.save_turn(|saved| sync::saved(hwnd, saved, generation));
                let went_on = turn != Turn::Held && held;
                if went_on || Config::save_problem() != problem || seam::config::backup::health() != backups {
                    backups_changed(hwnd);
                }
                turn
            });
        });
        Some(Saver { queue, thread: spawned.ok()? })
    }

    /// Let queued saves finish.
    fn finish(self) {
        drop(self.queue);
        let _ = self.thread.join();
    }
}

/// A `workspace.capture` running on a worker.
struct Capturing {
    /// The API client waiting for the id. A hotkey has none.
    reply: Option<Sender<Reply>>,
    name: Option<String>,
    /// The workspace to update, if this is "Update from screen".
    into: Option<String>,
    /// Only this row of `into` takes its window's place ("Where it is now").
    row: Option<usize>,
    /// The window "Add an app" picked: the row only takes its folder or page.
    pick: Option<api::Pick>,
    /// The desk it was started on.
    sig: String,
    /// A quick save (§7): it says so, can be undone, and a new workspace becomes the one in use.
    quick: bool,
    /// "Add window to workspace": the one window, going into `into`.
    add: Option<isize>,
    /// "Move window to next workspace": the workspace whose row for that window goes once it is added.
    move_from: Option<String>,
    /// An app rule sent the window to `into`: it joins as a row, quietly, with no Undo.
    join: bool,
    /// The capture review: keep the result under a token instead of saving it.
    preview: bool,
    /// What the save does with each row of `into` whose app isn't open, by row. A row
    /// missing here takes the default.
    closed: BTreeMap<usize, ClosedApps>,
    /// The Seam window asked, so it offers the Undo and the tray raises no balloon.
    from_panel: bool,
}

/// A capture the review is showing, kept until it is saved or this long has passed.
struct Preview {
    token: String,
    /// The desk and workspace it was captured for.
    sig: String,
    into: Option<String>,
    /// Which rows `into` had, in order, so a save after another client changed them is refused.
    rows: Vec<workspaces::RowKey>,
    captured: switcher::Captured,
    expires: Instant,
}

/// How long a preview can still be saved.
const PREVIEW_FOR: Duration = Duration::from_secs(120);

/// How long a quick save can be undone.
const QUICK_UNDO_FOR: Duration = Duration::from_secs(8);

/// What Undo puts back after a quick save.
struct QuickUndo {
    sig: String,
    id: String,
    /// The workspace as it was, or `None` when the quick save created it.
    before: Option<Value>,
    /// The workspace as the save wrote it. Undo only goes ahead while it is still that.
    after: Value,
    /// For each row now, the row of `before` it was, when an Update from screen removed
    /// rows: the place rows' windows and the live stamps follow it back.
    from: Option<Vec<Option<usize>>>,
    /// What was in use before a created workspace took over: the desk-wide one, the one before
    /// it and each screen's own.
    in_use: workspaces::InUse,
    until: Instant,
    /// A move also took a row out of another workspace.
    source: Option<MovedFrom>,
}

/// The workspace a move took a row out of, for Undo.
struct MovedFrom {
    id: String,
    /// As it was, and as the move wrote it.
    before: Value,
    after: Value,
    /// For each row it has now, the row of `before` it was.
    from: Vec<Option<usize>>,
}

/// What Undo puts back after Tile windows.
struct TileUndo {
    sig: String,
    /// The screen's id.
    screen: String,
    /// The layout the tile or a pick gave the screen, which Undo changes back if it is still there.
    changed: Option<wincontrol::tile::Change>,
    /// Each moved window, put back unless it has moved since.
    back: Vec<wincontrol::tile::Back>,
    /// Windows a split renumbered, given their old zone numbers back.
    keep: Vec<snap::Zoned>,
    /// A tiled screen's splits before Reset sizes and after it, the first given back to its tree
    /// while it still has the second.
    tree: Option<(zones::Node, zones::Node)>,
    /// The ad-hoc group Fit group to screen stretched, and its area before.
    group: Option<(u64, zones::Rect)>,
    until: Instant,
}

/// An `arrangement.align` running on a worker.
struct Aligning {
    reply: Sender<Reply>,
    result: Option<Result<bool, String>>,
}

struct App {
    hwnd: HWND,
    /// The tray icons built so far, and the one showing.
    tray: TrayIcons,
    cfg: Config,
    mons: Vec<Mon>,
    /// Screens connected but turned off in Windows, as `monitors::inactive` found them.
    inactive: Vec<state::InactiveScreen>,
    sig: String,
    links: Vec<Link>,
    taskbar_created: u32,
    balloon_action: BalloonAction,
    /// The switch that is starting apps, for the notice and the Esc hook.
    starting: Option<switcher::Starting>,
    /// The balloon that says so is up.
    starting_balloon: bool,
    /// The apps clients were last told that switch waits for, `None` before the first time.
    starting_told: Option<Vec<String>>,
    /// What each workspace's last switch did, until its next one or a restart.
    last_switch: std::collections::HashMap<String, workspaces::LastSwitch>,
    /// The workspace the last switch was to, for a click on its summary.
    switched_id: Option<String>,
    /// Warn once per run if Windows may stop the pointer before Seam sees it.
    ease_warned: bool,
    /// Windows' "Ease cursor movement between displays" as last read, `None` where it doesn't exist.
    cursor_easing: Option<bool>,
    /// What the last arrangement attempt did, for the panel.
    last_align: Option<AlignResult>,
    saver: Option<Saver>,
    /// Lets the panel prove it's the one the tray started.
    token: String,
    hotkey_errors: Vec<HotkeyError>,
    /// The shortcuts registered now (id, action, combo), to skip work when they haven't changed.
    bound: Vec<(i32, String, Option<String>)>,
    /// The desk-wide workspace in use, if it's still on this desk.
    workspace: Option<String>,
    /// The workspace last switched to, of either kind, which the tray and the API mean when they
    /// name no screen while it is still in use (D785). `None`: the desk-wide one.
    last_in_use: Option<String>,
    /// The workspace the last Next or Previous asked for, until its switch ends, so quick
    /// presses go on from there and not from the one still in use.
    step_to: Option<String>,
    /// Windows an app rule sent to a workspace, waiting for their turn to join it, with its id.
    joining: VecDeque<(isize, String)>,
    /// Workspaces in use with a window moved or minimized, so Snap back has work to do, by id.
    drifted: BTreeMap<String, bool>,
    /// For each workspace in use, its windows that moved and its rows whose app isn't open, as the worker last counted.
    drift_counts: BTreeMap<String, (usize, usize)>,
    /// Workspaces "Put windows back" or a restore still has to put back, one switch at a time,
    /// each with whether it leaves other windows alone.
    put_back_queue: Vec<(String, bool)>,
    /// Keys of workspaces whose stamped windows moved, waiting for the drift timer.
    moved: Vec<u32>,
    /// A switch finished, so the drift timer looks again whatever moved.
    recheck: bool,
    capturing: Option<Capturing>,
    /// Close this workspace or Minimize this workspace, running on a worker.
    closing: Option<Closing>,
    /// The last Minimize this workspace, while it can still be undone.
    minimized: Option<Minimized>,
    /// The last quick save, while it can still be undone.
    quick_undo: Option<QuickUndo>,
    /// The capture the review is showing.
    preview: Option<Preview>,
    /// The last tile, while it can still be undone.
    tile_undo: Option<TileUndo>,
    /// Smart tiling settings waiting to know which virtual desktop is in front.
    tiling_wait: Vec<tiling::TilingWait>,
    /// Free all's Undo, for 8 s.
    free_undo: Option<tiling::FreeNote>,
    clients: Vec<String>,
    last_state_event: Option<Instant>,
    /// The Store copy: Windows updates it, so the updater stays off.
    packaged: bool,
    /// What the updater left in its state file.
    update: Option<UpdateState>,
    /// The version an automatic install was started for, so it runs once.
    install_started: Option<String>,
    /// The updater's last attempt ended in an error, so nothing installs by itself.
    update_failed: bool,
    /// Another window manager the seam-wm thread found running.
    other_wm: Option<&'static str>,
    /// The user asked to quit, so pins and borders go with the tray. An update
    /// or the Store copy taking over keeps them for the next tray to adopt.
    release_on_exit: bool,
    /// The pinned window that closed last, for the notice's click.
    reopen: Option<Pinned>,
    /// The last session as it was when it was offered, for the notice's click.
    session_offer: Option<Workspace>,
    session_offer_tries: u8,
    /// The workspace offered at sign-in, for the notice's click.
    sign_in_offer: Option<(String, String)>,
    /// The desk and workspaces "Restore <name>?" was offered for, for the notice's click.
    restore_offer: Option<(String, Vec<String>)>,
    /// The screens changed and the restore offer waits for them to settle, or for the re-fit.
    restore_armed: bool,
    /// When the sign-in "Open <name>?" notice was shown, to tell how long it can hold the restore offer back.
    sign_in_offered_at: Option<Instant>,
    /// When the screens last changed, so a re-fit that ends sooner than its debounce isn't this change's.
    screens_changed_at: Option<Instant>,
    /// A re-fit run has ended since the screens last changed.
    refit_done: bool,
    /// When the live check for the restore offer was asked for.
    restore_check: Option<Instant>,
    /// When a desk arrived, so its windows are put back without asking once its screens settle.
    return_put_back: Option<Instant>,
    /// The latest refresh showed the new-desk notice, which has the one slot.
    new_desk_shown: bool,
    /// The balloon about the settings folder not being available was shown in this run.
    sync_warned: bool,
    /// The sign-in action of this start, while it waits.
    sign_in_run: Option<SignInRun>,
    /// A last-session capture is running, for the desk it started on.
    session_capture: Option<String>,
    /// Windows asked whether the session may end, and the capture for it has started.
    session_ending: bool,
    /// Windows' Restart apps was on when Seam last looked (D128).
    restart_apps: bool,
    /// Spotlight was on when Seam began to stand by, so it comes back after.
    spotlight_resume: bool,
    /// The pictures each screen shows, and the worker that shows them (brief K).
    wallpaper: Wallpapers,
    /// A workspace's display settings going on the screens, and the switch waiting for them.
    display_job: Option<workspaces::DisplayJob>,
    /// A refresh has found screens since Seam started, so the next new desk is one plugged in.
    screens_seen: bool,
    /// What this run knows of a desk that uses another desk's workspaces.
    following: workspace::Following,
    /// The setups desks took over from the desk they were with other screens, and what was offered.
    keeps: keep_setup::Keeps,
    /// The `workspace.switch` being run now, for a switch that answers once its display settings
    /// are on the screens to take.
    switch_reply: Option<Sender<Reply>>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Hands a finished `arrangement.align` from its worker to the main thread.
static ALIGNING: std::sync::Mutex<Option<Aligning>> = std::sync::Mutex::new(None);

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn wide<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0u16; N];
    for (i, c) in s.encode_utf16().take(N - 1).enumerate() {
        out[i] = c;
    }
    out
}

/// Whether the pointer remap runs: it is on, and Seam isn't paused (D390).
fn remapping(app: &App) -> bool {
    app.cfg.enabled && !standby::paused()
}

/// (Re)install the hook if it should be running. Unhooking first guarantees a
/// hook Windows dropped behind our back comes back. Edge resistance needs it at
/// every border, lined up or not, and wrap at every outer edge. Paused, the
/// pointer is left to Windows entirely.
fn arm_hook(app: &App) {
    hook::enable(false);
    hook::enable(hook_wanted(remapping(app), aligning(), app.mons.len(), !app.links.is_empty(), &app.cfg.pointer));
}

/// Whether an `arrangement.align` is still moving the screens on its worker. One that is done and only
/// waits to be answered no longer counts.
fn aligning() -> bool {
    ALIGNING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|job| job.result.is_none())
}

/// Whether the hook should be in. Never during an alignment, whatever asks for it meanwhile: the mode
/// set can stall input, and `align_finished` brings the hook back.
fn hook_wanted(
    remapping: bool,
    aligning: bool,
    screens: usize,
    borders: bool,
    pointer: &seam::config::PointerSettings,
) -> bool {
    let edges = screens > 1 && (pointer.edge_resistance_px > 0 || pointer.wrap.on);
    remapping && !aligning && (borders || edges)
}

/// Where the pointer wraps at the outer edges of the desk, as it stands on the desk, kept
/// clear of the corner that opens the overview.
fn wrap_table(app: &App) -> Wrap {
    let corner = &app.cfg.windows.corner_overview;
    let spots = if corner.on { mousewatch::corner_spots(&app.mons, &corner.corner) } else { Vec::new() };
    wrap_of(&app.cfg.pointer.wrap, &app.mons, &app.links, &spots)
}

/// `wrap_table` once the overview's corner spots are known, none while that corner is off.
fn wrap_of(wrap: &seam::config::PointerWrap, mons: &[Mon], links: &[Link], spots: &[mousewatch::Spot]) -> Wrap {
    let rects: Vec<crate::geom::Rect> = mons.iter().map(|m| m.rect).collect();
    let (placed, reached) = desk::walk(mons, links, 0.0);
    Wrap {
        spans: wrap_spans(&rects, links, &placed, &reached, Ways::from_name(&wrap.ways)),
        keep_out: spots
            .iter()
            .map(|s| crate::geom::Rect { left: s.left, top: s.top, right: s.right, bottom: s.bottom })
            .collect(),
        key: WrapKey::from_name(&wrap.hold),
    }
}

/// How backups have gone changed, so the state is published again. Callable from any thread.
pub fn backups_changed(hwnd: isize) {
    sync::post(hwnd);
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn persist(app: &mut App) {
    // What changed on a desk that follows another goes there too, in the same save.
    app.following.push(&mut app.cfg, &app.sig, workspace::new_id);
    // With the settings in a folder, what launches here is what this PC accepts of the folder's rows.
    if seam::config::folder::state() != seam::config::folder::FolderState::Local {
        seam::config::folder::accept(&app.cfg);
    }
    if let Some(saver) = &app.saver {
        let _ = saver.queue.send((app.cfg.clone(), seam::config::folder::generation()));
    }
}

/// Resolve the saved layout against the monitors we know about, (re)arm the
/// hook. Cheap enough for the main thread to do for a setting change.
fn relink(app: &mut App) {
    app.links = resolve(&app.mons, app.cfg.desks.get(&app.sig).map(|d| d.borders.as_slice()));
    let pointer = &app.cfg.pointer;
    let remapping = remapping(app);
    hook::set_live(Live {
        rects: app.mons.iter().map(|m| m.rect).collect(),
        // Paused, the hook remaps nothing and holds nothing.
        links: if remapping { app.links.clone() } else { Vec::new() },
        edge_resistance: if remapping { pointer.edge_resistance_px.min(MAX_EDGE_RESISTANCE_PX) as i32 } else { 0 },
        glue_push: pointer.glue_push_px.min(MAX_GLUE_PUSH_PX) as i32,
        wrap: if remapping && pointer.wrap.on { wrap_table(app) } else { Wrap::OFF },
    });
    snap::update(app.hwnd, &app.cfg, &app.sig, &app.mons, aside(app).as_deref());
    let windows = &app.cfg.windows;
    let owner = app.hwnd.0 as isize;
    // The focus border waits with the rest while Seam stands by.
    let border = windows.focus_border && standby::reason().is_none();
    wm::configure(owner, border, &windows.focus_color, &windows.pin_color, windows.notify_pinned_close);
    // The hook is in only while it's wanted, and not while Seam stands by or steps aside.
    let alt_drag = windows.alt_drag.on && standby::reason().is_none() && aside(app).is_none();
    altdrag::configure(owner, alt_drag, &windows.alt_drag.key, &app.cfg.zones.exclude);
    pointer_watch(app);
    sync_live(app);
    arm_hook(app);
    update_tip(app);
}

/// The pointer's hook is in only while it's wanted, and not while Seam stands by: for the
/// corner that opens the overview, for Win+wheel while any screen scrolls, and for the
/// locator's shake and the click ripple. Its corners
/// and screens come from the screens, so a display change gets new ones here.
fn pointer_watch(app: &App) {
    let corner = &app.cfg.windows.corner_overview;
    let spots = if corner.on && standby::reason().is_none() {
        mousewatch::corner_spots(&app.mons, &corner.corner)
    } else {
        Vec::new()
    };
    // The locator's shake and the ripple wait with the rest while Seam stands by.
    let locate = &app.cfg.locate;
    let watch = if standby::reason().is_none() {
        mousewatch::Watch { shake: locate.watching_shake(), ripple: locate.ripple }
    } else {
        mousewatch::Watch::default()
    };
    locate_win::configure(app.hwnd.0 as isize, locate);
    mousewatch::configure(app.hwnd.0 as isize, &spots, &tiling::wheel_screens(app), watch);
    if wheel_wanted(app) {
        mousewatch::look_for_icon(app.hwnd, true);
    } else {
        mousewatch::forget_icon();
    }
}

/// The wheel over the tray icon changes brightness now. Not while paused, like the keys. Safe mode doesn't turn
/// it off either: the keys are by hand too, and safe mode stops only what Seam does by itself. It stays while
/// Seam steps aside for a game, and the hook swallows a wheel only when the taskbar is under the pointer.
fn wheel_wanted(app: &App) -> bool {
    app.cfg.tray_wheel_brightness && !standby::paused()
}

/// The pointer moved over the tray icon: if the shell moved the icon since it was looked for (icons come and
/// go beside it), look again, off this thread and at most every 250 ms. Only when the pointer is on the
/// taskbar and isn't where the hook thinks the icon is.
fn icon_hovered(app: &mut App) {
    if !wheel_wanted(app) {
        return;
    }
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() && !mousewatch::over_icon(pt) && mousewatch::over_taskbar(pt) {
        mousewatch::look_for_icon(app.hwnd, false);
    }
}

/// Start the panel, which raises the open one if there is one.
fn open_panel(app: &mut App, page: Option<&str>) -> bool {
    open_panel_with(app, page, None, None)
}

/// The Seam window on Workspaces, with the dialog of Close this workspace open for this workspace.
fn open_panel_closing(app: &mut App, id: &str) -> bool {
    open_panel_with(app, Some("workspaces"), Some(id), None)
}

/// `open_panel`, and with `close` the id of a workspace whose close dialog it opens, or with
/// `select` the id of the workspace it shows.
fn open_panel_with(app: &mut App, page: Option<&str>, close: Option<&str>, select: Option<&str>) -> bool {
    let panel = std::env::current_exe().map(|exe| exe.with_file_name("seam-settings.exe"));
    // Lets an already open panel come to the front.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    // An open panel switches page itself. One that's starting reads `--page`.
    if let Some(page) = page {
        api_server::broadcast_to_panels("panel.show", &json!({ "page": page, "close": close, "select": select }));
    }
    let started = panel.and_then(|p| {
        let mut command = std::process::Command::new(p);
        command.args(["--token", &app.token]);
        if let Some(page) = page {
            command.args(["--page", page]);
        }
        if let Some(id) = close {
            command.args(["--close", id]);
        }
        if let Some(id) = select {
            command.args(["--select", id]);
        }
        command.spawn()
    });
    if started.is_err() {
        notify(app, "Can't open Seam", "seam-settings.exe needs to be next to seam.exe.", BalloonAction::None);
    }
    started.is_ok()
}

/// Start the quick panel, a window of the settings process that places itself against the taskbar at
/// the icon's anchor point `at`. A panel that is open closes itself, and so does one that has just
/// closed on losing focus to this click.
fn open_quick_panel(app: &mut App, at: (i32, i32)) -> bool {
    let panel = std::env::current_exe().map(|exe| exe.with_file_name("seam-settings.exe"));
    quickpanel::allow_foreground();
    // Which side of the screen the taskbar is on, as Windows says it, for a taskbar that hides.
    let edge = quickpanel::taskbar_side(at);
    let started = panel.and_then(|p| {
        let mut command = std::process::Command::new(p);
        command.args(["--quick", "--token", &app.token, "--at", &format!("{},{}", at.0, at.1)]);
        if let Some(edge) = edge {
            command.args(["--edge", edge.name()]);
        }
        command.spawn()
    });
    if started.is_err() {
        notify(app, "Can't open Seam", "seam-settings.exe needs to be next to seam.exe.", BalloonAction::None);
    }
    started.is_ok()
}

fn tray_click(app: &mut App, anchor: WPARAM) {
    match app.cfg.tray_click {
        TrayClick::Open => {
            open_panel(app, None);
        }
        TrayClick::LineUp => start_lineup(app),
        TrayClick::QuickPanel => {
            open_quick_panel(app, quickpanel::anchor_of(anchor.0));
        }
    }
}
