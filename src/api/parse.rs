//! Turning a request line into a command, and who may send it.

use super::*;
use crate::workspace::Edit;

pub(super) fn str_param(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(RpcError::new(INVALID_PARAMS, format!("{key} must be a string"))),
    }
}

/// An optional `number`, a screen's Line Up number.
fn screen_param(params: &Value) -> Result<Option<u32>, RpcError> {
    match params.get("number") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "number must be a screen number")),
    }
}

/// An optional `screen`, the Line Up number of the screen a workspace action means (D785).
fn on_screen_param(params: &Value) -> Result<Option<u32>, RpcError> {
    match params.get("screen") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .map(Some)
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "screen must be a screen number, from 1")),
    }
}

/// An optional `hwnd`, a window handle.
fn hwnd_param(params: &Value) -> Result<Option<isize>, RpcError> {
    match params.get("hwnd") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .and_then(|n| isize::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "hwnd must be a window handle")),
    }
}

fn on_param(params: &Value) -> Result<bool, RpcError> {
    params.get("on").and_then(Value::as_bool).ok_or_else(|| RpcError::new(INVALID_PARAMS, "on must be true or false"))
}

/// `back` for `window.cycle`: false when left out.
fn back_param(params: &Value) -> Result<bool, RpcError> {
    match params.get("back") {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| RpcError::new(INVALID_PARAMS, "back must be true or false")),
    }
}

/// A patch can't point Seam at a folder or write the shared file's stamp: only `config.set_folder`
/// chooses the folder (D759), and only Seam stamps the file.
fn without_folder(mut patch: Value) -> Value {
    if let Some(fields) = patch.as_object_mut() {
        fields.remove("config_folder");
        fields.remove("sync");
    }
    patch
}

/// A patch can't choose pictures either: only `wallpaper.set` does, which checks each one, so no
/// client points Seam at a file it hasn't looked at (brief K).
fn without_wallpapers(mut patch: Value) -> Value {
    let desks = patch.get_mut("desks").and_then(Value::as_object_mut);
    for desk in desks.into_iter().flat_map(|d| d.values_mut()).filter_map(Value::as_object_mut) {
        desk.remove("wallpaper");
        desk.remove("workspace_wallpapers");
    }
    patch
}

/// Nor can a patch make a desk follow another: only `workspace.follow_desk` does, which checks that
/// it may. Null, as an import sends for a desk that follows none, ends it.
fn without_follow(mut patch: Value) -> Value {
    let desks = patch.get_mut("desks").and_then(Value::as_object_mut);
    for desk in desks.into_iter().flat_map(|d| d.values_mut()).filter_map(Value::as_object_mut) {
        if desk.get("workspaces_from").is_some_and(|from| !from.is_null()) {
            desk.remove("workspaces_from");
        }
    }
    patch
}

fn workspace_follow_desk(p: &Value) -> Result<Command, RpcError> {
    let from = match p.get("from") {
        Some(Value::Null) => None,
        Some(Value::String(sig)) if !sig.is_empty() => Some(sig.clone()),
        _ => return Err(RpcError::new(INVALID_PARAMS, "from must be a desk's sig or null")),
    };
    Ok(Command::WorkspaceFollowDesk { from })
}

/// `from` a desk's sig takes its setup over, `from: null` starts fresh, and `undo` with the sig of
/// the desk that took one over puts that desk back.
fn desk_keep_setup(p: &Value) -> Result<Command, RpcError> {
    let ask = match (p.get("from"), p.get("undo")) {
        (Some(Value::Null), None) => KeepSetup::Fresh,
        (Some(Value::String(sig)), None) if !sig.is_empty() => KeepSetup::From(sig.clone()),
        (None, Some(Value::String(sig))) if !sig.is_empty() => KeepSetup::Undo(sig.clone()),
        _ => return Err(RpcError::new(INVALID_PARAMS, "from must be a desk's sig or null, or undo a desk's sig")),
    };
    Ok(Command::DeskKeepSetup(ask))
}

fn wallpaper_set(p: &Value) -> Result<Command, RpcError> {
    let across = match p.get("across") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) => true,
        _ => return Err(RpcError::new(INVALID_PARAMS, "across must be true")),
    };
    if across && p.get("screen").is_some_and(|s| !s.is_null()) {
        return Err(RpcError::new(INVALID_PARAMS, "across is in place of screen"));
    }
    let screen = match across {
        true => String::new(),
        false => str_param(p, "screen")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "screen is required"))?,
    };
    let path = match p.get("path") {
        Some(Value::Null) => None,
        Some(Value::String(path)) if !path.is_empty() => Some(path.clone()),
        _ => return Err(RpcError::new(INVALID_PARAMS, "path must be a picture file or null")),
    };
    let fit = match p.get("fit") {
        None | Some(Value::Null) => None,
        Some(fit) => Some(
            serde_json::from_value(fit.clone())
                .map_err(|_| RpcError::new(INVALID_PARAMS, "fit must be fill, fit, stretch, center or tile"))?,
        ),
    };
    let workspace = str_param(p, "workspace")?;
    if !across {
        return Ok(Command::WallpaperSet { workspace, screen, path, fit });
    }
    if matches!(fit, Some(crate::config::Fit::Center | crate::config::Fit::Tile)) {
        return Err(RpcError::new(INVALID_PARAMS, "fit across all screens must be fill, fit or stretch"));
    }
    Ok(Command::WallpaperAcross { workspace, path, fit })
}

fn config_set_folder(p: &Value) -> Result<Command, RpcError> {
    let path = match p.get("path") {
        Some(Value::Null) => None,
        Some(Value::String(path)) => Some(path.clone()),
        _ => return Err(RpcError::new(INVALID_PARAMS, "path must be a folder or null")),
    };
    let take = match str_param(p, "take")?.as_deref() {
        None => None,
        Some("folder") => Some(FolderTake::Folder),
        Some("here") => Some(FolderTake::Here),
        Some(_) => return Err(RpcError::new(INVALID_PARAMS, "take must be folder or here")),
    };
    Ok(Command::ConfigSetFolder { path, take })
}

/// `backup.create`: a client makes one by hand, before an update or before an import. The version
/// an update goes to is a plain version, since it is shown.
fn backup_create(p: &Value) -> Result<Command, RpcError> {
    use crate::config::backup::Reason;
    let reason = match str_param(p, "reason")?.as_deref() {
        Some("manual") => Reason::Manual,
        Some("update") => Reason::Update,
        Some("import") => Reason::Import,
        _ => return Err(RpcError::new(INVALID_PARAMS, "reason must be manual, update or import")),
    };
    let to_version = str_param(p, "to_version")?;
    let plain = |v: &str| v.len() <= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    match &to_version {
        Some(_) if reason != Reason::Update => Err(RpcError::new(INVALID_PARAMS, "to_version is only for update")),
        Some(v) if !plain(v) => Err(RpcError::new(INVALID_PARAMS, "to_version must be a version")),
        _ => Ok(Command::BackupCreate { reason, to_version }),
    }
}

