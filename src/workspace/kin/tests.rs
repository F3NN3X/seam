use super::*;
use crate::config::{ScreenInUse, SignIn, TileScreen, Wallpaper};
use crate::geom::{EdgeMap, Side};
use crate::margins::Margins;
use crate::workspace::display::{DisplaySettings, SavedScreen};
use crate::workspace::preset::DisplayPreset;

const LEFT: &str = r"\\?\DISPLAY#DEL0001#5&1d2c24af&0&UID4353#{e6f07b5f}";
const MAIN: &str = r"\\?\DISPLAY#AUS0001#5&1d2c24af&0&UID4354#{e6f07b5f}";
const RIGHT: &str = r"\\?\DISPLAY#DEL0002#5&1d2c24af&0&UID4355#{e6f07b5f}";
/// The panel that was swapped on 27 December, and the one that took its place on the same connector.
const IPS: &str = r"\\?\DISPLAY#IPS0001#5&1d2c24af&0&UID4352#{e6f07b5f}";
const RTK: &str = r"\\?\DISPLAY#RTKBC32#5&1d2c24af&0&UID4352#{e6f07b5f}";
const XBOX: &str = r"\\?\DISPLAY#VIRTUAL#1&2&0&UID9#{e6f07b5f}";

/// The screens in a row, each 1000 pixels wide, with the main one named `MAIN`.
fn screens(ids: &[&str]) -> Vec<DeskScreen> {
    let screen = |(i, id): (usize, &&str)| DeskScreen {
        id: id.to_string(),
        number: i as u32 + 1,
        name: format!("screen {i}"),
        rect: [i as i32 * 1000, 0, 1000, 1000],
        primary: *id == MAIN,
        mm: None,
    };
    ids.iter().enumerate().map(screen).collect()
}

fn border(a: &str, b: &str) -> SavedBorder {
    let map = EdgeMap { s: 1.5, o: 10.0 };
    SavedBorder { a: a.into(), b: b.into(), side: Side::Right, map, glued: false, not_on_desk: false }
}

fn saved(hdr: bool) -> SavedScreen {
    SavedScreen { hdr: Some(hdr), brightness: Some(40), ..SavedScreen::default() }
}

fn picture(path: &str) -> Wallpaper {
    Wallpaper { path: path.into(), ..Wallpaper::default() }
}

fn pictures(on: &[(&str, &str)]) -> WallpaperSet {
    WallpaperSet { screens: on.iter().map(|(s, p)| (s.to_string(), picture(p))).collect(), span: None }
}

fn settings() -> DisplaySettings {
    let screens = [("ips-key", saved(true)), ("main-key", saved(false))];
    DisplaySettings {
        on: true,
        screens: screens.into_iter().map(|(k, s)| (k.to_string(), s)).collect(),
        ..DisplaySettings::default()
    }
}

/// A desk of `ids` with one of everything on the first two of `on`: `on[0]` and `on[1]`.
fn full(ids: &[&str], on: [&str; 2]) -> Desk {
    let [a, b] = on;
    let row = |app: &str, m: &str| json!({ "exe": format!(r"C:\{app}.exe"), "class": app, "monitor": m, "target": { "zone": 1, "span_to": null }, "launch": true });
    let work = json!({
        "id": "work", "name": "Work", "windows": [row("mail", a), row("code", b)],
        "zones": { a: { "template": "columns" } }, "display": settings(), "from_newer": 1
    });
    let play = json!({ "id": "play", "name": "Play", "windows": [row("game", a)], "scope": a });
    Desk {
        name: "Default".into(),
        last_seen: 5,
        screens: screens(ids),
        workspaces: vec![work, play],
        zones: [(a.to_string(), json!({ "template": "rows" })), (b.to_string(), json!({ "template": "grid" }))].into(),
        margins: [(a.to_string(), Margins { top: 7, ..Margins::default() })].into(),
        tiling: [(a.to_string(), TileScreen { desktops: vec!["d1".into()], ..TileScreen::default() })].into(),
        wallpaper: pictures(&[(a, "a.png"), (b, "b.png")]),
        workspace_wallpapers: [("work".to_string(), pictures(&[(a, "work.png")]))].into(),
        screen_gap_mm: 12,
        display_presets: vec![DisplayPreset {
            id: "p1".into(),
            name: "Night".into(),
            settings: settings(),
            hotkey: Some("Ctrl+Alt+N".into()),
        }],
        default_workspace: Some("work".into()),
        sign_in: Some(SignIn { mode: SignInMode::Workspace, workspace: Some("work".into()), ask: false }),
        borders: vec![border(LEFT, MAIN), border(MAIN, RIGHT), border(RIGHT, IPS)],
        lined_up_at: Some(99),
        active_workspace: Some("work".into()),
        previous_workspace: Some("play".into()),
        screen_in_use: [(a.to_string(), ScreenInUse { workspace: Some("play".into()), previous: None })].into(),
        ..Desk::default()
    }
}

