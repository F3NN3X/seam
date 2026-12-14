# Screens and monitors

Resolution, scale, HDR, brightness and a screen's own controls from one place

[Back to README](../README.md) · [All docs](README.md)

Under **Displays** in the sidebar sit four more pages: **Screens**, **Monitor controls**, **Color profiles** and **Night and timing**. They set what Windows keeps for each screen and what the screen keeps itself. Pick a screen at the top of the first three. [Help](shortcuts-and-control.md#help) has a topic for each.

## Screens

Set a screen's **Resolution**, **Refresh rate**, **Orientation**, **Scale**, **Use this screen** and **Main screen**, switch **HDR**, see the **Color profile** in use and move **Brightness**. **Identify screen** shows the screen's number on it. A change that can leave a screen black (resolution, refresh rate, orientation, HDR, turning a screen off) applies at once, asks **Keep these display settings?** and puts the previous settings back after 15 s, even if the Seam window closes. **Undo changes** and Esc do it at once, and so do quitting Seam, signing out and an update. **Keep changes** saves them. HDR is the exception: Windows saves it as soon as it is set, and Seam turns it back with the rest. **Scale** and **Main screen** apply at once, with Undo. Seam refuses to turn off the last screen in use.

## Display presets

**Presets**, below the screens on Screens, keeps what the screens are set to (the main screen, resolution and refresh rate, orientation, scale, HDR, color profile and brightness, but not monitor controls) under a name, for this desk. **Save current screens as preset** takes them as they are now and asks for a name. **Apply** puts a preset on the screens without switching workspaces, and a change that can leave a screen black asks **Keep these display settings?** like any other. A screen in the preset that isn't connected is skipped, and the notice says what was set and what was skipped. The **...** menu has **Update from screens**, **Rename**, **Set shortcut** (which opens Shortcuts at the preset's row) and **Delete**, with Undo. The tray menu's **Display presets** submenu, shown while the desk has any, applies one too. A preset has no shortcut until you set one. Presets stay on this PC: the settings folder and a settings export leave them out.

## Screen details

**Details** on Screens, closed to begin with, shows what the screen reports about itself in its EDID (model, serial number, when it was made, size, native mode, refresh range, HDR brightness, how much of sRGB and DCI-P3 it covers, and its input), and **Copy details** puts them on the clipboard as text. A field the screen doesn't report is left out.

## Recent changes