fn command(method: &str, p: &Value) -> Result<Command, RpcError> {
    Ok(match method {
        "hello" => hello(p)?,
        "app.info" => Command::AppInfo,
        "state.get" => Command::StateGet,
        "config.get" => Command::ConfigGet,
        "config.patch" => Command::ConfigPatch(
            p.get("patch")
                .filter(|v| v.is_object())
                .cloned()
                .map(without_folder)
                .map(without_wallpapers)
                .map(without_follow)
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "patch must be an object"))?,
        ),
        "config.set_folder" => config_set_folder(p)?,
        "config.folder" => Command::ConfigFolder,
        "backup.list" => Command::BackupList,
        "backup.create" => backup_create(p)?,
        "backup.restore" => Command::BackupRestore { id: id_param(p)? },
        "backup.delete" => Command::BackupDelete { id: id_param(p)? },
        "desks.list" => Command::DesksList,
        "workspaces.list" => Command::WorkspacesList { desk: str_param(p, "desk")? },
        "workspace.switch" => workspace_switch(p)?,
        "workspace.capture" => workspace_capture(p)?,
        "workspace.capture_preview" => Command::WorkspaceCapturePreview { into: str_param(p, "into")? },
        "workspace.capture_display" => Command::WorkspaceCaptureDisplay { id: id_param(p)? },
        "workspace.update" => workspace_update(p)?,
        "workspace.add_window" => workspace_add_window(p)?,
        "workspace.create" => Command::WorkspaceCreate { name: name_param(p)? },
        "workspace.rename" => workspace_edit(p, Edit::Rename(name_param(p)?))?,
        "workspace.edit_row" => {
            let edit = Edit::Row { row: row_param(p)?, change: row_change(p)? };
            workspace_edit(p, edit)?
        }
        "workspace.move" => workspace_move(p)?,
        "workspace.copy_from_desk" => {
            let from = str_param(p, "from")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "from is required"))?;
            Command::WorkspaceCopyFromDesk { from }
        }
        "workspace.follow_desk" => workspace_follow_desk(p)?,
        "desk.keep_setup" => desk_keep_setup(p)?,
        "workspace.remove_row" => workspace_edit(p, Edit::RemoveRow(row_param(p)?))?,
        "workspace.set_show_all" => workspace_edit(p, Edit::ShowAll(on_param(p)?))?,
        "workspace.get" => Command::WorkspaceGet {
            id: str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?,
        },
        "workspace.status" => Command::WorkspaceStatus {
            id: str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?,
        },
        "workspace.show_row" => Command::WorkspaceShowRow {
            id: str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?,
            row: row_param(p)?,
        },
        "workspace.cancel" => Command::WorkspaceCancel,
        "workspace.last_switch" => Command::WorkspaceLastSwitch { id: id_param(p)? },
        "workspace.snap_back" => Command::WorkspaceSnapBack { alongside: false, screen: on_screen_param(p)? },
        "workspace.switch_back" => Command::WorkspaceSwitchBack { alongside: false, screen: on_screen_param(p)? },
        "workspace.step" => {
            let direction = p.get("direction").and_then(Value::as_str).and_then(workspace::Step::parse);
            let direction =
                direction.ok_or_else(|| RpcError::new(INVALID_PARAMS, "direction must be next or previous"))?;
            Command::WorkspaceStep { direction, alongside: false }
        }
        "workspace.quick_save" => Command::WorkspaceQuickSave { screen: on_screen_param(p)? },
        "workspace.windows" => Command::WorkspaceWindows { id: id_param(p)?, others: others_param(p)? },
        "workspace.close" => workspace_close(p)?,
        "workspace.minimize" => Command::WorkspaceMinimize { id: str_param(p, "id")?, screen: on_screen_param(p)? },
        "workspace.minimize_undo" => Command::WorkspaceMinimizeUndo,
        "workspace.set_default" => Command::WorkspaceSetDefault(str_param(p, "id")?),
        "wallpaper.set" => wallpaper_set(p)?,
        "wallpaper.state" => Command::WallpaperState,
        "display.state" => Command::DisplayState,
        "display.set" => display_set(p)?,
        "display.keep" => Command::DisplayKeep,
        "display.revert" => Command::DisplayRevert,
        "display.undo" => Command::DisplayUndo,
        "display.history" => Command::DisplayHistory,
        "display.history.revert" => display_history_revert(p)?,
        "display.reset" => Command::DisplayReset,
        "display.preset.list" => Command::DisplayPresetList,
        "display.preset.save" => Command::DisplayPresetSave { name: name_param(p)? },
        "display.preset.update" => Command::DisplayPresetUpdate { id: id_param(p)? },
        "display.preset.rename" => Command::DisplayPresetRename { id: id_param(p)?, name: name_param(p)? },
        "display.preset.delete" => Command::DisplayPresetDelete { id: id_param(p)? },
        "display.preset.apply" => Command::DisplayPresetApply { id: id_param(p)? },
        "brightness.get" => Command::BrightnessGet,
        "brightness.set" => ddc::brightness_set(p)?,
        "brightness.step" => ddc::brightness_step(p)?,
        "ddc.caps" => ddc::caps(p)?,
        "ddc.values" => ddc::values(p)?,
        "ddc.set" => ddc::set(p)?,
        "input.switch" => ddc::input_switch(p)?,
        "color.list" => color::list(p)?,
        "color.add" => color::add(p)?,
        "color.default" => color::default(p)?,
        "color.remove" => color::remove(p)?,
        "color.uninstall" => color::uninstall(p)?,
        "color.per_user" => color::per_user(p)?,
        "night.state" => Command::NightState,
        "night.set" => night::set(p)?,
        "night.toggle" => Command::NightToggle,
        "night.schedule" => night::schedule(p)?,
        "power.screen_off" => Command::ScreenOffGet,
        "power.set_screen_off" => night::set_screen_off(p)?,
        "displays.off" => Command::DisplaysOff,
        "screen.prefs" => ddc::prefs(p)?,
        "autoapply.set" => Command::AutoApplySet(on_param(p)?),
        "cursor_easing.set" => Command::CursorEasingSet(on_param(p)?),
        "hide_pointer_typing.set" => Command::HidePointerTypingSet(on_param(p)?),
        "remap.set" => Command::RemapSet(on_param(p)?),
        "zones.set" => Command::ZonesSet(on_param(p)?),
        "zone.move" => match p.get("dir").and_then(Value::as_str) {
            Some("next") => Command::ZoneMove(Dir::Next),
            Some("prev") => Command::ZoneMove(Dir::Prev),
            _ => return Err(RpcError::new(INVALID_PARAMS, "dir must be next or prev")),
        },
        "window.focus" | "window.move" | "window.swap" => window_verb(method, p)?,
        "window.resize" => window_resize(p)?,
        "window.priority" => Command::WindowGroup(GroupVerb::Priority),
        "window.share" => window_share(p)?,
        "window.ungroup" => Command::WindowUngroup { hwnd: hwnd_param(p)? },
        "window.fit" => Command::WindowFit { hwnd: hwnd_param(p)? },
        "window.stack" => Command::WindowStack { hwnd: hwnd_param(p)?, on: on_param(p)? },
        "window.stack_cycle" => Command::WindowStackCycle(match p.get("dir").and_then(Value::as_str) {
            Some("next") => true,
            Some("prev") => false,
            _ => return Err(RpcError::new(INVALID_PARAMS, "dir must be next or prev")),
        }),
        "window.cycle" => Command::WindowCycle { back: back_param(p)? },
        "tiling.set" => tiling_set(p)?,
        "tiling.free" => Command::TilingFree(screen_param(p)?),
        "tiling.scroll" => Command::TilingScroll {
            number: screen_param(p)?,
            left: match p.get("dir").and_then(Value::as_str) {
                Some("left") => true,
                Some("right") => false,
                _ => return Err(RpcError::new(INVALID_PARAMS, "dir must be left or right")),
            },
        },
        "window.pin" => window_pin(p)?,
        "window.focus_only" => window_focus_only(p)?,
        "window.spotlight" => Command::WindowSpotlight(match p.get("on") {
            None | Some(Value::Null) => None,
            Some(_) => Some(on_param(p)?),
        }),
        "seam.pause" => Command::SeamPause(match p.get("on") {
            None | Some(Value::Null) => None,
            Some(_) => Some(on_param(p)?),
        }),
        "wm.release" => Command::WmRelease,
        "session.restore" => Command::SessionRestore,
        "lineup.start" => Command::LineupStart,
        "arrangement.align" => Command::ArrangementAlign,
        "screen.identify" => Command::ScreenIdentify(
            p.get("number")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "number must be a screen number"))?,
        ),
        "screen.tile" => Command::ScreenTile(screen_param(p)?),
        "screen.rotate" => Command::ScreenRotate {
            number: screen_param(p)?,
            back: match p.get("dir") {
                None | Some(Value::Null) => false,
                Some(Value::String(d)) if d == "next" => false,
                Some(Value::String(d)) if d == "back" => true,
                Some(_) => return Err(RpcError::new(INVALID_PARAMS, "dir must be next or back")),
            },
        },
        "screens.rotate_windows" => Command::ScreensRotateWindows {
            back: match p.get("back") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(back)) => *back,
                Some(_) => return Err(RpcError::new(INVALID_PARAMS, "back must be true or false")),
            },
        },
        "screen.reset_sizes" => Command::ScreenResetSizes(screen_param(p)?),
        "zones.from_windows" => Command::ZonesFromWindows(screen_param(p)?),
        "zones.quick" => Command::ZonesQuick(screen_param(p)?),
        "overview.show" => Command::OverviewShow,
        "shortcuts.show" => Command::ShortcutsShow,
        "pointer.jump" => pointer_jump(p)?,
        "pointer.locate" => Command::PointerLocate,
        "pointer.wrap" => Command::PointerWrap(match p.get("on") {
            None | Some(Value::Null) => None,
            Some(_) => Some(on_param(p)?),
        }),
        "zones.pick" => zones_pick(p)?,
        "zones.apply" => zones_apply(p)?,
        "zones.layouts" => Command::ZonesLayouts(screen_param(p)?),
        "layout.show" => match p.get("view").and_then(Value::as_str) {
            Some("seam") => Command::LayoutShow(LayoutView::Seam),
            Some("windows") => Command::LayoutShow(LayoutView::Windows),
            _ => return Err(RpcError::new(INVALID_PARAMS, "view must be seam or windows")),
        },
        "panel.open" => Command::PanelOpen(str_param(p, "page")?),
        "events.subscribe" => Command::EventsSubscribe(
            p.get("topics")
                .and_then(Value::as_array)
                .and_then(|t| t.iter().map(|v| v.as_str().map(String::from)).collect())
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "topics must be a list of strings"))?,
        ),
        "update.ready" => Command::UpdateReady,
        "app.quit" => Command::AppQuit,
        "app.safe_mode" => safe_mode(p)?,
        _ => return Err(RpcError::new(METHOD_NOT_FOUND, format!("no method {method}"))),
    })
}

fn hello(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::Hello {
        client: str_param(p, "client")?.unwrap_or_else(|| "anonymous".into()),
        version: str_param(p, "version")?.unwrap_or_default(),
        token: str_param(p, "token")?,
    })
}

fn workspace_switch(p: &Value) -> Result<Command, RpcError> {
    let (id, name) = (str_param(p, "id")?, str_param(p, "name")?);
    if id.is_none() && name.is_none() {
        return Err(RpcError::new(INVALID_PARAMS, "id or name is required"));
    }
    let alongside = p.get("alongside").and_then(Value::as_bool).unwrap_or(false);
    Ok(Command::WorkspaceSwitch { id, name, alongside })
}

/// `display.history.revert`: the `id` of an entry of `display.history`.
fn display_history_revert(p: &Value) -> Result<Command, RpcError> {
    let id = p.get("id").and_then(Value::as_u64).ok_or_else(|| RpcError::new(INVALID_PARAMS, "id must be a number"))?;
    Ok(Command::DisplayHistoryRevert { id })
}

/// `display.set`: the screen's `id` and exactly one change to it.
fn display_set(p: &Value) -> Result<Command, RpcError> {
    use crate::display::Change;
    let bad = |message: &str| RpcError::new(INVALID_PARAMS, message);
    let id = id_param(p)?;
    let number = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    // Sizes and rates a screen could have; more is a mistake, and would wrap in the position sums.
    let up_to = |v: Option<&Value>, most: u32| v.and_then(number).filter(|n| *n <= most);
    let mut changes = Vec::new();
    if let Some(mode) = p.get("mode") {
        let (Some(width), Some(height), Some(hz)) =
            (up_to(mode.get("width"), 65_535), up_to(mode.get("height"), 65_535), up_to(mode.get("hz"), 1_000))
        else {
            return Err(bad("mode must have a width and height up to 65535 and an hz up to 1000, all above 0"));
        };
        changes.push(Change::Mode { width, height, hz });
    }
    if let Some(rotation) = p.get("rotation") {
        match rotation.as_u64() {
            Some(d @ (0 | 90 | 180 | 270)) => changes.push(Change::Rotation(d as u32)),
            _ => return Err(bad("rotation must be 0, 90, 180 or 270")),
        }
    }
    if let Some(scale) = p.get("scale") {
        let Some(pct) = number(scale) else { return Err(bad("scale must be a percentage")) };
        changes.push(Change::Scale(pct));
    }
    if let Some(hdr) = p.get("hdr") {
        let Some(on) = hdr.as_bool() else { return Err(bad("hdr must be true or false")) };
        changes.push(Change::Hdr(on));
    }
    if let Some(active) = p.get("active") {
        let Some(on) = active.as_bool() else { return Err(bad("active must be true or false")) };
        changes.push(Change::Active(on));
    }
    if let Some(primary) = p.get("primary") {
        if primary.as_bool() != Some(true) {
            return Err(bad("primary must be true"));
        }
        changes.push(Change::Primary);
    }
    match changes[..] {
        [change] => Ok(Command::DisplaySet { id, change }),
        _ => Err(bad("give exactly one of mode, rotation, scale, hdr, active and primary")),
    }
}

/// `app.safe_mode`: only `on: false`, to leave it. Seam decides itself when to begin it.
fn safe_mode(p: &Value) -> Result<Command, RpcError> {
    match p.get("on").and_then(Value::as_bool) {
        Some(false) => Ok(Command::SafeModeLeave),
        _ => Err(RpcError::new(INVALID_PARAMS, "on must be false: safe mode can only be left")),
    }
}

pub(super) fn id_param(p: &Value) -> Result<String, RpcError> {
    str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))
}

fn workspace_close(p: &Value) -> Result<Command, RpcError> {
    let id = id_param(p)?;
    let hwnds: Vec<isize> = match p.get("hwnds") {
        Some(Value::Array(list)) if !list.is_empty() => list
            .iter()
            .map(|v| v.as_i64().and_then(|n| isize::try_from(n).ok()))
            .collect::<Option<_>>()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "hwnds must be window handles"))?,
        _ => {
            return Err(RpcError::new(INVALID_PARAMS, "hwnds must be a list of window handles from workspace.windows"));
        }
    };
    Ok(Command::WorkspaceClose { id, hwnds, others: others_param(p)? })
}

/// `others` of `workspace.windows` and `workspace.close`, false when absent.
fn others_param(p: &Value) -> Result<bool, RpcError> {
    match p.get("others") {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| RpcError::new(INVALID_PARAMS, "others must be true or false")),
    }
}

fn workspace_add_window(p: &Value) -> Result<Command, RpcError> {
    let id = str_param(p, "id")?;
    let number = match p.get("number") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n >= 1)
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "number must be a workspace number, from 1"))?,
        ),
    };
    if id.is_some() == number.is_some() {
        return Err(RpcError::new(INVALID_PARAMS, "give id or number, one of them"));
    }
    Ok(Command::WorkspaceAddWindow { id, number, hwnd: hwnd_param(p)? })
}