fn new_desk(ids: &[&str]) -> Desk {
    Desk { name: "AUS + 3 more".into(), last_seen: 9, screens: screens(ids), ..Desk::default() }
}

/// "old" has its setup on `old`, and "here" is bare on `here`.
fn config(old: Desk, here: &[&str]) -> Config {
    let mut cfg = Config::default();
    cfg.desks.insert("old".into(), old);
    cfg.desks.insert("here".into(), new_desk(here));
    cfg
}

/// The case of 27 December.
fn swapped() -> Config {
    config(full(&[LEFT, MAIN, RIGHT, IPS], [IPS, MAIN]), &[LEFT, MAIN, RIGHT, RTK])
}

fn ids() -> impl FnMut(&[String]) -> String {
    |taken| (1..).map(|n| format!("n{n}")).find(|id| !taken.contains(id)).unwrap()
}

fn take(cfg: &mut Config, memory: &mut Following) -> Result<Kept, KeepError> {
    let keys = HashSet::from(["main-key".to_string(), "rtk-key".to_string()]);
    let from = find(cfg, "here").map_or_else(|| "old".into(), |k| k.sig);
    keep(cfg, memory, "here", &from, Facts { default_name: "AUS + 3 more", keys: &keys }, ids())
}

fn text(cfg: &Config, sig: &str) -> String {
    serde_json::to_string(&cfg.desks[sig]).unwrap()
}

fn found(cfg: &Config) -> Option<(String, Change)> {
    find(cfg, "here").map(|k| (k.sig, k.change))
}

#[test]
fn a_swapped_panel_on_the_same_connector_is_a_replaced_screen() {
    let kin = find(&swapped(), "here").unwrap();
    assert_eq!(kin, Kin { sig: "old".into(), name: "Default".into(), change: Change::Replaced });
    assert_eq!(connector(IPS), connector(RTK));
    assert_eq!(connector(IPS), Some("5&1d2c24af&0&UID4352"));
}

#[test]
fn each_kind_of_change_is_told_apart() {
    let old = |ids: &[&str]| full(ids, [MAIN, LEFT]);
    let kind = |known: &[&str], here: &[&str]| found(&config(old(known), here)).map(|(_, change)| change);
    // A replaced screen on another connector counts too.
    assert_eq!(kind(&[LEFT, MAIN, IPS], &[LEFT, MAIN, XBOX]), Some(Change::Replaced));
    assert_eq!(kind(&[LEFT, MAIN, RIGHT, IPS], &[LEFT, MAIN]), Some(Change::Removed));
    assert_eq!(kind(&[LEFT, MAIN], &[LEFT, MAIN, XBOX]), Some(Change::Added));
    // Two replaced at once, one swapped and one gone, and the only screen swapped.
    assert_eq!(kind(&[LEFT, MAIN, RIGHT, IPS], &[LEFT, MAIN, RTK, XBOX]), None);
    assert_eq!(kind(&[LEFT, MAIN, RIGHT, IPS], &[LEFT, MAIN, RTK]), None);
    assert_eq!(kind(&[MAIN], &[RTK]), None);
}

#[test]
fn only_virtual_screens_share_nothing_with_a_desk() {
    assert_eq!(found(&config(full(&[LEFT, MAIN], [MAIN, LEFT]), &[XBOX])), None);
}

