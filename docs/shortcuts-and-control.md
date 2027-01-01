# Shortcuts and control

The Seam window, shortcuts, the tray menu, pausing, help and accessibility

[Back to README](../README.md) · [All docs](README.md)

## The Seam window

Open it from the tray menu's **Open Seam**, or by running `seam.exe` again. It has Mica, the translucent Windows 11 backdrop, when Windows' **Transparency effects** is on and no contrast theme is. Otherwise it is solid. It draws its own title bar, with **Back**, the command bar and the window buttons, and hovering the maximize button still shows Windows' Snap Layouts.

- **Overview.** The window opens on **Overview**, the first item of the sidebar, and so does the status card at the top of the sidebar. It shows what Seam is doing now, one section each for **Needs you** (only while something does: a new screen to line up, changes that aren't being saved, a backup that failed, shortcuts that didn't register, a settings folder that isn't there), **Workspace** (with how many windows moved and how many apps aren't open, and **Put windows back**), **Pointer**, **Screens**, **Night and brightness** and **Seam**. Each row links to the page that owns it, and has at most one quick action. A launch for a page, such as a link in the tray menu or a command bar result, still opens that page. Overview has no settings of its own and no **?**.
- **Pages.** The sidebar lists **Overview**, then **Displays**, with **Screens**, **Monitor controls**, **Color profiles** and **Night and timing** under it, then **Zones**, **Windows** and **Workspaces**, then **Shortcuts**, **General**, **Help** and **About** under App. The status card at the top reads "Remap on" or "Remap paused" with the desk's name and screen count, or "New screen to line up", and opens Overview. Every page title but Overview's has a **?** that opens its Help topic.
- **Where settings are.** Displays has the pointer and the desk's borders, and the four pages under it have what each screen shows, does and keeps (see [Screens and monitors](screens-and-monitors.md#screens-and-monitors)). Zones has layouts and snapping. **Windows** has smart tiling, borders and pins, moving and resizing, the overview corner, **Where apps open** with **Left alone**, other window managers and **Step aside for games and full-screen apps**. Workspaces has workspaces. Shortcuts has the keys. General has startup, other apps and assistants, the debug log, Export and Import, and backups. About has the version and updates.
- **Command bar.** The field in the title bar, or **Ctrl+F**, finds things as you type, in two groups: **Actions** (up to four) and **Settings** (up to five). Up and Down move, Enter runs an action or opens the page and scrolls to the setting, and Esc clears it. The actions are Switch to a workspace, Put windows back, Capture current windows, Line up screens, Pause pointer remap, Pause Seam, **Show changed settings** and Copy diagnostics, with their keys shown when set.
- **Show changed settings** filters the page you are on to the settings that differ from their default, under "Showing settings you've changed" with **Show all**. A page with none says "Nothing on this page differs from its default". Layouts, app rules and the rows kept per screen or per desk can't be compared, so they are hidden while it's on.
- **Undo.** Every Undo shows in one notice at the bottom right with an 8 second countdown bar, one at a time: a new one replaces the one showing. The bar is left out when Windows' **Animation effects** is off. **Put windows back** shows a plain notice with the count, and **Import** asks first, because it replaces everything, and has no Undo.
- **Settings in a synced folder.** On General, in **Files and troubleshooting**, the **...** menu of the Settings folder row has **Keep settings in a folder...**. Pick a folder that a sync app such as OneDrive, Dropbox or Google Drive keeps, and your settings follow you to another PC and survive a reinstall. The folder has to be on this PC's own drives: a network share or a removable drive is refused. What syncs is every preference, plus each desk's borders, zones, layouts, workspaces and rules. What stays on this PC is shortcuts, the API and assistant switches, update choices, Windows' Restart apps setting, and what only this PC knows (which desk was last in use, the last session, the workspace in use). A startup command never goes into the folder. A row that comes in from the folder, with an app, item, **Open with** or folder or page this PC hasn't accepted, arrives with launching off, and a workspace that closes other windows arrives leaving them: turn the row on (or set the workspace) here, and this PC accepts it. Seam watches the folder and takes in a change from another PC within a few seconds. If both PCs changed the same setting at the same time, the folder's version wins, this PC's is kept in `config.sync-conflict-...json` in the settings folder, and General says so. If the folder isn't there (drive gone, OneDrive signed out), Seam uses the copy on this PC, shows a note on General and one notice in the tray, and catches up when the folder is back. **Keep settings on this PC only** stops syncing and leaves the file in the folder as it is. The local `config.json` always stays complete, so Seam works with the folder gone.
- **Backups.** General has a **Backups** section. Seam keeps a copy of all your settings in `%APPDATA%\Seam\backups` before each update, import and restore, and one a day for a week, plus one when a newer Seam first moves your settings forward and one when they didn't load. **Back up now** makes one of your own, which Seam never deletes. A copy holds everything on this PC, including workspace folders and pages, startup commands and display settings, and it never goes to the install folder or a settings folder. **Restore this backup…** in a backup's menu backs up your current settings, then puts the backup's back. A backup from an older Seam is brought up to date, and one from a newer Seam leaves out only what this version doesn't know. With your settings in a synced folder, your other PCs get the restored settings too. A setting Seam can't read, such as one written by a newer Seam, only goes back to its default: the rest of your settings load as they were. Seam keeps the newest 20 backups made before a change and 7 daily ones, and of settings that didn't load the newest 50 and the first.
- **Dates** in the window follow your Windows region.
- **First run.** On a new install, the first time the window opens it shows a three-step setup: **Line up your screens** (a row per screen, with **Start Line Up**), **Pick zone layouts** (a built-in layout for each screen) and **Capture a workspace**, then "Seam is ready". **Skip setup** or **Do it later** closes it, and so does Esc or a click outside. Closing the whole window does not, so it shows again next time. People who already use Seam never see it. It is the `setup_done` field in `config.json`: `false` shows it, and a config file without the field counts as `true`, and is written back with `"setup_done": true`.

