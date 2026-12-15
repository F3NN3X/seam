# How it works

How Seam works, the debug log, building from source and its limits

[Back to README](../README.md) · [All docs](README.md)

For each shared border, Seam stores a linear map between the two edges, relative to each screen's own origin:

```
b = s * a + o
```

`s` is the physical scale (pixels on B per pixel on A), and `o` is the offset. Two line pairs lined up by eye solve both, so you never measure anything. Because the map is relative to each screen, it survives rearranging screens in Windows. Screens are identified by their device path, so layouts survive reboots and come back when you reconnect the same screens (home desk, office desk, and so on).

The hook runs on its own high-priority thread, so UI work can never delay mouse input. It acts when the pointer leaves a screen across a calibrated border with a physical screen on the other side, and it stops the pointer at an edge that isn't on your desk. With edge resistance on, it also holds the pointer for a moment at borders you haven't lined up, and with pointer wrap on, it brings the pointer in at the opposite edge of the desk. Everywhere else it leaves Windows' behaviour untouched. It also stays out of the way when:

- An app or game confines the pointer (`ClipCursor`).
- Input is injected (remote desktop, automation tools).
- The screens no longer touch on the same side as when you calibrated, or for glued screens, no longer face each other on that side.

Seam's own moves, such as a jump to a screen, carry a tag the hook knows, so it lets them through untouched: a jump is never remapped at a border, held by edge resistance or stopped at an edge that isn't on your desk. A jump moves the pointer with `SetCursorPos`, checks it got there, then sends one absolute move across the whole virtual screen, so apps see it.

## Debug log

Turn on **Debug log** on General, run `seam.exe --log`, or set `SEAM_LOG=1`, to append to `%APPDATA%\Seam\seam.log`: monitors, resolved borders, every remap with its time in the hook, a once-a-minute line timing all hook events (with histograms of Seam's own time and of other apps' hooks, and counts over 1 ms), hook install and removal, display changes, and arrangement results. With smart tiling on, it also counts windows placed twice or moved after you placed them, and the overview logs how long it took to first show. The Seam window logs how long it took to open, as "app running", "Panel::new" and "first frame" lines. Quit any running Seam first, because a second launch only opens the window of the first one. Logging is off by default, and then adds only an atomic load to the hook. A workspace switch logs each app it skipped and why. When `seam.log` reaches 5 MiB it becomes `seam.log.1`, replacing the one before, and a new `seam.log` starts. A line for every window move while you drag or snap is left out unless you run `seam.exe --log-trace` or set `SEAM_LOG=2`.

## Building from source

On Windows with Rust installed:

```
cargo build --release
```

This builds the tray app, `target\release\seam.exe`. To include the settings panel and the MCP server, run `cargo build --release --workspace`, which also needs CMake and the Visual Studio C++ tools. Keep `seam-settings.exe` and `seam-mcp.exe` next to `seam.exe`.

- To build the Store package, see [`packaging/README.md`](../packaging/README.md).
- To cross-compile from Linux, use `./build-cross.sh`. It needs `mingw-w64` and Rust's library sources for `-Zbuild-std`.
- `cargo test` runs the geometry and config tests on any OS.

## Limits

- Borders are found from the Windows arrangement. Screens with a gap between them there can be glued, but only when Windows has them the same way round as your desk, and Line Up only offers pairs whose edges face each other across up to 400 px with no other screen in between. A screen that faces nothing stays unreachable, as it is in Windows.
- Rotated screens work as long as Windows reports their rotated size, which it does. Mirrored screens have nothing to line up.
- "Align Windows arrangement" refuses layouts where moving one screen would break another border (some 2x2 grids). The pointer remap still works in those layouts.
- Windows of apps running as administrator are skipped by workspaces and zones, because Windows doesn't let Seam move them.
- Apps that restore their own positions when they start may move after Seam places them. Seam places a window once and doesn't fight the app.
- Workspaces open one folder per Explorer window and one page per browser window, with **Remember folders and pages** on. They don't restore a browser's other tabs or open documents.
- Close only asks. Apps with unsaved work will prompt, and those windows stay open.
- The overview can't move a window to another virtual desktop, because Windows' public interface only lets an app move its own windows there. It can take you to that desktop.
- Smart tiling and stacks leave windows of apps running as administrator alone, since Seam can't move or mark them.
- If Seam crashes or is ended from Task Manager while Scrolling has windows waiting off-screen, they stay there until Seam starts again, which brings them back.
- Night light's storage is undocumented. Seam writes the format seen on Windows 11 25H2 and build 26300, which also keeps per-device Night light values that Seam doesn't touch, and refuses a change it can't read back. A Windows update may change it.
- **Scale** uses an undocumented Windows request, since Windows has no public way to set it.
- DDC/CI is slow, and some monitors answer badly, or not at all. Seam asks a screen that missed a second time before it dims it with the veil, and **Block DDC/CI on this screen** stops it asking at all.
- Workspaces keep a screen's settings but never turn a screen on or off, because the desk is the set of screens in use and a switch that changed it would move Seam to another desk halfway.
- Switching a screen's input can make Windows drop the screen while it shows the other one, so Seam sees a new desk until it is back. A monitor with automatic input may also go back to the first input by itself.
- The tray icon is drawn at runtime.
- Contrast themes and large text sizes are supported, with a few fixed-height controls that may clip at 200% text and above.
