use super::*;
use crate::config::DeskScreen;

fn screen(id: &str, x: i32, primary: bool) -> DeskScreen {
    DeskScreen { id: id.into(), number: 1, name: id.into(), rect: [x, 0, 1000, 1000], primary, mm: None }
}

/// Screens side by side, the first being the main one.
fn screens(ids: &[&str]) -> Vec<DeskScreen> {
    ids.iter().enumerate().map(|(i, id)| screen(id, i as i32 * 1000, i == 0)).collect()
}

fn row(app: &str, monitor: &str, zone: u32) -> Value {
    json!({ "exe": format!(r"C:\{app}.exe"), "class": app, "monitor": monitor, "target": { "zone": zone, "span_to": null }, "launch": true })
}

fn ws(id: &str, rows: Vec<Value>) -> Value {
    json!({ "id": id, "name": id, "windows": rows, "zones": { "a": { "template": "columns" } } })
}

/// "home" has two workspaces on screens a and b, "away" none on `away`.
fn config(away: &[&str]) -> Config {
    let mut cfg = Config::default();
    let list = vec![ws("work", vec![row("mail", "a", 1), row("code", "b", 2)]), ws("play", vec![row("game", "a", 1)])];
    cfg.desks.insert("home".into(), Desk { screens: screens(&["a", "b"]), workspaces: list, ..Desk::default() });
    cfg.desks.insert("away".into(), Desk { screens: screens(away), ..Desk::default() });
    cfg
}

fn ids() -> impl FnMut(&[String]) -> String {
    |taken| (1..).map(|n| format!("n{n}")).find(|id| !taken.contains(id)).unwrap()
}

fn following(away: &[&str]) -> (Config, Following) {
    let (mut cfg, mut memory) = (config(away), Following::default());
    memory.follow(&mut cfg, "away", "home", ids()).unwrap();
    (cfg, memory)
}

fn desk<'a>(cfg: &'a Config, sig: &str) -> &'a [Value] {
    &cfg.desks[sig].workspaces
}

fn edit<'a>(cfg: &'a mut Config, sig: &str) -> &'a mut Vec<Value> {
    &mut cfg.desks.get_mut(sig).unwrap().workspaces
}

fn rows<'a>(cfg: &'a mut Config, sig: &str, i: usize) -> &'a mut Vec<Value> {
    edit(cfg, sig)[i]["windows"].as_array_mut().unwrap()
}

fn apps(ws: &Value) -> Vec<&str> {
    rows_of(ws).iter().map(|r| r["class"].as_str().unwrap()).collect()
}

fn names(list: &[Value]) -> Vec<&str> {
    list.iter().map(|w| w["name"].as_str().unwrap()).collect()
}

/// The screen and zone of each row, or 0 for one that keeps its window where it is.
fn places(ws: &Value) -> Vec<(&str, u64)> {
    rows_of(ws).iter().map(|r| (r["monitor"].as_str().unwrap(), r["target"]["zone"].as_u64().unwrap_or(0))).collect()
}

fn reconnect(cfg: &mut Config, memory: &mut Following) -> bool {
    memory.arrived();
    memory.pull(cfg, "away", ids())
}