## Shortcuts

![The Shortcuts page: shortcuts with keys, grouped by section, with a filter box and Use suggested keys](images/shortcuts.png)

Shortcuts work anywhere in Windows, even with the Seam window closed. Each has its own row on the Shortcuts page, and each workspace can have one too. If another app already holds a combination, its keys turn red and Seam keeps running without it. The table is under [Shortcuts](#shortcuts-reference).

- **In use and All.** The page opens on **In use**, the shortcuts that have keys. **All** adds the rest, with those not set yet folded by group under "Not set yet". A filter box finds a shortcut by name or by its keys.
- **Clashes.** Keys another Seam shortcut already has (including Rotate windows' Shift variant), or that Windows keeps for itself, are still saved. They show in red with the reason on the second line, and it's your call whether to keep them.
- **Mouse buttons.** The middle button and the two side buttons, **Mouse 4** (back) and **Mouse 5** (forward), can take the place of the key in any shortcut, a workspace's, a display preset's and an input switch's too. Press **Change** or **Record**, then hold at least one of Ctrl, Alt or Win and press the button anywhere in the window below its title bar. On their own the buttons do what they always did, and so they do with any other modifiers held. The app under the pointer gets neither the press nor the release. If two shortcuts have the same button and modifiers, the first one works and the other's keys turn red. While you move or resize a window with **Move and resize from anywhere in a window**, they do nothing. Windows doesn't show Seam the mouse while an app running as administrator is in front, so they don't work there unless Seam runs as administrator too.
- **Use suggested keys** fills only the shortcuts that have none, with the suggested key where there is one (see the [Shortcuts reference](#shortcuts-reference)) and otherwise Ctrl+Shift+Alt plus a letter, digit or F-key, and never a clash. A screen's input switch, a display preset and Night light get no suggested key. A notification offers Undo, which clears only the shortcuts that still hold the suggested keys.

## Show Seam's shortcuts

**Show Seam's shortcuts** opens a sheet over the screen the pointer is on, with the shortcuts that are set in the page's sections (Displays, Windows, Zones and Workspaces), each as its name and keys. Shortcuts with no key are left out, and with none set the sheet says where to set them. It has no key until you set one (**Ctrl+Shift+Alt+K** is suggested), and it opens from **Show shortcuts** in the tray menu, the command bar or `shortcuts.show` in the API. Esc, a click, the shortcut again or another app taking the focus closes it. It fades in unless Animation effects are off, follows Windows' text size and high contrast colours, and is named "Seam shortcuts" for a screen reader. It is released while Seam steps aside for a game or is paused.

## Tray menu

The tray icon shows three states. **On** is the Seam mark. **Paused** is the quiet mark with a slash, and shows while Seam is paused or standing aside. **Needs you** is the on mark with a red dot, shown when Seam would offer to line up a new set of screens, and it goes once the balloon has shown. The tooltip says the same in words as the sidebar card.

- Status lines at the top say how many screens there are and how many borders are lined up.
- When the desk has workspaces, a greyed **Workspace** heading comes next, then the workspaces as radio items with a mark on the one in use and "moved" after it when a window has moved. After them come **Switch back to** the previous workspace (only when there is one) and **Put windows back**. **Minimize this workspace** and **Close this workspace…** follow them, grayed with no workspace in use. The second opens the Seam window with the list of windows to close.
- **Tile windows**, **Free all windows** (only while a screen is tiled), **Switch input** (a submenu with one item per screen that has a pair of inputs, such as "Screen 1, PG32UCDM"), **Night light** (checked while it is on, with its shortcut, and left out until Night light has been opened once in Windows Settings) and **Release pinned windows** follow, then a separator.
- **Display presets**, a submenu of the desk's presets with their shortcuts, comes after **Switch input** and is left out while the desk has none: choosing one applies it.
- **Reset screens**, with its shortcut, comes after **Night light** and before **Release pinned windows**: it puts the screens back after a change that left one unusable.
- **Jump to a screen**, with its shortcut, comes after **Reset screens**: it opens the preview of every screen to put the pointer on one.
- **Wrap the pointer at the edges**, with its shortcut, comes after the remap's item, checked while wrap is on. A click turns it over.
- **Show shortcuts**, with its shortcut, comes after **Jump to a screen**: it opens the sheet of the shortcuts that are set.
- **Line up screens**, **Pause pointer remap** (then **Resume pointer remap**), **Pause Seam** (then **Resume Seam**) and **Overview**, with their shortcuts written beside them, then a separator.
- **Open Seam** and **Quit Seam** end the menu.

Left-clicking the icon opens Seam on a new install. If you're upgrading from v0.1 it keeps opening Line Up. **Clicking the tray icon** on General sets which: **Opens Seam**, **Starts Line Up** or **Opens the quick panel** (see [Screens and monitors](screens-and-monitors.md#screens-and-monitors)). Right-click always shows the menu. Running `seam.exe` again while it's already running opens the Seam window, and `seam.exe --line-up` opens Line Up, or starts with it open. The Seam window opens centred on the screen the pointer is on. `seam-settings.exe --page help` opens it on a page (`displays`, `screens`, `"monitor controls"`, `"color profiles"`, `"night and timing"`, `zones`, `windows`, `workspaces`, `shortcuts`, `general`, `help` or `about`; a name of two or more words goes in quotes), and switches a window that is already open to it.

## Pause and full-screen apps

**Step aside for games and full-screen apps**, on the Windows page, is on by default. While a game, a full-screen video (F11 in a browser) or a slide show fills a screen, Seam gives its shortcuts back to that app, shows no zones when you drag, hides the handles between snapped windows, and turns Spotlight and the focus border off. They all come back when you leave it. The pointer remap and edge resistance don't change, since a game that holds the pointer already stops them. Seam finds these from Windows' own word for a busy or full-screen app, and from a window that covers a whole screen.

**Pause Seam**, in the tray menu or on a shortcut you set on Shortcuts, pauses everything by hand. On top of the above it turns the pointer remap and edge resistance off, leaves newly opened windows where they open (no app rules or auto-apply), and waits to look for workspace drift. The tray, the Seam window, the API, the pause shortcut and switching workspaces still work. A pause isn't saved, so Seam is running again after a restart. The tray icon turns grey while Seam stands by, and General says why.

## Help

![The Help page: a Getting started section and topic cards grouped by page](images/help.png)

**Help**, at the bottom of the Seam window's sidebar, starts with a Getting started section, then lists the topics in cards grouped by page, including glue, Not on my desk, the Line Up aids, the two layout views, and Screens, Monitor controls, Color profiles, Input switching, Night and timing and the Quick panel. A topic opens in place, with a trail back to the list, **Go to setting**, which opens the page and scrolls to the row, and a Related list. **Back** in the title bar, or Alt+Left, returns to the list. The command bar (Ctrl+F) finds the topics too.

## Accessibility

- **Keyboard.** **F6** moves between the title bar, the sidebar and the page, and **Shift+F6** goes back, except while a dialog is open. Up and Down work in the sidebar, the workspace list, Help topics, border rows and the app picker. The workspace list, **New empty workspace**, the map's screens and the app picker rows work with Tab, Space and Enter. The mouse's back button goes back where **Back** is available.
- **Text size.** Windows' **Text size** (Settings > Accessibility > Text size) scales the Seam window's text. At 100% nothing changes. Past about 200% a few fixed-height controls may clip.
- **Contrast themes.** With a Windows contrast theme on, the window uses its system colours, with solid outlines, a 2 px outline on the chosen workspace, and no Mica.
- **Screen readers.** Narrator reads the sidebar, the map's borders and screens, and the sliders with their values. Known gaps: the command bar's highlighted result isn't read as you type, colour entries with a dot have no name, Undo notices and dialog titles aren't announced as well as they could be, and the overview's tiles aren't separate items.

## Shortcuts reference

A new install has the keys under **Default** and no key for everything else. Set them on the Shortcuts page, where **Use suggested keys** fills the rest with the key under **Suggested** or, where it says a free key, the first free Ctrl+Shift+Alt letter, digit or F-key. Ctrl+Shift+Alt plus a number is a good choice for workspaces, since Ctrl+Alt alone types characters on many keyboards.

| Shortcut | Default | Suggested | What it does |
|---|---|---|---|
| **Displays** | | | |
| Line up screens | Ctrl+Shift+Alt+L |  | Opens Line Up |
| Pause or resume pointer remap | Ctrl+Shift+Alt+P |  | Pauses or resumes the remap |
| Pause Seam | None | Ctrl+Shift+Alt+Space | Pauses everything Seam does |
| Reset screens | Ctrl+Win+Shift+R |  | Puts back the change waiting to be kept, or else the display settings Windows has saved |
| Raise brightness, Lower brightness | None | A free Ctrl+Shift+Alt key each | Each moves every screen that takes it by **Brightness step**, 10% by default |
| Turn displays off | None | A free Ctrl+Shift+Alt key | Turns the displays off |
| Turn Night light on or off | None | None | Turns Windows' Night light on or off |
| Jump to a screen | None | Win+Shift+D | A preview of every screen to put the pointer on one. It stays on while Seam steps aside or is paused |
| Find the pointer | None | Ctrl+Shift+Alt+G | Shows a ring or a dimmed screen where the pointer is. It stays on while Seam is paused, and is off while Seam steps aside for a game |
| Turn pointer wrap on or off | None | Ctrl+Shift+Alt+E | Wraps the pointer at the edges of the desk, or stops |
| Switch screen 1's input (one per screen with a pair) | None | None | Sends the screen to the other input of its pair |
| Apply preset *name* (one per display preset) | None | None | Applies the preset |
| **Windows** | | | |
| Move window left, right, up and down | Shift+Win+Alt+Left, Right, Up, Down |  | Moves the focused window that way on the desk |
| Focus window to the left, right, above and below | Ctrl+Shift+Alt+Left, Right, Up, Down |  | Focuses the nearest window that way |
| Swap with window to the left, right, above and below | None | Ctrl+Win+Alt+Left, Right, Up, Down | Trades places with the nearest window that way |
| Focus on this window | None | Ctrl+Shift+Alt+F | Minimizes the other windows on its screen, and again brings them back |
| Spotlight | None | Ctrl+Shift+Alt+S | Dims everything but the window you're using |
| Grow window into its neighbour, Shrink window | None | A free Ctrl+Shift+Alt key each | Moves the divider beside a window by 5% of the screen |
| Give window two thirds of its group | None | A free Ctrl+Shift+Alt key | Gives the window about two thirds along the layout's main split, and a second press puts the zones back |
| Tile this screen's windows | None | Ctrl+Shift+Alt+T | Puts the loose windows on a screen into its zones |
| Quick layout | None | Ctrl+Shift+Alt+Q | Opens the panel of layouts for the screen under the pointer |
| Size menu | None | A free Ctrl+Shift+Alt key | Opens the handle's size choices for the focused window |
| Fit group to screen | None | A free Ctrl+Shift+Alt key | Stretches the focused window's group over its screen |
| Next window in stack, Previous window in stack | None | A free Ctrl+Shift+Alt key each | Puts another window of the stack on top |
| Next window of this app | None | Ctrl+Shift+Alt+N | Goes to another window of the app that has focus |
| Previous window of this app | None | Ctrl+Shift+Alt+M | Goes round the other way |
| Float or tile this window | None | A free Ctrl+Shift+Alt key | Takes the focused window out of tiling, or puts it back |
| Free all windows | None | A free Ctrl+Shift+Alt key | Turns tiling off on the screen and puts every window back |
| Next layout | None | A free Ctrl+Shift+Alt key | Arranges the tiled screen under the pointer the next way |
| Fill the screen with this window | None | A free Ctrl+Shift+Alt key | Lets a tiled window fill its screen, and puts it back |
| Show overview | None | Ctrl+Shift+Alt+O | Opens the overview of every window |
| Show Seam's shortcuts | None | Ctrl+Shift+Alt+K | A sheet of the shortcuts that are set, over the screen the pointer is on |
| Rotate windows | None | Ctrl+Shift+Alt+R | Moves every snapped window on the screen to the next zone. Add Shift to go the other way |
| Rotate windows across screens | None | A free Ctrl+Shift+Alt key | Moves the windows on each screen to the next screen. Add Shift to go the other way |
| Reset sizes | None | A free Ctrl+Shift+Alt key | Puts a changed layout back to the one it came from |
| Scroll left, Scroll right, Move column left, Move column right, Column width | None | A free Ctrl+Shift+Alt key each | On a Scrolling screen |
| Pin window on top, Keep window out of workspace switches, Release pinned windows | None | A free Ctrl+Shift+Alt key each | The three pin keys |
| **Zones** | | | |
| Move window to next zone | None | Ctrl+Shift+Alt+PageDown | Moves the focused window to the next zone |
| Move window to previous zone | None | Ctrl+Shift+Alt+PageUp | Moves the focused window to the previous zone |
| **Workspaces** | | | |
| Capture current windows | None | Ctrl+Shift+Alt+C | Saves the windows into a new workspace |
| Snap back to this workspace | None | Ctrl+Shift+Alt+B | Puts the windows of the workspace in use back |
| Save windows to the active workspace | None | Ctrl+Shift+Alt+W | Saves the windows into the workspace in use, with Undo for 8 seconds |
| Switch back to the previous workspace | None | A free Ctrl+Shift+Alt key | Goes to the workspace that was in use before this one |
| Switch to next workspace, Switch to previous workspace | None | A free Ctrl+Shift+Alt key each | Steps through the list, wrapping at the ends |
| Move window to next workspace, Move window to previous workspace | None | A free Ctrl+Shift+Alt key each | The focused window's row goes to the next or previous workspace |
| Add window to workspace 1 to 9 | None | Shift+Win+Alt+1 to 9 | The focused window joins that workspace of the desk, in list order |
| Minimize this workspace | None | A free Ctrl+Shift+Alt key | Minimizes the windows of the workspace in use, with Undo for 8 seconds |
| Close this workspace | None | A free Ctrl+Shift+Alt key | Lists the windows of the workspace in use in the Seam window, then asks each you leave ticked to close |
| Each workspace's own shortcut | None | Ctrl+Shift+Alt+1 to 9, in list order | Switches to that workspace |

| While you drag a window | What it does |
|---|---|
| Shift | Show the zones. Add Ctrl to cover several zones |
| S (while zones show) | Stack the window on the one in the zone instead of swapping |
| Win+wheel (over a Scrolling screen) | Scroll the strip a column at a time |
