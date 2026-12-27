//! What Overview's rows say, worked out from the tray's state and the settings, apart from drawing them.

use crate::pages::general::backups::when;
use crate::panel::Page;
use seam::config::backup::{Failure, Reason};
use seam::config::folder::FolderState;
use seam::display::ModeNow;
use seam::display::nightlight::{Mode, NightView};
use seam::display::schedule::{Step, clock};
use seam::state::{BorderState, Remap, SaveProblem, State, TilingRef};

/// The colour of a status dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Positive,
    Muted,
    Negative,
}

/// A dot and a word: filled for good, hollow otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub word: &'static str,
    pub tone: Tone,
    pub filled: bool,
}

const fn status(word: &'static str, tone: Tone, filled: bool) -> Status {
    Status { word, tone, filled }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A row of Needs you, in the order the section lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    SafeMode,
    NewScreen,
    SavesHeld,
    BackupFailed,
    Shortcuts,
    FolderGone,
}

/// The rows of Needs you that apply, in order. `new_screen` is the panel's own rule for a set of screens
/// Seam hasn't seen.
pub fn needs(state: &State, new_screen: bool) -> Vec<Need> {
    let rows = [
        (state.safe_mode, Need::SafeMode),
        (new_screen, Need::NewScreen),
        (state.saves_held || state.save_problem.is_some(), Need::SavesHeld),
        (state.backup_failed.is_some(), Need::BackupFailed),
        (!state.hotkey_errors.is_empty(), Need::Shortcuts),
        (state.config_sync.state == FolderState::Unavailable, Need::FolderGone),
    ];
    rows.into_iter().filter_map(|(applies, need)| applies.then_some(need)).collect()
}

/// What a row of Needs you says, and where it leads.
pub struct NeedText {
    pub title: String,
    pub about: String,
    /// A status word before the chevron, for a row with no button.
    pub status: Option<&'static str>,
    /// The button of the row, for one that has it.
    pub button: Option<&'static str>,
    pub page: Page,
    /// The row of the page it leads to, when it isn't the page's top.
    pub within: Option<&'static str>,
}

/// "The daily backup", for a failure that says which one it was.
fn backup_name(reason: Reason) -> &'static str {
    match reason {
        Reason::Daily => "The daily backup",
        Reason::Manual => "The backup you asked for",
        Reason::Update => "The backup before the update",
        Reason::Import => "The backup before the import",
        Reason::Restore => "The backup before the restore",
        Reason::Schema => "The backup before the settings upgrade",
        Reason::Unreadable => "The copy of a file that didn't load",
        Reason::Unknown => "A backup",
    }
}

/// "The daily backup failed on 8 Dec 2026, 11:47. The last good one was made on 7 Dec 2026, 09:12".
pub fn backup_line(failure: &Failure, last_good: Option<&str>) -> String {
    let mut line = backup_name(failure.reason).to_string();
    match when(&failure.at) {
        Some(at) => line += &format!(" failed on {at}"),
        None => line += " failed",
    }
    if let Some(good) = last_good.and_then(when) {
        line += &format!(". The last good one was made on {good}");
    }
    line
}

/// "Snap back to this workspace, Ctrl+Shift+Alt+B and 2 more".
pub fn shortcuts_line(first: &str, keys: &str, rest: usize) -> String {
    let more = if rest == 0 { String::new() } else { format!(" and {rest} more") };
    format!("{first}, {keys}{more}")
}