fn workspace_capture(p: &Value) -> Result<Command, RpcError> {
    let row = match p.get("row") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "row must be a row number"))?,
        ),
    };
    let into = str_param(p, "into")?;
    if row.is_some() && into.is_none() {
        return Err(RpcError::new(INVALID_PARAMS, "row needs into"));
    }
    let hwnd = match p.get("hwnd") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .and_then(|n| isize::try_from(n).ok())
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "hwnd must be a window handle"))?,
        ),
    };
    let pick = match (hwnd, row) {
        (None, _) => None,
        (Some(_), None) => return Err(RpcError::new(INVALID_PARAMS, "hwnd needs into and row")),
        (Some(hwnd), Some(_)) => {
            let need =
                |key| str_param(p, key)?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "hwnd needs exe and class"));
            Some(Pick { hwnd, exe: need("exe")?, class: need("class")? })
        }
    };
    let save = capture_save(p)?;
    if save.is_some() && (row.is_some() || pick.is_some()) {
        return Err(RpcError::new(INVALID_PARAMS, "token saves a whole preview, so row and hwnd don't go with it"));
    }
    Ok(Command::WorkspaceCapture { name: str_param(p, "name")?, into, row, pick, save })
}

/// `token` with `take` and `closed`: save a preview as ticked. `take` and `closed`
/// need the token, and the token needs `take`.
fn capture_save(p: &Value) -> Result<Option<Save>, RpcError> {
    let Some(token) = str_param(p, "token")? else {
        return match (p.get("take"), p.get("closed")) {
            (None | Some(Value::Null), None | Some(Value::Null)) => Ok(None),
            _ => Err(RpcError::new(INVALID_PARAMS, "take and closed need token")),
        };
    };
    let take = match p.get("take") {
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
            .collect::<Option<Vec<usize>>>()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "take must list window numbers"))?,
        _ => return Err(RpcError::new(INVALID_PARAMS, "token needs take")),
    };
    let mut closed = BTreeMap::new();
    match p.get("closed") {
        None | Some(Value::Null) => {}
        Some(Value::Object(choices)) => {
            for (row, choice) in choices {
                let row = row.parse::<usize>().map_err(|_| RpcError::new(INVALID_PARAMS, "closed is by row number"))?;
                let choice = match choice.as_str() {
                    Some("keep") => ClosedApps::Keep,
                    Some("turn_off") => ClosedApps::TurnOff,
                    Some("remove") => ClosedApps::Remove,
                    _ => return Err(RpcError::new(INVALID_PARAMS, "closed takes keep, turn_off or remove")),
                };
                closed.insert(row, choice);
            }
        }
        Some(_) => return Err(RpcError::new(INVALID_PARAMS, "closed must be an object")),
    }
    Ok(Some(Save { token, take, closed }))
}

/// A workspace's `name`, trimmed and short.
fn name_param(p: &Value) -> Result<String, RpcError> {
    let name = str_param(p, "name")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "name is required"))?;
    workspace::checked_name(&name).map_err(|why| RpcError::new(INVALID_PARAMS, why))
}

fn row_param(p: &Value) -> Result<usize, RpcError> {
    p.get("row")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, "row must be a row number"))
}

/// What `workspace.edit_row` may change: `target`, `shown`, `launch: false` and `off`.
/// Only an assistant is held to `off: true`, in `assistant_allowed`.
fn row_change(p: &Value) -> Result<workspace::RowChange, RpcError> {
    fn part<T: serde::de::DeserializeOwned>(p: &Value, key: &str, what: &str) -> Result<Option<T>, RpcError> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|_| RpcError::new(INVALID_PARAMS, what)),
        }
    }
    let target = part(p, "target", "target must be {zone}, {rect} or {state}")?;
    let shown = part(p, "shown", "shown must be normal, minimized, maximized or fullscreen")?;
    let launch_off = match p.get("launch") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(false)) => true,
        Some(_) => return Err(RpcError::new(INVALID_PARAMS, "launch can only be turned off")),
    };
    let off = match p.get("off") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(off)) => Some(*off),
        Some(_) => return Err(RpcError::new(INVALID_PARAMS, "off must be true or false")),
    };
    if target.is_none() && shown.is_none() && !launch_off && off.is_none() {
        return Err(RpcError::new(INVALID_PARAMS, "nothing to change"));
    }
    Ok(workspace::RowChange { target, shown, launch_off, off })
}

fn workspace_move(p: &Value) -> Result<Command, RpcError> {
    let id = str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?;
    let to = p
        .get("to")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n >= 1)
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, "to must be a workspace number, from 1"))?;
    Ok(Command::WorkspaceMove { id, to })
}

fn workspace_edit(p: &Value, edit: Edit) -> Result<Command, RpcError> {
    let id = str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?;
    Ok(Command::WorkspaceEdit { id, edit })
}

fn workspace_update(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::WorkspaceUpdate {
        id: str_param(p, "id")?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "id is required"))?,
        workspace: p
            .get("workspace")
            .filter(|v| v.is_object())
            .cloned()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "workspace must be an object"))?,
    })
}

/// `window.focus`, `window.move` and `window.swap`: the verb is the method's suffix.
fn window_verb(method: &str, p: &Value) -> Result<Command, RpcError> {
    let verb = method.strip_prefix("window.").and_then(WindowVerb::parse);
    match (verb, p.get("dir").and_then(Value::as_str).and_then(direction::Dir::parse)) {
        (Some(verb), Some(dir)) => Ok(Command::Window(verb, dir)),
        _ => Err(RpcError::new(INVALID_PARAMS, "dir must be left, right, up or down")),
    }
}

fn window_resize(p: &Value) -> Result<Command, RpcError> {
    let step = match p.get("step") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| i32::try_from(n).ok())
                .filter(|n| (1..=MAX_STEP_PX).contains(n))
                .ok_or_else(|| RpcError::new(INVALID_PARAMS, "step must be 1 to 10000 pixels"))?,
        ),
    };
    match p.get("by").and_then(Value::as_str) {
        Some("grow") => Ok(Command::WindowGroup(GroupVerb::Grow(step))),
        Some("shrink") => Ok(Command::WindowGroup(GroupVerb::Shrink(step))),
        _ => Err(RpcError::new(INVALID_PARAMS, "by must be grow or shrink")),
    }
}

fn window_share(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::WindowShare {
        hwnd: hwnd_param(p)?,
        axis: match p.get("axis").and_then(Value::as_str) {
            Some("width") => Axis::Width,
            Some("height") => Axis::Height,
            _ => return Err(RpcError::new(INVALID_PARAMS, "axis must be width or height")),
        },
        fraction: p
            .get("fraction")
            .and_then(Value::as_f64)
            .filter(|f| (MIN_SHARE..=MAX_SHARE).contains(f))
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "fraction must be 0.1 to 0.9"))? as f32,
    })
}

/// `tiling.set`: `on`, `family` or both.
fn tiling_set(p: &Value) -> Result<Command, RpcError> {
    let on = match p.get("on") {
        None | Some(Value::Null) => None,
        Some(_) => Some(on_param(p)?),
    };
    let family = match str_param(p, "family")? {
        None => None,
        Some(name) => Some(crate::tiling::Family::parse(&name).ok_or_else(|| {
            RpcError::new(
                INVALID_PARAMS,
                "family must be smart, columns, rows, main_stack, three_columns, grid or scrolling",
            )
        })?),
    };
    if on.is_none() && family.is_none() {
        return Err(RpcError::new(INVALID_PARAMS, "on or family is required"));
    }
    Ok(Command::TilingSet { number: screen_param(p)?, on, family })
}

/// `pointer.jump`: nothing for the preview, a `screen`, or a point as `x` and `y`.
fn pointer_jump(p: &Value) -> Result<Command, RpcError> {
    let pixels = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, format!("{key} must be a whole number of pixels"))),
    };
    let (screen, x, y) = (on_screen_param(p)?, pixels("x")?, pixels("y")?);
    Ok(Command::PointerJump(match (screen, x, y) {
        (None, None, None) => None,
        (Some(n), None, None) => Some(JumpTarget::Screen(n)),
        (None, Some(x), Some(y)) => Some(JumpTarget::Point(x, y)),
        _ => return Err(RpcError::new(INVALID_PARAMS, "give screen, or x and y, or nothing for the preview")),
    }))
}

fn window_pin(p: &Value) -> Result<Command, RpcError> {
    let kind = match p.get("kind").and_then(Value::as_str) {
        Some("top") => PinKind::Top,
        Some("sticky") => PinKind::Sticky,
        _ => return Err(RpcError::new(INVALID_PARAMS, "kind must be top or sticky")),
    };
    let on = match p.get("on") {
        None | Some(Value::Null) => None,
        Some(_) => Some(on_param(p)?),
    };
    Ok(Command::WindowPin { kind, on })
}

fn window_focus_only(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::WindowFocusOnly(match p.get("scope") {
        None | Some(Value::Null) => FocusScope::Screen,
        Some(v) => match v.as_str() {
            Some("screen") => FocusScope::Screen,
            Some("workspace") => FocusScope::Workspace,
            _ => return Err(RpcError::new(INVALID_PARAMS, "scope must be screen or workspace")),
        },
    }))
}

fn zones_pick(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::ZonesPick {
        number: screen_param(p)?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "number is required"))?,
        layout: match p.get("layout") {
            None | Some(Value::Null) => None,
            Some(v) if v.is_object() => Some(v.clone()),
            Some(_) => return Err(RpcError::new(INVALID_PARAMS, "layout must be a layout or null")),
        },
    })
}

fn zones_apply(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::ZonesApply {
        number: screen_param(p)?,
        layout: match p.get("layout") {
            Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            _ => return Err(RpcError::new(INVALID_PARAMS, "layout must be a layout id or name, or null")),
        },
    })
}

/// What `seam-mcp.exe` may send, and only while "Let assistants use Seam (MCP)" is on.
/// Switch, Snap back and Switch back never close a window (`parse_request` makes them
/// alongside), and Quick save and edits need the second switch. Everything else, launch settings, Close and Open with included,
/// stays out of reach.
fn assistant_allowed(command: &Command, peer: Peer) -> Result<(), RpcError> {
    if !peer.mcp_on {
        return Err(RpcError::new(DISABLED, MCP_OFF));
    }
    if !peer.api_enabled {
        return Err(RpcError::new(DISABLED, "Other apps can't control Seam right now"));
    }
    match command {
        Command::AppInfo
        | Command::StateGet
        | Command::DesksList
        | Command::WorkspacesList { .. }
        | Command::WorkspaceGet { .. }
        | Command::WorkspaceStatus { .. }
        | Command::WorkspaceSwitch { .. }
        | Command::WorkspaceCancel
        | Command::WorkspaceSnapBack { .. }
        | Command::WorkspaceSwitchBack { .. }
        | Command::WorkspaceStep { .. }
        | Command::PointerJump(Some(_))
        | Command::EventsSubscribe(_) => Ok(()),
        // Turning a row on can make a switch start a program, the same reason `launch` can only be turned off.
        Command::WorkspaceEdit {
            edit: Edit::Row { change: workspace::RowChange { off: Some(false), .. }, .. },
            ..
        } if peer.assistants_edit => {
            Err(RpcError::new(INVALID_PARAMS, "A row can only be turned off here, never back on"))
        }
        // Quick save adds a row for every window on screen, so it is an edit.
        Command::WorkspaceCreate { .. } | Command::WorkspaceEdit { .. } | Command::WorkspaceQuickSave { .. }
            if peer.assistants_edit =>
        {
            Ok(())
        }
        Command::WorkspaceCreate { .. } | Command::WorkspaceEdit { .. } | Command::WorkspaceQuickSave { .. } => {
            Err(RpcError::new(FORBIDDEN, "Changing workspaces is off for assistants in Seam, General"))
        }
        _ => Err(RpcError::new(FORBIDDEN, "Assistants can't do that")),
    }
}

