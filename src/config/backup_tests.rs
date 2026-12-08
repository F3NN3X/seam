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
    write_in(dir, Kept::json(config), None, (reason, None), stamp).unwrap()
}

/// A backup file as a newer Seam may write one, by hand.
fn written(dir: &Path, id: &str, made_at: &str, reason: &str, config: Value) {
    let file =
        json!({ "seam_backup": 1, "made_at": made_at, "seam_version": "0.11.0", "reason": reason, "config": config });
    std::fs::write(dir.join(id), file.to_string()).unwrap();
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
    let backup =
        write_in(&dir, Kept::json(&config), Some(&shared), (Reason::Update, Some("0.11.1")), at(8, 0, 0)).unwrap();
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
    let strays: [(&str, &[u8]); 4] = [
        ("notes.txt", b"hello"),
        ("junk.json", b"not json"),
        ("other.json", br#"{"enabled": false}"#),
        ("later.json", br#"{"seam_backup": 2, "made_at": "x", "seam_version": "9.0.0", "reason": "manual"}"#),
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
    let refused = [
        "",
        "..",
        "../config.json",
        "a/b.json",
        r"a\b.json",
        "C:x.json",
        "x.txt",
        "a..json",
        "a\n.json",
        "CON.json",
        "nul.json",
        "Com1.json",
        "LPT9.backup.json",
        "aux .json",
        "COM¹.json",
        "lpt³.json",
    ];
    for id in refused {
        assert!(path_of(&dir, id).is_err(), "{id:?}");
        assert!(read_in(&dir, id).is_err() && delete_in(&dir, id).is_err(), "{id:?}");
    }
    assert_eq!(path_of(&dir, "2026-12-08_114700_manual.json").unwrap(), dir.join("2026-12-08_114700_manual.json"));
    assert!(path_of(&dir, "console.json").is_ok() && path_of(&dir, "COM10.json").is_ok());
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
    // The one copy of a file that didn't load, and one a newer Seam made, come first.
    made(&dir, &config, Reason::Unreadable, at(8, 0, 0));
    written(&dir, "2026-12-01_090000_fresh.json", "2026-12-01T09:00:00+01:00", "fresh", config.clone());
    for second in 0..10 {
        made(&dir, &config, Reason::Daily, at(8, 0, second + 1));
    }
    let automatic = [Reason::Update, Reason::Import, Reason::Restore, Reason::Schema];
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
    assert!(all.iter().any(|b| b.id == "2026-12-08_114710_daily.json"));
    assert!(!all.iter().any(|b| b.id == "2026-12-08_114703_daily.json"));
    assert!(all.iter().any(|b| b.id == "2026-12-08_114824_update.json"));
    assert!(!all.iter().any(|b| b.id == "2026-12-08_114804_update.json"));
    // 25 automatic backups later, the file that didn't load and the newer Seam's backup are still there.
    assert!(all.iter().any(|b| b.id == "2026-12-08_114700_unreadable.json"));
    assert!(all.iter().any(|b| b.id == "2026-12-01_090000_fresh.json" && b.reason == Reason::Unknown));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_backup_with_a_reason_a_newer_seam_gave_is_listed_restored_and_kept() {
    let dir = scratch("unknown-reason");
    written(&dir, "2027-01-01_090000_cloud.json", "2027-01-01T09:00:00+01:00", "cloud", json!({ "enabled": false }));
    let listed = list_in(&dir);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].reason, Reason::Unknown);
    assert!(!read_in(&dir, &listed[0].id).unwrap().enabled);
    assert!(delete_in(&dir, &listed[0].id).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

// The clock or the time zone can go back: the newest is the one made last, whatever its name says.
#[test]
fn the_newest_is_by_when_it_was_made_whatever_the_clock_did() {
    let dir = scratch("order");
    let config = json!({});
    // Daylight saving ends: 02:30 comes twice, first at +02:00, then at +01:00.
    written(&dir, "2026-10-25_023000_daily.json", "2026-10-25T02:30:00+02:00", "daily", config.clone());
    written(&dir, "2026-10-25_023000_daily_2.json", "2026-10-25T02:30:00+01:00", "daily", config.clone());
    // An hour earlier by the name, but later than both: it was made in another time zone.
    written(&dir, "2026-10-25_013500_manual.json", "2026-10-25T01:35:00-01:00", "manual", config.clone());
    // A time that doesn't read counts as the oldest.
    written(&dir, "2099-01-01_000000_manual.json", "someday", "manual", config);
    assert_eq!(
        ids(&dir),
        [
            "2026-10-25_013500_manual.json",
            "2026-10-25_023000_daily_2.json",
            "2026-10-25_023000_daily.json",
            "2099-01-01_000000_manual.json"
        ]
    );
    assert_eq!(instant("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(instant("2026-12-08T11:47:03+01:00"), Some(1_796_726_823));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_daily_backup_is_kept_when_the_clock_goes_back_a_day() {
    let dir = scratch("clock-back");
    let config = dir.join("config.json");
    let backups = dir.join(DIR);
    std::fs::write(&config, r#"{"enabled": false}"#).unwrap();
    daily_in(&backups, &config, None, at(9, 0, 0));
    daily_in(&backups, &config, None, at(8, 0, 0));
    assert_eq!(ids(&backups), ["2026-12-09_114700_daily.json", "2026-12-08_114700_daily.json"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_write_takes_its_name_first_and_stale_temp_files_go() {
    let dir = scratch("tmp");
    // Another process took the name this second: this backup takes the next one.
    std::fs::write(dir.join("2026-12-08_114700_manual.json"), b"").unwrap();
    let mine = made(&dir, &json!({}), Reason::Manual, at(8, 0, 0));
    assert_eq!(mine.id, "2026-12-08_114700_manual_2.json");
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    // A temp file a crash left a day ago goes at the next prune, and a fresh one stays.
    let (old, new) =
        (dir.join("2026-12-07_090000_daily.4242.json.tmp"), dir.join("2026-12-08_090000_daily.42.json.tmp"));
    std::fs::write(&old, b"half").unwrap();
    std::fs::write(&new, b"half").unwrap();
    // So does an empty name a crash left taken, but not a fresh one, and never a file with something in it.
    let (old_claim, new_claim, old_junk) =
        (dir.join("2026-12-07_090000_manual.json"), dir.join("2026-12-08_090000_manual.json"), dir.join("notes.json"));
    std::fs::write(&old_claim, b"").unwrap();
    std::fs::write(&new_claim, b"").unwrap();
    std::fs::write(&old_junk, b"mine").unwrap();
    let two_days_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
    for file in [&old, &old_claim, &old_junk] {
        std::fs::File::options().write(true).open(file).unwrap().set_modified(two_days_ago).unwrap();
    }
    prune_locked(&dir);
    assert!(!old.exists() && new.exists());
    assert!(!old_claim.exists() && new_claim.exists() && old_junk.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_didnt_load_is_kept_once_and_the_oldest_copy_always_stays() {
    let dir = scratch("unreadable-cap");
    let (first, second) = (json!({ "a": 1 }), json!({ "a": 2 }));
    keep_unreadable(&dir, Kept::json(&first)).unwrap();
    keep_unreadable(&dir, Kept::json(&second)).unwrap();
    // Going back to the first file, as switching between two Seams does, keeps no third copy.
    keep_unreadable(&dir, Kept::json(&first)).unwrap();
    keep_unreadable(&dir, Kept::bytes(b"not json")).unwrap();
    keep_unreadable(&dir, Kept::bytes(b"not json")).unwrap();
    assert_eq!(list_in(&dir).len(), 3);
    let _ = std::fs::remove_dir_all(&dir);

    let dir = scratch("unreadable-cap");
    for second in 0..55 {
        made(&dir, &json!({ "n": second }), Reason::Unreadable, at(8, 0, second));
    }
    let left = ids(&dir);
    assert_eq!(left.len(), 51);
    assert_eq!(left.last().map(String::as_str), Some("2026-12-08_114700_unreadable.json"));
    assert_eq!(left.first().map(String::as_str), Some("2026-12-08_114754_unreadable.json"));
    assert!(!left.iter().any(|id| id == "2026-12-08_114704_unreadable.json"));
    assert!(left.iter().any(|id| id == "2026-12-08_114705_unreadable.json"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_file_level_backup_needs_a_file_and_keeps_every_byte() {
    let dir = scratch("from-disk");
    let (config, backups) = (dir.join("config.json"), dir.join(DIR));
    assert!(create_in(&backups, &config, None, (Reason::Update, Some("0.11.1")), at(8, 0, 0)).is_err());
    std::fs::write(&config, r#"{"enabled": false}"#).unwrap();
    let made = create_in(&backups, &config, None, (Reason::Update, Some("0.11.1")), at(8, 0, 1)).unwrap();
    assert_eq!(made.to_version.as_deref(), Some("0.11.1"));
    assert!(!read_in(&backups, &made.id).unwrap().enabled);
    std::fs::write(&config, [0xff, 0xfe, 0x00, 0x7b, b'!']).unwrap();
    let made = create_in(&backups, &config, None, (Reason::Update, None), at(8, 0, 2)).unwrap();
    let file = read_file(&backups, &made.id).unwrap();
    assert_eq!((file["config"].clone(), file["original"].clone()), (json!(null), json!("//4AeyE=")));
    assert!(read_in(&backups, &made.id).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn base64_is_the_standard_padded_alphabet() {
    let cases: [(&[u8], &str); 5] =
        [(b"", ""), (b"f", "Zg=="), (b"fo", "Zm8="), (b"foo", "Zm9v"), (b"foobar", "Zm9vYmFy")];
    for (bytes, encoded) in cases {
        assert_eq!(base64(bytes), encoded);
    }
}

#[test]
fn a_restore_keeps_this_pcs_folder_and_its_sealed_commands() {
    let dir = scratch("taken-over");
    let tab = json!({ "profile": "P", "command_sealed": "c2Vh" });
    let workspace =
        json!({ "id": "w", "windows": [{ "exe": "C:\\wt.exe", "item": { "kind": "terminal", "tabs": [tab] } }] });
    let config = json!({
        "version": CURRENT_VERSION,
        "config_folder": "D:\\Old",
        "sync": { "pc": "OTHER", "at": 1 },
        "desks": { "a": { "workspaces": [workspace.clone()] } }
    });
    let backup = made(&dir, &config, Reason::Manual, at(8, 0, 0));
    let current = Config { config_folder: Some(r"E:\Now".into()), ..Config::default() };
    let next = taken_over(read_in(&dir, &backup.id).unwrap(), &current);
    assert_eq!(next.config_folder.as_deref(), Some(r"E:\Now"));
    assert!(next.sync.is_none());
    assert_eq!(next.desks["a"].workspaces, vec![workspace]);
    let without_folder = taken_over(read_in(&dir, &backup.id).unwrap(), &Config::default());
    assert!(without_folder.config_folder.is_none());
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
    // What this version took is in its own shape, so a settings folder doesn't read it as from a newer Seam.
    assert_eq!(back.version, CURRENT_VERSION);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_backup_of_a_file_that_wasnt_json_is_listed_but_not_restored() {
    let dir = scratch("text");
    let kept = write_in(&dir, Kept::bytes(b"not json"), None, (Reason::Unreadable, None), at(8, 0, 0)).unwrap();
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

#[test]
fn a_failed_backup_is_remembered_until_the_next_one_is_written() {
    let health = Mutex::new(Health::default());
    let dir = scratch("health");
    let good = made(&dir, &json!({ "a": 1 }), Reason::Daily, at(8, 0, 0));
    let failed = noted_in(&health, Err("Access is denied".into()), Reason::Daily, at(8, 1, 0));
    assert!(failed.is_err());
    let now = health.lock().unwrap().clone();
    let failure = now.failed.unwrap();
    assert_eq!((failure.reason, failure.error.as_str()), (Reason::Daily, "Access is denied"));
    assert_eq!(failure.at, "2026-12-08T11:48:00+01:00");
    assert_eq!(now.last_good, None);
    assert_eq!(noted_in(&health, Ok(good.clone()), Reason::Daily, at(8, 2, 0)).unwrap(), good);
    let now = health.lock().unwrap().clone();
    assert_eq!((now.failed, now.last_good), (None, Some(good.made_at)));
    // A failure after a good one keeps when that was.
    let _ = noted_in(&health, Err("Disk full".into()), Reason::Manual, at(8, 3, 0));
    let now = health.lock().unwrap().clone();
    assert!(now.failed.is_some() && now.last_good.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn creating_a_backup_notes_a_missing_file_and_then_a_good_one() {
    let health = Mutex::new(Health::default());
    let dir = scratch("create-health");
    let config = dir.join("config.json");
    assert!(create_in_with(&health, &dir, &config, None, (Reason::Manual, None), at(8, 0, 0)).is_err());
    assert_eq!(health.lock().unwrap().failed.as_ref().map(|f| f.reason), Some(Reason::Manual));
    std::fs::write(&config, "{}").unwrap();
    let good = create_in_with(&health, &dir, &config, None, (Reason::Manual, None), at(8, 1, 0)).unwrap();
    let now = health.lock().unwrap().clone();
    assert_eq!((now.failed, now.last_good), (None, Some(good.made_at)));
    let _ = std::fs::remove_dir_all(&dir);
}
