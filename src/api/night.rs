//! The parameters of the Night light and screen timeout requests.

use super::*;
use crate::display::nightlight::Mode;
use crate::display::screen_off;

fn bad(message: &str) -> RpcError {
    RpcError::new(INVALID_PARAMS, message)
}

/// A whole number from 0 up to `most`.
fn number(v: &Value, most: u32) -> Option<u32> {
    v.as_u64().filter(|n| *n <= u64::from(most)).and_then(|n| u32::try_from(n).ok())
}

/// `night.set`: `on`, `strength` from 0 to 100, or both.
pub(super) fn set(p: &Value) -> Result<Command, RpcError> {
    let on = match p.get("on") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad("on must be true or false"))?),
    };
    let strength = match p.get("strength") {
        None | Some(Value::Null) => None,
        Some(v) => Some(number(v, 100).ok_or_else(|| bad("strength must be from 0 to 100"))?),
    };
    if on.is_none() && strength.is_none() {
        return Err(bad("give on, strength or both"));
    }
    Ok(Command::NightSet { on, strength })
}

/// `night.schedule`: `mode` (`off`, `sunset_to_sunrise` or `set_hours`), and for set hours a `start` and an
/// `end`, in minutes since midnight from 0 to 1439.
pub(super) fn schedule(p: &Value) -> Result<Command, RpcError> {
    let mode = match p.get("mode").and_then(Value::as_str) {
        Some("off") => Mode::Off,
        Some("sunset_to_sunrise") => Mode::SunsetToSunrise,
        Some("set_hours") => Mode::SetHours,
        _ => return Err(bad("mode must be off, sunset_to_sunrise or set_hours")),
    };
    let time = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => number(v, 1439).map(Some).ok_or_else(|| bad("start and end must be minutes from 0 to 1439")),
    };
    let hours = match (time("start")?, time("end")?) {
        (Some(start), Some(end)) => Some((start, end)),
        (None, None) if mode != Mode::SetHours => None,
        _ => return Err(bad("set_hours needs a start and an end, and no other mode takes only one")),
    };
    Ok(Command::NightSchedule { mode, hours })
}

/// `power.set_screen_off`: `plugged_in`, `on_battery` or both, in seconds, 0 for never, one of the timeouts
/// of the list.
pub(super) fn set_screen_off(p: &Value) -> Result<Command, RpcError> {
    let timeout = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => number(v, u32::MAX)
            .filter(|s| screen_off::check(*s).is_ok())
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} must be a time from the list, in seconds, 0 for never"))),
    };
    let (plugged_in, on_battery) = (timeout("plugged_in")?, timeout("on_battery")?);
    if plugged_in.is_none() && on_battery.is_none() {
        return Err(bad("give plugged_in, on_battery or both"));
    }
    Ok(Command::ScreenOffSet { plugged_in, on_battery })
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
    const ANYONE: Peer =
        Peer { panel: false, own_image: false, api_enabled: true, mcp: false, mcp_on: false, assistants_edit: false };
    const ASSISTANT: Peer =
        Peer { panel: false, own_image: false, api_enabled: true, mcp: true, mcp_on: true, assistants_edit: true };

    #[test]
    fn night_light_is_open_to_other_apps_and_closed_to_assistants() {
        for (method, params) in [
            ("night.state", "{}"),
            ("night.set", r#"{"on":true}"#),
            ("night.set", r#"{"strength":40}"#),
            ("night.toggle", "{}"),
        ] {
            assert!(ask(method, params, ANYONE).is_ok(), "{method}");
            assert!(ask(method, params, PANEL).is_ok(), "{method}");
            assert_eq!(ask(method, params, ASSISTANT), Err(FORBIDDEN), "{method}");
        }
        assert_eq!(ask("night.state", "{}", ANYONE), Ok(Command::NightState));
        assert_eq!(ask("night.toggle", "{}", ANYONE), Ok(Command::NightToggle));
    }

    #[test]
    fn the_schedule_and_the_screen_timeout_are_for_the_settings_window_only() {
        for (method, params) in [
            ("night.schedule", r#"{"mode":"off"}"#),
            ("power.screen_off", "{}"),
            ("power.set_screen_off", r#"{"plugged_in":300}"#),
        ] {
            assert!(ask(method, params, PANEL).is_ok(), "{method}");
            assert_eq!(ask(method, params, ANYONE), Err(FORBIDDEN), "{method}");
            assert_eq!(ask(method, params, ASSISTANT), Err(FORBIDDEN), "{method}");
        }
    }

    #[test]
    fn night_set_takes_on_strength_or_both() {
        let set = |on, strength| Ok(Command::NightSet { on, strength });
        assert_eq!(ask("night.set", r#"{"on":false}"#, ANYONE), set(Some(false), None));
        assert_eq!(ask("night.set", r#"{"strength":0}"#, ANYONE), set(None, Some(0)));
        assert_eq!(ask("night.set", r#"{"on":true,"strength":100}"#, ANYONE), set(Some(true), Some(100)));
        for params in [r#"{}"#, r#"{"on":1}"#, r#"{"strength":101}"#, r#"{"strength":-1}"#, r#"{"strength":"5"}"#] {
            assert_eq!(ask("night.set", params, ANYONE), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn a_night_schedule_names_its_mode_and_for_set_hours_its_times() {
        let schedule = |mode, hours| Ok(Command::NightSchedule { mode, hours });
        assert_eq!(ask("night.schedule", r#"{"mode":"off"}"#, PANEL), schedule(Mode::Off, None));
        assert_eq!(
            ask("night.schedule", r#"{"mode":"sunset_to_sunrise"}"#, PANEL),
            schedule(Mode::SunsetToSunrise, None)
        );
        assert_eq!(
            ask("night.schedule", r#"{"mode":"set_hours","start":1320,"end":420}"#, PANEL),
            schedule(Mode::SetHours, Some((1320, 420)))
        );
        // Times may travel with another mode, to be kept for later.
        assert_eq!(
            ask("night.schedule", r#"{"mode":"off","start":60,"end":120}"#, PANEL),
            schedule(Mode::Off, Some((60, 120)))
        );
        for params in [
            r#"{}"#,
            r#"{"mode":"sunset"}"#,
            r#"{"mode":"set_hours"}"#,
            r#"{"mode":"set_hours","start":60}"#,
            r#"{"mode":"off","end":60}"#,
            r#"{"mode":"set_hours","start":1440,"end":0}"#,
            r#"{"mode":"set_hours","start":"7:00","end":0}"#,
        ] {
            assert_eq!(ask("night.schedule", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
    }

    #[test]
    fn the_screen_timeout_takes_a_time_from_the_list() {
        assert_eq!(ask("power.screen_off", "{}", PANEL), Ok(Command::ScreenOffGet));
        let set = |plugged_in, on_battery| Ok(Command::ScreenOffSet { plugged_in, on_battery });
        assert_eq!(ask("power.set_screen_off", r#"{"plugged_in":0}"#, PANEL), set(Some(0), None));
        assert_eq!(ask("power.set_screen_off", r#"{"on_battery":900}"#, PANEL), set(None, Some(900)));
        assert_eq!(
            ask("power.set_screen_off", r#"{"plugged_in":18000,"on_battery":60}"#, PANEL),
            set(Some(18_000), Some(60))
        );
        for params in [
            r#"{}"#,
            r#"{"plugged_in":301}"#,
            r#"{"on_battery":-1}"#,
            r#"{"plugged_in":"300"}"#,
            r#"{"plugged_in":2147483647}"#,
        ] {
            assert_eq!(ask("power.set_screen_off", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
    }
}
