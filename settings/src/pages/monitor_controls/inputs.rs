//! The pair of inputs one shortcut switches a screen between, under the Input row of Monitor controls.

use super::{Read, SELECT_WIDTH, change_prefs, list_name};
use crate::pages::shortcuts::shortcut_row;
use crate::panel::Panel;
use crate::theme::palette;
use crate::ui::{self, Choice, Row, row};
use gpui_kit::*;
use seam::display::vcp::VCP_INPUT;
use seam::display::{PrefsChange, ScreenPrefs, ScreenView};

/// Slot of the shortcut row's buttons, past the Shortcuts page's and a workspace's own.
const SHORTCUT_SLOT: usize = 7100;

/// The pair a switch starts with: the input shown now and the next one the screen lists. A screen can
/// answer with a high byte set. Starts at the first listed when the shown one isn't listed.
fn first_pair(listed: &[u8], shown: Option<u32>) -> Option<(u8, u8)> {
    let at = shown.and_then(|v| listed.iter().position(|l| u32::from(*l) == v & 0xFF)).unwrap_or(0);
    let pair = (*listed.get(at)?, *listed.get((at + 1) % listed.len())?);
    (pair.0 != pair.1).then_some(pair)
}

/// The second input once the first is `first`: as it was, unless it is now the first, then the next listed.
fn second_after(listed: &[u8], first: u8, second: u8) -> u8 {
    if second != first {
        return second;
    }
    let at = listed.iter().position(|v| *v == first).unwrap_or(0);
    listed.get((at + 1) % listed.len().max(1)).copied().unwrap_or(second)
}

/// "DisplayPort 1 and HDMI 2, Ctrl + Alt + I", or "no shortcut yet".
fn pair_line(first: &str, second: &str, keys: Option<&str>) -> String {
    let keys = keys.map_or_else(|| "no shortcut yet".to_string(), |k| k.replace('+', " + "));
    format!("{first} and {second}, {keys}")
}

/// What "Switch input with a shortcut" adds to the Input card: the switch and, with it on, the pair
/// and the shortcut. Nothing for a screen that lists fewer than two inputs.
pub(super) fn rows(
    screen: &ScreenView,
    prefs: &ScreenPrefs,
    read: &Read,
    (panel, view): (&Panel, &Entity<Panel>),
    window: &mut Window,
    cx: &mut Context<Panel>,
) -> Vec<Row> {
    let listed = read.caps.get(&VCP_INPUT).cloned().unwrap_or_default();
    if listed.len() < 2 {
        return Vec::new();
    }
    let p = palette(cx);
    let key = screen.key.clone();
    let name = |v: u8| list_name(VCP_INPUT, v, listed.iter().position(|l| *l == v).unwrap_or(0));
    let shown = read.values.iter().find(|c| c.code == VCP_INPUT).and_then(|c| c.current);
    let about = match prefs.inputs {
        None => "Go between two inputs with one key".to_string(),
        Some((a, b)) => pair_line(&name(a), &name(b), prefs.input_hotkey.as_deref()),
    };
    let toggle = {
        let (view, key, listed) = (view.clone(), key.clone(), listed.clone());
        move |on: bool, window: &mut Window, cx: &mut App| {
            let change = if on {
                let Some(pair) = first_pair(&listed, shown) else { return };
                PrefsChange { inputs: Some(Some(pair)), ..PrefsChange::default() }
            } else {
                PrefsChange { inputs: Some(None), input_hotkey: Some(None), ..PrefsChange::default() }
            };
            let key = key.clone();
            view.update(cx, |panel, cx| change_prefs(panel, &key, change, window, cx, |_, _, _| {}));
        }
    };
    let title = "Switch input with a shortcut";
    let switch = ui::switch("input-pair", title, prefs.inputs.is_some(), window, cx, toggle);
    let mut rows = vec![row(title, Some(about.into()), switch, p)];
    let Some((first, second)) = prefs.inputs else { return rows };
    let choose = |id: &'static str, label: &'static str, options: Vec<u8>, selected: u8, first_one: bool| {
        let options: Vec<Choice> = options.iter().map(|v| Choice::new(v.to_string(), name(*v))).collect();
        let (view, key, listed) = (view.clone(), key.clone(), listed.clone());
        ui::select(id, label, options, &selected.to_string(), SELECT_WIDTH, cx, move |picked, window, cx| {
            let Ok(picked) = picked.parse::<u8>() else { return };
            let pair = if first_one { (picked, second_after(&listed, picked, second)) } else { (first, picked) };
            let (key, view) = (key.clone(), view.clone());
            view.update(cx, |panel, cx| {
                let change = PrefsChange { inputs: Some(Some(pair)), ..PrefsChange::default() };
                change_prefs(panel, &key, change, window, cx, |_, _, _| {});
            });
        })
    };
    let others: Vec<u8> = listed.iter().copied().filter(|v| *v != first).collect();
    rows.push(row("First input", None, choose("input-first", "First input", listed.clone(), first, true), p));
    rows.push(row("Second input", None, choose("input-second", "Second input", others, second, false), p));
    let about = format!("Switch screen {}'s input from anywhere in Windows", screen.number);
    let action = format!("input:{key}");
    let slot = (SHORTCUT_SLOT, Some(about));
    rows.push(shortcut_row(panel, "Shortcut".into(), action, prefs.input_hotkey.as_ref(), slot, cx));
    rows
}

#[cfg(test)]
mod tests {
    use super::{first_pair, pair_line, second_after};

    #[test]
    fn the_pair_starts_at_the_input_shown_and_the_next_one_listed() {
        let listed = [0x0F, 0x11, 0x12];
        assert_eq!(first_pair(&listed, Some(0x11)), Some((0x11, 0x12)));
        // The last one goes round to the first.
        assert_eq!(first_pair(&listed, Some(0x12)), Some((0x12, 0x0F)));
        // A high byte, an input that isn't listed, and no answer.
        assert_eq!(first_pair(&listed, Some(0x0100_0011)), Some((0x11, 0x12)));
        assert_eq!(first_pair(&listed, Some(0x03)), Some((0x0F, 0x11)));
        assert_eq!(first_pair(&listed, None), Some((0x0F, 0x11)));
        // One input is no pair.
        assert_eq!(first_pair(&[0x0F], None), None);
        assert_eq!(first_pair(&[], None), None);
    }

    #[test]
    fn a_first_input_that_meets_the_second_moves_it_on() {
        let listed = [0x0F, 0x11, 0x12];
        assert_eq!(second_after(&listed, 0x0F, 0x11), 0x11);
        assert_eq!(second_after(&listed, 0x11, 0x11), 0x12);
        assert_eq!(second_after(&listed, 0x12, 0x12), 0x0F);
    }

    #[test]
    fn the_line_names_both_inputs_and_the_keys() {
        assert_eq!(
            pair_line("DisplayPort 1", "HDMI 2", Some("Ctrl+Alt+I")),
            "DisplayPort 1 and HDMI 2, Ctrl + Alt + I"
        );
        assert_eq!(pair_line("DisplayPort 1", "HDMI 2", None), "DisplayPort 1 and HDMI 2, no shortcut yet");
    }
}