#[test]
fn every_field_is_shared_or_each_desks_own() {
    // Every field is written out here, so a new one has to be put in one of the lists.
    let rule = Rule {
        exe: "e".into(),
        aumid: Some("a".into()),
        class: "c".into(),
        title_hint: "t".into(),
        monitor: "m".into(),
        target: Target::Zone { zone: 1, span_to: None },
        normal_rect: Some([0.; 4]),
        launch: true,
        pin: Some(Pin::Top),
        shown: Shown::Normal,
        z: 0,
        focused: true,
        delay_ms: 1,
        wait_for_window: true,
        size_px: Some([1, 1]),
        size_mm: Some([1., 1.]),
        captured_on: Some("m".into()),
        place: Some(Place::Folder("f".into())),
        open_with: Some("o".into()),
        item: Some(Item::Folder { folder: "f".into() }),
        stack: Some(0),
        float: true,
        off: true,
        send_to: Some("w".into()),
        row_id: Some("r".into()),
    };
    let workspace = Workspace {
        id: "w".into(),
        name: "n".into(),
        hotkey: Some("k".into()),
        launch_missing: true,
        other_windows: OtherWindows::Close,
        open_windows: OpenWindows::Leave,
        show_all: true,
        windows: vec![rule],
        zones: BTreeMap::from([("m".to_string(), no_zones())]),
        scope: Some("m".into()),
        display: Some(display::DisplaySettings::default()),
        source: Some("s".into()),
    };
    let sorted = |shared: &[&str], own: &[&str]| {
        let mut all: Vec<String> = shared.iter().chain(own).map(|k| k.to_string()).collect();
        all.sort();
        all
    };
    let keys = |v: &Value| {
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let saved = to_value(&workspace);
    assert_eq!(keys(&saved), sorted(SHARED, OWN));
    assert_eq!(keys(&saved["windows"][0]), sorted(ROW_SHARED, ROW_OWN));
}

#[test]
fn a_desk_with_as_many_screens_gets_each_app_on_the_screen_in_its_place() {
    let (cfg, _) = following(&["x", "y"]);
    let (home, away) = (desk(&cfg, "home"), desk(&cfg, "away"));
    assert_eq!(cfg.desks["away"].workspaces_from.as_deref(), Some("home"));
    assert_eq!(names(away), ["work", "play"]);
    assert_eq!(places(&away[0]), [("x", 1), ("y", 2)]);
    assert!(away[0]["zones"]["x"].is_object());
    // Ids stay unique across the desks, and each workspace and row knows its pair.
    assert_eq!((away[0]["id"].as_str(), away[0]["source"].as_str()), (Some("n1"), Some("work")));
    assert_eq!(row_ids(&away[0]), row_ids(&home[0]));
    assert_eq!(row_ids(&home[0]).len(), 2);
    assert_eq!(places(&home[0]), [("a", 1), ("b", 2)]);
    assert!(home[0].get("source").is_none());
}

#[test]
fn a_desk_with_fewer_or_more_screens() {
    let (cfg, _) = following(&["x"]);
    // Nothing is in the place of b, so its app keeps its window where it is.
    assert_eq!(places(&desk(&cfg, "away")[0]), [("x", 1), ("x", 0)]);
    assert_eq!(rows_of(&desk(&cfg, "away")[0])[1]["target"], json!({ "state": "keep" }));
    let (cfg, _) = following(&["x", "y", "z"]);
    assert_eq!(places(&desk(&cfg, "away")[0]), [("x", 1), ("y", 2)]);
}

#[test]
fn a_pull_takes_over_what_changed_and_keeps_the_places() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    // Moved by hand on the second desk, which has a layout of its own.
    rows(&mut cfg, "away", 0)[0]["monitor"] = json!("y");
    edit(&mut cfg, "away")[0]["zones"] = json!({ "y": { "template": "grid" } });
    memory.arrived();
    // On the first desk: rearranged, reordered, renamed, one off, one new, one gone.
    let list = edit(&mut cfg, "home");
    list.swap(0, 1);
    list[1]["name"] = json!("Office");
    list[1]["hotkey"] = json!("Ctrl+1");
    let work = rows(&mut cfg, "home", 1);
    work[0]["target"] = json!({ "zone": 3, "span_to": null });
    work[0]["off"] = json!(true);
    work[0]["delay_ms"] = json!(500);
    work[1] = row("chat", "b", 1);
    work.swap(0, 1);
    edit(&mut cfg, "home").push(ws("new", vec![row("mail", "b", 1)]));
    assert!(memory.pull(&mut cfg, "away", ids()));
    let away = desk(&cfg, "away");
    assert_eq!(names(away), ["play", "Office", "new"]);
    assert_eq!(away[1]["hotkey"], "Ctrl+1");
    assert_eq!(apps(&away[1]), ["chat", "mail"]);
    // The new row is placed, the one that was here stays where it was put here.
    assert_eq!(places(&away[1]), [("y", 1), ("y", 1)]);
    assert_eq!((&away[1]["windows"][1]["off"], &away[1]["windows"][1]["delay_ms"]), (&json!(true), &json!(500)));
    assert_eq!(away[1]["zones"], json!({ "y": { "template": "grid" } }));
    assert_eq!(places(&away[2]), [("y", 1)]);
    // The source's places are as they were set there.
    assert_eq!(places(&desk(&cfg, "home")[1]), [("b", 1), ("a", 3)]);
    // Gone on the source, gone here.
    edit(&mut cfg, "home").remove(0);
    assert!(reconnect(&mut cfg, &mut memory));
    assert_eq!(names(desk(&cfg, "away")), ["Office", "new"]);
}

