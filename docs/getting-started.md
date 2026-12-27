# Getting started

How to install Seam, keep it up to date, run it for the first time and find your way around

[Back to README](../README.md) · [All docs](README.md)

## Install

| | Download | Notes |
|---|---|---|
| **Installer** (recommended) | `Seam-Setup-X.Y.Z.exe` from [Releases](https://github.com/F3NN3X/seam/releases) | For you only, no admin prompt. Adds Seam to the Start menu and to Installed apps. |
| **Portable zip** | `seam-X.Y.Z-windows-x64.zip` from the same page | Unzip it and keep the exes together. |
| **Microsoft Store** | Once it's live | The Store updates it, and winget finds it through the `msstore` source. |

Each comes in two builds. **x64** is for most PCs. **ARM64** (`Seam-Setup-X.Y.Z-arm64.exe`, `seam-X.Y.Z-windows-arm64.zip`) is for PCs with an ARM processor, such as Snapdragon laptops. The x64 build runs on those too, emulated. Both installers use the same folder, so running the other one's setup switches your install over, and the updater keeps each build on its own architecture.

The installer and the zip are unsigned, so Windows SmartScreen warns about an unknown publisher the first time. Choose **More info**, then **Run anyway**. See [Troubleshooting](faq.md#troubleshooting). To update the zip by hand, download the new zip, quit Seam, and replace the exes.
See [Updates](#updates).

## Updates

Seam has a built-in updater that only installs releases signed with Seam's key. It checks once a day, and About shows the result of each check. On About, **Check now** checks at once, **Check for updates every day** (on) turns the daily check off, **Install updates on their own** (off) installs a new release only while you are away from the computer and tells you after, **Include pre-releases** (off) takes pre-release versions too, and **Release notes** opens the release page before **Install and restart**. The Microsoft Store build has one row, **Open in Store**, and the Store updates it.

## First run

1. In **Settings > System > Display > Multiple displays**, turn on **Ease cursor movement between displays**. Seam relies on it, and its Displays page has **Turn it on** while it's off.
2. Run `seam.exe`. It lives in the tray, and opens the Seam window when you start it yourself, with a three-step setup on a new install (see [The Seam window](shortcuts-and-control.md#the-seam-window)) that covers the next three steps. At sign-in it starts in the tray only. On a new set of screens it asks once, unless you turn off **Offer to line up new screens** on General.
3. **Line up your screens.** Choose **Line Up Screens...** in the tray menu, or press Ctrl+Shift+Alt+L. For each border, the reference screen shows two coloured lines. On the neighbouring screen, drag the matching lines until each one runs straight across the bezel:
   - **Grab a line** to move just that line. This sets the scale.
   - **Drag anywhere else** to move both lines. This sets the height.
   - Arrow keys nudge the selected line (Shift moves 10 px, Ctrl moves both). Tab switches lines. R resets to the guess from your screens' EDID.
   - The pointer already follows your lines while you adjust, so move it across the border to check.
   - **G** glues a pair that touches on your desk but has a gap in Windows. Line Up asks about each such pair after the touching borders. Pairs whose sizes put them side by side start glued, and the rest start off and are skipped unless you press G. Glued screens get the same two lines, and you line them up as they stand on your desk. G on a pair that touches in Windows makes the pointer rest at that edge until you push past it.
   - **N** marks two screens that touch in Windows but not on your desk. The lines dim, and Seam stops the pointer at that border instead of letting it cross. Press N again to undo it.
   - Each step names both screens with their model, such as "Line up screen 3 (HDMI) with screen 4 (U3477)", and says which way to move each line, such as "straight below" or "level with".
   - A band of faint diagonal stripes runs along the shared edge on both screens, 10 mm apart on the desk. If they run on straight across the edge, the screens are lined up. If they step, the offset is off, and if the spacing changes, the scale is off. Screens that report no size get no stripes.
   - **M** types the offset instead of dragging, when **Type measurements in Line Up** is on in the Pointer card on Displays. It asks how many cm screen B's top (or left) edge sits below (or to the right of) screen A's, and moves the lines to match. Tab flips below and above, Enter applies and Esc closes the field. It needs both screens to report their size.
   - **Enter** goes to the next border, or finishes after the last one. **Backspace** goes back, **Esc** cancels.
4. **Pick zone layouts.** Open **Zones**, pick a layout for each screen, and hold Shift while you drag a window.
5. **Capture a workspace.** Arrange your windows, open **Workspaces**, and press **Capture current windows**. Give it a shortcut on the Shortcuts page.

When you finish Line Up, Seam saves the layout for that exact set of screens and turns on the remap. The **Help** page in the Seam window repeats these steps, with a button to each page.

## Where things are

- **The tray icon** sits by the clock and shows whether Seam is on, paused or needs you. Right-click it for the menu. Left-click opens Seam, starts Line Up or opens the quick panel, whichever you set with **Clicking the tray icon** on General. See [Tray menu](shortcuts-and-control.md#tray-menu).
- **The Seam window** holds the settings. Open it from **Open Seam** in the tray menu, or run `seam.exe` again. Its sidebar has Overview, Displays (with Screens, Monitor controls, Color profiles and Night and timing under it), Zones, Windows, Workspaces, Shortcuts, General, Help and About, and Ctrl+F finds a setting or an action. See [The Seam window](shortcuts-and-control.md#the-seam-window).
- **The quick panel** is a small panel at the taskbar with brightness, Night light and your workspaces. Set **Clicking the tray icon** to **Opens the quick panel**. See [Quick panel](screens-and-monitors.md#quick-panel).
- **Shortcuts** work anywhere in Windows, even with the Seam window closed. **Show Seam's shortcuts** lists the ones that are set. See [Shortcuts](shortcuts-and-control.md#shortcuts).

## Stream Deck plugin

Download `co.f3nn3x.seam.streamDeckPlugin` from the release page and open it. The Stream Deck app installs it and adds a Seam group to the action list. To build it yourself, run `pnpm install`, `pnpm build` and `pnpm run pack` in `integrations/streamdeck`. The packed file lands in its `dist` folder.
