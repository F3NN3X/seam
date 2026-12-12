//! A switch at sign-in leaves the apps Windows is starting itself to Windows.

use super::*;
use seam::startup_apps;

/// How long after Seam started a switch waits for an app Windows starts at sign-in.
const STARTUP_WAIT: Duration = Duration::from_secs(60);
/// How often the wait looks for the app's process.
const STARTUP_POLL: Duration = Duration::from_millis(500);

/// The rows to start whose program Windows starts at sign-in and that isn't running yet.
fn waiting_rows(
    rules: &[Rule],
    starting: &[usize],
    startup: &HashSet<String>,
    running: &HashSet<String>,
) -> Vec<usize> {
    let name = |i: usize| winutil::file_name(&rules[i].exe);
    let waits = |i: &usize| !rules[*i].exe.is_empty() && startup.contains(&name(*i)) && !running.contains(&name(*i));
    starting.iter().copied().filter(waits).collect()
}

fn running_names() -> HashSet<String> {
    winutil::processes().into_iter().map(|(_, name)| name).collect()
}

/// A switch that sign-in asked for waits for each app it would start that Windows starts too, so
/// the two don't start it at once. Each gets until the cap, counted from Seam's start. `None`
/// when the switch was replaced meanwhile.
pub(super) fn wait_for_startup(run: &Run, starting: &[usize]) -> Option<()> {
    let began = run.signed_in?;
    let ws = run.ws;
    let mut waiting = waiting_rows(&ws.windows, starting, &startup_apps::read(), &running_names());
    let waited = Instant::now();
    while !waiting.is_empty() {
        if (run.cancelled)() {
            return None;
        }
        let over = began.elapsed() >= STARTUP_WAIT;
        let running = running_names();
        waiting.retain(|&i| {
            let (app, ms) = (app_name(&ws.windows[i]), waited.elapsed().as_millis());
            if running.contains(&winutil::file_name(&ws.windows[i].exe)) {
                log::info!("{app}: Windows starts it at sign-in, waited {ms} ms");
            } else if over {
                log::info!("{app}: Windows starts it at sign-in, not started after {ms} ms, starting it");
            } else {
                return true;
            }
            false
        });
        if !waiting.is_empty() {
            std::thread::sleep(STARTUP_POLL);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(exe: &str) -> Rule {
        Rule { exe: exe.into(), ..Rule::default() }
    }

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn only_a_row_to_start_that_windows_starts_and_isnt_running_waits() {
        let rules = [
            rule(r"C:\Apps\Discord\Discord.exe"),
            rule(r"C:\Apps\Wave\WaveLink.exe"),
            rule(r"C:\Apps\Notes\notes.exe"),
            rule(r"C:\Apps\Deck\StreamDeck.exe"),
            rule(""),
        ];
        let startup = set(&["discord.exe", "wavelink.exe", "streamdeck.exe"]);
        let running = set(&["wavelink.exe"]);
        // Row 3 isn't being started, and row 4 has no program.
        assert_eq!(waiting_rows(&rules, &[0, 1, 2, 4], &startup, &running), [0]);
        assert_eq!(waiting_rows(&rules, &[0, 1, 2, 3, 4], &startup, &running), [0, 3]);
        assert!(waiting_rows(&rules, &[], &startup, &running).is_empty());
        assert!(waiting_rows(&rules, &[0, 3], &HashSet::new(), &running).is_empty());
    }
}