#[test]
fn a_push_takes_over_what_changed_and_keeps_the_places() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    let list = edit(&mut cfg, "away");
    list.swap(0, 1);
    list[1]["name"] = json!("Office");
    let work = rows(&mut cfg, "away", 1);
    work[0]["monitor"] = json!("y");
    work[0]["target"] = json!({ "zone": 4, "span_to": null });
    work[0]["off"] = json!(true);
    work[1] = row("chat", "y", 2);
    work.swap(0, 1);
    edit(&mut cfg, "away").push(ws("own", vec![row("mail", "x", 1)]));
    edit(&mut cfg, "away").remove(0);
    memory.push(&mut cfg, "away", ids());
    let home = desk(&cfg, "home");
    assert_eq!(names(home), ["Office", "own"]);
    assert_eq!(home[0]["id"], "work");
    assert_eq!(apps(&home[0]), ["chat", "mail"]);
    // The new row went to the screen in the same place, and mail is where it was here.
    assert_eq!(places(&home[0]), [("b", 2), ("a", 1)]);
    assert_eq!(home[0]["windows"][1]["off"], true);
    assert_eq!(places(&home[1]), [("a", 1)]);
    // The new workspace is a pair now, with an id of its own on each desk.
    let away = desk(&cfg, "away");
    assert_eq!(away[1]["source"], home[1]["id"]);
    assert_ne!(away[1]["id"], home[1]["id"]);
    assert_eq!(places(&away[0]), [("y", 2), ("y", 4)]);
}

#[test]
fn doing_it_twice_changes_nothing() {
    let (mut cfg, mut memory) = following(&["x"]);
    rows(&mut cfg, "away", 0).push(row("chat", "x", 2));
    memory.push(&mut cfg, "away", ids());
    let once = cfg.clone();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(cfg.desks, once.desks);
    assert!(!reconnect(&mut cfg, &mut memory));
    assert_eq!(cfg.desks, once.desks);
}

#[test]
fn two_rows_of_the_same_app_keep_to_their_own() {
    let mut cfg = config(&["x", "y"]);
    *rows(&mut cfg, "home", 0) = vec![row("mail", "a", 1), row("mail", "b", 2)];
    let mut memory = Following::default();
    memory.follow(&mut cfg, "away", "home", ids()).unwrap();
    assert_eq!(row_ids(&desk(&cfg, "home")[0]).len(), 2);
    rows(&mut cfg, "away", 0).swap(0, 1);
    rows(&mut cfg, "away", 0)[0]["delay_ms"] = json!(1000);
    memory.push(&mut cfg, "away", ids());
    assert_eq!(places(&desk(&cfg, "home")[0]), [("b", 2), ("a", 1)]);
    // The first one goes: the second keeps its place on both.
    rows(&mut cfg, "away", 0).remove(0);
    memory.push(&mut cfg, "away", ids());
    assert_eq!(places(&desk(&cfg, "home")[0]), [("a", 1)]);
    assert_eq!(places(&desk(&cfg, "away")[0]), [("x", 1)]);
}

#[test]
fn a_row_that_lost_its_id_is_found_by_its_app() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    let before = cfg.clone();
    rows(&mut cfg, "home", 0)[1]["target"] = json!({ "zone": 7, "span_to": null });
    for row in rows(&mut cfg, "away", 0) {
        row.as_object_mut().unwrap().remove("row_id");
    }
    memory.push(&mut cfg, "away", ids());
    assert_eq!(places(&desk(&cfg, "home")[0]), [("a", 1), ("b", 7)]);
    assert_eq!(desk(&cfg, "away"), desk(&before, "away"));
}

