//! The tests for the config file.

use super::*;
use crate::desk::{Mon, note_active};
use crate::geom::Rect;
use serde_json::json;

#[test]
fn sign_in_migrates_once_and_patches_merge() {
    let mut config = Config { restore_session: true, ..Config::default() };
    config.desks.insert("a".into(), Desk::default());
    config.migrate_sign_in();
    assert!(config.keeps_session("a"));
    // A desk seen later starts at Nothing, and a second migration leaves the first alone.
    config.desks.insert("b".into(), Desk::default());
    config.migrate_sign_in();
    assert!(!config.keeps_session("b"));
    // A partial patch keeps the mode, and the old switch states every desk's mode.
    let asked = config.patched(&json!({ "desks": { "a": { "sign_in": { "ask": false } } } })).unwrap();
    assert!(asked.keeps_session("a") && !asked.desks["a"].choice().ask);
    let off = config.patched(&json!({ "restore_session": false })).unwrap();
    assert!(!off.keeps_session("a") && !off.restore_session);
}

#[test]
fn margins_are_per_screen_and_an_older_desk_has_none() {
    let desk: Desk = serde_json::from_value(json!({ "name": "d" })).unwrap();
    assert!(desk.margins.is_empty());
    assert!(!serde_json::to_string(&desk).unwrap().contains("margins"));
    let mut config = Config::default();
    config.desks.insert("a".into(), desk);
    let patched = config.patched(&json!({ "desks": { "a": { "margins": { "m1": { "top": 12, "left": 4 } } } } }));
    let m = patched.unwrap().desks["a"].margins["m1"];
    assert_eq!(m.sides(), [12, 0, 0, 4]);
}

fn border(a: &str, b: &str, side: Side, s: f64, o: f64) -> SavedBorder {
    SavedBorder { a: a.into(), b: b.into(), side, map: EdgeMap { s, o }, glued: false, not_on_desk: false }
}

fn mon(name: &str) -> Mon {
    Mon {
        id: name.into(),
        gdi: String::new(),
        name: name.into(),
        named: true,
        rect: Rect { left: 0, top: 0, right: 1, bottom: 1 },
        raw_dpi: 96.0,
        primary: false,
    }
}

#[test]
fn signature_is_order_independent() {
    assert_eq!(signature(["b", "a"].into_iter()), signature(["a", "b"].into_iter()));
}

#[test]
fn an_older_file_has_no_stack_keys_and_an_older_state_no_stacks() {
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"line_up": "Ctrl+Alt+L"}}"#).unwrap();
    assert_eq!((c.hotkeys.stack_next, c.hotkeys.stack_prev), (None, None));
    let s: crate::state::State = serde_json::from_str(r#"{"seam_version": "0.8.0"}"#).unwrap();
    assert!(s.stacks.is_empty());
    let one = crate::state::StackRef { screen: 1, zone: 2, span_to: None, windows: vec![5, 6], top: 6 };
    assert!(serde_json::to_value(&one).unwrap().get("span_to").is_none());
}