#[test]
fn the_best_match_is_preferred() {
    let here = [LEFT, MAIN, RTK];
    let mut cfg = config(Desk::default(), &here);
    let mut add = |sig: &str, ids: &[&str], last_seen: u64| {
        cfg.desks.insert(sig.into(), Desk { last_seen, ..full(ids, [MAIN, LEFT]) });
        found(&cfg).unwrap().0
    };
    assert_eq!(add("added-1", &[MAIN], 900), "added-1");
    // More screens in common, then seen last.
    assert_eq!(add("added-2", &[MAIN, LEFT], 100), "added-2");
    assert_eq!(add("added-3", &[MAIN, RTK], 200), "added-3");
    // With as many in common, a replaced screen comes before an added one.
    assert_eq!(add("replaced", &[LEFT, MAIN, XBOX], 50), "replaced");
    assert_eq!(add("replaced-later", &[LEFT, MAIN, RIGHT], 60), "replaced-later");
    // The same connector makes it certain, whenever the desk was seen.
    assert_eq!(add("same-connector", &[LEFT, MAIN, IPS], 2), "same-connector");
    // The desk that has every screen here is the one that lost one, not an old one with another panel.
    assert_eq!(add("removed", &[LEFT, MAIN, RTK, RIGHT], 1), "removed");
}

#[test]
fn a_known_desk_needs_screens_and_something_worth_keeping() {
    let here = [LEFT, MAIN];
    let known = |desk: Desk| found(&config(Desk { screens: screens(&[LEFT, MAIN, IPS]), ..desk }, &here)).is_some();
    assert!(!known(Desk { borders: vec![border(LEFT, MAIN)], ..Desk::default() }));
    assert!(known(Desk { workspaces: vec![json!({ "id": "w", "name": "W" })], ..Desk::default() }));
    assert!(known(Desk { display_presets: vec![DisplayPreset::default()], ..Desk::default() }));
    let zones = |screen: &str| Desk { zones: [(screen.to_string(), json!({}))].into(), ..Desk::default() };
    assert!(known(zones(MAIN)));
    // All it has is for the screen that is gone.
    assert!(!known(zones(IPS)));
    assert!(!known(Desk { wallpaper: pictures(&[(IPS, "x.png")]), ..Desk::default() }));
    assert!(known(Desk { wallpaper: pictures(&[(MAIN, "x.png")]), ..Desk::default() }));
    assert!(known(Desk { margins: [(MAIN.to_string(), Margins::default())].into(), ..Desk::default() }));
    let unknown = Desk { screens: Vec::new(), ..full(&[], [MAIN, LEFT]) };
    assert_eq!(found(&config(unknown, &here)), None);
}

#[test]
fn a_desk_with_a_setup_of_its_own_is_neither_offered_one_nor_given_one() {
    let mut own = vec![Desk { workspaces_from: Some("x".into()), ..Desk::default() }];
    let has = full(&[], [MAIN, LEFT]);
    own.push(Desk { workspaces: has.workspaces, ..Desk::default() });
    own.push(Desk { zones: has.zones, ..Desk::default() });
    own.push(Desk { margins: has.margins, ..Desk::default() });
    own.push(Desk { wallpaper: has.wallpaper, ..Desk::default() });
    own.push(Desk { display_presets: has.display_presets, ..Desk::default() });
    for desk in own {
        let mut cfg = swapped();
        cfg.desks.insert("here".into(), Desk { screens: screens(&[LEFT, MAIN, RIGHT, RTK]), ..desk });
        assert_eq!(found(&cfg), None);
        let before = cfg.desks.clone();
        assert_eq!(take(&mut cfg, &mut Following::default()).unwrap_err(), KeepError::NotBare);
        assert_eq!(cfg.desks, before);
    }
}

#[test]
fn only_the_match_is_taken_over() {
    let mut cfg = swapped();
    cfg.desks.insert("other".into(), full(&[LEFT, MAIN], [MAIN, LEFT]));
    let before = cfg.desks.clone();
    let keys = HashSet::new();
    for from in ["other", "here", "nowhere"] {
        let facts = Facts { default_name: "", keys: &keys };
        let refused = keep(&mut cfg, &mut Following::default(), "here", from, facts, ids());
        assert_eq!(refused.unwrap_err(), KeepError::NotTheMatch, "{from}");
    }
    assert_eq!(cfg.desks, before);
}

