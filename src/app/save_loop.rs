//! The save thread's loop: what it does with a save that failed.

use super::*;
use seam::config::Turn;
use std::sync::mpsc::{Receiver, RecvTimeoutError};

/// Runs `turn` for each save that comes, the newest of any that queued up. A save that failed is
/// kept and tried again every `retry`, until a newer one replaces it. When the queue closes with one
/// still pending it gets one more try, then the loop ends, so `finish` never waits out `retry`.
pub(super) fn run(saves: &Receiver<(Config, u64)>, retry: Duration, mut turn: impl FnMut(&Config, u64) -> Turn) {
    let mut pending: Option<(Config, u64)> = None;
    loop {
        let next = if pending.is_some() {
            saves.recv_timeout(retry)
        } else {
            saves.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let (mut latest, mut generation) = match next {
            Ok(first) => first,
            Err(RecvTimeoutError::Timeout) => pending.take().expect("a timeout only waits with one pending"),
            Err(RecvTimeoutError::Disconnected) => {
                if let Some((config, generation)) = pending {
                    turn(&config, generation);
                }
                return;
            }
        };
        while let Ok(newer) = saves.try_recv() {
            (latest, generation) = newer;
        }
        pending = (turn(&latest, generation) == Turn::Failed).then_some((latest, generation));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SHORT: Duration = Duration::from_millis(5);

    #[test]
    fn a_failed_save_is_tried_again_until_it_works() {
        let (queue, saves) = channel();
        queue.send((Config::default(), 1)).unwrap();
        let seen = RefCell::new(Vec::new());
        let closer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(queue);
        });
        run(&saves, SHORT, |_, generation| {
            seen.borrow_mut().push(generation);
            if seen.borrow().len() < 3 { Turn::Failed } else { Turn::Saved }
        });
        closer.join().unwrap();
        assert_eq!(*seen.borrow(), [1, 1, 1]);
    }

    #[test]
    fn a_newer_save_replaces_the_one_that_failed() {
        let (queue, saves) = channel();
        queue.send((Config::default(), 1)).unwrap();
        let seen = RefCell::new(Vec::new());
        let queue = RefCell::new(Some(queue));
        run(&saves, Duration::from_secs(60), |_, generation| {
            seen.borrow_mut().push(generation);
            if generation == 1 {
                // The next one is there before the first retry is due.
                let queue = queue.take().unwrap();
                queue.send((Config::default(), 2)).unwrap();
                Turn::Failed
            } else {
                Turn::Saved
            }
        });
        assert_eq!(*seen.borrow(), [1, 2]);
    }

    #[test]
    fn closing_tries_a_failed_save_once_more_and_ends_at_once() {
        let (queue, saves) = channel();
        queue.send((Config::default(), 7)).unwrap();
        let seen = RefCell::new(Vec::new());
        let queue = RefCell::new(Some(queue));
        let started = Instant::now();
        run(&saves, Duration::from_secs(60), |_, generation| {
            seen.borrow_mut().push(generation);
            // Closed while the first try is failing.
            drop(queue.take());
            Turn::Failed
        });
        assert_eq!(*seen.borrow(), [7, 7]);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_held_save_isnt_tried_again_on_a_timer() {
        let (queue, saves) = channel();
        queue.send((Config::default(), 1)).unwrap();
        let tries = RefCell::new(0);
        let closer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(queue);
        });
        run(&saves, SHORT, |_, _| {
            *tries.borrow_mut() += 1;
            Turn::Held
        });
        closer.join().unwrap();
        assert_eq!(*tries.borrow(), 1);
    }
}
