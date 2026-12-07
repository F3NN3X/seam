//! The parameters of the brightness and DDC/CI requests.

use super::parse::{id_param, str_param};
use super::*;
use crate::display::PrefsChange;
use crate::display::Range;
use crate::display::vcp::BRIGHTNESS_CODES;
use crate::hotkey;

fn bad(message: &str) -> RpcError {
    RpcError::new(INVALID_PARAMS, message)
}

/// A whole number from 0 up to `most`.
fn number(v: &Value, most: u64) -> Option<u32> {
    v.as_u64().filter(|n| *n <= most).and_then(|n| u32::try_from(n).ok())
}

/// A code, 0 to 255.
fn code(v: &Value) -> Option<u8> {
    number(v, 255).and_then(|n| u8::try_from(n).ok())
}

/// `brightness.set`: a screen's `id`, or every screen's with none, and a `level` from 0 to 100.
pub(super) fn brightness_set(p: &Value) -> Result<Command, RpcError> {
    let level = p.get("level").and_then(|v| number(v, 100)).ok_or_else(|| bad("level must be from 0 to 100"))?;
    Ok(Command::BrightnessSet { id: str_param(p, "id")?, level })
}

/// `brightness.step`: `up`, true or false.
pub(super) fn brightness_step(p: &Value) -> Result<Command, RpcError> {
    let up = p.get("up").and_then(Value::as_bool).ok_or_else(|| bad("up must be true or false"))?;
    Ok(Command::BrightnessStep { up })
}

/// `ddc.caps`: the screen's `id`, and `refresh` to read the list again.
pub(super) fn caps(p: &Value) -> Result<Command, RpcError> {
    let refresh = match p.get("refresh") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad("refresh must be true or false"))?,
    };
    Ok(Command::DdcCaps { id: id_param(p)?, refresh })
}

/// `ddc.values`: the screen's `id`, and `all` to include the codes that have no name.
pub(super) fn values(p: &Value) -> Result<Command, RpcError> {
    let all = match p.get("all") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad("all must be true or false"))?,
    };
    Ok(Command::DdcValues { id: id_param(p)?, all })
}

/// `ddc.set`: the screen's `id`, a `code` from 0 to 255 and a `value` from 0 to 65535.
pub(super) fn set(p: &Value) -> Result<Command, RpcError> {
    let id = id_param(p)?;
    let code = p.get("code").and_then(code).ok_or_else(|| bad("code must be from 0 to 255"))?;
    let value = p.get("value").and_then(|v| number(v, 65_535)).ok_or_else(|| bad("value must be from 0 to 65535"))?;
    Ok(Command::DdcSet { id, code, value })
}

/// `input.switch`: the `screen`, by Line Up number from 1 or by id.
pub(super) fn input_switch(p: &Value) -> Result<Command, RpcError> {
    let screen = match p.get("screen") {
        Some(Value::String(id)) if !id.is_empty() => ScreenRef::Id(id.clone()),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .map(ScreenRef::Number)
            .ok_or_else(|| bad("screen must be a screen number from 1, or a screen id"))?,
        None => return Err(bad("screen is required")),
    };
    Ok(Command::InputSwitch { screen })
}

