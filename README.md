<div align="center">

<img src="packaging/Assets/Square44x44Logo.targetsize-256.png" alt="Seam" width="128" height="128">

# Seam

**Line up your screens on Windows 11, then put your windows where you want them.**

Screens of different sizes and positions never meet the way they stand on your desk, so the pointer jumps when it crosses from one to the next. Seam learns where your screens physically meet and carries the pointer across there. Around that it adds tools for the windows and screens themselves: zones and stacks to snap windows into, an overview of every window, workspaces that put your apps back, and controls for brightness, color and Night light. It is a small tray app for Windows 11 on x64 and ARM64.

[![Latest release](https://img.shields.io/github/v/release/F3NN3X/seam?style=flat-square&cacheSeconds=3600)](https://github.com/F3NN3X/seam/releases/latest)
[![CI](https://github.com/F3NN3X/seam/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F3NN3X/seam/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](LICENSE)
[![Downloads](https://img.shields.io/github/downloads/F3NN3X/seam/total?style=flat-square&cacheSeconds=3600)](https://github.com/F3NN3X/seam/releases)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4?style=flat-square)

[Download](https://github.com/F3NN3X/seam/releases/latest) | [Features](#features) | [Docs](docs/README.md) | [FAQ](docs/faq.md) | [API](docs/api.md) | [Changelog](CHANGELOG.md)

![Seam's Overview page: what Seam is doing now, with a row each for the workspace, the pointer, the screens and brightness](docs/images/overview.png)

</div>

## Highlights

- The pointer crosses exactly where your screens physically meet, even when their sizes and sharpness differ
- Hold Shift while you drag a window to snap it into a zone, or stack several windows in one zone
- Tile new windows for you, or see every window on every screen at once in the overview
- Save your windows as a workspace and put them back with one shortcut, per desk and even per screen
- Set resolution, scale, HDR, brightness and a screen's own controls from one place, with a safety timer that undoes a change that blanks a screen
- Brightness, Night light and light and dark mode on a schedule
- Jump the pointer to another screen, find it with a shake, or wrap it from one edge of the desk to the other
- Shortcuts for nearly everything, a Stream Deck plugin, a local API and an optional connection for AI assistants

## Screenshots

<table>
<tr>
<td width="50%"><img src="docs/images/displays.png" alt="The Displays page with the physical layout of the screens and the pointer settings" width="100%"><br>Line up your screens and set how the pointer crosses</td>
<td width="50%"><img src="docs/images/jump-card.png" alt="The Jump card on the Displays page" width="100%"><br>Jump the pointer to another screen</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/zones.png" alt="The Zones page with a layout preview and the snapping options" width="100%"><br>Pick a layout for each screen</td>
<td width="50%"><img src="docs/images/windows.png" alt="The Windows page with tiling, borders, pinned windows and cycling" width="100%"><br>Tile, pin and cycle your windows</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/workspaces.png" alt="The Workspaces page with an editable table of apps" width="100%"><br>Save your windows as a workspace</td>
<td width="50%"><img src="docs/images/monitor-controls.png" alt="The Monitor controls page with contrast, color preset and input" width="100%"><br>Use a screen's own controls</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/night-and-timing.png" alt="The Night and timing page with brightness, Night light and theme schedules" width="100%"><br>Set brightness and Night light by time</td>
<td width="50%"><img src="docs/images/shortcuts.png" alt="The Shortcuts page with keys grouped by section" width="100%"><br>Give nearly everything a shortcut</td>
</tr>
<tr>
<td colspan="2" align="center"><img src="docs/images/help.png" alt="The Help page with topics for each part of Seam" width="50%"><br>Find help for each page</td>
</tr>
</table>

## Features

**Pointer and screens**

- [Pointer and borders](docs/pointer-and-screens.md#pointer-and-borders): Line Up two screens so the pointer crosses where they physically meet, with glue, Not on my desk, edge resistance and saved desks
- [Wrap the pointer at the edges](docs/pointer-and-screens.md#wrap-the-pointer-at-the-edges): Move off one outer edge of the desk and come back in at the opposite one
- [Hide pointer while typing](docs/pointer-and-screens.md#hide-pointer-while-typing): Turn Windows' own hide-while-typing setting on or off from Displays
- [Jump to a screen](docs/pointer-and-screens.md#jump-to-a-screen): A preview of every screen, to put the pointer on one with a click or a key
- [Find the pointer](docs/pointer-and-screens.md#find-the-pointer): A ring or a dimmed screen where the pointer is, shown on a shake or a key, and a ripple at clicks

**Windows and zones**

- [Zones](docs/windows-and-zones.md#zones): Pick a layout for each screen, hold Shift while you drag a window, and let go over a zone to snap it in
- [Rotate windows across screens](docs/windows-and-zones.md#rotate-windows-across-screens): Move the windows on each screen to the next screen, and back with Shift
- [Where apps open](docs/windows-and-zones.md#where-apps-open): Put an app in a place on a screen whenever it opens, with or without a workspace
- [Stacks](docs/windows-and-zones.md#stacks): Several windows in one zone, one on top, and a key to bring the next one forward
- [Smart tiling](docs/windows-and-zones.md#smart-tiling): Tile the windows you open on a screen, with Smart, Columns, Rows, Main + stack, Three columns, Grid and Scrolling
- [Overview](docs/windows-and-zones.md#overview): Every window on every screen at once, with search, desktop jumps and drag to a zone
- [Window control](docs/windows-and-zones.md#window-control): Move, focus, swap and resize windows by direction on your desk, with Focus on this window and Spotlight
- [Cycling windows](docs/windows-and-zones.md#cycling-windows): Go to the next or previous window of the app that has focus, across every screen
- [Pins and borders](docs/windows-and-zones.md#pins-and-borders): Keep a window on top or out of workspace switches, with a focus border and a pin border

**Workspaces**

- [Workspaces](docs/workspaces.md): Save which app is on which screen and in which zone, and put them back with a switch, a shortcut or the tray
- [The editor](docs/workspaces.md#the-editor): Edit a workspace's table of apps, with each change saved at once and Undo
- [Live status](docs/workspaces.md#live-status): See how each app is doing now, with Put windows back for what moved
- [A new desk can start with another desk's workspaces](docs/workspaces.md#a-new-desk-can-start-with-another-desks-workspaces): Copy workspaces from a desk with the same number of screens, each app to the screen in the same place
- [Folders, web links, terminals and editor folders](docs/workspaces.md#folders-web-links-terminals-and-editor-folders): Start more than apps when a workspace switches
- [Startup commands](docs/workspaces.md#startup-commands): Run a command you type when a switch starts a terminal, kept on this PC only
- [Export and import](docs/workspaces.md#export-and-import): Share a workspace as a file, with launching off until you tick each app
- [Display settings](docs/workspaces.md#display-settings): Set the screens when you switch to a workspace
- [Wallpapers](docs/workspaces.md#wallpapers): Give each workspace its own wallpaper for each screen
- [When you sign in](docs/workspaces.md#when-you-sign-in): Do nothing, offer your last session, or open a workspace when Seam starts at sign-in

**Screens and monitors**

- [Screens](docs/screens-and-monitors.md#screens): Resolution, refresh rate, orientation, scale, HDR, main screen and brightness, with a 15 second safety timer
- [Display presets](docs/screens-and-monitors.md#display-presets): Save what the screens are set to under a name and apply it from a shortcut, the tray or Screens
- [Screen details](docs/screens-and-monitors.md#screen-details): What a screen reports about itself, with a button to copy it
- [Recent changes](docs/screens-and-monitors.md#recent-changes): The last 20 display changes Seam made, each with Revert
- [Safe mode](docs/screens-and-monitors.md#safe-mode): After two quick stops in a row Seam changes no screen by itself until you leave safe mode
- [Reset screens](docs/screens-and-monitors.md#reset-screens): One shortcut or tray item that puts the screens back when a change left one black
- [Monitor controls](docs/screens-and-monitors.md#monitor-controls): Contrast, color preset, gains, volume, input and more over DDC/CI, with a veil for screens that do not answer
- [Color profiles](docs/screens-and-monitors.md#color-profiles): The color profiles tied to a screen, with Make default, Add profile and Remove
- [Display settings in workspaces](docs/screens-and-monitors.md#display-settings-in-workspaces): A workspace can set the screens when you switch to it
- [Input switching](docs/screens-and-monitors.md#input-switching): Keep a pair of inputs on a screen and switch between them with a shortcut, the tray or Stream Deck
- [Quick panel](docs/screens-and-monitors.md#quick-panel): A small panel at the taskbar with brightness, Switch input, Night light, workspaces and Turn displays off
- [Color temperature, wake and linked brightness](docs/screens-and-monitors.md#color-temperature-wake-and-linked-brightness): A slider for color temperature, a Wake screen button, and All screens that moves every screen by the same amount
- [Scroll on the tray icon](docs/screens-and-monitors.md#scroll-on-the-tray-icon): Turn the mouse wheel over the tray icon to change brightness on every screen

**Night and timing**

- [Brightness by time of day](docs/night-and-timing.md#brightness-by-time-of-day): Up to 12 steps of time and level for every screen with brightness, with a smooth transition
- [Night light](docs/night-and-timing.md#night-light): Turn Windows' Night light on or off, with its strength and schedule
- [Light and dark mode](docs/night-and-timing.md#light-and-dark-mode): Switch Windows' app and system theme at set times or with Night light
- [Screen timeout](docs/night-and-timing.md#screen-timeout): How long Windows waits before it turns the screens off

**Shortcuts and control**

- [The Seam window](docs/shortcuts-and-control.md#the-seam-window): Mica backdrop, Overview page, command bar, Undo notices, synced settings folder, backups and first-run setup
- [Shortcuts](docs/shortcuts-and-control.md#shortcuts): Global shortcuts with their own page, filter, clash warnings and suggested keys
- [Show Seam's shortcuts](docs/shortcuts-and-control.md#show-seams-shortcuts): A sheet of the shortcuts that are set, over the screen the pointer is on
- [Tray menu](docs/shortcuts-and-control.md#tray-menu): Status, workspaces and the main actions, with three icon states
- [Pause and full-screen apps](docs/shortcuts-and-control.md#pause-and-full-screen-apps): Seam steps aside for games and full-screen apps, and Pause Seam pauses everything by hand
- [Help](docs/shortcuts-and-control.md#help): Topics for each part of Seam, with a button to the setting
- [Accessibility](docs/shortcuts-and-control.md#accessibility): Keyboard regions, text size, contrast themes and screen readers

**Integrations**

- [Stream Deck](docs/integrations.md#stream-deck): A plugin that puts workspaces, layouts, Jump, pins and more on keys
- [Local API](docs/integrations.md#local-api): A per-user pipe for tools on this PC to read status and control Seam
- [Assistants (MCP)](docs/integrations.md#assistants-mcp): Let an AI assistant read status and switch workspaces, behind two switches that are off by default

## Install

Download `Seam-Setup-X.Y.Z.exe` from [Releases](https://github.com/F3NN3X/seam/releases/latest) and run it. It installs for you only, with no admin prompt. A portable zip is on the same page. Seam runs on Windows 11, x64 and ARM64.

More in [Getting started](docs/getting-started.md)

## Documentation

- [Getting started](docs/getting-started.md): Install, updates, first run and where things are
- [Pointer and screens](docs/pointer-and-screens.md): Line Up, wrapping, Jump and Find the pointer
- [Windows and zones](docs/windows-and-zones.md): Zones, stacks, tiling, the overview and window control
- [Workspaces](docs/workspaces.md): Save your windows and put them back
- [Screens and monitors](docs/screens-and-monitors.md): Resolution, scale, HDR, brightness and monitor controls
- [Night and timing](docs/night-and-timing.md): Brightness, Night light, theme and screen timeout schedules
- [Shortcuts and control](docs/shortcuts-and-control.md): The Seam window, shortcuts, tray menu, help and the shortcuts reference
- [Integrations](docs/integrations.md): Stream Deck, the local API and assistants
- [API](docs/api.md): The local API in full
- [FAQ](docs/faq.md): Common questions and troubleshooting
- [How it works](docs/how-it-works.md): The debug log, building from source and limits

## License

Copyright (C) 2026 F3NN3X

Seam is free software under the [GNU General Public License, version 3](LICENSE) only. It comes with no warranty. Versions up to 0.18.0 were released under the MIT license and stay under it.