#[test]
fn keys_this_build_doesnt_know_stay_on_their_own_desk() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    edit(&mut cfg, "home")[0]["later"] = json!(1);
    rows(&mut cfg, "home", 0)[0]["later"] = json!(2);
    edit(&mut cfg, "away")[0]["other"] = json!(3);
    rows(&mut cfg, "away", 0)[0]["other"] = json!(4);
    rows(&mut cfg, "home", 0)[0]["off"] = json!(true);
    reconnect(&mut cfg, &mut memory);
    rows(&mut cfg, "away", 0)[0]["delay_ms"] = json!(500);
    memory.push(&mut cfg, "away", ids());
    let (home, away) = (&desk(&cfg, "home")[0], &desk(&cfg, "away")[0]);
    assert_eq!((&home["later"], &home["windows"][0]["later"]), (&json!(1), &json!(2)));
    assert_eq!((&away["other"], &away["windows"][0]["other"]), (&json!(3), &json!(4)));
    assert!(home.get("other").is_none() && away.get("later").is_none());
}

#[test]
fn a_workspace_this_build_cant_read_is_left_alone_on_both_desks() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    edit(&mut cfg, "home")[1]["other_windows"] = json!("hide");
    let before = cfg.clone();
    reconnect(&mut cfg, &mut memory);
    memory.push(&mut cfg, "away", ids());
    assert_eq!(cfg.desks, before.desks);
}

#[test]
fn a_follower_that_is_behind_never_replaces_a_newer_source() {
    let (mut cfg, _) = following(&["x", "y"]);
    rows(&mut cfg, "home", 0).push(row("chat", "a", 2));
    // Seam starts: a save before the pull sends nothing.
    let mut memory = Following::default();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(apps(&desk(&cfg, "home")[0]), ["mail", "code", "chat"]);
    assert!(memory.pull(&mut cfg, "away", ids()));
    memory.push(&mut cfg, "away", ids());
    assert_eq!(apps(&desk(&cfg, "home")[0]), ["mail", "code", "chat"]);
    assert_eq!(apps(&desk(&cfg, "away")[0]), ["mail", "code", "chat"]);
    // The same on another desk and back, and after the settings folder was read.
    let wait: [fn(&mut Following); 2] = [Following::arrived, Following::reloaded];
    for (i, wait) in wait.into_iter().enumerate() {
        wait(&mut memory);
        rows(&mut cfg, "home", 0).push(row(&format!("app{i}"), "a", 2));
        memory.push(&mut cfg, "away", ids());
        assert_eq!(rows_of(&desk(&cfg, "home")[0]).len(), 4 + i);
        memory.pull(&mut cfg, "away", ids());
        assert_eq!(rows_of(&desk(&cfg, "away")[0]).len(), 4 + i);
    }
}

#[test]
fn only_the_connected_desk_is_pushed() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    edit(&mut cfg, "away")[0]["name"] = json!("Office");
    memory.push(&mut cfg, "home", ids());
    assert_eq!(names(desk(&cfg, "home")), ["work", "play"]);
}

#[test]
fn a_deleted_workspace_and_row_come_back_on_both_desks_where_they_were() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    // Each desk has places of its own.
    rows(&mut cfg, "home", 0)[0]["monitor"] = json!("b");
    rows(&mut cfg, "home", 0)[1]["target"] = json!({ "zone": 5, "span_to": null });
    rows(&mut cfg, "away", 0)[0]["target"] = json!({ "zone": 6, "span_to": null });
    edit(&mut cfg, "home")[0]["later"] = json!(1);
    memory.push(&mut cfg, "away", ids());
    let before = cfg.clone();
    let list = desk(&cfg, "away").to_vec();
    edit(&mut cfg, "away").remove(0);
    memory.push(&mut cfg, "away", ids());
    assert_eq!(names(desk(&cfg, "home")), ["play"]);
    *edit(&mut cfg, "away") = list.clone();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(cfg.desks, before.desks);
    // A row, then its Undo.
    rows(&mut cfg, "away", 0).remove(1);
    memory.push(&mut cfg, "away", ids());
    assert_eq!(apps(&desk(&cfg, "home")[0]), ["mail"]);
    *edit(&mut cfg, "away") = list;
    memory.push(&mut cfg, "away", ids());
    assert_eq!(cfg.desks, before.desks);
    // On the source, before and after the follower heard of it.
    let list = desk(&cfg, "home").to_vec();
    edit(&mut cfg, "home").remove(0);
    *edit(&mut cfg, "home") = list;
    assert!(!reconnect(&mut cfg, &mut memory));
    assert_eq!(cfg.desks, before.desks);
}