fn allowed(command: &Command, peer: Peer) -> Result<(), RpcError> {
    // The token in `hello` is what makes a client the panel, so it always gets through.
    if matches!(command, Command::Hello { .. }) {
        return Ok(());
    }
    if peer.mcp && !peer.panel {
        return assistant_allowed(command, peer);
    }
    if !peer.api_enabled && !peer.panel && !peer.own_image {
        return Err(RpcError::new(DISABLED, "Other apps can't control Seam right now"));
    }
    let permitted = match command {
        Command::ConfigPatch(_)
        | Command::ConfigSetFolder { .. }
        | Command::BackupRestore { .. }
        | Command::BackupDelete { .. }
        | Command::ZonesPick { .. }
        | Command::WorkspaceUpdate { .. }
        | Command::WorkspaceCreate { .. }
        | Command::WorkspaceEdit { .. }
        | Command::WorkspaceShowRow { .. }
        | Command::WorkspaceMove { .. }
        | Command::WorkspaceCopyFromDesk { .. }
        | Command::WorkspaceFollowDesk { .. }
        | Command::DeskKeepSetup(_)
        | Command::CursorEasingSet(_)
        | Command::HidePointerTypingSet(_)
        | Command::WallpaperSet { .. }
        | Command::WallpaperAcross { .. }
        | Command::LayoutShow(_) => peer.panel,
        Command::AppQuit
        | Command::WorkspaceCapture { .. }
        | Command::WorkspaceCapturePreview { .. }
        | Command::WorkspaceCaptureDisplay { .. }
        | Command::SessionRestore
        | Command::WorkspaceSetDefault(_)
        | Command::WorkspaceMinimizeUndo => peer.panel || peer.own_image,
        Command::UpdateReady => peer.own_image,
        // Only the tray makes it, from a restore it read.
        Command::ConfigRestored(_) => false,
        // The updater backs up before it installs, without the panel's token.
        Command::BackupList
        | Command::BackupCreate { .. }
        | Command::ConfigFolder
        | Command::WallpaperState
        | Command::DisplayState
        | Command::DisplaySet { .. }
        | Command::DisplayKeep
        | Command::DisplayRevert
        | Command::DisplayUndo
        | Command::DisplayHistory
        | Command::DisplayHistoryRevert { .. }
        | Command::SafeModeLeave
        | Command::DisplayReset
        | Command::DisplayPresetList
        | Command::DisplayPresetSave { .. }
        | Command::DisplayPresetUpdate { .. }
        | Command::DisplayPresetRename { .. }
        | Command::DisplayPresetDelete { .. }
        | Command::DisplayPresetApply { .. }
        | Command::BrightnessGet
        | Command::DdcCaps { .. }
        | Command::DdcValues { .. }
        | Command::DdcSet { .. }
        | Command::ColorList { .. }
        | Command::ColorAdd { .. }
        | Command::ColorDefault { .. }
        | Command::ColorRemove { .. }
        | Command::ColorUninstall { .. }
        | Command::ColorPerUser { .. }
        | Command::NightSchedule { .. }
        | Command::ScreenOffGet
        | Command::ScreenOffSet { .. }
        | Command::ScreenPrefs { .. } => peer.panel || peer.own_image,
        _ => true,
    };
    permitted.then_some(()).ok_or_else(|| RpcError::new(FORBIDDEN, "Only Seam can do that"))
}

/// When a request stops being worth starting, in milliseconds since 1970, for a client that sets it.
/// `parse_request` refuses an `expires` this can't read.
pub fn expires(line: &str) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Request {
        expires: Option<u64>,
    }
    serde_json::from_str::<Request>(line).ok()?.expires
}