#[test]
fn a_replaced_screens_things_are_all_on_the_new_one() {
    let mut cfg = swapped();
    let old = text(&cfg, "old");
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert_eq!(text(&cfg, "old"), old, "the old desk is as it was");
    assert_eq!(kept.ids, ["n1", "n2"]);

    let desk = &cfg.desks["here"];
    assert_eq!(desk.workspaces_from, None);
    let (work, play) = (&desk.workspaces[0], &desk.workspaces[1]);
    assert_eq!((&work["id"], &work["name"], &play["id"]), (&json!("n1"), &json!("Work"), &json!("n2")));
    assert_eq!((&work["windows"][0]["monitor"], &work["windows"][1]["monitor"]), (&json!(RTK), &json!(MAIN)));
    assert_eq!(work["windows"][0]["target"]["zone"], 1);
    assert_eq!(work["zones"], json!({ RTK: { "template": "columns" } }));
    assert_eq!(work["from_newer"], 1);
    assert_eq!(play["scope"], RTK);
    // Another panel can't be assumed to take the old one's mode, HDR and brightness.
    let keys = |v: &Value| v["screens"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&work["display"]), ["main-key"]);
    assert_eq!(work["display"]["on"], true);
    let preset = &desk.display_presets[0];
    assert_eq!((preset.id.as_str(), preset.name.as_str(), preset.hotkey.is_some()), ("p1", "Night", true));
    assert_eq!(preset.settings.screens.keys().collect::<Vec<_>>(), ["main-key"]);

    assert_eq!(desk.zones[RTK], json!({ "template": "rows" }));
    assert_eq!(desk.zones[MAIN], json!({ "template": "grid" }));
    assert_eq!(desk.margins.keys().collect::<Vec<_>>(), [RTK]);
    assert!(desk.tiling[RTK].on("d1") && desk.tiling.len() == 1);
    assert_eq!(desk.wallpaper, pictures(&[(RTK, "a.png"), (MAIN, "b.png")]));
    assert_eq!(desk.workspace_wallpapers, [("n1".to_string(), pictures(&[(RTK, "work.png")]))].into());
    assert_eq!(desk.screen_gap_mm, 12);
    assert_eq!(desk.default_workspace.as_deref(), Some("n1"));
    let sign_in = SignIn { mode: SignInMode::Workspace, workspace: Some("n1".into()), ask: false };
    assert_eq!(desk.sign_in, Some(sign_in));
    assert_eq!(desk.name, "Default 2");
    // The new screen's border is for Line Up.
    assert_eq!(desk.borders, [border(LEFT, MAIN), border(MAIN, RIGHT)]);
    assert_eq!(desk.lined_up_at, Some(99));
    // Nothing is in use, so nothing starts and no window moves.
    assert_eq!((&desk.active_workspace, &desk.previous_workspace), (&None, &None));
    assert!(desk.screen_in_use.is_empty());
    assert_eq!((desk.last_seen, desk.screens.len()), (9, 4));
    assert_eq!(found(&cfg), None, "it isn't offered twice");
}

/// The borders of the known desk of 27 December, with the way each held the pointer.
fn held() -> Config {
    let mut cfg = swapped();
    let glued = SavedBorder { glued: true, ..border(RIGHT, IPS) };
    cfg.desks.get_mut("old").unwrap().borders = vec![SavedBorder { glued: true, ..border(LEFT, MAIN) }, glued];
    cfg
}

#[test]
fn a_replaced_screens_glue_waits_for_line_up() {
    let mut cfg = held();
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert_eq!(kept.glue, [(RIGHT.to_string(), RTK.to_string())]);
    // Nothing was measured at the new screen, so no border is made up for it.
    assert_eq!(cfg.desks["here"].borders, [SavedBorder { glued: true, ..border(LEFT, MAIN) }]);
}

#[test]
fn a_border_lined_up_here_already_keeps_its_lines_and_is_glued_as_before() {
    let mut cfg = held();
    let mut own = border(RTK, RIGHT);
    (own.side, own.map) = (Side::Left, EdgeMap { s: 0.5, o: 3.0 });
    let off = SavedBorder { not_on_desk: true, ..border(LEFT, MAIN) };
    cfg.desks.get_mut("here").unwrap().borders = vec![own.clone(), off.clone()];
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert_eq!(cfg.desks["here"].borders, [SavedBorder { glued: true, ..own }, off]);
    assert!(kept.glue.is_empty());
}

