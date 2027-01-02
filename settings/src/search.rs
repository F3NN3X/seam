//! Search across the rows of every page.

use crate::help;
use crate::panel::Page;
use std::sync::LazyLock;

pub mod changed;

pub struct Entry {
    pub page: Page,
    pub title: &'static str,
    about: &'static str,
    keywords: &'static str,
    /// The row or section that holds it, when it's a button rather than a row of its own.
    within: Option<&'static str>,
    /// The Help topic it opens, by index into `help::TOPICS`. Its text is searched too.
    pub topic: Option<usize>,
}

impl Entry {
    /// The row or section opening this result scrolls to.
    pub fn anchor(&self) -> &'static str {
        self.within.unwrap_or(self.title)
    }
}

const fn entry(page: Page, title: &'static str, about: &'static str, keywords: &'static str) -> Entry {
    Entry { page, title, about, keywords, within: None, topic: None }
}

const ENTRIES: &[Entry] = &[
    entry(Page::Overview, "Overview", "What Seam is doing now, and what needs you", "status what is going on summary"),
    entry(Page::Displays, "Line up screens", "Line up where your screens physically meet", "calibrate border"),
    entry(
        Page::Displays,
        "Match Windows to this layout",
        "Move screens in Display settings to match",
        "align arrangement windows",
    ),
    entry(Page::Displays, "Physical layout", "Real sizes from each screen's EDID", "map identify"),
    entry(Page::Displays, "Show on screens", "Draw the layout on each screen for a few seconds", "windows seam view"),
    entry(
        Page::Displays,
        "Desks",
        "Rename this desk, or forget the ones not seen in 30 days",
        "saved desks layouts rename forget",
    ),
    entry(
        Page::Displays,
        "Borders",
        "Which screens meet where, and which of them the pointer crosses",
        "border glued unglue lined up not on desk stops pointer",
    ),
    entry(Page::Displays, "Remap pointer at borders", "Cross where the screens physically meet", "pause mouse"),
    entry(Page::Displays, "Also align Windows arrangement", "Move screens in Display settings to match", ""),
    entry(
        Page::Displays,
        "Type measurements in Line Up",
        "Adds a field to type how far the screens are offset, in cm",
        "measure offset cm type",
    ),
    entry(
        Page::Displays,
        "Edge resistance",
        "Push this far past a screen's edge before the pointer crosses",
        "resistance edge grab corner push",
    ),
    entry(
        Page::Displays,
        "Glued edge push",
        "How far to push past a glued edge before the pointer crosses",
        "push taskbar glue edge",
    ),
    entry(
        Page::Displays,
        "Wrap the pointer at the edges of the desk",
        "Move off one edge to come in at the opposite one, at the same place",
        "wrap around edge opposite side loop pointer cursor",
    ),
    entry(
        Page::Displays,
        "Wrap",
        "Both ways, left and right only, or up and down only",
        "wrap pointer direction horizontal vertical",
    ),
    entry(
        Page::Displays,
        "Only while holding",
        "Wrap only while Ctrl or Shift is down",
        "wrap pointer key ctrl shift hold",
    ),
    entry(
        Page::Displays,
        "Turn pointer wrap on or off",
        "Wrap the pointer at the edges of the desk, or stop",
        "wrap pointer shortcut hotkey toggle",
    ),
    entry(
        Page::Displays,
        "Jump to a screen",
        "Shows every screen. Click one or press its number to put the pointer there",
        "jump preview thumbnail pointer shortcut hotkey game move cursor",
    ),
    entry(
        Page::Displays,
        "Find the pointer",
        "Shows a ring or a dimmed screen where the pointer is",
        "locate locator find pointer cursor lost shortcut hotkey ring spotlight",
    ),
    entry(
        Page::Displays,
        "Show on shake",
        "Shake the pointer to find it",
        "locate locator shake wiggle find pointer cursor",
    ),
    entry(
        Page::Displays,
        "Shake sensitivity",
        "How little shaking it takes",
        "locate locator shake wiggle low medium high",
    ),
    entry(
        Page::Displays,
        "Show after a jump",
        "Shows where the pointer landed after Jump to a screen",
        "locate locator jump landed pointer cursor",
    ),
    entry(
        Page::Displays,
        "Locator look",
        "A ring, or a dimmed screen with a bright circle",
        "locate locator ring dim circle spotlight",
    ),
    entry(
        Page::Displays,
        "Locator size",
        "How large the ring or circle is",
        "locate locator ring circle small medium large",
    ),
    entry(Page::Displays, "Locator time", "How long it stays", "locate locator ring duration short medium long"),
    entry(Page::Displays, "Locator colour", "The colour of the ring", "locate locator ring color accent"),
    entry(
        Page::Displays,
        "Show in recordings and streams",
        "Off keeps the ring, the dim and the ripple out of screen captures",
        "locate locator ripple capture record recording stream share screen hide",
    ),
    entry(
        Page::Displays,
        "Show a ripple at clicks",
        "A ring spreads from every left and right click",
        "ripple click locate locator highlight mouse presentation recording",
    ),
    entry(Page::Displays, "Left click colour", "The ripple's colour for the left button", "ripple click locate color"),
    entry(
        Page::Displays,
        "Right click colour",
        "The ripple's colour for the right button",
        "ripple click locate color",
    ),
    entry(Page::Displays, "Preview width", "Largest width of the preview", "jump size thumbnail pixels"),
    entry(Page::Displays, "Preview height", "Largest height of the preview", "jump size thumbnail pixels"),
    entry(
        Page::Displays,
        "Show screens",
        "As Windows arranges them, or where they stand on your desk",
        "jump layout arrangement desk physical preview",
    ),
    entry(Page::Displays, "Preview style", "Compact, Bezelled or Custom", "jump look compact bezelled custom theme"),
    entry(
        Page::Displays,
        "Free a game's pointer",
        "Switch to the window under the pointer, so a game can't hold it on its screen",
        "jump game clip confine release fullscreen",
    ),
    entry(
        Page::Displays,
        "More preview options",
        "Colours, borders and bezels for Custom",
        "jump custom look background gradient border bezel padding margin colour color depth",
    ),
    entry(Page::Displays, "Custom style", "Start Custom from the style in use", "jump style preset copy"),
    entry(Page::Displays, "Background", "One colour fills it, two make a gradient", "jump custom colour color"),
    entry(Page::Displays, "Border", "The frame round the preview", "jump custom frame width"),
    entry(Page::Displays, "Border colour", "The colour of the preview's border", "jump custom frame color"),
    entry(Page::Displays, "Border depth", "How raised the border looks", "jump custom raised bevel"),
    entry(Page::Displays, "Padding", "Space inside the border", "jump custom space"),
    entry(Page::Displays, "Bezel", "The frame round each screen's picture", "jump custom frame width"),
    entry(Page::Displays, "Bezel colour", "The colour of each screen's bezel", "jump custom frame color"),
    entry(Page::Displays, "Bezel depth", "How raised the bezel looks", "jump custom raised bevel"),
    entry(Page::Displays, "Screen margin", "Space between screens", "jump custom gap space"),
    entry(Page::Displays, "Screen colour", "Shown until the picture is ready", "jump custom colour color"),
    entry(
        Page::Displays,
        "Hide pointer while typing",
        "Windows' own setting: the pointer hides when you type",
        "hide pointer cursor typing vanish mouse",
    ),
    entry(
        Page::Displays,
        "Ease cursor movement between displays",
        "Windows' setting Seam needs. Displays offers to turn it on while it's off",
        "ease cursor easing deadzone jump pointer stuck",
    ),
    entry(
        Page::Screens,
        "Screens",
        "What Windows sets on each screen",
        "resolution refresh rate orientation rotation scale hdr display identify main screen use this screen turn off",
    ),
    entry(
        Page::Screens,
        "Use this screen",
        "Turn a screen off or on without unplugging it",
        "active enable disable off on",
    ),
    entry(Page::Screens, "Resolution", "The size of the picture on this screen", "pixels size"),
    entry(Page::Screens, "Refresh rate", "How many times a second the screen redraws", "hz hertz"),
    entry(Page::Screens, "Orientation", "Turn the picture on this screen", "rotate rotation portrait landscape"),
    entry(Page::Screens, "Scale", "How large text and apps look on this screen", "dpi zoom"),
    entry(Page::Screens, "Main screen", "Where the taskbar and new windows start", "primary"),
    Entry {
        page: Page::Screens,
        title: "Make this my main screen",
        about: "Where the taskbar and new windows start",
        keywords: "primary",
        within: Some("Main screen"),
        topic: None,
    },
    entry(Page::Screens, "HDR", "Brighter highlights on a screen that can show them", "high dynamic range"),
    entry(Page::Screens, "Color profile", "The profile Windows uses to show colors on this screen", "icc"),
    entry(Page::Screens, "Brightness", "How bright this screen is", "dim ddc"),
    entry(
        Page::Screens,
        "Presets",
        "Named sets of the screens' settings, put back in one click or with a shortcut",
        "display preset save apply scene profile mode scale hdr",
    ),
    Entry {
        page: Page::Screens,
        title: "Save current screens as preset",
        about: "Keep what the screens are set to now under a name",
        keywords: "display preset new add",
        within: Some("Presets"),
        topic: None,
    },
    entry(
        Page::Screens,
        "Details",
        "What the screen reports about itself",
        "edid model serial size inches made week year native mode refresh range peak brightness nits colour gamut copy",
    ),
    entry(
        Page::Screens,
        "Recent changes",
        "The last display changes Seam made, with a way to put one back",
        "history revert undo resolution scale orientation hdr main screen",
    ),
    entry(
        Page::MonitorControls,
        "Monitor controls",
        "Settings the screen keeps itself, over DDC/CI",
        "ddc brightness contrast",
    ),
    Entry {
        page: Page::MonitorControls,
        title: "Read controls again",
        about: "Ask the screen what it lists once more",
        keywords: "refresh reload ddc",
        within: Some("Monitor controls"),
        topic: None,
    },
    entry(
        Page::MonitorControls,
        "Show controls without a name",
        "Also list the controls Seam has no name for",
        "ddc codes unnamed hidden",
    ),
    entry(Page::MonitorControls, "First input", "The input the shortcut switches from", "hdmi displayport source"),
    entry(Page::MonitorControls, "Second input", "The input the shortcut switches to", "hdmi displayport source"),
    entry(
        Page::MonitorControls,
        "Lowest brightness",
        "Matches screens that light up differently",
        "range minimum floor ddc",
    ),
    entry(Page::MonitorControls, "Highest brightness", "The top of the brightness range", "range maximum ceiling ddc"),
    entry(Page::MonitorControls, "Brightness code", "Change it if the brightness slider does nothing", "ddc vcp"),
    entry(
        Page::MonitorControls,
        "Block DDC/CI on this screen",
        "For a screen that slows down when asked",
        "ddc ci stop slow",
    ),
    entry(
        Page::MonitorControls,
        "Keep each screen's offset",
        "All screens in the quick panel moves every screen by the same amount",
        "linked brightness all screens relative offset",
    ),
    entry(
        Page::MonitorControls,
        "Wake from standby",
        "For a screen that doesn't wake by itself",
        "power wake standby sleep ddc",
    ),
    entry(Page::MonitorControls, "Add a control by code", "For a control the screen doesn't list", "ddc vcp hex"),
    Entry {
        page: Page::MonitorControls,
        title: "Add code",
        about: "For a control the screen doesn't list",
        keywords: "ddc vcp hex",
        within: Some("Add a control by code"),
        topic: None,
    },
    entry(Page::MonitorControls, "Show in the quick panel", "Pick the controls the quick panel shows", "tray"),
    entry(
        Page::MonitorControls,
        "Switch input with a shortcut",
        "Go between two inputs with one key",
        "input hdmi displayport kvm source switch two inputs hotkey ddc",
    ),
    entry(
        Page::ColorProfiles,
        "Color profiles",
        "Windows uses the default profile to show colors on a screen",
        "colour icc profile",
    ),
    Entry {
        page: Page::ColorProfiles,
        title: "Add profile",
        about: "Add an ICC profile to Windows for this screen",
        keywords: "icc install",
        within: Some("Color profiles"),
        topic: None,
    },
    entry(
        Page::ColorProfiles,
        "Use my settings for this screen",
        "Off uses the profiles Windows picks for every account",
        "per user account",
    ),
    entry(Page::ColorProfiles, "HDR color profile", "Used while HDR is on", "icc"),
    entry(
        Page::NightAndTiming,
        "Brightness by time of day",
        "Change brightness on every screen through the day",
        "schedule steps dim morning evening night auto automatic",
    ),
    entry(
        Page::NightAndTiming,
        "Smooth transition",
        "Glide from one step to the next",
        "schedule steps gradual fade brightness",
    ),
    entry(Page::NightAndTiming, "Night light", "Warmer colors to help you sleep", "blue light warm filter evening"),
    entry(Page::NightAndTiming, "Strength", "How warm Night light makes the colors", "night light warm kelvin"),
    entry(
        Page::NightAndTiming,
        "Schedule",
        "When Night light turns on by itself: off, sunset to sunrise or set hours",
        "night light sunset sunrise hours",
    ),
    entry(Page::NightAndTiming, "Turn on at", "When Night light turns on", "night light set hours start"),
    entry(Page::NightAndTiming, "Turn off at", "When Night light turns off", "night light set hours end"),
    entry(
        Page::NightAndTiming,
        "Light and dark mode",
        "Switch Windows between light and dark by itself: at set times or with Night light",
        "theme dark light mode automatic schedule night apps system",
    ),
    entry(Page::NightAndTiming, "Light from", "When Windows goes light", "theme light mode time morning"),
    entry(Page::NightAndTiming, "Dark from", "When Windows goes dark", "theme dark mode time evening"),
    entry(
        Page::NightAndTiming,
        "What to change",
        "Apps and system, apps only or system only",
        "theme light dark mode apps system taskbar",
    ),
    entry(
        Page::NightAndTiming,
        "Screen timeout",
        "How long Windows waits before it turns the screens off",
        "sleep display off power idle",
    ),
    entry(
        Page::NightAndTiming,
        "Turn off the screen after, plugged in",
        "Windows' screen timeout while the PC is plugged in",
        "screen timeout sleep display power idle ac",
    ),
    entry(
        Page::NightAndTiming,
        "Turn off the screen after, on battery",
        "Windows' screen timeout while the PC runs on battery",
        "screen timeout sleep display power idle dc",
    ),
    entry(Page::Zones, "Zones on", "Hold a key while you drag a window to drop it into a zone", "snap enable"),
    entry(
        Page::Zones,
        "Layout",
        "Columns, rows, grid, priority, main + stack or stack + main for each screen",
        "template tiles arrange organise",
    ),
    entry(Page::Zones, "Edit layout", "Split, merge and resize the zones of a screen", "editor custom divider"),
    entry(
        Page::Zones,
        "Custom layouts",
        "Your own layouts, shared by every desk and screen",
        "custom layout library new layout rename duplicate delete save as layout changed",
    ),
    entry(
        Page::Zones,
        "Used on",
        "The screens a layout of your own is offered on",
        "screen tie filter show all screens your layouts",
    ),
    entry(
        Page::Zones,
        "Save from windows",
        "Make a layout from where the windows on a screen are now",
        "custom layout library save windows arrangement",
    ),
    entry(
        Page::Windows,
        "Where apps open",
        "Seam puts these apps in place, or keeps them on top, whenever they open, outside workspaces too",
        "app rules always open place add an app",
    ),
    entry(
        Page::Windows,
        "Keep an app on top",
        "An app rule can pin its windows on top, so Release pinned windows takes them back",
        "pin always on top app rules keep on top sticky doesn't move",
    ),
    entry(
        Page::Windows,
        "Left alone",
        "Seam doesn't snap, move or capture their windows",
        "exclude never manage never include ignore",
    ),
    entry(
        Page::Zones,
        "Show zones while dragging",
        "Hold a key, or pause with the window still",
        "shift ctrl alt key pause",
    ),
    entry(
        Page::Zones,
        "Span zones",
        "Add this key to cover more than one zone",
        "shift ctrl alt key pull out take out of layout close gap",
    ),
    entry(Page::Zones, "Gap between zones", "Space between zones and the screen edge", "gap padding"),
    entry(
        Page::Zones,
        "Screen margins",
        "Room kept free around the zones on this screen",
        "top right bottom left edge border inset ultrawide bezel",
    ),
    entry(
        Page::Zones,
        "Keep windows in their zones",
        "Experimental. Moves snapped windows back after a screen change",
        "refit resolution scaling unplug",
    ),
    entry(Page::Zones, "Restore size when dragged out", "The window gets its old size back", "snap"),
    entry(
        Page::Zones,
        "Resize neighbours with a window",
        "Windows in the zones next to it follow its edge",
        "resize neighbour edge follow",
    ),
    entry(
        Page::Zones,
        "Handles between snapped windows",
        "Drag one to resize both sides. Right-click for sizes",
        "divider handle gap drag share half third quarter take out",
    ),
    entry(
        Page::Zones,
        "Swap with the window already in a zone",
        "Off lets windows overlap in a zone",
        "swap exchange trade overlap drop occupied",
    ),
    // A drag key, not a row: it opens the swap row, which S turns into a stack.
    Entry {
        page: Page::Zones,
        title: "Stacks",
        about: "Press S in a drag to stack a window on the one in the zone",
        keywords: "stack tabs several windows one zone cycle behind top overlap",
        within: Some("Swap with the window already in a zone"),
        topic: None,
    },
    entry(
        Page::Windows,
        "Arrange new windows automatically",
        "Each new window takes a share of the screen it opens on, on this desktop",
        "smart tiling tile tiler auto arrange automatic dwindle i3 virtual desktop new windows",
    ),
    entry(
        Page::Windows,
        "How windows are arranged",
        "Smart, Columns, Rows, Main + stack, Three columns, Grid or Scrolling, while smart tiling is on",
        "smart tiling family columns rows main stack three centre center grid scrolling dwindle layout shape",
    ),
    entry(
        Page::Windows,
        "Scrolling",
        "Each new window is a column on a strip wider than the screen, scrolled into view",
        "smart tiling scrolling scroll strip columns niri paperwm wheel win parked off screen",
    ),
    entry(
        Page::Windows,
        "Glide tiled windows into place",
        "Windows move to their new places over a moment",
        "smart tiling animation animate motion smooth glide slide transition",
    ),
    entry(
        Page::Windows,
        "Put windows back when Seam quits",
        "Quitting Seam frees every tiled screen first, as Free all windows does",
        "smart tiling quit exit free all windows put back restore arrangement",
    ),
    Entry {
        page: Page::Windows,
        title: "Leave out of smart tiling",
        about: "An app's windows float on a tiled screen",
        keywords: "smart tiling float never tile exclude app rule",
        within: Some("Where apps open"),
        topic: None,
    },
    Entry {
        page: Page::Windows,
        title: "Send new windows to",
        about: "A new window of an app joins a workspace as a row",
        keywords: "app rule workspace join add row send new window",
        within: Some("Where apps open"),
        topic: None,
    },
    entry(
        Page::Zones,
        "Snap beside a window",
        "Drop on a window's edge to put the two side by side",
        "beside next to edge pair group split half side by side ad-hoc",
    ),
    // The fourth choice of "Show zones while dragging".
    Entry {
        page: Page::Zones,
        title: "Pause to snap",
        about: "Hold still while dragging to show zones, no key needed",
        keywords: "pause rest hold still wait drag show zones without key",
        within: Some("Show zones while dragging"),
        topic: None,
    },
    entry(
        Page::Zones,
        "Show keys while dragging",
        "A strip on the screen names the wheel, right-click and the keys",
        "hints keys strip wheel scroll right-click tab half third split esc drag keyboard",
    ),
    entry(
        Page::Windows,
        "Focus border",
        "Windows accent follows Settings › Personalisation › Colours. None turns it off",
        "colour color highlight active swatch none custom hex amber blue teal green red pink white",
    ),
    entry(
        Page::Windows,
        "Pin border",
        "Border of a window pinned on top or kept out of workspace switches",
        "colour color swatch none custom hex amber blue teal green red pink white sticky topmost",
    ),
    entry(
        Page::Windows,
        "Tell me when a pinned window closes",
        "Click the notification to start the app again and pin its window",
        "notify notification reopen closed sticky topmost",
    ),
    entry(
        Page::Windows,
        "Pinned windows stay when I switch workspaces",
        "A window pinned on top isn't moved, minimized or closed",
        "pin topmost workspace switch sticky",
    ),
    entry(
        Page::Windows,
        "Cycle windows of other workspaces",
        "Next and Previous window of this app also go to windows a workspace not in use holds",
        "cycle app same window workspace shortcut",
    ),
    entry(
        Page::Windows,
        "Include minimized windows",
        "Next and Previous window of this app restore a minimized window",
        "cycle app same window minimized restore shortcut",
    ),
    entry(
        Page::Windows,
        "Move and resize from anywhere in a window",
        "Hold a key and drag to move, or right-drag to resize. Win leaves Alt+click to apps",
        "alt drag altsnap winscreen move resize anywhere win key right-drag",
    ),
    entry(
        Page::Windows,
        "When a window moves to another screen",
        "Let Windows scale it, keep pixel size or keep real size",
        "size pixels scale scaling dpi real move screen",
    ),
    entry(
        Page::Windows,
        "Also when I drag a window to another screen",
        "The same size after you drop a window on another screen",
        "size pixels scale dpi drag mouse",
    ),
    entry(
        Page::Windows,
        "Another window manager handles my windows",
        "Snapping and window moves step aside. The pointer remap keeps working",
        "komorebi glazewm leopardwm tiling coexistence",
    ),
    entry(Page::Workspaces, "Capture current windows", "Save which apps are where on this desk", "workspace save new"),
    entry(
        Page::Workspaces,
        "Use the workspaces of another desk",
        "Keep the same workspaces and apps on both desks, each with its own window places",
        "follow desk share sync same workspaces copy from stop following",
    ),
    entry(
        Page::Workspaces,
        "Use my setup here",
        "After a screen is replaced, removed or added, use the setup saved with the desk you had",
        "new monitor replaced screen swapped lost gone missing workspaces reset start fresh keep setup",
    ),
    entry(Page::Workspaces, "Update from screen", "Save the windows as they are now into a workspace", "capture"),
    entry(Page::Workspaces, "Switch now", "Put the apps of a workspace where they go", "workspace launch"),
    entry(
        Page::Workspaces,
        "Open alongside",
        "Switch without touching the other windows, just this once",
        "keep open leave alongside workspace",
    ),
    entry(
        Page::Workspaces,
        "Screens",
        "Which screens a switch to the workspace changes",
        "scope one screen all screens monitor display",
    ),
    entry(Page::Workspaces, "Start missing apps", "Apps that aren't open start, in the order above", "launch"),
    entry(
        Page::Workspaces,
        "Open with",
        "A path or link the app opens when a switch starts it",
        "folder file project vault url link argument start",
    ),
    entry(
        Page::Workspaces,
        "Bring back minimized windows",
        "A window saved minimized comes back, in its place",
        "minimized restore show all show every window",
    ),
    entry(
        Page::Workspaces,
        "Windows already open",
        "New windows always go to their place. Put windows back moves every window",
        "move leave stay where they are open",
    ),
    entry(Page::Workspaces, "Other windows", "Close asks each app first, so it can save", "close minimize leave"),
    entry(
        Page::Workspaces,
        "Close other windows",
        "Lists the open windows outside the workspace, then asks each to close",
        "close rest others quit clean up",
    ),
    entry(
        Page::Workspaces,
        "Set screens when switching",
        "Off leaves screens as they are",
        "display settings resolution refresh rate hdr brightness color profile monitor profile",
    ),
    Entry {
        page: Page::Workspaces,
        title: "Update from screens",
        about: "Save the screens as they are now into this workspace",
        keywords: "display capture resolution",
        within: Some("Set screens when switching"),
        topic: None,
    },
    entry(
        Page::Workspaces,
        "Also when these screens connect",
        "Sets these screens when this desk's screens are plugged in",
        "display plug dock",
    ),
    entry(
        Page::Workspaces,
        "Turn off this app",
        "The app stays in the workspace, and a switch leaves it alone",
        "disable skip off on row",
    ),
    entry(Page::Workspaces, "Export workspace", "Save a workspace to a file", "import share backup"),
    entry(Page::Workspaces, "Add an app", "Add an open window or an installed app", "picker store start menu"),
    entry(
        Page::Workspaces,
        "Put apps in place when they open",
        "A window that opens goes where the active workspace puts it, once",
        "auto apply rules automatic open",
    ),
    entry(
        Page::Workspaces,
        "Offer to restore after screens change",
        "When screens are plugged in or out, or the PC wakes, Seam asks before putting the workspace's windows back",
        "restore snap back plug unplug monitor wake sleep display change balloon",
    ),
    entry(
        Page::Workspaces,
        "Put windows back when screens return",
        "After a remote or streaming session, or when you dock again, the workspace's windows go back where they were",
        "restore snap back remote desktop rdp streaming dock undock monitor display session",
    ),
    entry(
        Page::Workspaces,
        "Show the workspace name when I switch",
        "A short label appears on each screen the switch changed",
        "label overlay name banner",
    ),
    entry(
        Page::Workspaces,
        "Apps that aren't open",
        "What Update from screen picks for each one first. You choose for each app when you update",
        "update capture remove closed delete keep turn off",
    ),
    entry(
        Page::Workspaces,
        "Wallpaper",
        "A picture for each screen, for each workspace and when no workspace sets one",
        "wallpaper background picture desktop image photo screen",
    ),
    entry(
        Page::Workspaces,
        "Change wallpaper with workspaces",
        "Each screen shows the picture its workspace sets. Turning this off puts your own wallpaper back",
        "wallpaper background picture desktop image spotlight slideshow",
    ),
    entry(
        Page::Workspaces,
        "Across all screens",
        "One picture, cut to where each screen stands",
        "wallpaper background picture span wide spanning panorama screens",
    ),
    entry(
        Page::Workspaces,
        "Space between screens",
        "The picture skips this much where two screens meet, for the bezels. 0 is none",
        "wallpaper background picture span gap bezel mm",
    ),
    entry(
        Page::Workspaces,
        "Put windows back",
        "Moved or minimized windows go back where the workspace puts them",
        "snap back drift status moved",
    ),
    entry(
        Page::Workspaces,
        "Delay before opening",
        "Start order, a delay and waiting for an app's window",
        "launch stage order wait minimized",
    ),
    entry(
        Page::Shortcuts,
        "Use suggested keys",
        "Give every shortcut with no keys one that doesn't clash",
        "hotkey keyboard suggest default fill not set record all mouse button side middle back forward",
    ),
    entry(Page::Shortcuts, "Line up screens", "Global shortcut", "hotkey keyboard"),
    entry(Page::Shortcuts, "Pause or resume pointer remap", "Global shortcut", "hotkey keyboard"),
    entry(
        Page::Shortcuts,
        "Pause Seam",
        "Pause or resume everything Seam does",
        "hotkey keyboard stop resume wait suspend",
    ),
    entry(
        Page::Shortcuts,
        "Raise brightness",
        "Raise the brightness of every screen that takes it, by the brightness step",
        "hotkey keyboard brightness brighter increase up screen monitor ddc",
    ),
    entry(
        Page::Shortcuts,
        "Lower brightness",
        "Lower the brightness of every screen that takes it, by the brightness step",
        "hotkey keyboard brightness dimmer decrease down screen monitor ddc",
    ),
    entry(
        Page::Shortcuts,
        "Brightness step",
        "How much each key changes it",
        "hotkey keyboard brightness step amount percent 5 10 20",
    ),
    entry(
        Page::Shortcuts,
        "Turn displays off",
        "Put every screen to sleep until a key or the mouse wakes it",
        "hotkey keyboard sleep power off screens monitors blank",
    ),
    entry(
        Page::Shortcuts,
        "Turn Night light on or off",
        "Turn Windows' Night light on if it is off, and off if it is on",
        "hotkey keyboard night light blue warm color evening sleep toggle",
    ),
    entry(
        Page::Shortcuts,
        "Reset screens",
        "Put back the change waiting to be kept, or else what Windows has saved",
        "hotkey keyboard emergency black screen display resolution undo revert restore",
    ),
    entry(
        Page::Shortcuts,
        "Jump to a screen",
        "Shows every screen. Click one or press its number to put the pointer there",
        "hotkey keyboard jump preview pointer game move cursor",
    ),
    entry(
        Page::Shortcuts,
        "Find the pointer",
        "Shows a ring or a dimmed screen where the pointer is",
        "hotkey keyboard locate locator find pointer cursor lost ring",
    ),
    entry(
        Page::Shortcuts,
        "Turn pointer wrap on or off",
        "Wrap the pointer at the edges of the desk, or stop",
        "hotkey keyboard wrap pointer edge opposite toggle",
    ),
    entry(
        Page::Shortcuts,
        "Show Seam's shortcuts",
        "Shows the shortcuts that are set, over the screen the pointer is on",
        "hotkey keyboard cheat sheet list overlay keys help reference",
    ),
    entry(
        Page::Shortcuts,
        "Switch screen's input",
        "One row for each screen that keeps a pair of inputs, set on Monitor controls",
        "hotkey keyboard input hdmi displayport kvm source switch screen monitor ddc",
    ),
    entry(Page::Shortcuts, "Move window left", "Global shortcut", "hotkey keyboard direction desk"),
    entry(Page::Shortcuts, "Move window right", "Global shortcut", "hotkey keyboard direction desk"),
    entry(Page::Shortcuts, "Move window up", "Global shortcut", "hotkey keyboard direction desk"),
    entry(Page::Shortcuts, "Move window down", "Global shortcut", "hotkey keyboard direction desk"),
    entry(Page::Shortcuts, "Focus window to the left", "Global shortcut", "hotkey keyboard direction activate"),
    entry(Page::Shortcuts, "Focus window to the right", "Global shortcut", "hotkey keyboard direction activate"),
    entry(Page::Shortcuts, "Focus window above", "Global shortcut", "hotkey keyboard direction activate up"),
    entry(Page::Shortcuts, "Focus window below", "Global shortcut", "hotkey keyboard direction activate down"),
    entry(Page::Shortcuts, "Swap with window to the left", "Global shortcut", "hotkey keyboard direction exchange"),
    entry(Page::Shortcuts, "Swap with window to the right", "Global shortcut", "hotkey keyboard direction exchange"),
    entry(Page::Shortcuts, "Swap with window above", "Global shortcut", "hotkey keyboard direction exchange up"),
    entry(Page::Shortcuts, "Swap with window below", "Global shortcut", "hotkey keyboard direction exchange down"),
    entry(
        Page::Shortcuts,
        "Focus on this window",
        "Minimize the others on its screen, and bring them back",
        "hotkey keyboard focus minimize others hide declutter",
    ),
    entry(
        Page::Shortcuts,
        "Spotlight",
        "Dim everything but the window you're using",
        "hotkey keyboard dim focus darken highlight",
    ),
    entry(Page::Shortcuts, "Grow window into its neighbour", "Global shortcut", "hotkey keyboard resize zone bigger"),
    entry(Page::Shortcuts, "Shrink window", "Global shortcut", "hotkey keyboard resize zone smaller"),
    entry(
        Page::Shortcuts,
        "Give window two thirds of its group",
        "Global shortcut",
        "hotkey keyboard priority main focus zone resize",
    ),
    entry(
        Page::Shortcuts,
        "Tile this screen's windows",
        "Global shortcut",
        "hotkey keyboard tile arrange organise layout zones screen",
    ),
    entry(
        Page::Shortcuts,
        "Quick layout",
        "Pick this screen's layout from the keyboard",
        "hotkey keyboard layout zones overlay switch screen",
    ),
    entry(
        Page::Shortcuts,
        "Size menu",
        "Share or take out the focused snapped window",
        "hotkey keyboard divider share half third quarter take out zone resize",
    ),
    entry(
        Page::Shortcuts,
        "Fit group to screen",
        "Stretch the focused window's group to fill its screen",
        "hotkey keyboard fit fill stretch group beside work area full screen",
    ),
    entry(
        Page::Shortcuts,
        "Next window in stack",
        "Put the next window of the focused window's stack on top",
        "hotkey keyboard stack cycle tab next zone behind",
    ),
    entry(
        Page::Shortcuts,
        "Next window of this app",
        "Go to another window of the focused window's app, the most recently used first",
        "hotkey keyboard cycle app same window switch next tab",
    ),
    entry(
        Page::Shortcuts,
        "Previous window of this app",
        "Go round the windows of the focused window's app the other way",
        "hotkey keyboard cycle app same window switch previous back tab",
    ),
    entry(
        Page::Shortcuts,
        "Previous window in stack",
        "Put the previous window of the focused window's stack on top",
        "hotkey keyboard stack cycle tab previous back zone behind",
    ),
    entry(
        Page::Shortcuts,
        "Float or tile this window",
        "Take the focused window out of smart tiling, or put it back in",
        "hotkey keyboard smart tiling float tile toggle",
    ),
    entry(
        Page::Shortcuts,
        "Next layout",
        "Arrange the tiled windows on the screen under the pointer the next way",
        "hotkey keyboard smart tiling layout family cycle columns rows grid",
    ),
    entry(
        Page::Shortcuts,
        "Fill the screen with this window",
        "Let the focused tiled window fill its screen, and press again to put it back in its tile",
        "hotkey keyboard smart tiling fill full maximize monocle zoom tile",
    ),
    entry(
        Page::Shortcuts,
        "Free all windows",
        "Stop smart tiling on the screen under the pointer, and put its windows back",
        "hotkey keyboard smart tiling free release untile restore",
    ),
    entry(
        Page::Shortcuts,
        "Show overview",
        "Every window on every screen and desktop, to search and go to",
        "hotkey keyboard overview expose mission control all windows virtual desktop search switch preview",
    ),
    entry(
        Page::Windows,
        "Open the overview from a corner",
        "Rest the pointer in a corner of the whole desk, with no button down. Off, or pick the corner",
        "hot corner screen corner overview expose mission control pointer mouse rest",
    ),
    entry(
        Page::Shortcuts,
        "Rotate windows",
        "Move every snapped window on the screen under the pointer to the next zone. Shift added goes back",
        "hotkey keyboard rotate cycle shift swap zones windows next previous tiling",
    ),
    entry(
        Page::Shortcuts,
        "Rotate windows across screens",
        "Move the windows of each screen to the next screen, and the last screen's to the first. Shift added goes back",
        "hotkey keyboard rotate cycle shift swap move windows screens monitors displays next previous",
    ),
    entry(
        Page::Shortcuts,
        "Scroll left",
        "On a Scrolling screen, focus the column on the left and scroll to it",
        "hotkey keyboard scrolling scroll strip column focus left previous",
    ),
    entry(
        Page::Shortcuts,
        "Scroll right",
        "On a Scrolling screen, focus the column on the right and scroll to it",
        "hotkey keyboard scrolling scroll strip column focus right next",
    ),
    entry(
        Page::Shortcuts,
        "Move column left",
        "Swap the focused window's column with the one on its left",
        "hotkey keyboard scrolling strip column move swap left",
    ),
    entry(
        Page::Shortcuts,
        "Move column right",
        "Swap the focused window's column with the one on its right",
        "hotkey keyboard scrolling strip column move swap right",
    ),
    entry(
        Page::Shortcuts,
        "Column width",
        "Give the focused window's column the next width: a third, a half, two thirds or full",
        "hotkey keyboard scrolling strip column width wider narrower size third half full",
    ),
    entry(
        Page::Shortcuts,
        "Reset sizes",
        "Put the screen under the pointer back to the layout it came from, or even out its tiles",
        "hotkey keyboard reset sizes proportions changed layout template restore even tiling",
    ),
    entry(Page::Shortcuts, "Pin window on top", "Global shortcut", "hotkey keyboard topmost always"),
    entry(Page::Shortcuts, "Keep window out of workspace switches", "Global shortcut", "hotkey keyboard sticky pin"),
    entry(Page::Shortcuts, "Release pinned windows", "Global shortcut", "hotkey keyboard unpin reset border"),
    entry(Page::Shortcuts, "Move window to next zone", "Global shortcut", "hotkey keyboard snap"),
    entry(Page::Shortcuts, "Move window to previous zone", "Global shortcut", "hotkey keyboard snap"),
    entry(Page::Shortcuts, "Capture current windows", "Global shortcut", "hotkey keyboard workspace"),
    entry(
        Page::Shortcuts,
        "Switch back to the previous workspace",
        "Global shortcut",
        "hotkey keyboard workspace back previous last",
    ),
    entry(
        Page::Shortcuts,
        "Snap back to this workspace",
        "Global shortcut",
        "hotkey keyboard workspace drift put back",
    ),
    entry(
        Page::Shortcuts,
        "Save windows to the active workspace",
        "Global shortcut",
        "hotkey keyboard workspace quick save capture update",
    ),
    entry(
        Page::Shortcuts,
        "Minimize this workspace",
        "Minimize the windows of the workspace in use",
        "hotkey keyboard workspace minimize put away hide",
    ),
    entry(
        Page::Shortcuts,
        "Close this workspace",
        "Lists the windows of the workspace in use, then asks each to close",
        "hotkey keyboard workspace close quit exit shut",
    ),
    entry(
        Page::Shortcuts,
        "Add window to workspace",
        "Add the focused window to workspace 1 to 9, counted in the order of the Workspaces page",
        "hotkey keyboard workspace add send move window row numbered one two three",
    ),
    entry(
        Page::Shortcuts,
        "Switch to next workspace",
        "Switch to the workspace after the one in use, in the order of the Workspaces page",
        "hotkey keyboard workspace next forward cycle step",
    ),
    entry(
        Page::Shortcuts,
        "Switch to previous workspace",
        "Switch to the workspace before the one in use, in the order of the Workspaces page",
        "hotkey keyboard workspace previous back cycle step",
    ),
    entry(
        Page::Shortcuts,
        "Move window to next workspace",
        "Take the focused window out of the workspace in use and add it to the next one",
        "hotkey keyboard workspace add send move window row next forward",
    ),
    entry(
        Page::Shortcuts,
        "Move window to previous workspace",
        "Take the focused window out of the workspace in use and add it to the previous one",
        "hotkey keyboard workspace add send move window row previous back",
    ),
    entry(Page::General, "Start with Windows", "Seam waits in the tray after you sign in", "login autostart"),
    entry(Page::General, "Offer to line up new screens", "Asks once when a screen Seam hasn't seen connects", ""),
    entry(
        Page::General,
        "When I sign in",
        "Nothing, offer my last session, or open a workspace",
        "session restore reboot sign out login startup workspace ask first",
    ),
    entry(
        Page::General,
        "Who reopens the apps",
        "Windows' Restart apps, or Seam, after you sign in",
        "session restore restart apps sign-in options twice",
    ),
    entry(
        Page::General,
        "Clicking the tray icon",
        "Right-click always shows the menu",
        "tray icon left-click open line up quick panel",
    ),
    entry(
        Page::General,
        "Scroll on the tray icon changes brightness",
        "Moves every screen by the brightness step, which is set on Shortcuts",
        "tray icon wheel scroll mouse brightness dim",
    ),
    entry(
        Page::Windows,
        "Step aside for games and full-screen apps",
        "Shortcuts, snapping and Spotlight wait until you leave it",
        "game fullscreen video presentation pause hotkeys",
    ),
    entry(Page::General, "Let other apps control Seam", "Stream Deck and tools on this PC", "api"),
    entry(
        Page::General,
        "Let assistants use Seam (MCP)",
        "Claude and other assistants can read status and switch workspaces",
        "mcp ai assistant claude chatgpt model context protocol",
    ),
    entry(
        Page::General,
        "Let assistants change workspaces",
        "Rename, edit and remove rows, each with an Undo notice",
        "mcp ai assistant edit undo",
    ),
    entry(
        Page::General,
        "seam-mcp.exe",
        "Copy setup for an assistant, or the path",
        "mcp ai assistant claude code codex desktop cursor json path copy setup",
    ),
    entry(Page::General, "Settings folder", "Export, import or open your settings", "config files"),
    entry(Page::General, "Debug log", "Writes remaps and screen changes to seam.log", "troubleshooting"),
    entry(Page::General, "Backups", "Copies of your settings, and putting one back", "backup restore copy lost reset"),
    entry(Page::About, "Check for updates every day", "Last checked, and check now", "update version"),
    entry(Page::About, "Install updates on their own", "Only while you're away from the computer", "update"),
    entry(Page::About, "Include pre-releases", "Get new features early", "update beta"),
    entry(Page::About, "Copy diagnostics", "Your version, Windows build, screens and saved borders", "support"),
    entry(Page::About, "Report a problem", "Opens a new GitHub issue", "support bug"),
    entry(Page::About, "Source code", "github.com/F3NN3X/seam", "github repository open"),
    entry(Page::About, "Licenses", "Seam's licence and the open source parts it uses", "license open source"),
    entry(
        Page::Help,
        "Getting started",
        "Line up your screens, pick zone layouts, capture a workspace",
        "first steps begin tutorial",
    ),
];

