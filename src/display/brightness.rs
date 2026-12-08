//! Brightness: over DDC/CI for an external screen, through WMI for a built-in one, and with a dark
//! veil for a screen that answers neither. The worker owns an `Engine` and is the only one to use it.

use super::ddc::{self, DdcError};
use super::prefs::ScreenPrefs;
use super::vcp::{BrightnessView, How};
use super::{veil, wmi};
use crate::log;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How long what was read is believed by a request that sets brightness: a screen plugged in
/// since, or turned with its own buttons, is looked at again after this.
const FRESH: Duration = Duration::from_secs(10);

/// What Seam keeps for each connected screen, by id.
pub type Screens = BTreeMap<String, ScreenPrefs>;

/// How a screen in use is set, and what its brightness was last known to be.
#[derive(Debug, PartialEq, Eq)]
struct Known {
    how: How,
    /// The slider's value, 0 to 100.
    level: u32,
    /// The start of the WMI instance name of a built-in screen.
    wmi: Option<String>,
}

#[derive(Default)]
pub struct Engine {
    known: BTreeMap<String, Known>,
    read_at: Option<Instant>,
}

/// A screen's brightness: a veil's level is the veil's own, which a reset can take away.
fn level_of(id: &str, k: &Known) -> u32 {
    if k.how == How::Software { veil::level(id).unwrap_or(100) } else { k.level }
}

fn prefs_of(screens: &Screens, id: &str) -> ScreenPrefs {
    screens.get(id).cloned().unwrap_or_default()
}

/// How a screen is set, from what reading it found. A failed read keeps what was known, so a screen
/// that answered once stays settable, but never for a screen that is blocked, and never a veil.
fn settle(found: Option<(How, u32)>, wmi: Option<String>, blocked: bool, before: Option<Known>, soft: u32) -> Known {
    match (found, before) {
        (Some((how, level)), _) => Known { how, level, wmi },
        (None, Some(k)) if !blocked && k.how != How::Software => k,
        _ => Known { how: How::Software, level: soft, wmi: None },
    }
}