#[test]
fn a_replaced_screens_edge_that_stopped_the_pointer_still_does() {
    let mut cfg = swapped();
    let off = SavedBorder { not_on_desk: true, ..border(RIGHT, IPS) };
    cfg.desks.get_mut("old").unwrap().borders = vec![off];
    take(&mut cfg, &mut Following::default()).unwrap();
    let map = EdgeMap { s: 1.0, o: 0.0 };
    assert_eq!(cfg.desks["here"].borders, [SavedBorder { map, not_on_desk: true, ..border(RIGHT, RTK) }]);
    assert_eq!(cfg.desks["here"].lined_up_at, None);
}

#[test]
fn how_an_edge_held_the_pointer_is_left_behind_when_the_new_screen_is_elsewhere() {
    let mut cfg = held();
    let here = cfg.desks.get_mut("here").unwrap();
    // Below the screen it was to the right of.
    here.screens.iter_mut().find(|s| s.id == RTK).unwrap().rect = [2000, 1000, 1000, 1000];
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert!(kept.glue.is_empty());
}

#[test]
fn with_a_screen_removed_the_desk_follows_and_takes_what_is_on_both() {
    // The first of everything is on the screen that is gone, the second on the main one.
    let mut cfg = config(full(&[LEFT, MAIN, RIGHT, IPS], [IPS, MAIN]), &[LEFT, MAIN, RIGHT]);
    let mut memory = Following::default();
    let old = cfg.desks["old"].clone();
    let kept = take(&mut cfg, &mut memory).unwrap();
    assert_eq!(kept.change, Change::Removed);
    let desk = &cfg.desks["here"];
    assert_eq!(desk.workspaces_from.as_deref(), Some("old"));
    assert_eq!((&desk.workspaces[0]["source"], &desk.workspaces[0]["id"]), (&json!("work"), &json!("n1")));
    // The app of the screen that is gone stays where it is.
    assert_eq!(desk.workspaces[0]["windows"][0]["target"], json!({ "state": "keep" }));
    assert_eq!(desk.workspaces[0]["windows"][1]["target"]["zone"], 1);
    assert_eq!(desk.workspaces[0]["display"]["screens"].as_object().unwrap().len(), 1);
    assert_eq!(desk.zones.keys().collect::<Vec<_>>(), [MAIN]);
    assert_eq!(desk.wallpaper, pictures(&[(MAIN, "b.png")]));
    assert!(desk.margins.is_empty() && desk.tiling.is_empty() && desk.workspace_wallpapers.is_empty());
    assert_eq!(desk.default_workspace.as_deref(), Some("n1"));
    assert_eq!(desk.name, "Default 2");
    assert_eq!(desk.borders, [border(LEFT, MAIN), border(MAIN, RIGHT)]);

    // All the old desk gains is the ids that pair its rows, and a save sends it nothing else.
    memory.push(&mut cfg, "here", ids());
    let now = &cfg.desks["old"];
    assert_eq!(unpaired(&now.workspaces), old.workspaces);
    assert_eq!(Desk { workspaces: old.workspaces.clone(), ..now.clone() }, old);
}

#[test]
fn with_a_screen_added_the_desk_follows_and_the_new_screen_has_nothing() {
    let mut cfg = config(full(&[LEFT, MAIN], [LEFT, MAIN]), &[LEFT, MAIN, XBOX]);
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert_eq!(kept.change, Change::Added);
    let desk = &cfg.desks["here"];
    assert_eq!(desk.workspaces_from.as_deref(), Some("old"));
    assert_eq!(desk.zones.keys().collect::<HashSet<_>>(), HashSet::from([&LEFT.to_string(), &MAIN.to_string()]));
    assert_eq!(desk.workspace_wallpapers["n1"], pictures(&[(LEFT, "work.png")]));
    assert!(desk.margins.contains_key(LEFT) && desk.tiling.contains_key(LEFT));
}

