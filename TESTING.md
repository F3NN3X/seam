# Manual test checklist

Run these on a release build, with logging on unless a step says otherwise:

```
target\release\seam.exe --log
```

Quit any running Seam first. The log is `%APPDATA%\Seam\seam.log`. Back up `%APPDATA%\Seam\config.json` before you start.

## Test desk

| Line Up number | Log index | Screen | Resolution | Scaling | Position |
|---|---|---|---|---|---|
| 1 | 0 | PG32UCDM | 3840×2160 | 125% | Primary, centre |
| 2 | 1 | LG HDR QHD | 2560×1440 | 100% | Above screen 1 |
| 3 | 2 | HDMI panel | 1920×550 | 100% | Below screen 4 |
| 4 | 3 | U3477 | 1440×3440 | 100% | Right of screen 1 |

The HDMI panel reports no DPI (`raw_dpi=0`), so **R** can only guess a scale of 1 for that border.

Line Up has three borders, in this order. You drag the lines on the second screen named:

1. Screen 2 → screen 1
2. Screen 1 → screen 4
3. Screen 4 → screen 3

On this desk, **Also align Windows arrangement** is expected to refuse. See [Align arrangement](#align-arrangement).

## Upgrading from v0.1

Start with a v0.1 `config.json` that has saved borders.

- [ ] **Migration.** Start Seam once. `config.json` now has `"version": 2`, a `desks` entry with every border from the old `layouts`, and no `layouts`. `"tray_click"` is `"line_up"`.
- [ ] **Backup.** `config.v1.json.bak` sits next to `config.json` and holds the original file. Restart Seam. It's unchanged.
- [ ] **Crossings.** The log shows `resolved 3 of 3 saved link(s)`, and crossings land where they did before.
- [ ] **Desk name.** The connected desk's `name` is `PG32UCDM + 3 more` and its `last_seen` is now. Change the `name` by hand and restart. Your name stays.
- [ ] **New screens.** Unplug a screen and replug it. The smaller set gets its own desk, named after its first screen, and the full desk is untouched.
- [ ] **Going back.** Quit Seam. To return to v0.1, replace `config.json` with `config.v1.json.bak`. A v0.1 build can't read the borders in a v2 file.

## Tile this screen's windows

Set a key for **Tile this screen's windows** on Shortcuts (it has no key until you set one). Start with screen 1 set to None and the other windows closed.

- [ ] **Two windows, no layout.** Open Notepad and Calculator on screen 1 and press the key with the pointer on screen 1. They go side by side in two columns, the focused one in the first. A notification says "Tiled 2 windows on screen 1" and offers Undo. The Zones page shows Changed for screen 1.
- [ ] **One window.** Close one: the key shows "Nothing to tile" and no layout is saved.
- [ ] **Three windows.** With a third window and screen 1 set to None again, the key picks Main + stack: the focused window takes the large zone on the left, the others the stacked zones.
- [ ] **Five windows.** With five windows and None, the key picks 3x2, and with ten windows nine are tiled and the notification says one was left where it was.
- [ ] **Existing layout.** Pick Grid for screen 1. Snap one window into the top-left zone, then open three more and press the key. The snapped window stays, the others take the free zones nearest to them, and the layout is still Grid. With more windows than zones, the notification says how many were left.
- [ ] **Left alone.** Pin one window on top, make another sticky, minimize a third, and run Task Manager as administrator. None of them moves. A window on another screen doesn't move either.
- [ ] **Undo.** Click the notification within 8 seconds: every window goes back to where it was, and a layout the tile picked is gone from the Zones page. After 8 seconds a click does nothing, and the log says it was too late.
- [ ] **Tray, one screen.** With one screen connected, the tray menu has **Tile windows** and it tiles that screen.
- [ ] **Tray, two screens.** With two screens, **Tile windows** is a submenu with Screen 1 and Screen 2, numbered as in Line Up. Each tiles its own screen whatever screen the pointer was on.
- [ ] **API.** `screen.tile` with no params tiles the screen under the pointer and answers `{ok, tiled, left}`. With `{"number":2}` it tiles screen 2, and `{"number":9}` answers error 1. With zones off it answers error 3.
- [ ] **Other window manager.** While komorebi runs, the key does nothing and the notification says why.
- [ ] **Stream Deck.** The **Tile screen** action does what the key does.

## Quick layout

Set a key for **Quick layout** on Shortcuts (it has no key until you set one). Make one custom layout for screen 1 only and one for any screen.

- [ ] **Open on each screen.** Put the pointer on each screen in turn and press the key. A panel opens in the middle of that screen, titled with its number, and takes focus. It shows the built-in layouts first, then the custom ones, then None, numbered from 1. The layout the screen has is marked with an amber ring and says "In use", and no thumbnail is tinted amber.
- [ ] **Keys 1 to 9.** Open windows on the screen and press 2. The screen takes the second layout and its windows move into the zones, one to a zone. The panel stays open, the mark moves, and no Undo notification appears. Press 4 to try another.
- [ ] **Arrows and Enter.** The arrows move a white ring over the thumbnails, left and right by one and up and down by a row. Enter picks the one it is on.
- [ ] **Ctrl+Z.** After two picks, Ctrl+Z puts the screen back to the first pick's layout, and again to the one it had when the panel opened. With nothing left to undo it does nothing.
- [ ] **Quick picks.** Press 2, 3 and Ctrl+Z as fast as you can. When it settles, the "In use" mark is on the layout the Zones page shows for the screen, and Ctrl+Z goes back through what was actually applied.
- [ ] **Toggle.** Pressing the key again while the panel is open closes it.
- [ ] **Focus.** The window that was in front when you opened the panel still takes the largest zone of a pick. If Windows keeps the focus elsewhere, the panel closes by itself after a moment.
- [ ] **Esc and click.** Esc closes the panel. So does a click outside it, which also goes through to what was under it. A click on a thumbnail picks it and the panel stays open.
- [ ] **More than nine.** With more than nine layouts on the screen, the arrows scroll the grid a row at a time, the numbers follow what is shown, and the header says which ones are shown.
- [ ] **Used on.** A custom layout tied to screen 1 shows on screen 1's panel but not on screen 2's, unless screen 2 is using it. One for any screen shows on both.
- [ ] **Zones off.** Turn zones off and open the panel. It says zones are off. A pick is saved, and the Zones page shows it, but no window moves.
- [ ] **Other window manager.** While komorebi runs, the panel opens with a line saying Seam leaves the windows to it, and a pick only saves.
- [ ] **API.** `zones.quick` with no params opens it on the screen under the pointer and takes focus. `{"number":9}` answers error 1.
- [ ] **Stream Deck.** The **Quick layout** action opens the panel.

## Overview

Set a key for **Show overview** on Shortcuts (it has no key until you set one). Make two virtual desktops (Win+Ctrl+D), rename the second "Mail", and open windows on both: some on every screen, one minimized, one File Explorer folder, one Store app (Calculator), and Seam's own window. Turn on debug logging.

- [ ] **Speed.** With 30 or more windows open, press the key. The log's `overview: first paint N ms after the key (list M ms), …` line gives the time to the first full paint. Write N and M down here for the desk, at debug level. Repeat three times; the first can be slower while the virtual desktop manager starts.
- [ ] **Every screen.** Each screen fills with its own windows, each in a tile with a live preview that moves (play a video), the app's icon and its title under it. The window that was in front is selected with a white ring and says "In use". The minimized one shows its app's icon and name instead of a preview, and says "Minimized". No tile is tinted amber and nothing has a pill.
- [ ] **Not listed.** Seam's own window, the taskbar, tool windows and the overview itself aren't tiles. Alt+Tab while it's open doesn't show it.
- [ ] **Desktops.** With windows on "Mail", each screen shows "This desktop" over its own windows and "Mail" over those on the other desktop, with icons, not previews. A desktop without a name shows as "Desktop 2". Calculator suspended on another desktop shows once, or not at all, never as a blank tile.
- [ ] **Search.** Type part of a title: only matching tiles stay, the best first, and the header counts them. Type an app's name ("explorer", "file explorer" once the names are read): its windows come first. Backspace widens it, Ctrl+Backspace clears it. A search with no match says so and how to change it.
- [ ] **Arrows.** The arrows move the ring to the next tile that way, and past the last tile on a screen onto the screen beside it. Tab and Shift+Tab go through every tile in order and wrap. Home and End go to the first and last.
- [ ] **Go.** Enter, or a click on a tile, brings that window to front and closes the overview. A minimized one is restored. A tile under "Mail" takes Windows to that desktop with the window in front.
- [ ] **Esc.** Esc closes it and the window that was in front is in front again. A click away from every tile closes it too, as does Alt+Tab to another app.
- [ ] **Toggle.** Pressing the key again while it is open closes it. The tray menu's **Overview** opens it.
- [ ] **Drag to a zone.** Drag a tile a little way: the previews go and each screen shows its zones, numbered. The zone under the pointer is lit amber. Drop it there: the window lands in that zone, focused, and the overview closes. Drag it out of the zone afterwards: it gets the size it had before.
- [ ] **Drag to a screen.** On a screen with no zones, the whole screen is one target, "Move to screen N". A drop centres the window there at its size. The window's own screen, with no zones, says it has none and isn't a target.
- [ ] **Drag cancel.** Esc during a drag goes back to the tiles, with no move. So does a drop in a gap between zones.
- [ ] **Other desktop.** A tile under "Mail" doesn't start a drag, and the footer says why. Minimize a window on "Mail": it shows under "Mail", not "This desktop".
- [ ] **Administrator.** Run a terminal as administrator and drag its tile: no drag starts, and the footer says it runs as administrator, so Seam can't move it.
- [ ] **Search field.** A click on the search field or a desktop's label leaves the overview open.
- [ ] **Closed meanwhile.** Close a window from its taskbar button while the overview is open, then press Enter on its tile: the overview closes. Open it from a terminal, close the terminal with a timer (`timeout 5 & exit` in cmd), and press Esc after it has gone: the overview closes.
- [ ] **Not responding.** With an app hung (a debugger paused on it works), its tile shows its icon and "Not responding", Enter brings it to front, and a drag says it can't be moved.
- [ ] **Busy apps.** With a not-responding app open, the key still opens the overview at once, and Esc closes it at once while icons are still filling in.
- [ ] **Screen reader.** With Narrator on (Win+Ctrl+Enter), open the overview: it reads "Seam overview" and the selected window as "app - title". Arrow to another tile: it reads that one. Type a search that keeps nothing: it reads "0 windows" once nothing is selected. Hover tiles with the mouse: it reads each.
- [ ] **Repaint while icons fill in.** With 30 or more windows, the tiles get their app names and icons without the whole screen flickering, and the arrows and typing stay smooth meanwhile. The second open of the same session logs a first-paint time no longer than the first.
- [ ] **Double press.** Press the key twice fast, and call `overview.show` twice: one overview opens, never two. After it closes, the key opens it again at once.
- [ ] **Search with an emoji.** A title with an emoji is found by typing the emoji (Win+.).
- [ ] **Minimized drop.** Drag the minimized window's tile to a zone: it is restored straight into the zone.
- [ ] **Smart tiling.** With tiling on for screen 1, drag one of its tiled windows to screen 2's zone: it lands there, its old neighbours fill the gap, and it isn't tiled again when a new window opens. Drag a window onto a tiled screen's zone: the footer says it floats there, and it lands over that tile without taking it.
- [ ] **Stacks.** Open the overview with a stack member in front and close it with Esc: the stack's top hasn't changed and its mark doesn't flicker.
- [ ] **Full screen.** With a game or an F11 browser in front and Step aside on, the key does nothing. With the overview open, Seam doesn't step aside (the log has no "Seam steps aside" line).
- [ ] **High contrast.** Turn on a high contrast theme and open it: it takes the theme's colours, and the lit zone and the ring use the highlight colour.
- [ ] **Scaling.** On a desk with screens at 100% and 150%, the text and tiles are the same physical size on both, and the previews are sharp.
- [ ] **Corner.** On the Windows page, set **Open the overview from a corner** to top left. Push the pointer into the desk's top-left corner and hold it still: the overview opens after about half a second, and only once while the pointer stays. Esc, move away and back: it opens again. Pass through the corner quickly: nothing. Drag a window into the corner and hold it there: nothing, also after letting go, until the pointer leaves and comes back. With two screens side by side, the right screen's top-left corner (where the pointer crosses) does nothing; on a staggered desk, an outer corner of either screen works. Try each of the four corners, and a desk with screens at 100% and 200%. Pause Seam: nothing opens, and the log has "pointer watch: hook uninstalled"; resume: "hook installed". With a game or an F11 browser in front, nothing opens, Step aside on or off. On a single screen, click the desktop (or press Win+D) and rest in the corner: it opens. Drag a divider handle into the corner: nothing. With the setting off, the log has no "pointer watch" line and the hook timing line is unchanged. Change the display layout in Windows' Display settings: the corner follows the new outer corner.
- [ ] **API.** `overview.show` opens it and answers at once; a second call while it's open changes nothing. From `seam-mcp` it answers error 4.
- [ ] **Show Seam's shortcuts.** Set a key for it on Shortcuts, plus Move window left, Spotlight and a workspace's key. Press it: a sheet opens over the screen the pointer is on, with Windows listing Move window left before Spotlight, and Workspaces listing the workspace first. A key another app holds, and every key while Seam is paused, is left off. Esc, a click, the key again and Alt+Tab close it. Clear all keys: it says "No shortcuts are set. Set them on the Shortcuts page". At 225% text size with many keys set, no keycaps run over each other. Turn Animation effects off: it appears with no fade.
- [ ] **Desktop jumps.** With windows on two desktops, press Ctrl+Tab: the selection goes to the first window of the other desktop's group, and again wraps back to the first. Ctrl+Shift+Tab, Page Down and Page Up do the same in their direction. With one desktop's windows only, they select that group's first window. Type a search that matches windows on one desktop only: the jump stays in that group. Put the pointer over a group's label and turn the wheel: down goes to the next group, up to the previous one. The wheel over a tile does nothing.

## Rotate windows and Reset sizes

Set keys for **Rotate windows** and **Reset sizes** on Shortcuts (neither has a key until you set one). Use a screen with the Grid layout and three or four windows snapped in it.

- [ ] **Rotate.** Press the Rotate key with the pointer on that screen. Every snapped window goes to the next zone and the last to the first, and a notification offers Undo. Press the same key with Shift added: they go the other way. If the key already has Shift in it, only the one direction works.
- [ ] **Undo.** Click the notification within 8 seconds: every window goes back. After 8 seconds a click does nothing.
- [ ] **Left alone.** Pin one snapped window on top, minimize another and float a third. Rotate. The pinned window stays, its zone is stepped over, the minimized and floating ones don't move, and the notice says how many stayed. A window of an app running as administrator stays too.
- [ ] **A stack moves as one.** Make a stack of two windows in one zone (**S** while dragging, or `window.stack`). Rotate: both go to the next zone and are still a stack there, with the same one on top. Undo puts the stack back whole.
- [ ] **A window over two zones.** Snap one window over two zones (Ctrl while dragging). Rotate: it stays, and the zones it covers are stepped over.
- [ ] **Changed, then reset.** Drag a divider so the layout shows **Changed** on the Zones page, then press the Reset key with the pointer on that screen. The layout goes back to the template it was cut like, say Grid, its windows follow it zone for zone, and a notification offers Undo, which gives back the dragged layout and the windows. Reset again: a notice says the layout hasn't been changed. A layout with a zone added or removed can't be reset, and the notice says Seam can't tell which layout it came from.
- [ ] **Tiled screen, rotate.** Turn on smart tiling on a screen with four windows and rotate. They step round the tiles, floating ones stay out, and a window you moved by hand with Win+arrow floats first and is not moved back. Undo puts them in their old tiles.
- [ ] **Tiled screen, reset.** On a tiled screen drag a gap's handle, then press Reset. The splits are even again (Main + stack goes back to its default share), and Undo gives the dragged splits back.
- [ ] **API.** `screen.rotate` with `{"number":2,"dir":"back"}` rotates screen 2 the other way and answers `{ok, moved, left}`. `screen.reset_sizes` answers the same, and `3` with the reason for a layout that hasn't changed. `{"number":9}` answers `1`, and a `dir` that isn't `next` or `back` answers -32602.
- [ ] **Across screens.** With three screens (one with zones, one without, one tiled), bind **Rotate windows across screens** and press it. The windows on the first two swap places, a window in zone 2 lands in zone 2 where there is one, a maximized window stays maximized, the tiled screen's windows stay, and Undo puts every window back. With Shift added it goes the other way.
- [ ] **Assistants.** With **Let assistants use Seam (MCP)** on, an assistant's call of either answers that assistants can't do that.
- [ ] **Stand-by.** With Seam paused, or another window manager running, both keys say why in a notice and nothing moves.

## Tray and shortcuts

- [ ] **Menu.** Right-click the tray icon, on a desk with workspaces: status lines, a greyed **Workspace** heading, the workspaces with a mark on the one in use, **Switch back to** the previous one (only when there is one) and **Put windows back**, then **Tile windows**, **Free all windows** (only while a screen is tiled) and **Release pinned windows**, a separator, **Line up screens**, **Pause pointer remap**, **Pause Seam** (shortcuts written beside them) and **Overview**, a separator, **Open Seam** and **Quit Seam**. On a desk with no workspaces, the Workspace heading and everything up to **Put windows back** is missing. See also [The 0.8 Seam window](#the-08-seam-window).
- [ ] **Left-click, migrated.** With `"tray_click": "line_up"`, left-click opens Line Up. Press Esc.
- [ ] **Left-click, new install.** With `"tray_click": "open"`, left-click opens the Seam window.
- [ ] **Line up shortcut.** Press Ctrl+Shift+Alt+L. Line Up opens. Press Esc.
- [ ] **Pause shortcut.** Press Ctrl+Shift+Alt+P. Crossings stop remapping and the tooltip says paused. Press it again and they work.
- [ ] **Shortcut taken.** Have another app hold Ctrl+Shift+Alt+L, then start Seam. Seam runs, and `state.get` lists it in `hotkey_errors`.
- [ ] **Window shortcuts.** Shift+Win+Alt+arrows and Ctrl+Shift+Alt+arrows are registered by default, and next zone, previous zone, the swaps and the three pin keys aren't. If another app holds one, `state.get` lists it in `hotkey_errors` (for example `move_up`).
- [ ] **Mouse button recorded.** On Shortcuts, press **Change** on a row, hold Ctrl+Alt and press the back button over the sidebar, over a button and over the page. Each time the row shows Ctrl, Alt and Mouse 4, nothing under the pointer is pressed and the window doesn't go back. The back button alone, or with Shift, does nothing while the row records. Repeat with forward and the middle button.
- [ ] **Mouse button pressed.** With a page open in a browser, hold Ctrl+Alt and press the back button: the shortcut runs and the browser doesn't go back, also when Ctrl and Alt are let go before the button. Back alone, and Ctrl+Alt+Shift with it, do what they did before.
- [ ] **Win and Alt with a mouse button.** Set a shortcut to Win and a side button and one to Alt and the middle button. Press each and let go: Start doesn't open and Notepad's menu doesn't take the focus.
- [ ] **Focus from a mouse button.** Put Show overview, Jump to a screen, Focus window to the left and a workspace on mouse buttons. Each takes the focus as it does from keys.
- [ ] **Mouse buttons, standing by.** Pause Seam from a mouse button: the same button resumes it and the others go to the app. While a full-screen video plays, only Reset screens and Jump to a screen work.
- [ ] **Two on one mouse button.** Give two shortcuts the same button: the first in Seam's order works, the other is red with "Also used by" and `state.get` lists it in `hotkey_errors`.
- [ ] **Ease balloon.** With Ease cursor movement off, click the balloon. The Seam window opens.

## Local API

Use a small client that opens `\\.\pipe\seam-<your username>` and writes one JSON line at a time.

- [ ] **Own account only.** Run the client as another Windows user. It's refused.
- [ ] **State.** `{"jsonrpc":"2.0","id":1,"method":"state.get"}` returns the 4 screens and 3 lined-up borders.
- [ ] **Remap.** `remap.set` with `{"on":false}`. Crossings stop remapping, and a subscribed client gets `state.changed`. Turn it back on.
- [ ] **Events.** Subscribe with `events.subscribe`, unplug the U3477. `desk.changed` arrives. Open and cancel Line Up. `lineup.finished` arrives with `saved` false.
- [ ] **Identify.** `screen.identify` with `{"number":4}`. The number shows on the U3477 for 1.5 s.
- [ ] **Off switch.** Set `api.enabled` to false in `config.json` and reload. Calls from your client get error 5.
- [ ] **Someone else's pipe.** Quit Seam. From another Windows user, or a script that runs as a different account, create `\\.\pipe\seam-<your username>` first, then start `seam-settings.exe`. Nothing connects, and the log says the pipe is served by another user's process.
- [ ] **Copied exe.** Copy `seam.exe` to another folder and connect from it. `app.quit` and `update.ready` are refused with error 4, and with `api.enabled` false the calls get error 5.
- [ ] **Capture.** A test client that isn't Seam gets error 4 from `workspace.capture`, and `workspace.switch` still works.
- [ ] **Bad input.** Send a line that isn't JSON, an unknown method, and a line over 1 MB. You get errors, or the connection closes, and Seam keeps running.
- [ ] **Slow client.** Subscribe and stop reading while a second client toggles the remap for 30 s. Events go out at most 10 times a second, so the first client is dropped after about 26 s, and crossings stay smooth.
- [ ] **Idle client.** In PowerShell run `$c = [System.IO.Pipes.NamedPipeClientStream]::new('.', "seam-$env:USERNAME", 'InOut'); $c.Connect()` and send nothing. After 30 s the log says `api client dropped: no request in 30 s`, and `$c.ReadByte()` returns -1. Connect again, send a `state.get` line every 20 s for a minute. It stays open.
- [ ] **Subscriber stays.** Connect the same way, send `{"jsonrpc":"2.0","id":1,"method":"events.subscribe","params":{"topics":["state"]}}` and a newline, then wait 2 minutes without sending anything. It's still connected, nothing is logged about it, and toggling the remap from the tray still delivers `state.changed`. The Stream Deck plugin and the panel stay connected the same way.
- [ ] **Busy.** Open the tray menu and send `remap.set`. It's answered once the menu closes.
- [ ] **Hook timing.** Note `hook stats` with a client spamming `state.get`. It matches a run without one.

### Assistants (MCP)

Needs an MCP client such as Claude Desktop with `seam-mcp.exe` added as a stdio server (the path is on General), or a console: `seam-mcp.exe` reads one JSON line at a time on stdin.

- [ ] **Off by default.** On a new config General shows **Let assistants use Seam (MCP)** off and **Let assistants change workspaces** off and dimmed, and clicking the second does nothing. Search finds both, and Help has **Assistants (MCP)**.
- [ ] **Off answers.** With the master switch off, send `initialize`, then `tools/call` `seam_state`. The result has `isError` true and says "Assistant access is off in Seam, General". With **Debug log** on, the log shows no assistant calls.
- [ ] **On at once.** Leave `seam-mcp.exe` running, turn the master switch on in the Seam window and call `seam_state` again: it answers, with no restart. Turn it off and the next call is refused again.
- [ ] **Connected.** With it on and an assistant started, General says "An assistant is connected" (it shows after `initialize`, before any call). Close the assistant and, within a few seconds, it says "None connected". The API count of connected apps doesn't include the assistant.
- [ ] **Path.** **Copy** puts the full path of `seam-mcp.exe` next to `seam-settings.exe` on the clipboard, and it works pasted into the assistant's config. A copy of `seam-mcp.exe` in another folder is held to the same switches.
- [ ] **Read and act tools.** `seam_workspaces`, `seam_workspace`, `seam_workspace_status` read what the Workspaces page shows. `seam_switch_workspace` with a name switches and closes nothing, even for a workspace whose Other windows says Close. Snap back and Switch back work. Quick save needs the second switch, as the **Quick save needs the second switch** step below says.
- [ ] **Edits off.** With the second switch off, `seam_rename_workspace` is an error result saying changing workspaces is off. Nothing changed.
- [ ] **Edits on.** Turn the second switch on. Rename a workspace, change a row with `seam_edit_row` (`shown` `minimized`, then a `target` `{"zone":2}`, then `launch` false), `seam_set_show_all`, `seam_remove_row` and `seam_create_workspace`. Each shows a notice, and clicking it within 8 seconds puts the change back: a removed row comes back in its place, and a created workspace goes away. The log names the assistant.
- [ ] **Edits can't reach further.** `seam_edit_row` with `launch` true is refused. A `target` zone the screen doesn't have is refused. An `exe`, `open_with` or `hotkey` argument changes nothing. The workspace's programs and shortcut are as they were.
- [ ] **Not in the list.** Through the console send `tools/call` with an unknown tool such as `seam_close_window`: a JSON-RPC error. A raw API call from `seam-mcp.exe`'s image (a renamed copy of a test client) to `config.patch` or `app.quit` answers 4.
- [ ] **Snap back and Switch back close nothing.** With a workspace whose Other windows says Close in use and one window of another app open, `seam_snap_back` and `seam_switch_back` leave that window open. The tray's own Snap back still closes it.
- [ ] **Quick save needs the second switch.** With only the master switch on, `seam_quick_save` is refused with a message about changing workspaces. With both on it saves and shows Undo.
- [ ] **API switch.** Turn **Let other apps control Seam** off while an assistant is connected: its next call is refused at once. Turn it on again and it works without restarting.
- [ ] **Many assistants.** Start five assistants (or `seam-mcp.exe` consoles) at once. The Seam window and the Stream Deck plugin still connect.
- [ ] **Update with an assistant running.** With an assistant running its `seam-mcp.exe`, update from About twice in a row (or install over it). Both succeed, `seam-mcp.exe.old` and `seam-mcp.exe.old.1` may stay until the assistant exits and the next update, and the assistant restarts the server on its next use. The installer stops `seam-mcp.exe` first.
- [ ] **Update manifest.** An installed 0.7.0 still finds and installs a release whose `latest.json` has `optional`, and leaves `seam-mcp.exe` as it was.
- [ ] **Store copy.** General shows "Not included in this build" for `seam-mcp.exe`, with no Copy button.
- [ ] **Creating many.** With 50 workspaces on the desk, `seam_create_workspace` is refused.
- [ ] **Packaging.** The portable zip and the installer both hold `seam-mcp.exe` next to `seam.exe`, and the installer puts it in the install folder.

## Line Up

- [ ] **Open.** Choose **Line Up Screens…** in the tray menu. Every screen shows its number. Border 1 of 3 is active, and the keyboard works straight away.
- [ ] **Border 1.** Drag a line on screen 1, then drag empty space to move both. Both lines follow the pointer, and the pointer crosses at the new position while you adjust.
- [ ] **Border 2.** Press Enter. The active screen moves to screen 4, and arrow keys, Shift, Ctrl and Tab all work there.
- [ ] **Border 3.** Press Enter. The active screen moves to screen 3.
- [ ] **Backspace.** Goes back one border and keeps what you set there. On border 1 it does nothing.
- [ ] **R.** Resets the current border to the guess from EDID. On border 3 this is a scale of 1.
- [ ] **Esc.** Closes every overlay without saving. `config.json` is unchanged and the previous layout is active again.
- [ ] **Enter during a drag, middle border.** Hold the mouse button mid-drag and press Enter. The drag ends, the next border opens, and the app stays up. Releasing the button later moves nothing.
- [ ] **Enter during a drag, last border.** Same, on border 3. Line Up finishes and the app stays up.
- [ ] **Finish.** Press Enter on the last border. A balloon appears, the saved layout has 3 borders, and the log shows `resolved 3 of 3 saved link(s)`.
- [ ] **Screens that only meet on the desk.** With screen 2 above 1 and screen 4 to the right of both, open Line Up again after the first run. A fourth border, screen 2 to screen 4 on the right edge of 2, follows the other three, even though 2 and 4 don't touch in Windows. Line it up and finish: the log shows `resolved 4 of 4 saved link(s)`, and Displays lists it as lined up.
- [ ] **Crossing it.** Move left off the upper part of screen 4. The pointer enters screen 2 where the lines meet, not the top-right of screen 1. Lower down it still enters screen 1. Move right off screen 2 and it enters screen 4.
- [ ] **Align arrangement.** With that border saved, Align arrangement only moves screens along borders that touch in Windows, and the 2 to 4 border stays lined up afterwards.

## Glue

Two steps move a screen in Display settings. Ask before moving a screen, and note where it was so it can go back.

- [ ] **Make a gap (ask before moving a screen).** In Display settings, drag screen 4 about 100 px right of screen 1 and press Apply. The log shows `display change`, and the 1 to 4 border is either kept or dropped with `dropped`.
- [ ] **Line Up offers it.** Open Line Up. A pair found only from the pixel layout starts off, as under **G turns it off**, and a pair the screens' sizes put side by side starts glued. After the touching borders comes "Glue screen 4 to screen 1". Both facing edges are dashed amber with "Gap in Windows, 100 px" beside them, and the lines are bright, because the screens' sizes put them side by side. The step says which way to move each line, such as "straight below" or "level with".
- [ ] **G turns it off.** Press G. Screen 4 reads "Glue screen 4 to screen 1?" with "Press G, then line them up as they stand on your desk" and "Enter: skip", and screen 1 reads "Screen 4, to the right, may touch this one on your desk. Look at screen 4 to glue them". The lines and edges dim. Dragging, arrows, Tab and R do nothing, and the pointer is a plain arrow on screen 4. Press G again and it's back as it was, with "G unglues them" under the tips.
- [ ] **Crossing the gap.** While it's glued, move right off screen 1 at the height of the lines. The pointer rests at the edge, then enters screen 4 where the lines meet once you've pushed about 60 px (the **Glued edge push** default). Move left off screen 4 and it comes back the same way. A quick flick crosses at once. The log shows `remap` lines for `border 0->3`.
- [ ] **Resting resets.** Push a little way past the edge, move back onto screen 1 or slide along the edge, then push again. It takes the full push again to cross.
- [ ] **Auto-hide taskbar on a glued edge.** On my desk, with the 4K to panel glue saved and the 4K's taskbar set to hide on its bottom edge, push slowly down off the 4K. The taskbar slides up and the pointer stays on it. Keep pushing and the pointer crosses to the panel. Pull back up before that and nothing crosses.
- [ ] **Off means Windows.** Turn it off with G and cross again. The pointer stops at the edge of screen 1, as it does without Seam.
- [ ] **Saving.** Glue it, finish Line Up. In `config.json` the 1 to 4 border has `"glued": true`, and no other border has a `glued` key. Restart Seam: the log shows the link resolved, and crossing still works.
- [ ] **Displays.** The border row reads "Glued to the right edge of 1" next to "Lined up today". On the map, screen 4 sits against screen 1, not off to the side.
- [ ] **Align.** With **Also align Windows arrangement** ticked, finish Line Up. On this desk the plan is still refused for screen 3, and the gap is untouched. If a move would take screen 4 out from right of screen 1, the balloon names it: "Moving screen N would break its glue with screen M".
- [ ] **Skipping.** Open Line Up, press G to turn the glue off, and finish. The 1 to 4 border is gone from `config.json`.
- [ ] **Close the gap (ask before moving a screen).** Glue it again and finish. Then drag screen 4 back against screen 1 in Display settings. The border still resolves, crossings land where the lines meet, and after another Line Up the border keeps `"glued": true`.
- [ ] **Put it back.** Restore the arrangement you noted, and check the original three borders resolve.

## Line Up aids

On my desk the HDMI panel is screen 3, the U3477 is screen 4 and the PG32UCDM is screen 1.

- [ ] **Named steps.** Open Line Up. The step titles read like "Line up screen 3 (HDMI) with screen 4 (U3477)" and "Glue screen 3 (HDMI) to screen 1 (PG32UCDM)", and the reference screen's text names both screens the same way.
- [ ] **Stripes.** On both screens of a step a band of faint diagonal stripes, about 6 cm deep, runs along the shared edge. Line the two screens up well: the stripes run on straight across the bezel. Drag both lines by 20 px on screen B: they step by about that much. Drag only one line: the spacing on B changes. They follow the lines as you drag, and the blue and pink lines stay the clear ones.
- [ ] **Gap.** On the glue step the stripes carry on across the gap when the lines are right.
- [ ] **Dimmed steps.** With N on, or an unglued gap, no stripes show.
- [ ] **No size.** A screen with no EDID size, if you have one: the step text says "No stripe check: a screen on this pair reports no size", and the band is missing on both screens.
- [ ] **M off.** With **Type measurements in Line Up** off, nothing mentions M and pressing it does nothing.
- [ ] **M on.** Turn **Type measurements in Line Up** on and open Line Up. Screen B's text adds "M: type the offset in cm". Press M: "Screen 4's top edge is [ _ ] cm below screen 3's top edge". Tab flips below and above. Type "1,5" or "1.5": one separator only, no letters. Backspace deletes a digit. Esc closes the field and leaves the lines alone, and Enter and Backspace still mean next and back with the field closed.
- [ ] **M applies.** Measure the offset between two screens' top edges with a ruler, type it and press Enter. The lines move, the stripes run on straight across, and dragging afterwards still works. A negative offset (above) moves B's lines the other way.
- [ ] **M and no size.** With a screen that reports no size, B's text says typing isn't offered and M does nothing.

## Not on your desk

On my desk the panel (screen 3) touches the U3477 (screen 4) in Windows, 18 px below the 4K, but sits under the 4K on the desk, glued to it.

- [ ] **Line Up offers N.** Open Line Up and go to the screen 4 to screen 3 border. Under the tips, screen 3 reads "Screen 3 doesn't touch screen 4 on your desk? Press N, and Seam stops the pointer crossing here".
- [ ] **N turns it on.** Press N. Screen 3 reads "Screen 3 doesn't touch screen 4 on your desk", and screen 4 says Seam stops the pointer crossing here. The lines and edges dim, and dragging, arrows, Tab and R do nothing. Press N again and it's back as it was.
- [ ] **Saving.** Press N and finish. In `config.json` the 4 to 3 border has `"not_on_desk": true`, and no other border has that key. Open Line Up again: the step starts with N on.
- [ ] **Up off the panel.** Push slowly up off the panel where the 4K is above it on the desk. The pointer rests at the edge, never lands on the U3477, and after about 60 px enters the 4K where the glue lines meet. A quick flick crosses at once.
- [ ] **Blocked where no glue maps.** Push up off the right part of the panel, past where the 4K ends on the desk. The pointer stays at the edge and never reaches the U3477. Push down off the bottom of the U3477 over the panel: it stays on the U3477.
- [ ] **Off means Windows.** Press N to turn it off and finish. Going up off the panel under the U3477 lands on the U3477 again, as Windows has it.
- [ ] **Displays.** With it on, the 4 to 3 row reads "Not on your desk" and "The pointer stops at this edge". On the map the panel sits under the 4K, not under the U3477.
- [ ] **Align.** With it on, Align arrangement doesn't move the panel to match the 4 to 3 border.
- [ ] **Games and remote input.** In a game that confines the pointer, or over Remote Desktop, the pointer moves between screen 4 and the panel as Windows has it.

## Screens

Open **Screens** under Displays. Do these on a desk where a wrong mode is easy to undo, with a second screen to look at.

- [ ] **Keep a refresh rate.** Pick another refresh rate. A dialog says "Keep these display settings?" and "Seam puts the previous settings back in 15 s", counting down. **Keep changes** closes it and the rate stays.
- [ ] **Let a resolution revert.** Pick another resolution and leave the dialog alone. After 15 s the screen goes back, the dialog closes and a notice says "Put the previous display settings back". Do it again and press **Undo changes**, or Esc: the screen goes back at once.
- [ ] **Reset screens while a change waits.** Pick a resolution the screen shows badly (or turn a screen off with a second one to look at), and before the dialog times out press Ctrl+Win+Shift+R. The screen comes back at once, the dialog closes and a notice "Screens reset" says "Put back the change waiting to be kept". Do it again with the tray menu's **Reset screens**.
- [ ] **Screen details.** Open **Details** on each screen's page. It is closed to begin with. Model, serial number, week and year made, size, native mode, refresh range and, on an HDR screen, peak brightness match the screen's spec sheet or its own menu. A field the screen doesn't report isn't there. **Copy details** puts the same lines on the clipboard, and a notice says so. A screen whose EDID Windows can't read (some capture cards and virtual screens) says "This screen doesn't report its details". To make a test fixture from a real screen, run a debug build with `SEAM_DUMP_EDID=1` and `SEAM_LOG=1`: `seam.log` gets one `edid` line per screen, once per run. It has the serial number, so anonymise it before it goes into a test.
- [ ] **Reset screens with nothing waiting.** Keep a change of scale, then press Ctrl+Win+Shift+R: the notice says "Windows' saved display settings are back" and the scale goes back. Lower a software-dimmed screen's brightness first and the dimming comes off. On **Shortcuts**, **Reset screens** reads Ctrl+Win+Shift+R, can be changed or cleared (a cleared key stays cleared after a restart), and searching "reset screens" finds it.
- [ ] **Change and revert from history.** Change a screen's scale, then its resolution and keep it. Open **Recent changes** at the bottom of Screens: the closed row says "Last: Resolution 3840 × 2160 on screen 1, just now", and the open list has both changes, newest first, each with "Screen 1, from Screens, 21:04" and a **Revert** button. **Revert** the resolution: the Keep dialog opens, and **Keep changes** puts the old resolution back. The list has the revert as a new row, and the first row has no **Revert** now (the value is already as it was). **Revert** the scale: it goes back at once, with no dialog.
- [ ] **A color profile in history.** Make another profile the default of a screen on **Screens**. **Recent changes** lists "Color profile A.icm → B.icc" with **Revert**, and the open list ends with "Brightness changes aren't listed". **Revert** puts A back at once, with no dialog. Remove A from the screen on Color profiles: the row has no **Revert**, and `display.history.revert` answers "That color profile isn't on this screen any more".
- [ ] **A revert refused while unplugged.** With two screens, change the resolution of screen 2, then unplug it. Its rows in **Recent changes** have no **Revert**, and `display.history.revert` for its `id` answers `3` "That screen isn't connected". Plug it in again: **Revert** is back. While a change waits to be kept, `display.history.revert` answers `3` "Keep or undo the last change first".
- [ ] **History survives a restart and a bad file.** Quit and start Seam: the list is still there. Quit, put `not json` into `%LOCALAPPDATA%\Seam\display-history.json` and start: the list is empty and `seam.log` (with Debug log on) says it could not be read. Make 25 changes: only the newest 20 are listed.
- [ ] **Quit or kill Seam.** Change the resolution, then quit Seam from the tray within 15 s: the screen goes back before it exits. Crash recovery has its own item below.
- [ ] **Seam stops during the 15 s.** Change the resolution (or turn HDR on), then end `seam.exe` in Task Manager before the 15 s run out. The screen keeps the new mode for now. Start Seam: within a few seconds the screens come back as they were (HDR too), a balloon says "Display settings put back after Seam stopped", and `seam.log` has a line for it. Start Seam again: no balloon. Then change the resolution and press **Keep changes** before ending `seam.exe`: the next start leaves the screens alone and shows no balloon.
- [ ] **A screen plugged in during the 15 s.** Change the resolution of one screen, then plug in another screen (or wake one from a dock) before the 15 s run out, and leave the dialog alone. After the 15 s the changed screen goes back, the new screen stays on, and `seam.log` says "a screen came or went since the change, putting back what Windows saved". Unplug a screen during the 15 s instead: the remaining screens go back the same way.
- [ ] **A switch from the Seam window with slow levels.** Give a workspace **Set screens when switching** with a resolution change, a brightness and monitor controls on two screens (one slow to answer DDC/CI, or with its DDC/CI blocked), and press **Switch now** on Workspaces. The Keep dialog shows within about 5 s of the screens changing, and its countdown has about 10 s left: the 15 s count from the change. The switch's notice lists the levels that ran out of time as skipped ("Seam stopped waiting for the screens"), and the screens go back 15 s after the change if it isn't kept.
- [ ] **A revert that fails.** Change the resolution, unplug another screen and let the 15 s run out. If Windows won't take the old settings, a notice says "Seam couldn't put the previous display settings back" with the reason, and Seam tries again every 5 s.
- [ ] **Save a display preset.** Under **Presets**, press **Save current screens as preset**. A name field opens in the card; type "Desk" and press Enter. A notice says "Saved «Desk»" and the row's second line says how many screens and what it sets, such as "2 screens: main screen, mode, orientation, scale, HDR, profile, brightness". Saving with an empty name, or leaving the field empty, saves nothing.
- [ ] **Apply a preset with a risky mode.** Save a preset, then change a screen's resolution, refresh rate, orientation and scale by hand and keep them. Orientation waits to be kept like the resolution. Press **Apply** on the preset. The screen goes back to the saved mode, **Keep these display settings?** asks, and a notice says "Applied «Desk»" with "1 waiting to be kept". **Undo changes** puts the other mode back; apply again and **Keep changes** leaves the preset's mode. No window moves, and the workspace in use doesn't change.
- [ ] **A preset's shortcut.** In a preset's **...** menu, **Set shortcut** opens Shortcuts filtered to "Apply preset Desk", with no key set. Record one, change a screen's scale, close the Seam window and press the key: the scale goes back and a balloon says "Applied «Desk»". Clear the key and it does nothing.
- [ ] **A preset in the tray.** With no presets on a desk, the tray menu has no **Display presets**. With one or more, the submenu lists them with their shortcuts, and choosing one applies it and shows the same balloon. Choosing one while a change waits to be kept shows "Preset not applied" with "Keep or undo the last change first", not "Applied".
- [ ] **A screen that isn't connected.** Save a preset with two screens in use, unplug one (or turn it off in Windows) and apply. The connected screen is set, and the notice says "1 skipped" with "Screen: That screen isn't connected". **Update from screens** keeps what was saved for the screen that is away.
- [ ] **Delete and Undo a preset.** **Delete** in the **...** menu removes the row and a notice says "Deleted «Desk»" with Undo. Undo puts the preset back in its place with its shortcut. Rename and **Update from screens** change the row and, after Update, "Saved «Desk»".
- [ ] **Several screens.** With three or more screens lined up side by side, change the resolution of the middle one. The others move aside without a refusal or a long flicker, and **Undo changes** puts them all back.
- [ ] **Kept for good.** Change the refresh rate, keep it and restart Windows: the rate is still the one you kept. Do the same for orientation, and for turning a screen off.
- [ ] **One change at a time.** While a change waits to be kept, `display.set` of anything (also scale or main screen) answers "Keep or undo the last change first".
- [ ] **Close the window.** Change the resolution, then close the settings window. The screen still goes back after 15 s. Open the window while a change waits: the dialog is there with the time left.
- [ ] **Orientation.** Pick **Portrait**, then **Landscape**. The other screens move aside and back, and each change asks to be kept.
- [ ] **Turn a screen off and on.** Switch off **Use this screen** on a screen that isn't the only one. Its row then shows only **Use this screen**, with "Turn it on to change its settings". Switch it on and keep it: it comes back to the right of the others.
- [ ] **The last screen.** With one screen in use, **Use this screen** is dimmed and says "This is the only screen in use". `display.set` with `"active": false` answers "Seam can't turn off the last screen".
- [ ] **Scale with Undo.** Pick another scale. A notice says "Set scale to 150%" with **Undo**, and no dialog opens. **Undo** puts the old scale back.
- [ ] **HDR.** On an HDR screen, switch **HDR** on and off. Each asks to be kept like a resolution. On a screen without HDR the row reads "Not supported".
- [ ] **Main screen.** On a screen that isn't main, press **Make this my main screen**. A notice says "Made screen 2 your main screen" with **Undo**, the taskbar moves and the row now reads "This is your main screen".
- [ ] **One at a time.** While the dialog is open, `display.set` with a new resolution answers "Keep or undo the last change first".
- [ ] **Pointer and windows.** After each change the pointer still crosses between screens where they meet, and the borders and zones follow the new size.

## Brightness and Monitor controls

Needs an external screen that answers over DDC/CI, and ideally a laptop and a screen with DDC/CI turned off in its menu. Seam never changes a screen's settings on its own: these checks move them, so note the values first.

- [ ] **DDC/CI slider.** On **Screens**, pick an external screen. A **Brightness** card says "Over DDC/CI". Drag the slider: the screen follows while you drag, the pointer never stutters, and what you let go at is what the screen's own menu shows.
- [ ] **Built-in screen.** On a laptop, pick its screen. The card says "Built-in screen" and the slider changes its brightness.
- [ ] **Software dimming.** Turn DDC/CI off in a screen's menu and press **Read controls again** on **Monitor controls**, then open **Screens**. The card says "Software dimming, this screen doesn't answer over DDC/CI", and the slider darkens the screen with a veil. Clicks go through it, it is never fully black at 0%, and it is gone when you quit Seam. Turn DDC/CI back on, restart Seam: the veil is gone and the slider drives the screen.
- [ ] **A screen that's off.** A screen turned off in Windows has no **Brightness** card.
- [ ] **Monitor controls.** Open **Monitor controls**. The same chips as Screens pick the screen, and "Reading the screen's controls" shows while it reads, without freezing the window. **Picture**, **Sound**, **Input** and **Other controls** list only what the screen lists: contrast, color preset, sharpness and the gains as sliders and a Select, volume, **Mute** as a switch, **Input** as a Select of names such as "DisplayPort 1". Each change shows on the screen. Close and open the page: the list comes back at once, because Seam kept it.
- [ ] **Read controls again.** Press it: the list is read off the screen again and the page follows. Turn DDC/CI off in the menu and press it: the Note reads "This screen doesn't answer over DDC/CI. Turn on DDC/CI in its on-screen menu, then read controls again".
- [ ] **Block DDC/CI.** On a screen, switch on **Block DDC/CI on this screen**. Only **Advanced** stays on the page, the **Brightness** card on Screens turns to software dimming, and Seam sends the screen nothing: check with a screen that hangs when asked. Switch it off and the controls are back.
- [ ] **Brightness code.** In **Advanced**, pick another **Brightness code** among those listed. The slider on Screens now sets that code. Pick 0x10 again.
- [ ] **Brightness range.** Move **Lowest** and **Highest**: they stay apart, and the slider on Screens then runs from the lowest to the highest the screen takes. The values are in `config.json` under `screens`.
- [ ] **Add a control.** Press **Add code**, type `0x87` and press **Add control**: a **Sharpness** row shows, whether or not the screen lists it. Type `zz` or `0x02` instead: a notice says why and the dialog stays. **Don't add** closes it.
- [ ] **Turn displays off.** Set a key for **Turn displays off** on Shortcuts. Press it with the keys still held: every screen goes to sleep a moment after you let go, and a key or the mouse wakes them. `displays.off` from the API does the same.
- [ ] **Brightness shortcuts.** Set keys for **Raise brightness** and **Lower brightness**. Each press moves every screen that takes it by 10% (`brightness_step` in `config.json`), stops at 0 and 100, and the slider on Screens shows it when you open the page.
- [ ] **The API.** `brightness.get` lists each screen with its level and `ddc`, `builtin`, `software` or `none`. `brightness.set` with and without an `id`, and `brightness.step`, work from another app while "Let other apps control Seam" is on, and answer "Assistants can't do that" for an assistant. `ddc.set` with a value a setting doesn't list answers "The screen doesn't list that value for this setting".
- [ ] **Brightness step.** On Shortcuts, **Brightness step** sits under **Lower brightness** with 5%, 10% and 20%. Pick 20%: the keys move the screens by 20%.
- [ ] **Controls without a name.** On **Other controls**, only controls with a name show. A screen that lists others has a last row **Show controls without a name**, off by default: switch it on and "Code 0x.." rows show, switch it off and they go. A code added with **Add code** shows either way. A setting with a list of values shows "Setting 1", "Setting 2" for values with no name, never hex.
- [ ] **Old settings.** A `config.json` with no `screens` and no `brightness_step` loads as it was, and the step is 10.

## Input switching

Needs an external screen that lists two inputs over DDC/CI (for example DisplayPort and HDMI) with a source on each, ideally a second PC or a console on the other input. The switch moves the screen's input, so you can lose the picture: know how to switch back from the screen's own menu.

- [ ] **Set a pair.** On **Monitor controls**, pick the screen. Under **Input** a row **Switch input with a shortcut** reads "Go between two inputs with one key". Switch it on: **First input** is the input shown now, **Second input** is the next one listed, and the row reads "DisplayPort 1 and HDMI 2, no shortcut yet". **Second input** doesn't list the first. Pick the first input again as the second's value: it moves on to another. A screen that lists one input has no such row.
- [ ] **Set a shortcut.** Press **Record** on the **Shortcut** row ("Switch screen 1's input from anywhere in Windows") and press keys: the row reads "..., Ctrl + Alt + I". **Use suggested keys** on Shortcuts never fills it.
- [ ] **Switch both ways.** Press the shortcut: the screen goes to the second input. Press it again (from the other PC, or on the screen's own menu go back): it goes to the first. From the first it goes to the second, and from any other input to the first. The log says `input: screen ... showed ... going to ...`.
- [ ] **A failed read goes to the first.** With the screen on a third input, or when it doesn't answer a read, the switch goes to the first input of the pair.
- [ ] **A failed write.** Switch off DDC/CI in the screen's menu (or **Block DDC/CI on this screen**) and press the shortcut: nothing changes and the log says why. `input.switch` answers the reason.
- [ ] **Shortcuts page.** In the Displays group a row **Switch screen 1's input** has the same keys. Change them there: Monitor controls shows the new keys. Clear them there: Monitor controls reads "Not set". A screen without a pair has no row. Searching "input" finds the row.
- [ ] **A clash.** Give the row keys another Seam shortcut already uses: the row says "Also used by ..." as any other. Give a second screen's pair the same keys: Windows keeps only the first, and the other row says another app already uses them.
- [ ] **Only while connected.** Unplug or turn off the screen: its shortcut does nothing and registers again when it is back. Workspace shortcuts and the input shortcut both still work after a desk change.
- [ ] **Turn it off.** Switch the row off: the pair and the shortcut are gone, in the panel, the Shortcuts page and `config.json`.
- [ ] **Tray menu.** With a pair on a connected screen the tray menu has a submenu **Switch input** with "Screen 1, PG32UCDM". Clicking it switches as the shortcut does. With no pair on any connected screen there is no submenu.
- [ ] **The API.** From another app (with "Let other apps control Seam" on) `input.switch` with `{"screen":1}` and with the screen's id answers `{ok, input, name}`. An unknown screen answers "That screen isn't connected", a screen with no pair "That screen has no pair of inputs". With "Let assistants use Seam (MCP)" on, `input.switch` is refused for an assistant.
- [ ] **Stream Deck.** Add **Switch input** to a key, pick a screen in the inspector and press it: the screen switches. A key with no screen chosen shows an alert. Plugin 0.8.6.
- [ ] **Syncing.** The pair and the shortcut are in `config.screens`, which syncs with a settings folder: on a second PC with the same screen the pair and shortcut are there too. An older `config.json` with no pair loads as it was.
- [ ] **Note what Windows does.** When the screen shows the other input (its other PC), write down: does the screen drop out of Windows, does Seam see a new desk (workspaces for it go, `desk.changed`), does the log show the screen's identity with the switch, and does the shortcut bring the screen back (it is then in the list and the desk is the old one again). Seam doesn't hold or fake the desk.

## Night and timing

Needs a PC with Night light set up in Windows (open **Settings > System > Display > Night light** once), and at least one screen with brightness (DDC/CI, built-in or software). A laptop or a battery for the on battery rows. Note Night light and the screen timeout first and put them back after: these checks change Windows' own settings. Open **Night and timing** under Displays: it has no screen chips and three cards.

### Light and dark mode

- [ ] **Off by default.** The **Light and dark mode** card reads "Switch Windows between light and dark by itself" with **Off**, and no other rows. `config.json` has no `theme_schedule`.
- [ ] **At set times.** Choose **At set times**: **Light from** (07:00), **Dark from** (19:00), **What to change** (Apps and system) and the hint "A change you make by hand stays until the next time" show, and the row reads "Next: ..." with the next time. The look for now is set at once. Set **Dark from** two minutes ahead: at that minute Windows' apps and taskbar go dark with the page open and with it closed, and the log has "light and dark mode: Dark".
- [ ] **A hand change stays.** Change Windows' **Choose your mode** by hand: Seam leaves it until the next time, and the page and `state.get` show the new look.
- [ ] **Apps only and system only.** With **Apps only**, only apps change and the taskbar stays; with **System only**, the reverse.
- [ ] **Sleep through a time.** Sleep the PC across a time and wake it: 8 seconds after waking the look is the one for now if the schedule's switch was missed. A look you picked by hand since the last switch stays. Quit Seam, change **Dark from**, start it: the look for now is set.
- [ ] **Follow Night light.** Choose **Follow Night light**: dark while Night light is on, light when it is off, and the look follows **Night light** on the same page within a minute. With Night light not set up, the hint says to open it in Windows Settings and nothing changes.
- [ ] **Pause, a game and safe mode.** While Seam is paused, stepped aside for a full-screen app or in safe mode, no switch happens; it catches up at the next minute after.
- [ ] **A contrast theme.** With a contrast theme on, the hint reads "A contrast theme is on, so Seam leaves light and dark mode alone" and nothing changes.
- [ ] **Off.** Choosing **Off** stops it and leaves Windows' look as it is.

### Brightness by time of day

- [ ] **Switch it on.** **Brightness by time of day** reads "Change brightness on every screen through the day". Switch it on with no steps: two steps appear, 70% at 07:30 and 25% at 22:30, **Smooth transition** (off) and the hint "A change you make by hand stays until the next step" show, and the row reads "70% at 07:30, 25% at 22:30". Every screen with brightness goes to the level now due at once. A screen with no brightness isn't touched. The log has a line for the write.
- [ ] **The Step list.** Each row has a time, a level slider with its % and a remove button. The time menu lists every 15 minutes, opens scrolled to the row's time, and greys out the times other steps use. Move a slider, with the mouse or the arrow keys: the row's second line follows as it moves, and `config.json` has the level without letting go. Change a time: the row stays where it is (it doesn't jump), and after you leave the page and come back the rows are sorted. **Remove** is disabled with one step left.
- [ ] **Add a step.** **Add a step** adds a row one hour after the last row at the same level; with that time taken, the next free 15 minutes. At 12 steps the button is disabled and "Up to 12 steps" shows. With more than three steps the row reads the first three and "and 2 more".
- [ ] **A step on the minute.** Set a step two minutes ahead of the clock at a level far from the screens' now. At that minute (give it up to 15 s) every screen goes to the step's level, and the log has the write with the time, the target and the screens. With **Smooth transition** off, a step set while the schedule is on isn't applied until its minute. With it on, the glide picks up the change at the next minute.
- [ ] **Steps: a hand change stays.** With **Smooth transition** off, change a screen's brightness (the slider on Screens, a brightness shortcut, the screen's own buttons). Nothing moves it until the next step's minute, when every screen follows.
- [ ] **Smooth: a hand change is held.** Switch **Smooth transition** on with steps some hours apart. Screens move a little each minute toward the glide. Change one screen by hand (Seam's slider, a shortcut, or the screen's own buttons, more than 2 away): it stays where you put it while the others keep gliding, until the next step's minute, when it follows again. A workspace's display settings and `brightness.set` also hold a screen.
- [ ] **Resume after sleep.** Put the PC to sleep across a step and wake it: 8 seconds after waking the screens go to the level now due. Steps missed while asleep aren't replayed one by one.
- [ ] **At start.** Quit and start Seam with the schedule on: the schedule applies 8 seconds after Seam starts, not at once.
- [ ] **Switch it off.** The steps stay on the page when it is switched on again, and screens aren't moved when it goes off. With it off, no step does anything.
- [ ] **Config.** `brightness_schedule` is in `config.json` only while it isn't the default, and an older file without it loads as before. It stays on this PC: a settings folder's synced config doesn't carry it.

### Night light

- [ ] **On and off.** Switch **Night light** on: the screens warm at once and Windows Settings shows it on. Switch it off. The row reads "Warmer colors to help you sleep".
- [ ] **Strength.** Move **Strength**, with the mouse or the arrow keys: the value saved is what Windows Settings shows, and the warmth follows. At 0% the colors are neutral.
- [ ] **Each schedule mode.** **Schedule** has Off, Sunset to sunrise and Set hours. Pick each and compare with Windows Settings. With Set hours, **Turn on at** and **Turn off at** show, 15 minutes apart in their menus; changing one shows in Windows Settings. With Off or Sunset to sunrise they aren't shown, and the hours come back as they were when Set hours is picked again.
- [ ] **Not set up.** On a test account that never opened Night light, or with the two `bluelightreduction` keys under `HKCU\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current` deleted. Before deleting them, export both with `reg export` and put them back afterwards with `reg import`, or Night light stays unset in Windows: the card shows only the Note "Night light isn't set up yet. Open it once in Windows Settings, then try again" and **Open Night light settings**, which opens Windows Settings at Night light. Seam creates no keys.
- [ ] **A read-back failure.** It can't be provoked by hand from Seam alone. To provoke it on a test PC, in `regedit` deny your account **Set Value** on the `Data` value's key (`...\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate`), then switch Night light on: a notice "Night light not changed" says "Windows didn't take the Night light change. Set it in Windows Settings", and the switch goes back to what Windows reports. Restore the permission afterwards.
- [ ] **The shortcut.** On Shortcuts, **Turn Night light on or off** has no key by default and **Use suggested keys** doesn't fill it. Record a key: it toggles Night light from anywhere. A clash shows "Also used by ..." as any other. When Night light isn't set up, the key shows a balloon "Night light not changed" with the reason. Searching "night light" finds the row.
- [ ] **The tray item.** The tray menu has **Night light**, checked while it is on, beside the other display actions. Clicking it toggles. It isn't there when Night light isn't set up. A change made in Windows Settings shows in the check mark one menu open later, not at once (the menu reads what Seam last saw).
- [ ] **The API.** From another app (with "Let other apps control Seam" on) `night.state` answers `{set_up, on, strength, schedule}`, `night.set` with `{"on":true,"strength":60}` and `night.toggle` answer the new state. With "Let assistants use Seam (MCP)" on, all three are refused for an assistant. `night.schedule`, `power.screen_off` and `power.set_screen_off` are refused for other apps.
- [ ] **Stream Deck.** Add **Night light** to a key and press it: Night light toggles. Plugin 0.8.7.

### Screen timeout

- [ ] **The list.** **Turn off the screen after, plugged in** has 1, 2, 3, 5, 10, 15, 20, 25, 30, 45 min, 1, 2, 3, 4, 5 h and Never, with Never last. On a PC with a battery **Turn off the screen after, on battery** has the same list; on a desktop the row isn't there.
- [ ] **Matches Windows.** Pick 10 min plugged in: **Settings > System > Power & battery > Screen, sleep, & hibernate timeouts** shows "Turn off my screen after: 10 minutes" for plugged in. Change it in Windows Settings, then leave Night and timing and come back: Seam shows the new value. Do the same on battery. Never in Seam is Never in Windows.
- [ ] **A value off the list.** Set 7 minutes in Windows Settings (or with `powercfg`) and open the page: the Select shows "7 min", and the menu lists it as its own option, in order, and picking it again writes nothing.
- [ ] **It takes.** Pick 1 min and leave the PC alone: the screens turn off after a minute. Put the value back.

## Quick panel

Needs two or more screens that have brightness, at least one of them with DDC/CI and an input pair (set on Monitor controls), Night light set up in Windows, and a desk with workspaces. A second workspace that sets the screens (**Set screens when switching**) covers the Keep dialog. Set **Clicking the tray icon** on General to **Opens the quick panel** first, and put it back after.

- [ ] **Opens from a left click.** Left-click the tray icon: a 360 px panel opens, no taskbar button, no title bar, with the Brightness group first. Right-click still shows the native menu, which has no item for the panel. With **Opens Seam** or **Starts Line Up** chosen the left click does that, as before. Search finds "Clicking the tray icon" from "quick panel".
- [ ] **Open time.** With a stopwatch or a video, note how long the panel takes from the click to its rows: the panel is a new process on each click, measured at about 450 ms. Write the figure down, on a warm start and after a restart of the PC. `seam-settings.exe --log` also writes when it starts and when it is done.
- [ ] **Menus.** Open the Workspace Select and a Select of a chosen control with a long list (Color preset, Input) in a panel with little else in it: the window fits its content and doesn't grow for the menu. The menu is at most half the window's height and scrolls past that, and every entry can be reached by scrolling it.
- [ ] **Hidden taskbar.** With the taskbar set to hide on each edge in turn, left-click its icon while it shows: the panel opens at the corner nearest the icon, not at the bottom. With a toolbar docked on another edge the panel still goes by the taskbar's side.
- [ ] **Refused All screens.** With the screens refusing a write (one asleep), move **All screens**: the reason shows under its row and the slider goes back to the screens' average.
- [ ] **No clear border.** Click right beside the card, in the work area: the click goes to the window under it, or counts as a click away and closes the panel. The window has no clear ring round the card.
- [ ] **Placement.** On each taskbar edge you can test (bottom, top, left, right) the panel sits in the corner of the work area nearest the taskbar, with its card 12 px in from both edges: bottom right for a bottom or right taskbar, bottom left for a left one, top right for one on top. On a second screen with the tray icon (taskbar on all screens), it opens on that screen. At 100% and 150% scale, and across two screens with different scales, the card is 360 px at its screen's scale, not cut off and not on the wrong screen. With a work area shorter than the content, the panel is as tall as the work area and scrolls.
- [ ] **Closes.** Click outside it: it closes. Press Esc: it closes. Click on the tray icon while it shows: it closes and doesn't open again. Holding the button down on the icon for longer than half a second closes it on the press and opens it again on the release (the guard is 400 ms from the close). Click the icon again after a second: it opens.
- [ ] **A quick re-click.** Open it, then click on its tray icon and release at once: it closes and stays closed (a click within 400 ms of it closing on focus loss doesn't reopen it). Wait half a second and click again: it opens.
- [ ] **Both windows.** Open the Seam window, then the quick panel, with the Seam window in front or behind: both stay open, the panel closing on focus loss doesn't touch the Seam window, and the Seam window keeps its place. Open the panel with the Seam window minimized: the panel opens and the Seam window stays minimized.
- [ ] **All screens.** With two or more screens that have brightness, the row **All screens** shows, at their average (check with the screens at 20% and 61%: 41%). Move it: every screen follows and the per-screen sliders move with it. With one screen that has brightness there is no All screens row.
- [ ] **Each screen.** One row for each screen with brightness, named "Screen 1, PG32UCDM" as the chips write it, in screen-number order, with its %. Move one: only that screen changes (compare with Screens). Move it quickly: the screen follows while moving, with no flood of writes in the log. A screen that is off, or that has no brightness, has no row.
- [ ] **The wheel.** Hold the pointer over a slider and turn the wheel: it moves 2 for each notch at the default of 3 lines per notch (at another setting it moves in proportion; a high-resolution wheel moves in proportion to how far it turns), up raises it, and it stops at 0 and 100. The wheel over a slider doesn't scroll the panel.
- [ ] **A chosen control.** On Monitor controls tick **Contrast** (a continuous one), a control with a list (**Color preset** or **Input**) and **Mute** under **Quick panel**, which says "Show in the quick panel" and "Brightness is always there". Open the panel: under that screen's brightness, a slider, a Select and a Switch with the same names, each with its screen's value ("Reading…" for a moment first). Change each: the screen follows and Monitor controls shows the same value. Untick them: they are gone the next time it opens. A screen that doesn't list a control any more doesn't show it. The **Quick panel** card isn't there on a screen with no named controls.
- [ ] **Unreadable control.** Block DDC/CI for a screen (**Advanced**): its chosen controls and Switch input are gone from the panel. A screen that doesn't answer shows "No answer" for its controls.
- [ ] **Switch input.** A screen with a pair has **Switch input** under its rows: pressing it sends the screen to the other input, as the shortcut does. With the screen refusing the write, the reason shows under the button in small text, and goes at the next success. A screen without a pair has no button.
- [ ] **A screen with no brightness.** A screen that has chosen controls or a pair but no brightness is under a plain label "Screen 3, HDMI", with no slider of its own.
- [ ] **Night light.** The group **Night light** shows when Night light is set up, with a **Night light** switch and a **Strength** slider and its %. Both match Windows Settings, and moving them changes Windows. Not set up: no group. A refused write (deny the registry value as in Night and timing) shows the reason in small text under the rows and the controls go back to what Windows reports.
- [ ] **Workspace.** The group **Workspace** shows on a desk with workspaces, with a Select of them by name and the one in use chosen ("None" when none is). Picking one switches and closes the panel, and the windows move as a shortcut switch moves them. A refused switch (a one-screen workspace whose screen is off) keeps the panel open and shows the reason under the row. A desk with no workspaces has no group.
- [ ] **Workspace with display settings.** Pick a workspace that sets the screens and changes something risky (resolution): with the Seam window closed it opens on Screens with **Keep these display settings?**, as a shortcut switch does, and the screens go back after 15 s if it isn't kept. With the Seam window open and on screen, the dialog shows in it.
- [ ] **Turn displays off.** **Turn displays off** closes the panel and turns the displays off. Moving the mouse brings them back, and the panel isn't on screen.
- [ ] **Open settings.** **Open settings** opens the Seam window in front and closes the panel. With the Seam window already open it comes to the front.
- [ ] **Tray gone.** Quit Seam from another way while the panel is open and move a slider: nothing crashes, and the row says why under it ("Seam stopped answering").
- [ ] **Old config.** An older `config.json` with no `tray_click` quick panel value and no `quick_codes` loads as it was and the left click still opens Seam. `quick_codes` appears in `config.json` under a screen only while some control is ticked, and syncs with a settings folder.

## Color profiles

Needs a calibrated `.icc` or `.icm` profile (DisplayCAL, a colorimeter's software or the screen maker's driver), and for the HDR check a screen with HDR. These checks change what Windows uses to show color, so note each screen's default first and put it back after.

- [ ] **The list.** Open **Color profiles** and pick a screen. Its profiles are listed by file name, the default with "Default" at its right and the rest with **Make default**. Making one the default leaves every row where it was. Under each name: the file name and "for you" or "for everyone". Compare with Windows' Color Management (`colorcpl`) for the same screen.
- [ ] **Add a calibrated profile.** Press **Add profile** and pick the file. It shows in the list and becomes the default when the screen had none. A profile that is in the folder already is added without a second copy. If Windows says it needs administrator rights, write down which account and the exact words.
- [ ] **Make default.** On another profile press **Make default**: the colors on that screen change at once, without signing out, and a notice says "Made «name» the default for screen 1" with **Undo**. Press **Undo**: the old default and its colors are back.
- [ ] **On Screens.** The **Color** card has a **Color profile** row: a Select of the same profiles, the default picked. Pick another and see the same notice. A screen with no profile shows "Windows default" instead of the Select.
- [ ] **Remove from this screen.** In a profile's **…** menu press **Remove from this screen**: it leaves the list and the file stays in Windows. The item isn't there for a profile "for everyone".
- [ ] **Remove from Windows.** In **…** press **Remove from Windows**. The dialog asks "Remove «name» from Windows?"; **Keep profile** closes it and changes nothing. **Remove profile** deletes the file. With the same profile on two screens it says "Another screen uses this profile". Removing one Windows ships (sRGB) is refused.
- [ ] **Show in folder.** **Show in folder** opens the color folder with the file selected.
- [ ] **Use my settings.** Switch **Use my settings for this screen** off: the profiles Windows picks for every account are the ones in use, and the default marked is the system one. Switch it on again. Making a profile the default turns it on.
- [ ] **HDR profile.** On an HDR screen **HDR color profile** shows, with "Used while HDR is on". Pick a profile and switch HDR on: the colors follow it. On a screen without HDR the row isn't there.
- [ ] **A bad file.** **Add profile** with a picture, a text file and a printer profile: each is refused with a notice that says why, and nothing is installed.
- [ ] **No profile.** A screen with none shows the Note "Windows uses its own profile for this screen. Add one to change how colors look". A screen that's off shows "Turn it on to change its settings".
- [ ] **The API.** `color.list` with a screen's `id` answers `{per_user, profiles, hdr_capable}`. `color.default`, `color.remove`, `color.add`, `color.uninstall` and `color.per_user` work from Seam's window and are refused to other apps. A `file` with a folder in it, or a `path` that isn't absolute, answers `-32602`.

## Inactive screens

Use the 4-screen desk.

- [ ] **Shown as Inactive.** In Windows' Display settings, pick a screen and choose **Disconnect this display**. Displays shows a row under the map with a grey dot and "Inactive", the screen's model name and "Connected but turned off in Windows, so Seam can't use it. Turn it on in Display settings". `state.get` has it in `screens_inactive`, and not in `screens`.
- [ ] **Row layout.** The row reads a grey dot and "Inactive", the model name with its second line, and the button, on one line inside the Physical layout card.
- [ ] **Open Display settings.** The row's button opens Windows' Display settings.
- [ ] **Nothing else changes.** The desk, its name, its borders, zones and workspaces are the ones for the screens still on. Turn the screen back on in Windows: the row goes, and the 4-screen desk is back.

## Edge resistance

Both rows are in the Pointer card on Displays.

- [ ] **Off is as before.** With **Edge resistance** at 0 (Off), cross every border slowly and quickly. Lined-up borders remap as before, borders that aren't lined up cross where Windows puts the pointer, and the log shows no `hold` lines except at glued edges and borders not on your desk.
- [ ] **Grab an edge at a border.** Set **Edge resistance** to 10. Put a window's right edge on the right edge of screen 1, next to screen 4. Move slowly onto that edge: the pointer stops on the last pixel of screen 1, the resize arrow shows, and dragging resizes the window. The log shows `hold` lines while it waits.
- [ ] **Then it crosses.** Keep pushing: after about 10 px the pointer crosses, where the lines meet on a lined-up border and where Windows puts it on one that isn't. Pushing, moving back and pushing again takes the full 10 px again. A quick flick crosses at once.
- [ ] **Corners.** Do the same at a window's corner on a border with a screen above or below.
- [ ] **Drags aren't slowed.** With **Edge resistance** at 100, drag a window by its title bar from screen 1 to screen 4, and drag a file between Explorer windows on two screens. Neither stops at the border. Right-, middle- and side-button drags cross at once too.
- [ ] **Glued edge push.** On my desk, with the 4K's taskbar set to hide on its bottom edge and the 4K to panel glue saved, set **Glued edge push** to 0, 60 and 150 in turn and push slowly down off the 4K. At 0 the pointer crosses at once and the taskbar may not show. At 60 and 150 the taskbar slides up while you push and the pointer crosses after about that many pixels. With **Edge resistance** at 100 and the push at 60, it takes about 100.
- [ ] **Saving.** The sliders send their value when you let go. `config.json` shows `"pointer": { "edge_resistance_px": 10, "glue_push_px": 60 }`, and both rows show their value under the title.
- [ ] **Dead edge.** Where a shorter screen sits beside a taller one, push slowly down off the shorter one's bottom near the taller one. With Ease cursor movement on, the pointer waits at the edge, then jumps to the taller screen after the push.
- [ ] **Line Up.** With **Edge resistance** at 100, open Line Up and cross the borders while you line them up: nothing holds the pointer except glued edges. After Line Up the resistance is back.
- [ ] **Paused.** With **Remap pointer at borders** paused and **Edge resistance** above 0, the pointer crosses every border at once, as in Windows.
- [ ] **Search.** Search for "grab", "corner" and "taskbar" in the Seam window: they find these two rows.

## Zones

Set up first: on Zones, pick **Priority** for screen 1 and **Grid** for screen 2, with **Shift** to show and **Ctrl** to span.

- [ ] **Page.** Zones is in the sidebar with no preview note. The header says "Hold Shift while you drag a window to drop it into a zone", the tabs list the 4 screens, and the preview shows each zone's number and width in px. The chosen tile has an amber ring.
- [ ] **Layouts.** Pick each of None, Columns, Rows, Grid, Priority, Main + stack and Stack + main. The tiles sit in two columns, and Main + stack has one zone on the left taking two thirds with two stacked zones beside it, Stack + main the other way round. The preview changes, and `config.json` holds the layout under `desks[...].zones` for that screen's device path. **None** removes the entry. **Custom** opens the editor.
- [ ] **Shift-drag, each screen.** Drag a window with Shift held on every screen of the test desk, including the portrait U3477. The zones show with their numbers, the zone under the pointer turns amber, and letting go snaps the window with its visible edges on the zone.
- [ ] **Release Shift.** Hold Shift, move over a zone, release Shift, then let go of the window. The overlay goes away and the window stays where you dropped it.
- [ ] **Span.** Hold Shift and Ctrl together and drag across two zones. The amber box covers both, and the window fills it.
- [ ] **Across the 125% and 100% border.** Drag a window from the 125% screen to the 100% one with Shift held, and back. It lands on the zone at the right size both ways, with no jump afterwards.
- [ ] **Maximized.** Snap a maximized window. It restores, then fills the zone.
- [ ] **Gap 0 and 16.** Move the Gap slider to 0, then 16. The value under the title follows it, and the windows already in zones move to that gap when you let go of the slider (the log says `zones gap: moved N of M windows to the new gap`), whether or not **Keep windows in their zones** is on. A window you moved away from its zone first stays where it is. The next snap leaves that much space between zones and at the screen edge, scaled on a screen with 125% scaling. A screen with smart tiling keeps its tree and its windows take the new gap. Change the gap while Seam steps aside (another window manager, or zones off): nothing moves until the next change.
- [ ] **Handles need a gap.** Open **More snapping options** and move the Gap slider to 3: the **Handles between snapped windows** row is dimmed, with the tooltip "Needs a gap of 4 px or more", and its switch keeps its value. At 4 the row is back to normal and the handles show between snapped windows.
- [ ] **Screen margins.** On Zones, pick a screen with a layout and move Screen margins' Left to 200 and Top to 40. The value under the title follows it, and the next snap, **Tile windows** and **Fit group to screen** leave 200 px (scaled on a 125% screen) free at the left and 40 px at the top, the drag overlay's zones start there too, and the sliders are back at 0 on another screen's tab. With smart tiling on, its windows move as the slider is let go. **Quick layout** previews, **Rotate windows**, **Reset sizes**, snap beside on a screen with no zones and the overview's drop targets keep to the same area. A maximized window still fills the screen, and a workspace saved with margins 0 places its windows where it did before. Set all four to 5000: each side stops at a quarter of the screen. Back to 0 restores everything.
- [ ] **Restore size.** Snap a window, then drag it out by its title bar and drop it outside every zone. It gets its old size back when you let go, with the pointer at the same place along its width. Drop it on another zone and it snaps there, and dragging it out of that one later still restores the size from before the first snap. Turn **Restore size when dragged out** off and it keeps the zone's size. A window with no sizing border never changes size.
- [ ] **Chrome tab tear-off.** With zones on, drag a tab out of a Chrome window and drop it. The new window isn't snapped by accident. Drag it back onto the first window's tab strip: the tabs merge, and neither window is snapped or resized.
- [ ] **Top edge.** Drag a window to the top edge of a screen with zones on. Windows maximizes it, and Seam doesn't move it afterwards. Hold Shift over a zone and drop a window there: it snaps to the zone as normal.
- [ ] **Hidden owner.** Use an app whose main window has a hidden or zero-size owner window (many browsers and some Electron apps). Shift-drag it onto a zone. It snaps. A dialog that is open over its parent window still doesn't snap.
- [ ] **Elevated window, no overlay.** Run Task Manager as administrator and start dragging it with Shift held. No overlay appears at all, and you get the one balloon for the session. A normal window still shows zones straight afterwards.
- [ ] **Button released early.** Start a window move with Alt+Space then M and the arrow keys (no mouse button), with zones on. Nothing snaps and nothing is left on screen when you press Enter.
- [ ] **Swapped buttons.** Swap the primary mouse button in Windows settings and repeat a Shift-drag. It still snaps, and releasing the button ends the drag.
- [ ] **Fixed-size window.** Shift-drag Calculator or a similar fixed-size window onto a zone. It keeps its size and sits at the zone's top-left corner.
- [ ] **Window ignoring DPI.** Snap an old app that ignores DPI scaling between the 125% and 100% screens. It lands on the zone in one move with no extra jump.
- [ ] **Keys.** Choose Alt to show zones. The span choice that matches is greyed out with a tooltip. Choose the key span uses to show zones: span moves to another key.
- [ ] **Zones off.** Turn **Zones on** off, or run `zones.set` with `{"on":false}`. Shift-drag shows nothing.
- [ ] **Next and previous zone.** On Shortcuts, record a key for next zone and one for previous zone (they're not set by default). Press next with a window focused. An unsnapped window snaps to the zone holding its centre. Press again to step through the zones, and past the last one it lands in the first zone of the next screen. Previous goes back, wrapping the other way.
- [ ] **Zone hotkeys in the panel.** On Shortcuts, Zones shows both shortcuts. Record new keys and they work from another app. Record one another app holds and the row says so in red.
- [ ] **Zone key on a move key.** On Shortcuts, set next zone to the same combo as move right, then restart Seam. The log says `hotkey next_zone cleared: a directional key holds it now`, `config.json` has `next_zone` as `null`, and the move key works. Restart again: no such line.
- [ ] **API.** `zone.move` with `{"dir":"next"}` moves the focused window as the hotkey does. With zones off or no layout set it answers error 3 with the reason.
- [ ] **Excluded app.** Add an exe name such as `notepad.exe` to `zones.exclude` in `config.json` and reload. Dragging it with Shift held shows no overlay.
- [ ] **Elevated window.** Run Task Manager as administrator and Shift-drag it onto a zone. It doesn't move, and you get one balloon that names Task Manager. A second try in the same session shows no second balloon.
- [ ] **Elevated Notepad names itself.** Run Notepad as administrator and Shift-drag it onto a zone. The balloon says "Notepad runs as administrator, so Windows won't let Seam move it. Click for how to manage it". Try again: no second balloon for Notepad. Run Task Manager as administrator and do the same: it gets its own balloon. Click a balloon: the Seam window opens on Help. `window.move` on the elevated Notepad answers error 3 with "Notepad runs as administrator".
- [ ] **Game with ClipCursor.** With zones on, run a game that confines the pointer. No overlay appears and the game isn't disturbed.
- [ ] **Windows snap flyout.** Dragging a window to the top edge still shows Windows' own layouts. Seam leaves that setting alone.
- [ ] **Hook timing.** Note `hook stats`, then drag windows with Shift held for 10 s. `own max` and `avg` match a run with nothing dragged, and the pointer stays smooth.
- [ ] **Overlay timing.** With `--log`, drag windows with Shift held across every screen of the test desk. `zone overlay: main` lines are the tray's time per change (expected well under 2000 us). `zone overlay: worker` lines give the overlay thread's own time: drawing a base once per screen after start-up or a screen change, `worker show` per change. The first drag after start-up shows zones on a screen only once its base is drawn, and later drags find them ready. Compare `hook stats` `own max` in the same minute with and without drags.
- [ ] **Changing screens.** Change a screen's resolution, then drag with Shift held. The zones match the new size, with no leftover overlay at the old one. Turn Zones off, and Task Manager's memory for `seam.exe` drops back.
- [ ] **Overlay clean-up.** After every drag no overlay stays on any screen, including when you press Esc mid-drag or close the dragged window.

### Where apps open

Turn the debug log on. **Where apps open** is on the Windows page, with the caption "Seam puts these apps in place, or keeps them on top, whenever they open, outside workspaces too".

- [ ] **Add a rule.** **Add an app**, pick Notepad from **Open now**, and it gets a row with its icon and a **Goes to** choice. Set it to screen 1, zone 2. `app_rules` in `config.json` holds one entry, and Undo takes the change back. Picking Notepad again says "Already has a place" and adds nothing.
- [ ] **Opens in place.** With **Put apps in place when they open** off and no workspace in use, close Notepad and open it: it goes to zone 2 of screen 1 once, and the log has `app rule notepad: placed`. Drag it elsewhere: it stays there.
- [ ] **The workspace owns the app.** Switch to a workspace that has a row for Notepad (placed on another screen), close Notepad and open it, with **Put apps in place when they open** on and then off: the rule never moves it. Open a second Notepad window after the row is taken: the rule still doesn't move it.
- [ ] **Left alone.** Add Notepad to **Left alone** (**Never include this app** on a workspace row) and open it: it opens where Windows puts it, though the rule is still listed. **Remove** under **Left alone** brings the rule back into effect.
- [ ] **Screen unplugged.** Make the rule's screen go away (unplug it or turn it off) and open Notepad: nothing moves, and there's no `app rule` line.
- [ ] **A dialog isn't moved.** Press Ctrl+O in Notepad: the Open dialog stays where Windows puts it, while a new Notepad window still goes to the rule's zone.
- [ ] **During a switch.** Start a workspace switch and open Notepad by hand while it runs: the switch owns it, and the rule doesn't move it afterwards.
- [ ] **Full screen and Remove.** Change **Goes to** to "Screen 1, full": the next Notepad opens maximized on it. **...**, **Remove** deletes the rule with Undo, and the next Notepad opens untouched.
- [ ] **Send new windows to.** Open the rule's **...**, **Edit**: **Send new windows to** lists **None** and the desk's workspaces. Choose Work: **Opens on** is dimmed with the tooltip "The workspace decides where it goes" and keeps its value, the row's line says "Sent to Work" (with "kept on top" after it when pinned), and a notification says "Notepad goes to Work" with Undo. Choose **None**: the line goes back to the place, and the notification says "Notepad no longer goes to a workspace".
- [ ] **A workspace not in use.** Use another workspace, close Notepad and open it: it stays where it opened, Work gains a Notepad row with **Launch** off, there is no balloon, and the log has `app rule: notepad joined Work`. Switch to Work: the window goes to its row's place.
- [ ] **The workspace in use.** With Work in use and **Put apps in place when they open** off, close Notepad and open it: it goes to its row's place at once. Open a second Notepad window: no row is added. An app that already has a row in Work (change its place first): the row doesn't change.
- [ ] **Three at once.** Open three windows of an app with no row in Work together: Work gains one row.
- [ ] **Another desk.** Edit `config.json` so the rule's `send_to` is an id this desk doesn't have: the Select shows **Not on this desk** in muted text, the row's line says "Workspace on another desk", and opening the app adds nothing and moves nothing (a pin still applies).
- [ ] **Export and the file.** Export Work: the file has no `send_to`. A rule saved without a workspace has no `send_to` in `config.json`.
- [ ] **Search and Help.** Searching "where apps open", "app rules" or "always open" finds the card, and "keep an app on top" finds its entry. Help has a **Where apps open** topic.

#### Keep on top

Turn the debug log on. Use Notepad, with the pin colour on anything but None.

- [ ] **Keep on top.** Open **...** on Notepad's row and tick **Keep on top**: it gets a check, and the row's second line reads "notepad.exe, on top" in muted text, without a pill. `app_rules` in `config.json` has `"pin": "top"`. Close Notepad and open it: it's on top with the pin border, the log has `app rule notepad: placed, pinned`,.
- [ ] **Release stays released.** Pick **Release pinned windows** in the tray menu: Notepad is no longer on top, and the log says `released 1 pinned windows, 1 of them pinned by app rules`. Switch workspaces and back and change another setting: Notepad isn't pinned again. Close it and open it anew: it's pinned again.
- [ ] **A rule made again.** Release, then remove Notepad's rule and add it again, or untick **Keep on top** and tick it: the open Notepad is pinned again. Only a rule that stays as it is leaves a released window alone.
- [ ] **A rule made while the app is open.** Remove the check, open Notepad, then tick **Keep on top**: the open Notepad is pinned at once, and the log has `app rules pinned 1 open windows`.
- [ ] **Only a pin.** Add Calculator, pick **Doesn't move** under its place: it gets **Keep on top** by itself, and the row says "Doesn't move". Open it from a corner of the screen: it stays where it opens and is pinned. A rule set to **Doesn't move** with the pin unticked does nothing and is ignored.
- [ ] **A place and a pin.** Give Notepad zone 2 of screen 1 and **Keep on top**: the next Notepad goes to the zone and is pinned, and the log says `placed, pinned`. With the screen unplugged it is pinned and stays where it opens.
- [ ] **Sticky.** Tick **Keep out of workspace switches** only: the row says "out of workspace switches" and a workspace switch leaves the window alone.
- [ ] **While paused.** Pause Seam, then open Notepad: it isn't pinned. Resume: it's pinned within a second, and the log has `app rules pinned 1 open windows`. A window you released before the pause isn't pinned again.
- [ ] **An elevated app.** Run the app of a rule as administrator and open it: it isn't pinned, nothing is logged for it, and no other window is affected.

## Window control

Set up first: Priority zones on screen 1, Grid on screen 2, none on the U3477. Open a few windows on every screen, some snapped and some not.

- [ ] **Move keys register.** Start Seam and check `state.get`: no `move_*` entry in `hotkey_errors`. (Win+Alt+arrows were the first choice, but Windows 11 build 26300 holds them.)
- [ ] **Move in zones.** Snap a window into screen 1's left zone and press Shift+Win+Alt+Right. It moves into the zone to its right, at the zone's size, with no jump afterwards. Win+Alt+Left brings it back. Up and down step between stacked zones.
- [ ] **Move across screens.** Press Shift+Win+Alt+Up on a snapped window on screen 1. It lands in the nearest zone of screen 2, at the right size on the 125% screen, with no jump after it settles. Press Shift+Win+Alt+Down to come back.
- [ ] **Move to a screen with no zones.** Press Shift+Win+Alt+Right on a window in screen 1's rightmost zone. It goes to the U3477 at the same place in its work area, sized for that screen's scaling, and is no longer snapped.
- [ ] **Move with no zone.** Press Shift+Win+Alt+Left on an unsnapped window on the U3477, near its top. It goes to screen 2 (the upper screen on the desk), not screen 1, in the same place there. Lower down it goes to screen 1.
- [ ] **Nothing that way.** Press Shift+Win+Alt+Up on a window on screen 2. Nothing moves, and the log says `Nothing in that direction`.
- [ ] **Focus.** Press Ctrl+Shift+Alt+Right with a window focused on screen 1. The nearest window to its right takes focus, on the same screen first, then on the U3477. Ctrl+Shift+Alt+Left from the top of the U3477 reaches a window on screen 2.
- [ ] **Focus, empty screen.** Leave screen 2 with no windows and press Ctrl+Shift+Alt+Up from screen 1. Focus stays where it was and the log says `No window on the screen in that direction`.
- [ ] **Swap.** Record keys for the swaps on Shortcuts. Snap two windows side by side on screen 1 and press swap right on the left one. They change places, each filling the other's zone. Swap an unsnapped window with a snapped one on another screen: each takes the other's place, and only the snapped place is kept as snapped.
- [ ] **Grow and shrink.** Record keys for grow and shrink on Shortcuts. Pick Columns on screen 1 and snap Notepad into the middle zone and a browser into the right one. Press grow on Notepad: the divider towards the bigger neighbour moves by about 5% of the screen, the browser follows, and the left zone doesn't move. Press shrink: the divider moves back. The Zones page now shows Custom. Restart the tray and press grow again: the windows are still found from their stamps.
- [ ] **Two thirds.** Record a key for **Give window two thirds of its group**. With the same windows, press it on Notepad: Notepad gets about two thirds of the width and the others share the rest. Press it again: the zones and windows are back as they were, and the Zones page shows Columns again. Press it, then grow, then it again: this time it gives two thirds again instead of putting the zones back.
- [ ] **Minimum size.** Snap Steam (about 1263×750 at 100%) into the right zone of Columns and Notepad in the middle. Press grow on the left window until it stops: Steam is never squeezed below its minimum, the middle divider is pushed along as Notepad reaches its own minimum, and at the end the key does nothing and the log says there's no room. `window.resize` with `{"by":"grow","step":2000}` stops at the same place.
- [ ] **Neighbours follow an edge.** Pick Columns on screen 1 and snap a window into each of the three zones. Drag the middle window's right border to the right and back: the right window follows live with no gap or overlap, and the left one doesn't move. Let go: the middle window fits its zone exactly, the Zones page shows Custom, and `config.json` holds the new tree once. Drag the right border again: all three still count as snapped and follow.
- [ ] **Edge cascade.** Snap Steam into the right zone of Columns and Notepad in the middle. Drag the left window's right border far to the right: Notepad shrinks to its minimum, then the middle divider is pushed and Steam keeps its own minimum. Past that the neighbours stop, and when you let go the left window comes back to its zone, with no overlap.
- [ ] **Esc on an edge drag.** Start dragging the middle window's border, move it, then press Esc before letting go. Windows puts the window back, the neighbours go back to where they were, and `config.json` doesn't change.
- [ ] **Swap, snapped onto snapped.** Pick Columns on screen 1 and snap Notepad into the left zone and Calculator into the middle one. Shift-drag Notepad onto the middle zone: Notepad lands there, Calculator takes the left zone exactly, and both count as snapped. The log has one `zone swap` line with no titles.
- [ ] **Swap, loose onto a held zone.** Put a loose Notepad at a size and place of your own, then Shift-drag it onto the zone Calculator holds: Calculator lands where Notepad was before the drag, at that size, and is no longer snapped. Notepad is in the zone.
- [ ] **Swap across two held zones.** Snap one window into each of the left and middle zones, and keep a loose one elsewhere. Hold Ctrl as well and drop the loose window over both: both go to where it was, in the same order side by side, and none is smaller than its app allows.
- [ ] **Swap across screens.** Snap Notepad on screen 1 and Calculator on screen 2. Shift-drag Notepad onto Calculator's zone: Calculator goes to Notepad's old zone on screen 1.
- [ ] **Swap with an elevated window.** Snap a window running as administrator in a zone and drop another window on it: no swap, the two overlap as before and nothing else moves.
- [ ] **Swap off.** Turn off **Swap with the window already in a zone** on Zones and drop a window on a held zone: they overlap as before. Search for "swap" finds the row. Turn it back on.
- [ ] **Preview with a swap.** Snap Notepad left and Calculator in the middle of Columns. Shift-drag Notepad over the middle zone: it is lit, and a grey outline sits on the left zone where Calculator will go. No amber outline other than the lit zone. Moving within the zone doesn't flicker the outline.
- [ ] **Esc.** Shift-drag a window over a zone and press Esc: the zones hide, Notepad (or whatever app has focus) doesn't see Esc, and letting go leaves the window where you dropped it, not in a zone, as a drag out of the zones does: a snapped window gets its old size back when **Restore size when dragged out** is on. The log has `drag keys: Esc`.
- [ ] **Tab through the spans.** Shift-drag over the middle zone of Columns leaning right and press Tab three times: the middle and right zones together, then the whole screen, then the middle zone again. With **Show zones** set to Ctrl, Ctrl-drag and press Shift+Tab: it goes backwards. With Shift as the show key, Shift+Tab still goes forward.
- [ ] **Parts and sides.** Shift-drag over an empty zone and press 2: the lit part is a third on the side nearest the pointer. Press the arrows: it moves to each side. Press 0: the whole zone. Press 1 and drop: the window takes half, the zone is split in two, the Zones page shows Custom, and `config.json` changes once. The log has one `zone split` line.
- [ ] **Part with a window there.** Drop a window with 3 on a zone Calculator holds: the outline shows Calculator's new place before the drop, and after it Calculator fills the remaining third, both snapped. Do the same over two held zones (Ctrl as well): no split, the usual swap.
- [ ] **Undo a split.** Click the "Split the zone" notification within 8 seconds: the layout goes back, Calculator returns to its zone and the dropped window to where it was before the drag. Snapped windows in later zones still count as snapped (they follow an edge drag).
- [ ] **Pause to snap.** Turn it on, drag a window without any key and hold still over a zone: the zones show after about a third of a second, and dropping snaps. Drag fast across the screen without stopping: no zones. Turn it off: holding still shows nothing.
- [ ] **Hints.** Turn on **Show keys while dragging** and Shift-drag: a strip at the bottom of the lit screen reads "Scroll to change  Right-click don't snap  Tab/1/2/3/0/Esc". It goes away on drop, and at the 60 s cap.
- [ ] **Other keys pass.** Shift-drag a window while a terminal or a game is focused and type letters and F-keys: they arrive. Only Tab, 0 to 3, the arrows and Esc are taken, and only while zones show; release Shift mid-drag and Tab reaches the app again.
- [ ] **Modifiers pass.** With Shift as the show key, Shift-drag and press Alt+Tab or Win+D: they work as usual. Hold Tab during a drag: the span changes once, not on every repeat.
- [ ] **Hidden window in a split.** Snap Calculator in the middle zone of Columns and minimize it, then drop a window there with 2: no split, the usual drop. Snap a window in the right zone, minimize it, then split the left zone and Undo: restored, it still counts as snapped in the right zone.
- [ ] **Wheel.** Shift-drag over the middle zone of Columns and scroll down one notch at a time: whole zone, half, third, two thirds (each drawn inside the lit zone, with the other zones still showing), the zone with a neighbour, the whole screen, then nothing more. Scroll up walks back and stops at the whole zone. Move the pointer toward each side of the zone with a share up: the share follows it. Press an arrow: the side holds until the pointer goes into another zone. The window under the pointer doesn't scroll while zones show.
- [ ] **Wheel in two rows.** Pick Rows, gap 0, and Shift-drag over the top zone: the wheel and Tab both reach the top zone with the bottom one.
- [ ] **Right-click.** Shift-drag and right-click: zones hide, no context menu opens, and letting go leaves the window loose where it is. Release Shift and right-click during a drag: it reaches the app as usual. A drag with the buttons swapped in Windows works the same with the other button.
- [ ] **Twenty swaps.** Pick Rows with gap 0, snap Notepad top and Calculator bottom, then Shift-drag whichever is in zone 2 onto zone 1 and back, 20 times in a row and quickly: every drop swaps, both windows end in zones, and the log has no `skipped` and no `the snapping had` line.
- [ ] **Swap from bottom to top.** Pick Rows with gap 0 on the stacked screen, snap Notepad top and Calculator bottom, and Shift-drag Calculator onto the top zone, ten times each way: every drop swaps. With `--log`, a drop that doesn't swap writes a `zone swap: skipped,` line with its reason.
- [ ] **Hook gone after the drop.** Drop a window, then press Tab and Esc in Notepad: both arrive. Start a drag, hold it over a minute: the log says the hook took itself out, the key strip goes away, and keys reach apps again.
- [ ] **The read is ready before zones show.** With `--log` and about 40 windows open, Shift-drag a window so zones show. The log has one `zone swap: looked at N windows on a worker in Xus` line for the drag, and no `on the spot` line unless you drop before the worker answers. Grey outlines for the windows a drop would swap show as soon as it has, and the tray never waits for it.
- [ ] **Drop back into its own zone.** Shift-drag a snapped window and drop it back into the zone it came from: nothing else moves and the log has no `zone swap` line.
- [ ] **Resize neighbours off.** Turn off **Resize neighbours with a window** on Zones and drag the middle window's border: only that window changes size, as before, and it's no longer snapped. Turn it back on.
- [ ] **Corner drag in Grid.** Pick Grid and snap four windows. Drag the top-left window's bottom-right corner: the window to its right, the one below and the one diagonally across all follow, and the two dividers end where you let go.
- [ ] **Slow app follows.** Snap VS Code, Discord or another Electron app beside Notepad and drag Notepad's border quickly: the app follows, perhaps lagging a little, and lands exactly on its zone when you let go. With `--log`, the `zone edges:` line gives the longest tick on the tray's main thread (expected well under 1000 us).
- [ ] **Screen edge.** Drag the outer edge of a window in the left zone (the side along the screen's edge): nothing else moves, and the window is resized by hand as before.
- [ ] **Group refusals.** Press grow on a window in no zone: nothing moves and the log says it isn't in a zone. Put Task Manager running as administrator in the zone beside: grow on its neighbour moves nothing and the log says it runs as administrator. `window.resize` and `window.priority` answer error 3 with the same reasons, and with zones off.
- [ ] **Left alone.** Run Task Manager as administrator and press Shift+Win+Alt+Right on it. Nothing moves and the log says it runs as administrator. With the Seam window focused, nothing moves either. Swap towards Task Manager doesn't move it or the other window.
- [ ] **Hung window.** Hang a test app (a debugger break, or a test app that sleeps on its UI thread) and press Shift+Win+Alt+Right on it. Nothing moves and the log says it isn't responding. Focus and swap skip it.
- [ ] **Rapid presses.** Hold Shift+Win+Alt and tap Right five times quickly. The window ends up where the last press sends it from the place it had reached, with no window left half-moved.
- [ ] **Panel.** On Shortcuts, the Windows section lists move, focus and swap in each direction with their keys. Record a new key and it works from another app. Search "swap" or "focus" and the rows are found.
- [ ] **API.** `window.move`, `window.focus` and `window.swap` with `{"dir":"left"}` act on the focused window and answer `{"ok":true}`. With nothing that way, on an administrator window, or on a hung one they answer error 3 with the reason. `{"dir":"next"}` answers error -32602.
- [ ] **API focus.** From a test client run from a terminal, send `window.focus` with `{"dir":"right"}` while another app is focused. The window to the right takes focus, its taskbar button doesn't just flash, and the pointer doesn't move.
- [ ] **Focus on this window.** Record a key for it. With four windows on screen 1 and one on screen 2, press it on one of screen 1: the other three minimize and screen 2 is untouched. Press it again: they come back in their old stacking order, and the window you pressed on has focus. Restore one by hand, press again: only the others come back. Close all the minimized ones, press again: it minimizes again. A window pinned on top and a sticky one stay. An app on the zones' exclude list, an administrator app and a hung app stay.
- [ ] **Focus on this window, workspace.** With a workspace in use, `window.focus_only` with `{"scope":"workspace"}` minimizes every window on every screen that isn't one of its apps or another window of those apps; calling it again restores them. With no workspace in use it answers error 3. With a window manager like komorebi running it answers error 3 as well, and the key does nothing.
- [ ] **Spotlight.** Record a key for it. Press it: every screen dims to about half, except the focused window, which stays bright. Click another window, and it becomes the bright one at once. Click on a window on screen 2: screen 1 stays dimmed above all its windows, screen 2 dims below the window. Minimize and restore windows, and Alt+Tab: the dim keeps following. Click through the dim: clicks reach the windows and nothing takes focus. Click the desktop or the taskbar: the dim hides, and comes back with the next window. Move the focused window to another screen by key: the dim follows within a moment. Unplug a screen or change resolution: the dim fits the screens. Press the key again, or quit Seam: the dim is gone. A topmost window (a pinned one) stays bright above the dim. With komorebi running it still works.
- [ ] **Focus and spotlight API and Stream Deck.** `window.spotlight` with `{}` toggles and answers `{"on":true}`, then `{"on":false}`; `state.get` shows `spotlight`. A Stream Deck "Spotlight" key follows it and "Focus on this window" minimizes and restores.
- [ ] **Hook timings unchanged.** Note `hook stats`, then use every move, focus and swap key and the API calls for 30 s while moving the pointer across the borders. `own max` and `avg` match a run without them, crossings still remap, and `SPI_SETFOREGROUNDLOCKTIMEOUT` is unchanged (`SystemParametersInfo` reads the same before and after).

### Divider handles

Pick Columns on screen 1 with the gap at 8 px. Turn on the debug log.

- [ ] **Hover.** Snap Notepad into the left zone and a browser into the middle one. Move the pointer into the gap between them: a slim grey bar shows along it and the pointer becomes the side-to-side arrows. Move away: the bar goes. With Rows, the bar is across and the pointer is the up-and-down arrows.
- [ ] **Drag between two.** Drag that handle to the right: both windows follow live, with no gap or overlap, and the bar moves with the pointer. Let go: both stay snapped, the Zones page shows Changed for screen 1, and the log has one `divider handles: ... built in ...ms` line once things settle, not one per move.
- [ ] **Drag between three.** Snap a third window into the right zone. Drag the handle between the middle and right windows: only those two change, the left one stays.
- [ ] **Minimum sizes push.** Snap Steam into the middle zone and drag the left handle far to the right: Steam shrinks to its minimum, then the next divider moves and the right window gets smaller. Let go: no overlap.
- [ ] **Esc.** Start dragging a handle, then press Esc before letting go: every window goes back and `config.json` doesn't change. The Esc also reaches the app that has focus, as Seam doesn't take it from there; that is expected.
- [ ] **Right-click shares.** Right-click the left handle: the menu says "Notepad gets 1/2, 1/3, 2/3, 1/4, 3/4", then Take out for each. Pick 2/3: Notepad takes two thirds of the two zones, the right zone doesn't change, and the layout is Changed. Two windows of the same app say Left and the left window instead.
- [ ] **Take out.** Right-click a handle and pick Take out Notepad: Notepad leaves its zone with the size it had before it was snapped, centred on that zone, and the other windows and the layout stay.
- [ ] **A window over the gap.** Drag an unsnapped window so it lies across the gap, in front of the snapped windows, and click into it right over the handle: the click goes to that window, and no bar shows. Within a moment the handle hides. Move that window away: hover the gap again and the bar shows. Now leave a loose window behind both snapped windows, showing through the gap: the handle stays, and hovering the gap shows the bar. A maximized window behind doesn't hide the handles either.
- [ ] **Topmost neighbour.** Pin one of the two windows on top: the handle sits just above the other window. Pin both: no handle shows.
- [ ] **Focus stays.** Type in Notepad, hover and drag a handle: Notepad keeps the keyboard. Right-click and press Esc: focus goes back to where it was.
- [ ] **Gap 0, key and API.** Set the gap to 0: no handles. Record a key for **Size menu** on Shortcuts and press it on the middle window: a menu at its centre with Width: 1/2 to 3/4 and Take out (and Height with Grid). Width: 1/3 changes the divider towards the bigger neighbour. `window.share` with `{"axis":"width","fraction":0.5}` and `window.ungroup` with `{}` do the same for the focused window, and with `hwnd` for another one. Both answer error 3 with zones off or on a window in no zone.
- [ ] **Hidden during a drag.** Drag a snapped window with Shift, and drag a window's edge: the handles are gone while the drag lasts and back once it ends.
- [ ] **Windows come and go.** Minimize the middle window: its handles go within a moment. Restore it and snap it again: they come back. Switch to another desktop and back: the handles show only where both windows are on the desktop shown.
- [ ] **Display change.** Change screen 1's scaling, or unplug and plug in a screen: the handles are built again for the new zones and sit in the gaps.
- [ ] **Zones off.** Turn zones off, or turn off **Handles between snapped windows**, or turn on **Another window manager handles my windows**: every handle goes. Turn it back: they come back.
- [ ] **Administrator neighbour.** Snap Task Manager running as administrator beside Notepad: no handle between them.

### Snap beside a window

Columns on screen 1 and no layout on screen 2, gap 8 px, **Snap beside a window** on. Turn on the debug log.

- [ ] **Beside on a layout screen, split and Undo.** Snap Notepad into the middle zone. Drag a browser with Shift and point at the inner 15% of Notepad's right edge: the right half of the middle zone lights amber and a grey outline shows Notepad in the left half. Let go: the browser takes the right half, Notepad the left, the Zones page shows Changed, a "Split the zone" notice offers Undo, and the log has one `snap beside: zone split on screen 1, 1/2 Right` line. Click the notice within 8 s: the layout and both windows go back. A window that holds no zone (dragged loose over two zones): pointing at its edge splits the zone under the pointer instead.
- [ ] **Beside on a no-layout screen.** On screen 2, drag a browser with Shift onto the left edge band of Notepad: an amber outline shows the browser in Notepad's left half, a grey one Notepad in its right half. Let go: the two share Notepad's old place with an 8 px gap, and the log has `snap beside: ad-hoc group on screen 2, 1/2 Left, 2 windows`. Nothing is written to `config.json`.
- [ ] **Edge resize together.** Drag Notepad's left edge (the one beside the browser): the browser follows live. Let go: both stay side by side.
- [ ] **Handles.** Hover the gap between the two: the slim bar shows. Drag it: both follow. Right-click it: no menu.
- [ ] **A third window.** Drop a third window on the bottom edge band of the browser: the browser takes the top half of its place, the third window the bottom, and the log says 3 windows. Dragging the edge between Notepad and the other two moves both of them.
- [ ] **Leaving the group.** Drag the third window away: it leaves, the browser grows back over its room, and the log says 2 stay. Minimize the browser and start a drag of Notepad's edge: it is resized on its own, as the group is gone. Close or maximize a member, or drag the outer edge of the group: the same, and the log says so. Restart Seam: no groups are left.
- [ ] **The wheel share.** While pointing at an edge band, scroll the wheel down: the outline steps from 1/2 to 1/3 to 2/3 and stops; up steps back. 1, 2 and 3 do the same. Tab and the arrows change nothing there.
- [ ] **The middle of a zone still swaps.** On screen 1, drop a window in the middle of the zone Notepad holds: they swap as before (#78). Only the edge band splits.
- [ ] **Fit group to screen.** Record a key for **Fit group to screen**. Press it on a member of the group on screen 2: the group stretches over the work area with the same shares and order, a notice offers Undo, and clicking it puts the windows back. Press it on Notepad snapped on screen 1: a notice says "Already fills its screen". Press it on a loose window: it fills the work area without being maximized, with Undo. `window.fit` with `{}` and with `hwnd` does the same, answering error 3 with the reason.
- [ ] **While paused.** Pause Seam: an edge band does nothing during a Shift drag, and the Fit key is given back to the app. `window.fit` still works. Resume: snap beside works again.
- [ ] **An elevated window.** Point at the edge of Task Manager running as administrator: no beside outline, the zones show as usual. A group member that runs as administrator stops Fit with the reason.
- [ ] **Leaves as you drag.** Make a group of two windows. Drag one by its title bar a little: the other closes up to fill the room while the button is still down, not after you let go. Resize the group by an edge instead: nobody leaves.
- [ ] **Esc puts it back.** Drag a group member a little, then press Esc: the window returns to its place, the other closes up no more, and the group is whole again (log: `a drag ended where it began`).
- [ ] **Many windows.** Make groups on screen 2 until they hold more than 128 windows between them, or as many as you can. Close or minimize the last one made: its group closes up. With `--log`, no `a group hook wasn't installed` line.
- [ ] **Turned off.** Turn off **Snap beside a window**: an edge band shows the zones as usual and nothing groups. Search for "beside" finds the row, and "fit" finds the shortcut.

### Stacks

Columns on screen 1 with Notepad snapped in the middle zone, **Swap with the window already in a zone** on, **Show keys while dragging** on, the debug log on.

- [ ] **Make a stack.** Drag a browser with Shift over the middle zone. The strip says "S stack". Press S: the strip says "Stacks on the window here", and the grey outline of Notepad moving away goes. Let go: the browser fills the middle zone over Notepad, Notepad stays where it is behind it, a "Stacked the window" notice offers Undo, and the log has `stacks: a drop made a stack of 2 windows`. A slim row of two bars sits at the bottom of the zone, the right one brighter. No amber. Click another app's window that covers part of the zone, or switch virtual desktop: the bars go. Click the browser again: they come back.
- [ ] **S again swaps.** Start another drag over the zone, press S twice: the strip is back to "S stack", and the drop swaps as before.
- [ ] **Undo.** Make a stack, then click the notice within 8 s: the browser goes back where its drag began, and the bars go.
- [ ] **Cycle by key.** Record keys for **Next window in stack** and **Previous window in stack**. Focus the browser and press Next: Notepad comes to the top with the focus, and the brighter bar moves. Press Previous: the browser is back. With three windows, Next steps through all three and wraps. On a window in no stack the key does nothing, and the log says "That window isn't in a stack".
- [ ] **Focus from elsewhere.** With Notepad behind, pick it with Alt+Tab, then with its taskbar button: it comes on top each time, and the bars follow. Neither window was minimized or hidden from Alt+Tab.
- [ ] **Leaving.** Drag the top window to another zone: it leaves, the other one is the top, and with two windows the bars go. Minimize or maximize a member: it leaves. Close one: it leaves. Move the top one with Shift+Win+Alt+arrow: it moves to the next zone and leaves the stack, the other stays.
- [ ] **Closing and reused windows.** Stack three windows and close the hidden one: within a moment `state.get` lists two in the stack, and the bars show two. Close one more: the stack is gone, with no bars over the empty zone. Minimize the top of a stack of three: the highest one left is the top, and nothing is raised over the window you're using.
- [ ] **Leaving under the active window.** In a stack of three, drag the top out and drop it loose over half the zone: it stays in front, and the next one is just below it, not over it. Maximize a top: nothing comes over it.
- [ ] **Key swap.** Record a key for a swap direction and press it on a stack's top: it swaps with its neighbour and leaves the stack, the others stay a stack in the zone.
- [ ] **Smallest sizes.** In a stack whose hidden window is an app with a large minimum width, drag the divider handle beside the stack towards it: the handle stops where that app can't go smaller, as it does for the top.
- [ ] **Swap moves the stack.** Drop a third window, no S, on the stack's zone: the stack's top swaps to the third window's old zone, and once it has landed the window behind it follows there. The bars move with it.
- [ ] **Edges and dividers.** Drag the edge of the stack's top with **Resize neighbours with a window** on: the top and the neighbours follow live, and the window behind follows once you let go. The same with a divider handle beside the stack. With `--log`, the drag's main max stays as before.
- [ ] **Re-fit.** With **Re-fit after a display change** on, change the scale of screen 1 and back: every member is fitted, and the top one is on top again.
- [ ] **Restart.** Quit and start Seam, then click the stack's top: the bars are back on the stack, the log says `stacks: found 1 again after a restart`, and Next still cycles.
- [ ] **Workspaces.** Capture a workspace with a stack: the rows of its windows have `stack` 0 for the top and 1 for the other. Rearrange, then switch to it: the windows are in the zone again as a stack with the same top. With an older Seam, the same workspace puts both windows in the zone, overlapping.
- [ ] **API.** `window.stack` with `{"on":true}` on a window sharing its zone with another answers `{"on":true,"windows":2}`; on a window alone in its zone it answers `3`. `{"on":false}` takes it out. `window.stack_cycle` with `{"dir":"next"}` answers the new top's `hwnd`, `position` and `windows`, and `state.get` lists the stack under `stacks`.
- [ ] **No stacks beside.** On a screen with no zones, a snap-beside group: S during a drag changes nothing there and the drop groups as before.
- [ ] **While paused.** Pause Seam: the bars go, and the keys are given back to the app. Resume: they come back.

### Cycling windows

Three Notepad windows, one on each of two screens and one minimized, plus a browser window; **Next window of this app** and **Previous window of this app** have keys set.

- [ ] **Walk the app.** Focus Notepad A and press Next: the Notepad window used last comes up, the minimized one is restored. Keep pressing within a second or two: each Notepad window comes once, then A again. The browser is never visited. Previous walks the other way, and Next after Previous lands where it began.
- [ ] **A pause starts again.** Press Next, wait 3 s, change to another Notepad by hand, then press Next: it goes to the one used last before that.
- [ ] **Minimized off.** Turn off **Include minimized windows** on Windows: the minimized Notepad is passed over.
- [ ] **Workspaces.** Put one Notepad in a workspace that isn't in use: it is passed over. Turn on **Cycle windows of other workspaces**: it is visited.
- [ ] **Other desktops, hung and administrator.** A Notepad on another virtual desktop is visited, and Windows goes to that desktop. One that isn't responding is passed over. With an elevated Notepad open, it is passed over and one notification says so, once, until Seam restarts.
- [ ] **Stacks.** With two Notepad windows in one stack, Next goes to the lower one and it comes to the top, and the stack's order stays.
- [ ] **While paused.** Pause Seam, or play a full-screen game: the keys are given back to the app.
- [ ] **API.** `window.cycle` with `{}` answers `{"ok":true}` and moves the focus the same way; with `{"back":true}` the other way; `{"back":"yes"}` is `-32602`.

### Smart tiling desk gate

Run this before a release that touches tiling. The debug log on, zones on, two virtual desktops, screen 1 with Columns as its own layout. Note `wm stats` and `tiling stats` lines as you go.

- [ ] **Off by default.** On a fresh config, open and close ten windows: nothing moves, the log has no `tiling` line and no `wm: smart tiling` line, and `state.get` shows every screen in `tiling` with `on: false`. `config.json` has no `tiling` key.
- [ ] **Turn it on.** On the Windows page, in the Tiling card, pick screen 1 and turn on **Arrange new windows automatically**: `wm: smart tiling true` in the log, the row shows **How windows are arranged** with Smart chosen, and the screen's own Columns layout is still in `config.json`. Windows already open don't move.
- [ ] **Smart.** Open Notepad on screen 1: it fills the work area. Open a second: they sit side by side. A third: it takes the lower half of the left one. A fourth: the lower half of the right one. Each line says `tiling: <app> takes zone n of m`, and each window moves once.
- [ ] **Families.** Pick Columns, Main + stack and Grid in turn: the windows are laid out again in that shape, in the same order. Back to Smart.
- [ ] **Close and minimize.** Close the third window: the left one grows back to full height, and nothing else moves. Minimize one: a moment later its neighbour fills its space. Restore it: it takes a share again. Minimize and restore within half a second: it goes back to its own space. Press Win+D twice, and Win+M then Win+Shift+M: every window comes back to its own space and size, handle ratios kept. Press Win+D and wait 30 seconds without restoring any: the spaces close, and a restored window takes a share.
- [ ] **Stands down.** Pause Seam, close a tiled window: nothing moves. Resume: the gap closes. The same with a full-screen game in front, and with zones turned off and on. Switch to a workspace that leaves out a tiled window: no tiled window moves during the switch, and switching back doesn't pull the workspace's windows into tiles.
- [ ] **Gone unseen.** Move a tiled window to another desktop with Task View: back on the first desktop, open a window, and the moved one's space is shared out, not kept. Free all doesn't move a window on another desktop.
- [ ] **Floats.** Open a Save As dialog, the Run box, a fixed-size app such as Calculator's settings or an About box, an app under Left alone, an app with a rule that places it, and an app whose rule has **Leave out of smart tiling**: none is tiled, and each logs `tiling: ... floats (<why>)`.
- [ ] **Too big.** Shrink the screen's share until an app with a large minimum width can't fit (Smart with six windows): it joins a stack in the largest space instead, the bars show, and closing two windows gives it a share of its own again.
- [ ] **Hand edits are never undone.** Drag a tiled window loose and let go: it stays where you dropped it, the others fill its space, and `tiling: a tiled window was dragged out of its tile, so it floats and the others close up` is in the log. Open a new window: the dragged one doesn't move. Pick another family while a window sits where Win+Left put it: it stays there, and the others fill its space. Press Win+Left on one, then minimize another: a moment later the gap closes and the Win+Left one doesn't move; the log has `tiling desk gate: a tiled window was placed by someone else since, so it floats where it is` once, for the Win+Left one. Press Float or tile this window on a dialog-like window: a notice says it can't be tiled. Open an app while a workspace switch runs: it is tiled once the switch ends. Move another tiled window with Win+Left, then open a window: the moved one stays, and the log has `tiling desk gate: a tiled window moved since it was placed, so it floats where it is`. Maximize a tiled window, open another: the maximized one stays maximized.
- [ ] **Dragging on a tiled screen.** Shift-drag a tiled window to the middle of another: they swap, both stay tiled. Press S during the drag: it stacks. Drop on another window's edge: its space splits. Drag the handle in a gap: both sides resize and stay tiled. `config.json`'s own layout for the screen doesn't change.
- [ ] **Float or tile.** Record a key for **Float or tile this window**. Press it on a tiled window: it floats where it is, and the others close up. Press it again: it takes a share again.
- [ ] **Free all.** Click **Free all windows** in the tray menu: every tiled window goes back to where it was when it opened, the Tiling switch on the Windows page is off, and a notice says how many went back. With a key recorded for it, the same from the key on the screen under the pointer.
- [ ] **Free all Undo.** With four tiled windows, Free all, move one of them by hand, close another, then click the notice within 8 seconds: the Tiling switch on the Windows page is on again, the two untouched windows take the screen as tiles, the moved one stays where you put it, and the log has `tiling: Free all undone, 2 windows tiled again`. Free all again and click the notice after 10 seconds: nothing changes, and the log has `free all: too late to undo`. Free all, move every window by hand, and click the notice at once: a notification says nothing was undone, and the Tiling switch on the Windows page stays off.
- [ ] **Undo of a split.** On a tiled screen with three windows, drag a fourth onto a window's edge to split its space, then click the notice's Undo: the windows go back, and at once the zones (hold the show key) are the three spaces from before, with no empty fourth. Open a window: it takes a share as if the split never happened.
- [ ] **Deleted desktop.** Turn tiling on for screen 1 on desktop 2, tile two windows there, then delete desktop 2 in Task View. Windows moves them to desktop 1; a moment later the log has `tiling: a virtual desktop was deleted, so its 1 tiled screens end`, the two windows stay where Windows put them, and `config.json` is unchanged. Move the only tiled window of desktop 1 to desktop 2 with Task View and follow it: tiling is still on for desktop 1 on the Windows page when you go back.
- [ ] **Win+D sleeps.** With tiling on and three tiled windows, press Win+D and leave it for a minute: the log has no `tiling` line in that time. Restore them: each takes its own space back.
- [ ] **A saved window restores into its tile.** Capture a workspace with four tiled windows, minimize one and wait a second, then restore it: it takes a share again, and the log has no `floats (placed by a workspace or an app rule)` line for it.
- [ ] **Put windows back on quit.** Off by default: with tiling on and four tiled windows, Quit Seam from the tray and start it again: the windows keep their places. Turn on **Put windows back when Seam quits** on the Windows page (`zones.tiling_free_on_quit`), quit from the tray: the windows go back to where they were before tiling, and the quit takes about a second at most. Start Seam: tiling is off on that screen. The same through `app.quit` from the Seam window. An update restart, ending the task in Task Manager and signing out leave the windows tiled. With a hung window among them, the quit still ends within about a second, pins and tiled windows together.
- [ ] **Empty desktop.** Switch to a desktop with no windows and call `tiling.set` with `{"on":true}` from a script: it answers `3`, Seam can't tell the desktop. Open a window there and try again: it works.
- [ ] **Per desktop.** Turn tiling on for screen 1 on desktop 1 only. Switch to desktop 2 and open windows there: they aren't tiled. Turn it on there too, open two: they tile, and desktop 1's windows didn't move (switch back and look). Close a window on desktop 1 while on desktop 2 via the taskbar's preview: on returning to desktop 1, the gap closes then.
- [ ] **Restart.** With four tiled windows, quit and start Seam: they are tiled again in the same order, and windows on the other desktop are tiled again once you switch to it.
- [ ] **Workspaces and layouts.** **Save from windows** on a tiled screen saves the arrangement as a layout. Capture a workspace: its rows hold the tiled windows' zones. A workspace switch's windows aren't tiled while it runs.
- [ ] **A save floats nothing.** With four tiled windows, capture a workspace, then **Update** it, then **Quick save** to a slot. Open a window after each: all four stay tiled and share the screen with it, and the log has no `floats where it is` line.
- [ ] **A switch's minimizes.** Make a workspace that minimizes two of four tiled windows on screen 1, and switch to it. Nothing moves during the switch. About 600 ms after it ends, the two minimized windows' spaces close and the other two fill the screen, with `a switch left a tiled window minimized` twice in the log. Restore one within that moment, on a second try: it takes back its own space. With a slow app among the two (a big Office document), its space still closes, about a second after the switch.
- [ ] **Timings.** Open and close twenty windows quickly, and switch desktops a few times. Every `tiling stats` line has `max` under 2000 us, and no window is placed twice: no `placed twice refused` line, and each window has one `takes zone` line per open or restore.
- [ ] **API.** `tiling.set` with `{"number":1,"family":"grid"}` answers `{"on":true,"family":"grid"}`; `{"number":9,"on":true}` answers `1`; with zones off, `{"on":true}` answers `3`. `tiling.free` on a screen with tiling off answers `3`. An assistant over MCP gets `Assistants can't do that` for both.

### Scrolling desk gate

Run this before a release that touches Scrolling. The debug log on, zones on, three screens side by side if you have them (at least two), one at a different scale from its neighbour (150% next to 100%), two virtual desktops. Screen 2, the middle one, is the Scrolling screen. Note `tiling stats`, `scrolling:` and `scroll wheel:` lines as you go.

- [ ] **Turn it on.** On the Windows page, in the Tiling card, pick screen 2, turn on **Arrange new windows automatically** and pick **Scrolling**. `config.json` has `"family": "smart", "scrolling": true` for that screen. Open Notepad: it takes the left half of screen 2, and the right half shows as an empty zone during a Shift-drag. Open a second: they share the screen. A third: the view scrolls one column, the first is parked, and the log has `scrolling: 1 columns park off every screen`.
- [ ] **Parked windows are never on a neighbour.** With five columns, look at screens 1 and 3, and at the top and bottom edges of every screen: no part of a parked window, its shadow or its border shows anywhere. Move the pointer along every edge of the desk: nothing appears. Open Task View: the parked windows are listed, off every screen.
- [ ] **Alt+Tab and the taskbar bring it into view.** Alt+Tab to a parked window: the strip scrolls so it is in view and focused, and the log has `scrolling: a parked window took the focus, so its column comes into view`. The same by clicking its taskbar button, and by Enter on it in the overview, where it shows under screen 2. Its column is the focused one after: a new window opens right of it.
- [ ] **Keys.** Record keys for **Scroll left**, **Scroll right**, **Move column left**, **Move column right** and **Column width**. Scroll right walks the focus one column at a time and the view follows; at the last column it stops. Move column left swaps the focused column with its neighbour, and it stays in view. Column width steps a third, a half, two thirds, full, a third: the columns in view follow, and one that no longer fits parks.
- [ ] **Win+wheel.** Hold Win and turn the wheel over screen 2: one notch scrolls one column, up or a left tilt to the left, and the focus stays where it is. Let go of Win: Start doesn't open. Win+wheel over screen 1 does whatever it did before, and the wheel without Win scrolls the window under the pointer. On a touchpad, a two-finger swipe with Win held scrolls a column per notch's worth, not per event. Each scroll logs `scroll wheel: scrolled n ms after the hook heard it`, with n under 50. With **Open the overview when the pointer rests in a corner** off, the log still has `pointer watch: hook installed` while Scrolling is on, and `hook uninstalled` once it is off on every screen.
- [ ] **Hook timings.** Over a minute of Win+wheel and plain pointer moves, every `scroll wheel` line's lag stays under 50 ms, no `pointer watch: hook re-armed` line appears, the pointer never stutters, and every `tiling stats` line has `max` under 2000 us.
- [ ] **No window placed twice.** Open and close fifteen windows quickly, scroll both ways with the keys and the wheel, and Alt+Tab among parked ones: no `placed twice refused` line, and each window has one `takes zone` line per open.
- [ ] **Mixed DPI.** With screen 2 at 150% between 100% screens, park and bring back a Chromium app, a WinUI app (Settings) and a classic Win32 app (Notepad) five times each: each comes back at its column's size, not scaled up or down, and a parked one never shows a scaled frame on screen 1 or 3. Repeat with screen 1 (the leftmost) as the Scrolling screen.
- [ ] **An app that won't stay parked.** An app that moves itself back onto a screen when moved off it (try a few media players) floats where it lands, the others fill its column, and the log has `tiling desk gate: a tiled window was placed by someone else since, so it floats where it is`.
- [ ] **The usual guarantees.** Drag a column's window out: it floats, and the strip closes up. Press Win+Left on one: it floats. Switch to a workspace while columns are parked: nothing scrolls during the switch, and a parked window the switch moves floats. Desktop 2 keeps its own strip: switch desktops and back, and each strip is as it was. With screen margins on screen 2, the columns stay inside them.
- [ ] **Nothing is left off-screen.** With columns parked: pause Seam, and every parked window comes onto screen 2; resume, and they park again. The same with zones turned off and on. Turn Scrolling off on screen 2: the parked windows come back onto it. Pick Columns: every window takes a column on the screen. **Free all windows**: each goes back where it was before it was tiled. Quit Seam with **Put windows back when Seam quits** off, then on: either way no window is left off-screen. Minimize a parked window (from the taskbar's thumbnail), restore it: it opens on screen 2 as a new column.
- [ ] **A crash.** With columns parked, one of them minimized, end seam.exe in Task Manager: the parked windows stay off-screen. Start Seam: each comes back where it was before it was tiled (or the middle of its screen), the minimized one restores onto a screen, and the log has `scrolling: n windows a Seam before left off every screen came back`. Scrolling then tiles them again. Free all afterwards sends none of them off-screen.
- [ ] **Unplug a screen.** With Scrolling on a second screen and columns parked, unplug it: every parked window comes onto a remaining screen, and `scrolling: a tiled screen went, so its tiling ends there` is in the log. Plug a screen in on the far side while columns are parked: none shows on it, even for a moment. With the Scrolling screen at 150% and the others at 100%, unplug one of the others: each window brought back lands in one move at its screen's scale, with no visible second step.
- [ ] **Quit with a slow app.** Park a column of a slow app (a big Office document or Visual Studio), minimize it from the taskbar's thumbnail, turn on **Put windows back when Seam quits** and quit: the tray icon is gone within about a second even if that app takes longer, and the log may have `scrolling: out of time on quit, a slow app's minimized parked window may keep its place`.
- [ ] **Column cap.** Open 33 windows on the Scrolling screen (a script opening Notepad): the 33rd stays where it opened, not tiled, and the log has `scrolling: the strip holds 32 columns already, so a window floats`. Close one column and open another: it takes a column. With 32 columns, drag a loose window into the view: it floats where you dropped it, a notification says the strip is full, and the log has `scrolling: the strip holds 32 columns already, so a dropped window floats`.
- [ ] **Win+wheel per desktop.** Scrolling on screen 2 for desktop 1 only: on desktop 2, Win+wheel over screen 2 does what it did before Seam, and Start opens on letting go of Win as usual.
- [ ] **Column width and big windows.** A window that can't be narrower than half the screen skips the third and the half when Column width cycles, and a handle drag can't make its column narrower than it.
- [ ] **API.** `tiling.set` with `{"number":2,"family":"scrolling"}` answers `{"on":true,"family":"scrolling"}`. `tiling.scroll` with `{"dir":"left"}` focuses the next column on the left; at the strip's end it answers `3`; `{"dir":"up"}` answers -32602; `{"number":9,"dir":"left"}` answers `1`. `screen.rotate` on screen 2 answers `3`. An assistant gets `4` for `tiling.scroll`.

### Pull a window out of its zone

Columns on screen 1 with three windows snapped, one to a zone (A, B, C from the left), the debug log on.

- [ ] **Pull the middle one.** Drag B off its zone, hold Ctrl and let go over no zone. B gets its old size back if **Restore size** is on, A stays, C grows to the whole right side, the layout shows as **Changed**, and a notice offers Undo. The log has one `pull out: screen 1, zone 2, 1 windows moved` line.
- [ ] **Undo.** Click Undo within 8 seconds: the layout is back to three columns, C is back in its zone, and B is back in its zone too. Drag B out again with no Ctrl: it gets its original size back. Undo with B minimized or on another screen leaves B where it is, and the others are still renumbered. A window moved by hand after the pull-out is renumbered back but stays where it is.
- [ ] **Ctrl as the show key.** With Ctrl as the show key, drop a snapped window in a gap between zones: a plain drop, never a pull-out.
- [ ] **Without Ctrl.** Drag B off and let go over no zone without Ctrl: the gap stays, no notice, the layout is unchanged.
- [ ] **A shared zone.** Snap two windows into one zone, drag one out with Ctrl: a plain drop, and the log says another window holds the zone. A window that spans two zones does the same.
- [ ] **A subtree.** On Grid, pull one window out: the zone beside it takes its place and the windows there move, and the other two are left alone.
- [ ] **One zone.** On a screen with a single zone, Ctrl at the drop does nothing.
- [ ] **Alt drag.** With **Move and resize from anywhere in a window** on and Ctrl+Alt as its key, drag a snapped window with Ctrl+Alt and let go: a plain drop. With Alt as the key, Alt+drag then holding Ctrl at the drop pulls it out.
- [ ] **While paused.** Pause Seam: nothing snaps, so Ctrl at a drop does nothing.

### Move and resize from anywhere in a window

Columns on screen 1, **Resize neighbours with a window** on, the debug log on. Turn on **Move and resize from anywhere in a window** on the Windows page, with Alt as the key.

- [ ] **Hook in and out.** Turning it on logs `alt-drag: hook installed`, turning it off `alt-drag: hook uninstalled`. Off by default: a fresh `config.json` logs neither, and Alt+click in Notepad reaches Notepad.
- [ ] **Move.** Hold Alt and drag Notepad from the middle of its text: it follows the pointer with the same grab point, without coming to the front. Let go: the log has one `alt-drag: move, N ms` line and no title.
- [ ] **First press on an app.** Seam looks at each app (administrator, excluded, its own) off the hook: those on screen when the hook goes in and every 60 s, and each that comes to the foreground. Alt-drag a window that has been open a while, and one just opened and brought to the front: both drag on the first press. Only a window opened in the last minute that never came to the front gets its first Alt+click as a plain click, and the next press drags.
- [ ] **Other button.** During an Alt-drag, click the right button: the app gets no right-click and no context menu, and the drag goes on.
- [ ] **Maximized.** Maximize a browser, Alt-drag it: it comes back to its normal size centred under the pointer and follows it. Alt+right-drag on a maximized window does nothing of Seam's: the app gets its right-click.
- [ ] **Resize from each zone.** Alt+right-drag Notepad from each of its nine thirds: the top-left, top-right, bottom-left and bottom-right corners move that corner, the middle of each side moves that side only, and the centre moves the bottom-right corner. It never goes below Notepad's smallest size. One `alt-drag: resize, N ms` line per drag.
- [ ] **Neighbours follow.** Snap two windows side by side in the columns, Alt+right-drag the left one from the middle of its right side: the neighbour follows live, and on letting go both stay snapped and the layout shows Changed, as with a normal edge drag.
- [ ] **Snaps into zones.** Alt-drag a window, then hold Shift as well: zones show and the drop puts it in the lit zone, as a normal Shift drag does. Right-click while zones show drops it without a zone.
- [ ] **Groups.** Snap two windows beside each other on a screen with no zones. Alt-drag one away: it leaves the group, as with a title-bar drag.
- [ ] **No menu bar.** Alt-drag Notepad and let go of Alt: no menu bar is selected (an Alt tap alone still selects it). Same in Explorer.
- [ ] **Win as the key.** Pick Win in the key menu, drag with Win held, let go of Win: Start doesn't open. Alt+click now reaches VS Code (an extra cursor). Ctrl+Alt the same.
- [ ] **Only that key.** With Alt as the key, Ctrl+Alt+click and Shift+Alt+click reach the app untouched. With Ctrl+Alt as the key, AltGr+click reaches the app.
- [ ] **Refused windows.** Alt-drag Task Manager running as administrator, the Seam window, and an excluded app: each gets its Alt+click, nothing moves, and no click is left half done (no stuck selection or lone context menu).
- [ ] **Full screen.** With a game in full screen in front, the log shows `alt-drag: hook uninstalled`, and Alt+click reaches the game. After leaving it, `alt-drag: hook installed` again. Pause Seam does the same.
- [ ] **Hook timing.** Note `hook stats`, then Alt-drag windows for 30 s. `own max` and `avg` match a run with the setting off, and the pointer stays smooth.
- [ ] **Search.** "Move and resize from anywhere" finds the row. Help, Moving windows, mentions the VS Code note.

## Pin, border and Release all

Set up first: record keys for **Pin window on top**, **Keep window out of workspace switches** and **Release pinned windows** on Shortcuts. Turn on the debug log.

- [ ] **Pin on top.** Focus Notepad and press the pin-on-top key. Click another window over it: Notepad stays on top. Press the key again with Notepad focused. It goes back to normal and other windows cover it again.
- [ ] **Already on top.** Keep a window on top with another tool (PowerToys Always On Top, or a video player's own setting), then press the pin key on it. The log says it's already on top, and Release all leaves it on top.
- [ ] **Left alone.** Run Task Manager as administrator and press the pin key on it. Nothing changes and the log says it runs as administrator. With the Seam window or the desktop focused, nothing is pinned either.
- [ ] **Sticky.** Make a browser window sticky. Switch to a workspace whose rule matches that browser: it isn't moved, and `workspace.switched` lists it as skipped with reason `sticky`. Switch to a workspace with **Other windows** on Minimize and then Close: the sticky window stays open where it was, and isn't listed. Capture: the sticky window isn't in the new workspace.
- [ ] **Focus border.** Turn on **Focus border** on the Windows page. The focused window's border turns the Windows accent colour, the same one Settings > Personalisation > Colours shows. Change the accent there: the border follows within a moment. Click another window: the colour moves to it, and the first one is back to the Windows default. Focus an administrator window or the Seam window: no window has the colour. Turn the switch off: the coloured border goes back to default at once.
- [ ] **Pin border.** With the focus border off, pin a window on top: its border turns amber at once. Unpin it: the border is the Windows default. Sticky does the same. With the focus border on, pin the focused window: it turns amber, not the accent colour. Click another window and back: the pinned one stays amber when it loses focus and when it gets it again. Unpin the focused window: it takes the focus colour. Pin two windows, click **Release pinned windows**: both borders are default. Close a pinned window and pin another: only the new one is amber. Pin one, kill the tray, start it again: the pinned window is amber again.
- [ ] **Apps that paint their own border.** Pin Discord (or another Chromium app) and Windows Terminal, with the focus border off. Both keep the pin colour, also after focusing them, focusing another window and coming back several times, and when a Terminal theme or Discord repaints its frame. Unpin them and turn the focus border on: both get the focus colour when focused and keep it for as long as they have focus, including right after a focus change (it may flicker for up to half a second at most). Leave a pin on for a minute: a colour an app changed back is restored within 2 s. With a `wm stats` line in the log, `max` stays well under 1000 us, and with no pin and the focus border off there are no stats lines and no timers.
- [ ] **Border colours.** On the Windows page, the focus and pin borders are lists of None, the colours and Custom, each with a dot, with eight colours between None and Custom. Pick each colour in the pin row with a pinned window on screen: the border changes at once. Do the same in the focus row with the focus border on: the focused window's border changes at once, and the pinned one doesn't. Pick **Windows accent** and change the accent in Settings: both follow. Turn the focus border off: the focus row dims, its swatches don't respond and the tooltip says why. Tab to a swatch: it shows a ring, and Enter and Space pick it. The chosen swatch always has a ring. Hover each swatch: a tooltip names it (Windows accent, Seam amber, Blue, Teal, Green, Red, Pink, White). Set `windows.pin_color` to `"nope"` in `config.json`: the pin row shows amber and pins are amber. Search for "pin border" and "focus border colour": both rows are found. `state.get` shows `wm.focus_color` and `wm.pin_color`.
- [ ] **None and custom swatches.** Each row starts with a slashed swatch (tooltip "None") and ends with a "+" swatch (tooltip "Custom colour"). Pick None in the pin row with a pinned window: its border goes back to the default at once, new pins get no colour, and the log has no wm stats lines while nothing else is painting. Pick None in the focus row with the focus border on: no window gets the focus colour, and the toggle stays on. Pick a colour again: it applies at once. Pick None for both and pin a window: the pinned window keeps whatever border its app has, nothing is re-applied. Click the "+" swatch: a colour picker opens next to it, in the panel's light or dark theme (check both), with Palette and HSLA tabs and a hex field. Pick a palette colour: the border changes at once, the picker closes, and the "+" swatch shows that colour with a ring and a check that reads well (try white and near-black). Open it again: it shows the colour you picked. On the HSLA tab drag a slider: the border follows the drag, `config.json` isn't rewritten on every tick (it holds the last colour about a quarter of a second after you stop), and alpha changes nothing. Type `#12abEF` in the picker's hex field and press Enter: the border changes and `config.json` holds `#12ABEF`. Type an incomplete or wrong value: nothing is saved. Press Escape or click outside: it closes and keeps the last colour. Pick a named swatch while a custom colour is set: the named colour applies, and opening the picker again starts on it. With a named colour set and no custom one, the picker opens on that colour. Tab to the "+" swatch and press Enter or Space: the picker opens. With a custom pin colour on Discord and Windows Terminal, switch focus back and forth: the colour stays, as with the named colours. Set `windows.pin_color` to `"#GGGGGG"` through the API: the tray stores the default, `amber`. `state.get` shows the stored strings.
- [ ] **Windows 10.** On a Windows 10 PC, the switch turns on and nothing happens, and the log has no errors.
- [ ] **Release all.** Pin two windows on top, make one sticky, and leave the focus border on. Click **Release pinned windows** in the tray menu. Both pinned windows can be covered again, the sticky one moves with workspaces again, and the border goes back to default until focus changes. The log says `released 2 pinned windows`. The release key does the same.
- [ ] **Quit.** Pin a window and quit Seam from the tray. The window can be covered again and its border is the default.
- [ ] **Update keeps pins.** Pin a window on top, then install an update from About (or let one install itself). The new tray starts with `--updated-from`, the log says `wm start: 1 pinned windows kept`, and the window is still on top.
- [ ] **Crash.** Pin a window on top, make another sticky, and leave the focus border on. Kill the tray with Task Manager, then start it again. The log says `wm start: 2 pinned windows kept, 1 borders reset`. The pinned window is still on top and the sticky one is still skipped by a switch. Release all then takes both back.
- [ ] **Closed pinned window.** Pin a window and close it. Release all says `released 0 pinned windows`.
- [ ] **API.** `window.pin` with `{"kind":"top"}` toggles the focused window and answers `{"on":true}`, then `{"on":false}`. `{"kind":"sticky","on":true}` answers `{"on":true}` twice in a row. `{"kind":"side"}` answers error -32602. On an administrator window it answers error 3. `wm.release` answers `{"ok":true,"released":n}`. `state.get` shows `wm.focus_border` following the switch.
- [ ] **Hook timings.** With the focus border on and a pinned window, move focus around for 60 s while moving the pointer across the borders. A `wm stats` line appears every 30 s with `max` well under 1000 µs, `hook stats` `own max` and `avg` match a run with the border off, and crossings still remap. Turn the border off and unpin everything: no more `wm stats` lines come, because the hooks are gone.

## Pinned window closed

Set up first: turn on **Tell me when a pinned window closes** on the Windows page, and the debug log.

- [ ] **Off by default.** On a fresh config the switch is off. Pin Notepad and close it: no notification, and the log has no `a pinned window closed` line.
- [ ] **Win32 app.** Turn the switch on. Pin Notepad on top and close it. The tray shows "Pinned window closed" with "Notepad was pinned and has closed. Click to reopen". Click it: Notepad starts, and its new window is on top with the pin border within 15 s. The log says `reopen notepad: started, pinning its new window` and `pin Top: on`.
- [ ] **Sticky.** Make a browser window sticky and close it, then click the notification. The new browser window is sticky: a workspace switch skips it with reason `sticky`. A window that was both on top and sticky comes back as both.
- [ ] **Packaged app.** Pin Windows Terminal and close it. Click the notification: it starts through its AUMID and its window is pinned again.
- [ ] **No click.** Close a pinned window and let the notification go. Nothing starts. Seam never starts an app without the click.
- [ ] **Second close.** Pin Notepad and Paint, close Notepad, then Paint before clicking. The notification names Paint, and a click starts Paint only.
- [ ] **Nothing appears.** Pin a portable app's window, close it, then rename or delete its exe. Click the notification: nothing starts, the log says `reopen ...: not started (not installed)`, and there's no second notification. An app whose window takes longer than 15 s logs `no window within 15 s` and stays unpinned.
- [ ] **Release all doesn't count.** Pin two windows, click **Release pinned windows**, then close both. No notification.
- [ ] **Quit doesn't count.** Pin a window and quit Seam from the tray: no notification, and closing the window afterwards shows nothing either.
- [ ] **Close other windows doesn't count.** Pin Notepad on top (not sticky), and switch to a workspace without Notepad whose **Other windows** is Close. Notepad closes and no notification shows.
- [ ] **Update keeps it.** Pin a window, install an update, then close the window. The new tray shows the notification and the click reopens it.
- [ ] **Search.** Search for "pinned window closes": the row is found, and opening it scrolls the Windows page's row into view.

## Other window managers

- [ ] **komorebi.** Start komorebi. Within 30 s the log says `other window manager: komorebi`, the Zones and Windows pages show a note naming it. Drag a window with Shift held: no zones show. Press next zone and Shift+Win+Alt+Right: nothing moves and the log gives the reason. `zone.move`, `window.move` and `window.swap` answer error 3 with it. `state.get` shows `wm.other_wm` as `komorebi`.
- [ ] **Still working.** With komorebi running, crossings still remap, Line Up opens, a workspace switch runs, Ctrl+Shift+Alt+arrows still move focus, and pins still work.
- [ ] **Refit steps aside.** With **Keep windows in their zones** on and komorebi running, change the scaling of a screen. No `zone refit` line appears.
- [ ] **Stop it.** Quit komorebi. Within 30 s the note goes away and snapping works again. Repeat with GlazeWM.
- [ ] **Manual switch.** With no other window manager running, turn on **Another window manager handles my windows**. Snapping and window moves stop at once and the note shows. `state.get` shows `wm.manual_other_wm` true. Turn it off and they come back.

## Zone editor

- [ ] **Open.** On Zones, press **Edit layout** under the preview. The preview becomes the editor, with a toolbar under it: Split side by side, Split top and bottom, Merge with neighbour, Undo, Reset, Done. Press the **New layout** tile: it opens the editor too, on a single zone.
- [ ] **No layout yet.** On a screen set to None, open the editor. It starts as one zone covering the screen, and splitting it works.
- [ ] **Select.** Click a zone: it gets an amber outline and a faint amber fill. Tab to the preview, then use the arrow keys to move the selection from zone to zone. Tab again reaches every toolbar button, in order.
- [ ] **Split.** Select a zone and press **Split side by side**: it becomes two zones, with the old number kept on the first. Do the same with **Split top and bottom**. The zones renumber left subtree first.
- [ ] **Too small or too deep.** Keep splitting one zone. When its halves would be under 120 px the split buttons turn grey and a tooltip says the zone is too small to split further. Nothing crashes at any depth, and at 128 zones the tooltip says a layout can have 128 zones at most.
- [ ] **Drag a divider.** Drag a divider. The zones follow the pointer, a tag next to it shows the two widths in px, and the divider pulls to 1/4, 1/3, 1/2, 2/3 and 3/4 when it comes within 2% of them. It never goes below 10% or above 90%.
- [ ] **Merge.** Select one of two sibling zones and press **Merge with neighbour**: they become one. Select a zone whose neighbour is split into more zones: the button is grey and its tooltip says merging needs the zone next to it to be a single zone.
- [ ] **Undo.** Press Ctrl+Z after a split, a merge, a Reset and a divider drag. Each undoes exactly one step, and a drag is one step. The Undo button's tooltip names the last step, for example "Undo split (Ctrl+Z)". With focus anywhere on the page outside the editor, Ctrl+Z does nothing.
- [ ] **Reset.** Press **Reset**. The tree goes back to the template the layout started from, or to how it was when the editor opened for a custom one. It can be undone.
- [ ] **Done.** On a screen set to Columns, edit and press **Done**. The editor closes, a new "Custom N" tile is highlighted, the preview shows the tree, and `config.json` holds the tree in `custom_layouts` and `"template": "custom"`, its `custom` id and the tree for that screen. Shift-drag a window: it snaps to the new zones, with no restart.
- [ ] **Esc.** Edit, then press Esc with focus on a toolbar button, then again with focus on the preview. Both times the edits are thrown away with no dialog and `config.json` is unchanged.
- [ ] **Leaving with edits.** Edit, then press another page in the sidebar, another screen tab or another layout tile. One dialog asks "Discard layout changes?" with Discard and Keep editing. Keep editing leaves everything as it was, Discard goes where you were headed. Without any edits there is no dialog.
- [ ] **Only Done writes.** Watch `config.json` while editing. It doesn't change until Done.
- [ ] **Every screen.** Edit the layout of the portrait U3477 and the 1920x550 panel, which are the tricky shapes. Dividers, px widths and the saved layout follow the real screen size.
- [ ] **Layout changed while open.** Open the editor on screen 1 and make no edits. Drag the border of a window snapped on screen 1: when you let go the editor shows the new dividers, and an edit then Done builds on them. With an edit made first, the editor keeps your edits and Done saves them over the drag's layout.
- [ ] **Screens change.** With the editor open, unplug a screen. The editor closes without saving.

## Custom layouts

Start with no `custom_layouts` in `config.json`, and screens 1 and 4 set to Columns.

- [ ] **Old Custom layouts.** With a config from before this change where a screen has `"template": "custom"`, open Zones on that screen. The tiles are the templates, a selected **Changed** tile showing its zones, and **New layout**. **Save as layout** is beside **Save from windows**, and `custom_layouts` is still empty.
- [ ] **Create two.** Press **New layout**, split the zone side by side, press **Done**. A "Custom 1" tile appears, selected, and screen 1 uses it. Do the same with a top and bottom split: "Custom 2". `custom_layouts` has both.
- [ ] **Edit layout on a template.** On screen 4 with Columns, press **Edit layout**, drag a divider and press **Done**. A new "Custom 3" tile appears and screen 4 uses it. Pick Columns again: it is still the plain three columns.
- [ ] **Apply each to two screens.** Use **Used on...** to set Custom 1 to any screen and Custom 2 to any screen. Click Custom 1 on screen 1 and on screen 4, then Custom 2 on screen 2 and screen 3. Each screen's tile is highlighted, and Shift-dragging a window snaps to that layout on every one of them.
- [ ] **Picking moves the screen's windows.** On screen 1 with Grid, snap two terminal windows into the two left zones and leave Notepad loose on the right. Pick Columns: the two terminals each get a zone of their own (one goes to the first column, the other to the free column nearest it), Notepad takes the remaining column, no two windows share a zone, and a notification "Screen 1 has a new layout" says 3 windows moved. Click it within 8 seconds: Grid is back on the Zones page, both terminals are in their old zones and Notepad is back where it was. After 8 seconds a click does nothing.
- [ ] **All snapped, crowded.** On screen 2 with Grid, snap the two terminals into the top-left and bottom-left zones and Notepad into the top-right zone. Pick Columns, then Rows, then Main + stack: each time the log says "3 moved" (or 2 moved and 1 left for Rows), and no two windows ever end up in the same zone.
- [ ] **More windows than zones.** With four windows on screen 1, pick Rows: two windows get the two zones, snapped ones first, the other two stay where they are, and the notification says 2 left where they were.
- [ ] **Picking with zones off.** Turn zones off and pick a layout: it is saved, nothing moves and no notification shows. Pick None with zones on: the zones go and no notification shows, because no window moved. Pick a layout on a screen with no windows on it: no notification either.
- [ ] **Picking the same layout.** Click the tile that is already selected: nothing moves and no notification shows.
- [ ] **Edit one.** Open the **...** of Custom 1 and choose **Edit**. Split a zone and press **Done**. Screens 1 and 4 both get the new zones, and their entries in `config.json` have the new tree with `custom` still set. Esc instead of Done changes nothing.
- [ ] **Rename and duplicate.** **Rename** Custom 2 to "Desk work": the tile and the highlight on screens 2 and 3 follow. **Duplicate** it: "Desk work copy" appears with the same zones, and no screen uses it.
- [ ] **Delete one.** **Delete** "Desk work". The dialog says "Delete Desk work?" and "Screens using it keep their zones". Delete: the tile goes, screens 2 and 3 keep their zones and show **Changed**, and their entries have no `custom`.
- [ ] **Changed after a divider drag.** On screen 1 with Custom 1, drag the edge of a snapped window so its neighbour follows. The page shows **Changed** for screen 1, selected, with **Save as layout**, and screen 4 still has Custom 1's zones. **Save as layout** adds a new tile, which screen 1 then uses.
- [ ] **Edit layout on Changed.** On a Changed screen, **Edit layout** and **Done** change that screen alone: no new tile, and still Changed.
- [ ] **Many layouts.** Add layouts until there are a dozen. Under **Your layouts** the tiles wrap across the full width and push the page down, ending with **New layout**, and the preview above stays full width.
- [ ] **Save from windows, two columns.** On screen 1, put Notepad on the left half and Calculator on the right half with Win+Left and Win+Right. Press **Save from windows**. A new tile appears with two side-by-side zones split at the half, screen 1 uses it, and both windows snap into their zones. The API's `zones.from_windows` with `{"number":1}` does the same and answers `{ok, id}` with the new layout's id.
- [ ] **Save from windows, main and stack.** One window on the left two thirds, two stacked on the right third: the new layout is a main zone of two thirds and two stacked zones.
- [ ] **Save from windows, unsplittable.** Arrange four windows in a pinwheel around the middle of the screen, or let two overlap. **Save from windows** says "These windows don't line up into zones", and nothing changes.
- [ ] **Older Seam.** Open the config in an older build: screens with a library layout read as Custom with the same zones.

## Zones page arrangement and Used on

- [ ] **At 1160x780.** Open Zones at the default size. Screen tabs, then the preview across the full width, its caption with **Save from windows** and **Edit layout** on the right, then **Built in** with the seven templates in one row, then **Your layouts**. The preview is no taller than about 320 px, and zone numbers and px labels still show.
- [ ] **At the minimum size.** Shrink the window to 900x640. Nothing overlaps or is cut off: the preview narrows, the caption wraps beside the buttons, and the built-in tiles may wrap to a second row. Long names such as "Main + stack" are not cut short.
- [ ] **No layouts of my own.** With `custom_layouts` empty, **Your layouts** has only **New layout** and "Make your own with New layout, or Save from windows". No **Show all screens** link.
- [ ] **Keyboard.** Tab moves through the built-in tiles, then Your layouts, with a focus ring. Enter or Space picks one. The **...** on a tile opens its menu without picking the tile.
- [ ] **New layouts are for their screen.** On screen 1, **New layout**, split, **Done**. Its entry in `config.json` has `"screens"` with screen 1's device path. Screen 2's tab doesn't show it. Do the same with **Save from windows**, **Save as layout** and **Edit layout** on a template: each entry lists the screen it was made on.
- [ ] **Used on with two screens.** Open the **...** of that layout, **Used on...**. The dialog lists "Any screen" and a checkbox per screen, named as the tabs are, with screen 1 ticked. Tick screen 2 and **Save**: screens 1 and 2 show it, and 3 and 4 don't. Open it again and tick **Any screen**, **Save**: every tab shows it and the entry has no `screens`. **Cancel** changes nothing.
- [ ] **Not connected.** Tie a layout to screens 1 and 4, unplug screen 4, set it to screens 1 and 2 with **Used on...**. Plug screen 4 back in: the layout still shows on screen 4, because its device path was kept.
- [ ] **Show all screens.** On screen 2, press **Show all screens**: every layout shows, and those not for screen 2 say "For screen 1" under their name. The link now reads "Only screen 2". Switch tabs: it stays on. Close and reopen the panel: it is off again, and `config.json` has nothing new.
- [ ] **In use elsewhere still shows.** Give screen 3 a layout tied to screen 1 (pick it from Show all screens on screen 3), then turn Show all screens off. Screen 3's tab still shows that tile, selected, with "For screen 1" under it.
- [ ] **Old entries.** A `custom_layouts` entry from before this change, with no `screens`, shows on every tab.

## On-screen editor

Do each of these in both modes where it says so, on every screen of the test desk: the 125% screen, the 100% screen, and the portrait U3477.

- [ ] **Open, edit on screen (default).** On Zones, press **Edit layout**. A borderless window appears over the selected screen's work area (the taskbar stays visible). It is dimmed, shows each zone's number and width in px centred, and you can see windows behind it. The Seam window stays in front with its toolbar, and the editor has no taskbar button and doesn't show in Alt+Tab.
- [ ] **Real pixels, each scaling.** Put a 1 px-accurate reference on the screen (a ruler or a screenshot). With a half-and-half layout the width tag reads half the work area in pixels, and the divider sits at the middle of the work area at 125%, 100% and on the portrait screen.
- [ ] **Select and drag.** Click a zone on the screen: it gets the amber outline and fill, and the preview shows the same selection. Drag a divider: it snaps like the preview (quarters and thirds), the tag shows the two widths in real px, and the preview follows. Drag one in the preview: the screen follows.
- [ ] **Toolbar.** Split, Merge, Undo, Reset and Done in the Seam window change the on-screen zones at once. Clicking on the screen doesn't bring the screen window in front of the Seam window.
- [ ] **Esc and Ctrl+Z.** With focus in the Seam window, then after clicking a zone on the screen: Ctrl+Z undoes one step and Esc closes the editor without saving, both times.
- [ ] **Live view.** Turn off **Edit layouts on the screen**, then press Edit layout. The same window appears, but clicking anywhere on it reaches the app underneath (try a link in a browser, and a title bar), the pointer doesn't change over dividers, and nothing selects. Edit in the preview: the screen follows live.
- [ ] **Switching mode.** Turn the setting on and off while the editor is open. The window is replaced with the other kind. Edits aren't lost.
- [ ] **Another screen.** With the editor open, pick another screen tab. If there are unsaved edits one dialog asks first. The window then moves to that screen, drawn at that screen's size and scaling.
- [ ] **Closing.** Done, Esc, another page in the sidebar, closing the panel, and quitting from the tray each close the window. Restart the tray while editing: the window closes. Unplug a screen, or change a resolution, while editing: it closes and `config.json` doesn't change.
- [ ] **Only Done writes.** Watch `config.json` while editing in either mode. It changes only on Done.
- [ ] **Edges.** Look for any gap, blur or offset between the window edge and the work area at 125%. Note what you see.

## Re-fit after a display change (experimental)

Snap a few windows first: a normal one on screen 1, a spanning one across two zones, one on the 125% screen and a fixed-size one. Do each check with **Keep windows in their zones** on Zones turned on, then again with it off.

- [ ] **Off by default.** On a fresh `config.json` the switch is off. With the debug log on, changing resolution writes no `zone refit` line.
- [ ] **Change resolution.** With it on, change screen 1's resolution and change it back. About two seconds after the last change the snapped windows are back on their zones, and the log has one `zone refit: N found, N moved, N skipped` line. With it off nothing moves.
- [ ] **Change scaling.** Change screen 2 from 125% to 100% and back. Snapped windows return to their zones, with no jump after they settle.
- [ ] **Unplug and replug.** Unplug the U3477, wait, replug it. Windows that were on it come back to their zones. Windows Windows moved to another screen while it was away go to that screen's zones, and a zone that doesn't exist there leaves them alone.
- [ ] **Sleep and wake.** Sleep the PC and wake it with the setting on. Windows that moved while the screens woke are put back.
- [ ] **Restart the tray.** Snap a window, quit and start Seam, then change the resolution. The window is still re-fitted. Dragging it out first stops that.
- [ ] **Moved by hand.** Snap a window, drag it somewhere else and drop it outside every zone, then change the resolution. It stays where you put it. Do the same after resizing it by its edge, and after dragging it to the top edge so it maximizes.
- [ ] **Left alone.** A minimized window, a maximized one and Task Manager run as administrator don't move and no balloon appears.
- [ ] **During a drag.** Change the resolution while holding a window mid-drag with Shift held. Nothing moves until you let go, and the re-fit runs afterwards.
- [ ] **During Line Up.** Open Line Up and change the resolution. The re-fit waits until Line Up closes.
- [ ] **Restore size.** After a re-fit, drag a re-fitted window out of its zone. It still gets the size it had before it was first snapped.
- [ ] **Hook timing.** Note `hook stats` before and after a re-fit run. `own max` doesn't change.

## Workspaces

Use the 4-screen desk with Priority zones on screen 1.

- [ ] **Page.** Workspaces is in the sidebar with no "planned" note. With none saved on this desk it shows "No workspaces for <desk> yet" and a **Capture current windows** button.
- [ ] **Capture.** Open Windows Terminal (packaged), Notepad or another Win32 app, and Discord (Squirrel). Put them in zones and press **Capture current windows**. A dialog lists the windows with the name "Workspace 1" selected in its field. Keep the name and press **Save workspace**: the workspace is selected, with no name field open, and a notification says "Saved Workspace 1" with Undo. The table lists the three apps with the right screen and zone, the tray's own windows and the Seam window are not in it, and `config.json` holds the workspace under `desks[...].workspaces`.
- [ ] **Switch from closed.** Close all three apps and press **Switch now**. Each starts (Terminal and Discord through their AUMID), lands in its zone, and the card shows a green dot and "Active". `workspace.switched` has `launched` 3.
- [ ] **Two Firefox windows.** Capture two Firefox windows in different zones, close them, switch. Each lands in its own zone.
- [ ] **Maximized.** Capture a maximized window, switch. It comes back maximized on its screen, and un-maximizing gives its saved normal size.
- [ ] **Other windows.** Set **Leave**: nothing else changes. Set **Minimize**: other windows on this desk's screens minimize, and the Seam window doesn't. Set **Close** with an unsaved Notepad document: Notepad asks to save and nothing else is closed.
- [ ] **Unticked app.** Untick Launch on an app, close it, switch. It isn't started, and nothing is reported as an error.
- [ ] **Hung app.** Switch while an app is hung. Seam stays responsive, the other windows still land, and the log's hook timing line doesn't move.
- [ ] **Newer switch wins.** Switch to one workspace, then another straight away. The second one finishes and only its card is marked active.
- [ ] **Active after a restart.** Turn the debug log on, switch to a workspace, then quit Seam and start it again. Nothing moves, and the card shows "Active" again, or "Active, moved" if a window moved meanwhile. The log has `workspace in use at start: <id> (remembered)`, and `config.json` has `active_workspace` under the desk. With **Put apps in place when they open** on, an app of that workspace you open after the restart goes to its place, as intended. A last session restore offered at sign-in works as before.
- [ ] **Default.** On a workspace's "..." menu pick **Set as default**: its card shows "Default" in grey after the name, next to the Active dot when both apply, and the menu now says **Stop being the default**. `workspaces.list` has `default: true` for it only. Remove `active_workspace` from `config.json` with Seam stopped and start it: the default is active and the log says `(default)`. **Stop being the default** removes the word. A test client that isn't the panel gets error 4 from `workspace.set_default`, and an id not on this desk gets error 1.
- [ ] **Detected at start.** With no `active_workspace` and no default, arrange the windows so every running app of exactly one workspace is in place, and start Seam: that one is active, with `(detected)` in the log, and nothing moves. With two workspaces that both fit, or none, none is active and the log says `none detected`.
- [ ] **Desk change and delete.** Plug a screen in or out: the other desk's remembered workspace becomes active the same way. Delete the active and default workspace: nothing is active, no card says Default, and both ids are gone from `config.json`.
- [ ] **Active card.** In dark and in light mode, the card of the workspace in use shows a small filled green dot and "Active" in grey text right after its name, the same dot as "In place" in the editor, and its card looks like the others: no amber anywhere. Picking a card still gives it the raised fill and the stronger grey border, whether it's the active one or not. Move one of its windows: within a second it reads "Active, moved", and after **Put windows back** "Active" again. With no workspace in use (plug a screen in or out), no card shows it.
- [ ] **Hotkeys.** On Shortcuts, give each workspace a shortcut (Ctrl+Shift+Alt+1, +2). Both work with the Seam window closed, and the tray submenu shows them at the right.
- [ ] **Conflict.** Give two workspaces the same shortcut. The second shows the red keycaps and the conflict line, and `hotkey_errors` has `workspace:<id>`.
- [ ] **Capture shortcut.** Set one for **Capture current windows** and press it. A balloon says it saved, and clicking it opens Workspaces.
- [ ] **Tray submenu.** The tray menu has **Workspaces** with the workspaces of this desk and a check on the active one. On a desk with none it isn't there. Choose one, and it switches.
- [ ] **Edit.** Change an app's **Goes to** to another zone, to "full" and to "Keep where it is", then switch. Each does what it says. Change **Other windows** and **Start missing apps**: both stay after reopening the window.
- [ ] **Update from screen.** Move windows, press **Update from screen**. The table follows, and an app whose Launch box was off keeps it off.
- [ ] **Rename and delete.** The **...** menu's Rename opens the name field. Delete removes the workspace at once and Undo, within 8 s, brings it back.
- [ ] **Full path.** Hover an app's name in the table. A tooltip shows the full path of the program that will run.
- [ ] **Export and import.** Export a workspace on the home desk. On "Laptop only", import it: windows map by number or model, and any that match nothing say "Screen not connected" and stay where they are. A workspace with the same name gets " 2".
- [ ] **Import is untrusted.** After an import every Launch box is empty and **Start missing apps** is off. Edit the file so one rule's `exe` is `\\server\share\tool.exe` and another's is `C:\Windows\notepad.txt`, and set an `aumid` of `a b;c`. After import those three values are empty. Tick Launch and Start missing apps by hand and switch: nothing starts for them.
- [ ] **Network path refused.** In `config.json`, give a rule of a saved workspace the `exe` `\\server\share\tool.exe` (no `aumid`) and switch with that app closed. Nothing runs, and `workspace.switched` lists it in `skipped` with the reason `refused`.
- [ ] **Only drive-letter programs.** In `config.json`, try these `exe` values on a rule with no `aumid`, one at a time, with the app closed, and switch: `/\server\share\x.exe`, `\/server\share\x.exe`, `C:/Tools/x.exe`, `cmd.exe`, `..\x.exe`, `C:x.exe`, `\\?\C:\Tools\x.exe`. Each is refused (`skipped` says `refused`) and nothing runs. A real `C:\...\x.exe` starts. An `.exe` on a mapped network drive (for example `Z:\x.exe`) is refused too.
- [ ] **Import can't arm Other windows.** Export a workspace set to **Close**, import it: **Other windows** reads **Leave**.
- [ ] **Nothing matched.** Set **Close** (or **Minimize**) on a workspace whose apps are all closed and none ticked to launch, then switch. No window is closed or minimized, and `skipped` has "Other windows" with `nothing matched`.
- [ ] **Late windows are left alone.** With **Close**, switch to a workspace that starts an app with a splash screen or an updater window (Discord). The app's main window stays open when it appears after the splash, and the app's own dialogs aren't closed.
- [ ] **Switch while launching.** Switch to a workspace that starts a slow app, then pick another workspace holding the same app within a few seconds. The app is started once, and the second switch places its window.
- [ ] **Already in place.** Switch twice in a row. The second time `skipped` is empty and `placed` counts every window.
- [ ] **Re-fit after a switch.** With **Keep windows in their zones** on, snap a window to zone 2, switch to a workspace that puts it in zone 3, then change the scaling. The window stays in zone 3.
- [ ] **Wild rect.** Give a rule `"target": {"rect": [1e9, 1e9, 1e9, 1e9]}` and switch. The window ends up on screen at a sane size.
- [ ] **No leaked menu.** Open the tray menu 50 times on a desk with no workspaces. The tray's USER object count in Task Manager doesn't climb.
- [ ] **Steam.** A rule whose `exe` is under `steamapps\` is never started, and is skipped with `steam game`.
- [ ] **Desk change.** Unplug to "Laptop only". That desk has its own workspaces and shortcuts, and the old shortcuts stop working. Plug back in and they return.
- [ ] **API.** With a test client, `workspaces.list` returns the workspaces, `workspace.switch` with `{"name":"coding"}` (any case) starts a switch and a subscribed client gets `workspace.switched`, and an unknown name gets error 1. `workspace.capture` with `{"name":"From API"}` returns an id, and with `into` overwrites that workspace.
- [ ] **Reorder.** With three workspaces, drag the third one by its grip (shown on hover and when focused) onto the first: it is first, the others follow, and a notification says "Moved <name> to 1" with Undo, which puts it back. Dropping on **New empty workspace** puts it last. Alt+Up and Alt+Down on a focused item move it one place, and the focus stays with it. A hint under the list says "Drag to change the order..." with two or more workspaces, and not with one.
- [ ] **Order is the numbering.** After the reorder, **Add window to workspace 2** (or `workspace.add_window` with `number` 2) hits the workspace that is now second, the tray's Workspaces menu lists them in the new order, and each workspace's own shortcut still switches to it. `config.json` keeps any key a workspace has that Seam doesn't know.
- [ ] **Turn off this app.** On a row's **...** menu pick **Turn off this app**: its name goes grey, its line reads "<exe>, off", **Now** says "Off" with a filled grey dot, its icon leaves the workspace's item in the list, and a notification "Turned off <app> in <workspace>" offers Undo. Switch with the app closed: it isn't started. Open it somewhere else and switch: it isn't moved, **Put windows back** doesn't count it as moved, and with **Other windows** on Minimize it isn't minimized. **Update from screen** and **Add window to workspace** update its place and leave it off (the add notice says "It's off, so a switch leaves it alone"). **Turn on this app** brings it back. On a shared row it turns every window off or on.
- [ ] **Next and previous workspace.** With 3 workspaces, set **Switch to next workspace** and **Switch to previous workspace** on Shortcuts. Pressing next goes 1, 2, 3, 1. Previous from 1 goes to 3. Three quick presses of next end on the third whatever is in use at the first press. With none in use, next goes to the first and previous to the last. With one workspace, in use, the key shows a notification "This desk has only one workspace"; on a desk with none, "This desk has no workspaces". Other windows is honoured as for a pick in the tray.
- [ ] **Move window to next workspace.** With 3 workspaces and the first in use, focus an app that has a row in it and press **Move window to next workspace**: the second has a new row for it, the first no longer has one, and a notification "Moved to <name>" offers Undo, which puts both back within 8 seconds. Previous from the first goes to the third. A window with no row in the workspace in use is only added. With one workspace the key shows "This desk has only one workspace".
- [ ] **Switch label.** After a switch the workspace's name shows with "2 of 5" under it on each screen it has apps for, and not on a screen it doesn't touch (a workspace with rows on one of two screens labels only that one). It closes by itself after about a second and doesn't take focus: type into a window while it shows. Clicking it clicks the window below. It isn't shown when Seam is paused, with a game or full-screen app in front, for Snap back, or with **Show the workspace name when I switch** off. A workspace with only off rows, or rows on screens that aren't connected, labels the screen under the pointer. On a 150 % screen it is 1.5 times larger. A second switch replaces it at once.
- [ ] **Step shortcuts clash like the rest.** On Shortcuts, give **Switch to next workspace** the same keys as **Switch back to the previous workspace**: the row says "Also used by Switch back to the previous workspace" and the keys are not kept. Do the same for the other three new rows. During a switch to the next workspace, press **Move window to next workspace**: the row leaves the workspace being switched to and goes to the one after it.
- [ ] **Windows already open.** In "When you switch to <name>", **Windows already open** reads **Move back**. Move one app off its zone and close another, set **Leave where they are** and switch: only the closed one starts and lands in its zone, the moved one stays where it is. **Put windows back** moves both. Set it back to **Move back** and switch: both land. The setting needs no Undo.
- [ ] **Screen not connected.** Save a workspace with an app on screen 2, unplug screen 2 (or use the Laptop only desk with a copied workspace), switch with the app open: it stays where it is, the tray says "Switched to <name>. 1 app had a problem" with "<app> stayed where it is, because its screen isn't connected", and `workspace.switched` has `screen not connected` in `skipped`. Click the notice: Workspaces opens on that workspace. Switch from the Seam window instead: the tray shows nothing and the window shows the same words in a notice of its own, whichever way it switched (the list, **Open alongside**, the command bar, or Undo of a switch).
- [ ] **A switch says what went wrong.** Rename an app's exe and switch: the notice says "Switched to <name>. 1 app had a problem" and "<app> isn't installed, or Seam can't find it. Click to see them", the app's row says "<exe>, isn't installed, or Seam can't find it" after its meta, and the workspace's page has a note "1 app had a problem the last time you switched" with **Switch again**. Click the notice: Workspaces opens on that workspace. **Switch again** removes the note. Switch again once the exe is back: no note, and no notice. A switch with everything fine shows nothing. An app that takes over 15 seconds to show a window says "didn't show a window within 15 seconds". An app running as administrator says "runs as administrator, so Seam can't move it". Switch from the Seam window: the tray stays quiet, and the window's own notice has Undo and the same words. With 3 problems, the notice names two and says "and 1 more". Seam restarted: the note and the row words are gone.
- [ ] **Stop a switch.** Switch to a workspace of 5 apps that start slowly. After 2 seconds a balloon says "Switching to <name>" and "Starting 5 apps. Press Esc or click here to stop". Press Esc after the second app has started: no more apps start, the first two stay placed, and with **Other windows** on Close nothing is closed. The balloon is replaced by "Stopped switching to <name>" and "3 apps weren't started". Start the same switch and click the balloon instead: the same. From the Seam window: the notice has **Cancel switch**, and after a cancel the switch notice keeps its Undo. Press Esc in Notepad during a switch: Notepad still gets it. Press Esc with no switch running: nothing happens. Esc with Ctrl held doesn't stop a switch. With **Step aside for games and full-screen apps** on and a game in front, Esc doesn't stop a switch. A switch that starts nothing, or ends in under 2 seconds, shows no balloon. `workspace.cancel` answers `{"cancelled":true}` while apps start and `{"cancelled":false}` otherwise; an assistant may call it. Close or Minimize this workspace works right after a cancel. From the Seam window the Undo notice appears when the switch ends, so after **Cancel switch** it comes a moment later.

### Screen setups

- [ ] **Copy to a new desk.** On a 2-screen desk with workspaces, connect a different 2-screen set (or swap one monitor). Workspaces shows "This desk has no workspaces yet. <desk> has 3 on the same number of screens" and **Copy workspaces from <desk>**, above the empty state. Copy: the first copied workspace is selected, the note goes, and a notification says "Copied 3 workspaces from <desk>" and "Each screen's apps went to the screen in the same place". The left screen's apps are on the new left screen and the main screen's on the new main screen. Undo, within 8 s, removes them and the note is back.
- [ ] **Two candidate desks.** With two other desks that have workspaces and 2 screens, the note says "2 other desks have workspaces on the same number of screens" and **Copy workspaces from...** opens a menu with each desk's name and "3 workspaces, last here <date>". Picking one copies from it.
- [ ] **Not offered.** On a desk that has a workspace, or whose screens differ in number from every other desk's, no note shows. Nothing is in use, default or signed-in on the new desk after a copy, and the source desk is unchanged.
- [ ] **A replaced screen.** On a desk with workspaces, zones and a wallpaper, swap one monitor for another. A notice says "Screen replaced" and "Your setup is saved with <desk>. Click to use it here", with no "New screen setup" notice. Overview, Displays, Zones and Workspaces have a note, "<old> was replaced by <new>. Your setup is saved with <desk>", with **Use my setup here** and **Start fresh**, and the empty state on Workspaces says "Your other workspaces are still saved with <desk>". At the smallest window size the buttons wrap and the text isn't cut. Click **Use my setup here**: no window moves, also with smart tiling on for the old desk, and the notification says "Your setup is on this desk now" and "Line up the new screen next". The new screen has the old one's zones, wallpaper and apps. Undo within 8 s: the desk is empty and the note is back. Do the same from the notice.
- [ ] **A removed and an added screen.** Unplug a screen for the first time: the notice says "Screen removed", and the note says "<screen> isn't connected". Use the setup: Workspaces says this desk uses the workspaces of the other. Start a stream that adds a virtual screen: the note says "<screen> is new here", with no "Screen removed" or "Screen replaced" notice.
- [ ] **Undo with other screens.** Use the setup, then plug the screen back in and click Undo within 8 s. The desk that is connected now keeps everything, and the other one is empty in `config.json`. Click a "Screen removed" notice after plugging the screen back in: it says "Other screens are connected now" and nothing changes.
- [ ] **Start fresh.** The note goes from all four pages, and Workspaces shows the note with **Copy workspaces from** instead. Restart Seam: the note is back while the desk is still empty.
- [ ] **Use another desk's workspaces.** On a desk with none, the note has **Copy workspaces from <desk>** and **Use the workspaces of <desk>**, and the caption "Using them keeps both desks in step. Copying makes a separate set". At the smallest window size the buttons wrap and the text isn't cut. Click the second: the list fills, no window moves, and a notification says "Using the workspaces of <desk>" and "Each desk keeps its own window places". Undo within 8 s leaves this desk with none and the other desk's workspaces in `config.json` as they were, with no `row_id`.
- [ ] **Both desks in step.** While using them, the page starts with "This desk uses the workspaces of <desk>..." and **Stop following**. Add an app, turn one off, rename a workspace and move a window to another zone. Connect the other desk: the app, the off row and the name are there, the window's place is as it was there, and the page says "Also used by <desk>". Add an app there and go back: it is here, on the screen in the same place, and the window you moved is where you put it. Nothing starts or moves on either change of desk.
- [ ] **Delete on a desk that uses another's.** Delete a workspace, then Undo within 8 s. Both desks have it again in `config.json`, each with the places it had. Do the same with a row, and with **Save windows to the active workspace** and a click on its notice.
- [ ] **Stop following.** Click it: the notification says "This desk now has its own workspaces", and the note goes. Undo: the note is back. Stop again and rename a workspace: the other desk keeps the old name.
- [ ] **Forget the other desk.** Forget the desk whose workspaces this one uses: the note goes and the workspaces stay. Undo: the note is back.
- [ ] **Offer to restore after screens change.** Turn it on in **All workspaces** (off by default), switch to a workspace, then unplug and replug a screen: a notice says "Screens changed" and "Restore <name>? Click to restore". Click it: the windows go back, and windows outside the workspace aren't touched. Ignore the notice and nothing happens.
- [ ] **Put windows back when screens return.** On by default in **All workspaces**. Switch to a workspace, then start and end a remote desktop or streaming session that swaps the screens for a virtual one: when the screens are back, the workspace's windows go back where they were, with no notice, and other windows aren't touched. Turn it off and repeat: the windows stay where Windows left them.
- [ ] **Nothing moved, nothing offered.** With the offer on and every window in place, unplug and replug a screen that holds no workspace window, or sleep and wake the PC: no notice. Turn the offer off: no notice even when a window moved.
- [ ] **With Keep windows in their zones.** With both on, a window that re-fit already put back doesn't trigger the offer, and one it couldn't put back does. A switch started during the wait stops the re-fit until it ends.
- [ ] **Wake.** With the offer on, move a workspace window, sleep and wake the PC: the notice asks.

### Only real app windows

Turn the debug log on. Each check captures, then reads the table and the log. A skipped window shows as `capture skipped <class> <exe>: <reason>`, and the capture line ends with a count per reason. Hidden and cloaked windows are only counted.

- [ ] **Busy desk.** With everything below open, capture. The table has only apps with a taskbar button, and the log's `workspace capture: N windows in X ms` is under 100 ms with about 30 windows open.
- [ ] **Discord overlay.** Start a game with Discord's overlay on and capture. Discord's main window is in the table, the overlay isn't (`no activate` or `transparent`).
- [ ] **NVIDIA or AMD overlay.** With GeForce Experience / the NVIDIA app or AMD Software running, capture. Their overlay and helper windows aren't in the table.
- [ ] **Xbox Game Bar.** Open Game Bar with Win+G, close it, capture. Nothing from `gamebar.exe` is in the table (`system`, or `cloaked`).
- [ ] **Tray app.** Close Spotify to the tray and capture: it isn't in the table (`hidden`). Show it again and capture: it is.
- [ ] **File Explorer.** Open two folders and capture. Both folder windows are in the table. The taskbar, the desktop and the tray overflow aren't (`shell`).
- [ ] **Dialogs and tool windows.** Open Notepad's Save as dialog and capture. Notepad is in the table and the dialog isn't (`owned`). A palette or tool window of an app isn't either (`tool window`).
- [ ] **Tiny and parked windows.** The log lists some helpers as `too small` or `off screen`, and none of them is in the table.
- [ ] **Input host.** Open the touch keyboard or emoji panel (Win+.), capture. `textinputhost.exe` isn't in the table.
- [ ] **Never include.** Add `notepad.exe` to the zones' exclude list in `config.json`. Capture with Notepad open: it isn't in the table, and the log says `never include`.
- [ ] **Pins still work.** Pin a Notepad window on top, then pin File Explorer. Both pin. A dialog or the taskbar can't be pinned.

### Window state

- [ ] **Gate A, all states.** Minimize two windows, maximize one, put a browser in full screen with F11 and leave one window normal, with focus on the normal one. Capture. In `config.json` the rules have `"shown"` `minimized` (twice), `maximized`, `fullscreen` and `normal`, a `"z"` from 0 up, and `"focused": true` on the one window that had focus. Rearrange everything: restore, un-maximize, leave full screen, move and restack. Switch back. The two windows are minimized again, and restoring them puts each in its zone. The maximized one is maximized on its screen, the browser is full screen again, the stacking is as it was, and focus is on the window that had it.
- [ ] **Minimized stays minimized.** Capture a workspace with a minimized window, restore that window and move it, switch. It's minimized again without showing on screen first, and restores into its zone.
- [ ] **Minimized on another screen.** Capture a minimized window whose zone is on screen 2, move it to screen 1 and minimize it, switch, restore it. It opens in its zone on screen 2.
- [ ] **Full screen lost its frame.** Capture a browser in F11 full screen, press F11 again so it has its title bar back, switch. It isn't forced into full screen, and `skipped` has it with `not full screen`.
- [ ] **PowerPoint slideshow.** If PowerPoint is installed, capture a running slideshow on screen 2, move it, switch. It goes back over the whole of screen 2.
- [ ] **Gate A, no-op switch.** Switch to the active workspace twice. The second time the log says `<name>: switched in X ms, plan Y ms, 0 moves, N already in place` with X under 30, nothing flickers, and `placed` still counts every window.
- [ ] **Two windows moved.** With every app running, move two windows out of place and switch. The log's switch line has `2 moves` and is under 300 ms.
- [ ] **Across a DPI change.** Move a window that belongs on the 100 % screen to the 150 % one, switch. It lands exactly in its zone, after one short pause only.
- [ ] **Focus without the hotkey.** Switch from the tray menu and from the API. The focused window from the capture gets the focus, and the log doesn't say `Windows kept the focus where it was`.
- [ ] **Old workspaces.** With a `config.json` from before this version, which has `"state": "max"` targets and no `shown`, switch: maximized windows come back maximized and nothing else changes. `config.json` isn't rewritten until something else is saved, and then those rules have `"shown": "maximized"`.
- [ ] **Administrator window.** Capture with an app running as administrator. A switch skips it with `elevated` and never changes its state or its stacking.
- [ ] **Gate A, hook.** During all of the above, the log's hook timing lines are the same as before.

### Editing a workspace

Each change below saves at once, with no Save button, and shows a notification with **Undo** for 8 s. Undo puts the workspace back as it was before that change. Check `config.json` after each one.

- [ ] **Goes to.** Pick "Screen 2, zone 1" for an app: the notice says "<app> goes to Screen 2, zone 1" and a switch puts it there. "Screen 1, full" maximizes it on screen 1. "Keep where it is" leaves it alone on a switch. The list has every zone of every screen, a "full" entry per screen, "Keep where it is" and "Where it is now".
- [ ] **Where it is now.** With the app open, move its window to another zone and pick **Where it is now**. The row says the new zone, and Undo gives the old one back. With the app closed it says "Where <app> goes stays as it was" and "That app isn't open, so where it goes stays as it was".
- [ ] **Show as.** Open a row with a click on its name. Pick Minimized, switch: the window is minimized and restores into its place. Maximized sets Goes to "Screen N, full". Normal from Maximized puts the window back at the size it had before it was maximized.
- [ ] **Launch.** Untick an app: it doesn't start on a switch with it closed. Tick it again.
- [ ] **Reorder by drag.** Drag a row by its grip below the next one. The notice says "Moved <app> to place 2", and `windows` in `config.json` is in the new order.
- [ ] **Reorder by keyboard.** Tab to a row, press Alt+Down then Alt+Up. The row moves each time, the focus ring stays on it, and Alt+Up on the first row or Alt+Down on the last does nothing.
- [ ] **Remove.** "..." on a row, **Remove**. It's gone at once, and Undo brings it back in the same place.
- [ ] **Names and window titles.** Open two windows of one browser that isn't Chrome, such as Helium, and save both. The rows are named by the app's own name (Helium), not "Chrome", and the second line is "chrome.exe, <window title>". Hover a row: the tooltip has the full window title, then the path. A row of several windows says "chrome.exe, 2 windows", and a row for a folder or links keeps its own second line. Where an exe has no name of its own, the row is named from its file name as before, and **Update from screen** and the notices use the same names.
- [ ] **Show window.** On a row whose app has a window, **...**, **Show window**: the window comes to the front, and a minimized one is restored first. The item is missing on a row that is hidden, not running or off, and on a row of several windows. With the window closed in between, the notice says "That window isn't open".
- [ ] **Remove apps that aren't open.** Save a workspace with three apps, close two of them, and wait for **Now** to say "Not running". The workspace's **...** has **Remove apps that aren't open**; it isn't there when every app is open. Choose it: both rows go in one step and the notice says "Removed 2 apps that weren't open". **Undo** puts both back in their places with one click. A row that runs with no window ("Hidden") goes too, and a row that is off stays.
- [ ] **Rename and switches.** Rename, the shortcut on Shortcuts, **Start missing apps** and **Other windows** still save, without a notice.
- [ ] **Refused.** With the tray stopped, change anything: "Seam isn't running" shows and nothing changes. In `config.json`, give a rule a zone the screen's layout doesn't have, then rename the workspace: that still saves, and the rule keeps its zone.
- [ ] **Not the panel.** A test client that isn't the panel gets error 4 from `workspace.update`.
- [ ] **Where it is now stamps.** With **Put apps in place when they open** off, add an app with **Add an app** to the workspace in use, open it by hand, put it where you want it and pick **Where it is now** on its row. Drag it away: its row shows "Moved" within a second and the log has `workspace <id>: drifted`, without a switch first.
- [ ] **Narrow panel.** At the panel's default size (1160 by 780, on a panel with no window open before) and at its least width (900), with a workspace whose apps have long names and places, every row shows the grip, icon, name, Now, Goes to, Launch and the "..." at the right, with nothing cut off. Long names, places and Now words end in "..." and hovering shows them in full. At the default size, "Visual Studio Code", "Running in background" and "Screen 2, zone 1" show in full with no "...". Widen the window: the name, Now and Goes to columns all grow, the name and Goes to about twice as fast as Now, until "Running in background" and the places show in full. The column heads stay over their columns as the window narrows and widens. The detail header keeps **Update from screen**, **Switch now** and its "...", with a long name ending in "...". A card with a long name, "Default" and "Active, moved" ends the name in "..." and keeps both words.
- [ ] **Reorder with windows open.** Turn the debug log on, switch to the workspace so its apps are placed, then drag the first row below the second. The log has `workspace rows changed: 2 stamps moved, 0 cleared`. Turn **Put apps in place when they open** on, close the app that is now first and open it again: it goes to its own place, not the other app's. Remove a row whose app is running: the log has `1 cleared`, and dragging that app's window no longer marks the workspace as drifted. Rename the workspace: no `workspace rows changed` line.

### Show every window
- [ ] **Off by default.** Minimize one app, capture, then restore it and switch to the workspace: the app stays minimized, and its row reads In place.
- [ ] **Switch on.** Turn on **Show every window** for it, and it survives reopening the panel. Minimize the app, and the row reads Moved. Snap back restores it onto its place, or maximized for a row with no zone, and it may take the focus.
- [ ] **Auto-apply.** With **Put apps in place when they open** on, switch with the app closed and **Start missing apps** on: it opens in its place, not minimized.
- [ ] **Turn it off again.** The row returns to In place while the app is minimized.

### Zones in a workspace

Use the 4-screen desk. Screen 1 is Priority, screen 2 Columns, and the library has "Custom 1".

- [ ] **Section.** A workspace's **Zones** row, under **Add an app**, is closed and says "Every screen keeps its layout" for a workspace from before this change. Click it, or Tab to it and press Enter: one row per screen, named as on the Zones tabs ("1  U2720Q"), each with a thumbnail and **Keep as is**. The menu lists Keep as is, No zones, the six built-in layouts, then "Custom 1".
- [ ] **Capture records the layouts.** Capture. The new workspace's `zones` in `config.json` has all four screens: Priority on 1, Columns on 2, and `{"template": "none", "tree": "leaf"}` on the screens with no zones. **Update from screen** after changing screen 2 to Rows records Rows, and **Save windows to the active workspace** does the same.
- [ ] **Two workspaces, two layouts.** Workspace A: screen 1 Priority, screen 2 Columns, with an app in zone 3 of each. Workspace B: screen 1 Grid, screen 2 "Custom 1", with apps in zone 4 of screen 1 and zone 2 of screen 2. Switch to B: both screens change layout before the apps move, the Zones page shows Grid and Custom 1, and each app lands in its zone of the new layout. Switch to A: the layouts and apps go back. A Shift-drag after each switch shows the new zones.
- [ ] **Missing zone.** Give an app zone 4 on a screen, set that screen to Rows in the workspace (two zones), and switch. The app fills the screen's work area, not maximized.
- [ ] **Keep as is.** Set screen 3 to **Keep as is** in workspace B, change screen 3 by hand on the Zones page, then switch to B. Screen 3 keeps the layout you gave it.
- [ ] **No zones.** Set screen 4 to **No zones** and switch: screen 4 has no zones on the Zones page, and the entry is in `config.json`.
- [ ] **Library layout edited.** With workspace B using "Custom 1" on screen 2, edit "Custom 1" on the Zones page and press Done. Workspace B's thumbnail for screen 2 shows the new tree, and its `zones` entry has the new tree with the same `custom` id. Delete "Custom 1": the entry keeps its tree, has no `custom`, and the menu shows "Custom".
- [ ] **Disconnected screen.** In `config.json`, add a `zones` entry to a workspace under a device path that isn't connected. The section shows it greyed, named by its model, with "Not connected" and **Remove**. A switch leaves the connected screens' other entries alone and nothing fails. **Remove** takes it out, and Undo puts it back.
- [ ] **Snap back restores a layout.** Switch to workspace B, then change screen 1 to Columns on the Zones page. The editor shows screen 1 "Moved" and **Put windows back** appears. Press it: screen 1 is Grid again, its apps go back into its zones, and "Moved" goes away.
- [ ] **Open alongside.** Use **Open alongside** for A: the layouts change as with **Switch now**, and other windows stay.
- [ ] **Last session.** Restore a last session after changing a layout by hand: no layout changes.
- [ ] **Zones off, other window manager.** Turn zones off and switch: the layouts are saved (the Zones page shows them), and the windows move as before. The same with **Another window manager handles the windows** on.
- [ ] **Undo.** Each pick in the Zones section shows "Screen 2 gets Columns" (or "keeps its layout", "gets no zones") with Undo, and Undo puts the entry back.
- [ ] **Import.** Export workspace B and import it on "Laptop only": the layouts are mapped to the screens found by number and model, an entry for a screen with no match is gone, and no entry has a `custom` id.
- [ ] **API.** `workspaces.list` has `zones` for each workspace, `{}` for one with none.

### Adding an app

- [ ] **Open now.** **Add an app** opens a popover with a search field and the tabs **Open now** and **Installed**. Open now lists the app windows with a taskbar button, one per window, with each window's title under the app's name, and nothing from Seam. Click one: the popover closes, the app is the last row with "Keep where it is" and Launch ticked, and "Added <app>" has Undo.
- [ ] **Installed.** The Installed tab lists the Start menu's apps by name with their icons, and no services, uninstallers or links. Search "note": only matching apps stay. Search for something that isn't there: "Nothing matches ...".
- [ ] **A Store app.** Add Calculator from Installed with it closed. The row says "Packaged app". Switch: Calculator starts through its AUMID and isn't listed as `refused`.
- [ ] **Already there.** An app that's already a row shows "In this workspace" in both tabs. Clicking it adds a second row, for a second window of that app.
- [ ] **Never include.** "..." on a row, **Never include this app**. The row goes, its exe is under **Left alone** on the Windows page and in `zones.exclude`, and a capture leaves it out. Undo brings the row back and takes it off the list. Under **Left alone** on the Windows page, **Remove** takes an app off the list with Undo. A Store app added from Installed has no Never include until a capture or Where it is now fills in its exe.

### Launch stages

Turn the debug log on. Close every app of a test workspace, with **Start missing apps** on and every app ticked.

- [ ] **Everything at once.** With no delay and nothing waiting, switch. Every app starts straight away, the log has one `stage 1 of 1` line, and each `<app> showed after X ms` line comes as its window appears, so the first windows are placed before the slowest app is up.
- [ ] **Delays.** Give the second app a 5 s delay (the row says "5 s after its stage starts") and switch. It starts about 5 s after the first. The slider shows "0 s" and "30 s" at its ends and moves in half seconds.
- [ ] **Wait for a window.** Tick **Wait for this app's window before opening the next** on the first app: a line with "then wait" shows under it. Switch: the apps below start only once its window is up, and the log has `stage 1 of 2` and `stage 2 of 2` with their times.
- [ ] **Took too long.** Make the waiting app one that doesn't open a window (a tray-only app) or that is slow, and switch. After 15 s the next stage starts anyway, the log's stage line ends with `too long: <app>`, and `workspace.switched` lists it in `skipped` as "Took too long to open".
- [ ] **Already running.** Leave one waiting app with a delay running and switch. It's placed at once, before anything starts, with no delay and no wait.
- [ ] **Start minimized.** Set an app to Show as Minimized, close it, switch. It starts and ends up minimized, and restores into its place.
- [ ] **Event-driven.** During a switch the log has no gap of a second between a window showing and its `showed after` line. With nothing waiting, the wm thread's stats lines show no extra events.
- [ ] **Newer switch.** Switch to a workspace with a 10 s delay, then to another within 2 s. The delayed app doesn't start.

### Update from screen keeps your edits

- [ ] **Merge.** Set a delay and a wait on two apps, reorder them and add an app from Installed that isn't running. Move the running windows and choose **Update from screen**. The running rows take their new places and keep their delays, waits, Launch ticks and order. The app that isn't running is still there. A window that wasn't in the workspace is added at the end.
- [ ] **Nothing deleted.** Close every app and choose Update from screen. Every row is still there.

### Capture review

- [ ] **Starts unticked.** Open Task Manager, an installer (or any exe with setup in its name), and two Notepad windows with the same title, plus a few ordinary apps. Press **Capture current windows**. A 600 px dialog lists the windows by screen, with a progress bar until the list shows. Each window reads "Chrome: <title>" with the app's name as the workspace table spells it, not the exe's stem. Task Manager and the installer are unticked with ", usually open only for a moment", an app running as administrator with ", runs as administrator, so a switch can't move it", and the second Notepad with ", same as the one above". The first Notepad is ticked. Under the list it says "N of M windows ticked".
- [ ] **Save only what is ticked.** Untick one more window, change the name and press **Save workspace**. The new workspace holds only the ticked windows, is selected with no name field open, and "Saved <name>" offers Undo: Undo deletes it.
- [ ] **Move a window, save.** With the dialog open, move a ticked window and save: the row holds where the window was when the dialog opened. Update from screen afterwards fixes it.
- [ ] **Disabled save.** Untick every window: **Save workspace** is disabled, with the tooltip "Tick a window to save it". Clear the name: it is disabled, "Give the workspace a name".
- [ ] **Expired.** Leave the dialog open for more than 2 minutes and press **Save workspace**: the body says "The windows changed. Capture again" and the button reads **Capture again**, which reads the windows again.
- [ ] **Nothing else changed.** The capture shortcut, **Save windows to the active workspace** and the first-run setup's capture still save every window with no list.
- [ ] **Nothing to capture.** With no window open that a capture takes, the dialog doesn't stay: a notice says why.

### Update from screen with apps that aren't open

- [ ] **The list.** Close 2 apps of a workspace of 4 and choose **Update from screen**. A dialog says "2 of its windows aren't open. Choose what happens to each" and lists both with their icon, the app's name, the screen and the window's title ("Another window" when it has none), and a Keep, Turn off, Remove control set to the default on Workspaces › All workspaces (**Apps that aren't open**, Keep until changed). With 1 window closed it says "1 of its windows isn't open".
- [ ] **A running app starts at Keep.** Save a workspace with two windows of Chrome, minimize or hide one so it isn't found, and set **Apps that aren't open** to Remove. Choose **Update from screen**: the missing Chrome window is listed with its title and starts at **Keep**, while a row of a closed app starts at **Remove**.
- [ ] **Turn off and Remove.** Pick Turn off for one and Remove for the other, then **Update <name>**. One row stays, off (grey, "off"), the other is gone, and the notification says "Updated <name> from the screen. Turned off 1 app and removed 1". Undo brings both back, the off one as it was before.
- [ ] **Saved as the list opened.** Choose **Update from screen** and, with the dialog (or none) open, move a window before pressing **Update <name>**: the row keeps where the window was when the dialog opened. The list is good for 2 minutes; after that the notice says "The windows changed. Update again".
- [ ] **Every app open: no dialog.** With every app open, **Update from screen** saves at once with Undo.
- [ ] **Every app closed: no dialog, no change.** Close every app of the workspace and choose it: no dialog opens and every row stays, on.
- [ ] **The default.** Set **Apps that aren't open** to Remove: the dialog starts both rows at Remove. Set Turn off and Keep and check the same. An update from anywhere but the Seam window (a `workspace.capture` call with `into` and no token, made from the API's own Seam client, not the Seam window's connection) applies the default with no list, the Seam window shows nothing, and the tray's balloon says "Removed 2 apps that weren't open. Click to undo" or "Turned off 2 apps that weren't open. Click to undo".
- [ ] **Old config.** Put `"workspaces_update_removes_closed": true` in `config.json` with no `workspaces_update_closed`: the row reads Remove. Choosing Turn off writes `"workspaces_update_closed": "turn_off"` and the old flag as false.
- [ ] **Quick save.** The **Save windows to the active workspace** shortcut never removes or turns off a row, whatever the default.

### Apps that aren't open

- [ ] **Keep leaves a closed app.** With **Apps that aren't open** at Keep, close one app of a workspace, choose **Update from screen** and press **Update <name>** in the dialog, which starts at Keep: its row stays, not running. In the checks below, press **Update <name>** whenever the dialog opens.
- [ ] **Remove removes it, Undo restores it.** Set **Apps that aren't open** to Remove on Workspaces and leave it. Close the middle app of three and choose **Update from screen**. Its row goes, the others keep their order and details, and a notification says "Removed 1 app that wasn't open. Click to undo". Click it within 8 seconds: the row is back in the same position with its delay, wait, place and zone.
- [ ] **A place row.** With **Remember folders and pages** on, close the Explorer window of a row that holds a folder and choose **Update from screen**. The row goes. Click the notification: it comes back with its folder. With two such rows, the one after it still follows its own window after the removal and after Undo.
- [ ] **Still open elsewhere.** With the setting on, move one app of the workspace to another virtual desktop and choose **Update from screen**. Its row stays. Close every app of the workspace and choose it again: nothing is removed.
- [ ] **Suspended app.** With the setting on, a Store app that Windows has suspended may still have a cloaked window, and then its row stays. That is expected, not a fault.
- [ ] **Undo straight away.** Remove an app with **Update from screen** and click the notification at once, without touching anything: the row is back, in place.
- [ ] **A place row, a window held elsewhere.** With **Remember folders and pages** on, close a place row's Explorer window while another Explorer window is open: the row goes, and the open one is added as a row.
- [ ] **Undo after a change.** Remove an app with **Update from screen**, then edit a row, or choose **Update from screen** again, before clicking the first notification. Clicking it does nothing, and the log says the workspace changed.
- [ ] **Quick save is unaffected.** With the setting on, close an app of the workspace in use and press the **Save windows to the active workspace** shortcut. The row stays. **Where it is now** and Capture don't remove anything either.

### Pinned windows and switches

- [ ] **Off.** With **Pinned windows stay when I switch workspaces** off on the Windows page, pin Notepad on top and switch to a workspace that puts Notepad in a zone: it moves, and stays on top. With **Other windows** on Minimize, a pinned window that isn't in the workspace is minimized.
- [ ] **On.** Turn it on and do the same. Notepad isn't moved, `skipped` lists it as `pinned`, and Minimize and Close leave it alone. Capture: Notepad is in the new workspace. A sticky window is still left out of the capture.
- [ ] **API.** `config.get` has `windows.pins_stay_on_switch`.

### Live status and Snap back

Turn the debug log on. Use a workspace with four apps on two screens, switch to it, and leave the Workspaces page open on it.

- [ ] **In place.** After the switch every running app's row shows a filled green dot and "In place" in the **Now** column, a closed app a filled grey dot and "Not running", and no **Put windows back** button shows.
- [ ] **Will open.** For the closed app with Launch ticked and **Start missing apps** on, "Will open" shows under Goes to. Untick Launch: it goes. Turn Start missing apps off: it goes too.
- [ ] **Moved.** Drag one window to another zone. Within a second, with no click in the panel, its row shows a hollow ring and "Moved", and **Put windows back** appears under the table. The log has `workspace <id>: drifted`.
- [ ] **Snaps and maximize.** Press Win+Left on a placed window: within a second its row shows "Moved" and the log has `workspace <id>: drifted`. Press **Put windows back**, then click a placed window's maximize button: "Moved" again. Click it again to restore: "In place". A window the workspace shows maximized that you restore with the button shows "Moved".
- [ ] **Drag timings.** With the focus border off and nothing pinned, drag a placed window around for 10 s without letting go. The next `wm stats` line has `max` well under 1000 µs and an `avg` of a few µs, the log has at most one `drifted` line for the whole drag, and dragging a window of no workspace adds no `drifted` or `in place` line.
- [ ] **Minimized.** Minimize a window the workspace shows normally: "Minimized" with a hollow ring. A window set to Show as Minimized that is minimized shows "In place".
- [ ] **Administrator.** Start an app of the workspace as administrator: its row shows a red ring and "Can't move: runs as administrator", and a switch skips it.
- [ ] **Closed to the tray.** Put Stream Deck and Spotify in the workspace, then close both windows so they keep running in the tray. Their rows show a hollow grey ring and "Running in background", not "Not running", and no **Put windows back** shows for them. Quit Spotify from its tray icon: within the next status check it shows "Not running". `workspace.status` answers `background` for the one still running. Untick Launch for Stream Deck and switch: `workspace.switched` has it in `skipped` with "Running in background". Tick it and switch: it's started again and shows its window, and a single-instance app goes to its place. With **Put apps in place when they open** on, open Stream Deck's window from its tray icon: it goes to its place if its row is free. Restart Seam with only a workspace's tray apps running and nothing else of it: it isn't detected as the one in use.
- [ ] **Snap back from the panel.** Press **Put windows back**. The moved and minimized windows go back, the rows show "In place", the button goes, and the log has `workspace <id>: in place`.
- [ ] **Another workspace.** Select a workspace that isn't in use, move one of its running apps' windows: the rows follow it too, and its **Put windows back** switches to it.
- [ ] **Hotkey.** Set **Snap back to this workspace** on Shortcuts (it has no key until you set one). Move a window, press it: the window goes back. With no workspace in use (just after plugging a screen in or out), the log says `snap back hotkey: No workspace is in use on this desk`.
- [ ] **API.** `workspace.status {id}` answers `[{rule_index, state}]` with `in_place`, `moved`, `minimized`, `not_running` or `cant_move`, and error 1 for an id that isn't on this desk. `workspace.snap_back` answers `{ok: true}` and does what the button does, or error 1 with no workspace in use. `state.get` has `workspace.drifted`, true while a window is moved or minimized and false after Snap back. A subscriber to `workspace` gets `workspace.moved {id}` about half a second after a drag of that workspace's window ends.
- [ ] **No polling.** With the page open and nothing moving for a minute, the panel asks nothing: the log has no `drifted` or `in place` lines, and the wm stats lines show no events beyond the focus border's.
- [ ] **Only while shown.** On another page, drag a window: the Workspaces rows are right as soon as you come back.

### Auto-apply (Gate B)

Turn the debug log on, and **Put apps in place when they open** on, at the bottom of the Workspaces page (it's off on a new install; `autoapply.set {on}` does the same and answers `{on}`). Switch to a workspace whose apps are closed, with Start missing apps off, so the switch starts nothing.

- [ ] **Gate B, three apps by hand.** Open three of the workspace's apps from the Start menu. Each lands in its zone once, about 150 ms after its window shows, and the log has `auto-apply <workspace>: <app> for row N: placed in X ms` for each. Their rows show "In place".
- [ ] **Gate B, drag it away.** Drag one of them elsewhere. It stays where you put it, and its row shows "Moved".
- [ ] **Gate B, second window.** Open a second window of one of those apps (a new Firefox or Explorer window). It's left alone and the log has no auto-apply line for it.
- [ ] **Gate B, an app not in the workspace.** Open an app the workspace doesn't have. Nothing moves it and nothing is logged.
- [ ] **Gate B, during a switch.** Close the apps, turn Start missing apps on, switch, and open two of its apps by hand while the switch is still starting the others. Every window moves at most once: no window jumps twice, and the log has no auto-apply line for a window the switch placed.
- [ ] **Opened during a switch.** Untick Launch for one app, close it, and switch with Start missing apps on so the switch starts the others. Open the unticked app by hand while the switch is still starting them. It isn't moved until the switch's `switched in` line, then it goes to its place once, with an auto-apply line after that line. Close it before the switch ends: nothing is logged for it. Open a second window of an app the switch is waiting for: once the switch has placed the first, the second is left alone.
- [ ] **Gate B, hook timings.** With auto-apply on, open and close apps and drag windows for 60 s while crossing the borders. `hook stats` `own max` and `avg` match a run with auto-apply off, and the `wm stats` lines every 30 s have `max` well under 1000 µs.
- [ ] **Drag while it settles.** Open an app and start dragging its window at once. Auto-apply leaves it where you drop it.
- [ ] **Restore isn't an open.** Minimize a window you dragged away and restore it. It isn't put back in its zone. Close an app to the tray and show it again: it isn't moved either.
- [ ] **Reopened.** Close one of the three apps and open it again. It goes back into its zone, because its row is free again.
- [ ] **Never manage.** Add an app of the workspace to **Left alone** on the Windows page, then open it: it's left where it opens.
- [ ] **Administrator.** Open an app of the workspace as administrator: it's left alone without a notice.
- [ ] **Off.** Turn the switch off and open an app of the workspace. It stays where it opens, and the log's `wm: workspace in use true, auto-apply false` line shows the hooks changed.
- [ ] **No workspace.** Plug a screen in or out, so no workspace is in use, and open an app: nothing happens.
- [ ] **Another window manager.** With komorebi running, auto-apply does nothing.
- [ ] **Release all and quit.** Release pinned windows, then open an already placed app's second window: it's still left alone. Quit Seam and start it again: the windows placed before keep their stamp, so opening the workspace's apps again only places the ones with a free row.

### Window size on another screen

Turn the debug log on. Use two screens with different scaling side by side, for example the 4K 27" at 150% and a 1440p 27" at 100%, plus the 1920×550 HDMI panel, which reports no size. Keep a ruler at hand, and note Notepad's width and height in pixels (from the log or a window spy) before each move. Every resize Seam makes logs `window size (<Mode>): <app> screen A → B, W×H px → W×H px`.

- [ ] **Windows page.** **When a window moves to another screen** shows Let Windows scale it, Keep pixel size and Keep real size, with Let Windows scale it chosen on a new install. **Also when I drag a window to another screen** is off, dimmed, and a click on it changes nothing while Let Windows scale it is chosen. Pick Keep real size: with the HDMI panel connected the row says "Screen N doesn't report its size, so windows there are scaled by Windows" with its number, and with it unplugged it says nothing. The other two choices never show that line. Search finds the row by "size", "pixels", "scale" and "DPI", and the toggle by "drag". `config.get` has `window_size_on_move` (`"windows"`, `"pixels"` or `"real"`) and `window_size_on_drag`.
- [ ] **Let Windows scale it, key move.** Turn zones off on the 1440p screen. Put Notepad at its own size on the 4K screen and press Shift+Win+Alt+Right until it moves to the 1440p screen. It's sized by Windows' scaling, exactly as before this version, and no `window size` line is logged.
- [ ] **Keep pixel size, key move.** Pick it and move Notepad across again. It has the same width and height in pixels as before the move, centred where the move put it, with the log line. Back again: still the same pixels.
- [ ] **Keep real size, key move.** Pick it and move Notepad across. It measures the same with the ruler on both screens, centred where the move put it, with the log line.
- [ ] **Too big.** In each of the two Keep modes, make Notepad nearly as wide as the 4K screen and move it. It's clamped to the 1440p work area, with no part off screen.
- [ ] **Into a zone.** With zones on the 1440p screen, move a window in a zone across in each mode. It takes the zone's size, and nothing is logged.
- [ ] **Swap.** Set a Swap key. Swap a free window on the 4K screen with a free one on the 1440p screen in each Keep mode. Each keeps its own pixels or its own real size, centred where the other was.
- [ ] **API.** `window.move {dir:"right"}` from a script does what the key does in each mode, with the log line.
- [ ] **No EDID size.** With Keep real size, move Notepad onto the HDMI panel: Windows scales it, and the log has one line saying the screen doesn't report its size. With Keep pixel size it keeps its pixels there.
- [ ] **Maximized and full screen.** Move a maximized window across in each mode: it's maximized on the other screen and nothing is logged.
- [ ] **Workspace, same screen.** Capture a workspace with Notepad at its own size. Move the taskbar to the left or turn auto-hide on, then switch in each mode: Notepad uses the saved fractions as before, with no `window size` line.
- [ ] **Workspace, other screen.** Capture with Notepad at its own size on the 4K screen and note its pixels and its size with the ruler. The rule has `captured_on` with the 4K screen's device path. Unplug the 4K screen and switch. Let Windows scale it: Notepad stays where it is, as before. Keep pixel size: it goes to the same place on the screen it's on now with the captured pixels. Keep real size: the same place at the captured real size. The log has `window size (<Mode>): notepad screen at capture → N`.
- [ ] **Workspace, same screen at another resolution.** Capture on the 4K screen, change its resolution or scaling, and switch in each Keep mode. Notepad is on the screen it was captured on, so it uses the saved fractions with no `window size` line, even where they no longer give its old size.
- [ ] **Workspace, retargeted in the editor.** Capture on the 4K screen, then in the editor send Notepad's place to the 1440p screen with Goes to. `captured_on` still has the 4K path. Switch in each Keep mode: the window is resized to the captured pixels or real size there, with the log line.
- [ ] **Workspace, import from another PC.** Export the workspace, import it on another PC (or edit `captured_on` to a path no screen has). The path matches no screen, so in each Keep mode the window is resized to the captured pixels or real size, with the log line. The exported file still has `captured_on`.
- [ ] **Workspace, old workspace.** A workspace with no `captured_on` in config.json (captured before this version, or an app added from the picker) uses the 10% size check as before: on its own screen it keeps the saved fractions while they give the captured size, and after a resolution change or with its screen gone the Keep modes resize it. A recapture or Where it is now writes `captured_on`. A workspace with neither `size_px` nor `size_mm` leaves the window where it is in every mode.
- [ ] **Workspace on a screen with no size.** Capture on the HDMI panel: the rule has `size_px` and no `size_mm`. Keep real size always uses the fractions for it, and Keep pixel size uses the captured pixels once it goes to another screen.
- [ ] **Auto-apply.** With the 4K screen unplugged and **Put apps in place when they open** on, open Notepad from that workspace by hand in each Keep mode. It's placed once at its captured pixels or real size, with the log line.
- [ ] **Drag, toggle off.** With the toggle off, drag Notepad from the 4K screen to the 1440p screen with the mouse in each mode. Windows' own scaling decides, and nothing is logged.
- [ ] **Drag, toggle on.** Turn the toggle on with Keep pixel size and drag again. About 120 ms after you let go it goes back to the pixels it had before the drag, centred where you dropped it, with the log line. With Keep real size it goes to the same real size instead. A drag within one screen, a drag into a zone with the show key, and a drag of a maximized window off the top don't resize. A snapped window dragged out with **Restore size when dragged out** on gets its old size, not this one. Pick Let Windows scale it with the toggle still on: drags aren't resized.
- [ ] **Drag with zones off.** Turn zones off altogether: the toggle still works. With komorebi running, or **Another window manager handles my windows** on, nothing resizes after a drag.
- [ ] **Hook timings.** With the toggle on, drag windows across the borders for 60 s. `hook stats` `own max` and `avg` match a run with it off.

### Quick save

Turn the debug log on. Set **Save windows to the active workspace** on Shortcuts (it has no key until you set one).

- [ ] **Into the workspace in use.** Switch to a workspace, move two of its windows and open an app it doesn't have. Press the key. A notification says "Saved <name>" and "N windows saved. Click to undo". The editor shows the moved rows at their new places, the new app at the end, and the launch details and order of the rest as they were, the same as **Update from screen**. The log has `quick save: N windows into <name>`.
- [ ] **Undo.** Do it again and click the notification within 8 s. The workspace is as it was before the save, and the log has `quick save: undone`. Click a quick save's notification after 8 s (from the Action Center): nothing changes and the log says `quick save: too late to undo`.
- [ ] **No workspace in use.** Plug a screen in or out, so no workspace is in use, and press the key. A new workspace "Workspace N", with the next free number, appears on this desk, the notification says it's now in use, and the Stream Deck workspace key for it lights. Click the notification within 8 s: the workspace goes, and none is in use again.
- [ ] **Stamped at once.** With **Put apps in place when they open** on and no workspace in use, press the key, then drag one of the saved windows to another zone without switching: its row shows "Moved" within a second. Close one of the saved apps and open it again: it goes back to where it was saved. The same after **Update from screen** on the workspace in use: a window the update added at the end counts at once.
- [ ] **Busy.** Press the key twice quickly: the second press logs `quick save hotkey: Already capturing`.
- [ ] **API.** `workspace.quick_save` answers `{id, created}` once the capture is saved, with the same notification. Any client may call it.
- [ ] **Stream Deck.** Put the **Save windows** action on a key and press it: the same as the hotkey.

### Add window to workspace

Turn the debug log on. On Shortcuts, under Workspaces, record keys for **Add window to workspace 1** and **2** (none has a key until you set one). Have two workspaces on the desk, "Coding" first and "Mail" second in the list, and Notepad open.

- [ ] **A new row.** Focus Notepad, which neither workspace holds, and press the key for 1. A notification says Notepad has a new row. Coding on the Workspaces page has a Notepad row at the end, set to where Notepad is now (its zone, or its position), with its **Launch** box off and **Open with** empty. Mail is unchanged.
- [ ] **Undo.** Do it again with another app and click the notification within 8 s. The row is gone and the workspace is as it was, and the log has `quick save: undone`. Click it after 8 s: nothing happens.
- [ ] **An existing row.** Move Notepad to another zone and press the key for 1 again. Coding has one Notepad row, so that row is updated: its zone is the new one, its **Launch**, delay and order in the list are as they were, and no second Notepad row appeared. With two Notepad rows in Coding, press the key with a Notepad window in the zone of the second: only the second row is updated. Move that window to a zone neither row has and press it again: a third row is added. A row whose folder or page is held by another open window is never taken over: the new window gets a row of its own.
- [ ] **Never removes.** Press the key for 2 with Notepad focused. Mail gets a Notepad row, and Coding still has its own.
- [ ] **A folder or page.** With **Remember folders and pages** on, focus a File Explorer window and press the key. The new row has that folder, and a later switch to the workspace starts nothing for it (Launch is off) but places the window if it is open. With the setting off the row has no folder.
- [ ] **No such workspace.** Press the key for a number past the list's end, say 9 with two workspaces. A notification says the desk has no workspace 9, and nothing is saved.
- [ ] **Refused.** Each shows a notification saying why and saves nothing: the Seam panel in front ("Seam's own windows"), a window of an app on **Left alone**, an app run as administrator, a window kept out of workspace switches (**Keep window out of workspace switches**), and the Start menu or a tray pop-up (no taskbar button).
- [ ] **A minimized or maximized window.** Maximize Notepad and press the key: the row is saved maximized. Do the same with it minimized, from the overview or the taskbar's Alt+Tab: the row remembers where it restores to.
- [ ] **In use.** Press the key for the workspace in use with a window it lacks. The Workspaces page doesn't show **Moved** for it, and auto-apply doesn't move the window.
- [ ] **Busy.** Press the key twice quickly: the second press says it is already capturing.
- [ ] **API.** `workspace.add_window` with `{"number":1}` and with `{"id":"<id>","hwnd":<handle>}` answers `{id, row, new}` and does what the key does, with the same notification. `{}`, both `id` and `number`, and `{"number":0}` answer `-32602`; a number past the end answers error 1; a refused window answers error 3 with the reason. A client that isn't Seam may call it. An assistant (`seam-mcp.exe`) gets error 4, and the MCP tools list has no such tool.

### Open with

Close Code and Notepad first. Make a workspace with rows for both, and open a row's details.

- [ ] **A folder for Code.** Type `C:\Users\<me>\Documents` (a folder that exists) in **Open with** for Code, press Enter, and switch with Code closed. Code opens on it. The field keeps the path, and Undo takes it away.
- [ ] **A refusal in the field.** Type `--new-window`, `\\server\share`, `C:\a\..\b` and `file:///C:/Windows/System32/calc.exe` one by one and press Enter. Each shows a red line saying what is wrong, and nothing is saved: clicking another row and back shows the old value.
- [ ] **A link.** Type `https://example.com` for Notepad's row and switch with Notepad closed. The default browser opens the page, and Notepad doesn't start. Try `obsidian://open` and `spotify:` the same way.
- [ ] **Credentials.** Type `https://me:pw@example.com/` and press Enter: once it is saved, the field shows `https://example.com/` when the row is opened again.
- [ ] **A path that has gone.** Delete the folder and switch: the app isn't started, the switch ends with the app skipped as `open with refused`, and the log says the path is gone. A path on a mapped network drive is refused the same way.
- [ ] **Already open.** With the app open, switch: its window is put in its zone and nothing is opened.
- [ ] **Over a saved place.** With **Remember folders and pages** on, give an Explorer row a saved folder and a different **Open with**: a switch with Explorer closed opens the **Open with** one.
- [ ] **Never leaves this PC.** **Export workspace** and the export on General leave `open_with` out of the file. Importing a file with `open_with` typed into it by hand drops it. A second client calling `config.get` has no `open_with` in the rows, and the Seam window still shows it.
- [ ] **Recapture.** **Update from screen** and **Where it is now** keep what is typed.

### Items

Windows Terminal, VS Code (or another editor), Edge and Firefox installed. Make a workspace and use **Add an app**, **Other** for each step. Close every window each item opens first.

- [ ] **The Other tab.** **Add an app** has **Open now**, **Installed** and **Other**. Other lists **Folder**, **Web links**, **Terminal** and **Editor folder**, each with its one line. With Windows Terminal uninstalled (or its alias off), **Terminal** is dimmed, with the tooltip "Windows Terminal isn't installed". With no editor found, **Editor folder** is dimmed with its tooltip. The Windows page's "Where apps open" picker has no Other tab.
- [ ] **A folder.** **Folder** opens "Add a folder". **Browse...** fills the field. A missing folder says "That folder doesn't exist", `\\server\share`, `C:\a\..\b` and `C:\CON` say what is wrong. **Add to <name>** adds "Folder: <name>" with "explorer.exe, <path>" under it. Switch with Explorer closed: a new Explorer window opens on it and is placed. With it open, a switch places it and opens nothing. Close it and switch: it opens again.
- [ ] **Web links in Edge and Firefox.** Add three addresses (use **Add address**, **Remove address**, and Alt+Up and Alt+Down on a focused address to reorder), once with Edge and once with Firefox. A switch with the browser closed, and then with it already running, opens a new window with the three pages as tabs of that one window, in order. Firefox needs checking on the desk: `-new-window` then `-new-tab`. The row says "Web links: 3 pages" and "msedge.exe, github.com and 2 more". `ftp://x`, `javascript:alert(1)` and `https://a b.com` are refused under the field. Add a 21st address: "Up to 20 addresses".
- [ ] **A terminal.** **Terminal** opens at 600 px. Add a tab with PowerShell and the command `Write-Output "a;b"` and a Command Prompt tab with `echo a;b`. A switch opens one Windows Terminal window with both tabs; the PowerShell tab prints `a;b` and stays open, and the cmd tab shows `a;b`. With Windows Terminal set to open in the most recent window, `-w new` still makes a new window. Add a 9th tab: "Up to 8 tabs". A Command Prompt command with a quote says "A Command Prompt command can't have quotes". A command with a line break pasted in says "A command can't have line breaks or hidden characters". The row says "Terminal: 2 tabs" and "Windows Terminal, runs Write-Output "a;b"", and its details list each tab, with each command in the mono font under "Startup command".
- [ ] **A WSL tab.** A WSL (Ubuntu) or Git Bash tab has no usable command field: it is dimmed with the tooltip "Startup commands work in PowerShell and Command Prompt tabs", and the tab opens with no command. With Windows Terminal's `settings.json` renamed, the profile list is "Default" only and no tab can have a command. A profile marked hidden, or `"elevate": true`, isn't offered. Rename a profile in Windows Terminal after saving: the details say "Profile <name> isn't in Windows Terminal any more", and a switch opens that tab with the default profile and no command.
- [ ] **An editor folder.** **Editor folder** opens "Add an editor folder" with the editor found preselected (the found editor's name is in the tab's line). A switch with the editor closed opens it on the folder, and the row says "Code: <name>".
- [ ] **Bound to its window.** For each kind, with **Remember folders and pages** off, switch from closed: a window opens and is placed. Switch again: nothing opens. Close that window and open another window of the same app by hand, then switch: the item starts again, and the other window is left alone. Restart Seam with the window open: the next switch takes that window by app and opens nothing.
- [ ] **A new item and Update from screen.** An item row added this session, before any switch, counts as not open in **Update from screen**, so the list offers Keep, Turn off or Remove for it. After a switch has started it, it is paired with its window.
- [ ] **Editing an item.** Start a Folder item, then change its folder: the next switch opens the new folder and doesn't take the old window.
- [ ] **A sleeping drive.** Typing a folder on a drive that has spun down makes **Add to** wait a moment, because the dialog checks the folder exists on the UI thread. Accepted; it should come back.
- [ ] **Change what it opens.** Open the row's details. **Change what it opens** opens the same dialog with the fields filled, and **Save changes** applies them. Open with isn't shown on an item row.
- [ ] **Snap back.** With the item's window closed, **Put windows back** starts nothing for it.
- [ ] **Open a workspace at sign-in.** With **Open a workspace** on, **Ask first** off, a workspace holding a Terminal with a command starts it at sign-in; with **Ask first** on, the notice "Open <name>? Click to open" is unchanged. **Offer my last session** never starts an item.
- [ ] **Export and import.** Export a workspace with a Terminal command: the file has the profile and folder but no `command` and no `command_sealed`. Import it: the Terminal row has no command, and nothing starts until launch is ticked. The settings export and import do the same. A folder, web links and an editor row are kept (an editor row on a program that is a launcher, or a folder on a network path, is dropped).
- [ ] **Another PC or account.** In `config.json`, a Terminal tab's `command_sealed` is not readable text. Copy `config.json` to another Windows account (or edit the value) and switch: the tab opens without its command, the row says "startup command not from this PC", the details line says "This command came from another PC or a file, so Seam won't run it. Type it again to use it here", and `workspace.switched` has `startup command not from this PC` in `skipped`. Type a `"command": "calc"` into a tab by hand: it doesn't run either.
- [ ] **Another app's switch runs no command.** With a test client that isn't the Seam window (and from an MCP client), `workspace.switch` for a workspace with a Terminal command opens the terminal tabs without the command, and `skipped` has the row with `startup command not run for another app`. The same switch from the Seam window, the tray, a shortcut or sign-in runs the command.
- [ ] **Web links dimmed.** With no supported browser installed, **Web links** is dimmed in **Other** with the tooltip "No browser found".
- [ ] **No other client reads it.** With a test client that isn't the Seam window, `config.get` and `workspace.get` show `item` as `{"kind": "terminal"}` only. `workspace.edit_row` with an `item` changes nothing, and `workspace.update` answers error `4`. An MCP client's `seam_workspace` shows only the `kind`.
- [ ] **Capture keeps it.** **Update from screen** and **Where it is now** keep an item row's item.
- [ ] **Older Seam.** With a Seam before this one, the workspace loads, an item row starts its app with nothing, and if that Seam edits the workspace the item is gone.

### Remember folders and pages

Turn the debug log on, and **Remember folders and pages** on at the bottom of Workspaces. Close every Explorer, Chrome and Edge window first.

- [ ] **Explorer, local folder.** Open Explorer on `C:\Users\<me>\Documents` and capture a workspace. The log has `places: 1 folders and pages in N ms`, and the row in `config.json` has `"place": {"folder": "C:\\Users\\<me>\\Documents"}`. Close the window and switch to the workspace: Explorer opens on Documents, the log has `explorer: started on its saved folder`, and the window is put in its zone.
- [ ] **Explorer, tabs.** Open two tabs, Documents and Downloads, with Downloads on show, and **Update from screen**: the row holds Downloads.
- [ ] **Explorer, This PC.** Show This PC in a window that had a folder saved and **Update from screen**: the row keeps the folder it had. Capture a new workspace with Explorer on This PC, then on the Recycle Bin, then on `\\server\share`: no `place` is saved, and a switch opens Explorer as usual.
- [ ] **Explorer, mapped drive.** Map a share as `Z:` and capture with Explorer on a folder of it: no `place`. Edit `config.json` by hand to give an Explorer row a `Z:\` folder and switch with Explorer closed: Explorer opens as usual, not on `Z:`.
- [ ] **Chrome and Edge, a page.** Open `https://github.com` in Chrome and `https://example.com` in Edge, and capture. Each row has its `url`, with `https://`. Close both and switch: each browser opens on its page and goes to its zone.
- [ ] **Chrome and Edge, no page.** Capture with each on a new tab, then on `edge://settings`: no `place` is saved.
- [ ] **Private windows.** Capture with a Chrome Incognito, an Edge InPrivate and a Firefox private window open. No `place` is saved for them, and the log has `places: chrome.exe skipped, a private window` for each one whose title says so. Note which browsers' titles didn't say so.
- [ ] **Private windows, other languages and Brave.** With Windows or the browser in German (Inkognito), French (privée) or Polish (prywatne), and with a Brave private window, capture again. Each is skipped when its title has the word, and note any that isn't.
- [ ] **A secret in the address.** Capture Chrome on `https://example.com/cb?code=abc&x=1#state=y`: the row's `url` is `https://example.com/cb`. On `https://example.com/?q=rust#intro` it's kept whole.
- [ ] **Localhost.** Run a local server on port 3000 and capture Chrome on `localhost:3000`: the row's `url` is `http://localhost:3000/`, and a switch with Chrome closed opens it.
- [ ] **Hung browser.** Stop a Chrome window from answering (Resource Monitor, **Suspend process** on its browser process) and capture. The capture finishes, the log has `1 browsers too slow` and a capture time under about half a second over the usual. Resume the process.
- [ ] **Already open.** Capture Chrome on a page, then switch away and back with the window still open: that window is put in its zone, nothing is started, and the log has `chrome: its window is open`. The same for Explorer.
- [ ] **Navigated away.** Browse that Chrome window to another site, and Explorer to another folder, and switch: they still count as the rows' windows. Each is put in its zone where it is, nothing is started, and the log has `its window is open`. No log line has a path or address.
- [ ] **Two workspaces, two Explorers.** Workspace A has Explorer on `C:\Users\<me>\Documents`, workspace B Explorer on `C:\Users\<me>\Downloads`, each captured with the setting on from its own window. Switch to A, then to B: each takes its own window. Close A's Explorer window (Documents), leave B's open, and switch back to A: a new Explorer window opens on Documents and goes to A's zone, and B's Downloads window isn't moved or taken. The log has `explorer: its window was closed, starting on its saved folder`. Switch to B: its Downloads window is taken (`its window is open`) and nothing starts. Switch to A again: the Documents window Seam started is A's now, and nothing starts.
- [ ] **Tray restart.** Quit and start Seam with both Explorer windows open, then switch to A: the log has `explorer: not bound yet, matching by app`, and A takes an Explorer window by app, as before this setting existed. Switch to B and back: from then on each row keeps the window it took. Known and accepted: this first match doesn't look at the folder, so A may take B's Downloads window and keep it. Note when it does.
- [ ] **Update from screen keeps the pairing.** In one workspace with two Explorer rows, A on Documents and B on Downloads, browse A's window to Pictures and press **Update from screen**: A's row now holds Pictures and B's still holds Downloads, and a switch still gives each row its own window.
- [ ] **Late window.** Start a switch whose Explorer row has to start Explorer, and keep Explorer from showing within 15 s (a slow network folder, say): the row says "Took too long to open". Switch again once the window is up: the log has `explorer: not bound yet, matching by app`, the row takes that window, and nothing more starts.
- [ ] **Delete.** Delete a workspace whose Explorer row has a window, then capture a new one with another Explorer row and switch: that window isn't held back for the deleted workspace.
- [ ] **Other windows.** With **Other windows** on Minimize and a place row's window moved to another virtual desktop, switch: Seam doesn't start a second one, and other windows of that app on this desktop aren't minimized.
- [ ] **Started window.** With A's Explorer closed and another Explorer window open that no row has, switch to A: A doesn't take that window, it starts its own on Documents, and the other window stays where it is.
- [ ] **A row without a place.** In a workspace with one Explorer row that has a place and one that has none, with both windows open and a third Explorer window, switch: the row with a place takes its own window, and the other row takes one of the others, never the place row's.
- [ ] **Status agrees.** With A in use and its Explorer window closed, open another Explorer window: the Workspaces page shows A's Explorer row as not running, and **Put apps in place when they open** doesn't move the new window into A's row.
- [ ] **Add an app, Open now.** With the setting on, open Explorer on Documents and Chrome on a page, and add each to a workspace with **Add an app**, Open now. Each new row gets its `place` in `config.json` within a second, read from the very window picked (with two Chrome windows open, pick the second: its page is the one saved). Switch away, close both, switch back: Explorer opens on Documents and Chrome on its page, and the log has `started on its saved folder` and `started on its saved page`. With the setting off, or from Installed, no `place` is added.
- [ ] **Chrome, other windows open.** Have a workspace with two Chrome rows on different pages. Close the window of one, and switch back: the page opens in a new Chrome window of its own (not a tab in the other row's window), and that window goes to its row's zone.
- [ ] **Explorer, shell running.** With no Explorer window open (the taskbar is still there), switch to a workspace with an Explorer row: Explorer opens a new window on the folder.
- [ ] **Not used, logged.** Turn the setting off and switch with the apps closed: the log has `saved folder not used, the setting is off` and `saved page not used, the setting is off`, and no line has a path or address. Delete the saved folder and switch with the setting on: `saved folder not used, the folder is gone or not on this PC`.
- [ ] **Export.** Export the workspace and open the file: no row has `place`. Add a `place` to a row in the file by hand and import it: the imported workspace has no `place`. The same for **Export** and **Import** of all settings on General.
- [ ] **Setting off.** Turn the setting off and capture a new workspace: no `place`, and no `places:` line in the log. Switch to the earlier workspace with its apps closed: Explorer and the browsers start as usual, not on the saved folder or page, and the saved ones are still in `config.json`.
- [ ] **Forget.** With the setting off, the row **Saved folders and pages** shows with **Forget saved folders and pages**. Press it: every `place` is gone from `config.json`, on every desk, and the row goes. With the setting on, or with none saved, the row isn't there.
- [ ] **Last session.** With **Offer my last session** set, sign out and back in: the last session in `config.json` has no `place`.

### A workspace for one screen

On 2 or more screens, with workspace X for all screens in use and workspace Y with apps on screen 2.

- [ ] **The Screens row.** Y's editor has **Screens** first under "When you switch to Y", reading **All screens**, then "Screen 1, <name>" and "Screen 2, <name>" in its menu. On a desk with one screen the row isn't there. Pick screen 2: nothing moves, and `config.json` has `"scope"` on Y and nothing new on the desk.
- [ ] **Only its screen.** Set Y's **Other windows** to Minimize and switch to Y: only screen 2's other windows are minimized, screen 1 and X's windows on it don't move, and `workspaces.list` gives Y `in_use_on: [2]` and X `in_use_on: [1]`. `state.get` has `screens[1].workspace` Y and `screens[0].workspace` X.
- [ ] **Held windows.** X has Chrome on screen 1 and Y has Chrome on screen 2: switching to Y never takes X's Chrome window; it starts or uses another one.
- [ ] **Rows on another screen.** Give Y a row on screen 1 and switch to Y: that app isn't moved or started, `workspace.switched` lists it as `on another screen` with no `why`, and `workspace.status` says `other_screen`.
- [ ] **Shortcuts per screen.** With the pointer on screen 2, **Snap back** puts back Y and **Switch back** goes back to X on screen 2 only; with the pointer on screen 1 they act on X. **Switch to next workspace** on each screen steps through that screen's own workspaces and the ones for all screens, and skips one for another screen.
- [ ] **All screens again.** Switch to X: both screens change, and Switch back on screen 2 then goes to Y.
- [ ] **Put windows back.** Move a window of X and one of Y, then **Put windows back** in the tray: X, then Y, are put back, one after the other.
- [ ] **Restore offer.** With **Offer to restore after screens change** on and both moved, unplug and replug a screen: the notice says "Restore 2 workspaces? Click to restore", and clicking it puts both back.
- [ ] **Not connected.** Set Y's scope in `config.json` to a path that isn't connected: the Select shows "Screen not connected" (not in its menu), and switching to Y says "This workspace's screen isn't connected".
- [ ] **Add window.** Add a window from screen 1 to Y with **Add window to workspace**: its row is on screen 2, and with Y in use the window goes there at once.
- [ ] **Default.** `workspace.set_default` with Y's id answers "Only a workspace for all screens can be the default".
- [ ] **Copy to a new desk.** Copy the workspaces to a desk with as many screens: Y's scope is the screen in the same place.
- [ ] **Restart.** Quit and start Seam: screen 2 still has Y in use and screen 1 X, and no window moves.
- [ ] **Update from screen.** With Y scoped to screen 2, a row of Y on screen 1 and its app closed, press **Update from screen** on Y: only screen 2's windows are saved, the row on screen 1 is as it was, and with "Apps that aren't open" set to Remove it is not offered and not removed. The Zones section keeps screen 1's layout.
- [ ] **Quick save per screen.** With the pointer on screen 2 and Y in use there, the **Save windows to the active workspace** shortcut saves screen 2's windows into Y; with the pointer on screen 1 it saves into X (all screens). `workspace.quick_save` with `{"screen":2}` does the same as the first, and `{"screen":0}` is refused. With nothing in use on that screen it makes a new workspace for all screens.
- [ ] **Quick save Undo.** With Y in use on screen 2, let a quick save make a new workspace, then click the notice to undo: the new workspace is gone, and Y is in use on screen 2 again (the list says "Screen 2, Active").
- [ ] **Header and Note.** Y's header says "Screen 2 only. Zones on screen 2". Move one of its rows to screen 1: its status is **Other screen**, and a note above the apps says "1 app is on another screen, so switching leaves it where it is" with **Move them to screen 2**. Press it: the row is on screen 2 and the notification offers Undo. An all-screens row on screen 2 while Y is in use there shows **Other workspace**. With Y's screen unplugged the header says "Its screen isn't connected".
- [ ] **List meta.** The list says "Screen 2, Active" for Y while it is in use, "Screen 2, Active, 3 moved" after three of its windows moved, and "Screen 2" when it isn't. X, in use on screen 1 only, says "Active on screen 1", and once Y is no longer in use on screen 2 it says "Active".
- [ ] **Set as default.** On Y's **...** menu, **Set as default** is dimmed, and its tooltip says "Only a workspace for all screens can be the default".
- [ ] **Tray.** Y's item says "Screen 2" before its shortcut. With X in use on screen 1 and Y on screen 2, both items are checked, not one radio item; with one in use, it is the radio item. Y with its screen unplugged is greyed and says "Screen not connected". The restore offer after a screens change says "Screens changed" and "Restore 2 workspaces? Click to restore".
- [ ] **Stream Deck.** A workspace key for Y is lit while Y is in use on screen 2, dotted while Y has moved, and a key for X is lit while X is in use on screen 1.

### Display settings in workspaces

On 2 or more screens, one with HDR and a refresh rate above 60 Hz, with the debug log on and two workspaces, Gaming and Work. Note each screen's settings first and put them back after.

- [ ] **Turn on and capture.** Open Gaming: **Display settings** is under "When you switch to Gaming", with **Set screens when switching** off and "Off leaves screens as they are". Turn it on: the checklist shows two columns with Main screen, Resolution and refresh rate, HDR, Color profile and Brightness ticked and Orientation, Scale and Monitor controls not, and no Screens on and off, and the row says "Saved for screens 1 and 2" and "Kept <today> at <now>". `config.json` has a `display` block on Gaming with `screens` under each screen's model and serial number, and nothing in the settings folder's file.
- [ ] **The summary.** Under the card a line says what it sets, such as "Screen 1 at 144 Hz with HDR on, brightness 70%, 2 at 60 Hz. Missing screens are skipped". Untick Brightness: the brightness leaves the line.
- [ ] **Switch and see it change.** On Screens, set screen 1 to 60 Hz with HDR off, lower its brightness and pick another color profile. Switch to Gaming from its page: the rate, HDR, brightness and color profile come back, the windows go to their zones after the screens change, and the Keep dialog shows once for the rate and HDR together, as soon as the rate and HDR change (before the brightness and color profile). The log has `display settings: … set, 2 waiting to be kept`.
- [ ] **Keep.** Press **Keep changes**: the rate and HDR stay, also after signing out and in.
- [ ] **Let it revert.** Do it again and let the 15 s run out (they count from the change, so with the window closed the dialog shows a second or so late): the rate and HDR go back together, the brightness and color profile stay, and the windows stay where the switch put them.
- [ ] **A missing screen.** Unplug screen 2 and switch to Gaming: screen 1 is set and screen 2 is skipped. "Saved for screen 1" leaves screen 2 out. `workspace.switch` with Gaming's id answers with `display.skipped` naming screen 2's key with "That screen isn't connected".
- [ ] **Update from screens.** Change screen 1's rate and press **Update from screens**: the date and time change, and the next switch puts the new rate back.
- [ ] **Never on or off.** Turn screen 2 off in Windows and switch to Gaming: screen 2 stays off and `display.skipped` names it with "That screen is off"; screen 1 is set. Turn screen 2 back on: Gaming never turns a screen on or off, and the desk and its workspaces stay as they were. A `config.json` from before this change with `"active"` in a saved screen, or `"active"` in `keeps`, loads and turns nothing on or off.
- [ ] **Desk connect.** Make Gaming the desk's default: **Also when these screens connect** shows, with "Sets these screens when this desk's screens are plugged in", and only on the default. Turn it on, unplug a screen and plug it back: Gaming's display settings go on the screens and no window moves. Turning a screen off and on from Screens never sets them, even when Windows reports the change a few seconds late.
- [ ] **Settings window closed.** Close the Seam window and switch to Gaming with its shortcut, after changing the rate: the Seam window opens on Screens with the Keep dialog counting down. Let it run out: the rate goes back.
- [ ] **Put windows back.** Change screen 1's brightness by hand, then **Put windows back** on Gaming: the windows go back and the brightness stays.
- [ ] **Import and export.** Export Gaming and open the file: no `display`. Import a file with a `display` block: the new workspace has none. **Copy workspaces from** another desk leaves it out too.
- [ ] **Not what it can't.** Edit `config.json` so Gaming saves a refresh rate screen 1 doesn't offer, and switch: it is skipped, a notification says "Some display settings weren't set" with the reason, and the rest is set.
- [ ] **Another PC.** With the settings in a folder, the other PC's Gaming shows the switch off until **Update from screens** there.

### Wallpapers

On two screens of different scaling (one at 100%, one at 150% or more), with workspaces X and Y for all screens and Z for screen 2. Note your own wallpaper first.

- [ ] **Off by default.** Workspaces shows **Wallpaper** with **Change wallpaper with workspaces** off, and **When no workspace sets one** dimmed with the tooltip "Turn on Change wallpaper with workspaces first". `config.json` has none of `wallpapers_enabled`, `wallpaper`, `workspace_wallpapers`.
- [ ] **Spotlight and slideshow.** With Windows Spotlight on and the switch off, the second line says "Turning this on replaces your Windows Spotlight pictures until you turn it off"; with a slideshow, "…replaces your slideshow until you turn it off".
- [ ] **Choose a picture.** Turn it on. Screen 1's row reads "<name>. Your own wallpaper" with **Choose picture**; pick a JPG: the row shows a thumbnail, the file name, `…` and **Fill**, Undo is offered, and the desktop changes on screen 1 only.
- [ ] **1:1, no blur.** On each screen, a picture with fine detail is sharp, with no scaling blur, on the 100% and the 150% screen alike. `%LOCALAPPDATA%\Seam\wallpapers\cache` has one PNG per screen at that screen's pixel size.
- [ ] **Each fit.** Fill covers and crops evenly; Fit leaves bars in Windows' background colour; Stretch fills exactly; Center shows the picture at its own size in the middle (cropped when bigger); Tile repeats it from the top left. A portrait screen too.
- [ ] **Switching.** Give X a picture on both screens and Y one on screen 1 only. Switch X to Y: screen 1 changes while the windows move, screen 2 shows the desk default (or your own). Switch back: only the screens whose picture differs change.
- [ ] **One screen.** Z's card has one row, for screen 2. Switch to Z: only screen 2's picture changes. Z with no picture shows the desk default on screen 2, not X's. `wallpaper.set` for Z on screen 1 answers "This workspace is for one screen, so it can only set that screen's picture".
- [ ] **Turn off.** Turn the switch off: your own wallpaper is back on every screen (a picture, a solid colour and a slideshow, each tried). With Spotlight in the record, "Your wallpaper is back" says "Turn Windows Spotlight on again in Settings" and **Open background settings** opens it.
- [ ] **Quit.** With it on, quit from the tray: your own wallpaper is back, and `wallpapers\original.json` is gone.
- [ ] **Crash.** With it on, end `seam.exe` in Task Manager, set `"wallpapers_enabled": false` in `config.json` and start Seam: your own wallpaper comes back. With it left on instead, Seam shows its pictures again with no flash of your own.
- [ ] **Someone else.** With it on, change the wallpaper in Windows Settings: Seam leaves it. The next switch or screen change puts Seam's pictures up, and turning off then puts back the one you chose in Settings.
- [ ] **Errors.** A `.svg` (rename one to `.jpg` too), a HEIC without the HEIF extension ("Windows can't open this picture. For HEIC or AVIF, get the extension from the Microsoft Store"), a 30,000 px picture ("That picture is too big. Use one up to 20,000 pixels on each side"): each shows the message under the row and nothing changes.
- [ ] **Gone.** Move a chosen picture away: the row says "<file> isn't there any more", and the screen keeps its last render.
- [ ] **Explorer.** Restart Explorer in Task Manager: the pictures come back.
- [ ] **A screen plugged in later.** With it on and one screen, plug in a second, give it a picture and turn the feature off: both screens show your own again (the new one the first screen's picture), and nothing in `cache\` is a wallpaper any more.
- [ ] **A stale monitor.** Add a monitor id that isn't connected to `original.json` by hand, then turn the feature off: the connected screens get your own back and `original.json` is gone. Change the wallpaper in Settings and restart Seam: your new choice stays.
- [ ] **Orientation.** JPEGs with EXIF orientation 5, 6, 7 and 8 (a phone photo turned in each way) show upright with every fit.
- [ ] **An unknown fit.** Put `"fit": "span"` on a picture in `config.json` and start Seam: everything else is as it was, the picture fits with Fill, and there is no `config.json.corrupt`.
- [ ] **Across all screens, lined up.** With a 4K and a 1080p screen of different sizes lined up in Displays, choose a wide picture for **Across all screens** under **When no workspace sets one**: a straight line in the picture continues across the bezel at the same height and scale. The preview shows each screen's part. Raise **Space between screens** to 15 mm: the picture skips that much between the screens.
- [ ] **Across all screens, not lined up.** Remove the lined-up layout: the Note "Your picture across the screens follows Windows' arrangement" shows with **Line up screens**, and the picture is cut by pixels. The row's second line says "Follows Windows' arrangement".
- [ ] **Across all screens, a screen without a size.** Lined up, with a screen that doesn't report its size (the HDMI panel): the picture is cut from the physical layout, and that screen's part matches where and how big the Displays map draws it. The Note reads "Screen 3 doesn't report its size, so its part of the picture uses the size on Displays", with no button, and **Space between screens** can be changed.
- [ ] **Fit shows bars round the whole setup.** Set the fit to **Fit**: bars sit above and below (or at the ends of) the whole setup, never per screen.
- [ ] **A one-screen workspace.** Switch to a workspace for one screen with its own picture: only that screen changes. Switch back: its part returns without a delay. `wallpaper.set` with `across: true` for that workspace answers "A workspace for one screen can't have a picture across all screens".
- [ ] **Unplug a screen.** With a picture across all screens up, unplug a screen: the rest are cut again. A screen that touches nothing shows the whole picture, and its row reads "Not next to the other screens, so it shows the whole picture".
- [ ] **A very large picture.** A picture over 64 megapixels is cut part by part without the app growing by the size of the picture.
- [ ] **Before merge: note what Windows does.** Whether `GetWallpaper` gives back the path Seam set (with debug log on, a switch must not log "someone else changed it"), whether the picture fades when it changes, whether a slideshow or Spotlight stops when Seam sets a picture (`GetStatus`, `BackgroundType` after), and whether the desktop survives an uninstall with it on.

### Close and minimize a workspace

- [ ] **Unsaved work stays.** Type into Notepad without saving, put it in a workspace, then **Close this workspace** from the workspace's **...** menu. The list shows every window ticked, with the count on the button ("Close 4 windows"). Close: Notepad asks to save, and when you cancel, it stays open. Seam doesn't ask again.
- [ ] **Only the workspace's windows.** Open a second Chrome window that no row of the workspace describes. Close the workspace: the second window stays.
- [ ] **Not closed.** Pin one window on top and keep another out of workspace switches, with **Pins stay on switch** off, then run an elevated app of the workspace. The list says "Not closed: 1 pinned window, 1 kept out of switches, 1 running as administrator", and those three stay open after the close. Turn a row off: its window isn't in the list either.
- [ ] **Untick keeps it.** Untick one window and close: it stays. Untick all: the primary button is disabled, and its tooltip says "Tick a window to close it".
- [ ] **Changed under the list.** With the dialog open, close one listed window by hand, then choose the button: the notification says "1 had changed, so Seam left it", and no other window closed.
- [ ] **Nothing open.** With none of the workspace's windows open, **Minimize this workspace** and **Close this workspace…** on the **...** menu are dimmed with "None of its windows are open".
- [ ] **Minimize and Undo.** **Minimize this workspace** minimizes at once, and the notification "Minimized 5 windows of <name>" offers Undo for 8 seconds. Undo brings them back in their old stacking, and a window that was maximized is maximized again. Close one by hand first: Undo skips it.
- [ ] **Tray.** With no workspace in use, **Minimize this workspace** and **Close this workspace…** are grayed. With one in use, Minimize shows the balloon "Minimized 5 windows of <name>. Click to undo", and clicking it restores them. Close opens the Seam window on Workspaces with the list. With the Seam window already open it switches there. With nothing open the balloon says "Nothing of <name> is open".
- [ ] **Shortcuts.** Set **Minimize this workspace** and **Close this workspace** on Shortcuts: neither has a key by default, and **Use suggested keys** doesn't fill them. The close key opens the dialog, and with no workspace in use a notice says "No workspace in use".
- [ ] **Close other windows.** **Close other windows…** on a workspace's **...** menu lists every open window outside it, a second window of one of its apps included, but not the window of a row that is off, one held by the workspace in use on another screen, or an app under **Left alone**. The dialog says "<name> stays open". Close: the notification says "Asked 3 windows to close". It works with none of the workspace's windows open, and with nothing else open says "No other windows are open".
- [ ] **Assistants.** An MCP client has no tool that closes or minimizes. Calling `workspace.close`, `workspace.windows` or `workspace.minimize` through `seam-mcp.exe`'s pipe answers `4` ("Assistants can't do that").
- [ ] **During a switch.** Start a switch and choose Close at once: the tray answers that a switch is still running, and nothing closes.

## Settings panel

- [ ] **Open.** Choose **Open Seam** in the tray menu. The panel opens in your Windows theme on Overview, and the sidebar's status card shows the current remap state.
- [ ] **Icon.** The Seam mark shows on the title bar, the taskbar button, and both exes in Explorer.
- [ ] **Single panel.** Choose **Open Seam…** again. The open panel comes to the front and no second one starts.
- [ ] **By hand.** Close the panel and run `seam-settings.exe` directly, with Seam running and then with it closed. Each time the panel opens through the tray, and in the second case the tray starts too.
- [ ] **Tray quits.** Quit Seam with the panel open. The panel says Seam isn't running, and **Start** brings it back without restarting the panel by hand.
- [ ] **Light and dark.** Switch Windows between light and dark with the panel open. It follows straight away, and every page reads clearly in both.
- [ ] **Map.** Displays shows every screen at its real size, with amber on lined up borders. Clicking a screen flashes its number on that screen.
- [ ] **Two views.** On my desk, Displays opens on **Seam**. The 4 to 3 border is a muted dotted line with "Not on your desk" if it fits, the glued ones are dashed amber, the lined-up ones solid amber, and a border never lined up is dashed grey. The caption reads "Real sizes from each screen's EDID, joined where you lined them up". Choose **Windows**: the screens sit as in Display settings, in pixels, touching edges are plain lines, the panel and the U3477 show "18 px gap", and the caption reads "How Windows arranges them, in pixels". Switch to another page and back: the choice stays. Close and reopen the panel: it is back on Seam. Click a screen in each view: its number flashes on it.
- [ ] **Show on screens.** Press **Show on screens** on each view. Every screen goes dim with its number and model large in a corner. Seam: each edge with a link has a band, labelled "to screen 1", "to screen 1, glued" or "Not on your desk". Windows: neighbours are labelled "to screen N", and gaps "to screen N, 18 px gap". Clicks go through the overlay to the app below, and nothing takes focus (type into another app while it's up). Esc, a click, or waiting 8 seconds closes it. Press the button twice quickly: one show, not two. `layout.show` from any client other than the Seam window is refused.
- [ ] **Not on my desk.** Open the **...** of the 4 to 3 border (touching in Windows): **Not on my desk**. The row reads "Not on your desk", the map shows the dotted line, and `config.json` has `"not_on_desk": true` on it. The menu now says **On my desk**: choose it, and the border is back as before. The glued border has no **...** button. On a touching border that was never lined up, **Not on my desk** adds it with the scale 1 and offset 0, and **On my desk** removes it again.
- [ ] **Type measurements.** On Displays, **Type measurements in Line Up** is off, and `lineup_measure` is false or missing in `config.json`. Turn it on and `"lineup_measure": true` is saved. Search "cm" and "offset" finds it, and Line Up then offers M (see [Line Up aids](#line-up-aids)).
- [ ] **Remap switch.** Turn it off. Crossings stop remapping and the sidebar says paused. Turn it on and they work again.
- [ ] **Align switch.** Turn it off, then open the tray menu. **Also align Windows arrangement** is unticked. Turn it back on.
- [ ] **Rename.** Rename a desk from its **…** menu. The sidebar and tray menu show the new name.
- [ ] **Desk dates.** Finish Line Up: the border rows on Displays say "Lined up today" and **Saved desks** says "N screens, lined up today". A desk you haven't used since says "last connected" with a date in local time (check one connected just after local midnight, and one just before UTC midnight if your zone is not UTC). Set `lined_up_at` in `config.json` to a time one, three and ten days ago, and restart Seam: the text reads "yesterday", "3 days ago" and the date. Remove the field: both say plain "Lined up". Seam doesn't write `lined_up_at` for a desk that was never lined up.
- [ ] **Forget and Undo.** Forget the desk in use. The borders go to "Not lined up", the page keeps a sensible desk name, and **Saved desks** says there are none. Press **Undo** within 8 seconds and everything comes back. Forget it again, wait, and the notification goes on its own. Line up to save it again.
- [ ] **Record a shortcut.** On Shortcuts, press **Change**, then Ctrl+Alt+Shift+K. The new keys show and work from another app.
- [ ] **Recorder keys.** Press **Change** then Esc: nothing changes. Press **Change** then Backspace: the row says "Not set" and stays that way after quitting and restarting Seam. **Record** a shortcut again.
- [ ] **Shortcut problems.** Record Ctrl+Alt+K: the row warns that it types characters. Record a shortcut another app holds: the row says so and the keycaps turn red.
- [ ] **Keyboard.** Ctrl+F jumps to the command bar and Esc clears it. Tab walks the title bar, the sidebar and the page, with a ring on each control, and no ring appears after a mouse click. Space flips a switch. Left and Right change the Tray icon choice.
- [ ] **Command bar.** Type "log" and press the result under Settings. It opens that page and scrolls to the row.
- [ ] **A result scrolls to the row.** Make the panel window short enough that every page scrolls. On each page, open a command bar result for a row near the bottom and check the row is in view with some room above it, starting from the top and from the bottom of another page: Displays "Also align Windows arrangement", Windows "Pin border" and "Another window manager handles my windows", Workspaces "Other windows" (with a workspace selected), Shortcuts "Capture current windows", General "Debug log", About "Licenses" (shows the Support section) and "Include pre-releases". A result at the top of its page, such as Displays "Line up screens", opens the page at the top. Scrolling by hand afterwards works as before, and picking a page in the sidebar keeps working as it did.
- [ ] **Left-click.** Choose **Open Seam** under Tray icon, then left-click the tray icon. The panel opens. Set it back.
- [ ] **Start with Windows.** Turn it on, sign out and in. Seam starts, and the panel doesn't. Turn it off.
- [ ] **Debug log.** Turn it on, cross a border, and check `seam.log` grows. Turn it off.
- [ ] **Files.** **Open** shows the folder holding `config.json`. **Export…** then **Import…** round-trips your settings, and importing a broken file is refused with nothing changed.
- [ ] **About.** **Copy diagnostics** puts your version, Windows build, screens and borders on the clipboard, with no window titles or file paths.
- [ ] **Panel missing.** Rename `seam-settings.exe`, choose **Open Seam…**. A balloon says it's unavailable and Seam keeps running. Rename it back.

## Overview page

Run these with Seam running, on a desk with two or more screens and a workspace in use.

- [ ] **Opens at start.** Close the window and open it from the tray menu's **Open Seam**: it opens on Overview, the first item of the sidebar, with the `layout-dashboard` icon. Go to another page, close the window and open it again: it opens on Overview, not that page.
- [ ] **Status card.** From Zones, press the status card at the top of the sidebar: Overview opens. Pause the remap, then connect or fake a state where Seam is stepped aside (a full-screen game or video): the card still opens Overview each time.
- [ ] **A link still opens its page.** Run `seam-settings.exe --page workspaces`, press a link in the tray menu that opens the window, and open a command bar result for a setting on another page: each opens its own page, not Overview. `seam-settings.exe --page overview` opens Overview.
- [ ] **No help button.** Overview's header has no **?**. Its subtitle is "What Seam is doing now, and what needs you".
- [ ] **Seam isn't running.** Quit Seam with the window open: Overview shows "Seam isn't running. Start it to see this page" with **Start**, and **Start** brings it back.
- [ ] **Needs you appears and disappears.** With nothing wrong, the section isn't drawn at all. Connect a screen Seam hasn't seen: the section shows "A screen Seam hasn't seen is connected" with **Line up the new screen**, which starts Line Up, and it goes once the desk is lined up or seen. Make a shortcut fail to register (record a key another app holds, then restart Seam): "1 shortcut didn't register" names the shortcut and its keys, with "and N more" for more, and links to Shortcuts. Point the settings folder at a drive you then remove: "The settings folder isn't there" shows with "Using the copy on this PC". Each row opens its page. It has no row for a display change waiting to be kept.
- [ ] **A failed backup.** Make the backups folder unwritable (put a file named `backups` in `%APPDATA%\Seam`), then change a setting so the daily backup is tried. Needs you shows "Your settings aren't being backed up" with "The daily backup failed on ..." and the time, and the row opens General at Backups. **Back up now** on General failing the same way keeps the row, saying "The backup you asked for failed". Remove the file and make a backup: the row goes. After a good backup, a later failure also says when the last good one was made.
- [ ] **Workspace counts.** The Workspace row names the workspace and says "In use on all N screens", or "In use on screens 1 and 3" when only some have it, with the status In place. Move two windows of it and close one of its apps: the status becomes Moved, the second line reads "2 windows moved, 1 app not open" (singular for one: "1 window moved"), and **Put windows back** shows. Press **Put windows back**: the notice says how many were put back, the counts update within a moment (the closed app still counts as not open), and the button goes. With no workspace in use the row is a note with **Capture current windows**.
- [ ] **Pointer.** The Remap row has the same status word as the sidebar card, "Desk, N screens, N borders lined up", and **Pause remap** or **Resume remap**, which agree with the card. The Zones switch matches Zones and changes it. A row link opens Displays or Zones.
- [ ] **Stepped aside names the app.** Start a game or play a video full screen: the Remap row says "Stepped aside" and "NAME is full screen", where NAME is the app's own name (for example "Task Manager" or the game's), with no button, and it links to Windows. When it returns, the row is back to normal. An app whose name Windows can't read says "An app is full screen".
- [ ] **Screens.** One row per screen in number order, "1 PG32UCDM, main", with the mode ("3840 × 2160 at 240 Hz", plus ", HDR on") and, for a screen with its own workspace, ". Workspace NAME". Tiling shows "Tiling, N windows". Hover a row: its number flashes on that screen. Press a row: Screens opens with that screen chosen. A screen Windows turned off shows "is turned off in Windows", muted, with no link.
- [ ] **Night and brightness.** Night light shows its schedule and strength ("21:30 to 06:30, strength 40%", "Sunset to sunrise, strength 40%" or "No schedule, strength 40%"), with On, Scheduled or Off. **Turn on now** and **Turn off now** change it, and the Night and timing page agrees. A refusal says "Night light not changed". Brightness by time of day shows its steps ("70% at 07:30, 25% at 22:30", the first three and "and N more" for more) or the sentence about changing brightness on every screen when off.
- [ ] **Seam.** With an update downloaded, an Update row reads "Seam VERSION", "Downloaded and ready to install", with a neutral dot and **Install and restart**; the dot is not amber, which stays on About in the sidebar. While it downloads or installs the row says so and has no button. The Store copy has no Update row. The Settings folder row says "On this PC" or "Synced". "Other apps and assistants" shows only while something is connected. Turn Spotlight on and a Spotlight row shows.
- [ ] **Keyboard.** Tab goes through the rows' text links and buttons in reading order, with a ring on each, and Space or Enter on a link opens its page.
- [ ] **Older window, newer tray.** Run the window of the previous release against this tray (or the reverse): both open and show their pages, with the Workspace row falling back to "Some windows aren't where it puts them" when it has no counts.

## The 0.8 Seam window

Run these on a desk with two or more screens. Back up `config.json` first.

### Look and shell

- [ ] **Mica on.** With Windows' **Transparency effects** on (Settings > Personalization > Colors) and no contrast theme, the window's ground, title bar and sidebar show the wallpaper's tint through them, and cards stay readable. Drag the window over a bright and a dark area: the tint follows.
- [ ] **Mica off.** Turn **Transparency effects** off with the window open: it turns solid within a moment, with no restart. Turn it back on and Mica returns.
- [ ] **Title bar.** The title bar is drawn by Seam: **Back**, the mark, "Seam", the command bar and minimize, maximize and close. Drag it to move the window and double-click it to maximize. Hover the maximize button for a second: Windows' Snap Layouts flyout shows, and picking a cell snaps the window. Close, minimize and maximize work, and the window comes back at the same size.
- [ ] **Sidebar status.** The status card reads "Remap on" with the desk's name and screen count. Pause the remap from the tray: it reads "Remap paused". Press it: Overview opens, from any page.
- [ ] **Pages.** The sidebar has Displays, Zones, Windows and Workspaces, then Shortcuts, General, Help and About. Each page title has a **?** that opens its Help topic.
- [ ] **Pressed and disabled.** Hold the mouse down on a nav item, a segmented option, a layout tile and a workspace tile: each looks pressed, visibly different from rest, in light and dark. A disabled control, such as **Edge resistance** while the remap is off, is dimmed and says why.

### Command bar

- [ ] **Open.** Press Ctrl+F: the field in the title bar has focus. Type "pause": results open under it in two groups, **Actions** and **Settings**, with a footer naming the keys.
- [ ] **Run an action.** Down to **Pause Seam** and Enter: Seam pauses, and the tray icon shows the slash. Run it again to resume. **Line up screens** opens Line Up, and Esc closes it.
- [ ] **Open a setting.** Type "corner" and Enter on the setting: the Windows page opens scrolled to **Open the overview from a corner**. Esc in the field clears it and gives the focus back.
- [ ] **No match.** Type "zzzz": it says "Nothing matches. Try a shorter word".
- [ ] **Show changed settings.** Change two settings on Zones, run **Show changed settings** from the bar: only those rows show, under "Showing settings you've changed" with **Show all**. Press **Show all**: everything is back. On a page you haven't changed, it says "Nothing on this page differs from its default".

### Windows page

- [ ] **Where things are.** The Windows page has the Tiling card (with a screen choice), **Put windows back when Seam quits**, the focus and pin borders, pinned windows, **Move and resize from anywhere**, the overview corner, **Where apps open** with **Left alone**, other window managers and **Step aside for games and full-screen apps**. Zones has only layouts and snapping.
- [ ] **Per-screen tiling.** On a desk with two screens, pick screen 2 in the Tiling card and turn on the switch and a family: only screen 2 tiles, and screen 1 stays as it was.
- [ ] **Borders.** The focus and pin borders are lists with None, Windows accent or Seam amber, the colours and Custom, each with a dot. Pick Custom: the colour picker opens.
- [ ] **Move and resize.** The key list has Off, Alt, Win and Ctrl+Alt. The corner list has Off and the four corners, and going to Off and back keeps the corner you had.
- [ ] **Open it by page.** Run `seam-settings.exe --page windows`: it opens on the Windows page.

### Undo notice

- [ ] **Countdown.** On Workspaces, switch to another workspace while one is in use. One notice shows at the bottom right with **Undo** and a bar that runs down over 8 seconds. Do nothing: it goes. Switch again and press **Undo** before it ends: the first workspace is back, and a second press can't run it twice.
- [ ] **One at a time.** Do **Update from screen** and, within the 8 seconds, **Use suggested keys** on Shortcuts: the second notice replaces the first. Undo on the second clears only the keys it filled.
- [ ] **No bar without animations.** Turn off Windows' **Animation effects** (Settings > Accessibility > Visual effects): the notice shows with no countdown bar. Turn it back on.
- [ ] **No Undo where it can't.** **Put windows back** shows a plain notice with a count. **Import** asks "Replace your settings?" first and offers no Undo.

### New screen

- [ ] **Note and dot.** With `ask_new_desks` on (**Offer to line up new screens** on General), connect a set of screens Seam hasn't seen. Displays says "A screen Seam hasn't seen is connected" with **Line up the new screen**, the sidebar reads "New screen to line up", and the tray icon shows a red dot.
- [ ] **Gone with the balloon.** Once the tray's balloon about the new screens has shown, the note, the sidebar text and the dot go. Press **Line up the new screen** instead of waiting: Line Up opens.

### Tray icon states

- [ ] **On.** The icon is the Seam mark, and the tooltip says "Remap on".
- [ ] **Paused.** Choose **Pause Seam**: the mark has a slash, and the tooltip says "Remap paused". **Resume Seam** brings it back.
- [ ] **Needs you.** With a new set of screens (see above), the mark has a red dot ringed in the taskbar's colour. Switch Windows' taskbar between light and dark: the icon follows without a restart.
- [ ] **Order.** The menu order is the one in [Tray and shortcuts](#tray-and-shortcuts). The active workspace has a mark, and "moved" after it once a window has moved.

### First run

- [ ] **Shows once.** Quit Seam, set `"setup_done": false` in `config.json`, and start Seam. Open the window: a three-step dialog shows with **Line up your screens**, **Pick zone layouts** and **Capture a workspace**, and **Skip setup** and **Do it later** in the footer.
- [ ] **Steps.** **Start Line Up** opens Line Up for each screen, and the dialog moves on when you finish or cancel it. **Use these layouts** gives each screen the layout you picked. **Capture current windows** captures and shows "Seam is ready".
- [ ] **Closing.** Press **Skip setup**: `config.json` has `"setup_done": true` and it doesn't show again. Set it to `false` again and close the whole window without answering: it shows again at the next open. Esc and a click outside the dialog set it to `true`.
- [ ] **Existing users.** Remove the `setup_done` line from `config.json` and restart: the setup doesn't show, and the file is written back with `"setup_done": true`.

### Keyboard, text size and contrast

- [ ] **F6.** Press F6 in the window: the focus moves from the title bar to the sidebar to the page and around. Shift+F6 goes back. With a dialog open, it stays in the dialog.
- [ ] **Lists.** Up and Down move in the sidebar, the workspace list, Help topics, border rows and the app picker. Tab, Space and Enter reach **New empty workspace**, the workspace list and the map's screens.
- [ ] **Back.** In Help, open a topic, then press Alt+Left or the mouse's back button: the list is back. Back in the title bar does the same.
- [ ] **Text size 150%.** In Settings > Accessibility > Text size, set 150% and open the window: the text is larger on every page, with nothing cut off on Displays, Zones, Windows, Workspaces, Shortcuts and General. Set it back to 100% afterwards.
- [ ] **Contrast theme.** Turn on a contrast theme (Settings > Accessibility > Contrast themes, for example Night sky): the window uses the theme's colours, with no Mica, solid outlines, a thicker edge on the chosen workspace and a bar on the chosen border row. Every page reads clearly, and hover and pressed use the highlight colour. Turn it off and the normal look returns.
- [ ] **Narrator.** With Narrator on, the map's screens and borders are read as buttons with their names, and the workspace delay slider is read with its label and value. Known gaps, not failures: the command bar's highlighted result isn't read as you type, a colour entry with a dot has no name, and Undo notices and dialog titles aren't announced.

### Dates, redraws and open time

- [ ] **Locale dates.** Set Windows' region format to one with a different date order (Settings > Time & language > Language & region, for example English (United States) and then Norwegian). Open the desk menu on Displays, a border's date and About's release date: each follows the region, such as "9 Nov" and "Nov 9". Day-old dates still say "today" and "yesterday".
- [ ] **Open time.** Quit Seam, run `seam.exe --log`, and open the window. `seam.log` has lines for "app running", "Panel::new" and "first frame" with times. Without `--log` or `SEAM_LOG=1`, no such lines are written.
- [ ] **No flicker.** With Workspaces open and nothing changing, leave the window for a minute: it doesn't flash. A real change, such as a switch from the tray, updates it at once.

## Sidebar and Help

- [ ] **Sidebar.** Overview, Displays, Zones, Windows and Workspaces are at the top. The App group with Shortcuts, General, Help and About sits at the bottom, right above "Seam" and the version. Make the window as short as it goes: the two groups don't overlap. The update dot still shows on About.
- [ ] **Open Help.** Click Help. It starts with a Getting started section with status rows, then the topics as cards grouped by page: Pointer and borders, Line Up aids, Glue and Not on my desk, Layout views, Zones, Moving windows, Focus and Spotlight, Apps running as administrator, Pins and borders, Workspaces, Where apps open, When you sign in, Pause and full-screen apps, Shortcuts, Stream Deck, Local API, Assistants (MCP) and Updates.
- [ ] **Topics open in place.** Click a card: its text opens in the same page, with a trail at the top, **Go to setting**, a "Settings in this topic" list and a Related list. Press **Back** in the title bar, then open one again and press Alt+Left: the grid is back each time. Nothing is cut off at the window's smallest size, in light and dark.
- [ ] **Accurate.** Read each topic against the app. Glue, 60 px, G, N, M, **Show on screens** and the **...** menu all behave as the text says, and settings named there are on the page it says, such as the borders and Where apps open on Windows. Nothing in it is planned.
- [ ] **Go to setting.** In a topic, press **Go to setting**: the page opens scrolled to the row. A topic about window settings (Pins and borders, Where apps open, Pause and full-screen apps) goes to the Windows page.
- [ ] **Command bar finds topics.** Type "snap back" in the command bar: the results include Help's Workspaces topic, and opening it shows that topic. Type "stream deck", "sign-in" and "pre-releases": each lists its Help topic. Type "glue", "not on my desk", "stripes", "offset" and "show on screens": each lists its Help topic.
- [ ] **Start page.** Close the panel on Help and open it again: it opens on Overview, not Help. Run `seam-settings.exe --page help`: it opens on Help.
- [ ] **Page on an open panel.** With the panel open on Displays, run `seam-settings.exe --page help` and send `panel.open` with `{"page":"about"}`: each switches the open window to that page and brings it to the front, and no second window starts. On Zones, start a layout edit and run it again with another page: the "Discard layout changes?" dialog asks first, and Keep editing leaves the page as it was. An unknown page leaves the open window where it is.
- [ ] **About.** About has a Support section with **Copy diagnostics** and **Report a problem**, then a Seam section with **Source code** and **Licenses**, each working. The header status reads Up to date, Update available or Update ready.

## Starting and signing in

- [ ] **Safe mode.** Start Seam, and within 60 s of the start end `seam.exe` in Task Manager. Start it again and end it within 60 s once more. The third start shows the notice "Seam started in safe mode" with "It stopped twice soon after starting, so it isn't changing your screens. Click to leave safe mode", the tray menu has **Leave safe mode** at the top, and Overview has "Seam is in safe mode" first under Needs you. While it lasts: a workspace that sets the screens when its desk connects doesn't (unplug and plug in a screen), a switch with a shortcut leaves the screens as they are while the same switch from the Seam window sets them, and Brightness by time of day doesn't move at its steps. Screens still changes a setting, and Reset screens works. The first switch by shortcut shows "Seam is in safe mode, so the workspace's display settings weren't set" once, and a click on it leaves safe mode. Click the start notice (or the menu item, or the Overview button): the row and menu item go, and the brightness for now is set within a few seconds. With a stranded change (end Seam during the 15 s of a resolution change, twice more to get into safe mode), leaving puts the screens back on a worker, with the "Display settings put back after Seam stopped" notice, unless a change you just made waits to be kept: then the screens stay and `seam.log` says why. Then end Seam once and start it: no safe mode. End it twice with more than 60 s of running before the second: no safe mode either. A quit from the tray, a sign-out, and an update never count.
- [ ] **A preset in safe mode.** While safe mode is on, apply a preset with its shortcut or from the tray: the notice says "Preset not applied" and that Seam is in safe mode, and clicking it leaves safe mode. The same preset applied from Screens in the Seam window is set.

- [ ] **By hand.** Run `seam.exe` with nothing running. The tray icon appears and the Seam window opens.
- [ ] **Sign-in.** Turn on **Start with Windows**, sign out and in. Seam is in the tray and no window opens. `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` holds `"…\seam.exe" --autostart`.
- [ ] **Run key from v0.1.** Put the old value, the quoted path alone, in that key. Start Seam. The value now ends in `--autostart`.
- [ ] **Window from the panel.** Quit Seam, run `seam-settings.exe --page about`. The tray starts, and one window opens on About.
- [ ] **`--line-up` and updates.** `seam.exe --line-up` opens Line Up and no window. A restart after an update opens no window either.

## Restoring the last session

Set up first: turn on **Start with Windows** and **When I sign in** on General set to **Offer my last session**, and the debug log. Have zones on two screens.

- [ ] **Off by default.** On a fresh config **When I sign in** is **Do nothing**. Snap a few windows and wait a minute: `config.json` has no `last_session`, and the log has no `last session saved` line.
- [ ] **Saved after changes.** Turn the switch on. Snap a window into a zone, pin another on top and make a third sticky. About 30 s after the last of these, the log says `last session saved: n windows`, and `config.json` holds `last_session` under the desk, with `"pin": "top"` and `"pin": "sticky"` on those rules. Keep snapping every few seconds: no save until 30 s after you stop. Leave the PC alone for 5 minutes: no more saves.
- [ ] **Hidden.** The Workspaces page, the tray menu's Workspaces, Shortcuts and `workspaces.list` don't show a "Last session". `state.get` shows `session` with `saved_at` and `windows` for this desk, and `null` on a desk that has none.
- [ ] **Sign out and in.** Arrange Notepad, Windows Terminal and a browser in zones, pin Notepad on top, and sign out within 30 s of the last change. The log ends with `last session saved`. Sign in: about 5 s after the desktop appears, "Last session" says "Restore your last session? Click to restore". Click it with **Who reopens the apps** on Seam: missing apps start, every window goes back to its zone, and Notepad is on top with the pin border again. Windows that were already open, and anything else on screen, are left where they are.
- [ ] **No click.** Sign out and in again and let the notification go. Nothing starts and nothing moves.
- [ ] **Reboot.** Restart Windows with the same windows open. After sign-in the offer shows, and the click restores them as above. Window handles changed, so the pins come back by app.
- [ ] **Apps that start themselves.** Have Discord or another app that starts at sign-in in the session. After sign-in, click the offer: Seam uses the window that's already open, starts no second copy, and puts it in its zone.
- [ ] **Not at a hand start.** Quit Seam and start it from the Start menu: no offer. `seam.exe --updated-from x` after an update: no offer.
- [ ] **Slow shell.** If the notification can't show yet at sign-in, Seam tries again every 5 s for a minute.
- [ ] **Turned off.** Set **When I sign in** to **Do nothing**: `config.json` no longer has a `last_session` under any desk. Snap windows and sign out and in. No new save happens and no offer shows.
- [ ] **Shutdown is quick.** Sign out with many apps open: Windows doesn't list Seam as preventing sign-out. A capture that takes longer than 2 s leaves the earlier session saved, and the log says so.
- [ ] **Other desk.** Unplug to "Laptop only" and sign out and in. The offer is for that desk's own last session, or there is none.
- [ ] **API.** `session.restore` from the panel token or a Seam process runs the restore and a subscribed client gets `workspace.switched` with id `last_session`. From another client it answers error 4. With nothing saved for the desk it answers error 1.
- [ ] **Search.** Search for "sign in": **When I sign in** is found, and opening it shows the row.

## When I sign in

Set up first: turn on **Start with Windows** and the debug log. Have at least two workspaces on the desk, and one app that isn't running in the one you choose.

- [ ] **Do nothing.** On a fresh config General shows **When I sign in** as **Do nothing**, and `config.json` has `"sign_in": {"mode": "nothing", "ask": true}` under each desk Seam has seen. Sign out and in: nothing opens, nothing is offered.
- [ ] **Offer my last session.** Pick it. **Who reopens the apps** shows, `restore_session` is `true` and the desk has `"sign_in": {"mode": "last_session", "ask": true}`. Sign out and in: the last-session offer shows as before.
- [ ] **Open a workspace, Ask first on.** Pick **Open a workspace**: a **Workspace** picker and **Ask first** (on) show, **Who reopens the apps** doesn't, and the picker holds this desk's workspaces. Until you choose one the picker says **Choose a workspace** and a sign-in does nothing, and the log says `none is chosen`. Choose one, then sign out and in. A notice "Open <name>? Click to open" shows for up to 3 minutes of retries. Nothing starts or moves until the click, and the click switches as a normal switch (launch settings, stages and Other windows apply). Let it go once: nothing happens.
- [ ] **Ask first off.** Turn **Ask first** off, sign out and in. About 10 s after the taskbar is up the workspace switches with no notice, and the log says `switching to workspace <name>`.
- [ ] **Deleted workspace.** Choose a workspace, delete it on Workspaces, sign out and in. Nothing opens, Seam retries for 3 minutes, and the log then has one `sign-in workspace: gave up after 3 minutes, the workspace isn't on this desk` line.
- [ ] **Other desk.** Unplug to a desk that doesn't have that workspace and sign out and in. The same. Switching desks within the first minute makes the new desk's choice count, and a click on a notice made for another desk logs `the desk changed` and does nothing.
- [ ] **By hand.** Quit Seam and start it from the Start menu, or `seam.exe --updated-from x`: nothing opens and nothing is offered, in every mode.
- [ ] **Full-screen app.** With Ask first off, have a full-screen video in front at sign-in. Nothing opens until you leave it, then the workspace switches.
- [ ] **Paused.** Pause Seam from the tray right after sign-in, before the switch: the log says `Seam was paused, so nothing opens` at once, and resuming does not open it. With Ask first on, pause after the notice shows and click it: nothing switches.
- [ ] **Migration.** Put `"restore_session": true` in `config.json` with no `sign_in` under any desk and start Seam: General shows **Offer my last session** on each desk and `config.json` has `sign_in` on each. A desk seen later shows **Do nothing**. Pick **Do nothing** on one desk: its saved `last_session` is gone and the others keep theirs. An older client patching `restore_session` to `false` sets every desk to **Do nothing**, and `{"sign_in":{"ask":false}}` keeps the mode.
- [ ] **Per desk.** Give one desk **Offer my last session** and another **Open a workspace**: each desk keeps its own choice, and the last session is only saved on the first.
- [ ] **API.** `config.patch` with `{"desks": {"<sig>": {"sign_in": {"mode": "workspace", "workspace": "<id>", "ask": false}}}}` changes the choice and `config.get` shows it.
- [ ] **Search.** Search for "sign in": **When I sign in** is found, and opening it shows the row.

## Who reopens the apps

Set up first: set **When I sign in** to **Offer my last session** and the debug log. Check Windows' setting with `reg query "HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v RestartApps` (Settings > Accounts > Sign-in options, "Automatically save my restartable apps and restart them when I sign back in").

- [ ] **Shown with restore only.** **Who reopens the apps** shows under **When I sign in** only while it is set to **Offer my last session**, set to **Windows reopens them**, with a one-line caption that changes with the choice. `config.json` has `"restore_apps": "windows"` and `"restore_apps_saved": null`.
- [ ] **Confirm, cancel.** With Restart apps on (`RestartApps` 0x1), pick **Seam reopens them**. "Turn off Windows' Restart apps?" opens. **Cancel**: the choice stays on Windows, and `reg query` still shows 0x1.
- [ ] **Confirm, turn it off.** Pick it again and press **Turn it off**. `reg query` shows 0x0, the Sign-in options switch is off after reopening Settings, `config.json` has `"restore_apps": "seam"` and `"restore_apps_saved": 1`, and the log says `Windows' Restart apps turned off (was 0x1)`.
- [ ] **Switch back.** Pick **Windows reopens them** (no dialog). `reg query` shows 0x1 again, `restore_apps_saved` is `null`, and the log says `given back`.
- [ ] **Restore off gives it back.** Choose Seam again, then set **When I sign in** to **Do nothing**. `reg query` shows 0x1 and `restore_apps_saved` is `null`. Set it back to **Offer my last session**: the choice is still Seam, and the value is 0x0 again.
- [ ] **Stored once.** Before picking Seam, set the value to 5 (`reg add "HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v RestartApps /t REG_DWORD /d 5 /f`). Pick Seam: `restore_apps_saved` is 5. Quit and start Seam twice: it stays 5. Switch back: `reg query` shows 0x5.
- [ ] **Value missing.** Switch to Windows mode, delete the value (`reg delete "HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v RestartApps /f`), and pick Seam. `reg query` shows 0x0 and `restore_apps_saved` is `4294967295`. Switch back: the value is gone again, not 0.
- [ ] **Turned back on by hand.** In Seam mode, turn Restart apps back on in Sign-in options, then quit and start Seam. Seam leaves it on, the log says `Windows' Restart apps is on again, so apps may open twice`, `state.get` shows `restart_apps: true`, and General shows that note under the choice with **Open Sign-in options**, which opens Settings on Sign-in options.
- [ ] **Registry refused.** If writing the value fails (for example a policy locks it), the log says so, nothing crashes, and the choice stays as picked.
- [ ] **Sign in, Windows mode, Restart apps on.** Leave Notepad, Windows Terminal and a browser open in zones, one pinned, and sign out. Sign in and click the offer: Seam starts nothing. As Windows reopens the apps, each window goes to its zone and the pinned one is pinned again, within 60 s. The log says `Last session: placed n of m, never showed: ...` naming apps Windows didn't reopen, and focus isn't taken.
- [ ] **Sign in, Windows mode, Restart apps off.** Same, with Restart apps off: only apps that start themselves or are already open are placed. The rest are named in the log line after 60 s, and nothing starts.
- [ ] **Sign in, Seam mode.** With Restart apps turned off by Seam, sign out and in and click the offer: Seam starts the missing apps once each, with no second copies from Windows.
- [ ] **Sign in, Seam mode, Restart apps on by hand.** Turn it back on in Settings, sign out and in, and click the offer: apps may open twice, as the note on General says.

## Updates (GitHub build)

Needs the real minisign key in `SEAM_PUBLIC_KEY`, and a published pre-release on GitHub that's newer than the build under test. Cut `v0.2.1-beta.1` from a build with the key, mark it as a pre-release, and publish it. Test with a 0.2.0 build in a folder you can write to. Delete the pre-release afterwards.

- [ ] **No key.** On a build with the placeholder key, **Check now** ends in "This build has no update key yet, so no update can be trusted", with **Try again**. Nothing is downloaded, and `%LOCALAPPDATA%\Seam\updates\state.json` holds the same text in `error`.
- [ ] **Pre-releases off.** With **Include pre-releases** off, **Check now** says "Seam is up to date" and About shows no card.
- [ ] **Check and download.** Turn on **Include pre-releases** and press **Check now**. The card shows "Checking for updates", then "Downloading Seam 0.2.1-beta.1" with a bar, "X of Y MB" and a "0 MB" to "Y MB" range, then "Seam 0.2.1-beta.1 is ready to install" with the date, size, notes and "signature checked". The About entry in the sidebar gets an amber dot.
- [ ] **Notification.** A balloon says an update is ready, once. Click it and About opens. Quit and start Seam again: no second balloon for the same version.
- [ ] **Daily check.** Leave **Check for updates every day** on. Two minutes after Seam starts, `state.json` has a new `last_checked`, with no window and no console flash. Turn it off, restart, and wait three minutes: it doesn't change.
- [ ] **Bad download.** Change one byte of a file in `updates\<version>\` and press **Check now**. The folder is replaced and the check succeeds. Then publish a copy of the release with a broken `latest.json.minisig`: the check is refused with "The update's signature doesn't match Seam's key".
- [ ] **Install and restart.** Press **Install and restart**. Seam closes and comes back on the new version with your borders, and a balloon says "Updated to 0.2.1-beta.1". A minute later no `seam.exe.old` or `updates` folder is left.
- [ ] **Can't install here.** Put both exes in `C:\Program Files\Seam` and run from there with an update ready. **Install and restart** ends in "Can't install here" with **Download**, which opens the release page. Nothing changed.
- [ ] **Tray from another folder.** Run `seam.exe` from a second folder and `seam-settings.exe` from the first, with an update ready. **Install and restart** ends in "Seam is running from another folder, so nothing was changed". Neither tray closes and nothing starts.
- [ ] **Older release.** Stage an older signed release in `updates\<version>\`, and `--install` it. It's refused with "That isn't newer than this version of Seam".
- [ ] **Staged file swapped.** Change one byte of a staged exe right after the install starts (or use a debugger pause before the copy). Install is refused, the old version is back and the tray is running, and no `.new` file is left.
- [ ] **Rollback.** Make `seam-settings.exe` read-only and locked by another program, then install. Seam is back on the old version, the error is shown, and the tray is running.
- [ ] **On their own.** Turn on **Install updates on their own**. While you use the PC nothing happens. Leave it alone for two minutes with an update ready, and Seam restarts on the new version with the balloon. With Line Up open, it waits.
- [ ] **No network.** Turn Wi-Fi off and press **Check now**. About shows one line saying what happened, with **Try again**, and the remap keeps working.
- [ ] **Hook timing.** Compare `hook stats` across a check and an install with a run without one. Own max stays well under 1000 µs.

## Installer

Needs a `Seam-Setup` built by CI (the `installer` artifact of a run on `main`), and the previous release's setup or zip for the upgrade tests. Use a user that has no Seam, or remove `%LOCALAPPDATA%\Programs\Seam` first.

- [ ] **Fresh install.** On a user with no Seam, run the setup. There is no admin prompt, and no folder page. The Start menu has a Seam entry, Installed apps shows Seam and its version, and Seam starts from the finish page.
- [ ] **Upgrade.** Run a newer setup over an older one while Seam runs. Seam is quit and restarted, your settings are kept, and Installed apps shows the new version.
- [ ] **Built-in update.** On an installed copy, update from About. Afterwards Installed apps shows the new version, and `*.old` files stay in the folder until the next start.
- [ ] **Portable to installer.** Run the portable zip with **Start with Windows** on, then install. The portable tray is quit and the installed one runs. After signing out and in, only the installed copy starts.
- [ ] **Uninstall, keep settings.** Uninstall and answer No to the settings question. Seam is quit, and the folder, the Start menu entry, the Run value, the `*.old` files and `%LOCALAPPDATA%\Seam\updates` are gone. `%APPDATA%\Seam` is still there.
- [ ] **Uninstall, remove settings.** Answer Yes to the question. `%APPDATA%\Seam` is gone.
- [ ] **Uninstall with a portable copy owning autostart.** Install, then run a portable copy so the Run value points at it. Uninstall. The Run value is left alone.
- [ ] **Silent.** `Seam-Setup-x.y.z.exe /VERYSILENT` installs without starting Seam, and `unins000.exe /VERYSILENT` keeps your settings.
- [ ] **Store test package plus installed copy.** The dual-install guard works as before: the Store copy wins, and the banner names the installed copy.
- [ ] **Updater rollback when the new tray fails.** Stage an update, then make the new `seam.exe` unable to start, for example by replacing the staged copy with a zero-byte file after verification, in a debug build only. After install, the old version is back and running, About shows the error, and Installed apps still shows the old version.
- [ ] **Foreign download URL.** In a debug build, point an asset URL somewhere else. The check fails with "The release points somewhere unexpected" and nothing is downloaded.
- [ ] **Quit still running.** With Seam running from the installed folder, `seam-settings.exe --quit-tray` exits 0 and Seam is gone. With nothing running it also exits 0.
- [ ] **Hook timing.** Paste the `hook::log_stats` lines. Own max stays well under 1000 µs, as before.

## Release dry run (x64 and ARM64)

Needs a pre-release tag such as `v0.5.0-beta.1` pushed to my repo, so `release.yml` drafts it, and an ARM64 PC for the last three. Delete the draft and the tag afterwards.

- [ ] **Assets.** The draft holds `Seam-Setup-X.Y.Z.exe`, `Seam-Setup-X.Y.Z-arm64.exe`, `seam-X.Y.Z-windows-x64.zip`, `seam-X.Y.Z-windows-arm64.zip`, `seam.exe`, `seam-settings.exe`, `seam-arm64.exe`, `seam-settings-arm64.exe`, `latest.json` and `latest.json.minisig`, and nothing else.
- [ ] **Signature.** `minisign -Vm latest.json -P <key>` passes on the downloaded pair.
- [ ] **Manifest.** `latest.json` has `files` with the x64 `seam.exe` and `seam-settings.exe` only, and `arches` with `x86_64` and `aarch64`. Every `sha256` matches its asset (`Get-FileHash`), and the `aarch64` entries name `seam-arm64.exe` and `seam-settings-arm64.exe` as `asset`. `arches` holds exactly those two exes per build, and `seam-mcp.exe` is only under `optional` (`x86_64`, `aarch64`, with `seam-mcp-arm64.exe` as the ARM64 `asset`), so a 0.7.0 updater still accepts the manifest.
- [ ] **Machine type.** `dumpbin /headers` on the ARM64 exes, from the zip and from the installed folder, says `AA64 machine (ARM64)`. The x64 ones say `8664 machine (x64)`.
- [ ] **Zips.** Each zip holds `seam.exe`, `seam-settings.exe`, `README.md` and `LICENSE`, and its exes hash the same as that build's entries.
- [ ] **Old updater.** A 0.4.0 x64 build with **Include pre-releases** on finds the pre-release, downloads the x64 exes, and installs it.
- [ ] **ARM64 setup on x64.** On an x64 PC, `Seam-Setup-X.Y.Z-arm64.exe` refuses to install, saying it needs a different processor.
- [ ] **ARM64 install.** On the ARM64 PC, the ARM64 setup installs and Seam runs. Task Manager's Architecture column shows ARM64 for `seam.exe` and `seam-settings.exe`.
- [ ] **Switch builds.** On the ARM64 PC, install the x64 setup, then run the ARM64 one over it. Installed apps shows one Seam, the folder holds the ARM64 exes, and your settings stay. Going back the other way works the same.
- [ ] **ARM64 updater.** An ARM64 build older than the pre-release downloads `seam-arm64.exe` and `seam-settings-arm64.exe` and stages them as `seam.exe` and `seam-settings.exe` in `updates\<version>\`, and after **Install and restart** the exes are still ARM64.

## Microsoft Store build

Build and install a test package, from an elevated prompt the first time:

```
cargo build --release --workspace
pwsh packaging\pack-msix.ps1 -Sign -Install
```

Quit any GitHub copy first, unless the step says otherwise.

- [ ] **Identity.** About says "Updates come from the Microsoft Store" with **Open in Store**, which opens the Store's updates page. There's no update card and no **Check now**.
- [ ] **Updater off.** `seam-settings.exe --check-updates` and `--install 0.0.0`, run from the package folder, exit at once with nothing downloaded. The tray makes no check after two minutes.
- [ ] **Config survives.** Change a setting, quit Seam, start it again. The setting is kept.
- [ ] **Log and folder.** Turn on **Debug log**. `seam.log` is written. **Open** shows the folder under `%LOCALAPPDATA%\Packages\…\LocalCache\Roaming\Seam`, which holds `config.json` and `seam.log`. The path under the button is that one.
- [ ] **Ease setting.** Turn **Ease cursor movement between displays** off and on in Windows. Displays shows the right state each time.
- [ ] **Align arrangement.** **Align arrangement** changes the Windows arrangement from inside the package, or refuses with the same reason as the GitHub build.
- [ ] **Elevated windows.** Run an elevated window on a screen and move the pointer across a border with the remap on. The pointer crosses and nothing crashes. With zones on, a Shift-drag over the elevated window doesn't move it.
- [ ] **Shortcuts.** Ctrl+Shift+Alt+L and Ctrl+Shift+Alt+P work.
- [ ] **Start with Windows.** The switch turns the startup task on, and Windows Settings, Startup apps lists Seam as on. Sign out and in: Seam is in the tray with no window. Start it from the Start menu: the tray and the window both open.
- [ ] **Turned off in Windows.** Turn Seam off in Windows Settings, Startup apps. General shows "Turned off in Windows Settings, Startup apps" under the switch, and the switch can't be used. Turn it back on there and reopen the window.
- [ ] **Reboot.** Restart the PC with **Start with Windows** on. Seam is in the tray with no window.
- [ ] **Both installed.** With the test package installed, start the GitHub `seam.exe` from a folder. It hands over and exits, and the packaged Seam's window opens. Then quit Seam, start the GitHub copy, and start the packaged one from the Start menu. The GitHub copy quits, the packaged copy runs, and there's one tray icon.
- [ ] **Two-copies note.** While the GitHub copy's Run key or its exe is still there, the packaged window shows "Seam is installed twice. Uninstall the GitHub version to keep the Store one" on every page. Delete the GitHub copy and clear its Run key, and the note goes.
- [ ] **Import.** With a GitHub `config.json` in `%APPDATA%\Seam` and no package config (uninstall the package to clear it), start the packaged Seam. It starts with default settings, and the window shows "Import settings from your earlier Seam". **Import** brings the old settings in. Reopen the window: no offer. If the offer never shows, the package can't read `%APPDATA%\Seam`, which needs a decision.
- [ ] **Uninstall.** Remove the package. Seam leaves the tray, and the GitHub copy still starts.

### Switch back and Open alongside

Set **Switch back to the previous workspace** on Shortcuts (it has no key until you set one). Have two workspaces, A and B, with **Other windows** on Minimize in both, and a Notepad window open that neither has.

- [ ] **Nothing yet.** Restart Seam with a desk that has no previous workspace. The tray's Workspaces menu has no "Switch back" item, and the key shows the balloon "No workspace to switch back to".
- [ ] **Toggle.** Switch to A, then B. The tray's Workspaces menu starts with "Switch back to A" and a separator. Press the key: A is applied. Press it again: B. `config.json` has `previous_workspace` on the desk, and Seam keeps it across a restart.
- [ ] **Deleted.** Delete A while B is in use. The item goes from the tray menu, and the key shows the balloon again.
- [ ] **API.** `workspace.switch_back` answers `{ok: true}` and does what the key does, or error 1 with no previous workspace.
- [ ] **Stream Deck.** Put the **Switch back** action on a key and press it: the same as the hotkey.
- [ ] **Open alongside.** On A's **...** menu choose **Open alongside**. A is applied but Notepad stays where it is, though A's **Other windows** is Minimize. A's setting is still Minimize, and **Switch now** minimizes Notepad again. A is shown as Active after the alongside switch.
- [ ] **API.** `workspace.switch` with `{"name":"A","alongside":true}` leaves Notepad alone, and without `alongside` minimizes it.

## Stream Deck

Build the plugin with `pnpm install`, `pnpm build` and `pnpm run pack` in `integrations/streamdeck`. Run these with Seam running and **Let other apps control Seam** on, and the Stream Deck app open.

- [ ] **Install the packed file.** Double-click `dist\co.f3nn3x.seam.streamDeckPlugin`. Stream Deck installs it, and a Seam group with twenty-two actions appears in the action list. General in Seam lists "streamdeck" among the connected apps.
- [ ] **Switch workspace.** Drag the action to a key and pick a workspace in the dropdown, which lists the current desk's workspaces. The key shows its name. Press it: the workspace is applied, and the key lights once it's in use. Switch to another workspace by hotkey. The key goes dark.
- [ ] **Drift dot.** With the key's workspace in use, drag one of its windows away. Within a second a small amber dot shows in the key's top-right corner. Press the key: the window goes back and the dot goes. Switch to another workspace: the key goes dark with no dot. Quit Seam while the dot shows: the key says "Seam isn't running" with no dot.
- [ ] **Snap back.** Drag the action to a key. Move a window of the workspace in use and press it: the window goes back. With no workspace in use the key shows an alert.
- [ ] **Renamed workspace.** Rename the workspace in Seam, then switch to it. The key's title shows the new name. Delete it and capture one with the same name. The key still switches to it.
- [ ] **Line up screens.** Press the key. Line Up opens. Press it while Line Up is open. The key shows an alert and Line Up stays as it is.
- [ ] **Pause or resume remap.** The key reads "Remap on" and is lit. Press it. Crossings stop remapping, and the key reads "Remap paused". Press it again to resume. Pause from the tray menu instead. The key follows. With no borders lined up, the key shows paused.
- [ ] **Zones on or off.** The key follows the Zones page. Press it to turn zones off and on. Change the setting on the Zones page. The key follows.
- [ ] **Next and previous zone.** Focus a window and press each key. The window moves one zone forward or back. Press one with the desktop focused. The key shows an alert.
- [ ] **Cycle stack.** Make a stack of two windows in a zone and focus one. Press the key: the other comes on top with the focus. Press it on a window in no stack: the key shows an alert. The plugin shows version 0.8.4.
- [ ] **Rotate windows.** Put windows in two zones of the screen under the pointer and press the key: each goes to the next zone, as the **Rotate windows** shortcut does. Press it on a screen with no zones: the key shows an alert.
- [ ] **Move window.** Drag the action to a key and pick each direction in its settings. The key's title names the direction. Press it: the focused window moves that way as Shift+Win+Alt+arrows does. With nothing that way the key shows an alert.
- [ ] **Focus window.** Drag the action to a key, pick a direction and press it while an app is focused. The window that way takes focus, even though the press came from the Stream Deck. With no window that way the key shows an alert.
- [ ] **Apply layout by name.** Drag the action to a key. In its settings pick screen 1 and a layout, say Grid. The key shows "Grid". Press it: screen 1 takes the layout, as picking its tile on the Zones page does, and the key lights. With `zones.layouts` and `{"number":1}`, `current` is `grid`. The API's `zones.apply` with `{"number":1,"layout":"main + STACK"}` works too, and `{"number":1,"layout":"nope"}` answers `3`, `{}` answers `-32602`.
- [ ] **Lit state follows the Zones page.** With the Apply layout key for Grid lit, pick Rows for that screen on the Zones page. Within a second the key goes dark. Pick Grid there. It lights. Make a second key for the same layout on the screen under the pointer, and move the pointer to screen 1: it lights after the next change of layouts, since the pointer alone doesn't repaint it.
- [ ] **Screen that isn't connected.** Set a key to screen 3, then unplug down to two screens. The key goes dark and keeps its layout name, pressing it shows an alert, and its settings list screen 3 as "not connected". Plug it back in and the key works again.
- [ ] **Typed title.** Type your own title on an Apply layout key and on a Pause Seam key. The keys keep it, and clear it to get the layout name or "Pause Seam" back.
- [ ] **Pause Seam.** Drag the action to a key. It reads "Pause Seam". Press it: Seam pauses, the key lights and reads "Paused", and the tray says "Resume Seam". Press it again to resume. Pause and resume from the tray: the key follows.
- [ ] **Pause Seam in a full-screen app.** With the key not lit, start a full-screen video. The key reads "Full screen" and is not lit. Leave full screen: it goes back to "Pause Seam". With a title typed on it, the key keeps that title throughout.
- [ ] **Pause Seam while paused and full screen.** Pause Seam with the key, then start a full-screen video. The key stays lit and reads "Paused", not "Full screen". Leave full screen and resume: it goes back to "Pause Seam".
- [ ] **Apply layout while paused.** Pause Seam and press an Apply layout key: the screen's windows still move into the new zones, as the window commands still work while paused.
- [ ] **Open alongside.** In a Switch workspace key's settings tick **Open alongside**. Put Notepad outside the workspace, whose Other windows is Minimize, and press the key: the workspace is applied and Notepad stays. Untick it: pressing the key minimizes Notepad again.
- [ ] **Desk.** The key shows the active desk's name. Press it. The Displays page opens.
- [ ] **Desk change.** Unplug the U3477. The desk key and the workspace keys change to match, and a workspace key from the other desk goes dark. Replug it. They come back.
- [ ] **Seam isn't running.** Quit Seam from the tray. Every Seam key shows "Seam isn't running", and pressing one shows an alert. The workspace dropdown lists "Seam isn't running".
- [ ] **Reconnect.** Start Seam again. Within 30 s every key goes back to its own title and state without touching the Stream Deck app.
- [ ] **Off switch.** Set `api.enabled` to false in `config.json` and reload. The keys show "Other apps are off in Seam". Set it back. They recover.
- [ ] **Plugin log.** In the Stream Deck app's plugin logs for Seam, a failed press logs one line. The plugin keeps running.

## Reconnecting and sleep

- [ ] **Unplug a screen.** Unplug the U3477. The log shows `display change`, then `no saved layout for these screens`. The other screens behave as plain Windows.
- [ ] **Replug.** Replug it. The log shows `resolved 3 of 3 saved link(s)` and crossings work again without opening Line Up.
- [ ] **Sleep and resume.** Sleep the PC and wake it. The log shows `resumed from sleep`, then monitors, then `hook installed`. Crossings work.
- [ ] **Screens off.** Let the screens power off and wake them. Crossings still work.
- [ ] **Unplug with the overlay open.** Open Line Up, unplug the U3477. The log shows `overlay active: true`, every overlay closes, nothing is saved, and the app stays up.

## Scaling

- [ ] **Change scaling while running.** Set screen 1 from 125% to 150%, then back. Pixel rects stay the same, so links stay resolved and crossings land in the same place.
- [ ] **Change scaling with the overlay open.** The overlay stays full-screen on its monitor, or closes cleanly if Windows reports a display change. Note which.

## Shell

- [ ] **Explorer restart.** Run `taskkill /f /im explorer.exe`, then `start explorer`. The tray icon comes back, and crossings work throughout.
- [ ] **Second launch.** Run `seam.exe` again. No second process appears, and the Seam window opens or comes to the front.
- [ ] **Second launch, Line Up.** Run `seam.exe --line-up` while Seam is running. No second process appears, Line Up opens in the first, and the keyboard works immediately (try Tab). Press Esc.
- [ ] **`--line-up`.** Quit Seam, then run `seam.exe --line-up`. It starts with Line Up open.
- [ ] **Start with Windows.** Turn it on in General, sign out and in. Seam starts and crossings work. Turn it off, sign out and in. Seam doesn't start.
- [ ] **Pause.** Untick **Remap pointer at borders**. The log shows `hook uninstalled` and the tooltip says paused. Tick it again and crossings work.

## Staying out of the way

- [ ] **Game confining the cursor.** While a game holds the cursor with `ClipCursor`, no `remap` lines appear and the pointer stays in the game.
- [ ] **Borderless fullscreen game.** With nothing confining the cursor, crossings still remap. Note any stutter or focus change. If the game does confine it, expect the case above.
- [ ] **RDP into this PC.** Moves are injected, so no `remap` lines appear for the session.
- [ ] **RDP out of this PC.** While the pointer is in the RDP window on one screen, no remaps fire inside it. Crossing to another screen behaves normally.

## High polling mouse

Set the mouse to its highest rate, up to 8 kHz.

- [ ] **Everyday use.** Circle quickly across all borders for a minute. There's no visible stutter.
- [ ] **Hook time.** Run this and note the maximum. Expected: well under 1000 µs. Earlier runs peaked at 634 µs.

```
powershell -c "(Select-String 'hook ([0-9.]+)us' $env:APPDATA\Seam\seam.log).Matches | % { [double]$_.Groups[1].Value } | Measure-Object -Maximum -Average"
```

- [ ] **Every event.** The log writes a `hook stats` line once a minute, covering all mouse events. `own max` is Seam and should stay well under 1000 µs. `next hooks max` is other apps' mouse hooks, which Seam can't control. `events` shows your polling rate reaching the hook.
- [ ] **Spike source.** Run `seam.exe --log` for 12 minutes of normal use, then read `own_hist`, `next_hist`, `own_over_1ms` and `next_over_1ms` on the `hook stats` lines in `%APPDATA%\Seam\seam.log`. Each histogram counts events per bucket in microseconds: bucket 0 is under 1, then 1, 2-3, 4-7 and so on doubling, and the last is 2048 and up. Spikes in `own_hist` are Seam, spikes in `next_hist` are the hooks after it, and spikes in neither mean scheduling.

## Ease cursor movement off

Turn off **Settings → System → Display → Multiple displays → Ease cursor movement between displays**.

- [ ] **Warning.** Close the Seam window and restart Seam with the setting off. A balloon warns once, and the log shows `Ease cursor movement is off`. Clicking it opens Displays, which shows the alert with **Turn it on**.
- [ ] **No double warning.** With the Seam window open, pause and resume the remap. No balloon comes, because the window shows the setting itself.
- [ ] **First-run ask.** With `cursor_easing_asked` false or missing in `config.json`, open the Seam window on any page but Displays. A dashed note at the top says "Seam needs Windows' Ease cursor movement between displays…" with **Not now** and **Turn it on**. On Displays the note doesn't show, and the alert does.
- [ ] **Not now.** Press **Not now**. The note goes, `cursor_easing_asked` is true, and it doesn't come back after restarting Seam or turning the remap off and on. The Displays alert stays while the setting is off.
- [ ] **Turn it on.** Set it off again and `cursor_easing_asked` back to false. Press **Turn it on** in the note. Without signing out: the Windows Settings toggle shows on (reopen the page), the pointer crosses where it used to stop at an edge, and the log shows `cursor easing: Some(false) to Some(true), Ok(())` plus the `SPI_SETCURSORS` and `WM_SETTINGCHANGE` lines. "Turned on Ease cursor movement" shows, the alert goes, and the note never comes back. Record whether the crossing works straight away or only after a sign-out.
- [ ] **Didn't stick.** Can't be forced by hand. If **Turn it on** ever shows "Ease cursor movement left as it was" with "Windows didn't keep Ease cursor movement on", the log's `cursor easing:` line shows what the registry held afterwards, and `cursor_easing_asked` stays false.
- [ ] **Alert button.** Turn it off in Windows Settings, come back to Displays: the alert shows **Open Display settings** and **Turn it on**. **Turn it on** works as above. With it on, there's no alert.
- [ ] **State.** `state.get` has `windows_cursor_easing` false while off and true after. `cursor_easing.set` from a client without the panel's token is refused, and `{"on":false}` is refused with nothing changed.
- [ ] **Search.** Type "deadzone", "easing" and "jump": each finds "Ease cursor movement between displays", which opens Displays at the top.
- [ ] **Hide pointer while typing.** On Displays, Pointer, turn the switch on and type in Notepad: the pointer hides. Mouse settings, Additional mouse settings, Pointer Options shows the box ticked at once, with no sign-out. Turn it off in Seam and the box clears. The log has a `hide pointer while typing:` line with the setting before and after.
- [ ] **Follows Windows.** Change the box in Windows, close and reopen the Seam window or click back to it: the switch follows. `hide_pointer_typing.set` from a client without the panel's token is refused.
- [ ] **Describe what happens.** Expected: crossings where both screens have pixels at that row still remap. Elsewhere the pointer stops at the edge, because Seam only acts when a move leaves the screen across a calibrated border and lands on a physical screen. Try the top of screen 1 left of x=596, and the right edge of screen 1 below where screen 4 ends. Record what you see, then turn it back on.

## Align arrangement

Finishing Line Up with the setting on calls `SetDisplayConfig` only if the plan is accepted.

- [ ] **Refusal on this desk.** With **Also align Windows arrangement** ticked, finish Line Up. The balloon reads "Pointer remap is on. Windows arrangement unchanged. Moving screen 3 would overlap screen 1.", the log shows `arrangement result: Err("Moving screen 3 would overlap screen 1")`, and nothing moves. Moving screen 4 up for its border would take screen 3 with it, and screen 3's 7 px offset to the left would collide with screen 1.
- [ ] **Setting off.** Untick it and finish Line Up. The log shows `arrangement skipped: setting is off`.
- [ ] **Undo in Settings.** Only if an arrangement was actually applied: drag the screens back in Display settings, press Apply, and confirm the log shows `display change` and borders resolve again. If a screen no longer touches on its calibrated side, the log shows `dropped` for that border.

## Workspace app icons

Needs workspaces on this desk that hold the apps below.

- [ ] **Win32 apps.** A workspace with a few desktop apps (Notepad, Firefox, Explorer) shows each app's own icon in a 16 px row under the name, in the order of the rules. The "n windows" caption is gone. Hover an icon: the tooltip is the app name the detail table shows.
- [ ] **Store apps.** Add Windows Terminal and Calculator. Each shows its logo, not a blank or generic icon.
- [ ] **Exe gone.** Rename or uninstall an app a workspace holds. Its slot shows a grey rounded square, no error or toast, and the other icons are unaffected.
- [ ] **Exe back.** With the panel still open, rename the app back. Go to another page and back to Workspaces within a minute: still the grey square. After a minute, go away and back again: its icon shows. Staying on the page doesn't retry it.
- [ ] **Many apps.** A workspace with 12 different apps shows six icons and "+6" on one line. Two windows of the same app show one icon.
- [ ] **Light and dark.** Switch Windows between light and dark. The placeholder and the "+n" are readable in both, and icons with transparent corners show no black or white fringe.
- [ ] **150% scaling.** Set display scaling to 150%. Icons are sharp, not blurry, and still 16 logical px.
- [ ] **No stall.** Open the Workspaces page with a workspace of many apps. The page draws at once and the icons fill in a moment later.

## Screen reader names

Use Narrator (Win+Ctrl+Enter) or Accessibility Insights for Windows, and open the Seam window.

- [ ] **Sidebar.** Each row is read as its page title with "tab", and the open page as selected.
- [ ] **Pause and resume.** The button beside the remap status is read as "Pause remap" while on and "Resume remap" while paused, not as an unnamed button.
- [ ] **More menus.** On Displays, each desk's "..." is read as "More for" and the desk's name. On Workspaces, the list card and the editor's "..." read "More for" and the workspace name, or the app's name in the editor.
- [ ] **Switches.** On General, Displays, Workspaces, Zones and Updates, each switch is read as its row title with "switch" and "on" or "off", and the state changes after you press it.
- [ ] **Choices.** Each segmented control (Show zones, Left-click, Other windows, Show as and the rest) is read as a group named for its row, and each option as its own text with selected or not.
- [ ] **Nothing unnamed.** In Accessibility Insights' live tree, no button, switch or tab on any page has an empty Name.

## Window opens under the pointer

- [ ] **Each screen.** With two or more screens, put the pointer on each one in turn and open Seam from the tray (and from `seam-settings.exe --page general`). The window opens centred in that screen's work area, never partly under the taskbar, and never flashes on the primary screen first.
- [ ] **Different scaling.** With screens at different scaling (say 100% and 150%), open it on each. It's the same apparent size on both, about 1160 x 780 logical, and fully on the screen.
- [ ] **Screen left of the primary.** Place a screen left of or above the primary, so its origin is negative, and open it there. It's centred on that screen.
- [ ] **Small screen.** On a screen smaller than the window (or with a very large taskbar), the window fits inside the work area.
- [ ] **Already open.** With the window open on one screen, open Seam from another screen. The existing window comes forward where it is; it doesn't move.

## Pause and full-screen apps

Set a key for **Pause Seam** on Shortcuts and a key for **Spotlight**, turn on **Focus border** and have a workspace with an app rule in use. Turn on **Debug log** on General to see the lines.

- [ ] **Borderless full-screen game.** Start one in borderless mode. The log shows one `full-screen app in front` line with its reason. Seam's shortcuts reach the game (press the Spotlight key: the game gets it, nothing dims). Shift-drag over another screen's window shows no zones. The tray icon is grey. On leaving it (Alt+Tab or quit), the log shows one `full-screen app gone` line, the shortcuts work again, Shift-drag shows zones, the handles between snapped windows come back once, and Spotlight and the focus border are back if they were on.
- [ ] **Exclusive full-screen.** Same as above with a game in exclusive full-screen. Seam steps aside while it is in front, and everything returns when it closes or you Alt+Tab out.
- [ ] **Browser video.** Open a YouTube video and press F11, then full-screen the player. Seam steps aside, and returns when you leave full screen.
- [ ] **PowerPoint slide show.** Start a slide show. Seam steps aside, and returns when the show ends.
- [ ] **Full-screen window closes or minimizes.** With Seam stepped aside, close the full-screen window, then repeat and minimize it instead. Seam returns each time, with a single `full-screen app gone` line.
- [ ] **Display change.** With a full-screen app in front, change the display mode or unplug a screen. Seam stays stepped aside (or resumes if the app no longer covers a screen) after one line in the log.
- [ ] **Pause from the tray.** Choose **Pause Seam**. The icon turns grey, the tooltip says paused, the menu item reads **Resume Seam**, General and the sidebar say Paused, the pointer no longer remaps at borders (Windows' own movement), Shift-drag shows no zones, the shortcuts stop working, and a new window of an app with a rule opens where it opens. Switching a workspace from the tray still works. **Resume Seam** brings everything back, and the remap setting is unchanged.
- [ ] **Pause from the shortcut.** Press the **Pause Seam** key twice. It pauses, then resumes. While paused, no other shortcut works.
- [ ] **Pause from the API.** `seam.pause` with `{"on":true}`, then no params (toggles back), then `{"on":"yes"}` (answers `-32602`). `state.get` shows `paused` as `true`, then `false`.
- [ ] **A restart resumes.** Pause, quit Seam from the tray and start it again. It is not paused.
- [ ] **Paused, then a game.** Pause Seam, start a game, leave it, then resume. Nothing is left unregistered: every shortcut works after the resume. A shortcut another app holds still shows as taken on Shortcuts.
- [ ] **The log says why.** Each `full-screen app in front` and `full-screen app gone` line ends with the foreground window's class, its exe, its rect against its screen and the QUNS number. One line per change, none for each event.
- [ ] **Overlays don't count.** Press Win+Shift+S, lock with Win+L and unlock, and open the Xbox Game Bar with Win+G. With no game in front, Seam doesn't step aside for any of them (no `full-screen app in front` line). With a game in front, they don't end its step aside.
- [ ] **Game on another screen.** With two screens, start a Direct3D game on one and maximize an app with an auto-hidden taskbar on the other, then click that app. Seam doesn't step aside. Click back into the game: it does.
- [ ] **The setting off.** Turn **Step aside for games and full-screen apps** off. A full-screen app in front changes nothing: the shortcuts stay registered and Shift-drag shows zones. Pause Seam still works. Turn it on with a game in front: Seam steps aside at once.

## Quick fixes

- [ ] **Sign-in timer with Do nothing.** With every desk on **Do nothing**, sign out and in (or start Seam with `--autostart`). With **Debug log** on, no sign-in line appears and no 3-minute wait is logged. Then set one desk to **Open a workspace** within 3 minutes of the start: the workspace opens or is offered as before.
- [ ] **A refused pin.** Add an app rule with **Keep on top** for an app that runs as administrator. The log has one line that the window thread refused it. Open or close other windows: no more such lines for that window. Close the app and open it again: one more try, one line.
- [ ] **Undo of Tile with a maximized window.** Maximize a window on a screen with zones, press Tile, then click Undo in the notice. The window is back and maximized on that screen. Repeat with a layout pick on the Zones page, and with a split by the drag's keys.
- [ ] **Apply layout key.** With Stream Deck open and the key on a screen, the plugin log shows one `zones.layouts` call when the key appears, none on redraws (change another key's state or desk), and one again after pressing the key or giving a screen another layout on the Zones page.
- [ ] **Alt+drag at quit.** With Alt+drag on, hold a window with Alt and the left button, quit Seam from the tray, and let go 1 second later. The app under the pointer gets no stray click or release. A release after 2 seconds may reach it.
- [ ] **Ease value missing.** On a Windows 11 build from 22557, delete `CursorDeadzoneJumpingSetting` under `HKCU\Control Panel\Cursors` and start Seam. The log has one line that the value is missing and read as on, and only one however many times it is read.

## Keys during drags

- [ ] **Two drags in a row.** Shift-drag a window and drop it, then at once Shift-drag another and press Tab with zones showing, a few times. Each Tab steers and none reaches the app under the pointer (Notepad gets no tab).
- [ ] **Tab held past the drop.** Shift-drag a window into Notepad's zone, press Tab and keep it held, drop the window, and let go of Tab 2 seconds later. Notepad gets no tabs. Hold it 6 seconds instead: the repeats after about 5 seconds may reach it, with one `held past the drop` line in the log.
- [ ] **Alt+Tab with Alt as the show key.** Set the show key to Alt. Drag a window with Alt held: Tab opens Windows' Alt+Tab switcher and doesn't steer, Shift+Tab steps back in it, and the wheel and 1, 2, 3, 0 still steer.
- [ ] **Alt+drag steers.** With **Move and resize from anywhere in a window** on and Alt as its key, Alt-drag a window with the show key held. The wheel and 1, 2, 3, 0 steer while Alt is held, and Tab is Alt+Tab. With Win as the key, Win-drag with the show key held: the wheel, Tab and 1, 2, 3, 0 steer while Win is held, and Win+Tab or Win+1 don't reach Windows during that drag.
- [ ] **Esc on a divider handle.** Focus a terminal or Notepad, drag a divider handle, press Esc. The windows go back, and the focused app gets no Esc (a terminal's line stays, a dialog stays open). A plain Esc after the drag reaches the app again.

## State that drifts

- [ ] **A split while busy.** Keep the tray menu open, and drop a window with a split (Tab or the wheel, then a part) on a screen with zones. Close the menu: the layout is saved and the Undo notice shows. The log has no `Seam was busy, so the new layout wasn't saved` line.
- [ ] **After a restart.** With **Refit** off, snap three windows in a screen's zones, quit and start Seam, then split a zone before them with the drag's keys. Undo it: the three windows' zones are as before the split. Repeat with a pull-out.
- [ ] **A swap occupant that moves.** Drop a window on a zone that two windows share with Swap on, and drag the second one a good way off within a quarter second. It stays where you put it, and the log has one `zone swap: a window moved` line.
- [ ] **A reused handle.** With **Remember folders and pages** on and a workspace with a folder row, close that Explorer window and open other programs. The row starts its folder on the next switch, and takes no other window.
- [ ] **Alt+drag verdicts.** With Alt+drag on, hold Alt and drag a window of an app, close the app, then start it again (it may get the same process id). The first Alt+drag on the new window works at once, with no wait for the next sweep.

## Settings in a synced folder

Needs a folder on a local drive, ideally one OneDrive, Dropbox or Google Drive keeps, and a second PC (or a second Windows account) for the clash steps. Seam's settings folder is `%APPDATA%\Seam`.

- [ ] **An empty folder.** On General, open the **...** menu of the Settings folder row, choose **Keep settings in a folder...** and pick an empty folder. A notice says "Your settings are now in" and the folder's name. `config.json` is in the folder, the row shows the folder's path and "Synced. Shortcuts and this PC's own settings stay here", and the menu now has **Change folder...** and **Keep settings on this PC only** above Export and Import. **Open** opens that folder.
- [ ] **What is in the file.** Open the folder's `config.json`: it has your zones, layouts and workspaces and a `sync` entry with this PC's name. It has no `hotkeys`, `api`, `updates`, `seen`, `config_folder`, `last_seen`, `active_workspace` or `command_sealed`.
- [ ] **A folder that has settings.** Choose **Change folder...** and pick a folder with a `config.json` from another PC. A dialog asks "Use the settings in this folder?" and says when and on which PC they were saved. Press Esc: nothing changes. Choose again and press **Keep this PC's settings**: the folder's file now has this PC's settings, and `config.before-sync.json` in the folder holds the old ones. Do it a third time with **Use the folder's settings**: this PC's shared settings become the folder's, `config.before-sync.json` next to the local config holds this PC's old ones, and your shortcuts and API switch are unchanged.
- [ ] **A refused folder.** Try a network drive (or a mapped one), a USB drive and `%APPDATA%\Seam` itself. The row says "Pick a folder on this PC's own drive" or "Pick a folder other than Seam's own" and nothing changes. A folder whose `config.json` is not a settings file says "That folder has a settings file Seam can't read".
- [ ] **A change made by hand.** With Seam running, edit the folder's `config.json` in an editor and change a zone setting (for example a desk's `name`). Within about 3 seconds the Seam window shows it, and the setting is in effect. The edit doesn't need Seam to be restarted.
- [ ] **A half-written file.** Copy the first half of the folder's `config.json` over it. Nothing is applied. After about 10 seconds General shows a note that Seam can't read the file and keeps its settings, and `seam.log` (with the debug log on) has "sync: config.json in the folder can't be read". Put the whole file back: the note goes and the file is taken in.
- [ ] **A newer Seam's file.** Change `version` in the folder's file to 99. Seam doesn't take it, doesn't write the folder, and the note says the folder has settings from a newer Seam. Put the version back and the note goes.
- [ ] **The folder goes away.** Rename the folder (or pull the drive, or sign OneDrive out). The row says "Not available. Using the copy on this PC", General shows "Your settings folder isn't available, so Seam is using the copy on this PC. Changes go to the folder when it's back" with **Choose folder**, and the tray shows one balloon, "Settings folder not available". Click it: General opens. Change a setting meanwhile. Put the folder back: within about 30 seconds the note goes, and the change you made is in the folder's file. The balloon doesn't come again in the same run.
- [ ] **A clash.** On two PCs (or two Windows accounts pointing at one folder) with Seam closed on one, change the same setting differently on both, then start the second. Seam uses the folder's value and General says "Your settings changed on another PC at the same time as here..." with **Open folder**, which opens `%APPDATA%\Seam` with `config.sync-conflict-...json` selected. Press it: the note goes. Two different desks changed on two PCs merge with no note.
- [ ] **A sync app's copy.** Make a copy named `config (1).json` (or `config-OTHERPC.json`) in the folder. General says "Your sync app made another copy of your settings in the folder. Seam keeps using config.json" with **Open folder**. Seam doesn't read it. Delete it and the note goes.
- [ ] **An older Seam.** Start an older Seam on this PC (it ignores the folder), change a setting there, quit it and start this Seam. The change is in the folder's file and on the other PC.
- [ ] **What doesn't travel.** Set a shortcut and turn **Let other apps control Seam** on or off on one PC. The other PC's shortcuts and switch are unchanged. A Terminal item with a startup command on one PC opens without the command on the other.
- [ ] **A row from the other PC doesn't launch.** On one PC add an app row to a workspace and set it to **Close** the other windows. On the other PC (or after **Use the folder's settings**) the row is there with launching off and the workspace leaves other windows alone. Turn the row on: it launches on the next switch, and stays on after another change arrives from the folder. Back on the first PC the row still launches and still closes other windows, and an **Open with** typed there is still in the folder's file.
- [ ] **A desk from the other PC.** On Displays, the desk menu lists the other PC's desk as "on another PC". **Forget desks not seen in 30 days** doesn't take it.
- [ ] **Keep settings on this PC only.** Choose it: no dialog, a notice says "Settings are on this PC only again", the row shows `%APPDATA%\Seam`, and later changes don't reach the folder. The file in the folder is as it was. Choose the same folder again: the dialog finds the file.
- [ ] **Import and Export.** With a folder set, **Import...** says "Your other PCs get these settings too", and a file made by **Export...** has no `config_folder` or `sync`.

## Report back

For each failure, give the step, what you saw, and the matching lines from `seam.log`.
