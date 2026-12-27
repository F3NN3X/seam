# Integrations

The Stream Deck plugin, the local API and assistants

[Back to README](../README.md) · [All docs](README.md)

## Stream Deck

A Stream Deck plugin in `integrations/streamdeck` (version 0.10.1) puts Seam on keys. It talks to the running Seam over the local API, so **Let other apps control Seam** has to stay on in General.

| Action | What it does |
|---|---|
| Switch workspace | Pick a workspace on the current desk. The key lights while it's in use, with an amber dot once a window of it was moved or minimized. Pressing it puts them back. Tick **Open alongside** to switch without touching the other windows. |
| Snap back | Puts the windows of the workspace in use back. |
| Switch back | Switches to the workspace that was in use before this one. |
| Save windows | Saves the windows into the workspace in use, as **Save windows to the active workspace** does. |
| Tile screen | Puts the loose windows on the screen under the pointer into its zones. |
| Apply layout | Pick a screen (a Line Up number, or the screen under the pointer) and one of its layouts. Pressing it gives the screen that layout, as picking it on the Zones page does. The key lights while the screen has it, and its title is the layout's name unless you type your own. |
| Pause Seam | Pauses or resumes everything Seam does. The key lights while Seam is paused, and says "Full screen" while it waits for a game or full-screen app, unless you typed a title. |
| Line up screens | Opens Line Up. |
| Pause or resume remap, Zones on or off | Two-state keys that follow Seam, so they stay right when you change a setting elsewhere. |
| Next zone, Previous zone | Move the focused window. |
| Cycle stack | Puts the next window of the focused window's stack on top. |
| Rotate windows | Moves every snapped window on the screen under the pointer to the next zone. |
| Move window, Focus window | Pick a direction in the key's settings. They work as the shortcuts do. |
| Pin on top | Pins the focused window on top, or unpins it. |
| Release pinned windows | Takes back every pin and focus border Seam set. |
| Switch input | Pick a screen (a Line Up number). Pressing it sends that screen to the other input of the pair set on Monitor controls, like the shortcut. |
| Night light | Turns Windows' Night light on or off, like the shortcut. It has one look, since Seam's state doesn't say which way it is. Night light must have been opened once in Windows Settings. |
| Quick layout | Opens the overlay for picking the layout of the screen under the pointer, like the shortcut. |
| Focus on this window | Minimizes the other windows on the focused window's screen, and pressing it again brings them back. |
| Spotlight | Dims everything but the focused window. The key lights while Spotlight is on. |
| Jump to a screen | Opens Jump's preview of every screen, like the shortcut. Pick a screen (a Line Up number) in the key's settings to put the pointer in the middle of it at once. |
| Find the pointer | Shows the locator where the pointer is, like the shortcut. |
| Desk | Shows the active desk's name. Pressing it opens the Displays page. |

When Seam isn't running, every key says so and reconnects by itself once it is. The plugin can't check that the program answering on Seam's connection is really Seam, which Seam's own apps do. It only sends commands like "switch workspace" and reads status, so on a PC shared with other Windows accounts the most another account could do is see that status or ignore the keys. The [API docs](api.md#security-model) explain.

## Local API

Other programs on the PC can read Seam's status, switch workspaces, line up screens and move windows through a local, per-user named pipe, with no network. That is how the Stream Deck plugin works. **Let other apps control Seam** on General turns it on or off. The [API docs](api.md) cover every method, event and error, with client examples in PowerShell, Node and Python. The requests for screens and monitors (`brightness`, `ddc`, `color`, `input`, `night` and `power`, plus `displays.off` and `screen.prefs`) are under Status and config there, and an assistant is refused every one of them.

## Assistants (MCP)

An AI assistant that speaks MCP, such as Claude, can use Seam through `seam-mcp.exe`, which sits next to `seam.exe`. It can read status and your workspaces, switch workspaces without closing any window, Snap back and Switch back. **Let assistants use Seam (MCP)** on General is off until you turn it on, and takes effect at once. **Let assistants change workspaces** under it, also off, lets it also Quick save, rename, create and edit and remove rows and turn **Show every window** on or off, each with an Undo notice. Without it, an assistant can also stop a switch that is starting apps and put the pointer on a screen, which never changes the window in front. It can't close windows, change your settings or choose which programs a workspace starts. See [MCP](api.md#mcp).

To set one up, pick it under **Copy setup for…** on General and paste. `<path>` below is the full path of `seam-mcp.exe`, which General shows and fills in for you. Seam never runs these commands or edits another app's settings. The Store version has no `seam-mcp.exe`.

**Claude Code**, in PowerShell or Command Prompt:

```
claude mcp add --scope user seam -- "<path>"
```

**Codex**, in PowerShell or Command Prompt:

```
codex mcp add seam -- "<path>"
```

**Claude Desktop, Cursor and others**, in the assistant's MCP settings. Each backslash in the path is doubled, and if the settings already have `mcpServers`, add only the `seam` entry to it:

```json
{
  "mcpServers": {
    "seam": {
      "command": "<path>"
    }
  }
}
```

**Path only** copies just the path.