/// Turn one request line into the command it asks for.
pub fn parse_request(line: &str, peer: Peer) -> Result<(Value, Command), Rejected> {
    let request: Value =
        serde_json::from_str(line).map_err(|e| (Value::Null, RpcError::new(PARSE_ERROR, e.to_string())))?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let reject = |code, message: &str| (id.clone(), RpcError::new(code, message));
    if !request.is_object() || request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(reject(INVALID_REQUEST, "not a JSON-RPC 2.0 request"));
    }
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return Err(reject(INVALID_REQUEST, "method is missing"));
    };
    if request.get("expires").is_some_and(|at| !at.is_null() && !at.is_u64()) {
        return Err(reject(INVALID_REQUEST, "expires must be a time in milliseconds since 1970"));
    }
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let parsed = command(method, &params).and_then(|c| allowed(&c, peer).map(|()| c));
    // An assistant's switch never closes windows, whatever it asked for.
    let parsed = parsed.map(|c| match c {
        Command::WorkspaceSwitch { id, name, .. } if peer.mcp => Command::WorkspaceSwitch { id, name, alongside: true },
        Command::WorkspaceSnapBack { screen, .. } if peer.mcp => Command::WorkspaceSnapBack { alongside: true, screen },
        Command::WorkspaceSwitchBack { screen, .. } if peer.mcp => {
            Command::WorkspaceSwitchBack { alongside: true, screen }
        }
        Command::WorkspaceStep { direction, .. } if peer.mcp => Command::WorkspaceStep { direction, alongside: true },
        c => c,
    });
    match parsed {
        Ok(command) => Ok((id, command)),
        Err(e) => Err((id, e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCS: &str = include_str!("../../docs/api.md");

    /// The example in a row of the docs' method tables, with the method the row is for.
    fn example(row: &str) -> Option<(&str, &str)> {
        let method = row.strip_prefix("| `")?.split('`').next()?;
        let at = row.rfind("`{\"method\"")?;
        Some((method, row[at + 1..].trim_end().strip_suffix("` |")?))
    }

    #[test]
    fn a_request_can_say_when_it_expires() {
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let line = r#"{"jsonrpc":"2.0","id":1,"method":"state.get","expires":1797350400000}"#;
        assert_eq!(expires(line), Some(1_797_350_400_000));
        assert!(parse_request(line, anyone).is_ok());
        assert_eq!(expires(r#"{"jsonrpc":"2.0","id":1,"method":"state.get"}"#), None);
        // One inside `params` is the method's own business.
        assert_eq!(expires(r#"{"jsonrpc":"2.0","id":1,"method":"state.get","params":{"expires":5}}"#), None);
    }

    #[test]
    fn every_method_example_in_the_docs_is_a_request_seam_takes() {
        // `update.ready` is only for Seam's own exe, and the rest of them for the panel at most.
        let seam = Peer { panel: true, own_image: true, api_enabled: true, ..Peer::default() };
        let mut seen = 0;
        for (method, text) in DOCS.lines().filter_map(example) {
            seen += 1;
            // One object is too long to show, so only the rest of its line is checked.
            let shortened = text.contains("{...}");
            let mut request: Value = serde_json::from_str(&text.replace("{...}", "{}"))
                .unwrap_or_else(|e| panic!("{method}: {e} in {text}"));
            assert_eq!(request["method"], method, "{text}");
            // The docs leave these out to keep each line short.
            request["jsonrpc"] = json!("2.0");
            request["id"] = json!(1);
            if !shortened && let Err((_, e)) = parse_request(&request.to_string(), seam) {
                panic!("{method}: {} in {text}", e.message);
            }
        }
        assert!(seen > 100, "only {seen} examples were found, so the tables have changed shape");
    }

    #[test]
    fn every_json_block_in_the_docs_parses() {
        let blocks: Vec<String> = DOCS
            .replace('\r', "")
            .split("```json\n")
            .skip(1)
            .filter_map(|rest| rest.split("```").next().map(str::to_string))
            .collect();
        assert!(!blocks.is_empty());
        for block in blocks {
            if let Err(e) = serde_json::from_str::<Value>(&block) {
                panic!("{e} in {block}");
            }
        }
    }

    #[test]
    fn config_patch_ignores_config_folder() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let line = r#"{"jsonrpc":"2.0","id":1,"method":"config.patch","params":{"patch":{"config_folder":"D:\\Sync","sync":{"pc":"X","at":1},"enabled":false}}}"#;
        let (_, command) = parse_request(line, panel).unwrap();
        assert_eq!(command, Command::ConfigPatch(json!({ "enabled": false })));
    }

    #[test]
    fn config_patch_never_makes_a_desk_follow_another() {
        let panel = Peer { panel: true, ..Peer::default() };
        let patch = |from: &str| {
            let desk = format!(r#"{{"name":"Office","workspaces_from":{from}}}"#);
            let params = format!(r#"{{"patch":{{"desks":{{"a|b":{desk}}}}}}}"#);
            let line = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"config.patch","params":{params}}}"#);
            parse_request(&line, panel).unwrap().1
        };
        let named = json!({ "desks": { "a|b": { "name": "Office" } } });
        assert_eq!(patch(r#""c""#), Command::ConfigPatch(named));
        // An import ends it, as the file has none.
        let ended = json!({ "desks": { "a|b": { "name": "Office", "workspaces_from": null } } });
        assert_eq!(patch("null"), Command::ConfigPatch(ended));
    }

    #[test]
    fn config_patch_drops_desk_wallpaper_keys() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let patch = r#"{"wallpapers_enabled":true,"desks":{"a|b":{"name":"Home","wallpaper":{"screens":{"m":{"path":"C:\\x.png"}}},"workspace_wallpapers":{"w":{}}}}}"#;
        let line = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"config.patch","params":{{"patch":{patch}}}}}"#);
        let (_, command) = parse_request(&line, panel).unwrap();
        let kept = json!({ "wallpapers_enabled": true, "desks": { "a|b": { "name": "Home" } } });
        assert_eq!(command, Command::ConfigPatch(kept));
    }

    #[test]
    fn wallpaper_set_is_panel_only_and_wallpaper_state_is_panel_or_seam() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let assistant = Peer { mcp: true, mcp_on: true, api_enabled: true, assistants_edit: true, ..Peer::default() };
        let line =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        let set = line("wallpaper.set", r#"{"workspace":"w","screen":"m","path":"C:\\a.jpg","fit":"tile"}"#);
        let want = Command::WallpaperSet {
            workspace: Some("w".into()),
            screen: "m".into(),
            path: Some(r"C:\a.jpg".into()),
            fit: Some(crate::config::Fit::Tile),
        };
        assert_eq!(parse_request(&set, panel).map(|(_, c)| c), Ok(want));
        for peer in [anyone, own, assistant] {
            assert!(parse_request(&set, peer).is_err());
        }
        // The desk default, and taking a picture away.
        let remove = line("wallpaper.set", r#"{"workspace":null,"screen":"m","path":null}"#);
        let want = Command::WallpaperSet { workspace: None, screen: "m".into(), path: None, fit: None };
        assert_eq!(parse_request(&remove, panel).map(|(_, c)| c), Ok(want));
        for bad in [
            r#"{"screen":"m"}"#,
            r#"{"path":null}"#,
            r#"{"screen":"m","path":3}"#,
            r#"{"screen":"m","path":"a","fit":"span"}"#,
        ] {
            let refused = parse_request(&line("wallpaper.set", bad), panel).map_err(|(_, e)| e.code);
            assert_eq!(refused, Err(INVALID_PARAMS), "{bad}");
        }
        let state = line("wallpaper.state", "{}");
        assert_eq!(parse_request(&state, own).map(|(_, c)| c), Ok(Command::WallpaperState));
        assert_eq!(parse_request(&state, panel).map(|(_, c)| c), Ok(Command::WallpaperState));
        assert_eq!(parse_request(&state, anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN));
    }

    #[test]
    fn display_state_is_panel_or_seam() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let state = r#"{"jsonrpc":"2.0","id":1,"method":"display.state","params":{}}"#;
        assert_eq!(parse_request(state, own).map(|(_, c)| c), Ok(Command::DisplayState));
        assert_eq!(parse_request(state, panel).map(|(_, c)| c), Ok(Command::DisplayState));
        assert_eq!(parse_request(state, anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN));
    }

    #[test]
    fn backups_are_made_by_the_panel_or_seam_and_restored_by_the_panel() {
        use crate::config::backup::Reason;
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let line =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        let parsed = |line: &str, peer| parse_request(line, peer).map(|(_, c)| c).map_err(|(_, e)| e.code);
        let update = line("backup.create", r#"{"reason":"update","to_version":"0.11.1"}"#);
        let made = Command::BackupCreate { reason: Reason::Update, to_version: Some("0.11.1".into()) };
        assert_eq!(parsed(&update, own), Ok(made.clone()));
        assert_eq!(parsed(&update, panel), Ok(made));
        assert_eq!(parsed(&update, anyone), Err(FORBIDDEN));
        let manual = Command::BackupCreate { reason: Reason::Manual, to_version: None };
        assert_eq!(parsed(&line("backup.create", r#"{"reason":"manual"}"#), panel), Ok(manual));
        let import = Command::BackupCreate { reason: Reason::Import, to_version: None };
        assert_eq!(parsed(&line("backup.create", r#"{"reason":"import"}"#), panel), Ok(import));
        assert_eq!(parsed(&line("backup.list", "{}"), own), Ok(Command::BackupList));
        assert_eq!(parsed(&line("backup.list", "{}"), anyone), Err(FORBIDDEN));
        let restore = line("backup.restore", r#"{"id":"2026-12-08_114700_manual.json"}"#);
        assert_eq!(parsed(&restore, panel), Ok(Command::BackupRestore { id: "2026-12-08_114700_manual.json".into() }));
        assert_eq!(parsed(&restore, own), Err(FORBIDDEN));
        let delete = line("backup.delete", r#"{"id":"a.json"}"#);
        assert_eq!(parsed(&delete, panel), Ok(Command::BackupDelete { id: "a.json".into() }));
        assert_eq!(parsed(&delete, own), Err(FORBIDDEN));
        // Only Seam backs up for its own reasons, and the version an update goes to is shown, so it is plain.
        for bad in [
            r#"{"reason":"daily"}"#,
            r#"{"reason":"restore"}"#,
            r#"{"reason":"schema"}"#,
            r#"{"reason":"unreadable"}"#,
            "{}",
            r#"{"reason":"manual","to_version":"0.11.1"}"#,
            r#"{"reason":"update","to_version":"0.11.1 <b>"}"#,
        ] {
            assert_eq!(parsed(&line("backup.create", bad), panel), Err(INVALID_PARAMS), "{bad}");
        }
        assert_eq!(parsed(&line("backup.restore", "{}"), panel), Err(INVALID_PARAMS));
    }

    #[test]
    fn display_changes_are_panel_or_seam_and_take_one_change() {
        use crate::display::Change;
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let line =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        let set = |change: Change| Ok(Command::DisplaySet { id: "m".into(), change });
        let cases = [
            (r#"{"mode":{"width":3840,"height":2160,"hz":240}}"#, Change::Mode { width: 3840, height: 2160, hz: 240 }),
            (r#"{"rotation":270}"#, Change::Rotation(270)),
            (r#"{"scale":150}"#, Change::Scale(150)),
            (r#"{"hdr":false}"#, Change::Hdr(false)),
            (r#"{"active":true}"#, Change::Active(true)),
            (r#"{"primary":true}"#, Change::Primary),
        ];
        for (body, change) in cases {
            let params = format!(r#"{{"id":"m",{}"#, &body[1..]);
            assert_eq!(parse_request(&line("display.set", &params), panel).map(|(_, c)| c), set(change), "{body}");
            assert_eq!(parse_request(&line("display.set", &params), own).map(|(_, c)| c), set(change), "{body}");
            assert_eq!(parse_request(&line("display.set", &params), anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN));
        }
        let bad = [
            r#"{}"#,
            r#"{"rotation":90}"#,
            r#"{"id":"m"}"#,
            r#"{"id":"m","rotation":45}"#,
            r#"{"id":"m","rotation":"90"}"#,
            r#"{"id":"m","scale":0}"#,
            r#"{"id":"m","scale":"150"}"#,
            r#"{"id":"m","hdr":1}"#,
            r#"{"id":"m","active":null}"#,
            r#"{"id":"m","primary":false}"#,
            r#"{"id":"m","mode":{"width":1920,"height":1080}}"#,
            r#"{"id":"m","mode":{"width":0,"height":1080,"hz":60}}"#,
            r#"{"id":"m","mode":{"width":4000000000,"height":1080,"hz":60}}"#,
            r#"{"id":"m","mode":{"width":1920,"height":1080,"hz":5000}}"#,
            r#"{"id":"m","scale":150,"hdr":true}"#,
            r#"{"id":5,"scale":150}"#,
        ];
        for params in bad {
            let refused = parse_request(&line("display.set", params), panel).map_err(|(_, e)| e.code);
            assert_eq!(refused, Err(INVALID_PARAMS), "{params}");
        }
        for (method, command) in [
            ("display.keep", Command::DisplayKeep),
            ("display.revert", Command::DisplayRevert),
            ("display.undo", Command::DisplayUndo),
            ("display.reset", Command::DisplayReset),
            ("display.history", Command::DisplayHistory),
        ] {
            let request = line(method, "{}");
            assert_eq!(parse_request(&request, panel).map(|(_, c)| c), Ok(command.clone()));
            assert_eq!(parse_request(&request, own).map(|(_, c)| c), Ok(command));
            assert_eq!(parse_request(&request, anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN));
        }
        let revert = line("display.history.revert", r#"{"id":7}"#);
        let want = Command::DisplayHistoryRevert { id: 7 };
        assert_eq!(parse_request(&revert, panel).map(|(_, c)| c), Ok(want.clone()));
        assert_eq!(parse_request(&revert, own).map(|(_, c)| c), Ok(want));
        assert_eq!(parse_request(&revert, anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN));
        for params in ["{}", r#"{"id":"7"}"#, r#"{"id":-1}"#, r#"{"id":null}"#] {
            let refused = parse_request(&line("display.history.revert", params), panel).map_err(|(_, e)| e.code);
            assert_eq!(refused, Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn display_presets_parse_and_belong_to_the_seam_window_and_seam_alone() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let assistant = Peer { mcp: true, mcp_on: true, api_enabled: true, assistants_edit: true, ..Peer::default() };
        let line =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        let id = || "ws_1".to_string();
        let cases = [
            ("display.preset.list", "{}", Command::DisplayPresetList),
            ("display.preset.save", r#"{"name":" Night "}"#, Command::DisplayPresetSave { name: "Night".into() }),
            ("display.preset.update", r#"{"id":"ws_1"}"#, Command::DisplayPresetUpdate { id: id() }),
            (
                "display.preset.rename",
                r#"{"id":"ws_1","name":"Day"}"#,
                Command::DisplayPresetRename { id: id(), name: "Day".into() },
            ),
            ("display.preset.delete", r#"{"id":"ws_1"}"#, Command::DisplayPresetDelete { id: id() }),
            ("display.preset.apply", r#"{"id":"ws_1"}"#, Command::DisplayPresetApply { id: id() }),
        ];
        for (method, params, command) in cases {
            let request = line(method, params);
            assert_eq!(parse_request(&request, panel).map(|(_, c)| c), Ok(command.clone()), "{method}");
            assert_eq!(parse_request(&request, own).map(|(_, c)| c), Ok(command), "{method}");
            assert_eq!(parse_request(&request, anyone).map_err(|(_, e)| e.code), Err(FORBIDDEN), "{method}");
            assert_eq!(parse_request(&request, assistant).map_err(|(_, e)| e.code), Err(FORBIDDEN), "{method}");
        }
        let bad = [
            ("display.preset.save", "{}"),
            ("display.preset.save", r#"{"name":"  "}"#),
            ("display.preset.update", "{}"),
            ("display.preset.rename", r#"{"id":"ws_1"}"#),
            ("display.preset.rename", r#"{"name":"Day"}"#),
            ("display.preset.delete", r#"{"id":3}"#),
            ("display.preset.apply", "{}"),
        ];
        for (method, params) in bad {
            let refused = parse_request(&line(method, params), panel).map_err(|(_, e)| e.code);
            assert_eq!(refused, Err(INVALID_PARAMS), "{method} {params}");
        }
    }

    #[test]
    fn wallpaper_across_takes_no_screen_and_refuses_center_and_tile() {
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let line = |params: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"method":"wallpaper.set","params":{params}}}"#);
        let set = line(r#"{"workspace":"w","across":true,"path":"C:\\a.jpg","fit":"stretch"}"#);
        let want = Command::WallpaperAcross {
            workspace: Some("w".into()),
            path: Some(r"C:\a.jpg".into()),
            fit: Some(crate::config::Fit::Stretch),
        };
        assert_eq!(parse_request(&set, panel).map(|(_, c)| c), Ok(want));
        assert!(parse_request(&set, anyone).is_err(), "only the panel");
        let remove = line(r#"{"across":true,"path":null}"#);
        let want = Command::WallpaperAcross { workspace: None, path: None, fit: None };
        assert_eq!(parse_request(&remove, panel).map(|(_, c)| c), Ok(want));
        // A one-screen workspace is refused with `3` where the workspace is known (`wallpaper::may_span`).
        for bad in [
            r#"{"across":true,"path":"a","fit":"center"}"#,
            r#"{"across":true,"path":"a","fit":"tile"}"#,
            r#"{"across":true,"screen":"m","path":"a"}"#,
            r#"{"across":"yes","path":"a"}"#,
        ] {
            let refused = parse_request(&line(bad), panel).map_err(|(_, e)| e.code);
            assert_eq!(refused, Err(INVALID_PARAMS), "{bad}");
        }
    }

    #[test]
    fn request_lines_become_commands_or_the_right_error() {
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let own = Peer { own_image: true, ..Peer::default() };
        let off = Peer::default();
        let request =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":7,"method":"{method}","params":{params}}}"#);

        let accepted = [
            (request("state.get", "{}"), anyone, Command::StateGet),
            (request("remap.set", r#"{"on":false}"#), anyone, Command::RemapSet(false)),
            (request("zone.move", r#"{"dir":"prev"}"#), anyone, Command::ZoneMove(Dir::Prev)),
            (
                request("window.move", r#"{"dir":"left"}"#),
                anyone,
                Command::Window(WindowVerb::Move, direction::Dir::Left),
            ),
            (
                request("window.focus", r#"{"dir":"down"}"#),
                anyone,
                Command::Window(WindowVerb::Focus, direction::Dir::Down),
            ),
            (request("window.resize", r#"{"by":"grow"}"#), anyone, Command::WindowGroup(GroupVerb::Grow(None))),
            (
                request("window.resize", r#"{"by":"shrink","step":40}"#),
                anyone,
                Command::WindowGroup(GroupVerb::Shrink(Some(40))),
            ),
            (request("window.priority", "{}"), anyone, Command::WindowGroup(GroupVerb::Priority)),
            (
                request("window.share", r#"{"axis":"width","fraction":0.5}"#),
                anyone,
                Command::WindowShare { hwnd: None, axis: Axis::Width, fraction: 0.5 },
            ),
            (
                request("window.share", r#"{"hwnd":1234,"axis":"height","fraction":0.25}"#),
                anyone,
                Command::WindowShare { hwnd: Some(1234), axis: Axis::Height, fraction: 0.25 },
            ),
            (request("window.ungroup", "{}"), anyone, Command::WindowUngroup { hwnd: None }),
            (request("window.ungroup", r#"{"hwnd":1234}"#), anyone, Command::WindowUngroup { hwnd: Some(1234) }),
            (request("window.fit", r#"{"hwnd":1234}"#), anyone, Command::WindowFit { hwnd: Some(1234) }),
            (request("window.stack", r#"{"on":true}"#), anyone, Command::WindowStack { hwnd: None, on: true }),
            (
                request("window.stack", r#"{"on":false,"hwnd":1234}"#),
                anyone,
                Command::WindowStack { hwnd: Some(1234), on: false },
            ),
            (request("window.stack_cycle", r#"{"dir":"next"}"#), anyone, Command::WindowStackCycle(true)),
            (request("window.cycle", "{}"), anyone, Command::WindowCycle { back: false }),
            (request("window.cycle", r#"{"back":true}"#), anyone, Command::WindowCycle { back: true }),
            (
                request("tiling.set", r#"{"number":2,"on":true,"family":"main_stack"}"#),
                anyone,
                Command::TilingSet { number: Some(2), on: Some(true), family: Some(crate::tiling::Family::MainStack) },
            ),
            (
                request("tiling.set", r#"{"family":"grid"}"#),
                anyone,
                Command::TilingSet { number: None, on: None, family: Some(crate::tiling::Family::Grid) },
            ),
            (request("tiling.free", r#"{"number":1}"#), anyone, Command::TilingFree(Some(1))),
            (
                request("tiling.set", r#"{"family":"scrolling"}"#),
                anyone,
                Command::TilingSet { number: None, on: None, family: Some(crate::tiling::Family::Scrolling) },
            ),
            (request("tiling.scroll", r#"{"dir":"left"}"#), anyone, Command::TilingScroll { number: None, left: true }),
            (
                request("tiling.scroll", r#"{"number":2,"dir":"right"}"#),
                anyone,
                Command::TilingScroll { number: Some(2), left: false },
            ),
            (request("screen.rotate", "{}"), anyone, Command::ScreenRotate { number: None, back: false }),
            (
                request("screen.rotate", r#"{"number":2,"dir":"back"}"#),
                anyone,
                Command::ScreenRotate { number: Some(2), back: true },
            ),
            (request("screens.rotate_windows", "{}"), anyone, Command::ScreensRotateWindows { back: false }),
            (
                request("screens.rotate_windows", r#"{"back":true}"#),
                anyone,
                Command::ScreensRotateWindows { back: true },
            ),
            (request("screen.reset_sizes", r#"{"number":3}"#), anyone, Command::ScreenResetSizes(Some(3))),
            (
                request("workspace.add_window", r#"{"number":2}"#),
                anyone,
                Command::WorkspaceAddWindow { id: None, number: Some(2), hwnd: None },
            ),
            (
                request("workspace.add_window", r#"{"id":"ws_1","hwnd":4660}"#),
                anyone,
                Command::WorkspaceAddWindow { id: Some("ws_1".into()), number: None, hwnd: Some(4660) },
            ),
            (request("overview.show", "{}"), anyone, Command::OverviewShow),
            (request("shortcuts.show", "{}"), anyone, Command::ShortcutsShow),
            (request("pointer.jump", "{}"), anyone, Command::PointerJump(None)),
            (request("pointer.locate", "{}"), anyone, Command::PointerLocate),
            (request("pointer.jump", r#"{"screen":2}"#), anyone, Command::PointerJump(Some(JumpTarget::Screen(2)))),
            (
                request("pointer.jump", r#"{"x":-1080,"y":-240}"#),
                anyone,
                Command::PointerJump(Some(JumpTarget::Point(-1080, -240))),
            ),
            (request("pointer.wrap", "{}"), anyone, Command::PointerWrap(None)),
            (request("pointer.wrap", r#"{"on":true}"#), anyone, Command::PointerWrap(Some(true))),
            (request("window.stack_cycle", r#"{"dir":"prev"}"#), anyone, Command::WindowStackCycle(false)),
            (request("screen.identify", r#"{"number":3}"#), anyone, Command::ScreenIdentify(3)),
            (request("panel.open", r#"{"page":"about"}"#), anyone, Command::PanelOpen(Some("about".into()))),
            (
                request("workspace.switch", r#"{"name":"Coding"}"#),
                anyone,
                Command::WorkspaceSwitch { id: None, name: Some("Coding".into()), alongside: false },
            ),
            (request("workspace.status", r#"{"id":"ws_1"}"#), anyone, Command::WorkspaceStatus { id: "ws_1".into() }),
            (
                request("zones.apply", r#"{"number":2,"layout":"Grid"}"#),
                anyone,
                Command::ZonesApply { number: Some(2), layout: Some("Grid".into()) },
            ),
            (request("zones.apply", r#"{"layout":null}"#), anyone, Command::ZonesApply { number: None, layout: None }),
            (request("zones.layouts", "{}"), anyone, Command::ZonesLayouts(None)),
            (
                request("workspace.snap_back", "{}"),
                anyone,
                Command::WorkspaceSnapBack { alongside: false, screen: None },
            ),
            (
                request("workspace.snap_back", r#"{"screen":2}"#),
                anyone,
                Command::WorkspaceSnapBack { alongside: false, screen: Some(2) },
            ),
            (
                request("workspace.switch_back", "{}"),
                anyone,
                Command::WorkspaceSwitchBack { alongside: false, screen: None },
            ),
            (
                request("workspace.switch_back", r#"{"screen":1}"#),
                anyone,
                Command::WorkspaceSwitchBack { alongside: false, screen: Some(1) },
            ),
            (
                request("workspace.step", r#"{"direction":"next"}"#),
                anyone,
                Command::WorkspaceStep { direction: workspace::Step::Next, alongside: false },
            ),
            (
                request("workspace.step", r#"{"direction":"previous"}"#),
                anyone,
                Command::WorkspaceStep { direction: workspace::Step::Previous, alongside: false },
            ),
            (request("workspace.quick_save", "{}"), anyone, Command::WorkspaceQuickSave { screen: None }),
            (
                request("workspace.quick_save", r#"{"screen":2}"#),
                anyone,
                Command::WorkspaceQuickSave { screen: Some(2) },
            ),
            (request("workspace.cancel", "{}"), anyone, Command::WorkspaceCancel),
            (
                request("workspace.last_switch", r#"{"id":"ws_1"}"#),
                anyone,
                Command::WorkspaceLastSwitch { id: "ws_1".into() },
            ),
            (
                request("workspace.windows", r#"{"id":"ws_1"}"#),
                anyone,
                Command::WorkspaceWindows { id: "ws_1".into(), others: false },
            ),
            (
                request("workspace.windows", r#"{"id":"ws_1","others":true}"#),
                anyone,
                Command::WorkspaceWindows { id: "ws_1".into(), others: true },
            ),
            (
                request("workspace.close", r#"{"id":"ws_1","hwnds":[22],"others":true}"#),
                anyone,
                Command::WorkspaceClose { id: "ws_1".into(), hwnds: vec![22], others: true },
            ),
            (
                request("workspace.close", r#"{"id":"ws_1","hwnds":[4660,22]}"#),
                anyone,
                Command::WorkspaceClose { id: "ws_1".into(), hwnds: vec![4660, 22], others: false },
            ),
            (request("workspace.minimize", "{}"), anyone, Command::WorkspaceMinimize { id: None, screen: None }),
            (
                request("workspace.minimize", r#"{"id":"ws_1"}"#),
                anyone,
                Command::WorkspaceMinimize { id: Some("ws_1".into()), screen: None },
            ),
            (
                request("workspace.minimize", r#"{"screen":3}"#),
                anyone,
                Command::WorkspaceMinimize { id: None, screen: Some(3) },
            ),
            (request("workspace.minimize_undo", "{}"), panel, Command::WorkspaceMinimizeUndo),
            (request("autoapply.set", r#"{"on":true}"#), anyone, Command::AutoApplySet(true)),
            (
                request("events.subscribe", r#"{"topics":["state"]}"#),
                anyone,
                Command::EventsSubscribe(vec!["state".into()]),
            ),
            (request("config.patch", r#"{"patch":{"enabled":false}}"#), panel, {
                Command::ConfigPatch(json!({ "enabled": false }))
            }),
            (request("config.folder", "{}"), panel, Command::ConfigFolder),
            (request("config.folder", "{}"), own, Command::ConfigFolder),
            (
                request("config.set_folder", r#"{"path":"D:\\Sync","take":"here"}"#),
                panel,
                Command::ConfigSetFolder { path: Some("D:\\Sync".into()), take: Some(FolderTake::Here) },
            ),
            (
                request("config.set_folder", r#"{"path":null}"#),
                panel,
                Command::ConfigSetFolder { path: None, take: None },
            ),
            (
                request("workspace.update", r#"{"id":"ws_1","workspace":{"id":"ws_1"}}"#),
                panel,
                Command::WorkspaceUpdate { id: "ws_1".into(), workspace: json!({ "id": "ws_1" }) },
            ),
            (
                request("workspace.capture", r#"{"into":"ws_1","row":2}"#),
                panel,
                Command::WorkspaceCapture {
                    name: None,
                    into: Some("ws_1".into()),
                    row: Some(2),
                    pick: None,
                    save: None,
                },
            ),
            (
                request("workspace.capture", r#"{"token":"t","take":[0,2],"closed":{"1":"turn_off","3":"remove"}}"#),
                panel,
                Command::WorkspaceCapture {
                    name: None,
                    into: None,
                    row: None,
                    pick: None,
                    save: Some(Save {
                        token: "t".into(),
                        take: vec![0, 2],
                        closed: BTreeMap::from([(1, ClosedApps::TurnOff), (3, ClosedApps::Remove)]),
                    }),
                },
            ),
            (
                request("workspace.capture_preview", r#"{"into":"ws_1"}"#),
                panel,
                Command::WorkspaceCapturePreview { into: Some("ws_1".into()) },
            ),
            (request("workspace.capture_preview", "{}"), own, Command::WorkspaceCapturePreview { into: None }),
            (
                request("workspace.capture_display", r#"{"id":"ws_1"}"#),
                panel,
                Command::WorkspaceCaptureDisplay { id: "ws_1".into() },
            ),
            (
                request("workspace.capture_display", r#"{"id":"ws_1"}"#),
                own,
                Command::WorkspaceCaptureDisplay { id: "ws_1".into() },
            ),
            (request("cursor_easing.set", r#"{"on":true}"#), panel, Command::CursorEasingSet(true)),
            (request("hide_pointer_typing.set", r#"{"on":false}"#), panel, Command::HidePointerTypingSet(false)),
            (request("layout.show", r#"{"view":"windows"}"#), panel, Command::LayoutShow(LayoutView::Windows)),
            (request("app.quit", "{}"), panel, Command::AppQuit),
            (request("app.quit", "{}"), own, Command::AppQuit),
            (request("app.safe_mode", r#"{"on":false}"#), panel, Command::SafeModeLeave),
            (request("app.safe_mode", r#"{"on":false}"#), own, Command::SafeModeLeave),
            (request("update.ready", "{}"), own, Command::UpdateReady),
            (request("app.info", "{}"), own, Command::AppInfo),
            (
                request("hello", r#"{"client":"streamdeck","token":"t"}"#),
                off,
                Command::Hello { client: "streamdeck".into(), version: String::new(), token: Some("t".into()) },
            ),
        ];
        for (line, peer, expected) in accepted {
            assert_eq!(parse_request(&line, peer).map(|(_, c)| c), Ok(expected), "{line}");
        }

        let rejected = [
            ("not json".to_string(), anyone, PARSE_ERROR),
            (request("app.safe_mode", r#"{"on":true}"#), panel, INVALID_PARAMS),
            (request("app.safe_mode", "{}"), panel, INVALID_PARAMS),
            (request("app.safe_mode", r#"{"on":false}"#), anyone, FORBIDDEN),
            ("[]".to_string(), anyone, INVALID_REQUEST),
            (r#"{"id":1,"method":"state.get"}"#.to_string(), anyone, INVALID_REQUEST),
            (r#"{"jsonrpc":"2.0","id":1}"#.to_string(), anyone, INVALID_REQUEST),
            (r#"{"jsonrpc":"2.0","id":1,"method":"state.get","expires":"soon"}"#.to_string(), anyone, INVALID_REQUEST),
            (request("window.close", "{}"), anyone, METHOD_NOT_FOUND),
            (request("remap.set", r#"{"on":"yes"}"#), anyone, INVALID_PARAMS),
            (request("pointer.wrap", r#"{"on":"yes"}"#), anyone, INVALID_PARAMS),
            (request("zone.move", r#"{"dir":"up"}"#), anyone, INVALID_PARAMS),
            (request("window.swap", r#"{"dir":"next"}"#), anyone, INVALID_PARAMS),
            (request("window.resize", r#"{"by":"wider"}"#), anyone, INVALID_PARAMS),
            (request("window.resize", r#"{"by":"grow","step":0}"#), anyone, INVALID_PARAMS),
            (request("window.resize", r#"{"by":"grow","step":10001}"#), anyone, INVALID_PARAMS),
            (request("window.share", r#"{"axis":"depth","fraction":0.5}"#), anyone, INVALID_PARAMS),
            (request("window.share", r#"{"axis":"width","fraction":0.95}"#), anyone, INVALID_PARAMS),
            (request("window.share", r#"{"axis":"width"}"#), anyone, INVALID_PARAMS),
            (request("window.ungroup", r#"{"hwnd":"x"}"#), anyone, INVALID_PARAMS),
            (request("window.stack", "{}"), anyone, INVALID_PARAMS),
            (request("window.stack_cycle", r#"{"dir":"left"}"#), anyone, INVALID_PARAMS),
            (request("window.cycle", r#"{"back":"yes"}"#), anyone, INVALID_PARAMS),
            (request("tiling.set", "{}"), anyone, INVALID_PARAMS),
            (request("tiling.set", r#"{"family":"dwindle"}"#), anyone, INVALID_PARAMS),
            (request("tiling.scroll", "{}"), anyone, INVALID_PARAMS),
            (request("tiling.scroll", r#"{"dir":"up"}"#), anyone, INVALID_PARAMS),
            (request("screen.identify", r#"{"number":-1}"#), anyone, INVALID_PARAMS),
            (request("screen.rotate", r#"{"dir":"left"}"#), anyone, INVALID_PARAMS),
            (request("screen.rotate", r#"{"dir":5}"#), anyone, INVALID_PARAMS),
            (request("screens.rotate_windows", r#"{"back":"yes"}"#), anyone, INVALID_PARAMS),
            (request("workspace.move", r#"{"id":"ws_1","to":0}"#), panel, INVALID_PARAMS),
            (request("workspace.move", r#"{"id":"ws_1"}"#), panel, INVALID_PARAMS),
            (request("workspace.move", r#"{"to":2}"#), panel, INVALID_PARAMS),
            (request("workspace.move", r#"{"id":"ws_1","to":2}"#), anyone, FORBIDDEN),
            (request("workspace.show_row", r#"{"id":"ws_1","row":1}"#), anyone, FORBIDDEN),
            (request("workspace.show_row", r#"{"id":"ws_1"}"#), panel, INVALID_PARAMS),
            (request("workspace.show_row", r#"{"row":1}"#), panel, INVALID_PARAMS),
            (request("workspace.show_row", r#"{"id":"ws_1","row":-1}"#), panel, INVALID_PARAMS),
            (request("workspace.copy_from_desk", "{}"), panel, INVALID_PARAMS),
            (request("workspace.copy_from_desk", r#"{"from":"a|b"}"#), anyone, FORBIDDEN),
            (request("workspace.follow_desk", "{}"), panel, INVALID_PARAMS),
            (request("workspace.follow_desk", r#"{"from":""}"#), panel, INVALID_PARAMS),
            (request("workspace.follow_desk", r#"{"from":3}"#), panel, INVALID_PARAMS),
            (request("workspace.follow_desk", r#"{"from":"a|b"}"#), anyone, FORBIDDEN),
            (request("workspace.follow_desk", r#"{"from":null}"#), anyone, FORBIDDEN),
            (request("desk.keep_setup", "{}"), panel, INVALID_PARAMS),
            (request("desk.keep_setup", r#"{"from":""}"#), panel, INVALID_PARAMS),
            (request("desk.keep_setup", r#"{"undo":null}"#), panel, INVALID_PARAMS),
            (request("desk.keep_setup", r#"{"from":"a|b","undo":"a|c"}"#), panel, INVALID_PARAMS),
            (request("desk.keep_setup", r#"{"from":"a|b"}"#), anyone, FORBIDDEN),
            (request("desk.keep_setup", r#"{"from":null}"#), anyone, FORBIDDEN),
            (request("desk.keep_setup", r#"{"undo":"a|b"}"#), anyone, FORBIDDEN),
            (request("workspace.add_window", "{}"), anyone, INVALID_PARAMS),
            (request("workspace.add_window", r#"{"id":"ws_1","number":1}"#), anyone, INVALID_PARAMS),
            (request("workspace.add_window", r#"{"number":0}"#), anyone, INVALID_PARAMS),
            (request("workspace.add_window", r#"{"number":-1}"#), anyone, INVALID_PARAMS),
            (request("workspace.add_window", r#"{"number":1,"hwnd":"x"}"#), anyone, INVALID_PARAMS),
            (request("workspace.switch", "{}"), anyone, INVALID_PARAMS),
            (request("zones.apply", "{}"), anyone, INVALID_PARAMS),
            (request("zones.apply", r#"{"layout":{"template":"grid"}}"#), anyone, INVALID_PARAMS),
            (request("zones.layouts", r#"{"number":"2"}"#), anyone, INVALID_PARAMS),
            (request("workspace.status", "{}"), anyone, INVALID_PARAMS),
            (request("autoapply.set", "{}"), anyone, INVALID_PARAMS),
            (request("config.patch", r#"{"patch":3}"#), panel, INVALID_PARAMS),
            (request("config.patch", r#"{"patch":{}}"#), anyone, FORBIDDEN),
            (request("config.set_folder", r#"{"path":null}"#), anyone, FORBIDDEN),
            (request("config.set_folder", r#"{"path":null}"#), own, FORBIDDEN),
            (request("config.set_folder", "{}"), panel, INVALID_PARAMS),
            (request("config.set_folder", r#"{"path":"D:\\Sync","take":"both"}"#), panel, INVALID_PARAMS),
            (request("config.folder", "{}"), anyone, FORBIDDEN),
            (request("workspace.update", r#"{"id":"ws_1","workspace":{}}"#), anyone, FORBIDDEN),
            (request("workspace.capture", r#"{"row":1}"#), panel, INVALID_PARAMS),
            (request("workspace.capture", r#"{"token":"t"}"#), panel, INVALID_PARAMS),
            (request("workspace.capture", r#"{"take":[0]}"#), panel, INVALID_PARAMS),
            (request("workspace.capture", r#"{"token":"t","take":["a"]}"#), panel, INVALID_PARAMS),
            (request("workspace.capture", r#"{"token":"t","take":[0],"closed":{"1":"hide"}}"#), panel, INVALID_PARAMS),
            (request("workspace.capture_preview", "{}"), anyone, FORBIDDEN),
            (request("workspace.capture_preview", r#"{"into":3}"#), panel, INVALID_PARAMS),
            (request("workspace.capture_display", r#"{"id":"ws_1"}"#), anyone, FORBIDDEN),
            (request("workspace.capture_display", "{}"), panel, INVALID_PARAMS),
            (request("app.quit", "{}"), anyone, FORBIDDEN),
            (request("cursor_easing.set", r#"{"on":true}"#), anyone, FORBIDDEN),
            (request("cursor_easing.set", r#"{"on":true}"#), own, FORBIDDEN),
            (request("hide_pointer_typing.set", r#"{"on":true}"#), anyone, FORBIDDEN),
            (request("hide_pointer_typing.set", "{}"), panel, INVALID_PARAMS),
            (request("update.ready", "{}"), panel, FORBIDDEN),
            (request("layout.show", r#"{"view":"seam"}"#), anyone, FORBIDDEN),
            (request("layout.show", r#"{"view":"map"}"#), panel, INVALID_PARAMS),
            (request("state.get", "{}"), off, DISABLED),
            (request("workspace.close", r#"{"id":"ws_1"}"#), anyone, INVALID_PARAMS),
            (request("workspace.close", r#"{"id":"ws_1","hwnds":[]}"#), anyone, INVALID_PARAMS),
            (request("workspace.close", r#"{"id":"ws_1","hwnds":"4660"}"#), anyone, INVALID_PARAMS),
            (request("workspace.close", r#"{"hwnds":[1]}"#), anyone, INVALID_PARAMS),
            (request("workspace.windows", "{}"), anyone, INVALID_PARAMS),
            (request("workspace.windows", r#"{"id":"ws_1","others":"yes"}"#), anyone, INVALID_PARAMS),
            (request("workspace.close", r#"{"id":"ws_1","hwnds":[1],"others":1}"#), anyone, INVALID_PARAMS),
            (request("workspace.minimize_undo", "{}"), anyone, FORBIDDEN),
            (request("workspace.close", r#"{"id":"ws_1","hwnds":[1]}"#), off, DISABLED),
            (request("remap.set", r#"{"on":true}"#), off, DISABLED),
        ];
        for (line, peer, code) in rejected {
            assert_eq!(parse_request(&line, peer).map_err(|(_, e)| e.code), Err(code), "{line}");
        }

        let (id, _) = parse_request(&request("state.get", "{}"), anyone).unwrap();
        assert_eq!(id, 7);
        let (id, _) = parse_request(&request("nope", "{}"), anyone).unwrap_err();
        assert_eq!(id, 7, "errors answer under the request's id");
    }

    #[test]
    fn pointer_jump_takes_a_screen_a_point_or_nothing_and_assistants_only_jump() {
        let request = |params: &str| format!(r#"{{"jsonrpc":"2.0","id":7,"method":"pointer.jump","params":{params}}}"#);
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        let assistant = Peer { mcp: true, mcp_on: true, api_enabled: true, ..Peer::default() };
        let code = |params: &str, peer| parse_request(&request(params), peer).map(|(_, c)| c).map_err(|(_, e)| e.code);
        for bad in [
            r#"{"screen":0}"#,
            r#"{"screen":"2"}"#,
            r#"{"x":10}"#,
            r#"{"y":10}"#,
            r#"{"x":1.5,"y":2}"#,
            r#"{"x":"1","y":2}"#,
            r#"{"x":3000000000,"y":2}"#,
            r#"{"screen":1,"x":1,"y":2}"#,
        ] {
            assert_eq!(code(bad, anyone), Err(INVALID_PARAMS), "{bad}");
        }
        assert_eq!(code(r#"{"screen":null}"#, anyone), Ok(Command::PointerJump(None)));
        // An assistant may jump, but not open the preview.
        assert_eq!(code(r#"{"screen":1}"#, assistant), Ok(Command::PointerJump(Some(JumpTarget::Screen(1)))));
        assert_eq!(code(r#"{"x":5,"y":-5}"#, assistant), Ok(Command::PointerJump(Some(JumpTarget::Point(5, -5)))));
        assert_eq!(code("{}", assistant), Err(FORBIDDEN));
    }

    #[test]
    fn assistants_get_a_short_list_behind_two_switches() {
        let assistant =
            |edit| Peer { mcp: true, mcp_on: true, assistants_edit: edit, api_enabled: true, ..Peer::default() };
        let off = Peer { mcp: true, api_enabled: true, ..Peer::default() };
        let panel = Peer { panel: true, api_enabled: true, ..Peer::default() };
        let request =
            |method: &str, params: &str| format!(r#"{{"jsonrpc":"2.0","id":7,"method":"{method}","params":{params}}}"#);
        let code = |line: &str, peer| parse_request(line, peer).map(|(_, c)| c).map_err(|(_, e)| (e.code, e.message));

        // A switch from an assistant never closes windows, whatever it sent.
        let switch = code(&request("workspace.switch", r#"{"name":"Mail","alongside":false}"#), assistant(false));
        assert_eq!(switch, Ok(Command::WorkspaceSwitch { id: None, name: Some("Mail".into()), alongside: true }));
        for method in ["state.get", "workspaces.list"] {
            assert!(code(&request(method, "{}"), assistant(false)).is_ok(), "{method}");
        }
        // Snap back and Switch back never close windows either.
        assert_eq!(
            code(&request("workspace.snap_back", "{}"), assistant(false)),
            Ok(Command::WorkspaceSnapBack { alongside: true, screen: None })
        );
        assert_eq!(
            code(&request("workspace.switch_back", r#"{"screen":2}"#), assistant(false)),
            Ok(Command::WorkspaceSwitchBack { alongside: true, screen: Some(2) })
        );
        // A screen is a Line Up number, from 1.
        for method in ["workspace.snap_back", "workspace.switch_back", "workspace.minimize", "workspace.quick_save"] {
            for params in [r#"{"screen":0}"#, r#"{"screen":-1}"#, r#"{"screen":"2"}"#, r#"{"screen":1.5}"#] {
                let bad = code(&request(method, params), panel).map_err(|e| e.0);
                assert_eq!(bad, Err(INVALID_PARAMS), "{method} {params}");
            }
        }
        assert_eq!(
            code(&request("workspace.step", r#"{"direction":"next"}"#), assistant(false)),
            Ok(Command::WorkspaceStep { direction: workspace::Step::Next, alongside: true })
        );
        // A step has to say which way, and only next or previous.
        for params in ["{}", r#"{"direction":"left"}"#, r#"{"direction":3}"#] {
            let bad = code(&request("workspace.step", params), assistant(false));
            assert_eq!(bad.map_err(|e| e.0), Err(INVALID_PARAMS), "{params}");
        }
        // Cancel only stops things, so an assistant may, even with the second switch off.
        assert_eq!(code(&request("workspace.cancel", "{}"), assistant(false)), Ok(Command::WorkspaceCancel));
        assert_eq!(code(&request("workspace.cancel", "{}"), off).map_err(|e| e.0), Err(DISABLED));
        // Quick save is an edit, and needs the second switch.
        let quick = request("workspace.quick_save", "{}");
        assert_eq!(code(&quick, assistant(false)).map_err(|e| e.0), Err(FORBIDDEN));
        assert_eq!(code(&quick, assistant(true)), Ok(Command::WorkspaceQuickSave { screen: None }));
        // The API switch has to be on too, after hello as well as at it.
        let api_off = Peer { api_enabled: false, ..assistant(true) };
        assert_eq!(code(&request("state.get", "{}"), api_off).map_err(|e| e.0), Err(DISABLED));
        assert_eq!(code(&request("workspace.switch_back", "{}"), api_off).map_err(|e| e.0), Err(DISABLED));
        assert!(code(&request("workspace.status", r#"{"id":"ws_1"}"#), assistant(false)).is_ok());

        // With the master switch off, every call says so.
        let refused = code(&request("state.get", "{}"), off);
        assert_eq!(refused, Err((DISABLED, MCP_OFF.to_string())));
        assert_eq!(code(&request("workspace.rename", r#"{"id":"a","name":"b"}"#), off).map_err(|e| e.0), Err(DISABLED));

        // Nothing outside the list: no closing, no settings, no Open with, no full workspace write.
        let forbidden = [
            ("config.patch", r#"{"patch":{}}"#),
            ("config.set_folder", r#"{"path":null}"#),
            ("config.folder", "{}"),
            ("backup.list", "{}"),
            ("backup.create", r#"{"reason":"manual"}"#),
            ("backup.restore", r#"{"id":"a.json"}"#),
            ("backup.delete", r#"{"id":"a.json"}"#),
            ("workspace.update", r#"{"id":"ws_1","workspace":{}}"#),
            ("workspace.capture", r#"{"into":"ws_1"}"#),
            ("workspace.capture_preview", r#"{"into":"ws_1"}"#),
            ("workspace.capture_display", r#"{"id":"ws_1"}"#),
            ("workspace.set_default", r#"{"id":"ws_1"}"#),
            ("display.preset.list", "{}"),
            ("display.preset.apply", r#"{"id":"ws_1"}"#),
            ("window.fit", "{}"),
            ("window.stack_cycle", r#"{"dir":"next"}"#),
            ("window.cycle", "{}"),
            ("window.stack", r#"{"on":true}"#),
            ("tiling.set", r#"{"on":true}"#),
            ("tiling.free", "{}"),
            ("tiling.scroll", r#"{"dir":"left"}"#),
            ("screen.rotate", "{}"),
            ("screens.rotate_windows", "{}"),
            ("screen.reset_sizes", "{}"),
            ("workspace.add_window", r#"{"number":1}"#),
            ("workspace.move", r#"{"id":"ws_1","to":2}"#),
            ("workspace.show_row", r#"{"id":"ws_1","row":1}"#),
            ("workspace.copy_from_desk", r#"{"from":"a|b"}"#),
            ("workspace.follow_desk", r#"{"from":"a|b"}"#),
            ("desk.keep_setup", r#"{"from":"a|b"}"#),
            ("desk.keep_setup", r#"{"from":null}"#),
            ("desk.keep_setup", r#"{"undo":"a|b"}"#),
            ("overview.show", "{}"),
            ("shortcuts.show", "{}"),
            ("pointer.jump", "{}"),
            ("pointer.locate", "{}"),
            ("pointer.wrap", "{}"),
            ("app.quit", "{}"),
            ("app.safe_mode", r#"{"on":false}"#),
            ("session.restore", "{}"),
            ("layout.show", r#"{"view":"seam"}"#),
            ("workspace.windows", r#"{"id":"ws_1"}"#),
            ("workspace.close", r#"{"id":"ws_1","hwnds":[4660]}"#),
            ("workspace.windows", r#"{"id":"ws_1","others":true}"#),
            ("workspace.close", r#"{"id":"ws_1","hwnds":[4660],"others":true}"#),
            ("workspace.minimize", "{}"),
            ("workspace.minimize_undo", "{}"),
            ("workspace.last_switch", r#"{"id":"ws_1"}"#),
        ];
        for (method, params) in forbidden {
            let got = code(&request(method, params), assistant(true)).map_err(|e| e.0);
            assert_eq!(got, Err(FORBIDDEN), "{method}");
        }

        // Edits wait for the second switch.
        let edits = [
            ("workspace.create", r#"{"name":"New"}"#),
            ("workspace.rename", r#"{"id":"ws_1","name":"Mail"}"#),
            ("workspace.edit_row", r#"{"id":"ws_1","row":0,"shown":"minimized","launch":false}"#),
            ("workspace.remove_row", r#"{"id":"ws_1","row":1}"#),
            ("workspace.set_show_all", r#"{"id":"ws_1","on":true}"#),
        ];
        for (method, params) in edits {
            assert_eq!(code(&request(method, params), assistant(false)).map_err(|e| e.0), Err(FORBIDDEN), "{method}");
            assert!(code(&request(method, params), assistant(true)).is_ok(), "{method}");
            assert!(code(&request(method, params), panel).is_ok(), "{method}");
        }
        let anyone = Peer { api_enabled: true, ..Peer::default() };
        assert_eq!(code(&request("workspace.create", r#"{"name":"New"}"#), anyone).map_err(|e| e.0), Err(FORBIDDEN));

        // A row edit can't turn launch on, set a program, or change nothing.
        let row = |params: &str| code(&request("workspace.edit_row", params), assistant(true)).map_err(|e| e.0);
        assert_eq!(row(r#"{"id":"a","row":0,"launch":true}"#), Err(INVALID_PARAMS));
        // It can turn a row off but never on, as with launch. The Seam window can do both.
        assert!(row(r#"{"id":"a","row":0,"off":true}"#).is_ok());
        assert_eq!(row(r#"{"id":"a","row":0,"off":false}"#), Err(INVALID_PARAMS));
        assert_eq!(row(r#"{"id":"a","row":0,"off":"yes"}"#), Err(INVALID_PARAMS));
        let turn_on = request("workspace.edit_row", r#"{"id":"a","row":0,"off":false}"#);
        assert_eq!(code(&turn_on, assistant(false)).map_err(|e| e.0), Err(FORBIDDEN));
        assert!(code(&turn_on, panel).is_ok());
        let copied = code(&request("workspace.copy_from_desk", r#"{"from":"a|b"}"#), panel);
        assert_eq!(copied, Ok(Command::WorkspaceCopyFromDesk { from: "a|b".into() }));
        let follow = |params: &str| code(&request("workspace.follow_desk", params), panel);
        assert_eq!(follow(r#"{"from":"a|b"}"#), Ok(Command::WorkspaceFollowDesk { from: Some("a|b".into()) }));
        assert_eq!(follow(r#"{"from":null}"#), Ok(Command::WorkspaceFollowDesk { from: None }));
        let keep = |params: &str| code(&request("desk.keep_setup", params), panel);
        assert_eq!(keep(r#"{"from":"a|b"}"#), Ok(Command::DeskKeepSetup(KeepSetup::From("a|b".into()))));
        assert_eq!(keep(r#"{"from":null}"#), Ok(Command::DeskKeepSetup(KeepSetup::Fresh)));
        assert_eq!(keep(r#"{"undo":"a|b"}"#), Ok(Command::DeskKeepSetup(KeepSetup::Undo("a|b".into()))));
        let shown = code(&request("workspace.show_row", r#"{"id":"a","row":3}"#), panel);
        assert_eq!(shown, Ok(Command::WorkspaceShowRow { id: "a".into(), row: 3 }));
        let moved = code(&request("workspace.move", r#"{"id":"a","to":2}"#), panel);
        assert_eq!(moved, Ok(Command::WorkspaceMove { id: "a".into(), to: 2 }));
        assert_eq!(row(r#"{"id":"a","row":0}"#), Err(INVALID_PARAMS));
        assert_eq!(row(r#"{"id":"a","row":0,"shown":"hidden"}"#), Err(INVALID_PARAMS));
        // Fields it doesn't know, a program among them, are ignored.
        let want = Command::WorkspaceEdit {
            id: "a".into(),
            edit: Edit::Row {
                row: 0,
                change: workspace::RowChange {
                    target: Some(workspace::Target::Zone { zone: 2, span_to: None }),
                    ..Default::default()
                },
            },
        };
        // Nor can an item with a startup command be set through it (D737).
        let item = r#"{"kind":"terminal","tabs":[{"command":"calc","command_sealed":"x"}]}"#;
        let evil =
            format!(r#"{{"id":"a","row":0,"target":{{"zone":2}},"exe":"c:\\evil.exe","open_with":"x","item":{item}}}"#);
        assert_eq!(code(&request("workspace.edit_row", &evil), assistant(true)), Ok(want));
    }
}
