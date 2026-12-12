//! A switch at sign-in leaves the apps Windows is starting itself to Windows.

use super::*;
use seam::startup_apps;

/// How long after Seam started a switch waits for an app Windows starts at sign-in.
const STARTUP_WAIT: Duration = Duration::from_secs(60);
/// How often the wait looks for the app's process.
const STARTUP_POLL: Duration = Duration::from_millis(500);

/// How long an app whose program runs gets to show a window before the switch starts it.
const WINDOW_WAIT: Duration = Duration::from_secs(5);

/// The rows to start whose program Windows starts at sign-in and that isn't running yet. A switch
/// sign-in didn't ask for waits for nothing, and reads neither list.
fn late_rows(
    signed_in: bool,
    rules: &[Rule],
    starting: &[usize],
    startup: impl FnOnce() -> HashSet<String>,
    running: impl FnOnce() -> HashSet<String>,
) -> Vec<usize> {
    if !signed_in || starting.is_empty() {
        return Vec::new();
    }
    let (startup, running) = (startup(), running());
    let name = |i: usize| winutil::file_name(&rules[i].exe);
    let waits = |i: &usize| !rules[*i].exe.is_empty() && startup.contains(&name(*i)) && !running.contains(&name(*i));
    starting.iter().copied().filter(waits).collect()
}

fn running_names() -> HashSet<String> {
    winutil::processes().into_iter().map(|(_, name)| name).collect()
}

/// The rows to start, split into those to start now and those that wait for Windows to start
/// their app (sign-in only).
pub(super) fn split(run: &Run, starting: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let late = late_rows(run.signed_in.is_some(), &run.ws.windows, starting, startup_apps::read, running_names);
    let now = starting.iter().copied().filter(|i| !late.contains(i)).collect();
    (now, late)
}

/// Wait for the apps Windows starts at sign-in, each until its program runs or the cap, counted
/// from Seam's start, passes. Then each gets a few seconds to show its window, matched like a
/// window of an app this switch started, and what still has none is started as usual. The switch
/// counts as starting meanwhile, so the user can cancel it. `None` when the switch was replaced.
pub(super) fn wait_then_start(
    run: &Run,
    mine: u64,
    late: &[usize],
    waits: &mut Waits,
    starts: &mut Starts,
    tally: &mut Tally,
) -> Option<()> {
    let Some(began) = run.signed_in else { return Some(()) };
    let ws = run.ws;
    let waited = Instant::now();
    let app = |i: usize| app_name(&ws.windows[i]);
    // Rows whose program hasn't run yet, rows whose program runs and wait for a window, and
    // rows to start.
    let mut pending = late.to_vec();
    let mut showing: Vec<(usize, Instant)> = Vec::new();
    let mut start = Vec::new();
    begin_starting(run, mine, late.len());
    let mut counting = true;
    let out = loop {
        if (run.cancelled)() {
            break None;
        }
        if stopped(mine) {
            tally.cancelled = true;
            let waiting: Vec<usize> = pending.iter().copied().chain(showing.iter().map(|(i, _)| *i)).collect();
            for i in waiting {
                tally.skipped.push(Skip::row(i, &ws.windows[i], CANCELLED));
            }
            starts.waiting.retain(|(i, _)| !showing.iter().any(|(s, _)| s == i));
            log::info!("{}: stopped, {} apps not started", ws.name, pending.len() + showing.len());
            break Some(());
        }
        let over = began.elapsed() >= STARTUP_WAIT;
        let running = running_names();
        for i in std::mem::take(&mut pending) {
            let ms = waited.elapsed().as_millis();
            if running.contains(&winutil::file_name(&ws.windows[i].exe)) {
                log::info!("{}: Windows starts it at sign-in, waited {ms} ms", app(i));
                showing.push((i, Instant::now()));
                starts.waiting.push((i, Instant::now()));
            } else if over {
                log::info!("{}: Windows starts it at sign-in, not started after {ms} ms, starting it", app(i));
                start.push(i);
            } else {
                pending.push(i);
            }
        }
        if !showing.is_empty() {
            let cands: Vec<Candidate> = snapshot(waits.procs).into_iter().map(|s| s.cand).collect();
            catch(run, cands, waits, starts, tally);
        }
        for (i, since) in std::mem::take(&mut showing) {
            if waits.found[i].is_some() {
                log::info!("{}: Windows started it, its window is placed", app(i));
            } else if since.elapsed() >= WINDOW_WAIT {
                log::info!(
                    "{}: Windows started it, no window after {} ms, starting it",
                    app(i),
                    since.elapsed().as_millis()
                );
                starts.waiting.retain(|(w, _)| *w != i);
                start.push(i);
            } else {
                showing.push((i, since));
            }
        }
        if !start.is_empty() {
            end_starting(run, mine);
            counting = false;
            let rows = std::mem::take(&mut start);
            // Only the rows given are waited for: the watched ones stay out of `starts` meanwhile.
            let watched: Vec<(usize, Instant)> =
                starts.waiting.iter().filter(|(i, _)| showing.iter().any(|(s, _)| s == i)).copied().collect();
            starts.waiting.retain(|(i, _)| !watched.iter().any(|(w, _)| w == i));
            if run_stages(run, mine, &rows, waits, starts, tally).is_none() {
                break None;
            }
            starts.waiting.extend(watched);
            if pending.is_empty() && showing.is_empty() {
                break Some(());
            }
            begin_starting(run, mine, pending.len() + showing.len());
            counting = true;
        }
        if pending.is_empty() && showing.is_empty() {
            break Some(());
        }
        std::thread::sleep(STARTUP_POLL);
    };
    if counting {
        end_starting(run, mine);
    }
    out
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

    fn names(list: &[&str]) -> impl FnOnce() -> HashSet<String> {
        let set = set(list);
        move || set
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
        let startup = ["discord.exe", "wavelink.exe", "streamdeck.exe"];
        // Row 3 isn't being started, and row 4 has no program.
        assert_eq!(late_rows(true, &rules, &[0, 1, 2, 4], names(&startup), names(&["wavelink.exe"])), [0]);
        assert_eq!(late_rows(true, &rules, &[0, 1, 2, 3, 4], names(&startup), names(&["wavelink.exe"])), [0, 3]);
        assert!(late_rows(true, &rules, &[], names(&startup), names(&[])).is_empty());
        assert!(late_rows(true, &rules, &[0, 3], names(&[]), names(&[])).is_empty());
    }

    #[test]
    fn a_switch_sign_in_didnt_ask_for_waits_for_nothing() {
        let rules = [rule(r"C:\Apps\Discord\Discord.exe")];
        let never = || -> HashSet<String> { panic!("read the lists") };
        assert!(late_rows(false, &rules, &[0], never, never).is_empty());
    }
}