At the bottom of **Screens**, **Recent changes** lists the last 20 display changes Seam made (resolution, refresh rate, orientation, scale, HDR, turning a screen off, the main screen and a screen's default color profile): what changed on which screen, from what to what, and whether it came from Screens, a workspace, a desk connecting, a preset, Undo, Undo changes or Reset screens. **Revert** puts the earlier value back, and a risky one waits in the **Keep these display settings?** dialog as usual. It isn't offered while the screen isn't connected or the value is already what it was. Brightness changes aren't listed, and the open list says so. A color profile goes back only while the screen still has it. The list is kept on this PC only.

## Safe mode

If Seam stops without a clean quit twice in a row, each time within a minute of starting, the next start is in safe mode: a notice says "Seam started in safe mode", and Seam changes no screen by itself. Workspaces don't set the screens when their desk connects or when you switch to them with a shortcut, and a preset applied from a shortcut or the tray isn't applied (one applied from the Seam window is), brightness by time of day waits, and the screens a stopped Seam left changed aren't put back. What you do by hand on **Screens**, **Reset screens**, remap, zones and your workspaces' windows work as usual. **Leave safe mode** in the tray menu, in the notice, on **Overview** or in `app.safe_mode` ends it and does what the start would have done (the screens a stopped Seam left changed are put back, unless a change is waiting to be kept). A switch that skips a workspace's display settings says so once.

## Reset screens

When a change has left a screen black or unusable, press **Ctrl+Win+Shift+R** or choose **Reset screens** in the tray menu. It needs no dialog and doesn't depend on the Seam window. A change that waits to be kept goes back at once, as it does after 15 s. Otherwise the screens go back to the display settings Windows has saved (modes, places and which screens are on), the last scale or main screen change goes back, and software dimming comes off until the schedule's next change. A notice, "Screens reset", says what went back. It doesn't change HDR, color profiles, hardware brightness, monitor controls or Night light, which Seam keeps no earlier value for, and if the screens are still being changed after 2 s it runs without waiting for them. The shortcut can be changed or cleared on Shortcuts.

## Monitor controls

![The Monitor controls page: the controls a screen reports over DDC/CI, with contrast, color preset, gains, input and an Advanced section](images/monitor-controls.png)

What a screen says it can do over DDC/CI: **Contrast**, **Color preset**, **Sharpness**, the red, green and blue gains, **Volume**, **Mute**, **Input** and so on. Only controls with a name show; **Show controls without a name** adds the rest, and **Read controls again** asks the screen once more. **Advanced** sets the **Lowest brightness** and **Highest brightness** for a screen that lights up differently, the **Brightness code**, **Block DDC/CI on this screen** and **Add a control by code**. A laptop's own screen takes brightness through Windows. A screen that doesn't answer over DDC/CI gets a veil instead: a dark layer you can click through, never fully black. **Raise brightness**, **Lower brightness** and **Turn displays off** are on Shortcuts, with no keys until you set them, and **Brightness step** there (5%, 10% or 20%, 10% by default) is how far each key moves it. Seam asks the screens from one worker and sends only the latest value while a slider moves, so a slow monitor never holds up the pointer.

## Color profiles

Lists the .icc and .icm profiles tied to a screen, in file name order with the default marked and where each comes from (for you or for everyone). **Add profile** installs a file in Windows, and **Make default** switches the screen's colors at once, with Undo. A profile's **...** menu has **Show in folder**, **Remove from this screen** and **Remove from Windows**, which asks first because it deletes the file for other accounts on this PC too. **Use my settings for this screen** picks between your profiles and the ones Windows sets for every account, and a screen with HDR has an **HDR color profile**.

## Display settings in workspaces

A workspace can set the screens when you switch to it. It is off until you turn on **Set screens when switching** under **Display settings** on the workspace's page, and a checklist says what it keeps: main screen, resolution and refresh rate, HDR, color profile and brightness to begin with, and orientation, scale and monitor controls if you tick them. **Update from screens** takes what is set now, and on the desk's default workspace **Also when these screens connect** sets it when the desk's screens are plugged in. Changes that can blank a screen wait in one **Keep these display settings?** for the whole set. These settings are kept on this PC only. See [Workspaces](workspaces.md#workspaces).

## Input switching

On **Monitor controls**, a screen that lists two or more inputs can keep a pair and a shortcut: **Switch input with a shortcut** takes a **First input**, a **Second input** and a **Shortcut**, and the key sends the screen to the other input (to the first when Seam can't read the one shown). Shortcuts has a **Switch screen 1's input** row for each screen with a pair, with no suggested keys, the tray menu has a **Switch input** submenu, Stream Deck has a Switch input key, and `input.switch` does it from the API. A screen may drop out of Windows while it shows its other input, and Seam then sees a new desk until it is back. A failed switch from a key or the menu shows an "Input not switched" notice.

## Quick panel

Set **Clicking the tray icon** on General to **Opens the quick panel**, and a left click on the tray icon opens a small panel at the taskbar with **Brightness** for all screens (**All screens**) and for each screen, the controls you tick under **Show in the quick panel** on Monitor controls, **Switch input**, **Night light** with its **Strength**, a **Workspace** list, **Turn displays off** and **Open settings**. The mouse wheel over a slider moves it by 2. It closes when you click away or press Esc. Right-click still shows the menu.

## Color temperature, wake and linked brightness

A screen that lists **Color temperature** has a slider for it, and a screen that lists power has a **Wake screen** button for waking it from standby. **Keep each screen's offset**, in the **All screens** section of Monitor controls, makes **All screens** move every screen by the same amount instead of setting them to one value.

## Scroll on the tray icon

**Scroll on the tray icon changes brightness**, on General and off by default, moves every screen by the **Brightness step** for each notch of the mouse wheel over Seam's icon, and shows the level in the icon's tip. It is off while Seam is paused, and the wheel is taken only when the taskbar is under the pointer.