#[test]
fn a_source_that_is_gone_ends_it_and_the_list_stays() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    let list = unpaired(desk(&cfg, "away"));
    cfg.desks.remove("home");
    assert!(reconnect(&mut cfg, &mut memory));
    assert_eq!(cfg.desks["away"].workspaces_from, None);
    assert_eq!(desk(&cfg, "away"), list);
    // Not while another desk is connected, which is another PC's to decide.
    let (mut cfg, mut memory) = following(&["x", "y"]);
    cfg.desks.remove("home");
    memory.arrived();
    assert!(!memory.pull(&mut cfg, "third", ids()));
    assert_eq!(cfg.desks["away"].workspaces_from.as_deref(), Some("home"));
}

#[test]
fn one_level_only() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    cfg.desks.insert("third".into(), Desk { screens: screens(&["q"]), ..Desk::default() });
    assert_eq!(memory.follow(&mut cfg, "third", "away", ids()), Err(FollowError::SourceFollows));
    assert_eq!(follow_sources(&cfg, "third", 1), ["home"]);
    // A desk that others follow can't follow, even once it has no workspaces left.
    cfg.desks.insert("fourth".into(), Desk { workspaces: vec![ws("w", vec![])], ..cfg.desks["third"].clone() });
    edit(&mut cfg, "home").clear();
    assert_eq!(memory.follow(&mut cfg, "home", "fourth", ids()), Err(FollowError::Followed));
    assert!(follow_sources(&cfg, "home", 2).is_empty());
    // Two PCs that chose at once made a chain: the connected end of it stops.
    let (mut cfg, mut memory) = following(&["x", "y"]);
    cfg.desks.insert("third".into(), Desk::default());
    cfg.desks.get_mut("home").unwrap().workspaces_from = Some("third".into());
    assert!(reconnect(&mut cfg, &mut memory));
    assert_eq!(cfg.desks["away"].workspaces_from, None);
    assert_eq!(names(desk(&cfg, "away")), ["work", "play"]);
}

#[test]
fn what_cant_be_followed() {
    let (mut cfg, mut memory) = (config(&["x"]), Following::default());
    let unchanged = cfg.clone();
    assert_eq!(memory.follow(&mut cfg, "away", "nowhere", ids()), Err(FollowError::NoSource));
    assert_eq!(memory.follow(&mut cfg, "away", "away", ids()), Err(FollowError::NoSource));
    assert_eq!(memory.follow(&mut cfg, "home", "away", ids()), Err(FollowError::NoSource));
    assert!(!memory.stop(&mut cfg, "away"));
    assert_eq!(cfg.desks, unchanged.desks);
    cfg.desks.get_mut("home").unwrap().screens.clear();
    assert_eq!(memory.follow(&mut cfg, "away", "home", ids()), Err(FollowError::ScreensUnknown));
    let mut cfg = unchanged;
    edit(&mut cfg, "away").push(ws("mine", vec![]));
    assert_eq!(memory.follow(&mut cfg, "away", "home", ids()), Err(FollowError::HasWorkspaces));
    // Copying is off for a desk that follows, and a copy of a follower's are pairs of nothing.
    let (mut cfg, mut memory) = following(&["x"]);
    assert_eq!(memory.follow(&mut cfg, "away", "home", ids()), Err(FollowError::Following));
    edit(&mut cfg, "away").clear();
    assert_eq!(copy_between(&mut cfg, "home", "away", ids()), Err(CopyError::Following));
    assert!(copy_sources(&cfg, "away", 1).is_empty());
    cfg.desks.insert("third".into(), Desk { screens: screens(&["q"]), ..Desk::default() });
    copy_between(&mut cfg, "home", "third", ids()).unwrap();
    assert_eq!(desk(&cfg, "third"), unpaired(desk(&cfg, "third")));
}