#[test]
fn a_desk_that_may_not_be_followed_is_copied() {
    let mut old = full(&[LEFT, MAIN, IPS], [MAIN, LEFT]);
    // It follows a desk that is gone, so there is none to share with.
    old.workspaces_from = Some("home".into());
    old.workspaces[0]["source"] = json!("s");
    let mut cfg = config(old, &[LEFT, MAIN]);
    let before = text(&cfg, "old");
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    let desk = &cfg.desks["here"];
    assert_eq!((kept.change, &desk.workspaces_from, desk.workspaces.len()), (Change::Removed, &None, 2));
    assert!(desk.workspaces[0].get("source").is_none());
    assert_eq!(text(&cfg, "old"), before);
}

/// "old" follows "home", and both have moved a window since.
fn sharing(here: &[&str]) -> (Config, Following) {
    let mut cfg = config(new_desk(&[LEFT, MAIN, RIGHT, IPS]), here);
    cfg.desks.insert("home".into(), full(&[XBOX, MAIN], [XBOX, MAIN]));
    let mut memory = Following::default();
    memory.follow(&mut cfg, "old", "home", ids()).unwrap();
    let old = cfg.desks.get_mut("old").unwrap();
    old.name = "Default".into();
    old.workspaces[0]["windows"][0]["monitor"] = json!(IPS);
    old.workspaces[0]["windows"][0]["target"] = json!({ "zone": 7, "span_to": null });
    memory.arrived();
    (cfg, memory)
}

#[test]
fn a_desk_that_follows_another_goes_on_sharing_after_a_swap() {
    for (here, change) in [(vec![LEFT, MAIN, RIGHT, RTK], Change::Replaced), (vec![LEFT, MAIN, RIGHT], Change::Removed)]
    {
        let (mut cfg, mut memory) = sharing(&here);
        let (old, bare) = (text(&cfg, "old"), text(&cfg, "here"));
        let count = cfg.desks["home"].workspaces.len();
        let kept = take(&mut cfg, &mut memory).unwrap();
        assert_eq!((kept.change, kept.ids.len()), (change, count));
        let desk = &cfg.desks["here"];
        assert_eq!(desk.workspaces_from.as_deref(), Some("home"));
        // The place is the old desk's, on the new screen, and not home's.
        let place = &desk.workspaces[0]["windows"][0];
        if change == Change::Replaced {
            assert_eq!((&place["monitor"], &place["target"]["zone"]), (&json!(RTK), &json!(7)));
        }
        assert_eq!(text(&cfg, "old"), old);
        // An app taken off here goes at home too.
        let mut edited = cfg.clone();
        edited.desks.get_mut("here").unwrap().workspaces.pop();
        memory.push(&mut edited, "here", ids());
        assert_eq!(edited.desks["home"].workspaces.len(), count - 1);
        undo(&mut cfg, &mut memory, &kept).unwrap();
        assert_eq!((text(&cfg, "old"), text(&cfg, "here")), (old, bare));
    }
}

#[test]
fn a_desk_others_follow_goes_on_sharing_after_a_swap() {
    let mut cfg = swapped();
    cfg.desks.insert("tv".into(), new_desk(&[XBOX]));
    let mut memory = Following::default();
    memory.follow(&mut cfg, "tv", "old", ids()).unwrap();
    memory.arrived();
    let before = (text(&cfg, "old"), text(&cfg, "tv"));
    let kept = take(&mut cfg, &mut memory).unwrap();
    assert_eq!((kept.change, cfg.desks["here"].workspaces_from.as_deref()), (Change::Replaced, Some("old")));
    assert_eq!((text(&cfg, "old"), text(&cfg, "tv")), before);
    // The new desk's zones and the rest are all there, as after any swap.
    assert!(cfg.desks["here"].zones.contains_key(RTK));
    undo(&mut cfg, &mut memory, &kept).unwrap();
    assert_eq!((text(&cfg, "old"), text(&cfg, "tv")), before);
}

#[test]
fn a_desk_with_zones_alone_gives_those() {
    let zones = Desk { workspaces: Vec::new(), default_workspace: None, ..full(&[LEFT, MAIN, IPS], [MAIN, LEFT]) };
    let mut cfg = config(zones, &[LEFT, MAIN]);
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    assert!(kept.ids.is_empty());
    let desk = &cfg.desks["here"];
    assert_eq!((desk.zones.len(), &desk.workspaces_from, &desk.default_workspace), (2, &None, &None));
    // A sign-in choice that would open a workspace that isn't here isn't one.
    assert_eq!(desk.sign_in, None);
}

