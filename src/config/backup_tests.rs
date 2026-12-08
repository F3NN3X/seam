//! The tests for backups. Each uses its own folder under the temp folder, never the real one.

use super::*;
use serde_json::json;

/// A private empty backups folder.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("seam-backup-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 8 Dec 2026 at 11:47 and `second` seconds, `minute` minutes later, an hour east of UTC.
fn at(day: u16, minute: u16, second: u16) -> Stamp {
    Stamp { year: 2026, month: 12, day, hour: 11, minute: 47 + minute, second, offset: 60 }
}

fn made(dir: &Path, config: &Value, reason: Reason, stamp: Stamp) -> Backup {
    write_in(dir, config, None, (reason, None), stamp).unwrap()
}

fn ids(dir: &Path) -> Vec<String> {
    list_in(dir).into_iter().map(|b| b.id).collect()
}

#[test]
fn stamps_name_the_file_and_say_the_offset() {
    let stamp = at(8, 0, 3);
    assert_eq!(stamp.stem(Reason::Daily), "2026-12-08_114703_daily");
    assert_eq!(stamp.rfc3339(), "2026-12-08T11:47:03+01:00");
    let west = Stamp { offset: -330, ..stamp };
    assert_eq!(west.rfc3339(), "2026-12-08T11:47:03-05:30");
}