#[test]
fn stopping_keeps_the_list_and_its_undo_goes_on_as_before() {
    let plain = config(&["x", "y"]);
    let (mut cfg, mut memory) = following(&["x", "y"]);
    rows(&mut cfg, "away", 0)[0]["monitor"] = json!("y");
    let before = cfg.clone();
    assert!(memory.stop(&mut cfg, "away"));
    // The source is as it was before anyone followed it.
    assert_eq!(desk(&cfg, "home"), desk(&plain, "home"));
    assert_eq!(names(desk(&cfg, "away")), ["work", "play"]);
    assert_eq!(desk(&cfg, "away"), unpaired(desk(&cfg, "away")));
    edit(&mut cfg, "away").pop();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(names(desk(&cfg, "home")), ["work", "play"]);
    // Changed since, so they are its own.
    assert_eq!(memory.follow(&mut cfg, "away", "home", ids()), Err(FollowError::HasWorkspaces));
    let mut cfg = before.clone();
    memory.stop(&mut cfg, "away");
    assert_eq!(memory.follow(&mut cfg, "away", "home", ids()), Ok(vec!["n1".into(), "n2".into()]));
    assert_eq!(cfg.desks, before.desks);
}

#[test]
fn forgetting_the_source_frees_its_followers_and_undo_brings_it_back() {
    let (cfg, mut memory) = following(&["x", "y"]);
    let home = serde_json::to_value(&cfg.desks["home"]).unwrap();
    let mut next = cfg.patched(&json!({ "desks": { "home": null } })).unwrap();
    memory.patched(&cfg, &mut next);
    assert_eq!(next.desks["away"].workspaces_from, None);
    assert_eq!(names(desk(&next, "away")), ["work", "play"]);
    let mut back = next.patched(&json!({ "desks": { "home": home } })).unwrap();
    memory.patched(&next, &mut back);
    assert_eq!(back.desks, cfg.desks);
    // The follower itself, whose link the patch isn't let carry.
    let mut away = serde_json::to_value(&cfg.desks["away"]).unwrap();
    away.as_object_mut().unwrap().remove("workspaces_from");
    let mut next = cfg.patched(&json!({ "desks": { "away": null } })).unwrap();
    memory.patched(&cfg, &mut next);
    let mut back = next.patched(&json!({ "desks": { "away": away } })).unwrap();
    memory.patched(&next, &mut back);
    assert_eq!(back.desks, cfg.desks);
}

#[test]
fn a_patch_ends_following_and_never_starts_it() {
    let (cfg, mut memory) = following(&["x", "y"]);
    let mut next = cfg.patched(&json!({ "desks": { "away": { "workspaces_from": null } } })).unwrap();
    memory.patched(&cfg, &mut next);
    assert_eq!(next.desks["away"].workspaces_from, None);
    assert_eq!(desk(&next, "away"), unpaired(desk(&cfg, "away")));
    let plain = config(&["x", "y"]);
    let mut next = plain.patched(&json!({ "desks": { "away": { "workspaces_from": "home" } } })).unwrap();
    memory.patched(&plain, &mut next);
    assert_eq!(next.desks, plain.desks);
    let mut next = cfg.patched(&json!({ "desks": { "away": { "workspaces_from": "third" } } })).unwrap();
    memory.patched(&cfg, &mut next);
    assert_eq!(next.desks, cfg.desks);
}

#[test]
fn an_edit_keeps_the_pairs_a_client_left_out() {
    let (cfg, _) = following(&["x", "y"]);
    let old = parse(&desk(&cfg, "away")[0]).unwrap();
    let mut new = old.clone();
    new.unpair();
    new.windows.swap(0, 1);
    new.windows.push(Rule { class: "chat".into(), ..Rule::default() });
    keep_pairs(&old, &mut new);
    assert_eq!(new.source, old.source);
    assert_eq!(new.windows[0].row_id, old.windows[1].row_id);
    assert_eq!(new.windows[1].row_id, old.windows[0].row_id);
    assert_eq!(new.windows[2].row_id, None);
}