/// The words of a row of Needs you. `title_of` names a shortcut by its action.
pub fn describe(need: &Need, state: &State, title_of: &dyn Fn(&str) -> Option<String>) -> NeedText {
    let row = |title: &str, about: &str, status, button, page| NeedText {
        title: title.to_string(),
        about: about.to_string(),
        status,
        button,
        page,
        within: None,
    };
    match need {
        Need::SafeMode => row(
            "Seam is in safe mode",
            "It stopped twice soon after starting, so it isn't changing your screens",
            None,
            Some("Leave safe mode"),
            Page::Overview,
        ),
        Need::NewScreen => row(
            "A screen Seam hasn't seen is connected",
            "Line it up so the pointer crosses where it meets the others",
            None,
            Some("Line up the new screen"),
            Page::Displays,
        ),
        Need::SavesHeld => row(
            "Changes aren't being saved",
            match state.save_problem {
                None => "Seam couldn't keep a copy of your old settings",
                Some(SaveProblem::Unread) => {
                    "Seam couldn't read your settings file when it started. Restart Seam to try again"
                }
                Some(SaveProblem::Failed) => "Seam couldn't write your settings file. It tries again every 30 seconds",
            },
            Some("Not saved"),
            None,
            Page::General,
        ),
        Need::BackupFailed => NeedText {
            about: state
                .backup_failed
                .as_ref()
                .map(|f| backup_line(f, state.last_backup.as_deref()))
                .unwrap_or_default(),
            within: Some("Backups"),
            ..row("Your settings aren't being backed up", "", Some("Not backed up"), None, Page::General)
        },
        Need::Shortcuts => {
            let first = state.hotkey_errors.first();
            let title = match state.hotkey_errors.len() {
                1 => "1 shortcut didn't register".to_string(),
                n => format!("{n} shortcuts didn't register"),
            };
            let about = first.map_or(String::new(), |e| {
                let name = title_of(&e.action).unwrap_or_else(|| e.action.clone());
                shortcuts_line(&name, &seam::hotkey::shown(&e.combo), state.hotkey_errors.len() - 1)
            });
            NeedText { title, about, ..row("", "", Some("Not working"), None, Page::Shortcuts) }
        }
        Need::FolderGone => row(
            "The settings folder isn't there",
            "Using the copy on this PC",
            Some("Not available"),
            None,
            Page::General,
        ),
    }
}

/// A workspace in use on some of the screens, with how its windows are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InUse {
    pub id: String,
    pub name: String,
    /// The Line Up numbers of the screens it is in use on.
    pub screens: Vec<u32>,
    pub drifted: bool,
    pub moved: Option<usize>,
    pub not_open: Option<usize>,
}

/// One entry for each workspace in use, in the order of the first screen that has it.
pub fn in_use(state: &State) -> Vec<InUse> {
    let mut out: Vec<InUse> = Vec::new();
    for screen in &state.screens {
        let Some(ws) = &screen.workspace else { continue };
        match out.iter_mut().find(|g| g.id == ws.id) {
            Some(group) => group.screens.push(screen.number),
            None => out.push(InUse {
                id: ws.id.clone(),
                name: ws.name.clone(),
                screens: vec![screen.number],
                drifted: ws.drifted,
                moved: ws.moved,
                not_open: ws.not_open,
            }),
        }
    }
    out
}

/// "In use on all 4 screens", "In use on screens 1 and 3".
pub fn screens_phrase(numbers: &[u32], total: usize) -> String {
    if numbers.len() == total {
        return match total {
            1 => "In use on your screen".to_string(),
            n => format!("In use on all {n} screens"),
        };
    }
    let list: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match list.split_last() {
        None => "In use on no screen".to_string(),
        Some((only, [])) => format!("In use on screen {only}"),
        Some((last, first)) => format!("In use on screens {} and {last}", first.join(", ")),
    }
}

/// The second line of a workspace row: where it is in use, then how its windows are.
pub fn workspace_line(in_use: &str, drifted: bool, moved: Option<usize>, not_open: Option<usize>) -> String {
    let moved = moved.filter(|n| *n > 0).map(|n| count(n, "window moved", "windows moved"));
    let not_open = not_open.filter(|n| *n > 0).map(|n| count(n, "app not open", "apps not open"));
    let counts: Vec<String> = [moved.clone(), not_open].into_iter().flatten().collect();
    // Without the counts, or with a move they don't show, it says it as it always did.
    if drifted && moved.is_none() {
        let tail = "Some windows aren't where it puts them";
        return if counts.is_empty() {
            format!("{in_use}. {tail}")
        } else {
            format!("{in_use}. {tail}, {}", counts.join(", "))
        };
    }
    if counts.is_empty() { in_use.to_string() } else { format!("{in_use}. {}", counts.join(", ")) }
}

pub fn workspace_status(drifted: bool) -> Status {
    if drifted { status("Moved", Tone::Muted, false) } else { status("In place", Tone::Positive, true) }
}

