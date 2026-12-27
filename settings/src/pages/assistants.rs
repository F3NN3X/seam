//! General's assistant rows: the two MCP switches, and where `seam-mcp.exe` is, with what to
//! paste to set an assistant up.

use crate::panel::Panel;
use crate::theme::tokens::{self, text_style};
use crate::theme::{Palette, palette};
use crate::ui::{self, Row, dimmed, row, row_with, switch};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::WindowExt;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use serde_json::{Value, json};

/// `seam-mcp.exe` next to the exe running, where the installer and the zip put it, if
/// it is there. The Store copy doesn't have it.
fn mcp_path() -> Option<String> {
    let beside = std::env::current_exe().ok()?.with_file_name("seam-mcp.exe");
    beside.is_file().then(|| beside.display().to_string())
}

/// The menu under **Copy setup for…**: each item, what it copies for the exe at `path`, and
/// the notice that says where it goes. Seam only copies: it runs none of these.
fn setups(path: &str) -> [(&'static str, String, &'static str); 4] {
    const RUN: &str = "Copied. Run it in a terminal";
    let server = json!({ "mcpServers": { "seam": { "command": path } } });
    [
        // Quoted for the spaces, in PowerShell and in cmd. A Windows path can't hold a `"`.
        ("Claude Code", format!("claude mcp add --scope user seam -- \"{path}\""), RUN),
        ("Codex", format!("codex mcp add seam -- \"{path}\""), RUN),
        ("Claude Desktop, Cursor and others", format!("{server:#}"), "Copied. Add it to the assistant's MCP settings"),
        ("Path only", path.to_string(), "Copied the path to seam-mcp.exe"),
    ]
}

fn patching(view: &Entity<Panel>, patch: fn(bool) -> Value) -> impl Fn(bool, &mut Window, &mut App) + 'static + use<> {
    let view = view.clone();
    move |on: bool, window: &mut Window, cx: &mut App| {
        view.update(cx, |panel, cx| panel.patch(patch(on), window, cx));
    }
}

/// The rows after "Let other apps control Seam": MCP, what it may change, and where its exe is.
pub fn rows(panel: &Panel, view: &Entity<Panel>, window: &mut Window, cx: &mut Context<Panel>) -> Vec<Row> {
    let p: Palette = palette(cx);
    let (on, edit) = (panel.config.api.mcp, panel.config.api.assistants_edit);
    let master = switch(
        "mcp-enabled",
        "Let assistants use Seam (MCP)",
        on,
        window,
        cx,
        patching(view, |on| json!({ "api": { "mcp": on } })),
    );
    // It does nothing while the switch above is off, so it looks and acts unavailable.
    let edits = switch("assistants-edit", "Let assistants change workspaces", edit, window, cx, {
        let set = patching(view, |on| json!({ "api": { "assistants_edit": on } }));
        move |next, window, cx| {
            if on {
                set(next, window, cx);
            }
        }
    });
    let mut rows = vec![
        row(
            "Let assistants use Seam (MCP)",
            Some("Claude and other assistants can read status and switch workspaces".into()),
            master,
            p,
        ),
        dimmed(
            row(
                "Let assistants change workspaces",
                Some("Rename, edit and remove rows, each with an Undo notice. Needs the switch above".into()),
                edits,
                p,
            ),
            "assistants-edit-row",
            (!on).then_some("Turn on Let assistants use Seam (MCP) first"),
        ),
    ];
    {
        let path = mcp_path();
        let shown = text_style(div(), tokens::MONO)
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(p.text_secondary)
            .child(path.clone().unwrap_or_else(|| "Not included in this build".into()));
        let copy = path.map(|path| {
            ui::secondary("copy-mcp-setup", "Copy setup for…", cx).dropdown_menu(move |menu, _, _| {
                setups(&path).into_iter().fold(menu, |menu, (label, text, notice)| {
                    menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        window.push_notification(Notification::new().message(notice), cx);
                    }))
                })
            })
        });
        rows.push(dimmed(
            row_with("seam-mcp.exe", Some(shown.into_any_element()), div().children(copy)),
            "mcp-path-row",
            (!on).then_some("Only used while Let assistants use Seam (MCP) is on"),
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::setups;
    use serde_json::Value;

    const PATH: &str = r"C:\Users\Ann Lee\Program Files\Seam\seam-mcp.exe";

    #[test]
    fn each_item_copies_its_text_for_a_path_with_spaces_and_backslashes() {
        let [claude, codex, json, path] = setups(PATH).map(|(_, text, _)| text);
        assert_eq!(claude, r#"claude mcp add --scope user seam -- "C:\Users\Ann Lee\Program Files\Seam\seam-mcp.exe""#);
        assert_eq!(codex, r#"codex mcp add seam -- "C:\Users\Ann Lee\Program Files\Seam\seam-mcp.exe""#);
        assert_eq!(
            json,
            r#"{
  "mcpServers": {
    "seam": {
      "command": "C:\\Users\\Ann Lee\\Program Files\\Seam\\seam-mcp.exe"
    }
  }
}"#
        );
        assert_eq!(path, PATH);
    }

    #[test]
    fn the_json_parses_back_to_the_path() {
        let [_, _, (_, text, _), _] = setups(PATH);
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["mcpServers"]["seam"]["command"], PATH);
    }
}