#[test]
fn a_startup_command_goes_with_its_row() {
    let mut cfg = config(&["x", "y"]);
    let item = json!({ "kind": "terminal", "tabs": [{ "command_sealed": "abc" }] });
    rows(&mut cfg, "home", 0)[0]["item"] = item.clone();
    let mut memory = Following::default();
    memory.follow(&mut cfg, "away", "home", ids()).unwrap();
    assert_eq!(desk(&cfg, "away")[0]["windows"][0]["item"], item);
}

#[test]
fn a_config_loads_with_and_without_the_fields() {
    let older = serde_json::to_value(config(&["x"])).unwrap();
    assert!(older["desks"]["home"].get("workspaces_from").is_none());
    let read = parse(&older["desks"]["home"]["workspaces"][0]).unwrap();
    assert_eq!((read.source.clone(), read.windows[0].row_id.clone()), (None, None));
    let written = to_value(&read);
    assert!(written.get("source").is_none() && written["windows"][0].get("row_id").is_none());
    let (cfg, _) = following(&["x"]);
    let text = serde_json::to_string(&cfg).unwrap();
    assert_eq!(serde_json::from_str::<Config>(&text).unwrap().desks, cfg.desks);
    // The editor's own reading and writing keeps the pairs.
    let saved = &desk(&cfg, "away")[0];
    assert!(same_saved(
        &to_value(&parse(saved).unwrap()),
        &to_value(&parse(&unpaired(std::slice::from_ref(saved))[0]).unwrap())
    ));
    assert_eq!(to_value(&parse(saved).unwrap())["windows"][0]["row_id"], saved["windows"][0]["row_id"]);
    // An import makes them the desk's own.
    let imported = Config::from_import(text.as_bytes()).unwrap();
    assert_eq!(imported.desks["away"].workspaces_from, None);
    assert_eq!(desk(&imported, "away"), unpaired(desk(&imported, "away")));
    assert_eq!(desk(&imported, "home"), unpaired(desk(&imported, "home")));
}

#[test]
fn an_undo_on_the_source_while_the_follower_is_connected_comes_through() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    // "play" is deleted at home, and the screens change to the follower.
    let before = desk(&cfg, "home").to_vec();
    edit(&mut cfg, "home").pop();
    reconnect(&mut cfg, &mut memory);
    assert_eq!(names(desk(&cfg, "away")), ["work"]);
    // The Undo still showing puts it back at home.
    *edit(&mut cfg, "home") = before.clone();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(desk(&cfg, "home"), before);
    assert_eq!(names(desk(&cfg, "away")), ["work", "play"]);
    // And the next save has nothing left to do.
    let done = cfg.clone();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(cfg.desks, done.desks);
}

#[test]
fn an_undo_on_the_follower_after_it_was_disconnected_isnt_lost() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    let before = desk(&cfg, "away").to_vec();
    edit(&mut cfg, "away").pop();
    memory.push(&mut cfg, "away", ids());
    assert_eq!(names(desk(&cfg, "home")), ["work"]);
    // The screens change to home, and then comes the Undo.
    memory.arrived();
    memory.pull(&mut cfg, "home", ids());
    let mut next = cfg.clone();
    *edit(&mut next, "away") = before;
    memory.patched(&cfg, &mut next);
    memory.push(&mut next, "home", ids());
    reconnect(&mut next, &mut memory);
    assert_eq!(names(desk(&next, "away")), ["work", "play"]);
    memory.push(&mut next, "away", ids());
    assert_eq!(names(desk(&next, "home")), ["work", "play"]);
}

#[test]
fn another_change_never_brings_back_what_the_source_deleted() {
    let (mut cfg, mut memory) = following(&["x", "y"]);
    memory.arrived();
    edit(&mut cfg, "home").pop();
    // Any setting changed while home is connected sends the follower's old list along as it was.
    let mut next = cfg.clone();
    memory.patched(&cfg, &mut next);
    reconnect(&mut next, &mut memory);
    assert_eq!(names(desk(&next, "away")), ["work"]);
}