/// `screen.prefs`: a screen's `key` and at least one of `blocked`, `brightness_code` (0x10, 0x13,
/// 0x6B or null), `range` (`[lowest, highest]`, up to 100), `extra_codes`, `inputs` (two input
/// values, or null), `input_hotkey` (keys such as `Ctrl+Alt+I`, or null) and `quick_codes` (the codes
/// the quick panel shows).
pub(super) fn prefs(p: &Value) -> Result<Command, RpcError> {
    let key = str_param(p, "key")?.filter(|k| !k.is_empty()).ok_or_else(|| bad("key is required"))?;
    let mut change = PrefsChange::default();
    if let Some(blocked) = p.get("blocked") {
        change.blocked = Some(blocked.as_bool().ok_or_else(|| bad("blocked must be true or false"))?);
    }
    if let Some(value) = p.get("brightness_code") {
        change.brightness_code = Some(match value {
            Value::Null => None,
            v => Some(
                code(v)
                    .filter(|c| BRIGHTNESS_CODES.contains(c))
                    .ok_or_else(|| bad("brightness_code must be 16, 19 or 107"))?,
            ),
        });
    }
    if let Some(range) = p.get("range") {
        let pair = range
            .as_array()
            .filter(|a| a.len() == 2)
            .and_then(|a| Some(Range(number(&a[0], 100)?, number(&a[1], 100)?)));
        change.range =
            Some(pair.filter(|r| r.valid()).ok_or_else(|| {
                bad("range must be a lowest and a highest from 0 to 100, the lowest below the highest")
            })?);
    }
    if let Some(codes) = p.get("extra_codes") {
        let list =
            codes.as_array().filter(|a| a.len() <= 64).and_then(|a| a.iter().map(code).collect::<Option<Vec<u8>>>());
        change.extra_codes = Some(list.ok_or_else(|| bad("extra_codes must be up to 64 codes from 0 to 255"))?);
    }
    if let Some(pair) = p.get("inputs") {
        change.inputs = Some(match pair {
            Value::Null => None,
            v => Some(
                v.as_array()
                    .filter(|a| a.len() == 2)
                    .and_then(|a| Some((code(&a[0])?, code(&a[1])?)))
                    .ok_or_else(|| bad("inputs must be two input values from 0 to 255, or null"))?,
            ),
        });
    }
    if let Some(keys) = p.get("input_hotkey") {
        change.input_hotkey = Some(match keys {
            Value::Null => None,
            Value::String(k) if hotkey::parse(k).is_some() => Some(k.clone()),
            _ => return Err(bad("input_hotkey must be keys such as Ctrl+Alt+I, or null")),
        });
    }
    if let Some(codes) = p.get("quick_codes") {
        let list =
            codes.as_array().filter(|a| a.len() <= 64).and_then(|a| a.iter().map(code).collect::<Option<Vec<u8>>>());
        change.quick_codes = Some(list.ok_or_else(|| bad("quick_codes must be up to 64 codes from 0 to 255"))?);
    }
    if change.is_empty() {
        return Err(bad(
            "give at least one of blocked, brightness_code, range, extra_codes, inputs, input_hotkey and quick_codes",
        ));
    }
    Ok(Command::ScreenPrefs { key, change })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: &str, peer: Peer) -> Result<Command, i32> {
        let line = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#);
        parse_request(&line, peer).map(|(_, c)| c).map_err(|(_, e)| e.code)
    }

    const PANEL: Peer =
        Peer { panel: true, own_image: false, api_enabled: true, mcp: false, mcp_on: false, assistants_edit: false };
    const OWN: Peer =
        Peer { panel: false, own_image: true, api_enabled: false, mcp: false, mcp_on: false, assistants_edit: false };
    const ANYONE: Peer =
        Peer { panel: false, own_image: false, api_enabled: true, mcp: false, mcp_on: false, assistants_edit: false };
    const ASSISTANT: Peer =
        Peer { panel: false, own_image: false, api_enabled: true, mcp: true, mcp_on: true, assistants_edit: true };

    #[test]
    fn brightness_takes_a_level_from_0_to_100() {
        for (params, want) in [
            (r#"{"level":0}"#, Command::BrightnessSet { id: None, level: 0 }),
            (r#"{"id":"m","level":100}"#, Command::BrightnessSet { id: Some("m".into()), level: 100 }),
            (r#"{"id":null,"level":42}"#, Command::BrightnessSet { id: None, level: 42 }),
        ] {
            assert_eq!(ask("brightness.set", params, ANYONE), Ok(want), "{params}");
        }
        for params in [
            r#"{}"#,
            r#"{"level":101}"#,
            r#"{"level":-1}"#,
            r#"{"level":"50"}"#,
            r#"{"level":50.5}"#,
            r#"{"id":7,"level":5}"#,
        ] {
            assert_eq!(ask("brightness.set", params, ANYONE), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn a_step_says_which_way() {
        assert_eq!(ask("brightness.step", r#"{"up":true}"#, ANYONE), Ok(Command::BrightnessStep { up: true }));
        assert_eq!(ask("brightness.step", r#"{"up":false}"#, ANYONE), Ok(Command::BrightnessStep { up: false }));
        for params in [r#"{}"#, r#"{"up":1}"#, r#"{"up":"yes"}"#] {
            assert_eq!(ask("brightness.step", params, ANYONE), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn what_changes_a_screen_is_open_to_other_apps_and_what_reads_it_is_not() {
        // Like seam.pause: any app the API is on for, and no assistant.
        for (method, params) in [
            ("brightness.set", r#"{"level":5}"#),
            ("brightness.step", r#"{"up":true}"#),
            ("displays.off", "{}"),
            ("input.switch", r#"{"screen":1}"#),
        ] {
            assert!(ask(method, params, ANYONE).is_ok(), "{method}");
            assert_eq!(ask(method, params, ASSISTANT), Err(FORBIDDEN), "{method}");
        }
        assert_eq!(ask("displays.off", "{}", ANYONE), Ok(Command::DisplaysOff));
        for (method, params) in [
            ("brightness.get", "{}"),
            ("ddc.caps", r#"{"id":"m"}"#),
            ("ddc.values", r#"{"id":"m"}"#),
            ("ddc.set", r#"{"id":"m","code":18,"value":40}"#),
            ("screen.prefs", r#"{"key":"k","blocked":true}"#),
        ] {
            assert!(ask(method, params, PANEL).is_ok(), "{method}");
            assert!(ask(method, params, OWN).is_ok(), "{method}");
            assert_eq!(ask(method, params, ANYONE), Err(FORBIDDEN), "{method}");
            assert_eq!(ask(method, params, ASSISTANT), Err(FORBIDDEN), "{method}");
        }
    }

    #[test]
    fn an_input_switch_names_its_screen_by_number_or_id() {
        let switch = |screen| Ok(Command::InputSwitch { screen });
        assert_eq!(ask("input.switch", r#"{"screen":2}"#, ANYONE), switch(ScreenRef::Number(2)));
        assert_eq!(ask("input.switch", r#"{"screen":"m"}"#, ANYONE), switch(ScreenRef::Id("m".into())));
        for params in [r#"{}"#, r#"{"screen":0}"#, r#"{"screen":-1}"#, r#"{"screen":1.5}"#, r#"{"screen":""}"#] {
            assert_eq!(ask("input.switch", params, ANYONE), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn caps_and_values_name_a_screen() {
        assert_eq!(ask("ddc.caps", r#"{"id":"m"}"#, PANEL), Ok(Command::DdcCaps { id: "m".into(), refresh: false }));
        assert_eq!(
            ask("ddc.caps", r#"{"id":"m","refresh":true}"#, PANEL),
            Ok(Command::DdcCaps { id: "m".into(), refresh: true })
        );
        assert_eq!(ask("ddc.values", r#"{"id":"m"}"#, PANEL), Ok(Command::DdcValues { id: "m".into(), all: false }));
        assert_eq!(
            ask("ddc.values", r#"{"id":"m","all":true}"#, PANEL),
            Ok(Command::DdcValues { id: "m".into(), all: true })
        );
        for (method, params) in [
            ("ddc.caps", "{}"),
            ("ddc.caps", r#"{"id":"m","refresh":"yes"}"#),
            ("ddc.values", "{}"),
            ("ddc.values", r#"{"id":3}"#),
            ("ddc.values", r#"{"id":"m","all":1}"#),
        ] {
            assert_eq!(ask(method, params, PANEL), Err(INVALID_PARAMS), "{method} {params}");
        }
    }

    #[test]
    fn a_code_is_a_byte_and_a_value_fits_sixteen_bits() {
        let set = |code, value| Command::DdcSet { id: "m".into(), code, value };
        assert_eq!(ask("ddc.set", r#"{"id":"m","code":0,"value":0}"#, PANEL), Ok(set(0, 0)));
        assert_eq!(ask("ddc.set", r#"{"id":"m","code":255,"value":65535}"#, PANEL), Ok(set(255, 65_535)));
        for params in [
            r#"{"code":18,"value":1}"#,
            r#"{"id":"m","value":1}"#,
            r#"{"id":"m","code":18}"#,
            r#"{"id":"m","code":256,"value":1}"#,
            r#"{"id":"m","code":18,"value":65536}"#,
            r#"{"id":"m","code":-1,"value":1}"#,
            r#"{"id":"m","code":"18","value":1}"#,
        ] {
            assert_eq!(ask("ddc.set", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn prefs_name_a_screen_and_change_what_is_given() {
        let key = |change| Ok(Command::ScreenPrefs { key: "GBT3214/1".into(), change });
        assert_eq!(
            ask("screen.prefs", r#"{"key":"GBT3214/1","blocked":true}"#, PANEL),
            key(PrefsChange { blocked: Some(true), ..PrefsChange::default() })
        );
        assert_eq!(
            ask(
                "screen.prefs",
                r#"{"key":"GBT3214/1","brightness_code":19,"range":[10,90],"extra_codes":[135,226]}"#,
                PANEL
            ),
            key(PrefsChange {
                brightness_code: Some(Some(0x13)),
                range: Some(Range(10, 90)),
                extra_codes: Some(vec![0x87, 0xE2]),
                ..PrefsChange::default()
            })
        );
        assert_eq!(
            ask("screen.prefs", r#"{"key":"GBT3214/1","inputs":[15,17],"input_hotkey":"Ctrl+Alt+I"}"#, PANEL),
            key(PrefsChange {
                inputs: Some(Some((0x0F, 0x11))),
                input_hotkey: Some(Some("Ctrl+Alt+I".into())),
                ..PrefsChange::default()
            })
        );
        assert_eq!(
            ask("screen.prefs", r#"{"key":"GBT3214/1","inputs":null,"input_hotkey":null}"#, PANEL),
            key(PrefsChange { inputs: Some(None), input_hotkey: Some(None), ..PrefsChange::default() })
        );
        assert_eq!(
            ask("screen.prefs", r#"{"key":"GBT3214/1","brightness_code":null,"extra_codes":[]}"#, PANEL),
            key(PrefsChange { brightness_code: Some(None), extra_codes: Some(vec![]), ..PrefsChange::default() })
        );
    }

    #[test]
    fn prefs_take_the_codes_the_quick_panel_shows() {
        let key = |change| Ok(Command::ScreenPrefs { key: "k".into(), change });
        assert_eq!(
            ask("screen.prefs", r#"{"key":"k","quick_codes":[18,135]}"#, PANEL),
            key(PrefsChange { quick_codes: Some(vec![0x12, 0x87]), ..PrefsChange::default() })
        );
        assert_eq!(
            ask("screen.prefs", r#"{"key":"k","quick_codes":[]}"#, PANEL),
            key(PrefsChange { quick_codes: Some(vec![]), ..PrefsChange::default() })
        );
        for params in [r#"{"key":"k","quick_codes":[256]}"#, r#"{"key":"k","quick_codes":"18"}"#] {
            assert_eq!(ask("screen.prefs", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn prefs_refuse_what_cant_be_kept() {
        let many: Vec<u32> = (0..65).collect();
        let too_many = format!(r#"{{"key":"k","extra_codes":{many:?}}}"#);
        for params in [
            r#"{}"#,
            r#"{"key":""}"#,
            r#"{"key":"k"}"#,
            r#"{"key":"k","blocked":"yes"}"#,
            r#"{"key":"k","brightness_code":18}"#,
            r#"{"key":"k","brightness_code":"16"}"#,
            r#"{"key":"k","range":[50,50]}"#,
            r#"{"key":"k","range":[80,20]}"#,
            r#"{"key":"k","range":[0,101]}"#,
            r#"{"key":"k","range":[0]}"#,
            r#"{"key":"k","range":{"lo":0,"hi":100}}"#,
            r#"{"key":"k","extra_codes":[256]}"#,
            r#"{"key":"k","extra_codes":"87"}"#,
            r#"{"key":"k","inputs":[15]}"#,
            r#"{"key":"k","inputs":[15,256]}"#,
            r#"{"key":"k","inputs":"15,17"}"#,
            r#"{"key":"k","input_hotkey":"nonsense"}"#,
            r#"{"key":"k","input_hotkey":5}"#,
            too_many.as_str(),
        ] {
            assert_eq!(ask("screen.prefs", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
    }
}
