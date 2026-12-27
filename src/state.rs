//! What the tray is doing right now, shared with API clients. It's runtime
//! state, not settings, and is never written to disk.

use crate::geom::Side;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Remap {
    On,
    Paused,
    #[default]
    OffNoBorders,
}

impl Remap {
    pub fn of(enabled: bool, lined_up: usize) -> Remap {
        match (lined_up, enabled) {
            (0, _) => Remap::OffNoBorders,
            (_, true) => Remap::On,
            (_, false) => Remap::Paused,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Zones {
    On,
    #[default]
    Off,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DeskRef {
    pub sig: String,
    pub name: String,
}

/// A screen's place in Windows' arrangement, in pixels.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Screen {
    /// Line Up number, from 1.
    pub number: u32,
    pub id: String,
    pub name: String,
    pub primary: bool,
    #[serde(default)]
    pub rect: ScreenRect,
    /// The id of the layout the screen has on this desk, as `zones.layouts` names it:
    /// a library id, a template's name or "none". None for a custom tree not in the
    /// library. It is here so a change of layout is a change of the state.
    #[serde(default)]
    pub layout: Option<String>,
    /// The workspace in use on this screen: its own, else the desk-wide one (D782).
    #[serde(default)]
    pub workspace: Option<WorkspaceRef>,
}

/// A screen that is connected but turned off in Windows. Seam can't use it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InactiveScreen {
    pub id: String,
    /// Empty when Windows has no name for it.
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BorderState {
    LinedUp,
    NotLinedUp,
}

/// `a` and `b` are Line Up numbers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Border {
    pub a: u32,
    pub b: u32,
    pub side: Side,
    pub state: BorderState,
    /// The screens are glued across a gap in Windows' arrangement.
    #[serde(default)]
    pub glued: bool,
    /// The screens touch in Windows but not on the desk.
    #[serde(default)]
    pub not_on_desk: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceRef {
    pub id: String,
    pub name: String,
    /// A window of it was moved or minimized since, so Snap back has work to do.
    #[serde(default)]
    pub drifted: bool,
    /// Windows of it that aren't where it puts them, moved or minimized. `None` until the worker has looked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<usize>,
    /// Rows of it whose app isn't open: not running, or running with no window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_open: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyError {
    pub action: String,
    pub combo: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlignResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateState {
    pub available: String,
    pub ready: bool,
}

/// Window managers Seam steps aside for (D110): the exe, the name State uses, and the name to show.
/// LeopardWM's daemon binary is `leopardwm` (crates/daemon in jcardama/LeopardWM).
pub const OTHER_WMS: [(&str, &str, &str); 3] = [
    ("komorebi.exe", "komorebi", "komorebi"),
    ("glazewm.exe", "glazewm", "GlazeWM"),
    ("leopardwm.exe", "leopardwm", "LeopardWM"),
];

/// The name to show for a window manager State names.
pub fn other_wm_title(name: &str) -> &str {
    OTHER_WMS.iter().find(|(_, id, _)| *id == name).map_or(name, |(_, _, title)| title)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WmState {
    /// The window manager found running, if any, by its name in `OTHER_WMS`.
    pub other_wm: Option<String>,
    /// "Another window manager handles my windows" is on.
    pub manual_other_wm: bool,
    pub focus_border: bool,
    /// The colour settings as stored: "none", a swatch name or `#RRGGBB`.
    pub focus_color: String,
    pub pin_color: String,
}

/// The last session saved for the desk that is connected (D120).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionRef {
    /// Unix seconds.
    pub saved_at: u64,
    pub windows: usize,
}

/// Windows that share one zone, one of them on top.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StackRef {
    /// Line Up number of its screen, from 1.
    pub screen: u32,
    /// Its zone, from 1, and the last one when it spans several.
    pub zone: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_to: Option<u32>,
    /// Window handles, in the order Next steps through them.
    pub windows: Vec<isize>,
    /// The window on top.
    pub top: isize,
}

/// Smart tiling on one screen, for the virtual desktop in front.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TilingRef {
    /// Line Up number of its screen, from 1.
    pub screen: u32,
    pub on: bool,
    pub family: crate::tiling::Family,
    /// Windows it tiles now, stacked ones included.
    pub windows: usize,
}

/// Where the settings live: on this PC, in a synced folder, or in one that isn't there now.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ConfigSync {
    pub state: crate::config::folder::FolderState,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct State {
    pub seam_version: String,
    pub packaged: bool,
    pub remap: Remap,
    pub zones: Zones,
    /// Spotlight is dimming everything but the focused window.
    pub spotlight: bool,
    /// Seam is paused: runtime only, a restart resumes.
    pub paused: bool,
    /// A game or other full-screen app is in front, so Seam waits (not set while paused).
    pub stepped_aside: bool,
    pub wm: WmState,
    pub desk: DeskRef,
    pub screens: Vec<Screen>,
    /// Screens Windows has turned off, which the desk and its workspaces ignore.
    pub screens_inactive: Vec<InactiveScreen>,
    pub borders: Vec<Border>,
    pub workspace: Option<WorkspaceRef>,
    pub session: Option<SessionRef>,
    /// Windows' "Restart apps" sign-in option was on when Seam last looked (D128).
    pub restart_apps: bool,
    /// Windows' "Ease cursor movement between displays" as the tray last read it.
    /// `None` on a Windows without the setting.
    pub windows_cursor_easing: Option<bool>,
    /// Windows' "Hide pointer while typing", read when the state was built. `None` if Windows wouldn't say.
    pub windows_hide_pointer_typing: Option<bool>,
    pub hotkey_errors: Vec<HotkeyError>,
    pub last_align: Option<AlignResult>,
    pub update: Option<UpdateState>,
    pub clients: Vec<String>,
    /// Every stack of windows in zones on this desk.
    pub stacks: Vec<StackRef>,
    /// Smart tiling on each screen, for the virtual desktop in front.
    pub tiling: Vec<TilingRef>,
    /// Whether the settings are kept in a synced folder.
    pub config_sync: ConfigSync,
    /// Changes aren't being saved: `config.json` didn't load whole and no copy of it could be kept yet.
    /// Left out while false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub saves_held: bool,
    /// Why changes aren't being saved, besides no copy of the file being kept. Left out while there is no reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_problem: Option<SaveProblem>,
    /// The app's name, such as "Cyberpunk 2077", while Seam is stepped aside for it. Left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stepped_aside_for: Option<String>,
    /// The last backup tried failed, since the tray started. Left out while none has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_failed: Option<crate::config::backup::Failure>,
    /// When the last backup was written since the tray started, as `Backup::made_at`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_backup: Option<String>,
    /// Seam started in safe mode and it isn't over: it changes no screen by itself. Left out while false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub safe_mode: bool,
    /// Light and dark mode by schedule: what Windows has and the next switch. Left out while the schedule is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::display::theme::ThemeState>,
    /// The known desk this one is with a screen replaced, removed or added, while this one has no
    /// setup of its own to lose. Left out otherwise, and after "Start fresh".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kin: Option<crate::workspace::kin::Kin>,
}

/// Why changes aren't being saved, besides no copy of the file being kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveProblem {
    /// `config.json` couldn't be read when Seam started.
    Unread,
    /// The last write of `config.json` failed.
    Failed,
}

/// What API reads are served from. The tray replaces it whole, so a reader
/// never sees a half-applied change and never holds up the tray.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub state: State,
    /// `config.json` as JSON.
    pub config: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::backup::{Failure, Reason};
    use serde_json::json;

