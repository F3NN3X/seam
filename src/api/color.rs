//! The parameters of the color profile requests.

use super::parse::{id_param, str_param};
use super::*;
use crate::display::icc::is_profile_name;

fn bad(message: &str) -> RpcError {
    RpcError::new(INVALID_PARAMS, message)
}

/// A profile file in Windows' color folder: a bare name ending in `.icc` or `.icm`.
fn file_param(p: &Value) -> Result<String, RpcError> {
    str_param(p, "file")?
        .filter(|f| is_profile_name(f))
        .ok_or_else(|| bad("file must be a file name ending in .icc or .icm, with no folder"))
}

/// `color.list`: the screen's `id`.
pub(super) fn list(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::ColorList { id: id_param(p)? })
}

/// `color.add`: the screen's `id` and the `path` of a profile, which is absolute and ends in `.icc` or `.icm`.
pub(super) fn add(p: &Value) -> Result<Command, RpcError> {
    let path = str_param(p, "path")?
        .filter(|path| std::path::Path::new(path).is_absolute())
        .filter(|path| std::path::Path::new(path).file_name().and_then(|f| f.to_str()).is_some_and(is_profile_name))
        .ok_or_else(|| bad("path must be a full path to a file ending in .icc or .icm"))?;
    Ok(Command::ColorAdd { id: id_param(p)?, path })
}

/// `color.default`: the screen's `id`, a `file`, and with `hdr` the screen's HDR profile.
pub(super) fn default(p: &Value) -> Result<Command, RpcError> {
    let hdr = match p.get("hdr") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad("hdr must be true or false"))?,
    };
    Ok(Command::ColorDefault { id: id_param(p)?, file: file_param(p)?, hdr })
}

/// `color.remove`: take a `file` off the screen's `id`.
pub(super) fn remove(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::ColorRemove { id: id_param(p)?, file: file_param(p)? })
}

/// `color.uninstall`: take a `file` out of Windows.
pub(super) fn uninstall(p: &Value) -> Result<Command, RpcError> {
    Ok(Command::ColorUninstall { file: file_param(p)? })
}

/// `color.per_user`: the screen's `id`, and `on` to use the account's own profiles.
pub(super) fn per_user(p: &Value) -> Result<Command, RpcError> {
    let on = p.get("on").and_then(Value::as_bool).ok_or_else(|| bad("on must be true or false"))?;
    Ok(Command::ColorPerUser { id: id_param(p)?, on })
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
    fn each_request_takes_its_parameters() {
        assert_eq!(ask("color.list", r#"{"id":"m"}"#, PANEL), Ok(Command::ColorList { id: "m".into() }));
        assert_eq!(
            ask("color.add", r#"{"id":"m","path":"C:\\Users\\me\\cal.icm"}"#, PANEL),
            Ok(Command::ColorAdd { id: "m".into(), path: r"C:\Users\me\cal.icm".into() })
        );
        let default = |hdr| Command::ColorDefault { id: "m".into(), file: "cal.icc".into(), hdr };
        assert_eq!(ask("color.default", r#"{"id":"m","file":"cal.icc"}"#, PANEL), Ok(default(false)));
        assert_eq!(ask("color.default", r#"{"id":"m","file":"cal.icc","hdr":true}"#, PANEL), Ok(default(true)));
        assert_eq!(
            ask("color.remove", r#"{"id":"m","file":"cal.icc"}"#, PANEL),
            Ok(Command::ColorRemove { id: "m".into(), file: "cal.icc".into() })
        );
        assert_eq!(
            ask("color.uninstall", r#"{"file":"cal.icc"}"#, PANEL),
            Ok(Command::ColorUninstall { file: "cal.icc".into() })
        );
        assert_eq!(
            ask("color.per_user", r#"{"id":"m","on":false}"#, PANEL),
            Ok(Command::ColorPerUser { id: "m".into(), on: false })
        );
    }

    #[test]
    fn a_file_is_a_bare_profile_name_and_a_path_is_absolute() {
        for params in [
            r#"{"id":"m","file":"cal.png"}"#,
            r#"{"id":"m","file":"C:\\x\\cal.icc"}"#,
            r#"{"id":"m","file":"..\\cal.icc"}"#,
            r#"{"id":"m","file":"a/cal.icc"}"#,
            r#"{"id":"m","file":".icc"}"#,
            r#"{"id":"m","file":7}"#,
            r#"{"id":"m"}"#,
            r#"{"file":"cal.icc"}"#,
            r#"{"id":"m","file":"cal.icc","hdr":"yes"}"#,
        ] {
            assert_eq!(ask("color.default", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
        for params in [
            r#"{"id":"m","path":"cal.icc"}"#,
            r#"{"id":"m","path":"cal\\cal.icc"}"#,
            r#"{"id":"m","path":"C:\\x\\cal.txt"}"#,
            r#"{"id":"m","path":"C:\\x\\"}"#,
            r#"{"id":"m"}"#,
            r#"{"path":"C:\\x\\cal.icc"}"#,
        ] {
            assert_eq!(ask("color.add", params, PANEL), Err(INVALID_PARAMS), "{params}");
        }
        assert_eq!(ask("color.per_user", r#"{"id":"m"}"#, PANEL), Err(INVALID_PARAMS));
        assert_eq!(ask("color.uninstall", r#"{"file":"x.icc\\y"}"#, PANEL), Err(INVALID_PARAMS));
    }

    #[test]
    fn only_seam_asks_for_color_profiles() {
        for (method, params) in [
            ("color.list", r#"{"id":"m"}"#),
            ("color.add", r#"{"id":"m","path":"C:\\a.icc"}"#),
            ("color.default", r#"{"id":"m","file":"a.icc"}"#),
            ("color.remove", r#"{"id":"m","file":"a.icc"}"#),
            ("color.uninstall", r#"{"file":"a.icc"}"#),
            ("color.per_user", r#"{"id":"m","on":true}"#),
        ] {
            assert!(ask(method, params, PANEL).is_ok(), "{method}");
            assert_eq!(ask(method, params, ANYONE), Err(FORBIDDEN), "{method}");
            assert_eq!(ask(method, params, ASSISTANT), Err(FORBIDDEN), "{method}");
        }
    }
}