/// The remap row: its status, second line and button, and the page it links to.
pub struct RemapRow {
    pub status: Status,
    pub about: String,
    pub button: Option<&'static str>,
    pub page: Page,
}

pub fn remap_row(state: &State, enabled: bool) -> RemapRow {
    let aside = state.stepped_aside && !state.paused;
    let status = match state.remap {
        _ if state.paused => status("Paused", Tone::Muted, true),
        _ if aside => status("Stepped aside", Tone::Muted, false),
        Remap::On => status("On", Tone::Positive, true),
        Remap::Paused => status("Paused", Tone::Muted, true),
        Remap::OffNoBorders => status("Not lined up", Tone::Muted, true),
    };
    let lined = state.borders.iter().filter(|b| b.state == BorderState::LinedUp).count();
    let not = state.borders.len() - lined;
    let about = if aside {
        match &state.stepped_aside_for {
            Some(app) => format!("{app} is full screen"),
            None => "An app is full screen".to_string(),
        }
    } else {
        let mut about = format!("{} desk, {}", state.desk.name, count(state.screens.len(), "screen", "screens"));
        match (lined, not) {
            (0, 0) => {}
            (0, not) => about += &format!(", {not} not lined up"),
            (lined, 0) => about += &format!(", {}", count(lined, "border lined up", "borders lined up")),
            (lined, not) => {
                about += &format!(", {}, {not} not lined up", count(lined, "border lined up", "borders lined up"))
            }
        }
        about
    };
    // Nothing to pause while Seam waits, or while no border is lined up to remap. While all of Seam is
    // paused the button's action would turn the remap setting off, not resume, so it isn't offered.
    let idle = aside || state.paused || state.remap == Remap::OffNoBorders;
    let button = (!idle).then_some(if enabled { "Pause remap" } else { "Resume remap" });
    RemapRow { status, about, button, page: if aside { Page::Windows } else { Page::Displays } }
}

/// "3840 × 2160 at 240 Hz, HDR on", then ". Workspace Writing" when the screen's workspace isn't the desk's.
pub fn screen_line(mode: Option<ModeNow>, hdr: Option<bool>, workspace: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = mode {
        parts.push(format!("{} × {} at {} Hz", m.width, m.height, m.hz));
    }
    if hdr == Some(true) {
        parts.push("HDR on".to_string());
    }
    let mut line = parts.join(", ");
    if let Some(name) = workspace {
        if !line.is_empty() {
            line += ". ";
        }
        line += &format!("Workspace {name}");
    }
    line
}

/// "Tiling, 5 windows", for a screen with smart tiling on.
pub fn tiling_word(tiling: &[TilingRef], screen: u32) -> Option<String> {
    let on = tiling.iter().find(|t| t.screen == screen && t.on)?;
    Some(format!("Tiling, {}", count(on.windows, "window", "windows")))
}

/// What the Night light row says: its status and second line, and the button.
pub struct NightRow {
    pub status: Status,
    pub about: String,
    pub button: &'static str,
}

pub fn night_row(night: &NightView) -> Option<NightRow> {
    if !night.set_up {
        return None;
    }
    let status = match (night.on, night.schedule.mode) {
        (true, _) => status("On", Tone::Positive, true),
        (false, Mode::Off) => status("Off", Tone::Muted, true),
        (false, _) => status("Scheduled", Tone::Muted, false),
    };
    let strength = night.strength;
    let about = match night.schedule.mode {
        Mode::SetHours => {
            format!("{} to {}, strength {strength}%", clock(night.schedule.start), clock(night.schedule.end))
        }
        Mode::SunsetToSunrise => format!("Sunset to sunrise, strength {strength}%"),
        Mode::Off => format!("No schedule, strength {strength}%"),
    };
    Some(NightRow { status, about, button: if night.on { "Turn off now" } else { "Turn on now" } })
}

