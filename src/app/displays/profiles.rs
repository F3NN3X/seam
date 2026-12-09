//! The color profile entries of the history: whether one can be put back, and putting it back.
//! Windows keeps profiles, so it goes through the color worker, not the display worker, and it
//! isn't a change that waits to be kept.

use super::*;
use seam::display::ScreenView;
use seam::display::color::ColorList;
use seam::display::history::{Entry, Source};

/// How long the history waits for the color worker to read one screen. A screen it can't read in
/// that time has its profile entries listed without a way back, so the list isn't held up.
const READS_WITHIN: Duration = Duration::from_secs(3);

/// What a screen has now of profiles: its default (None: it has none) and the files it lists.
type Profiles = (Option<String>, Vec<String>);

/// A screen's default color profile (not the HDR one) and the profiles it lists, as the color
/// worker reads them. `None` when Windows won't say.
fn now(id: &str, within: Option<Duration>) -> Option<Profiles> {
    let until = within.map(|within| Instant::now() + within);
    let answer = color::ask_and_wait(color::Work::List { id: id.to_string() }, until).ok()?;
    let list: ColorList = serde_json::from_value(answer).ok()?;
    let sdr: Vec<_> = list.profiles.iter().filter(|p| !p.hdr).collect();
    let default = sdr.iter().find(|p| p.default).map(|p| p.file.clone());
    Some((default, sdr.iter().map(|p| p.file.clone()).collect()))
}

/// The profile to make the default again, or why it can't be. A screen that is off or gone has no
/// profiles to read.
fn plan(entry: &Entry, screens: &[ScreenView]) -> Result<String, &'static str> {
    let on = screens.iter().any(|s| s.active && s.id.eq_ignore_ascii_case(&entry.screen));
    let (default, listed) = if on { now(&entry.screen, None).unwrap_or_default() } else { Default::default() };
    history::profile_plan(entry, on, default.as_deref(), &listed)
}

/// Whether `entry` can be put back, given what its screen has now. `None`: Windows didn't say in
/// time, so it is unknown and there is no way back offered.
fn revert_known(entry: &Entry, connected: bool, read: Option<&Profiles>) -> bool {
    if !connected {
        return false;
    }
    read.is_some_and(|(default, listed)| history::profile_plan(entry, true, default.as_deref(), listed).is_ok())
}

/// What the color worker said of each screen during one listing of the history.
#[derive(Default)]
pub(super) struct Seen(std::collections::HashMap<String, Option<Profiles>>);

impl Seen {
    /// Whether `entry` can be put back now. Each screen is asked once, at most `READS_WITHIN`.
    pub(super) fn can_revert(&mut self, entry: &Entry, screens: &[ScreenView]) -> bool {
        let on = screens.iter().any(|s| s.active && s.id.eq_ignore_ascii_case(&entry.screen));
        if !on {
            return false;
        }
        let key = entry.screen.to_lowercase();
        let read = self.0.entry(key).or_insert_with(|| now(&entry.screen, Some(READS_WITHIN)));
        revert_known(entry, on, read.as_ref())
    }
}

/// `display.history.revert` of a color profile: on a thread of its own, which waits for the color
/// worker. `None` when it started.
pub(super) fn revert(
    entry: Entry,
    mons: Vec<Mon>,
    inactive: Vec<state::InactiveScreen>,
    reply: Sender<Reply>,
) -> Option<Reply> {
    let spawned = std::thread::Builder::new().name("seam-display-profile".into()).spawn(move || {
        let answer = match plan(&entry, &display::screens(&mons, &inactive)) {
            Err(why) => refused(why),
            Ok(file) => {
                let work = color::Work::Default { id: entry.screen.clone(), file, hdr: false, source: Source::History };
                color::ask_and_wait(work, None)
            }
        };
        let _ = reply.send(answer);
    });
    spawned.is_err().then(|| busy("Couldn't put the color profile back"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seam::display::history::Value;

    fn entry(before: &str) -> Entry {
        Entry {
            id: 1,
            at: 1,
            screen: "a".into(),
            number: 1,
            name: "A".into(),
            source: Source::Screens,
            before: Value::Profile { file: before.into() },
            after: Value::Profile { file: "B.icc".into() },
        }
    }

    #[test]
    fn a_profile_goes_back_only_when_the_screen_was_read_in_time_and_still_has_it() {
        let read: Profiles = (Some("B.icc".into()), vec!["a.icm".into(), "B.icc".into()]);
        assert!(revert_known(&entry("a.icm"), true, Some(&read)));
        // Not read in time: unknown, so no way back.
        assert!(!revert_known(&entry("a.icm"), true, None));
        // The screen is gone, the profile is gone, or it is already the default.
        assert!(!revert_known(&entry("a.icm"), false, Some(&read)));
        assert!(!revert_known(&entry("c.icm"), true, Some(&read)));
        assert!(!revert_known(&entry("B.icc"), true, Some(&read)));
    }

    #[test]
    fn a_screen_is_read_once_however_many_entries_it_has() {
        let mut seen = Seen::default();
        // A failed read is kept, so the next entry of the screen doesn't ask again.
        seen.0.insert("a".into(), None);
        assert!(!revert_known(&entry("a.icm"), true, seen.0["a"].as_ref()));
        let read: Profiles = (None, vec!["a.icm".into()]);
        seen.0.insert("a".into(), Some(read));
        assert!(revert_known(&entry("a.icm"), true, seen.0["a"].as_ref()));
        assert_eq!(seen.0.len(), 1);
    }
}
