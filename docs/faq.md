# FAQ

Answers to common questions and fixes for common problems

[Back to README](../README.md) · [All docs](README.md)

**Why does the pointer jump when I move between screens of different sizes?**
Windows lines screens up in raw pixels and keeps the same pixel row when the pointer crosses. With different pixel densities no arrangement can be right along the whole edge, so the pointer lands somewhere other than where the screens meet. Seam's Line Up learns where they physically meet, and its mouse hook moves the pointer there as it crosses.

**Why must "Ease cursor movement between displays" be on?**
Without it, Windows blocks the pointer from leaving a screen at a point that has no neighbouring pixels. With different sizes, much of a screen's edge is like that, so the pointer would never get to the border where Seam can carry it across. Seam warns you on the Displays page when it's off. **Turn it on** does it for you. Seam never turns it off, so turn it off in Display settings if you want it off.

**Where does Seam read that setting?**
Windows has no API for it, so Seam reads the registry value the setting is kept in: `CursorDeadzoneJumpingSetting` under `HKEY_CURRENT_USER\Control Panel\Cursors`, a DWORD that is `1` for on and `0` for off. With no value, Windows 11 from build 22557, where the setting first came, counts it as on. **Turn it on** writes `1`, reads it back to check Windows kept it, and tells Windows the cursor settings changed, so you don't have to sign out. To check it yourself, run `reg query "HKCU\Control Panel\Cursors" /v CursorDeadzoneJumpingSetting`. Microsoft doesn't document this value, so a Windows update could move it. If Displays says it's off while Display settings shows it on, or **Turn it on** says Windows didn't keep it, turn it on in Display settings and [open an issue](https://github.com/F3NN3X/seam/issues).

**My screens touch on the desk, but Windows has a gap between them. Can the pointer cross it?**
Yes, if you glue them in Line Up (G). When the pointer goes past the edge into the gap, Seam carries it to where the other screen physically continues, after a push of 60 px, or what you set in **Glued edge push**. If Windows has another screen under the pointer there, that screen wins. Align arrangement keeps the gap, and refuses a move that would break a glue.

**Windows has two screens touching that don't on my desk**
Press N on that border in Line Up, or choose **Not on my desk** in the border's **...** menu on Displays. Seam stops the pointer there, both ways, as if Windows had a gap. If you've glued another screen past that edge, the pointer goes there instead, after the same push as any glued edge. Align arrangement never moves a screen to match that border.

**Why can't Seam move some windows?**
Windows doesn't let a normal app move the windows of an app running as administrator. Seam skips them in zones, window control and workspaces, tells you once when that happens, and shows "can't be moved" in the workspace editor. Run the app without administrator rights if you can.

**Microsoft Store build or GitHub build?**
They behave the same, apart from how they update and install. The Store build is updated by the Microsoft Store, has no built-in updater, and removes its settings when you uninstall it. The GitHub build (installer or portable zip) is unsigned, so SmartScreen warns the first time, and it has Seam's own updater. Both come in x64 and ARM64.

**How are updates verified?**
The updater, which runs in `seam-settings.exe` and never in the tray, downloads a `latest.json` manifest from Seam's GitHub releases and checks its minisign signature against the public key built into Seam. It only follows download links on Seam's own releases, and checks each file's size and SHA-256 against the manifest before it installs. A release that fails any of these checks isn't installed, and About says why.

**Can I use the same settings on two PCs?**
Yes: keep them in a synced folder (General, Files and troubleshooting, **Keep settings in a folder...**). Each PC's own screens make their own desk, so the other PC's desks sit beside yours, listed as "on another PC", and each PC uses the desk that matches its screens. To use a workspace from the other PC's desk, open Workspaces on a desk with none and choose **Copy workspaces from**. To keep one set for both desks, choose **Use the workspaces of** there instead. Shortcuts stay per PC.

**Where do the config and the log live?**
In `%APPDATA%\Seam`: `config.json` holds your settings, desks, layouts and workspaces, and `seam.log` is the debug log, which exists only if you turn logging on (see [Debug log](how-it-works.md#debug-log)). The updater keeps what it found in `%LOCALAPPDATA%\Seam\updates`. The Store build's settings are kept in its own package folder, because Windows redirects its writes. **Open**, on General, shows the folder. **Export...** saves your settings to a file, and **Import...** replaces them with one, after asking, and keeps a copy of the current ones in the settings folder.

**What happens to apps that close to the tray, like Stream Deck, Spotify, Discord or Steam?**
They have no window to save, so a capture leaves them out. If one is in a workspace, the editor shows "Running in background" instead of "Not running", and it doesn't count as moved. A switch reports it as running in the background rather than missing.

**Does Seam replace PowerToys FancyZones or komorebi?**
It overlaps with them, and it's built to coexist. Seam's zones work like FancyZones for drag snapping, and its workspaces restore your windows, but its main job is the pointer crossing between screens of different sizes, which neither does. Its [smart tiling](windows-and-zones.md#smart-tiling) is opt-in per screen and arranges only new windows, on top of zones. It is not a full tiling window manager like komorebi. If komorebi, GlazeWM or LeopardWM is running, Seam notices and leaves placing windows to it, and keeps the pointer remap, Line Up, workspaces, focus keys and pins working. If you run FancyZones too, give the Shift key to only one of them.

**Does Seam use the network?**
No, with one exception: the update check, which asks GitHub for the latest release (`api.github.com`, and downloads from `github.com`). It runs about once a day, and you can turn it off. The Store build leaves updating to the Store. The tray never touches the network, and the local API is a per-user pipe on your PC.

**How do I uninstall it?**
Use **Settings > Apps > Installed apps**. The installer's uninstaller asks whether to remove your settings. Uninstalling the Store version removes them. For the portable zip, turn off **Start with Windows** on General, quit Seam and any assistant using `seam-mcp.exe`, delete the three exes, and delete `%APPDATA%\Seam` if you want your settings gone. The screen arrangement Seam aligned stays as it is, and you can change it in Display settings.

**I replaced a monitor and my workspaces are gone**
They aren't gone. Workspaces, zones, wallpaper and the rest of your setup belong to a set of screens, and with another monitor that is a new set. Open Seam and choose **Use my setup here** in the note at the top, or click the notice Seam shows when it finds the screen replaced. Everything is copied to the new set, with the old monitor's things on the new one, and the old set stays as it was. If it shared its workspaces with another set, the new one shares them too. Then line up the new screen. See [Workspaces](workspaces.md#when-you-replace-remove-or-add-a-screen).

**I use a laptop at two desks. Do I set up workspaces twice?**
Not by hand. Each set of screens is a desk with its own workspaces. When you connect a desk with no workspaces and another desk has some, Workspaces offers to copy them, with each screen's apps on the screen in the same place. It also offers to use them, so what you change on one desk changes on the other and each desk keeps its own window places. And if you turn on **Offer to restore after screens change**, Seam asks "Restore «Name»?" when you plug in or out or wake the PC and the windows of the workspace in use have moved. See [Workspaces](workspaces.md#workspaces).

**Can I switch one screen and leave the others?**
Yes. Set a workspace's **Screens** to one screen, and switching to it changes only that screen; the others keep their windows and their workspace. Each screen then has its own workspace in use, and Snap back, Switch back and next or previous workspace act on the screen under the pointer. A workspace for **All screens** still takes every screen.

**Will Seam open my apps for me when I sign in?**
Only if you ask. Set **When I sign in** on General to **Offer my last session** or **Open a workspace**. With **Ask first** on, nothing starts without your click. See [When you sign in](workspaces.md#when-you-sign-in).

**Another brightness app is running (Twinkle Tray, Monitorian, a vendor tool). Does it matter?**
Yes, if two apps ask a screen over DDC/CI at once, the screen may answer one of them wrongly, or slow down. Seam keeps all its own DDC/CI traffic in one line, one request at a time, but it can't see another app's. Run one brightness app at a time. If a screen still misbehaves, turn on **Block DDC/CI on this screen** under **Advanced** on Monitor controls, and Seam stops asking it. It then dims that screen with the veil.

**A screen has no brightness slider, or only software dimming.**
Every screen in use gets one: over DDC/CI, through Windows for a laptop's own screen, or as software dimming with the veil, and the slider's second line says which. A screen that is turned off in Windows has only the switch to turn it on. If a screen shows "Software dimming, this screen doesn't answer over DDC/CI", check that DDC/CI is on in the monitor's own menu and that no other brightness app is holding it.

**Why did Night light say it didn't change?**
Seam reads every Night light change back from Windows, and when Windows didn't keep it, puts it back and shows the reason in a notice, "Night light not changed". Night light's storage isn't documented by Microsoft. It also has to have been opened once in Windows Settings (**Settings > System > Display > Night light**), and until then Night and timing shows only a note with **Open Night light settings**.

**Why did my screen go back after 15 seconds?**
A change that can leave a screen black (resolution, refresh rate, orientation, HDR, turning a screen off) waits in **Keep these display settings?**, and Seam puts the previous settings back after 15 s unless you press **Keep changes**. HDR is the exception: Windows saves it as soon as it is set, and Seam turns it back with the rest. That is what makes it safe to try a mode the screen can't show. The same goes for display settings a workspace sets, in one dialog for the whole set.

**Can I script Seam or use it from another tool?**
Yes, through the [local API](api.md), which is what the Stream Deck plugin uses.

## Troubleshooting

- **"Windows protected your PC".** The GitHub build isn't signed, so SmartScreen warns about it. Choose **More info**, then **Run anyway**.
- **Smart App Control blocks it.** Smart App Control can refuse unsigned apps outright, with no way to run them.
- **The zip won't run.** Windows marks a downloaded zip as untrusted. Unblock it before unzipping: right-click it, choose **Properties**, tick **Unblock**. Or run `Unblock-File seam-X.Y.Z-windows-x64.zip` in PowerShell.
- **A shortcut doesn't work.** NVIDIA, AMD and Intel overlays hold some combinations. Shortcuts shows a conflict in red. Choose another one there.
- **The pointer still jumps.** Check that Ease cursor movement is on, that the remap isn't paused, and that Displays shows the border as lined up. Run Line Up again if you moved a screen.
- **The pointer jumps to the wrong screen at a gap.** Windows has the screens touching or apart differently from your desk. Glue the pair in Line Up if they touch on your desk with a gap in Windows, or mark the border **Not on my desk** if they touch in Windows but not on your desk.
- **No update arrives.** About says why when a check fails. The most common cause is a network that blocks `api.github.com`. Check by hand with **Check now**.
- **Something else.** Turn on the [debug log](how-it-works.md#debug-log), reproduce it, and look in `seam.log`.