/// "70% at 07:30, 25% at 22:30": the first three steps, then "and 2 more".
pub fn steps_line(steps: &[Step]) -> String {
    let shown: Vec<String> = steps.iter().take(3).map(|s| format!("{}% at {}", s.level, clock(s.minute))).collect();
    match steps.len().saturating_sub(3) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

/// The Brightness by time of day row: its status and second line.
pub fn brightness_row(on: bool, steps: &[Step]) -> (Status, String) {
    if on && !steps.is_empty() {
        (status("On", Tone::Positive, true), steps_line(steps))
    } else {
        let about = "Change brightness on every screen through the day".to_string();
        (if on { status("On", Tone::Positive, true) } else { status("Off", Tone::Muted, true) }, about)
    }
}

/// "Seam 0.13.0": its second line and status, for an update that is ready or only available.
pub fn update_row(ready: bool) -> (&'static str, Status) {
    if ready {
        ("Downloaded and ready to install", status("Update ready", Tone::Muted, true))
    } else {
        ("Available to download", status("Update available", Tone::Muted, false))
    }
}

pub fn folder_line(state: FolderState) -> &'static str {
    match state {
        FolderState::Local => "On this PC",
        FolderState::Synced => "Synced",
        FolderState::Unavailable => "Using the copy on this PC",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seam::state::{Border, DeskRef, HotkeyError, Screen, WorkspaceRef};

    fn ws(id: &str, drifted: bool, moved: Option<usize>, not_open: Option<usize>) -> WorkspaceRef {
        WorkspaceRef { id: id.into(), name: id.to_uppercase(), drifted, moved, not_open }
    }

    fn screen(number: u32, workspace: Option<WorkspaceRef>) -> Screen {
        Screen {
            number,
            id: format!("s{number}"),
            name: format!("Screen {number}"),
            primary: number == 1,
            rect: Default::default(),
            layout: None,
            workspace,
        }
    }

    fn failure(reason: Reason) -> Failure {
        Failure { reason, error: "Access is denied".into(), at: "2026-12-08T11:47:03+01:00".into() }
    }

    #[test]
    fn needs_you_shows_only_the_rows_that_apply() {
        let mut state = State::default();
        assert!(needs(&state, false).is_empty());
        assert_eq!(needs(&state, true), vec![Need::NewScreen]);
        state.saves_held = true;
        state.backup_failed = Some(failure(Reason::Daily));
        state.hotkey_errors = vec![HotkeyError { action: "snap_back".into(), combo: "Ctrl+B".into() }];
        state.config_sync.state = FolderState::Unavailable;
        let all = vec![Need::NewScreen, Need::SavesHeld, Need::BackupFailed, Need::Shortcuts, Need::FolderGone];
        assert_eq!(needs(&state, true), all);
        assert_eq!(needs(&state, false), all[1..].to_vec());
        // Safe mode is the first thing that needs the user.
        state.safe_mode = true;
        assert_eq!(needs(&state, true)[..2], [Need::SafeMode, Need::NewScreen]);
    }

    #[test]
    fn the_saves_row_says_why_changes_arent_saved() {
        let mut state = State { saves_held: true, ..State::default() };
        let about = |state: &State| describe(&Need::SavesHeld, state, &|_| None).about;
        assert_eq!(about(&state), "Seam couldn't keep a copy of your old settings");
        state.save_problem = Some(SaveProblem::Unread);
        assert_eq!(about(&state), "Seam couldn't read your settings file when it started. Restart Seam to try again");
        state.save_problem = Some(SaveProblem::Failed);
        assert_eq!(about(&state), "Seam couldn't write your settings file. It tries again every 30 seconds");
        // A failed write alone, with nothing held, is a reason too.
        state.saves_held = false;
        assert_eq!(needs(&state, false), vec![Need::SavesHeld]);
    }

    #[test]
    fn a_synced_or_local_folder_needs_nothing() {
        let mut state = State::default();
        for ok in [FolderState::Local, FolderState::Synced] {
            state.config_sync.state = ok;
            assert!(needs(&state, false).is_empty());
        }
    }

    #[test]
    fn the_backup_row_says_what_failed_and_when() {
        let line = backup_line(&failure(Reason::Daily), None);
        assert_eq!(line, "The daily backup failed on 8 Dec 2026, 11:47");
        let line = backup_line(&failure(Reason::Manual), Some("2026-12-07T09:12:00+01:00"));
        assert_eq!(
            line,
            "The backup you asked for failed on 8 Dec 2026, 11:47. The last good one was made on 7 Dec 2026, 09:12"
        );
        let mut bad = failure(Reason::Daily);
        bad.at = "yesterday".into();
        assert_eq!(backup_line(&bad, Some("never")), "The daily backup failed");
    }

    #[test]
    fn the_backup_row_links_to_backups() {
        let state = State { backup_failed: Some(failure(Reason::Daily)), ..State::default() };
        let text = describe(&Need::BackupFailed, &state, &|_| None);
        assert_eq!(text.title, "Your settings aren't being backed up");
        assert_eq!((text.page, text.within), (Page::General, Some("Backups")));
    }

    #[test]
    fn the_shortcut_row_names_the_first_and_counts_the_rest() {
        let error = |action: &str, combo: &str| HotkeyError { action: action.into(), combo: combo.into() };
        let mut state = State { hotkey_errors: vec![error("snap_back", "Ctrl+B")], ..State::default() };
        let named = |action: &str| (action == "snap_back").then(|| "Snap back to this workspace".to_string());
        let one = describe(&Need::Shortcuts, &state, &named);
        assert_eq!(one.title, "1 shortcut didn't register");
        assert_eq!(one.about, "Snap back to this workspace, Ctrl+B");
        let mouse = State { hotkey_errors: vec![error("snap_back", "Ctrl+Mouse4")], ..State::default() };
        assert_eq!(describe(&Need::Shortcuts, &mouse, &named).about, "Snap back to this workspace, Ctrl+Mouse 4");
        state.hotkey_errors.push(error("pause", "Ctrl+P"));
        state.hotkey_errors.push(error("line_up", "Ctrl+L"));
        let three = describe(&Need::Shortcuts, &state, &named);
        assert_eq!(three.title, "3 shortcuts didn't register");
        assert_eq!(three.about, "Snap back to this workspace, Ctrl+B and 2 more");
        // An action the Shortcuts page doesn't know is shown as it is.
        state.hotkey_errors.reverse();
        assert_eq!(describe(&Need::Shortcuts, &state, &named).about, "line_up, Ctrl+L and 2 more");
    }

    #[test]
    fn only_the_new_screen_and_safe_mode_rows_have_a_button() {
        let state = State::default();
        let buttons: Vec<_> = [Need::NewScreen, Need::SavesHeld, Need::FolderGone, Need::SafeMode]
            .iter()
            .map(|n| describe(n, &state, &|_| None).button)
            .collect();
        assert_eq!(buttons, vec![Some("Line up the new screen"), None, None, Some("Leave safe mode")]);
    }

    #[test]
    fn a_workspace_on_every_screen_is_one_row_and_on_some_it_is_each() {
        let both = vec![screen(1, Some(ws("a", false, None, None))), screen(2, Some(ws("a", false, None, None)))];
        let mut state = State { screens: both, ..State::default() };
        let rows = in_use(&state);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].screens, vec![1, 2]);
        state.screens.push(screen(3, Some(ws("b", true, Some(2), Some(1)))));
        state.screens.push(screen(4, None));
        let rows = in_use(&state);
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(rows[1].screens, vec![3]);
    }

    #[test]
    fn the_screens_a_workspace_is_in_use_on_read_naturally() {
        assert_eq!(screens_phrase(&[1, 2, 3, 4], 4), "In use on all 4 screens");
        assert_eq!(screens_phrase(&[1], 1), "In use on your screen");
        assert_eq!(screens_phrase(&[2], 3), "In use on screen 2");
        assert_eq!(screens_phrase(&[1, 3], 4), "In use on screens 1 and 3");
        assert_eq!(screens_phrase(&[1, 2, 4], 4), "In use on screens 1, 2 and 4");
    }

    #[test]
    fn a_workspace_line_gives_the_counts_with_singulars() {
        let at = "In use on all 2 screens";
        assert_eq!(workspace_line(at, false, Some(0), Some(0)), at);
        assert_eq!(workspace_line(at, true, Some(3), Some(2)), format!("{at}. 3 windows moved, 2 apps not open"));
        assert_eq!(workspace_line(at, true, Some(1), Some(1)), format!("{at}. 1 window moved, 1 app not open"));
        assert_eq!(workspace_line(at, true, Some(1), Some(0)), format!("{at}. 1 window moved"));
        assert_eq!(workspace_line(at, false, Some(0), Some(4)), format!("{at}. 4 apps not open"));
    }

    #[test]
    fn a_workspace_line_falls_back_when_the_counts_are_missing() {
        let at = "In use on screen 1";
        assert_eq!(workspace_line(at, true, None, None), format!("{at}. Some windows aren't where it puts them"));
        assert_eq!(workspace_line(at, false, None, None), at);
        // A newer tray gives the apps but not the windows.
        assert_eq!(
            workspace_line(at, true, None, Some(2)),
            format!("{at}. Some windows aren't where it puts them, 2 apps not open")
        );
    }

    #[test]
    fn a_workspace_is_moved_or_in_place() {
        assert_eq!(workspace_status(true).word, "Moved");
        assert!(!workspace_status(true).filled);
        assert_eq!(workspace_status(false).word, "In place");
        assert_eq!(workspace_status(false).tone, Tone::Positive);
    }

    fn desk(remap: Remap, borders: &[BorderState]) -> State {
        let mut state = State { remap, desk: DeskRef { sig: "x".into(), name: "Office".into() }, ..State::default() };
        state.screens = vec![screen(1, None), screen(2, None)];
        state.borders = borders
            .iter()
            .map(|s| Border { a: 1, b: 2, side: seam::geom::Side::Right, state: *s, glued: false, not_on_desk: false })
            .collect();
        state
    }

    #[test]
    fn the_remap_row_agrees_with_the_status_card() {
        let lined = [BorderState::LinedUp];
        let on = remap_row(&desk(Remap::On, &lined), true);
        assert_eq!((on.status.word, on.button, on.page), ("On", Some("Pause remap"), Page::Displays));
        assert_eq!(on.about, "Office desk, 2 screens, 1 border lined up");
        let paused = remap_row(&desk(Remap::Paused, &lined), false);
        assert_eq!((paused.status.word, paused.button), ("Paused", Some("Resume remap")));
        let mut whole = desk(Remap::On, &lined);
        whole.paused = true;
        let whole = remap_row(&whole, true);
        assert_eq!((whole.status.word, whole.button), ("Paused", None));
        let bare = remap_row(&desk(Remap::OffNoBorders, &[BorderState::NotLinedUp]), true);
        assert_eq!((bare.status.word, bare.button), ("Not lined up", None));
        assert_eq!(bare.about, "Office desk, 2 screens, 1 not lined up");
    }

    #[test]
    fn the_remap_row_counts_borders_in_both_states() {
        let mixed = [BorderState::LinedUp, BorderState::LinedUp, BorderState::NotLinedUp];
        let row = remap_row(&desk(Remap::On, &mixed), true);
        assert_eq!(row.about, "Office desk, 2 screens, 2 borders lined up, 1 not lined up");
    }

    #[test]
    fn stepping_aside_names_the_app_and_links_to_windows() {
        let mut state = desk(Remap::On, &[BorderState::LinedUp]);
        state.stepped_aside = true;
        let unnamed = remap_row(&state, true);
        assert_eq!((unnamed.status.word, unnamed.status.filled, unnamed.button), ("Stepped aside", false, None));
        assert_eq!((unnamed.about.as_str(), unnamed.page), ("An app is full screen", Page::Windows));
        state.stepped_aside_for = Some("Cyberpunk 2077".into());
        assert_eq!(remap_row(&state, true).about, "Cyberpunk 2077 is full screen");
        // Paused wins, as it does on the status card.
        state.paused = true;
        let paused = remap_row(&state, true);
        assert_eq!((paused.status.word, paused.page), ("Paused", Page::Displays));
    }

    #[test]
    fn a_screens_line_has_its_mode_hdr_and_odd_workspace() {
        let mode = Some(ModeNow { width: 3840, height: 2160, hz: 240 });
        assert_eq!(screen_line(mode, None, None), "3840 × 2160 at 240 Hz");
        assert_eq!(screen_line(mode, Some(true), None), "3840 × 2160 at 240 Hz, HDR on");
        assert_eq!(screen_line(mode, Some(false), None), "3840 × 2160 at 240 Hz");
        assert_eq!(screen_line(mode, Some(true), Some("Writing")), "3840 × 2160 at 240 Hz, HDR on. Workspace Writing");
        // Before the tray has answered with the mode.
        assert_eq!(screen_line(None, None, None), "");
        assert_eq!(screen_line(None, None, Some("Writing")), "Workspace Writing");
    }

    #[test]
    fn tiling_is_said_only_for_a_screen_it_is_on_for() {
        let tile = |screen, on, windows| TilingRef { screen, on, family: seam::tiling::Family::default(), windows };
        let tiling = [tile(1, true, 5), tile(2, false, 3), tile(3, true, 1)];
        assert_eq!(tiling_word(&tiling, 1).as_deref(), Some("Tiling, 5 windows"));
        assert_eq!(tiling_word(&tiling, 2), None);
        assert_eq!(tiling_word(&tiling, 3).as_deref(), Some("Tiling, 1 window"));
        assert_eq!(tiling_word(&tiling, 4), None);
    }

    fn night(on: bool, mode: Mode) -> NightView {
        let schedule = seam::display::nightlight::NightSchedule { mode, start: 21 * 60 + 30, end: 6 * 60 + 30 };
        NightView { set_up: true, on, strength: 40, schedule }
    }

    #[test]
    fn the_night_light_row_follows_its_schedule() {
        let row = night_row(&night(false, Mode::SetHours)).unwrap();
        assert_eq!((row.status.word, row.status.filled, row.button), ("Scheduled", false, "Turn on now"));
        assert_eq!(row.about, "21:30 to 06:30, strength 40%");
        let row = night_row(&night(true, Mode::SunsetToSunrise)).unwrap();
        assert_eq!((row.status.word, row.button), ("On", "Turn off now"));
        assert_eq!(row.about, "Sunset to sunrise, strength 40%");
        let row = night_row(&night(false, Mode::Off)).unwrap();
        assert_eq!((row.status.word, row.status.tone), ("Off", Tone::Muted));
        assert_eq!(row.about, "No schedule, strength 40%");
    }

    #[test]
    fn night_light_that_isnt_set_up_has_no_row() {
        assert!(night_row(&NightView::default()).is_none());
    }

    #[test]
    fn brightness_steps_show_three_then_count_the_rest() {
        let step = |minute, level| Step { minute, level };
        let steps = [step(450, 70), step(1350, 25)];
        assert_eq!(steps_line(&steps), "70% at 07:30, 25% at 22:30");
        let many = [step(60, 10), step(120, 20), step(180, 30), step(240, 40), step(300, 50)];
        assert_eq!(steps_line(&many), "10% at 01:00, 20% at 02:00, 30% at 03:00 and 2 more");
        assert_eq!(steps_line(&many[..3]), "10% at 01:00, 20% at 02:00, 30% at 03:00");
    }

    #[test]
    fn brightness_off_says_what_it_would_do() {
        let steps = [Step { minute: 450, level: 70 }];
        let (off, about) = brightness_row(false, &steps);
        assert_eq!((off.word, off.tone), ("Off", Tone::Muted));
        assert_eq!(about, "Change brightness on every screen through the day");
        let (on, about) = brightness_row(true, &steps);
        assert_eq!((on.word, on.tone), ("On", Tone::Positive));
        assert_eq!(about, "70% at 07:30");
        // On, with nothing to follow yet.
        assert_eq!(brightness_row(true, &[]).1, "Change brightness on every screen through the day");
    }

    #[test]
    fn an_update_is_ready_or_available_and_never_accent() {
        let (ready, status) = update_row(true);
        assert_eq!((ready, status.word, status.filled), ("Downloaded and ready to install", "Update ready", true));
        let (available, status) = update_row(false);
        assert_eq!((available, status.word, status.filled), ("Available to download", "Update available", false));
        assert_eq!(status.tone, Tone::Muted);
    }

    #[test]
    fn the_folder_row_uses_the_needs_you_wording_when_it_is_gone() {
        assert_eq!(folder_line(FolderState::Local), "On this PC");
        assert_eq!(folder_line(FolderState::Synced), "Synced");
        let text = describe(&Need::FolderGone, &State::default(), &|_| None);
        assert_eq!(folder_line(FolderState::Unavailable), text.about);
    }
}
