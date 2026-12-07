//! Brightness: over DDC/CI for an external screen, through WMI for a built-in one, and with a dark
//! veil for a screen that answers neither. The worker owns an `Engine` and is the only one to use it.

use super::ddc::{self, DdcError};
use super::prefs::ScreenPrefs;
use super::vcp::{BrightnessView, How};
use super::{veil, wmi};
use std::collections::BTreeMap;

/// What Seam keeps for each connected screen, by id.
pub type Screens = BTreeMap<String, ScreenPrefs>;

/// How a screen in use is set, and what its brightness was last known to be.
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
}

fn prefs_of(screens: &Screens, id: &str) -> ScreenPrefs {
    screens.get(id).cloned().unwrap_or_default()
}

impl Engine {
    /// Each screen's brightness and how it is set, in the order of `ids`. Reading takes 50 ms or
    /// more a screen, so it is done when a screen isn't known yet, and when asked.
    pub fn read(&mut self, ids: &[String], screens: &Screens) -> Vec<BrightnessView> {
        let targets = ddc::targets().unwrap_or_default();
        let prefs = |id: &str| prefs_of(screens, id);
        let mut found: BTreeMap<String, (How, u32)> = BTreeMap::new();
        for t in &targets {
            if let Some(instance) = &t.wmi {
                let _bus = ddc::bus();
                if let Some(v) = wmi::brightness(instance.clone()) {
                    found.insert(t.id.clone(), (How::Builtin, prefs(&t.id).range.to_slider(v)));
                }
            }
        }
        for (id, level) in ddc::read_brightness(&targets, &prefs) {
            found.insert(id, (How::Ddc, level));
        }
        let mut known = BTreeMap::new();
        for t in targets {
            let entry = match found.get(&t.id) {
                // A screen that answers now has no veil.
                Some(&(how, level)) => {
                    veil::drop_level(&t.id);
                    Known { how, level, wmi: t.wmi }
                }
                // A failed read keeps what was known: a screen that answered once stays settable.
                None => match self.known.remove(&t.id).filter(|k| k.how != How::Software) {
                    Some(k) => k,
                    None => Known { how: How::Software, level: veil::level(&t.id).unwrap_or(100), wmi: None },
                },
            };
            known.insert(t.id, entry);
        }
        self.known = known;
        self.views(ids)
    }

    fn views(&self, ids: &[String]) -> Vec<BrightnessView> {
        ids.iter()
            .map(|id| match self.known.get(id) {
                Some(k) => BrightnessView { id: id.clone(), level: Some(k.level), how: k.how },
                None => BrightnessView { id: id.clone(), level: None, how: How::None },
            })
            .collect()
    }

    /// Read the screens if one of those asked for isn't known.
    fn ensure(&mut self, ids: &[String], screens: &Screens, which: Option<&str>) {
        let missing = match which {
            Some(id) => !self.known.contains_key(id),
            None => self.known.is_empty(),
        };
        if missing {
            self.read(ids, screens);
        }
    }

    fn apply(&mut self, id: &str, prefs: &ScreenPrefs, pct: u32) -> Result<(), String> {
        let known = self.known.get_mut(id).ok_or("That screen isn't in use")?;
        match known.how {
            How::Software => veil::set(id, pct),
            How::Builtin => {
                let instance = known.wmi.clone().ok_or("That screen isn't in use")?;
                let _bus = ddc::bus();
                wmi::set_brightness(instance, prefs.range.to_hw(pct))?;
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
                let now = self.known.get(id)?.level;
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