/// One entry for each Help topic, found by any word of its text.
static TOPICS: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let topic = |(i, t): (usize, &help::Topic)| Entry {
        page: Page::Help,
        title: t.title,
        about: "",
        keywords: "",
        within: None,
        topic: Some(i),
    };
    help::TOPICS.iter().enumerate().map(topic).collect()
});

pub fn find(query: &str) -> Vec<&'static Entry> {
    let query = query.trim().to_lowercase();
    let hit = |e: &&Entry| {
        [e.title, e.about, e.keywords, e.page.title()].iter().any(|t| t.to_lowercase().contains(&query))
            || e.topic.is_some_and(|i| help::TOPICS[i].mentions(&query))
    };
    ENTRIES.iter().chain(TOPICS.iter()).filter(hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_is_on_exactly_one_card() {
        for topic in help::TOPICS {
            let cards = help::CARDS.iter().filter(|(_, titles)| titles.contains(&topic.title)).count();
            assert_eq!(cards, 1, "{}", topic.title);
        }
        for title in help::CARDS.iter().flat_map(|(_, titles)| titles.iter()) {
            assert!(help::position(title).is_some(), "{title} isn't a topic");
        }
    }

    #[test]
    fn a_topic_names_settings_and_topics_that_exist() {
        for topic in help::TOPICS {
            for setting in topic.settings {
                let found = ENTRIES.iter().any(|e| e.page == setting.page && e.title == setting.title);
                assert!(found, "{}: {} isn't a search entry of {}", topic.title, setting.title, setting.page.title());
            }
            for title in topic.related {
                assert!(help::position(title).is_some(), "{}: {title} isn't a topic", topic.title);
            }
        }
    }

    #[test]
    fn every_row_of_the_screen_pages_is_found_by_its_title() {
        let rows = [
            (Page::Screens, "Use this screen"),
            (Page::Screens, "Refresh rate"),
            (Page::Screens, "Make this my main screen"),
            (Page::Screens, "Save current screens as preset"),
            (Page::MonitorControls, "Block DDC/CI on this screen"),
            (Page::MonitorControls, "Brightness code"),
            (Page::MonitorControls, "Lowest brightness"),
            (Page::MonitorControls, "Highest brightness"),
            (Page::MonitorControls, "Add a control by code"),
            (Page::MonitorControls, "Keep each screen's offset"),
            (Page::MonitorControls, "Wake from standby"),
            (Page::General, "Scroll on the tray icon changes brightness"),
            (Page::MonitorControls, "Read controls again"),
            (Page::MonitorControls, "Show controls without a name"),
            (Page::MonitorControls, "Show in the quick panel"),
            (Page::MonitorControls, "First input"),
            (Page::MonitorControls, "Second input"),
            (Page::ColorProfiles, "Add profile"),
            (Page::ColorProfiles, "Use my settings for this screen"),
            (Page::ColorProfiles, "HDR color profile"),
            (Page::Workspaces, "Update from screens"),
            (Page::Workspaces, "Also when these screens connect"),
            (Page::Shortcuts, "Brightness step"),
        ];
        for (page, title) in rows {
            let found = find(title).iter().any(|e| e.page == page && e.title == title);
            assert!(found, "{title} isn't found on {}", page.title());
        }
    }

    #[test]
    fn a_button_opens_the_row_it_sits_in() {
        let entry = |title| ENTRIES.iter().find(|e| e.title == title).map(Entry::anchor);
        assert_eq!(entry("Add code"), Some("Add a control by code"));
        assert_eq!(entry("Make this my main screen"), Some("Main screen"));
        assert_eq!(entry("Update from screens"), Some("Set screens when switching"));
    }
}