#[test]
fn what_the_bare_desk_has_already_stays() {
    let mut cfg = swapped();
    let own = TileScreen { desktops: vec!["mine".into()], ..TileScreen::default() };
    let mine = SavedBorder { map: EdgeMap { s: 1.0, o: 0.0 }, ..border(LEFT, MAIN) };
    let sign_in = SignIn { mode: SignInMode::LastSession, ..SignIn::default() };
    let desk = cfg.desks.get_mut("here").unwrap();
    desk.name = "Studio".into();
    desk.tiling = [(RTK.to_string(), own.clone())].into();
    desk.borders = vec![mine.clone()];
    desk.lined_up_at = Some(200);
    desk.sign_in = Some(sign_in.clone());
    take(&mut cfg, &mut Following::default()).unwrap();
    let desk = &cfg.desks["here"];
    assert_eq!((desk.name.as_str(), &desk.tiling[RTK], desk.lined_up_at), ("Studio", &own, Some(200)));
    assert_eq!(desk.borders, [mine, border(MAIN, RIGHT)]);
    assert_eq!(desk.sign_in, Some(sign_in));
    // New margins would move the windows tiled there.
    assert!(desk.margins.is_empty());
}

#[test]
fn a_border_is_kept_only_while_it_holds() {
    let kept = |known: SavedBorder, moved: &dyn Fn(&mut Vec<DeskScreen>)| {
        let old = Desk { borders: vec![known], ..full(&[LEFT, MAIN, IPS], [MAIN, LEFT]) };
        let mut here = Desk { screens: screens(&[LEFT, MAIN, RTK]), ..Desk::default() };
        moved(&mut here.screens);
        holding(&old, &here).len()
    };
    let plain = || border(LEFT, MAIN);
    assert_eq!(kept(plain(), &|_| {}), 1);
    // The whole desk shifted, as when another screen is the main one.
    assert_eq!(kept(plain(), &|s| s.iter_mut().for_each(|s| s.rect[0] -= 1000)), 1);
    // Apart, the other way round, below, and at another resolution.
    assert_eq!(kept(plain(), &|s| s[1].rect[0] = 1200), 0);
    assert_eq!(kept(plain(), &|s| s[1].rect[0] = -1000), 0);
    assert_eq!(kept(plain(), &|s| s[1].rect = [0, 1000, 1000, 1000]), 0);
    assert_eq!(kept(plain(), &|s| s[1].rect[3] = 800), 0);
    // With the screen that is gone.
    assert_eq!(kept(border(MAIN, IPS), &|_| {}), 0);
    // A glued one holds across its gap, and one not on the desk while the two touch.
    let glued = || SavedBorder { glued: true, ..plain() };
    assert_eq!(kept(glued(), &|s| s[1].rect[0] = 1200), 1);
    assert_eq!(kept(glued(), &|s| s[1].rect[0] = -1200), 0);
    assert_eq!(kept(SavedBorder { not_on_desk: true, ..plain() }, &|_| {}), 1);
}

#[test]
fn undo_leaves_the_desk_bare_and_the_old_one_as_it_was() {
    for here in [&[LEFT, MAIN, RIGHT, RTK][..], &[LEFT, MAIN, RIGHT], &[LEFT, MAIN, RIGHT, IPS, XBOX]] {
        let mut cfg = config(full(&[LEFT, MAIN, RIGHT, IPS], [IPS, MAIN]), here);
        let before = (text(&cfg, "old"), text(&cfg, "here"));
        let mut memory = Following::default();
        let kept = take(&mut cfg, &mut memory).unwrap();
        // The save that follows sends a follower's list to the other desk.
        memory.push(&mut cfg, "here", ids());
        undo(&mut cfg, &mut memory, &kept).unwrap();
        memory.push(&mut cfg, "here", ids());
        assert_eq!((text(&cfg, "old"), text(&cfg, "here")), before, "{:?}", kept.change);
        assert!(find(&cfg, "here").is_some(), "it is offered again");
    }
}