#[test]
fn a_backup_keeps_everything_this_pc_has() {
    let dir = scratch("everything");
    let tab = json!({ "profile": "P", "command_sealed": "c2Vh" });
    let row = json!({ "exe": "C:\\wt.exe", "open_with": "D:\\x", "place": { "folder": "D:\\Work" }, "item": { "kind": "terminal", "tabs": [tab] } });
    let workspace =
        json!({ "id": "w", "name": "Work", "windows": [row], "display": { "screens": { "s1": { "scale": 150 } } } });
    let config = json!({
        "version": CURRENT_VERSION,
        "enabled": false,
        "config_folder": "D:\\Sync",
        "desks": { "a|b": { "name": "Home", "workspaces": [workspace.clone()] } }
    });
    let shared = json!({ "enabled": false });
    let backup = write_in(&dir, &config, Some(&shared), (Reason::Update, Some("0.11.1")), at(8, 0, 0)).unwrap();
    assert_eq!(backup.id, "2026-12-08_114700_update.json");
    assert_eq!((backup.reason, backup.to_version.as_deref()), (Reason::Update, Some("0.11.1")));
    assert_eq!(list_in(&dir), vec![backup.clone()]);

    let file = read_file(&dir, &backup.id).unwrap();
    assert_eq!((file["config"].clone(), file["shared"].clone()), (config, shared));
    assert_eq!(file["seam_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(file["made_at"], "2026-12-08T11:47:00+01:00");

    // Unlike an import, the places, startup commands and display settings come back.
    let back = read_in(&dir, &backup.id).unwrap();
    assert!(!back.enabled);
    assert_eq!(back.config_folder.as_deref(), Some(r"D:\Sync"));
    assert_eq!(back.desks["a|b"].workspaces, vec![workspace]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_list_is_newest_first_and_skips_what_isnt_a_backup() {
    let dir = scratch("list");
    let config = json!({ "version": CURRENT_VERSION });
    made(&dir, &config, Reason::Manual, at(8, 0, 0));
    made(&dir, &config, Reason::Daily, at(9, 0, 0));
    made(&dir, &config, Reason::Import, at(8, 1, 0));
    let strays: [(&str, &[u8]); 5] = [
        ("notes.txt", b"hello"),
        ("junk.json", b"not json"),
        ("other.json", br#"{"enabled": false}"#),
        ("later.json", br#"{"seam_backup": 2, "made_at": "x", "seam_version": "9.0.0", "reason": "manual"}"#),
        ("new-reason.json", br#"{"seam_backup": 1, "made_at": "x", "seam_version": "9.0.0", "reason": "fresh"}"#),
    ];
    for (name, bytes) in strays {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    std::fs::create_dir(dir.join("a-folder.json")).unwrap();
    assert_eq!(
        ids(&dir),
        ["2026-12-09_114700_daily.json", "2026-12-08_114800_import.json", "2026-12-08_114700_manual.json"]
    );
    // A prune never deletes what isn't a backup.
    prune_locked(&dir);
    for (name, _) in strays {
        assert!(dir.join(name).exists(), "{name}");
    }
    assert!(read_in(&dir, "junk.json").is_err() && read_in(&dir, "other.json").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_id_is_a_plain_name_in_the_folder() {
    let dir = scratch("ids");
    for id in ["", "..", "../config.json", "a/b.json", r"a\b.json", "C:x.json", "x.txt", "a..json", "a\n.json"] {
        assert!(path_of(&dir, id).is_err(), "{id:?}");
        assert!(read_in(&dir, id).is_err() && delete_in(&dir, id).is_err(), "{id:?}");
    }
    assert_eq!(path_of(&dir, "2026-12-08_114700_manual.json").unwrap(), dir.join("2026-12-08_114700_manual.json"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn backups_in_the_same_second_get_their_own_names() {
    let dir = scratch("same-second");
    let first = made(&dir, &json!({ "enabled": true }), Reason::Restore, at(8, 0, 0));
    let second = made(&dir, &json!({ "enabled": false }), Reason::Restore, at(8, 0, 0));
    assert_eq!(first.id, "2026-12-08_114700_restore.json");
    assert_eq!(second.id, "2026-12-08_114700_restore_2.json");
    assert_eq!(ids(&dir), [second.id.clone(), first.id.clone()]);
    assert!(read_in(&dir, &first.id).unwrap().enabled && !read_in(&dir, &second.id).unwrap().enabled);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn prune_keeps_seven_daily_twenty_automatic_and_every_manual() {
    let dir = scratch("prune");
    let config = json!({ "version": CURRENT_VERSION });
    for second in 0..10 {
        made(&dir, &config, Reason::Daily, at(8, 0, second));
    }
    let automatic = [Reason::Update, Reason::Import, Reason::Restore, Reason::Schema, Reason::Unreadable];
    for second in 0..25 {
        made(&dir, &config, automatic[second as usize % automatic.len()], at(8, 1, second));
    }
    for second in 0..30 {
        made(&dir, &config, Reason::Manual, at(8, 2, second));
    }
    let all = list_in(&dir);
    let count = |pick: fn(&Backup) -> bool| all.iter().filter(|b| pick(b)).count();
    assert_eq!(count(|b| b.reason == Reason::Daily), 7);
    assert_eq!(count(|b| b.reason.automatic()), 20);
    assert_eq!(count(|b| b.reason == Reason::Manual), 30);
    // The newest of each stay.
    assert!(all.iter().any(|b| b.id == "2026-12-08_114709_daily.json"));
    assert!(!all.iter().any(|b| b.id == "2026-12-08_114702_daily.json"));
    assert!(all.iter().any(|b| b.id == "2026-12-08_114824_unreadable.json"));
    assert!(!all.iter().any(|b| b.id == "2026-12-08_114804_unreadable.json"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_a_backup_made_by_hand_is_deleted() {
    let dir = scratch("delete");
    let config = json!({ "version": CURRENT_VERSION });
    let mine = made(&dir, &config, Reason::Manual, at(8, 0, 0));
    let before_update = made(&dir, &config, Reason::Update, at(8, 0, 1));
    assert!(delete_in(&dir, &before_update.id).is_err());
    delete_in(&dir, &mine.id).unwrap();
    assert_eq!(ids(&dir), [before_update.id]);
    assert!(delete_in(&dir, &mine.id).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

// A backup an older Seam made, by hand, in the shape 0.1 wrote: v1 layouts and no version.
#[test]
fn a_backup_from_an_older_seam_restores_moved_forward() {
    let dir = scratch("older");
    let file = json!({
        "seam_backup": 1,
        "made_at": "2025-03-01T09:00:00+01:00",
        "seam_version": "0.1.0",
        "reason": "manual",
        "config": {
            "enabled": false,
            "restore_session": true,
            "layouts": { "A|B": [{ "a": "A", "b": "B", "side": "Right", "map": { "s": 1.0, "o": 0.0 } }] },
            "seen": ["A|B"]
        }
    });
    std::fs::write(dir.join("2025-03-01_090000_manual.json"), file.to_string()).unwrap();
    let back = read_in(&dir, "2025-03-01_090000_manual.json").unwrap();
    assert_eq!(back.version, CURRENT_VERSION);
    assert!(!back.enabled && back.layouts.is_empty());
    let desk = &back.desks["A|B"];
    assert_eq!(desk.borders.len(), 1);
    assert_eq!(desk.choice().mode, SignInMode::LastSession);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_backup_from_a_newer_seam_restores_without_what_this_one_doesnt_know() {
    let dir = scratch("newer");
    let file = json!({
        "seam_backup": 1,
        "made_at": "2027-06-01T09:00:00+02:00",
        "seam_version": "0.14.0",
        "reason": "update",
        "to_version": "0.15.0",
        "something_new": true,
        "config": {
            "version": CURRENT_VERSION + 1,
            "enabled": false,
            "tray_click": "something_new",
            "zones": { "gap": 14, "a_new_zone_setting": 3 },
            "desks": { "a": { "name": "Home", "sign_in": { "mode": "on_a_schedule" } } }
        }
    });
    std::fs::write(dir.join("2027-06-01_090000_update.json"), file.to_string()).unwrap();
    let listed = list_in(&dir);
    assert_eq!((listed[0].seam_version.as_str(), listed[0].to_version.as_deref()), ("0.14.0", Some("0.15.0")));
    let back = read_in(&dir, "2027-06-01_090000_update.json").unwrap();
    assert!(!back.enabled);
    assert_eq!(back.tray_click, TrayClick::Open);
    assert_eq!(back.zones.gap, 14);
    assert_eq!(back.desks["a"].name, "Home");
    assert_eq!(back.desks["a"].choice().mode, SignInMode::Nothing);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_backup_of_a_file_that_wasnt_json_is_listed_but_not_restored() {
    let dir = scratch("text");
    let kept = made(&dir, &Value::String("not json".into()), Reason::Unreadable, at(8, 0, 0));
    assert!(read_in(&dir, &kept.id).is_err());
    assert_eq!(ids(&dir), [kept.id]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_daily_backup_is_the_file_before_the_first_save_of_the_day() {
    let dir = scratch("daily");
    let config = dir.join("config.json");
    let backups = dir.join(DIR);
    // Nothing saved yet: nothing to keep.
    daily_in(&backups, &config, None, at(8, 0, 0));
    assert!(ids(&backups).is_empty());
    std::fs::write(&config, r#"{"enabled": false}"#).unwrap();
    daily_in(&backups, &config, None, at(9, 0, 0));
    std::fs::write(&config, r#"{"enabled": true}"#).unwrap();
    daily_in(&backups, &config, None, at(9, 5, 0));
    assert_eq!(ids(&backups), ["2026-12-09_114700_daily.json"]);
    assert!(!read_in(&backups, "2026-12-09_114700_daily.json").unwrap().enabled);
    // The next day keeps another.
    daily_in(&backups, &config, None, at(10, 0, 0));
    assert_eq!(ids(&backups).len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}