    #[test]
    fn what_overview_shows_survives_the_round_trip() {
        let state = State {
            workspace: Some(WorkspaceRef {
                id: "ws_1".into(),
                name: "Writing".into(),
                drifted: true,
                moved: Some(3),
                not_open: Some(2),
            }),
            stepped_aside: true,
            stepped_aside_for: Some("Cyberpunk 2077".into()),
            backup_failed: Some(Failure {
                reason: Reason::Daily,
                error: "Access is denied".into(),
                at: "2026-12-08T11:47:03+01:00".into(),
            }),
            last_backup: Some("2026-12-07T09:12:00+01:00".into()),
            safe_mode: true,
            save_problem: Some(SaveProblem::Failed),
            ..State::default()
        };
        let back: State = serde_json::from_value(serde_json::to_value(&state).unwrap()).unwrap();
        assert_eq!(back, state);
    }

    #[test]
    fn a_state_from_a_tray_without_the_new_fields_still_reads() {
        let old = json!({
            "stepped_aside": true,
            "workspace": { "id": "ws_1", "name": "Writing", "drifted": true },
            "screens": [{ "number": 1, "id": "a", "name": "A", "primary": true,
                          "workspace": { "id": "ws_1", "name": "Writing" } }],
        });
        let state: State = serde_json::from_value(old).unwrap();
        let ws = state.workspace.unwrap();
        assert_eq!((ws.drifted, ws.moved, ws.not_open), (true, None, None));
        assert_eq!(state.screens[0].workspace.as_ref().map(|w| w.moved), Some(None));
        assert_eq!((state.stepped_aside_for, state.backup_failed, state.last_backup), (None, None, None));
        assert!(!state.safe_mode);
    }

    #[test]
    fn what_is_missing_is_left_out_of_the_state() {
        let state = serde_json::to_value(State::default()).unwrap();
        for field in ["stepped_aside_for", "backup_failed", "last_backup", "safe_mode", "save_problem"] {
            assert!(state.get(field).is_none(), "{field}");
        }
        let ws = WorkspaceRef { id: "a".into(), name: "A".into(), drifted: false, moved: None, not_open: None };
        let ws = serde_json::to_value(ws).unwrap();
        assert!(ws.get("moved").is_none() && ws.get("not_open").is_none());
    }
}