/// The notice is clicked after the screens changed: the old desk is connected by then, or a third.
#[test]
fn undo_acts_on_its_own_desk_whichever_is_connected() {
    for here in [&[LEFT, MAIN, RIGHT, RTK][..], &[LEFT, MAIN, RIGHT]] {
        for connected in ["old", "third"] {
            let mut cfg = config(full(&[LEFT, MAIN, RIGHT, IPS], [IPS, MAIN]), here);
            // Another desk uses the old one's workspaces, so it is in step with it while connected.
            cfg.desks.insert("third".into(), new_desk(&[LEFT, XBOX]));
            let mut memory = Following::default();
            memory.follow(&mut cfg, "third", "old", ids()).unwrap();
            let bare = text(&cfg, "here");
            let kept = take(&mut cfg, &mut memory).unwrap();

            memory.arrived();
            memory.pull(&mut cfg, connected, ids());
            // Something is changed there before the click.
            cfg.desks.get_mut(connected).unwrap().workspaces[0]["name"] = json!("Renamed");
            memory.push(&mut cfg, connected, ids());
            let others = (text(&cfg, "old"), text(&cfg, "third"));
            undo(&mut cfg, &mut memory, &kept).unwrap();
            memory.push(&mut cfg, connected, ids());
            assert_eq!(text(&cfg, "here"), bare, "{connected}");
            assert_eq!((text(&cfg, "old"), text(&cfg, "third")), others, "{connected}");
            assert_eq!(cfg.desks["old"].workspaces[0]["name"], "Renamed");

            // And the connected desk is still in step after it.
            cfg.desks.get_mut(connected).unwrap().workspaces[1]["name"] = json!("Later");
            memory.push(&mut cfg, connected, ids());
            assert_eq!(cfg.desks["old"].workspaces[1]["name"], "Later", "{connected}");
        }
    }
}

#[test]
fn undo_after_the_screens_went_and_came_back_still_works() {
    let mut cfg = config(full(&[LEFT, MAIN, RIGHT, IPS], [IPS, MAIN]), &[LEFT, MAIN, RIGHT]);
    let bare = cfg.desks["here"].clone();
    let mut memory = Following::default();
    let kept = take(&mut cfg, &mut memory).unwrap();
    memory.arrived();
    memory.arrived();
    memory.pull(&mut cfg, "here", ids());
    // Its default is taken as in use on the way back, and the visit is noted.
    let desk = cfg.desks.get_mut("here").unwrap();
    desk.active_workspace = desk.default_workspace.clone();
    desk.last_seen = 77;
    undo(&mut cfg, &mut memory, &kept).unwrap();
    assert_eq!(cfg.desks["here"], Desk { last_seen: 77, ..bare });
}

#[test]
fn undo_is_refused_when_the_desk_changed_since_so_nothing_is_lost() {
    let edits: [fn(&mut Desk); 4] = [
        |d| d.workspaces.push(json!({ "id": "mine", "name": "Mine" })),
        |d| d.workspaces[0]["name"] = json!("Renamed"),
        |d| d.zones.clear(),
        |d| d.name = "Studio".into(),
    ];
    for edit in edits {
        let mut cfg = swapped();
        let mut memory = Following::default();
        let kept = take(&mut cfg, &mut memory).unwrap();
        edit(cfg.desks.get_mut("here").unwrap());
        let now = cfg.desks.clone();
        assert_eq!(undo(&mut cfg, &mut memory, &kept), Err(KeepError::Changed));
        assert_eq!(cfg.desks, now);
    }
    let mut cfg = swapped();
    let kept = take(&mut cfg, &mut Following::default()).unwrap();
    cfg.desks.remove("here");
    assert_eq!(undo(&mut cfg, &mut Following::default(), &kept), Err(KeepError::NothingToUndo));
    assert!(!cfg.desks.contains_key("here"));
}

#[test]
fn the_notice_says_what_happened_and_where_the_setup_is() {
    let notice = |change| Kin { sig: "old".into(), name: "Default".into(), change }.notice();
    let body = || "Your setup is saved with Default. Click to use it here".to_string();
    assert_eq!(notice(Change::Replaced), Some(("Screen replaced", body())));
    assert_eq!(notice(Change::Removed), Some(("Screen removed", body())));
    assert_eq!(notice(Change::Added), None);
}