impl Engine {
    /// Each screen's brightness and how it is set, in the order of `ids`. Reading takes 50 ms or
    /// more a screen, so it is done when a screen isn't known yet, and when asked.
    pub fn read(&mut self, ids: &[String], screens: &Screens) -> Vec<BrightnessView> {
        let targets = ddc::targets().unwrap_or_default();
        let prefs = |id: &str| prefs_of(screens, id);
        let mut found: BTreeMap<String, (How, u32)> = BTreeMap::new();
        // A screen that misses once (waking up, or busy with another program) is asked again before
        // it is given a veil.
        let mut asking: Vec<String> = targets.iter().map(|t| t.id.clone()).collect();
        for attempt in 0..2 {
            for t in targets.iter().filter(|t| asking.contains(&t.id)) {
                if let Some(instance) = &t.wmi {
                    let _bus = ddc::bus();
                    if let Some(v) = wmi::brightness(instance.clone()) {
                        found.insert(t.id.clone(), (How::Builtin, prefs(&t.id).range.to_slider(v)));
                    }
                }
            }
            for (id, level) in ddc::read_brightness(&targets, &|id| asking.contains(&id.to_string()), &prefs) {
                found.insert(id, (How::Ddc, level));
            }
            // Only a screen not seen before is asked again: one already settled as veil-only isn't.
            asking.retain(|id| !found.contains_key(id) && !prefs(id).blocked && !self.known.contains_key(id));
            if asking.is_empty() || attempt == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let mut known = BTreeMap::new();
        for t in targets {
            let hardware = found.get(&t.id).copied();
            // A screen that answers now has no veil.
            if hardware.is_some() {
                veil::drop_level(&t.id);
            }
            let soft = veil::level(&t.id).unwrap_or(100);
            let entry = settle(hardware, t.wmi, prefs(&t.id).blocked, self.known.remove(&t.id), soft);
            known.insert(t.id, entry);
        }
        self.known = known;
        self.read_at = Some(Instant::now());
        self.views(ids)
    }

    fn views(&self, ids: &[String]) -> Vec<BrightnessView> {
        ids.iter()
            .map(|id| match self.known.get(id) {
                Some(k) => BrightnessView { id: id.clone(), level: Some(level_of(id, k)), how: k.how },
                None => BrightnessView { id: id.clone(), level: None, how: How::None },
            })
            .collect()
    }

    /// Read the screens if one of those asked for isn't known.
    fn ensure(&mut self, ids: &[String], screens: &Screens, which: Option<&str>) {
        let stale = self.read_at.is_none_or(|at| at.elapsed() > FRESH);
        let missing = match which {
            Some(id) => !self.known.contains_key(id),
            None => self.known.is_empty(),
        };
        if missing || stale {
            self.read(ids, screens);
        }
    }

    fn apply(&mut self, id: &str, prefs: &ScreenPrefs, pct: u32) -> Result<(), String> {
        let known = self.known.get_mut(id).ok_or("That screen isn't in use")?;
        match known.how {
            How::Software => {
                log::info!("veil: {id} to {pct}%");
                veil::set(id, pct)
            }
            How::Builtin => {
                let instance = known.wmi.clone().ok_or("That screen isn't in use")?;
                let _bus = ddc::bus();
                let result = wmi::set_brightness(instance, prefs.range.to_hw(pct));
                log::info!("wmi write: {id} to {}% (slider {pct}%): {result:?}", prefs.range.to_hw(pct));
                result?;
            }
            _ => match ddc::set_brightness(id, prefs, pct) {
                Ok(()) => {}
                Err(DdcError::Refused) => return Err(DdcError::Refused.into()),
                Err(_) => return Err("This screen doesn't support brightness control".into()),
            },
        }
        known.level = pct;
        Ok(())
    }

    /// Set one screen, or with `None` every screen in use, to `pct` %. A screen that fails doesn't
    /// stop the others: it is an error only when none could be set.
    pub fn set(
        &mut self,
        ids: &[String],
        screens: &Screens,
        which: Option<&str>,
        pct: u32,
    ) -> Result<Vec<BrightnessView>, String> {
        self.ensure(ids, screens, which);
        let chosen: Vec<String> = match which {
            Some(id) if self.known.contains_key(id) => vec![id.to_string()],
            Some(_) => return Err("That screen isn't in use".into()),
            None => ids.iter().filter(|id| self.known.contains_key(*id)).cloned().collect(),
        };
        self.apply_to(&chosen, screens, |_| pct.min(100))?;
        Ok(self.views(ids))
    }

    /// Move every screen in use up or down by `step` %.
    pub fn step(
        &mut self,
        ids: &[String],
        screens: &Screens,
        up: bool,
        step: u32,
    ) -> Result<Vec<BrightnessView>, String> {
        self.ensure(ids, screens, None);
        // A screen already at the end of its travel stays where it is.
        let targets: BTreeMap<String, u32> = ids
            .iter()
            .filter_map(|id| {
                let now = level_of(id, self.known.get(id)?);
                let next = if up { (now + step).min(100) } else { now.saturating_sub(step) };
                (next != now).then(|| (id.clone(), next))
            })
            .collect();
        let chosen: Vec<String> = targets.keys().cloned().collect();
        self.apply_to(&chosen, screens, |id| targets[id])?;
        Ok(self.views(ids))
    }

    fn apply_to(&mut self, chosen: &[String], screens: &Screens, level: impl Fn(&str) -> u32) -> Result<(), String> {
        let (mut done, mut first_error) = (false, None);
        for id in chosen {
            let level = level(id);
            match self.apply(id, &prefs_of(screens, id), level) {
                Ok(()) => done = true,
                Err(e) => first_error = first_error.or(Some(e)),
            }
        }
        match (done || chosen.is_empty(), first_error) {
            (false, Some(e)) => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(how: How, level: u32) -> Known {
        Known { how, level, wmi: None }
    }

    #[test]
    fn a_screen_that_answers_is_set_the_way_it_answered() {
        assert_eq!(settle(Some((How::Ddc, 40)), None, false, Some(known(How::Software, 10)), 10), known(How::Ddc, 40));
    }

    #[test]
    fn a_failed_read_keeps_a_screen_that_answered_before() {
        assert_eq!(settle(None, None, false, Some(known(How::Ddc, 40)), 100), known(How::Ddc, 40));
        assert_eq!(settle(None, None, false, None, 70), known(How::Software, 70));
        assert_eq!(settle(None, None, false, Some(known(How::Software, 30)), 30), known(How::Software, 30));
    }

    #[test]
    fn a_blocked_screen_falls_to_the_veil_whatever_it_was() {
        assert_eq!(settle(None, None, true, Some(known(How::Ddc, 40)), 100), known(How::Software, 100));
    }
}