#[test]
fn an_older_file_tiles_nothing_and_an_empty_tiling_isnt_written() {
    let c: Config = serde_json::from_str(r#"{"desks": {"d": {"name": "Desk"}}}"#).unwrap();
    assert!(c.desks["d"].tiling.is_empty());
    assert_eq!((c.hotkeys.float_tile, c.hotkeys.free_tiling, c.hotkeys.overview), (None, None, None));
    assert_eq!((c.hotkeys.next_layout, c.hotkeys.fill_screen), (None, None));
    assert!(serde_json::to_value(&c.desks["d"]).unwrap().get("tiling").is_none());
    let on: Desk = serde_json::from_str(r#"{"tiling": {"screen-a": {"desktops": ["x"]}}}"#).unwrap();
    let screen = &on.tiling["screen-a"];
    assert_eq!(screen.family, crate::tiling::Family::Smart);
    assert!(screen.on("x") && !screen.on("y"));
}

#[test]
fn scrolling_is_saved_so_an_older_seam_reads_smart() {
    let scrolling = TileScreen { family: crate::tiling::Family::Scrolling, desktops: vec!["x".into()] };
    let saved = serde_json::to_value(&scrolling).unwrap();
    assert_eq!((saved["family"].as_str(), saved["scrolling"].as_bool()), (Some("smart"), Some(true)));
    let back: TileScreen = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back, scrolling);
    // An older Seam's own type, which ignores the field it doesn't know.
    #[derive(serde::Deserialize)]
    struct Older {
        family: String,
    }
    let older: Older = serde_json::from_value(saved).unwrap();
    assert_eq!(older.family, "smart");
    // So are the families added later, as the nearest one it knows.
    use crate::tiling::Family;
    for (family, older) in [(Family::Rows, "columns"), (Family::ThreeColumns, "main_stack")] {
        let screen = TileScreen { family, desktops: vec!["x".into()] };
        let saved = serde_json::to_value(&screen).unwrap();
        assert_eq!((saved["family"].as_str(), saved[family.name()].as_bool()), (Some(older), Some(true)));
        assert_eq!(serde_json::from_value::<TileScreen>(saved).unwrap(), screen);
    }
    // Another family writes no `scrolling`, and the keys and hooks of Scrolling are unset in an older file.
    let grid = TileScreen { family: crate::tiling::Family::Grid, desktops: Vec::new() };
    assert!(serde_json::to_value(&grid).unwrap().get("scrolling").is_none());
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    let keys = &c.hotkeys;
    assert!(
        [&keys.scroll_left, &keys.scroll_right, &keys.column_left, &keys.column_right, &keys.column_width]
            .iter()
            .all(|k| k.is_none())
    );
}

#[test]
fn old_files_get_defaults() {
    let c: Config = serde_json::from_str("{}").unwrap();
    assert!(c.enabled && c.align_arrangement && c.desks.is_empty());
}

#[test]
fn roundtrip() {
    let mut c = Config::default();
    let borders = vec![border("x", "y", Side::Right, 0.66, 12.0)];
    c.desks.insert("x|y".into(), Desk { borders, ..Desk::default() });
    let s = serde_json::to_string(&c).unwrap();
    let back: Config = serde_json::from_str(&s).unwrap();
    assert_eq!(back.desks, c.desks);
}

#[test]
fn only_a_glued_border_writes_the_flag() {
    let plain = serde_json::to_value(border("x", "y", Side::Right, 1.0, 0.0)).unwrap();
    assert!(plain.get("glued").is_none());
    let glued = SavedBorder { glued: true, ..border("x", "y", Side::Right, 1.0, 0.0) };
    let json = serde_json::to_string(&glued).unwrap();
    assert_eq!(serde_json::from_str::<SavedBorder>(&json).unwrap(), glued);
}

/// A private empty directory holding `config.json` with the given bytes.
fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("seam-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("config.json");
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn partial_files_keep_their_values_and_default_the_rest() {
    let c: Config = serde_json::from_str(r#"{"enabled": false}"#).unwrap();
    assert!(!c.enabled && c.align_arrangement && c.seen.is_empty());
    let c: Config = serde_json::from_str(r#"{"seen": ["x"], "from_the_future": 3}"#).unwrap();
    assert!(c.enabled && c.seen == ["x"]);
}

#[test]
fn missing_file_gives_defaults() {
    let p = std::env::temp_dir().join("seam-test-no-such-dir").join("config.json");
    let c = Config::load_from(&p);
    assert!(c.enabled && c.desks.is_empty());
}

#[test]
fn corrupt_files_fall_back_to_defaults() {
    let cases: [(&str, &[u8]); 6] = [
        ("empty", b""),
        ("garbage", b"not json at all"),
        ("truncated", br#"{"enabled": false, "lay"#),
        ("not-utf8", &[0xff, 0xfe, 0x00, 0x7b]),
        ("a-list", b"[1, 2]"),
        ("a-string", br#""config""#),
    ];
    for (name, bytes) in cases {
        let p = scratch(name, bytes);
        let c = Config::load_from(&p);
        assert!(c.enabled && c.align_arrangement && c.desks.is_empty(), "{name}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}

/// The names of the backups next to `p`, of one reason.
fn backups_of(p: &Path, reason: &str) -> Vec<String> {
    let dir = p.with_file_name(backup::DIR);
    let names = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<String> = names
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.trim_end_matches(".json").split('_').nth(2) == Some(reason))
        .collect();
    found.sort();
    found
}

/// The one `config` a reason's backups next to `p` hold.
fn backed_up(p: &Path, reason: &str) -> serde_json::Value {
    backed_up_file(p, reason)["config"].clone()
}

/// The one backup file of a reason next to `p`.
fn backed_up_file(p: &Path, reason: &str) -> serde_json::Value {
    let names = backups_of(p, reason);
    assert_eq!(names.len(), 1, "{names:?}");
    let file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(p.with_file_name(backup::DIR).join(&names[0])).unwrap()).unwrap();
    assert_eq!((file["seam_backup"].as_u64(), file["reason"].as_str()), (Some(1), Some(reason)));
    file
}

#[test]
fn a_value_of_the_wrong_type_drops_only_that_value() {
    let p = scratch("wrong-type", br#"{"version": 2, "enabled": "yes", "lineup_measure": true}"#);
    let c = Config::load_from(&p);
    assert!(c.enabled && c.lineup_measure);
    // A bad border goes, and the rest of the file stays.
    let file = br#"{"enabled": false, "layouts": {"k": [{"a": "x", "b": "y", "side": "Up", "map": {"s": 1, "o": 0}}, {"a": "x", "b": "z", "side": "Left", "map": {"s": 1, "o": 0}}]}}"#;
    std::fs::write(&p, file).unwrap();
    let c = Config::load_from(&p);
    assert!(!c.enabled);
    assert_eq!(c.desks["k"].borders.len(), 1);
    assert_eq!(c.desks["k"].borders[0].b, "z");
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

// 0.10.2 met `"tray_click": "quick_panel"` from 0.11 and reset every setting (the 2026-12-08 wipe).
#[test]
fn an_unknown_enum_variant_keeps_every_other_field() {
    let file = json!({
        "version": CURRENT_VERSION,
        "setup_done": true,
        "enabled": false,
        "tray_click": "something_new",
        "hotkeys": { "line_up": "Ctrl+Alt+L" },
        "zones": { "gap": 12 },
        "config_folder": "D:\\Sync",
        "seen": ["a|b"],
        "desks": { "a|b": { "name": "Home", "workspaces": [{ "id": "w1", "name": "Work", "windows": [] }] } }
    });
    let p = scratch("unknown-variant", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    assert_eq!(c.tray_click, TrayClick::Open);
    assert!(c.setup_done && !c.enabled);
    assert_eq!(c.hotkeys.line_up.as_deref(), Some("Ctrl+Alt+L"));
    assert_eq!(c.zones.gap, 12);
    assert_eq!(c.config_folder.as_deref(), Some(r"D:\Sync"));
    assert_eq!(c.seen, ["a|b"]);
    assert_eq!(c.desks["a|b"].name, "Home");
    assert_eq!(c.desks["a|b"].workspaces.len(), 1);
    // The file is left alone, and kept as it was, so the next save loses nothing for good.
    assert!(p.exists() && !p.with_extension("json.corrupt").exists());
    assert_eq!(backed_up(&p, "unreadable"), file);
    // Loading the same file again keeps no second copy.
    Config::load_from(&p);
    assert_eq!(backups_of(&p, "unreadable").len(), 1);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_bad_workspace_entry_keeps_the_other_workspaces_and_desks() {
    let workspaces = json!([
        { "id": "w1", "name": "One", "windows": [] },
        { "id": "w2", "name": "From a newer Seam", "windows": [{ "exe": "x.exe", "zone": { "kind": "new" } }] },
        { "id": "w3", "name": "Three", "windows": [] }
    ]);
    let file = json!({
        "version": CURRENT_VERSION,
        "desks": {
            "a": {
                "name": "Bad",
                "workspaces": workspaces,
                "sign_in": { "mode": "something_new", "ask": true },
                "tiling": {
                    "mon-1": { "family": "spiral_from_the_future", "desktops": ["d1"] },
                    "mon-2": { "family": "grid", "desktops": ["d2"] }
                },
                "screen_gap_mm": 5
            },
            "b": { "name": "Good", "workspaces": [{ "id": "w4", "name": "Four", "windows": [] }] }
        }
    });
    let p = scratch("bad-desk", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    let desk = &c.desks["a"];
    assert_eq!(desk.name, "Bad");
    assert_eq!(desk.workspaces, workspaces.as_array().unwrap().clone());
    assert_eq!(desk.screen_gap_mm, 5);
    // Only the value this build can't read goes.
    let sign_in = desk.sign_in.clone().unwrap();
    assert!(sign_in.ask && sign_in.mode == SignInMode::Nothing);
    // A screen's tiling with a family this build doesn't know keeps its desktops.
    let tiles = |screen: &str| (desk.tiling[screen].family, desk.tiling[screen].desktops.clone());
    assert_eq!(tiles("mon-1"), (crate::tiling::Family::Smart, vec!["d1".to_string()]));
    assert_eq!(tiles("mon-2"), (crate::tiling::Family::Grid, vec!["d2".to_string()]));
    assert_eq!(c.desks["b"].workspaces.len(), 1);
}

#[test]
fn a_newer_version_loads_and_is_backed_up() {
    let file = json!({ "version": CURRENT_VERSION + 1, "enabled": false, "a_new_setting": { "x": 1 } });
    let p = scratch("newer", file.to_string().as_bytes());
    let loaded = Config::load_noted(&p);
    assert!(!loaded.config.enabled && !loaded.hold_saves);
    assert_eq!(loaded.config.version, CURRENT_VERSION + 1);
    assert!(loaded.notes.iter().any(|n| n.contains("newer Seam")), "{:?}", loaded.notes);
    assert!(loaded.notes.iter().any(|n| n.contains("a_new_setting")), "{:?}", loaded.notes);
    assert_eq!(backed_up(&p, "unreadable"), file);
    assert!(p.exists());
    // Once this Seam has saved it, the file loses nothing more, so it isn't kept again.
    loaded.config.save_to(&p).unwrap();
    let again = Config::load_noted(&p);
    assert!(again.notes.iter().any(|n| n.contains("newer Seam")), "{:?}", again.notes);
    assert_eq!(backups_of(&p, "unreadable").len(), 1);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

// 0.11 adds settings without changing `version`: 0.10.2 parses such a file whole, and its next save
// would drop them with no copy kept.
#[test]
fn a_setting_this_version_doesnt_know_is_kept_in_a_backup() {
    let file = json!({
        "version": CURRENT_VERSION,
        "enabled": false,
        "a_new_setting": true,
        "desks": { "a": { "name": "Home", "a_new_desk_setting": 1 } },
        "screens": { "s": { "a_new_screen_setting": 2 } },
        "hotkeys": { "a_new_shortcut": "Ctrl+Alt+N" }
    });
    let p = scratch("unknown-keys", file.to_string().as_bytes());
    let loaded = Config::load_noted(&p);
    assert!(!loaded.config.enabled);
    for key in ["a_new_setting", "desks.a.a_new_desk_setting", "screens.s.a_new_screen_setting"] {
        assert!(loaded.notes.iter().any(|n| n.contains(key)), "{key}: {:?}", loaded.notes);
    }
    // Deeper than a desk or a screen isn't looked at.
    assert!(!loaded.notes.iter().any(|n| n.contains("a_new_shortcut")), "{:?}", loaded.notes);
    assert_eq!(backed_up(&p, "unreadable"), file);
    // A file this version wrote itself has nothing to keep.
    std::fs::remove_dir_all(p.with_file_name(backup::DIR)).unwrap();
    Config::default().save_to(&p).unwrap();
    assert!(Config::load_noted(&p).notes.is_empty());
    assert!(backups_of(&p, "unreadable").is_empty());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_file_that_didnt_load_is_kept_beside_it_when_the_backups_folder_cant_be_written() {
    let file = br#"{"version": 2, "tray_click": "something_new", "enabled": false}"#;
    let p = scratch("no-backups", file);
    // A file where the folder should be.
    std::fs::write(p.with_file_name(backup::DIR), b"").unwrap();
    let loaded = Config::load_noted(&p);
    assert!(!loaded.config.enabled && !loaded.hold_saves);
    assert_eq!(std::fs::read(p.with_extension("json.unreadable")).unwrap(), file);
    // A second time takes the next name and leaves the first copy as it was.
    let loaded = Config::load_noted(&p);
    assert!(!loaded.hold_saves);
    assert_eq!(std::fs::read(p.with_extension("json.unreadable.2")).unwrap(), file);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn saves_are_held_when_no_copy_of_a_file_that_didnt_load_can_be_kept() {
    let p = scratch("no-copy", br#"{"version": 2, "tray_click": "something_new"}"#);
    std::fs::write(p.with_file_name(backup::DIR), b"").unwrap();
    // All ten names beside it are taken.
    std::fs::write(p.with_extension("json.unreadable"), b"older").unwrap();
    for n in 2..=10 {
        std::fs::write(p.with_extension(format!("json.unreadable.{n}")), b"older").unwrap();
    }
    let loaded = Config::load_noted(&p);
    assert!(loaded.hold_saves && store::is_held(&p));
    assert!(loaded.notes.iter().any(|n| n.contains("nothing is saved")), "{:?}", loaded.notes);
    assert_eq!(std::fs::read(p.with_extension("json.unreadable")).unwrap(), b"older");
    assert!(!p.with_extension("json.unreadable.11").exists());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

/// A config.json that didn't load, with no backups folder and no free name beside it: saves are held.
fn held_file(name: &str) -> (PathBuf, Vec<u8>) {
    let bytes = br#"{"version": 2, "tray_click": "something_new", "enabled": false}"#.to_vec();
    let p = scratch(name, &bytes);
    std::fs::write(p.with_file_name(backup::DIR), b"").unwrap();
    std::fs::write(p.with_extension("json.unreadable"), b"older").unwrap();
    for n in 2..=10 {
        std::fs::write(p.with_extension(format!("json.unreadable.{n}")), b"older").unwrap();
    }
    assert!(Config::load_noted(&p).hold_saves);
    (p, bytes)
}

#[test]
fn a_held_save_writes_nothing_and_doesnt_push() {
    let (p, bytes) = held_file("held-save");
    assert!(Config::default().save_to(&p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    let (daily, pushed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let turn = Config::default().save_turn_at(&p, || daily.set(true), |_| pushed.set(true));
    assert!(turn == store::Turn::Held && !daily.get() && !pushed.get());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    assert!(store::is_held(&p));
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_held_save_goes_on_once_a_copy_can_be_kept() {
    let (p, bytes) = held_file("held-retry");
    // The backups folder can be written again.
    std::fs::remove_file(p.with_file_name(backup::DIR)).unwrap();
    let (daily, pushed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let next = Config { lineup_measure: true, ..Config::default() };
    let turn = next.save_turn_at(&p, || daily.set(true), |saved| pushed.set(saved.lineup_measure));
    assert_eq!(turn, store::Turn::Saved);
    assert!(daily.get() && pushed.get() && !store::is_held(&p));
    // The file as it was is in the backup, and the save went through.
    let kept: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(backed_up(&p, "unreadable"), kept);
    assert!(Config::load_from(&p).lineup_measure);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

// The check for keys a newer Seam added reads the field names from serde. A config with optional
// fields set in every part has to come back with none of its keys taken for a newer Seam's.
#[test]
fn a_config_with_every_part_set_has_no_unknown_keys() {
    use crate::config::{ScreenInUse, Wallpaper, WallpaperSet};
    let picture = Wallpaper { path: r"C:\a.png".into(), fit: Fit::Fit };
    let pictures = WallpaperSet { screens: BTreeMap::from([("m".into(), picture.clone())]), span: Some(picture) };
    let desk = Desk {
        name: "Home".into(),
        last_seen: 1,
        borders: vec![border("m", "n", Side::Right, 1.0, 0.0)],
        lined_up_at: Some(1),
        zones: BTreeMap::from([("m".into(), json!({ "id": "two" }))]),
        workspaces: vec![json!({ "id": "w", "name": "Work", "windows": [] })],
        workspaces_from: Some("other".into()),
        last_session: Some(json!({ "id": "s", "windows": [] })),
        sign_in: Some(SignIn { mode: SignInMode::Workspace, workspace: Some("w".into()), ask: false }),
        active_workspace: Some("w".into()),
        previous_workspace: Some("v".into()),
        default_workspace: Some("w".into()),
        tiling: BTreeMap::from([(
            "m".into(),
            TileScreen { family: crate::tiling::Family::Scrolling, desktops: vec!["d".into()] },
        )]),
        margins: BTreeMap::from([("m".into(), crate::margins::Margins { top: 1, right: 2, bottom: 3, left: 4 })]),
        screens: vec![DeskScreen {
            id: "m".into(),
            number: 1,
            name: "Screen".into(),
            rect: [0, 0, 10, 10],
            primary: true,
            mm: Some([0.0, 0.0, 600.0, 340.0]),
        }],
        screen_in_use: BTreeMap::from([(
            "m".into(),
            ScreenInUse { workspace: Some("w".into()), previous: Some("v".into()) },
        )]),
        wallpaper: pictures.clone(),
        workspace_wallpapers: BTreeMap::from([("w".into(), pictures)]),
        screen_gap_mm: 5,
        display_presets: vec![crate::workspace::preset::DisplayPreset {
            id: "ws_1".into(),
            name: "Night".into(),
            ..Default::default()
        }],
    };
    let screen = ScreenPrefs {
        blocked: true,
        brightness_code: Some(0x10),
        inputs: Some((15, 17)),
        input_hotkey: Some("Ctrl+Alt+I".into()),
        quick_codes: vec![0x12],
        extra_codes: vec![0x13],
        ..ScreenPrefs::default()
    };
    let config = Config {
        setup_done: true,
        tray_click: TrayClick::QuickPanel,
        workspaces_update_closed: Some(ClosedApps::TurnOff),
        workspaces_offer_restore: true,
        workspaces_switch_label: false,
        wallpapers_enabled: true,
        custom_layouts: vec![json!({ "id": "l", "name": "Mine" })],
        app_rules: vec![json!({ "exe": "x.exe" })],
        restore_apps_saved: Some(1),
        brightness_schedule: crate::display::Schedule { on: true, smooth: true, ..Default::default() },
        screens: BTreeMap::from([("s".into(), screen)]),
        desks: BTreeMap::from([("m|n".into(), desk)]),
        seen: vec!["m|n".into()],
        config_folder: Some(r"D:\Sync".into()),
        ..Config::default()
    };
    let file = serde_json::to_value(&config).unwrap();
    // The parts really are in the file.
    assert!(file["desks"]["m|n"].as_object().unwrap().len() >= 19, "{file}");
    assert!(file["screens"]["s"].as_object().unwrap().len() >= 6, "{file}");
    let p = scratch("every-part", file.to_string().as_bytes());
    let loaded = Config::load_noted(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
}

#[test]
fn a_whole_desk_or_screen_that_cant_be_read_goes_and_the_others_stay() {
    let file = json!({
        "version": CURRENT_VERSION,
        "desks": {
            "bad": "a desk from nowhere",
            "also-bad": { "name": "Bad", "borders": [{ "a": "x", "side": "Up" }] },
            "good": { "name": "Good" }
        },
        "screens": { "s1": 5, "s2": { "blocked": true } }
    });
    let p = scratch("bad-entries", file.to_string().as_bytes());
    let loaded = Config::load_noted(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    let c = loaded.config;
    assert!(!c.desks.contains_key("bad"));
    assert!(c.desks["also-bad"].borders.is_empty() && c.desks["also-bad"].name == "Bad");
    assert_eq!(c.desks["good"].name, "Good");
    assert!(!c.screens.contains_key("s1") && c.screens.contains_key("s2"));
    for path in ["desks.bad", "desks.also-bad.borders[0]", "screens.s1"] {
        assert!(loaded.notes.iter().any(|n| n.contains(path)), "{path}: {:?}", loaded.notes);
    }
}

#[test]
fn a_file_set_aside_keeps_its_settings_folder() {
    // A file can only fail even the lenient read when it isn't an object, so this one is handed over.
    let bytes = br#"{"config_folder": "D:\\Sync", "enabled": false}"#;
    let p = scratch("set-aside", bytes);
    let loaded = Config::set_aside(&p, bytes, "it can't be read");
    assert_eq!(loaded.config.config_folder.as_deref(), Some(r"D:\Sync"));
    assert!(loaded.config.enabled && !loaded.hold_saves);
    assert_eq!(std::fs::read(p.with_extension("json.corrupt")).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn an_older_version_is_backed_up_before_it_moves_forward() {
    let p = scratch("schema", V1.as_bytes());
    let c = Config::load_from(&p);
    assert_eq!(c.version, CURRENT_VERSION);
    let original: serde_json::Value = serde_json::from_str(V1).unwrap();
    assert_eq!(backed_up(&p, "schema"), original);
    assert!(p.with_file_name("config.v1.json.bak").exists());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn non_json_is_set_aside_and_kept_in_a_backup() {
    let bytes: &[u8] = &[0xff, 0xfe, 0x00, 0x7b];
    let p = scratch("non-json", bytes);
    let loaded = Config::load_noted(&p);
    assert!(loaded.config.enabled && loaded.config.desks.is_empty());
    assert!(!p.exists() && p.with_extension("json.corrupt").exists());
    assert!(loaded.notes.iter().any(|n| n.contains("set aside")), "{:?}", loaded.notes);
    // Every byte is kept, not only the ones that are text.
    let file = backed_up_file(&p, "unreadable");
    assert_eq!((file["config"].clone(), file["original"].clone()), (json!(null), json!("//4Aew==")));
    // Another file that isn't JSON is set aside beside the first, never over it.
    std::fs::write(&p, b"also not json").unwrap();
    Config::load_noted(&p);
    assert_eq!(std::fs::read(p.with_extension("json.corrupt")).unwrap(), bytes);
    assert_eq!(std::fs::read(p.with_extension("json.corrupt.2")).unwrap(), b"also not json");
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn the_read_only_load_never_touches_the_file() {
    let cases: [(&str, Vec<u8>); 4] = [
        ("ro-unknown", br#"{"version": 2, "tray_click": "something_new", "updates": {"prerelease": true}}"#.to_vec()),
        ("ro-newer", json!({ "version": CURRENT_VERSION + 1, "updates": { "prerelease": true } }).to_string().into()),
        ("ro-older", V1.as_bytes().to_vec()),
        ("ro-garbage", b"not json at all".to_vec()),
    ];
    for (name, bytes) in cases {
        let p = scratch(name, &bytes);
        let c = Config::read_only_from(&p);
        if name != "ro-garbage" && name != "ro-older" {
            assert!(c.updates.prerelease, "{name}");
        }
        let dir = p.parent().unwrap();
        let files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(files, ["config.json"], "{name}");
        assert_eq!(std::fs::read(&p).unwrap(), bytes, "{name}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn save_then_load_on_disk() {
    let p = scratch("save", b"");
    let mut c = Config { enabled: false, ..Config::default() };
    c.seen.push("sig".into());
    c.save_to(&p).unwrap();
    let back = Config::load_from(&p);
    assert!(!back.enabled && back.seen == ["sig"]);
    assert!(!p.with_extension("json.tmp").exists());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn changing_one_field_keeps_saved_layouts() {
    let p = scratch("edit", br#"{"layouts": {"desk": []}, "seen": ["desk"]}"#);
    let mut c = Config::load_from(&p);
    c.enabled = false;
    c.save_to(&p).unwrap();
    let back = Config::load_from(&p);
    assert!(!back.enabled && back.desks.contains_key("desk") && back.seen == ["desk"]);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

const V1: &str = r#"{
  "enabled": true,
  "align_arrangement": true,
  "layouts": {
    "A|B|C|D": [
      { "a": "B", "b": "A", "side": "Bottom", "map": { "s": 1.2844, "o": 64.0 } },
      { "a": "A", "b": "D", "side": "Right", "map": { "s": 0.7807, "o": 212.0 } }
    ]
  },
  "seen": ["A|B|C|D", "E"]
}"#;

#[test]
fn a_v1_file_becomes_v2_without_losing_anything() {
    let p = scratch("migrate", V1.as_bytes());
    let backup = p.with_file_name("config.v1.json.bak");
    let c = Config::load_from(&p);

    assert_eq!(c.version, 2);
    assert_eq!(c.tray_click, TrayClick::LineUp);
    assert_eq!(c.seen, ["A|B|C|D", "E"]);
    let desk = &c.desks["A|B|C|D"];
    assert_eq!(desk.name, "Desk with 4 screens");
    assert_eq!(desk.last_seen, 0);
    assert_eq!(desk.lined_up_at, None);
    assert_eq!(desk.borders.len(), 2);
    assert_eq!(desk.borders[0], border("B", "A", Side::Bottom, 1.2844, 64.0));
    assert_eq!(desk.borders[1], border("A", "D", Side::Right, 0.7807, 212.0));

    // The first save writes v2 only, and the original stays in the backup.
    c.save_to(&p).unwrap();
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), V1);
    let saved = std::fs::read_to_string(&p).unwrap();
    assert!(!saved.contains("layouts"), "{saved}");
    let back = Config::load_from(&p);
    assert_eq!((back.version, back.tray_click), (2, TrayClick::LineUp));
    assert_eq!(back.desks, c.desks);
    assert!(!saved.contains("lined_up_at"), "{saved}");

    // Connecting the desk names it, and a name the user chose stays.
    let mons: Vec<Mon> = ["PG32UCDM", "LG HDR QHD", "HDMI panel", "U3477"].map(mon).into();
    let mut named = back;
    note_active(&mut named, "A|B|C|D", &mons, 1793890000);
    assert_eq!(named.desks["A|B|C|D"].name, "PG32UCDM + 3 more");
    assert_eq!(named.desks["A|B|C|D"].last_seen, 1793890000);
    named.desks.get_mut("A|B|C|D").unwrap().name = "Home desk".into();
    note_active(&mut named, "A|B|C|D", &mons, 1793890001);
    assert_eq!(named.desks["A|B|C|D"].name, "Home desk");

    // A later v1 file must not replace the first backup.
    std::fs::write(&p, r#"{"enabled": false}"#).unwrap();
    Config::load_from(&p);
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), V1);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_corrupt_file_is_not_destroyed_by_the_next_save() {
    let original = br#"{"layouts": {"my-desk": [ damaged"#;
    let p = scratch("keep", original);
    Config::load_from(&p).save_to(&p).unwrap();
    let dir = p.parent().unwrap();
    let kept = std::fs::read_dir(dir).unwrap().any(|e| std::fs::read(e.unwrap().path()).is_ok_and(|b| b == original));
    let _ = std::fs::remove_dir_all(dir);
    assert!(kept, "the only copy of the saved layouts is gone");
}

// What I typed in "Open with" stays on this PC: an imported file never brings it, and
// a client that is not the panel never reads it.
#[test]
fn open_with_is_dropped_on_import_and_hidden_from_other_clients() {
    let row = json!({ "exe": r"C:\a.exe", "open_with": r"C:\x", "place": { "folder": r"C:\y" } });
    let desk = json!({ "workspaces": [{ "id": "w", "windows": [row] }] });
    let file = json!({ "version": CURRENT_VERSION, "desks": { "a": desk } });
    let imported = Config::from_import(file.to_string().as_bytes()).unwrap();
    let desk = &imported.desks["a"];
    assert!(desk.workspaces[0]["windows"][0].get("open_with").is_none());

    let config = json!({ "desks": { "a": { "workspaces": [{ "id": "w", "windows": [{ "exe": r"C:\a.exe", "open_with": r"C:\x" }] }] } } });
    let seen = crate::api::config_for_others(&config);
    assert!(seen["desks"]["a"]["workspaces"][0]["windows"][0].get("open_with").is_none());
    assert_eq!(seen["desks"]["a"]["workspaces"][0]["windows"][0]["exe"], r"C:\a.exe");
    // The saved config, which the panel reads whole, still has it.
    assert_eq!(config["desks"]["a"]["workspaces"][0]["windows"][0]["open_with"], r"C:\x");
}

#[test]
fn an_older_file_has_no_rotate_or_reset_key() {
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!((c.hotkeys.rotate, c.hotkeys.reset_sizes), (None, None));
    let set: Config = serde_json::from_str(r#"{"hotkeys": {"rotate": "Ctrl+Alt+R"}}"#).unwrap();
    assert_eq!(set.hotkeys.rotate.as_deref(), Some("Ctrl+Alt+R"));
}

#[test]
fn an_older_file_has_no_rotate_across_screens_key() {
    let old: Config = serde_json::from_str(r#"{"hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!(old.hotkeys.rotate_screens, None);
    assert!(serde_json::to_value(&old).unwrap()["hotkeys"].get("rotate_screens").is_none());
    let set: Config = serde_json::from_str(r#"{"hotkeys": {"rotate_screens": "Ctrl+Alt+R"}}"#).unwrap();
    assert_eq!(set.hotkeys.rotate_screens.as_deref(), Some("Ctrl+Alt+R"));
}

#[test]
fn an_older_file_has_no_add_to_workspace_keys() {
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert!(c.hotkeys.add_to_workspace().iter().all(Option::is_none));
    let set: Config = serde_json::from_str(r#"{"hotkeys": {"add_to_3": "Ctrl+Alt+3"}}"#).unwrap();
    assert_eq!(set.hotkeys.add_to_workspace()[2].map(String::as_str), Some("Ctrl+Alt+3"));
}

#[test]
fn quitting_clears_tiling_for_every_freed_desktop_and_an_old_config_has_the_switch_off() {
    let on = |ids: &[&str]| TileScreen { desktops: ids.iter().map(|d| d.to_string()).collect(), ..Default::default() };
    let mut tiling = BTreeMap::from([("a".to_string(), on(&["d1", "d2"])), ("b".to_string(), on(&["d1"]))]);
    // Screen b keeps its family, and desktops never tiled this session go too.
    tiling.insert("b".into(), TileScreen { family: crate::tiling::Family::Grid, ..on(&["d3"]) });
    clear_tiling(&mut tiling);
    assert_eq!(tiling.len(), 1);
    assert!(tiling["b"].desktops.is_empty());
    let old: Config = serde_json::from_value(json!({ "zones": { "gap": 4 } })).unwrap();
    assert!(!old.zones.tiling_free_on_quit);
    assert!(!old.zones.tiling_glide);
}

#[test]
fn an_older_file_has_the_corner_overview_off() {
    let old: Config = serde_json::from_value(json!({ "windows": { "alt_drag": { "on": true } } })).unwrap();
    assert!(!old.windows.corner_overview.on);
    assert_eq!(old.windows.corner_overview.corner, "top_left");
    let set: Config = serde_json::from_value(json!({ "windows": { "corner_overview": { "on": true } } })).unwrap();
    assert!(set.windows.corner_overview.on);
}

#[test]
fn setup_is_done_for_a_file_from_before_it_and_not_for_a_new_install() {
    let old: Config = serde_json::from_str(r#"{"version": 2, "enabled": false}"#).unwrap();
    assert!(old.setup_done);
    assert!(!Config::default().setup_done);
    let kept = Config::default().patched(&json!({ "setup_done": true })).unwrap();
    assert!(kept.setup_done);
    // A new install's file says so, so it reads back as not done.
    let back: Config = serde_json::from_str(&serde_json::to_string(&Config::default()).unwrap()).unwrap();
    assert!(!back.setup_done);
}

#[test]
fn a_0_7_0_config_loads_with_its_values_and_counts_as_set_up() {
    // The shape 0.7.0 wrote: a desk with borders, zones and a workspace, a hotkey, an app
    // rule and no `setup_done`. Only fields `v0.7.0:src/config.rs` has.
    let file = json!({
        "version": 2,
        "enabled": false,
        "tray_click": "line_up",
        "hotkeys": { "line_up": "Ctrl+Shift+Alt+L", "pause": null, "move_left": "Shift+Win+Alt+Left" },
        "zones": { "gap": 8, "show_key": "ctrl" },
        "app_rules": [{ "exe": "C:\\Apps\\notes.exe", "class": "Notes", "monitor": "mon-a" }],
        "pointer": { "edge_resistance_px": 30, "glue_push_px": 60 },
        "seen": ["mon-a|mon-b"],
        "desks": {
            "mon-a|mon-b": {
                "name": "Desk",
                "last_seen": 1_730_000_000u64,
                "lined_up_at": 1_730_000_000u64,
                "borders": [{ "a": "mon-a", "b": "mon-b", "side": "Right", "map": { "s": 1.0, "o": 12.5 } }],
                "zones": { "mon-a": { "id": "two", "name": "Two" } },
                "workspaces": [{ "id": "w1", "name": "Work", "windows": [] }]
            }
        }
    });
    let p = scratch("v0_7_0", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert_eq!(c.version, CURRENT_VERSION);
    assert!(c.setup_done);
    assert!(!c.enabled);
    assert_eq!(c.tray_click, TrayClick::LineUp);
    assert_eq!(c.hotkeys.pause, None);
    assert_eq!(c.hotkeys.move_left.as_deref(), Some("Shift+Win+Alt+Left"));
    assert_eq!((c.zones.gap, c.zones.show_key.as_str()), (8, "ctrl"));
    assert_eq!(c.app_rules.len(), 1);
    assert_eq!((c.pointer.edge_resistance_px, c.pointer.glue_push_px), (30, 60));
    assert_eq!(c.seen, ["mon-a|mon-b"]);
    let desk = &c.desks["mon-a|mon-b"];
    assert_eq!((desk.name.as_str(), desk.last_seen, desk.lined_up_at), ("Desk", 1_730_000_000, Some(1_730_000_000)));
    assert_eq!(desk.borders.len(), 1);
    assert_eq!((desk.borders[0].side, desk.borders[0].map.o), (Side::Right, 12.5));
    assert!(desk.zones.contains_key("mon-a"));
    assert_eq!(desk.workspaces.len(), 1);
}

#[test]
fn hotkeys_without_close_and_minimize_load_unchanged() {
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"line_up": "Ctrl+Alt+L"}}"#).unwrap();
    assert_eq!((c.hotkeys.close_workspace, c.hotkeys.minimize_workspace), (None, None));
    assert_eq!(c.hotkeys.line_up.as_deref(), Some("Ctrl+Alt+L"));
    let set: Config =
        serde_json::from_str(r#"{"hotkeys": {"close_workspace": "Ctrl+Alt+X", "minimize_workspace": "Ctrl+Alt+M"}}"#)
            .unwrap();
    assert_eq!(set.hotkeys.close_workspace.as_deref(), Some("Ctrl+Alt+X"));
    assert_eq!(set.hotkeys.minimize_workspace.as_deref(), Some("Ctrl+Alt+M"));
}

#[test]
fn old_removes_flag_maps_to_the_choice() {
    let read = |v: serde_json::Value| serde_json::from_value::<Config>(v).unwrap().closed_apps();
    assert_eq!(read(json!({ "workspaces_update_removes_closed": true })), ClosedApps::Remove);
    assert_eq!(read(json!({ "workspaces_update_removes_closed": false })), ClosedApps::Keep);
    assert_eq!(read(json!({})), ClosedApps::Keep);
    // The choice wins over the flag once it is there.
    let both = json!({ "workspaces_update_closed": "turn_off", "workspaces_update_removes_closed": true });
    assert_eq!(read(both), ClosedApps::TurnOff);
}

#[test]
fn writing_a_choice_writes_the_old_flag() {
    for (choice, flag) in [(ClosedApps::Keep, false), (ClosedApps::TurnOff, false), (ClosedApps::Remove, true)] {
        let c = Config::default().patched(&choice.patch()).unwrap();
        assert_eq!((c.closed_apps(), c.workspaces_update_removes_closed), (choice, flag));
    }
}

#[test]
fn new_field_is_skipped_when_unset() {
    let written = serde_json::to_value(Config::default()).unwrap();
    assert!(written.get("workspaces_update_closed").is_none());
    assert_eq!(written["workspaces_update_removes_closed"], false);
    let set = serde_json::to_value(Config::default().patched(&ClosedApps::TurnOff.patch()).unwrap()).unwrap();
    assert_eq!(set["workspaces_update_closed"], "turn_off");
}

const SEALED_ROW: &str = r#"{ "exe": "C:\\wt.exe", "aumid": "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "item": { "kind": "terminal", "tabs": [
    { "profile": "PowerShell", "folder": "C:\\p", "command_sealed": "c2VhbGVk" } ] } }"#;

// A startup command stays on this PC and in this account: another client reads only the kind
// of an item, and the panel the command in clear.
#[test]
fn config_get_shows_only_kind_to_other_clients() {
    let row: serde_json::Value = serde_json::from_str(SEALED_ROW).unwrap();
    let config = json!({ "desks": { "a": { "workspaces": [{ "id": "w", "windows": [row] }] } } });
    let seen = crate::api::config_for_others(&config);
    let item = &seen["desks"]["a"]["workspaces"][0]["windows"][0]["item"];
    assert_eq!(item, &json!({ "kind": "terminal" }));
    assert!(!seen.to_string().contains("c2VhbGVk") && !seen.to_string().contains("PowerShell"));
    let panel = crate::api::config_for_panel(&config, &|s| (s == "c2VhbGVk").then(|| "npm run dev".to_string()));
    let tab = &panel["desks"]["a"]["workspaces"][0]["windows"][0]["item"]["tabs"][0];
    assert_eq!(tab["command"], "npm run dev");
    assert!(tab.get("command_sealed").is_none());
}

#[test]
fn a_settings_file_brings_no_startup_commands() {
    let row: serde_json::Value = serde_json::from_str(SEALED_ROW).unwrap();
    let desk = json!({ "workspaces": [{ "id": "w", "windows": [row] }] });
    let file = json!({ "version": CURRENT_VERSION, "desks": { "a": desk } });
    let imported = Config::from_import(file.to_string().as_bytes()).unwrap();
    let tab = &imported.desks["a"].workspaces[0]["windows"][0]["item"]["tabs"][0];
    assert!(tab.get("command_sealed").is_none() && tab.get("command").is_none());
    assert_eq!(tab["profile"], "PowerShell");
}

#[test]
fn a_config_file_loads_without_clear_commands_or_session_items() {
    let tab = json!({ "profile": "P", "command": "calc", "unreadable": true, "command_sealed": "c2Vh" });
    let row = json!({ "exe": "C:\\wt.exe", "item": { "kind": "terminal", "tabs": [tab] } });
    let desk = json!({ "sign_in": { "mode": "last_session" }, "workspaces": [{ "id": "w", "windows": [row] }], "last_session": { "id": "s", "windows": [row] } });
    let file = json!({ "version": CURRENT_VERSION, "desks": { "a": desk } });
    let path = std::env::temp_dir().join(format!("seam-load-{}.json", std::process::id()));
    std::fs::write(&path, file.to_string()).unwrap();
    let loaded = Config::load_from(&path);
    let _ = std::fs::remove_file(&path);
    let desk = &loaded.desks["a"];
    let tab = &desk.workspaces[0]["windows"][0]["item"]["tabs"][0];
    assert!(tab.get("command").is_none() && tab.get("unreadable").is_none());
    assert_eq!(tab["command_sealed"], "c2Vh");
    assert!(desk.last_session.as_ref().unwrap()["windows"][0].get("item").is_none());
}

#[test]
fn desks_without_screens_load_unchanged() {
    let file = json!({ "version": CURRENT_VERSION, "desks": { "a|b": { "name": "Desk" } } });
    let loaded: Config = serde_json::from_value(file).unwrap();
    assert!(loaded.desks["a|b"].screens.is_empty());
    // And nothing is written for them.
    let saved = serde_json::to_value(&loaded).unwrap();
    assert!(saved["desks"]["a|b"].get("screens").is_none());
}

#[test]
fn screens_round_trip() {
    let screens = vec![
        DeskScreen {
            id: "a".into(),
            number: 1,
            name: "Left".into(),
            rect: [0, 0, 1920, 1080],
            primary: true,
            mm: None,
        },
        DeskScreen {
            id: "b".into(),
            number: 2,
            name: "Right".into(),
            rect: [1920, -10, 2560, 1440],
            primary: false,
            mm: Some([530.5, 0.0, 600.0, 340.0]),
        },
    ];
    let mut config = Config::default();
    config.desks.insert("a|b".into(), Desk { screens: screens.clone(), ..Desk::default() });
    let saved = serde_json::to_value(&config).unwrap();
    // A false main screen and an unknown position are left out.
    assert!(saved["desks"]["a|b"]["screens"][1].get("primary").is_none());
    assert!(saved["desks"]["a|b"]["screens"][0].get("mm").is_none());
    let back: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(back.desks["a|b"].screens, screens);
}

#[test]
fn offer_restore_defaults_off_and_is_skipped_when_off() {
    assert!(!Config::default().workspaces_offer_restore);
    let saved = serde_json::to_value(Config::default()).unwrap();
    assert!(saved.get("workspaces_offer_restore").is_none());
    let on: Config = serde_json::from_value(json!({ "workspaces_offer_restore": true })).unwrap();
    assert!(on.workspaces_offer_restore);
    assert_eq!(serde_json::to_value(&on).unwrap()["workspaces_offer_restore"], true);
    let older: Config = serde_json::from_value(json!({})).unwrap();
    assert!(!older.workspaces_offer_restore);
}

#[test]
fn restore_on_return_defaults_on_and_is_skipped_while_on() {
    assert!(Config::default().workspaces_restore_on_return);
    let saved = serde_json::to_value(Config::default()).unwrap();
    assert!(saved.get("workspaces_restore_on_return").is_none());
    let older: Config = serde_json::from_value(json!({})).unwrap();
    assert!(older.workspaces_restore_on_return);
}

#[test]
fn restore_on_return_off_round_trips() {
    let off: Config = serde_json::from_value(json!({ "workspaces_restore_on_return": false })).unwrap();
    assert!(!off.workspaces_restore_on_return);
    let saved = serde_json::to_value(&off).unwrap();
    assert_eq!(saved["workspaces_restore_on_return"], false);
    let back: Config = serde_json::from_value(saved).unwrap();
    assert!(!back.workspaces_restore_on_return);
}

#[test]
fn an_older_file_has_no_step_keys() {
    let c: Config = serde_json::from_str(r#"{"hotkeys": {"line_up": "Ctrl+Alt+L"}}"#).unwrap();
    let h = c.hotkeys;
    assert_eq!((h.workspace_next, h.workspace_prev, h.add_to_next, h.add_to_prev), (None, None, None, None));
}

#[test]
fn step_keys_round_trip_and_are_skipped_when_unset() {
    let saved = serde_json::to_value(Config::default()).unwrap();
    for key in ["workspace_next", "workspace_prev", "add_to_next", "add_to_prev"] {
        assert!(saved["hotkeys"].get(key).is_none(), "{key} was written while unset");
    }
    let set: Config = serde_json::from_value(json!({ "hotkeys": {
        "workspace_next": "Ctrl+Alt+Right", "workspace_prev": "Ctrl+Alt+Left",
        "add_to_next": "Ctrl+Shift+Alt+Right", "add_to_prev": "Ctrl+Shift+Alt+Left"
    } }))
    .unwrap();
    let back: Config = serde_json::from_value(serde_json::to_value(&set).unwrap()).unwrap();
    assert_eq!(back.hotkeys.workspace_next.as_deref(), Some("Ctrl+Alt+Right"));
    assert_eq!(back.hotkeys.workspace_prev.as_deref(), Some("Ctrl+Alt+Left"));
    assert_eq!(back.hotkeys.add_to_next.as_deref(), Some("Ctrl+Shift+Alt+Right"));
    assert_eq!(back.hotkeys.add_to_prev.as_deref(), Some("Ctrl+Shift+Alt+Left"));
}

#[test]
fn switch_label_defaults_on_and_is_skipped_while_on() {
    assert!(Config::default().workspaces_switch_label);
    let saved = serde_json::to_value(Config::default()).unwrap();
    assert!(saved.get("workspaces_switch_label").is_none());
    let older: Config = serde_json::from_value(json!({})).unwrap();
    assert!(older.workspaces_switch_label);
}

#[test]
fn switch_label_off_round_trips() {
    let off: Config = serde_json::from_value(json!({ "workspaces_switch_label": false })).unwrap();
    assert!(!off.workspaces_switch_label);
    let saved = serde_json::to_value(&off).unwrap();
    assert_eq!(saved["workspaces_switch_label"], false);
    let back: Config = serde_json::from_value(saved).unwrap();
    assert!(!back.workspaces_switch_label);
}

#[test]
fn app_rules_without_send_to_load_unchanged() {
    use crate::workspace::{Rule, Target};
    let before = Rule {
        exe: r"C:\Apps\notes.exe".into(),
        monitor: "mon-a".into(),
        target: Target::Zone { zone: 1, span_to: None },
        ..Rule::default()
    };
    let saved = serde_json::to_value(&before).unwrap();
    assert!(saved.get("send_to").is_none());
    let p = scratch("app_rule_without_send_to", json!({ "app_rules": [saved] }).to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert_eq!(c.app_rules.len(), 1);
    let parsed: Rule = serde_json::from_value(c.app_rules[0].clone()).unwrap();
    assert_eq!(parsed, before);
    // Written back, the rule gains no key, and it is still in use.
    assert!(serde_json::to_value(&parsed).unwrap().get("send_to").is_none());
    assert_eq!(crate::workspace::app_rules(&c.app_rules).len(), 1);
}

#[test]
fn files_without_scope_or_screen_in_use_load_unchanged() {
    let file = json!({ "desks": { "sig": {
        "workspaces": [{ "id": "w", "name": "Dev" }], "active_workspace": "w", "previous_workspace": "v",
    } } });
    let p = scratch("without_scope", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    let desk = &c.desks["sig"];
    assert!(desk.screen_in_use.is_empty());
    let ws = crate::workspace::parse(&desk.workspaces[0]).unwrap();
    assert_eq!(ws.scope, None);
    // Every screen has the desk-wide workspace, and saving adds neither key.
    assert_eq!(crate::workspace::in_use_on(desk, "any"), Some("w"));
    assert_eq!(crate::workspace::switch_back_target(desk, "any"), Some("v"));
    let saved = serde_json::to_value(desk).unwrap();
    assert!(saved.get("screen_in_use").is_none());
    assert!(serde_json::to_value(&ws).unwrap().get("scope").is_none());
}

#[test]
fn wallpapers_default_off_and_absent_load_unchanged() {
    let file = json!({ "desks": { "sig": { "workspaces": [{ "id": "w", "name": "Dev" }], "active_workspace": "w" } } });
    let p = scratch("without_wallpapers", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert!(!c.wallpapers_enabled);
    let desk = &c.desks["sig"];
    assert!(desk.wallpaper.is_empty() && desk.workspace_wallpapers.is_empty());
    // Saving adds none of the three keys.
    let saved = serde_json::to_value(&c).unwrap();
    assert!(saved.get("wallpapers_enabled").is_none());
    assert!(saved["desks"]["sig"].get("wallpaper").is_none());
    assert!(saved["desks"]["sig"].get("workspace_wallpapers").is_none());
}

#[test]
fn wallpaper_fields_round_trip() {
    let picture = |path: &str, fit| Wallpaper { path: path.into(), fit };
    let mut desk = Desk::default();
    desk.wallpaper.screens.insert("m".into(), picture(r"C:\a.jpg", Fit::Fill));
    let set = WallpaperSet {
        screens: BTreeMap::from([("m".to_string(), picture(r"C:\b.png", Fit::Center))]),
        ..WallpaperSet::default()
    };
    desk.workspace_wallpapers.insert("w".into(), set);
    let config =
        Config { wallpapers_enabled: true, desks: BTreeMap::from([("sig".into(), desk)]), ..Config::default() };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(saved["wallpapers_enabled"], true);
    assert_eq!(saved["desks"]["sig"]["workspace_wallpapers"]["w"]["screens"]["m"]["fit"], "center");
    let back: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(back.desks, config.desks);
    assert!(back.wallpapers_enabled);
}

#[test]
fn an_unknown_fit_reads_as_fill_and_keeps_the_file() {
    let file = json!({ "enabled": false, "desks": { "sig": {
        "name": "Home",
        "workspaces": [{ "id": "w", "name": "Dev" }],
        "wallpaper": { "screens": { "m": { "path": "C:\\a.jpg", "fit": "span" } } },
        "workspace_wallpapers": { "w": { "screens": { "m": { "path": "C:\\b.jpg", "fit": 7 } } } },
    } } });
    let p = scratch("unknown_fit", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let set_aside = p.with_extension("json.corrupt").exists();
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert!(!set_aside);
    assert!(!c.enabled);
    let desk = &c.desks["sig"];
    assert_eq!(desk.name, "Home");
    assert_eq!(desk.workspaces.len(), 1);
    assert_eq!(desk.wallpaper.screens["m"], Wallpaper { path: r"C:\a.jpg".into(), fit: Fit::Fill });
    assert_eq!(desk.workspace_wallpapers["w"].screens["m"].fit, Fit::Fill);
}

#[test]
fn display_presets_round_trip_and_an_older_file_has_none() {
    use crate::workspace::display::{DisplaySettings, Keep, SavedScreen};
    use crate::workspace::preset::DisplayPreset;
    let screen = SavedScreen { hdr: Some(true), brightness: Some(30), ..SavedScreen::default() };
    let settings = DisplaySettings {
        keeps: vec![Keep::Hdr, Keep::Brightness],
        screens: BTreeMap::from([("M/1".to_string(), screen)]),
        ..DisplaySettings::default()
    };
    let preset = DisplayPreset { id: "ws_1".into(), name: "Night".into(), settings, hotkey: Some("Ctrl+Alt+N".into()) };
    let desk = Desk { display_presets: vec![preset], ..Desk::default() };
    let config = Config { desks: BTreeMap::from([("sig".into(), desk)]), ..Config::default() };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(saved["desks"]["sig"]["display_presets"][0]["settings"]["screens"]["M/1"]["brightness"], 30);
    let back: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(back.desks, config.desks);
    // A file from before them loads with none, and saving it adds no key.
    let older = json!({ "desks": { "sig": { "name": "Home" } } });
    let p = scratch("without_presets", older.to_string().as_bytes());
    let loaded = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert!(loaded.desks["sig"].display_presets.is_empty());
    assert!(serde_json::to_value(&loaded).unwrap()["desks"]["sig"].get("display_presets").is_none());
    // And none is written while a desk has none.
    assert!(serde_json::to_value(Desk::default()).unwrap().get("display_presets").is_none());
}

#[test]
fn an_imported_file_brings_no_display_presets() {
    let file = json!({ "desks": { "sig": {
        "name": "Home",
        "workspaces": [{ "id": "w", "name": "Dev" }],
        "display_presets": [{ "id": "ws_1", "name": "Night", "settings": { "screens": { "M/1": { "hdr": true } } } }]
    } } });
    let imported = Config::from_import(file.to_string().as_bytes()).unwrap();
    assert!(imported.desks["sig"].display_presets.is_empty());
    assert_eq!(imported.desks["sig"].workspaces.len(), 1);
}

#[test]
fn span_round_trips() {
    let mut desk = Desk { screen_gap_mm: 6, ..Desk::default() };
    desk.wallpaper.span = Some(Wallpaper { path: r"C:\wide.jpg".into(), fit: Fit::Stretch });
    let config = Config { desks: BTreeMap::from([("sig".into(), desk)]), ..Config::default() };
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(saved["desks"]["sig"]["wallpaper"]["span"]["fit"], "stretch");
    assert_eq!(saved["desks"]["sig"]["screen_gap_mm"], 6);
    let back: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(back.desks, config.desks);
    // Neither is written while unused, so an older file stays as it was.
    let plain = serde_json::to_value(Desk::default()).unwrap();
    assert!(plain.get("wallpaper").is_none() && plain.get("screen_gap_mm").is_none());
}

#[test]
fn span_with_center_loads_as_fill() {
    let file = json!({ "desks": { "sig": {
        "name": "Home",
        "wallpaper": { "span": { "path": "C:\\a.jpg", "fit": "center" } },
        "workspace_wallpapers": {
            "w": { "span": { "path": "C:\\b.jpg", "fit": "tile" } },
            "x": { "span": 7 },
        },
        "screen_gap_mm": 400,
    } } });
    let p = scratch("span_center", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let set_aside = p.with_extension("json.corrupt").exists();
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert!(!set_aside);
    let desk = &c.desks["sig"];
    assert_eq!(desk.name, "Home");
    assert_eq!(desk.wallpaper.span, Some(Wallpaper { path: r"C:\a.jpg".into(), fit: Fit::Fill }));
    assert_eq!(desk.workspace_wallpapers["w"].span.as_ref().map(|w| w.fit), Some(Fit::Fill));
    assert_eq!(desk.workspace_wallpapers["x"].span, None);
    assert_eq!(desk.screen_gap_mm, 0, "a gap past 30 mm reads as none");
}

#[test]
fn scope_round_trips() {
    use crate::workspace::Workspace;
    let ws = Workspace { id: "w".into(), scope: Some(r"\\?\DISPLAY#B".into()), ..Workspace::default() };
    let saved = crate::workspace::to_value(&ws);
    assert_eq!(saved["scope"], r"\\?\DISPLAY#B");
    assert_eq!(crate::workspace::parse(&saved), Some(ws));
    let in_use = ScreenInUse { workspace: Some("w".into()), previous: None };
    let desk = Desk { screen_in_use: BTreeMap::from([("b".to_string(), in_use)]), ..Desk::default() };
    let saved = serde_json::to_value(&desk).unwrap();
    assert_eq!(saved["screen_in_use"], json!({ "b": { "workspace": "w" } }));
    assert_eq!(serde_json::from_value::<Desk>(saved).unwrap(), desk);
}

#[test]
fn an_old_config_has_no_screen_settings_and_the_default_step() {
    let c: Config = serde_json::from_str(r#"{"enabled": false, "hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert!(c.screens.is_empty() && c.brightness_step == 10);
    // The wheel on the tray icon and linked brightness are off until asked for.
    assert!(!c.tray_wheel_brightness && !c.linked_brightness);
    let keys = &c.hotkeys;
    assert!([&keys.brightness_up, &keys.brightness_down, &keys.displays_off].iter().all(|k| k.is_none()));
    // Nothing set is nothing written, so an older Seam's file is as it was.
    let saved = serde_json::to_value(&c).unwrap();
    assert!(saved.get("screens").is_none() && saved["hotkeys"].get("displays_off").is_none());
}

#[test]
fn screen_settings_round_trip_and_default_field_by_field() {
    let file = json!({ "brightness_step": 5, "screens": {
        "GBT3214/1": { "blocked": true, "brightness_code": 19, "range": [20, 80], "caps": { "96": [15, 17] }, "extra_codes": [135] },
        "BNQ7950/2": {},
    } });
    let p = scratch("screens", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert_eq!(c.brightness_step, 5);
    let screen = &c.screens["GBT3214/1"];
    assert!(screen.blocked && screen.brightness_code == Some(0x13) && screen.range == crate::display::Range(20, 80));
    assert_eq!((screen.caps[&0x60].clone(), screen.extra_codes.clone()), (vec![0x0F, 0x11], vec![0x87]));
    // A screen with nothing set has no entry.
    assert!(!c.screens.contains_key("BNQ7950/2"));
    let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(back.screens, c.screens);
}

#[test]
fn a_hand_edited_screen_or_step_is_repaired_on_load() {
    let file = json!({ "brightness_step": 0, "screens": {
        "a": { "range": [90, 10], "brightness_code": 66, "extra_codes": [2, 135, 135] },
    } });
    let p = scratch("screens_repair", file.to_string().as_bytes());
    let c = Config::load_from(&p);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
    assert_eq!(c.brightness_step, 10);
    assert_eq!(c.screens["a"].extra_codes, vec![0x87]);
    assert_eq!((c.screens["a"].range, c.screens["a"].brightness_code), (crate::display::Range::FULL, None));
    let patched = c.patched(&json!({ "brightness_step": 400 })).unwrap();
    assert_eq!(patched.brightness_step, 100);
}

#[test]
fn an_old_config_has_no_brightness_schedule_and_none_is_written_until_one_is_set() {
    let c: Config = serde_json::from_str(r#"{"enabled": false}"#).unwrap();
    assert!(c.brightness_schedule.is_default() && c.hotkeys.night_light.is_none());
    let saved = serde_json::to_value(&c).unwrap();
    assert!(saved.get("brightness_schedule").is_none() && saved["hotkeys"].get("night_light").is_none());
}

#[test]
fn an_old_config_has_no_theme_schedule_and_none_is_written_until_one_is_set() {
    use crate::display::theme::Mode;
    let c: Config = serde_json::from_str(r#"{"enabled": false}"#).unwrap();
    assert!(c.theme_schedule.is_default() && c.theme_schedule.mode == Mode::Off);
    assert!(serde_json::to_value(&c).unwrap().get("theme_schedule").is_none());
    let set =
        c.patched(&json!({ "theme_schedule": { "mode": "at_times", "light_from": 1500, "dark_from": 1200 } })).unwrap();
    // The times come back inside the day, and it is written once it isn't the default.
    assert_eq!((set.theme_schedule.light_from, set.theme_schedule.dark_from), (60, 1200));
    let back: Config = serde_json::from_value(serde_json::to_value(&set).unwrap()).unwrap();
    assert_eq!(back.theme_schedule, set.theme_schedule);
}

#[test]
fn a_brightness_schedule_comes_through_a_patch_checked() {
    let c = Config::default();
    let patch = json!({ "brightness_schedule": {
        "on": true, "smooth": true,
        "steps": [{ "minute": 1350, "level": 25 }, { "minute": 450, "level": 70 }, { "minute": 450, "level": 5 }, { "minute": 2000, "level": 9 }],
    } });
    let patched = c.patched(&patch).unwrap();
    let schedule = &patched.brightness_schedule;
    assert!(schedule.on && schedule.smooth);
    let steps: Vec<(u32, u32)> = schedule.steps.iter().map(|s| (s.minute, s.level)).collect();
    assert_eq!(steps, [(450, 70), (1350, 25)]);
    // It round-trips, and turning it off keeps the steps.
    let back: Config = serde_json::from_value(serde_json::to_value(&patched).unwrap()).unwrap();
    assert_eq!(back.brightness_schedule, patched.brightness_schedule);
    let off = patched.patched(&json!({ "brightness_schedule": { "on": false } })).unwrap();
    assert!(!off.brightness_schedule.on && off.brightness_schedule.steps.len() == 2);
}

#[test]
fn the_tray_click_parses_and_defaults_to_opening_seam() {
    for (text, want) in
        [("open", TrayClick::Open), ("line_up", TrayClick::LineUp), ("quick_panel", TrayClick::QuickPanel)]
    {
        let c: Config = serde_json::from_value(json!({ "tray_click": text })).unwrap();
        assert_eq!(c.tray_click, want, "{text}");
        let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back.tray_click, want, "{text}");
    }
    // A file from before the quick panel has the click it had, and a new one opens Seam.
    let old: Config = serde_json::from_str(r#"{"enabled": false}"#).unwrap();
    assert_eq!(old.tray_click, TrayClick::Open);
    assert_eq!(Config::default().tray_click, TrayClick::Open);
    assert!(serde_json::from_value::<Config>(json!({ "tray_click": "nonsense" })).is_err());
    // A patch from the settings window takes it.
    let patched = Config::default().patched(&json!({ "tray_click": "quick_panel" })).unwrap();
    assert_eq!(patched.tray_click, TrayClick::QuickPanel);
}

#[test]
fn the_screens_a_quick_panel_shows_come_from_an_old_file_unchanged() {
    let file = json!({ "screens": { "GBT3214/1": { "blocked": true, "extra_codes": [135] } } });
    let c: Config = serde_json::from_value(file).unwrap();
    assert!(c.screens["GBT3214/1"].quick_codes.is_empty());
    let saved = serde_json::to_value(&c).unwrap();
    assert!(saved["screens"]["GBT3214/1"].get("quick_codes").is_none());
    // Chosen codes come through a patch, repaired.
    let patched = c.patched(&json!({ "screens": { "GBT3214/1": { "quick_codes": [18, 2, 18] } } })).unwrap();
    assert_eq!(patched.screens["GBT3214/1"].quick_codes, vec![0x12]);
}

#[test]
fn reset_screens_is_on_by_default_and_clashes_with_no_other_default() {
    let keys = Hotkeys::default();
    assert_eq!(keys.reset_screens.as_deref(), Some("Ctrl+Win+Shift+R"));
    let combo = crate::hotkey::parse("Ctrl+Win+Shift+R").unwrap();
    let all = serde_json::to_value(&keys).unwrap();
    let taken = all.as_object().unwrap().iter().filter(|(name, _)| *name != "reset_screens");
    let mut clash = taken.filter_map(|(_, v)| crate::hotkey::parse(v.as_str()?)).filter(|other| *other == combo);
    assert!(clash.next().is_none());
}

#[test]
fn an_old_config_gets_reset_screens_and_a_cleared_one_stays_cleared() {
    let old: Config = serde_json::from_str(r#"{"hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!(old.hotkeys.reset_screens.as_deref(), Some("Ctrl+Win+Shift+R"));
    let mut cleared = Config::default();
    cleared.hotkeys.reset_screens = None;
    let saved = serde_json::to_string(&cleared).unwrap();
    assert_eq!(serde_json::from_str::<Config>(&saved).unwrap().hotkeys.reset_screens, None);
}

#[test]
fn an_old_config_has_no_key_for_the_shortcut_sheet_and_none_is_written() {
    let old: Config = serde_json::from_str(r#"{"version": 2, "hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!(old.hotkeys.show_shortcuts, None);
    assert!(serde_json::to_value(&old).unwrap()["hotkeys"].get("show_shortcuts").is_none());
    let set: Config = serde_json::from_str(r#"{"version": 2, "hotkeys": {"show_shortcuts": "Ctrl+Alt+K"}}"#).unwrap();
    assert_eq!(set.hotkeys.show_shortcuts.as_deref(), Some("Ctrl+Alt+K"));
}

#[test]
fn an_old_config_has_no_jump_key_and_the_default_jump_settings() {
    let old: Config =
        serde_json::from_str(r#"{"version": 2, "enabled": false, "hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!(old.hotkeys.jump, None);
    assert_eq!(old.jump, JumpSettings::default());
    let saved = serde_json::to_value(&old).unwrap();
    assert!(saved["hotkeys"].get("jump").is_none());
    // A partial section keeps the rest at their defaults, and a value out of range is kept as it is in the file.
    let some: Config = serde_json::from_str(
        r#"{"version": 2, "jump": {"style": "custom", "preview_width_px": 50, "custom": {"border_px": 2}}}"#,
    )
    .unwrap();
    assert_eq!(some.jump.preview_size(), (160, 1200));
    assert_eq!(some.jump.layout, "windows");
    assert!(some.jump.free_game_pointer);
    assert_eq!(some.jump.look(), JumpStyle { border_px: 2, ..JumpStyle::preset("compact") });
}

#[test]
fn an_old_config_has_no_locate_key_and_every_part_off() {
    let old: Config =
        serde_json::from_str(r#"{"version": 2, "enabled": false, "hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!(old.hotkeys.locate, None);
    assert_eq!(old.locate, LocateSettings::default());
    assert!(!old.locate.shake && !old.locate.after_jump && !old.locate.ripple);
    let saved = serde_json::to_value(&old).unwrap();
    assert!(saved["hotkeys"].get("locate").is_none());
    // A partial section keeps the rest at their defaults.
    let some: Config = serde_json::from_str(r#"{"version": 2, "locate": {"ripple": true, "look": "dim"}}"#).unwrap();
    assert!(some.locate.ripple && !some.locate.shake);
    assert_eq!(some.locate.look, "dim");
    assert_eq!(some.locate.size, "medium");
    assert!(!some.locate.show_in_recordings);
}

#[test]
fn an_old_config_has_wrap_off_and_no_wrap_key() {
    let old: Config =
        serde_json::from_str(r#"{"version": 2, "pointer": {"edge_resistance_px": 30, "glue_push_px": 60}}"#).unwrap();
    assert_eq!(old.pointer.wrap, PointerWrap::default());
    assert!(!old.pointer.wrap.on);
    assert_eq!((old.pointer.wrap.ways.as_str(), old.pointer.wrap.hold.as_str()), ("both", "none"));
    assert_eq!(old.pointer.edge_resistance_px, 30);
    assert_eq!(old.hotkeys.pointer_wrap, None);
    assert!(serde_json::to_value(&old).unwrap()["hotkeys"].get("pointer_wrap").is_none());
    // A partial patch keeps the rest of the section.
    let on = old.patched(&json!({ "pointer": { "wrap": { "on": true } } })).unwrap();
    assert_eq!(on.pointer.wrap, PointerWrap { on: true, ..PointerWrap::default() });
    assert_eq!(on.pointer.glue_push_px, 60);
}

#[test]
fn an_older_file_has_no_cycle_keys_and_the_default_cycle_settings() {
    let old: Config = serde_json::from_str(r#"{"version": 2, "hotkeys": {"overview": "Ctrl+Alt+O"}}"#).unwrap();
    assert_eq!((old.hotkeys.cycle_next.as_deref(), old.hotkeys.cycle_prev.as_deref()), (None, None));
    assert!(!old.windows.cycle_other_workspaces);
    assert!(old.windows.cycle_minimized);
    let saved = serde_json::to_value(&old).unwrap();
    assert!(saved["hotkeys"].get("cycle_next").is_none());
    let some: Config = serde_json::from_str(r#"{"windows": {"cycle_minimized": false}}"#).unwrap();
    assert!(!some.windows.cycle_minimized);
    assert!(!some.windows.cycle_other_workspaces);
}

/// The file opened so that nothing else can read it or replace it, until the handle is dropped.
fn locked(p: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap()
}

#[test]
fn a_file_that_cant_be_read_is_never_saved_over() {
    let bytes = br#"{"version": 2, "enabled": false}"#;
    let p = scratch("unread", bytes);
    let lock = locked(&p);
    let loaded = Config::load_noted(&p);
    assert!(loaded.hold_saves && store::is_held(&p) && loaded.config.enabled);
    assert_eq!(store::problem(&p), Some(crate::state::SaveProblem::Unread));
    assert!(loaded.notes.iter().any(|n| n.contains("couldn't be read")), "{:?}", loaded.notes);
    drop(lock);
    let (daily, pushed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let turn = Config::default().save_turn_at(&p, || daily.set(true), |_| pushed.set(true));
    assert!(turn == store::Turn::Held && !daily.get() && !pushed.get());
    assert!(Config::default().save_to(&p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_file_that_was_never_read_stays_held_until_it_is_gone() {
    let p = scratch("unread-later", br#"{"version": 2, "enabled": false}"#);
    let lock = locked(&p);
    assert!(Config::load_noted(&p).hold_saves);
    drop(lock);
    // It reads fine by now, but what runs wasn't loaded from it, so a save would reset the settings.
    assert!(std::fs::read(&p).is_ok());
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Held);
    assert!(store::is_held(&p));
    std::fs::remove_file(&p).unwrap();
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Saved);
    assert!(!store::is_held(&p) && p.exists());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_directory_in_the_files_place_holds_saves_too() {
    let p = scratch("unread-dir", b"");
    std::fs::remove_file(&p).unwrap();
    std::fs::create_dir(&p).unwrap();
    assert!(Config::load_noted(&p).hold_saves);
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Held);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_missing_file_is_a_clean_first_launch() {
    let p = scratch("first-launch", b"");
    std::fs::remove_file(&p).unwrap();
    let loaded = Config::load_noted(&p);
    assert!(!loaded.hold_saves && loaded.notes.is_empty() && !store::is_held(&p));
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Saved);
    assert!(p.exists());
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_read_that_fails_at_first_is_tried_again() {
    use std::io::{Error, ErrorKind};
    let calls = std::cell::Cell::new(0);
    let read = store::tries(|| {
        calls.set(calls.get() + 1);
        if calls.get() < 3 { Err(Error::from(ErrorKind::PermissionDenied)) } else { Ok(calls.get()) }
    });
    assert_eq!(read.unwrap(), 3);
    // Five tries in all, then the error.
    calls.set(0);
    let failed: std::io::Result<()> = store::tries(|| {
        calls.set(calls.get() + 1);
        Err(Error::from(ErrorKind::PermissionDenied))
    });
    assert!(failed.is_err() && calls.get() == 5);
    // A file that turns up missing is an answer: no more tries.
    calls.set(0);
    let gone: std::io::Result<()> = store::tries(|| {
        calls.set(calls.get() + 1);
        Err(Error::from(if calls.get() < 2 { ErrorKind::PermissionDenied } else { ErrorKind::NotFound }))
    });
    assert_eq!(gone.unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(calls.get(), 2);
}

#[test]
fn a_load_whose_read_fails_at_first_gets_the_real_settings() {
    let p = scratch("read-later", br#"{"version": 2, "enabled": false}"#);
    let mut calls = 0;
    let loaded = Config::load_with(&p, || {
        calls += 1;
        if calls < 3 { Err(std::io::ErrorKind::PermissionDenied.into()) } else { std::fs::read(&p) }
    });
    assert!(!loaded.config.enabled && !loaded.hold_saves && !store::is_held(&p));
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn a_file_whose_profile_folder_is_out_of_reach_isnt_a_first_launch() {
    let root = scratch("offline", b"").parent().unwrap().to_path_buf();
    let p = root.join("Roaming").join("Seam").join("config.json");
    assert!(Config::load_noted(&p).hold_saves);
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Held);
    // The folder is back with the file in it: what runs still wasn't loaded from it.
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, b"{}").unwrap();
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Held);
    assert_eq!(std::fs::read(&p).unwrap(), b"{}");
    // Back without a file, there is nothing to lose.
    std::fs::remove_file(&p).unwrap();
    assert_eq!(Config::default().save_turn_at(&p, || {}, |_| {}), store::Turn::Saved);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_write_that_fails_is_told_and_not_pushed_then_works_again() {
    let p = scratch("write-fails", b"");
    Config { lineup_measure: true, ..Config::default() }.save_to(&p).unwrap();
    let before = std::fs::read(&p).unwrap();
    let lock = locked(&p);
    let pushed = std::cell::Cell::new(false);
    let next = Config { lineup_measure: false, ..Config::default() };
    assert_eq!(next.save_turn_at(&p, || {}, |_| pushed.set(true)), store::Turn::Failed);
    assert!(!pushed.get() && store::write_failed(&p) && !store::is_held(&p));
    assert_eq!(store::problem(&p), Some(crate::state::SaveProblem::Failed));
    drop(lock);
    assert_eq!(std::fs::read(&p).unwrap(), before);
    assert_eq!(next.save_turn_at(&p, || {}, |_| pushed.set(true)), store::Turn::Saved);
    assert!(pushed.get() && !store::write_failed(&p));
    assert!(!Config::load_from(&p).lineup_measure);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}
