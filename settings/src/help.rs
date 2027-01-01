//! What the Help page says, kept as data so search can find it. `**` marks the
//! exact label of something in Seam, which shows in bold.

use crate::panel::Page;

pub enum Block {
    Text(&'static str),
    List(&'static [&'static str]),
}

/// A row of the settings a topic is about, and where it is.
pub struct Setting {
    pub title: &'static str,
    pub page: Page,
    pub section: &'static str,
}

pub struct Topic {
    pub title: &'static str,
    /// The line under the title.
    pub about: &'static str,
    pub blocks: &'static [Block],
    /// The page the button under the text opens.
    pub opens: Option<Page>,
    pub settings: &'static [Setting],
    /// Topics to read next, by title.
    pub related: &'static [&'static str],
}

/// Help's cards: a page's name, and the titles of the topics under it.
pub const CARDS: &[(&str, &[&str])] = &[
    (
        "Displays",
        &[
            "Pointer and borders",
            "Line Up aids",
            "Glue and Not on my desk",
            "Pointer wrap",
            "Layout views",
            "Jump to a screen",
            "Find the pointer",
            "Screens",
            "Monitor controls",
            "Color profiles",
            "Input switching",
            "Night and timing",
            "Quick panel",
        ],
    ),
    ("Zones and workspaces", &["Zones", "Workspaces", "Where apps open", "When you sign in"]),
    (
        "Windows",
        &[
            "Moving windows",
            "Focus and Spotlight",
            "Pins and borders",
            "Cycling windows",
            "Apps running as administrator",
            "Pause and full-screen apps",
        ],
    ),
    ("Other apps", &["Shortcuts", "Stream Deck", "Local API", "Assistants (MCP)", "Updates", "Backups"]),
];

/// The three steps Help starts with: what to do, and the page that does it.
pub const GETTING_STARTED: &[(&str, &str, Page)] = &[
    (
        "Line up your screens",
        "Drag two lines across each border until the stripes run straight over the bezel",
        Page::Displays,
    ),
    (
        "Pick zone layouts",
        "Choose Columns, Rows, Grid, Priority, Main + stack or Stack + main for each screen",
        Page::Zones,
    ),
    ("Capture a workspace", "Arrange your windows, then save which app is where", Page::Workspaces),
];

/// The index of the topic titled `title`.
pub fn position(title: &str) -> Option<usize> {
    TOPICS.iter().position(|t| t.title == title)
}

impl Topic {
    /// Whether its title or text holds `query`, which is already lower case.
    pub fn mentions(&self, query: &str) -> bool {
        let has = |text: &str| plain(text).to_lowercase().contains(query);
        has(self.title)
            || self.blocks.iter().any(|block| match block {
                Block::Text(text) => has(text),
                Block::List(items) => items.iter().any(|item| has(item)),
            })
    }
}

/// The text without its bold marks.
pub fn plain(text: &str) -> String {
    text.replace("**", "")
}

use Block::{List, Text};

pub const TOPICS: &[Topic] = &[
    Topic {
        title: "Pointer and borders",
        about: "How the pointer crosses between your screens, and how Seam lines them up",
        blocks: &[
            Text(
                "Windows keeps the same pixel row when the pointer crosses to another screen, so between screens of different sizes it jumps. Seam puts it where the screens physically meet instead.",
            ),
            Text(
                "Press **Line up screens** on the Displays page, or Ctrl+Shift+Alt+L. Every screen shows its number, and for each border:",
            ),
            List(&[
                "Grab a line to move just that line. This sets the scale.",
                "Drag anywhere else to move both lines. This sets the height.",
                "Arrow keys nudge the selected line, Tab switches lines and R goes back to the guess from your screens' sizes",
                "Enter goes to the next border or finishes, Backspace goes back and Esc cancels",
            ]),
            Text(
                "When you finish, Seam saves the borders and turns on **Remap pointer at borders**. Ctrl+Shift+Alt+P pauses and resumes it. With **Also align Windows arrangement** on, Seam also moves your screens in Display settings to match.",
            ),
            Text(
                "Each set of screens is a desk, with its own borders, zones and workspaces. The desk menu under the page title lists them, with when each was last here, in your local time. It has **Rename this desk** and **Forget desks not seen in 30 days**.",
            ),
            Text(
                "**Edge resistance**, on Displays, holds the pointer at the edge to another screen until you push that many pixels past it, so you can grab a window's edge or corner there. It's off at 0, works at every border, and gives way while a mouse button is down, so dragging a window across is never slowed. It stays off while the remap is paused and during Line Up.",
            ),
            Text(
                "Seam relies on Windows' **Ease cursor movement between displays**, so the pointer can always leave a screen toward its neighbour. When it's off, the Displays page says so, and **Turn it on** turns it on for you and checks that Windows kept it. Seam never turns it off.",
            ),
            Text(
                "**Hide pointer while typing**, on Displays, turns Windows' own setting on or off, and checks that Windows kept it. Windows holds the value, so Seam shows what Windows has, and other apps or the Mouse settings can change it too.",
            ),
        ],
        settings: &[
            Setting { title: "Hide pointer while typing", page: Page::Displays, section: "Pointer" },
            Setting { title: "Remap pointer at borders", page: Page::Displays, section: "Pointer" },
            Setting { title: "Also align Windows arrangement", page: Page::Displays, section: "Pointer" },
            Setting { title: "Edge resistance", page: Page::Displays, section: "Pointer" },
            Setting { title: "Borders", page: Page::Displays, section: "Borders" },
        ],
        related: &["Line Up aids", "Glue and Not on my desk", "Layout views"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Line Up aids",
        about: "The stripes and typed measurements that help you line screens up",
        blocks: &[
            Text(
                "Each step names both screens with their models, such as \"Line up screen 3 (HDMI) with screen 4 (U3477)\", and says which way to move each line, such as straight below or level with the line on the reference screen.",
            ),
            List(&[
                "A band of faint stripes runs along the shared edge on both screens, 10 mm apart on your desk. If they run on straight across the edge, the screens are lined up. If they step, the offset is off, and if the spacing changes, the scale is off.",
                "A screen that reports no size gets no stripes",
                "With **Type measurements in Line Up** on, on the Displays page, M types the offset instead of dragging. It asks how many cm one screen's top or left edge is below or to the right of the other's, and moves the lines to match. Tab flips the direction, Enter applies and Esc closes the field.",
                "Typing needs both screens to report their size",
            ]),
        ],
        settings: &[Setting { title: "Type measurements in Line Up", page: Page::Displays, section: "Pointer" }],
        related: &["Pointer and borders", "Glue and Not on my desk"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Glue and Not on my desk",
        about: "For screens that touch on your desk but not in Windows, and the other way round",
        blocks: &[
            Text("Windows doesn't always have your screens as they stand on your desk. Line Up handles two cases."),
            Text(
                "**Glue** is for screens that touch on your desk but have a gap in Windows. Line Up offers each pair after the touching borders. Press G to glue it, then line the two up as they stand on your desk. The gap doesn't matter. A pair found from the screens' sizes starts glued, and a pair found only from the pixel layout starts off, so Enter skips it.",
            ),
            List(&[
                "The pointer rests at a glued edge until you push past it, 60 px unless you change **Glued edge push** on Displays, so an auto-hide taskbar there still shows. A quick flick crosses at once.",
                "Past the end of a glue, the edge is a dead edge, and Seam holds the pointer there",
                "**Match Windows to this layout** keeps glued screens apart, and refuses a move that would break a glue",
            ]),
            Text(
                "Screens that touch in Windows can be glued too, to make the pointer rest at one edge and not at the others. Choose **Glue** in a lined-up border's **...** menu on Displays, or press G in Line Up.",
            ),
            Text(
                "**Not on my desk** is for two screens that touch in Windows but not on your desk. Press N in Line Up, or choose **Not on my desk** in the border's **...** menu on Displays. The pointer stops at that edge both ways, or crosses to a glued screen past it. **On my desk** takes it back.",
            ),
            Text("Displays describes these borders as glued or \"Not on your desk\"."),
        ],
        settings: &[
            Setting { title: "Glued edge push", page: Page::Displays, section: "Pointer" },
            Setting { title: "Borders", page: Page::Displays, section: "Borders" },
        ],
        related: &["Pointer and borders", "Line Up aids"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Pointer wrap",
        about: "Move off one edge of the desk to come in at the opposite one",
        blocks: &[
            Text(
                "With **Wrap the pointer at the edges of the desk** on, on Displays, moving the pointer off an outer edge of your desk brings it in at the opposite edge, at the same place on the desk. Across screens with different scales, it lands at the same height on your desk, not the same row of pixels.",
            ),
            List(&[
                "**Wrap** picks both ways, left and right only, or up and down only",
                "**Only while holding** wraps only while Ctrl or Shift is down",
                "The pointer rests at the edge until you push past it as far as **Glued edge push** says, so an auto-hide taskbar there still shows",
                "An edge with a lined-up border, a glue or Not on my desk never wraps there, nor does one where a screen next to it in Windows reaches past it",
                "Past the end of a glue, the edge wraps only where no screen on your desk lies beyond it",
                "Where no screen on the opposite side is at that height, the pointer stays at the edge",
                "It doesn't wrap while a mouse button is down, while a game holds the pointer, while Jump is open, or out through a corner, so resting in a corner still opens the overview",
            ]),
            Text(
                "It needs **Remap pointer at borders**, and stays off while Seam is paused and during Line Up. A desk of one screen doesn't wrap. **Turn pointer wrap on or off** is a shortcut with no key until you set one, and says with a balloon which way it went. **Wrap the pointer at the edges** in the tray menu turns it over too, and tools can turn it on or off with pointer.wrap on the local API.",
            ),
        ],
        settings: &[
            Setting { title: "Wrap the pointer at the edges of the desk", page: Page::Displays, section: "Pointer" },
            Setting { title: "Wrap", page: Page::Displays, section: "Pointer" },
            Setting { title: "Only while holding", page: Page::Displays, section: "Pointer" },
            Setting { title: "Turn pointer wrap on or off", page: Page::Displays, section: "Pointer" },
            Setting { title: "Turn pointer wrap on or off", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Pointer and borders", "Glue and Not on my desk"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Layout views",
        about: "Your desk as it stands, and the arrangement as Windows has it",
        blocks: &[
            Text(
                "The **Physical layout** card on Displays shows your screens two ways. Switch between them above the map.",
            ),
            List(&[
                "**Seam** is your desk, at the screens' real sizes. A lined up border is a solid line, a glued one is dashed and one that isn't on your desk is dotted.",
                "**Windows** is the arrangement as Windows has it, in pixels. A gap shows a note such as \"18 px gap\".",
            ]),
            Text(
                "Click a screen to flash its number on it. **Show on screens** draws the chosen view on every real screen for a few seconds, with each screen's number and model and a band along each edge that has a neighbour. Esc or a click closes it.",
            ),
        ],
        settings: &[
            Setting { title: "Physical layout", page: Page::Displays, section: "Physical layout" },
            Setting { title: "Show on screens", page: Page::Displays, section: "Physical layout" },
        ],
        related: &["Pointer and borders", "Line Up aids"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Jump to a screen",
        about: "Show every screen and put the pointer on one, even out of a game",
        blocks: &[
            Text(
                "**Jump to a screen** shows a small picture of every screen. It opens on its shortcut, which has no key until you set one. You can also open it from the tray menu or the local API.",
            ),
            List(&[
                "Click a screen, or press its number from 1 to 9, to put the pointer there",
                "P picks the main screen, Left and Right the previous and next screen, and Home and End the first and last",
                "Shift with an arrow key moves a marker within a screen, and Enter jumps to where it is",
                "Esc or a right-click closes it without moving the pointer",
            ]),
            Text(
                "It works while Seam steps aside for a game, and while Seam is paused. With **Free a game's pointer** on, a jump out of a screen a game holds the pointer on lets go of it and brings the window under the pointer to the front, so the game doesn't take it back.",
            ),
            Text(
                "**Preview width** and **Preview height** set how large the preview gets. **Show screens** lays the screens out as Windows arranges them, or where they stand on your desk once your screens are lined up. **Preview style** is Compact, Bezelled or Custom, and **More preview options** has the colours, borders and bezels of Custom. **Copy to Custom** starts Custom from the style in use.",
            ),
            Text(
                "The picture of a screen showing protected video stays black. Tools can open the preview with pointer.jump on the local API, which can also jump straight to a screen.",
            ),
        ],
        settings: &[
            Setting { title: "Jump to a screen", page: Page::Displays, section: "Jump" },
            Setting { title: "Free a game's pointer", page: Page::Displays, section: "Jump" },
            Setting { title: "Jump to a screen", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Pause and full-screen apps", "Local API"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Find the pointer",
        about: "Show where the pointer is with a ring or a dimmed screen, and put a ripple at clicks",
        blocks: &[
            Text(
                "**Find the pointer** shows a ring, or a dimmed screen with a bright circle, where the pointer is. Each part is off until you turn it on, and the shortcut has no key until you set one.",
            ),
            List(&[
                "**Show on shake** shows it when you shake the pointer. **Shake sensitivity** sets how little shaking it takes. A slow drag, a window drag or a straight sweep is not a shake",
                "**Show after a jump** shows it where the pointer landed after Jump to a screen",
                "**Locator look**, **Locator size**, **Locator time** and **Locator colour** set what it looks like and how long it stays",
            ]),
            Text(
                "**Show a ripple at clicks** spreads a ring from every left and right click, in the two colours you pick. It is for showing someone where you click, and it is off until you turn it on.",
            ),
            Text(
                "It shows over every window and never takes a click or the focus. With Windows' Animation effects off, the ring appears and goes without fading, and a ripple is one still ring for a moment. With a contrast theme on, the theme's colours are used. It doesn't show while Seam steps aside for a game or full-screen app, or while Line Up is open. The shortcut still works while Seam is paused, and the shake and the ripple wait. **Show in recordings and streams** is off by default, so a recording, a screen share or a stream doesn't show the cue; turn it on to have it there. Tools can show it with pointer.locate on the local API.",
            ),
        ],
        settings: &[
            Setting { title: "Find the pointer", page: Page::Displays, section: "Find the pointer" },
            Setting { title: "Show on shake", page: Page::Displays, section: "Find the pointer" },
            Setting { title: "Show a ripple at clicks", page: Page::Displays, section: "Find the pointer" },
            Setting { title: "Find the pointer", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Jump to a screen", "Pause and full-screen apps"],
        opens: Some(Page::Displays),
    },
    Topic {
        title: "Screens",
        about: "Change what Windows sets on each screen, and put it back if it goes wrong",
        blocks: &[
            Text(
                "**Screens**, under Displays, has the settings Windows keeps for each screen. Pick a screen at the top, and **Identify screen** shows its number on it.",
            ),
            List(&[
                "**Display** has **Resolution**, **Refresh rate**, **Orientation**, **Scale**, **Use this screen** and **Main screen**. A screen you turn off has only the switch to turn it on, and Seam won't turn off the last screen in use.",
                "**Color** has **HDR** and the **Color profile**, and **Brightness** is below it for a screen that has one",
                "A change that can leave a screen black (resolution, refresh rate, orientation, HDR, turning a screen off) applies at once but isn't saved by Windows yet. HDR is the exception: Windows saves it as soon as it is set, and Seam turns it back with the rest. **Keep these display settings?** asks, and **Undo changes**, Esc or doing nothing for 15 s puts the previous settings back, even if the Seam window closes. **Keep changes** saves them.",
                "**Scale** and **Main screen** apply at once, and a notice offers Undo",
                "Quitting Seam, signing out and an update put a waiting change back first",
                "**Presets** keep what the screens are set to (the main screen, resolution and refresh rate, orientation, scale, HDR, color profile and brightness, but not monitor controls) under a name, for this desk. **Save current screens as preset** takes them as they are now. **Apply** puts a preset on the screens without switching workspaces, and a change that can leave a screen black asks to be kept like any other. A screen in the preset that isn't connected is skipped. The **…** menu has **Update from screens**, **Rename**, **Set shortcut** and **Delete**, which offers Undo. Presets are in the tray menu under **Display presets**, and stay on this PC.",
            ]),
            Text(
                "Windows has no documented way to set the scale, so Seam uses one it doesn't publish. If a Windows update changes it, Scale may refuse a change and say so.",
            ),
        ],
        settings: &[
            Setting { title: "Screens", page: Page::Screens, section: "Display" },
            Setting { title: "Presets", page: Page::Screens, section: "Presets" },
        ],
        related: &["Monitor controls", "Color profiles", "Workspaces"],
        opens: Some(Page::Screens),
    },
    Topic {
        title: "Monitor controls",
        about: "Brightness and the settings a screen keeps itself, over DDC/CI",
        blocks: &[
            Text(
                "Brightness goes through DDC/CI for an external screen and through Windows for a laptop's own. A screen that answers neither gets software dimming: a dark veil you can click through, never fully black. Seam asks the screens one at a time, away from the pointer, and sends only the latest value while a slider moves.",
            ),
            Text(
                "**Monitor controls**, under Displays, lists what the screen says it can do, grouped as **Picture**, **Sound**, **Other controls** and **Input**. Only the controls with a name show, and **Show controls without a name** adds the rest. **Read controls again** asks the screen once more.",
            ),
            List(&[
                "**Advanced** sets the **Lowest brightness** and **Highest brightness** for a screen that lights up differently, the **Brightness code**, **Block DDC/CI on this screen** for one that slows down when asked, and **Add a control by code**",
                "**Raise brightness**, **Lower brightness** and **Turn displays off** are on Shortcuts, with no keys until you set them. **Brightness step**, there, is how far each key moves it: 5%, 10% or 20%.",
                "**Show in the quick panel** picks the controls the quick panel shows for this screen. Brightness is always there, and so is **Color temperature** when the screen lists it.",
                "**Wake from standby**, under Advanced, sends the power-on code to a screen that lists it, for one that doesn't wake by itself. The quick panel has a **Wake screen** button for the same screens. Seam sends no other power value.",
                "**Keep each screen's offset**, in the **All screens** section at the top, makes **All screens** in the quick panel move every screen by the same amount, so screens set apart stay apart, stopping at 0% and 100%. It is off by default, and **All screens** then sets every screen to one value.",
                "**Scroll on the tray icon changes brightness**, on General, moves every screen by the **Brightness step** for each notch of the mouse wheel over the icon, and shows the level in the icon's tip. It is off by default and off while Seam is paused, and the wheel is taken only when the taskbar is under the pointer, not a window over it. The wheel works over the icon on the taskbar.",
            ]),
            Text(
                "Some monitors answer slowly or wrongly. If another brightness app such as Twinkle Tray, Monitorian or a vendor tool is running, it may fight Seam over DDC/CI: close it, or block DDC/CI on this screen.",
            ),
        ],
        settings: &[
            Setting { title: "Monitor controls", page: Page::MonitorControls, section: "Picture" },
            Setting { title: "Raise brightness", page: Page::Shortcuts, section: "Displays" },
            Setting { title: "Lower brightness", page: Page::Shortcuts, section: "Displays" },
            Setting { title: "Brightness step", page: Page::Shortcuts, section: "Displays" },
            Setting { title: "Turn displays off", page: Page::Shortcuts, section: "Displays" },
            Setting { title: "Scroll on the tray icon changes brightness", page: Page::General, section: "Startup" },
        ],
        related: &["Screens", "Input switching", "Quick panel"],
        opens: Some(Page::MonitorControls),
    },
    Topic {
        title: "Color profiles",
        about: "Which color profile each screen uses",
        blocks: &[
            Text(
                "**Color profiles**, under Displays, lists the .icc and .icm profiles tied to the screen you pick, in file name order, with the default marked and where each comes from (for you or for everyone). Windows uses the default to show colors on that screen.",
            ),
            List(&[
                "**Add profile** takes a file and installs it in Windows. Files that aren't screen profiles are refused.",
                "**Make default** switches the screen's colors at once, with Undo. The **Color profile** on Screens does the same.",
                "A profile's menu has **Show in folder**, **Remove from this screen** and **Remove from Windows**. The last one deletes the file, also for other accounts on this PC that use it, and asks first.",
                "**Use my settings for this screen** picks between your profiles and the ones Windows sets for every account",
                "A screen with HDR also has an **HDR color profile**, used while HDR is on",
            ]),
        ],
        settings: &[Setting { title: "Color profiles", page: Page::ColorProfiles, section: "Options" }],
        related: &["Screens", "Workspaces"],
        opens: Some(Page::ColorProfiles),
    },
    Topic {
        title: "Input switching",
        about: "Send a screen to its other input with one shortcut",
        blocks: &[
            Text(
                "A screen that lists two or more inputs can keep a pair of them. On **Monitor controls**, under **Input**, turn on **Switch input with a shortcut**, pick the **First input** and the **Second input**, and record a **Shortcut**. The key sends the screen to the other input of the pair, or to the first when Seam can't read the one it shows.",
            ),
            List(&[
                "Shortcuts has a **Switch screen 1's input** row for each screen with a pair. It has no suggested keys.",
                "The tray menu has a **Switch input** submenu with one item for each such screen, and Stream Deck has a Switch input key",
                "When a key or the menu can't switch, an \"Input not switched\" notice says why",
            ]),
            Text(
                "A screen may drop out of Windows while it shows its other input, as it does when you unplug it. Seam then sees a new desk until the screen is back. Some screens go back to their first input by themselves.",
            ),
        ],
        settings: &[
            Setting { title: "Switch input with a shortcut", page: Page::MonitorControls, section: "Input" },
            Setting { title: "Switch screen's input", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Monitor controls", "Stream Deck", "Shortcuts"],
        opens: Some(Page::MonitorControls),
    },
    Topic {
        title: "Night and timing",
        about: "Brightness through the day, Night light and when screens turn off",
        blocks: &[
            Text("**Night and timing**, under Displays, has nothing per screen. It has four cards."),
            List(&[
                "**Brightness by time of day** changes the brightness of every screen that takes it, in up to 12 steps, each a time on a 15-minute grid and a level. **Smooth transition** glides from one step to the next. A screen you change by hand keeps that level until the next step. The schedule applies again 8 seconds after the PC wakes or Seam starts, and stays on this PC.",
                "**Night light** turns Windows' Night light on or off and sets its **Strength** and **Schedule**: Off, Sunset to sunrise or Set hours, with **Turn on at** and **Turn off at**. Seam reads every change back from Windows, and when Windows didn't take one it puts it back and says why. Night light has to be opened once in Windows Settings first, and the card says so until then.",
                "**Light and dark mode** switches Windows' app and system theme by itself. **At set times** has a **Light from** and a **Dark from** time, and **Follow Night light** is dark while Night light is on. **What to change** picks apps and system, apps only or system only. Only those two Windows settings change: wallpaper, accent color and contrast themes stay as they are, and with a contrast theme on Seam does nothing. A change you make by hand stays until the next time, and a start or a wake keeps it too. Seam sets the look for now only when you turn a mode on or change it, or when the schedule changed since Seam last set the look. It waits while Seam is paused, stepped aside for a game or in safe mode. Windows' own **Choose your mode** setting still works, and Off is the undo. It is off until you choose a mode, and stays on this PC.",
                "**Screen timeout** sets how long Windows waits before it turns the screens off, plugged in and on battery, from 1 minute to 5 hours or Never. It changes the active power plan, the same value as Windows Settings.",
            ]),
            Text(
                "**Turn Night light on or off** is a shortcut with no key until you set one, **Night light** is in the tray menu, and Stream Deck has a Night light key. Windows keeps Night light in storage it doesn't document, so a Windows update may stop Seam from changing it.",
            ),
        ],
        settings: &[
            Setting {
                title: "Brightness by time of day",
                page: Page::NightAndTiming,
                section: "Brightness by time of day",
            },
            Setting { title: "Smooth transition", page: Page::NightAndTiming, section: "Brightness by time of day" },
            Setting { title: "Night light", page: Page::NightAndTiming, section: "Night light" },
            Setting { title: "Strength", page: Page::NightAndTiming, section: "Night light" },
            Setting { title: "Schedule", page: Page::NightAndTiming, section: "Night light" },
            Setting { title: "Light and dark mode", page: Page::NightAndTiming, section: "Light and dark mode" },
            Setting { title: "Light from", page: Page::NightAndTiming, section: "Light and dark mode" },
            Setting { title: "Dark from", page: Page::NightAndTiming, section: "Light and dark mode" },
            Setting { title: "What to change", page: Page::NightAndTiming, section: "Light and dark mode" },
            Setting { title: "Screen timeout", page: Page::NightAndTiming, section: "Screen timeout" },
            Setting { title: "Turn Night light on or off", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Monitor controls", "Quick panel", "Stream Deck"],
        opens: Some(Page::NightAndTiming),
    },
    Topic {
        title: "Quick panel",
        about: "Brightness, Night light and workspaces from the tray icon",
        blocks: &[
            Text(
                "Set **Clicking the tray icon**, on General, to **Opens the quick panel**, and a left click on the icon opens a small panel at the taskbar. Right-click still shows the menu. It closes when you click away or press Esc, and a second click on the icon closes it.",
            ),
            List(&[
                "**Brightness** for all screens (**All screens**) and for each screen, with the controls you tick under **Show in the quick panel** on Monitor controls: a slider, a list or Mute",
                "**Switch input** for a screen with a pair",
                "**Night light** with its **Strength**, when Night light is set up in Windows",
                "A **Workspace** list, which switches the way a shortcut does",
                "**Turn displays off** and **Open settings**",
            ]),
            Text(
                "The mouse wheel over a slider moves it by 2. The panel is a window of the settings program that starts on each click, so nothing stays running, and the Seam window and the panel can be open together.",
            ),
        ],
        settings: &[Setting { title: "Clicking the tray icon", page: Page::General, section: "Startup" }],
        related: &["Monitor controls", "Night and timing", "Workspaces"],
        opens: Some(Page::General),
    },
    Topic {
        title: "Zones",
        about: "Hold a key while you drag a window to drop it into a zone",
        blocks: &[
            Text(
                "Pick a layout for each screen: Columns, Rows, Grid, Priority, Main + stack or Stack + main. Then hold Shift while you drag a window. The zones show on the screen under the pointer, and letting go drops the window into the one that's lit.",
            ),
            List(&[
                "Hold Ctrl as well to cover several zones with one window",
                "**Show zones while dragging** and **Span zones** change the two keys",
                "**Gap between zones** sets the space between zones and the screen edge",
                "**Restore size when dragged out** gives a window its old size back when you drop it outside a zone",
                "**Swap with the window already in a zone** makes a window you drop on a held zone trade places with it; off lets them overlap",
            ]),
            Text(
                "While zones show, the lit zone is where the window will land, and thin grey outlines show where any window it pushes aside will go. Until you let go:",
            ),
            List(&[
                "**Scroll the mouse wheel** to step through the whole zone, 1/2, 1/3, 2/3, the zone with its neighbour, and the whole screen. It stops at either end. A share sits on the side of the zone nearest the pointer and follows it",
                "**Right-click** drops the window where you let go, without a zone",
                "**Tab** steps through the zone, the zone with its neighbour on the side you lean to, and the whole screen. **Shift+Tab** goes back, unless Shift is your show key. With Alt held, Tab is Windows' Alt+Tab",
                "**1**, **2** or **3** give the window a half, a third or two thirds of it, and **0** all of it. The rest becomes a zone of its own, and a window that was there moves into it. The layout is saved as **Changed**, and a notification offers Undo for 8 seconds",
                "The **arrows** pick the side the part sits on, until the pointer moves to another zone",
                "**Esc** drops the window where you let go, without a zone",
            ]),
            Text(
                "Hold Ctrl as you let go outside the zones to take a window out of the layout; the others close the gap. It works for a snapped window that is alone in its zone, and a notification offers Undo for 8 seconds.",
            ),
            Text(
                "Other keys, clicks and moves reach your apps as usual. **Pause**, in **Show zones while dragging**, shows the zones when you hold the pointer still for a moment while dragging, with no key. **Show keys while dragging** puts a strip on the screen that names the wheel, right-click and these keys.",
            ),
            Text(
                "Drag the edge of a window in a zone and the windows in the zones on the other side follow it. No window goes below the smallest size its app allows: the edge beyond it moves instead. When you let go, the window fits its zone again and the screen's layout shows as **Changed**. Esc puts everything back. **Resize neighbours with a window** turns this off.",
            ),
            Text(
                "Between two snapped windows, the gap has a handle you can't see until the pointer is on it, then a slim bar shows. Drag it and the windows on both sides follow, with the same smallest sizes, and the layout is saved as **Changed** when you let go. Esc puts everything back. Right-click it to give the left or top window 1/2, 1/3, 2/3, 1/4 or 3/4 of the two, or to take one of them out: it leaves its zones with its old size, and the others stay. A gap under 4 px has no handles, so **Size menu** on Shortcuts opens the same choices for the focused window. It has no key until you set one. **Handles between snapped windows** turns the handles off.",
            ),
            Text(
                "**Snap beside a window**: while zones show, or once the pointer rests with **Pause**, point at the edge of another window and the outline shows the dragged window taking half of that window's place on that side, with the other window in the rest. The wheel, or 1, 2 and 3, change the share to 1/2, 1/3 or 2/3. On a screen with zones, the drop splits the zone that window holds, the layout shows as **Changed**, and a notification offers Undo for 8 seconds. On a screen with no zones, the two windows become a group: dragging the edge between them resizes both, the gap has a handle, and dropping a third window beside one of them adds it. A window you drag away, minimize, maximize or close leaves the group. Groups last until Seam restarts. The middle of a held zone still swaps. Turn off **Snap beside a window** on Zones to drop over windows as before.",
            ),
            Text(
                "**Stacks** put several windows in one zone, one on top of the others. Press **S** while zones show in a drag, and the drop stacks the window on the one in the zone instead of swapping with them; the strip says so, and S again goes back to swapping. While a window of a stack is the one you're using, a slim row of bars at the bottom of its zone shows how many windows the stack has, the one on top brighter. **Next window in stack** and **Previous window in stack** on Shortcuts put another one on top, and a window you click, or pick with Alt+Tab or the taskbar, is on top too. The others stay in the zone behind it. A notification offers Undo for 8 seconds after a drop makes a stack. A window you drag out, close, minimize, maximize or move or swap to another zone with a key leaves its stack, and a swap by dragging, an edge or a handle moves and resizes the whole stack. Windows behind the top are only behind it, so one smaller than the top's zone, or a top that can't fill it, leaves them showing round its edges. A workspace keeps its stacks, and a restart of Seam finds them again.",
            ),
            Text(
                "**Arrange new windows automatically**, on the Windows page, turns smart tiling on for your screens, on the virtual desktop you are on. It needs zones on, and is off on every screen and desktop until you turn it on. Each window that opens there takes a share of the screen: with **Smart**, the largest window's space is split along its longer side; **Columns**, **Rows** and **Grid** share the screen evenly in that shape; **Main + stack** gives the first window the biggest share, beside the others or above them on a portrait screen; **Three columns** keeps the first window in the middle. A window that can't shrink to its share joins a stack in that space, and takes a share of its own once there is room. A window you close leaves a gap the others fill. A minimized window's space waits a moment, then closes too, and restoring it gives it its space back, or a share; windows minimized together, as by Win+D, keep their spaces until they come back, or for 30 seconds with none back. A window a workspace switch minimizes gives its space up a moment after the switch, as one you minimize does. While Seam is paused, a full-screen app is in front, zones are off or a workspace switches, nothing moves, and the gaps close afterwards. Dialogs, small helper windows, windows that can't be resized, apps under **Left alone** and windows a workspace or an app rule places are never tiled, nor is an app whose rule has **Leave out of smart tiling**. A tiled window you saved in a workspace is tiled again when you restore it after minimizing. Dragging works as with any zones: drop in the middle of a window to swap, or press S to stack; drop on its edge to split its space; drag a gap's handle to resize both sides. A tiled window you drag away floats where you drop it, and the others fill its space. One you move with Win+arrow keys or resize by hand, one its app moves, and one a workspace switch moves, floats where it is and is never moved back, and the others fill its space too. A maximized one keeps its space. Main + stack and Three columns keep the main window's share when you drag its handle; Columns, Rows and Grid share the screen evenly again when a window opens or closes. **Next layout** on Shortcuts steps the screen under the pointer through the layouts, and **Fill the screen with this window** lets a tiled window take its whole screen until you press it again. **Float or tile this window** on Shortcuts takes the focused window out of tiling, or puts it back in. **Free all windows** in the tray menu, or its shortcut, turns tiling off on the screen and puts every window back where it was before it was tiled. A notification offers Undo for 8 seconds: it turns tiling on again and puts the windows you haven't moved since back in their places. Each virtual desktop keeps its own arrangement, and deleting one ends its arrangement, and after a restart of Seam, or when a screen that was off comes back, the windows take the same tiles again. A window pinned on top is never tiled. **Save from windows** keeps an arrangement as a layout.",
            ),
            Text(
                "**Scrolling**, under smart tiling on Windows, makes each new window a column on a strip that can be wider than the screen. A new column is half the screen wide and opens after the focused one, and the screen shows whole columns from one column's left edge. The columns out of view wait outside every screen, so none ever shows on a screen next to it; they are still in Alt+Tab, the taskbar and the overview, and the one you go to scrolls into view. **Scroll left** and **Scroll right** on Shortcuts focus the next column and scroll to it, **Move column left** and **Move column right** swap the focused window's column with its neighbour, and **Column width** gives it the next width: a third, a half, two thirds or the full screen. With Win held, the mouse wheel over a screen that scrolls on the desktop you are on scrolls it a column at a time. A drag, the gap handles and the Float key work as on any tiled screen, and a handle drag gives a column the nearest of those widths. An app that moves a waiting window back onto a screen leaves the strip and floats there. While Seam is paused, steps aside or has zones off, when a screen is plugged in or out, and when Scrolling turns off or Seam quits, every waiting window comes back onto its screen. If Seam crashes, the waiting windows come back the next time Seam starts. A strip holds up to 32 columns, and a window that opens or is dropped past that floats. Rotate windows and Reset sizes don't apply to a Scrolling screen.",
            ),
            Text(
                "**Put windows back when Seam quits**, under Tiling on Windows, is off until you turn it on. With it on, **Quit Seam** in the tray menu, or a quit from the Seam window, frees every tiled screen on every virtual desktop first, as **Free all windows** does, and waits a moment for the windows to move. An update, a restart Seam did for you, a crash, signing out or shutting down keeps the arrangement, as it does for pinned windows.",
            ),
            Text(
                "**Rotate windows across screens** on Shortcuts moves the windows on each screen to the next screen in Seam's numbering, and the last screen's to the first; the same key with Shift added goes the other way, and it has no key until you set one, and it works with zones off. A window in a zone goes to the same zone on the next screen if that screen has one, and a stack goes as one. Otherwise the window keeps its place and size relative to the screen, scaled to the next screen's density and kept inside it. A maximized window stays maximized. A screen with smart tiling on, Scrolling included, keeps its windows and receives none, and minimized, pinned, sticky, kept-on-top and administrator windows, windows of apps the zones leave alone and Seam's own stay where they are. It offers Undo for 8 seconds, and it is released while Seam steps aside for a game.",
            ),
            Text(
                "**Rotate windows** on Shortcuts moves every window snapped in the zones of the screen under the pointer to the next zone in zone order, and the last to the first; the same key with Shift added goes the other way. A stack goes as one. Windows that float, pinned and sticky windows, windows of apps running as administrator stay where they are, and a zone one of them holds is stepped over. A minimized window, or one on another virtual desktop, keeps its zone for when it is back, so nothing rotates into it. Empty zones are open steps. A tiled screen rotates its tiles the same way, and a window you moved by hand floats first. **Reset sizes** puts a screen whose layout shows **Changed** back to the layout it came from, with that layout's proportions, and its windows follow; a tiled screen's splits even out, and Main + stack goes back to its default main share. Seam finds the layout by how it is cut, so a layout with a zone added or removed can't be reset. Both offer Undo for 8 seconds, and neither has a key until you set one.",
            ),
            Text(
                "**Fit group to screen** stretches the focused window's group to fill its screen, keeping each window's share and order. A window in zones already fills its screen, and a window in no group takes the whole work area without being maximized. A notification offers Undo for 8 seconds. The shortcut has no key until you set one.",
            ),
            Text(
                "**Edit layout** opens the editor on the screen itself. Click a zone to split it side by side or top and bottom, drag a divider, or merge two neighbours, then press **Done**. Esc throws the changes away and Ctrl+Z undoes the last one.",
            ),
            Text(
                "A layout you make is for the screen you made it on, and that screen's tab shows it under **Your layouts**. **Used on...** in its **...** menu ties it to other screens or to any screen, and **Show all screens** lists every layout, each tied one saying which screen it's for.",
            ),
            Text(
                "Your own layouts are kept in a library that every desk and screen shares, each with a tile under the built-in ones. Click one to give it to the screen: the windows on it move into the new zones, one to a zone and snapped ones first, and when any moved, a notification offers Undo for 8 seconds. Or use its **...** menu to edit, rename, duplicate or delete it. Editing one changes every screen that uses it, and deleting one leaves those screens with their zones. **New layout** starts one from a single zone, and **Edit layout** on a template saves what you make as a new one, leaving the template as it was.",
            ),
            Text(
                "**Save from windows** makes a library layout from where the windows on the screen are now, a zone for each, and snaps them in. They need to line up: no overlaps, and straight lines across the screen that separate them. A layout that is none of the tiles shows as **Changed**, and **Save as layout** keeps it in the library.",
            ),
            Text(
                "**Screen margins** keep room free on each side of the chosen screen, in pixels at 100% scale: they grow with the screen's scaling, and no side takes more than a quarter of the screen. Zones, Tile and Fit group, Quick layout, smart tiling, windows snapped beside each other and the overview's drop targets all stay inside what is left. Maximized and full-screen windows, Line Up and the pointer are not affected, and neither are the places a workspace saves. Each screen on each desk has its own margins, and windows smart tiling holds move when you let go of a slider; others move the next time they are snapped.",
            ),
            Text(
                "**Keep windows in their zones** is experimental. It moves snapped windows back after a screen, resolution or scaling change, or after the PC wakes.",
            ),
            Text(
                "**Tile this screen's windows** puts the loose windows on a screen into its zones in one go: the one you are using gets the biggest zone, and the others take the nearest free one. A screen with no layout is given one that fits the number of windows, from two columns up to a 3x3 grid. It takes up to nine windows and leaves pinned, sticky, minimized and administrator windows alone. Tile windows in the tray menu does it for a screen too, and a notification offers Undo for 8 seconds. The shortcut has no key until you set one.",
            ),
            Text(
                "**Quick layout** opens a small panel on the screen under the pointer with that screen's layouts as numbered thumbnails: the built-in ones, the custom layouts made for it, then None. Press 1 to 9 to pick one, or use the arrows and Enter (the arrows scroll past nine). Ctrl+Z undoes the last pick made there, Esc or a click outside closes it, and the panel stays open after a pick so you can try another. A pick moves the windows on that screen as clicking a tile does. With zones off the panel says so, and a pick is still saved. The shortcut has no key until you set one.",
            ),
            Text("Layouts belong to the desk, so each set of screens keeps its own."),
        ],
        settings: &[
            Setting { title: "Show zones while dragging", page: Page::Zones, section: "Snapping" },
            Setting { title: "Span zones", page: Page::Zones, section: "Snapping" },
            Setting { title: "Gap between zones", page: Page::Zones, section: "Snapping" },
            Setting { title: "Screen margins", page: Page::Zones, section: "Snapping" },
            Setting { title: "Snap beside a window", page: Page::Zones, section: "Snapping" },
            Setting { title: "Arrange new windows automatically", page: Page::Windows, section: "Tiling" },
        ],
        related: &["Workspaces", "Where apps open", "Moving windows"],
        opens: Some(Page::Zones),
    },
    Topic {
        title: "Moving windows",
        about: "Move, focus and swap windows by the way your screens stand on your desk",
        blocks: &[
            Text("Left means left on your desk, as the screens physically stand, not in Windows' pixel layout."),
            List(&[
                "Shift+Win+Alt+arrows move the focused window. A window in a zone goes to the next zone that way, then onto the screen next to it.",
                "Ctrl+Shift+Alt+arrows focus the nearest window that way",
                "Swap trades places with the nearest window that way. It has no key until you set one.",
            ]),
            Text(
                "A window in a zone can take room from its neighbours. **Grow window into its neighbour** and **Shrink window** move the divider beside it, towards the bigger neighbour first. **Give window two thirds of its group** makes it the main window on its screen, and pressing it again puts the zones back. The windows beside it follow, and no window goes below the smallest size its app allows. A changed layout shows as Custom on the Zones page. These have no key until you set one.",
            ),
            Text(
                "**When a window moves to another screen**, on the Windows page, sets the size a window gets there: **Let Windows scale it**, **Keep pixel size** or **Keep real size**. **Also when I drag a window to another screen** does the same for a window you drop with the mouse.",
            ),
            Text(
                "**Move and resize from anywhere in a window**, on the Windows page, is Off until you pick a key. It lets you hold that key and drag anywhere in a window to move it, or right-drag to resize it from the nearest edge or corner. A maximized window comes back to its normal size under the pointer. Hold the show key as well and the window snaps into zones as with any drag. Some apps use Alt+click themselves, such as VS Code for an extra cursor, so you can pick Win or Ctrl+Alt as the key instead. Full-screen apps, excluded apps and apps running as administrator get the click as usual.",
            ),
            Text(
                "**Show overview** fills every screen with the windows on it: a live preview of each, or its app's icon when Windows has no preview to give, as for a minimized window or one on another virtual desktop. Windows on other desktops show under that desktop's name. Type to search by title or app, use the arrows, Tab or the mouse to pick one, and press Enter or click it to go to it; a window on another desktop takes you to that desktop. Drag a window onto a zone, or onto another screen with no zones, to move it there. On a screen smart tiling arranges, the window floats over that zone. Windows only lets an app move its own windows between desktops, so the overview can't. Esc closes it and goes back to the window you were using. Open it from the tray menu too. The shortcut has no key until you set one.",
            ),
            Text(
                "**Open the overview from a corner**, on the Windows page, is Off until you pick a corner: top left, top right, bottom left or bottom right. Push the pointer into that corner of the whole desk and leave it there a moment, with no mouse button down, and the overview opens. It opens once per visit: move away and back to open it again. Only a corner on the outside of the desk counts, never one where two screens meet, so on two screens side by side, top left is the left screen's. Nothing opens during a drag, while Seam is paused or steps aside, with a full-screen app in front, or while the overview is already open.",
            ),
            Text(
                "In **Show overview**, Ctrl+Tab and Page Down go to the first window of the next virtual desktop's group, and Ctrl+Shift+Tab and Page Up to the previous one, wrapping around. The mouse wheel over a group's label does the same. With a search typed, only groups with a match count.",
            ),
            Text(
                "Seam leaves alone the windows of apps running as administrator, windows that aren't responding, and its own.",
            ),
            Text(
                "If komorebi, GlazeWM or LeopardWM is running, Seam leaves placing windows to it. **Another window manager handles my windows** does the same for any other one.",
            ),
        ],
        settings: &[
            Setting {
                title: "Move and resize from anywhere in a window",
                page: Page::Windows,
                section: "Moving and resizing",
            },
            Setting {
                title: "When a window moves to another screen",
                page: Page::Windows,
                section: "Moving and resizing",
            },
            Setting { title: "Open the overview from a corner", page: Page::Windows, section: "Moving and resizing" },
            Setting { title: "Move window left", page: Page::Shortcuts, section: "Windows" },
        ],
        related: &["Focus and Spotlight", "Zones", "Shortcuts"],
        opens: Some(Page::Shortcuts),
    },
    Topic {
        title: "Focus and Spotlight",
        about: "Minimize the rest, or dim everything but the window you use",
        blocks: &[
            List(&[
                "**Focus on this window** minimizes the other windows on its screen, and pressing it again brings them back. Windows pinned on top or kept out of workspace switches stay, and so do the zones' excluded apps.",
                "**Spotlight** dims everything but the window you're using, on every screen. Press it again to turn it off. With the desktop or taskbar in front, the dim is hidden.",
            ]),
            Text(
                "Neither has a key until you set one on the Shortcuts page. Focus on this window leaves placing windows to another window manager if one is running, and Spotlight keeps working next to it.",
            ),
        ],
        settings: &[
            Setting { title: "Focus on this window", page: Page::Shortcuts, section: "Windows" },
            Setting { title: "Spotlight", page: Page::Shortcuts, section: "Windows" },
        ],
        related: &["Moving windows", "Shortcuts"],
        opens: Some(Page::Shortcuts),
    },
    Topic {
        title: "Apps running as administrator",
        about: "Why Seam can't move the windows of an elevated app",
        blocks: &[
            Text(
                "Windows doesn't let an app move the windows of an app that runs with more rights. That's why an elevated app's window can't move with Seam.",
            ),
            List(&[
                "To manage them, quit Seam and start it with Run as administrator. Seam then manages both, but its Start with Windows entry still starts it normally.",
                "Or leave those windows alone. The pointer remap and Line Up work either way.",
            ]),
        ],
        settings: &[],
        related: &["Moving windows", "Pause and full-screen apps"],
        opens: None,
    },
    Topic {
        title: "Pins and borders",
        about: "Keep a window on top, and mark the one with focus",
        blocks: &[
            List(&[
                "**Pin window on top** keeps the focused window above the others until you press it again",
                "**Keep window out of workspace switches** makes it sticky: a switch never moves, minimizes or closes it, and capture leaves it out",
                "**Release pinned windows**, in the tray menu, takes back every pin and border Seam set. Quitting Seam does the same.",
            ]),
            Text("The pin keys have no key until you set one on the Shortcuts page."),
            Text(
                "**Focus border** colours the border of the window that has focus. A pinned window gets an amber border, which wins over the focus border. Both colours are picked from a list on the Windows page, with **None** for no border and **Custom** for any other.",
            ),
            Text(
                "**Tell me when a pinned window closes** tells you after the app closes. Click the notification to start it again and pin its new window.",
            ),
            Text(
                "**Pinned windows stay when I switch workspaces** makes a switch leave a window pinned on top alone, like a sticky one.",
            ),
        ],
        settings: &[
            Setting { title: "Focus border", page: Page::Windows, section: "Borders" },
            Setting { title: "Pin border", page: Page::Windows, section: "Borders" },
            Setting { title: "Tell me when a pinned window closes", page: Page::Windows, section: "Pinned windows" },
            Setting {
                title: "Pinned windows stay when I switch workspaces",
                page: Page::Windows,
                section: "Pinned windows",
            },
        ],
        related: &["Focus and Spotlight", "Workspaces"],
        opens: Some(Page::Windows),
    },
    Topic {
        title: "Cycling windows",
        about: "Step through the windows of the app you are using",
        blocks: &[
            Text(
                "**Next window of this app** and **Previous window of this app** on Shortcuts go to another window of the app that has focus, across every screen. They have no key until you set one on the Shortcuts page, and Use suggested keys fills them too.",
            ),
            Text(
                "The first press goes to the window of the app you used last, and the presses after it go on round in that order, once each, back to where you began. A window pinned on top comes last in that order. Wait a moment, or change window yourself, and the next press starts again from what you used last. Previous goes round the other way.",
            ),
            List(&[
                "**Cycle windows of other workspaces** is off, so a window a workspace not in use holds is passed over",
                "**Include minimized windows** is on, so a minimized window is restored when the cycle goes to it",
                "A window on another virtual desktop is included, and going to it takes Windows to that desktop",
                "Windows that aren't responding and Seam's own are always passed over",
                "A window of an app that runs as administrator is passed over too, since Windows won't let Seam switch to it. Seam says so once for each app",
            ]),
            Text(
                "The keys let go while Seam is paused or steps aside for a game. **Next window in stack** is a different key: it works inside one zone.",
            ),
        ],
        settings: &[
            Setting { title: "Cycle windows of other workspaces", page: Page::Windows, section: "Cycling windows" },
            Setting { title: "Include minimized windows", page: Page::Windows, section: "Cycling windows" },
        ],
        related: &["Pins and borders", "Pause and full-screen apps"],
        opens: Some(Page::Windows),
    },
    Topic {
        title: "Workspaces",
        about: "Save which app is where, then put them back with one shortcut",
        blocks: &[
            Text(
                "A workspace saves which app is on which screen and in which zone, how each window shows, and which one had the focus, for the desk you have connected.",
            ),
            List(&[
                "**Capture current windows** lists the windows it will save, with the ones usually open only for a moment already unticked. Untick any other, name the workspace and save. Only app windows with a taskbar button count.",
                "**Switch now**, the workspace's shortcut or **Workspaces** in the tray menu puts each app back. Windows already in place aren't touched.",
                "**Open alongside**, on a workspace's menu, switches once and leaves the other windows alone, whatever **Other windows** says",
                "When a switch can't start or move an app, a notice names it and says why, and the workspace's page keeps the note until you switch again or Seam restarts. Press **Esc**, or click the notice, to stop a switch that is starting apps: it starts no more, windows already placed stay, and **Other windows** isn't applied.",
                "**Start missing apps** starts the ticked apps that aren't running, and **Other windows** leaves, minimizes or closes the rest. Close only asks, so an app with unsaved work stays open.",
                "**Bring back minimized windows** brings back a window that was minimized at capture, onto its place or maximized. It counts as moved while it's minimized, so Snap back and auto-apply restore it.",
                "**Update from screen** saves the windows as they are now and keeps your edits. When some of the workspace's apps aren't open, it asks what to do with each: **Keep**, **Turn off** or **Remove**",
            ]),
            Text(
                "The table is an editor, and each change saves at once with Undo. Pick where an app goes and how it shows. The rows are the start order: drag one by its grip, or press Alt+Up and Alt+Down. Click an app's name for a delay and **Wait for this app's window before opening the next**. **Add an app** picks one from the open windows or the Start menu.",
            ),
            Text(
                "**Zones**, under the table, gives each screen the layout a switch sets before it places the apps: **Keep as is**, **No zones**, a built-in layout or one from your library. Capture and **Update from screen** record the layout each screen has. A library layout you edit changes here too.",
            ),
            Text(
                "**Display settings**, under it, is off until you turn on **Set screens when switching**. Then a switch also sets what the workspace keeps of each screen, ticked in its list: the main screen, resolution and refresh rate, orientation, scale, HDR, color profile, brightness and monitor controls. Turning it on takes what is set now, and **Update from screens** takes it again. Each screen is found by its model and serial number wherever it is plugged in, one that isn't connected is skipped, and a screen is never turned on or off. A change that can leave a screen black waits in **Keep these display settings?** for the whole set and goes back after 15 s. On the desk's default workspace, **Also when these screens connect** sets them when the desk's screens are plugged in, without moving any window. They are kept on this PC only.",
            ),
            Text(
                "The **Now** column shows how each app is doing. When something moved or was minimized, or a screen's layout isn't the workspace's, **Put windows back** puts it back. That's Snap back, which also has a shortcut, **Snap back to this workspace**.",
            ),
            Text(
                "**Switch back to the previous workspace** is a shortcut, and the first item of **Workspaces** in the tray menu. It goes to the workspace that was in use before this one, and pressing it again goes back.",
            ),
            Text(
                "**Put apps in place when they open** sends an app of the workspace in use to its place once, a moment after you open it yourself.",
            ),
            Text(
                "An app that updates itself into a new folder, such as Discord, or a Store app such as Terminal, is still found after an update. A switch moves its window, or starts the version that is installed now, and the row is changed to that version. A row from a synced settings folder keeps the path it was saved with.",
            ),
            Text(
                "**Remember folders and pages** is off until you turn it on. Then a capture also saves the folder each Explorer window shows and the page each browser shows, and a switch that starts the app opens it there. An app that's already open is never sent anywhere. Only folders on this PC's own drives (not mapped ones) and http or https pages are kept. Private windows are skipped when their title says so. Export leaves them out, and import drops them. With it off, nothing is read, and **Forget saved folders and pages** removes the ones saved.",
            ),
            Text(
                "**Open with**, under an app's name, makes a switch that starts the app open something I type: a full path on this PC's own drives, which goes to the app as its one argument, or a link that starts with http, https, obsidian, vscode, vscode-insiders or spotify, which opens in whatever app handles it. A path is also refused for a script host such as cmd, PowerShell or Python, which would run it, though that list is no guarantee. Anything else is refused and shows under the app when the switch ends, as does an app that can't start there. It is never captured, Export leaves it out, import drops it, and only this window sees it. An app that's already open is never sent anywhere.",
            ),
            Text(
                "**Add an app** also has an **Other** tab for a folder, web links, a terminal or an editor folder. A **Folder** opens in Explorer, **Web links** open as tabs of one new window of a browser, a **Terminal** opens Windows Terminal with tabs that each have a profile, a starting folder and, if you like, a startup command, and an **Editor folder** opens a folder in VS Code or another editor. Each is a row of its own, and a switch starts it only when its window isn't open. A startup command runs only when a switch starts that terminal, and only in PowerShell and Command Prompt tabs. Seam keeps it on this PC, for your account only: exports leave it out, imports drop it, and another app or an assistant can't read or set it.",
            ),
            Text(
                "**Apps that aren't open**, on All workspaces, is what each app starts at when **Update from screen** asks about the apps with no window open: **Keep** starts it when you switch, **Turn off** keeps it but leaves it out, **Remove** takes it out. It starts at **Keep**, and a notification offers Undo for 8 seconds, which puts everything back in the same place, as long as you haven't changed the workspace since. An app counts as open when it has a window Seam didn't take, such as on another desktop, off every screen or already held by another row (a suspended app's window can count too), and nothing is removed or turned off when no app of the workspace is open. **Save windows to the active workspace** keeps them either way.",
            ),
            Text(
                "**Save windows to the active workspace** is a shortcut that saves into the workspace in use without opening Seam. Click its notification within 8 seconds to undo it.",
            ),
            Text(
                "**Close this workspace** and **Minimize this workspace** are in the **…** menu of a workspace, in the tray menu under **Workspaces**, and on Shortcuts. They take the windows the workspace's apps match, and no others: a second window of the same app that no row describes stays open. Windows that are pinned, kept out of workspace switches or running as administrator are never taken. **Close this workspace** lists the windows first, so you can untick any you want to keep, then asks each to close the way its close button does, so an app with unsaved work asks you first. Seam never ends a process. **Minimize this workspace** doesn't ask, and a notification offers Undo for 8 seconds. **Close other windows…**, on the same menu of a workspace, lists the open windows that aren't part of it and closes the ones you leave ticked, so the workspace stays open.",
            ),
            Text(
                "**Add window to workspace 1** to **9** on Shortcuts add the focused window to that workspace, counted in the order of the list. A window with no row there gets a new one at the end with where it is now and **Start if it's closed** off, so a switch places it but never starts it. A window that already has a row there updates that row's place and keeps its start details and order. It never takes the window out of another workspace. Seam's own windows, apps under Left alone, apps running as administrator, windows kept out of workspace switches and windows with no taskbar button are refused, and a notice says why. A notification offers Undo for 8 seconds. None has a key until you set one.",
            ),
            Text(
                "**Switch to next workspace** and **Switch to previous workspace** on Shortcuts go through the desk's workspaces in the order of the list, from the one in use, and go round at the ends. **Move window to next workspace** and **Move window to previous workspace** take the focused window's row out of the workspace in use and add it to the next or previous one; the notification offers Undo for 8 seconds. None has a key until you set one. **Show the workspace name when I switch**, on All workspaces, names the workspace for a moment on each screen the switch changed.",
            ),
            Text(
                "Workspaces, zones, wallpaper and display presets belong to a set of screens, a desk. When you replace, remove or add a screen that is another desk, so the pages look empty, but nothing is lost: it is all saved with the desk you had, and is there again if the screen comes back. Overview, Displays, Zones and Workspaces say which desk that is, with **Use my setup here**. After a replaced screen, everything is copied, with the old screen's things on the new one. After a removed or added one, this desk uses the same workspaces as the other, and the rest is copied for the screens both have. Workspaces that were shared with another desk stay shared. No window moves and no app starts, the desk you had isn't changed, and a notification offers Undo for 8 seconds. **Start fresh** hides the note until Seam restarts.",
            ),
            Text(
                "A desk with no workspaces yet offers to copy another desk's: **Copy workspaces from** puts each screen's apps on the screen in the same place, the same monitor first, then the main screen, then left to right. Apps from a screen this desk doesn't have stay where they are. The workspace in use, the default and the sign-in choice stay behind, and a notification offers Undo for 8 seconds. Seam learns a desk's screens when it is connected, so a desk you haven't connected since this version isn't offered.",
            ),
            Text(
                "**Use the workspaces of**, beside it, keeps the two desks in step instead: one set of workspaces and apps, and a place for each window on each desk. An app you add, remove, turn off or change on one is the same on the other, and so are the names, order, shortcuts and settings of the workspaces. Moving a window on one desk never moves it on the other, and each desk keeps its own zones, wallpapers, display settings, default and workspace in use. An app that is new to a desk starts on the screen in the same place. Deleting a workspace on either desk deletes it on both. **Stop following** leaves this desk the workspaces it has, as its own. A desk that uses another's workspaces can't be used by a third, and no window moves when the desks are brought in step.",
            ),
            Text(
                "**Offer to restore after screens change** is off until you turn it on. Then, when screens are plugged in or out or the PC wakes and a window of the workspace in use isn't where it puts it, a notice asks to restore the workspace. Clicking it puts that workspace's windows back and leaves other windows alone. With **Keep windows in their zones** on, Seam waits for it to finish first.",
            ),
            Text(
                "**Put windows back when screens return** is on until you turn it off. When you come back to a desk after its screens were swapped out, such as after a remote or streaming session or when you dock again, Seam puts the windows of the workspace in use back without asking.",
            ),
            Text(
                "The workspace in use shows as Active in the list, and as Active, moved once one of its windows moved. **Set as default**, on a workspace's menu, makes it the one in use when Seam starts and none is remembered.",
            ),
        ],
        settings: &[
            Setting { title: "Put apps in place when they open", page: Page::Workspaces, section: "All workspaces" },
            Setting {
                title: "Offer to restore after screens change",
                page: Page::Workspaces,
                section: "All workspaces",
            },
            Setting {
                title: "Put windows back when screens return",
                page: Page::Workspaces,
                section: "All workspaces",
            },
            Setting {
                title: "Show the workspace name when I switch",
                page: Page::Workspaces,
                section: "All workspaces",
            },
            Setting { title: "Apps that aren't open", page: Page::Workspaces, section: "All workspaces" },
            Setting {
                title: "Bring back minimized windows",
                page: Page::Workspaces,
                section: "When you switch to a workspace",
            },
            Setting { title: "Set screens when switching", page: Page::Workspaces, section: "Display settings" },
        ],
        related: &["Zones", "Where apps open", "When you sign in"],
        opens: Some(Page::Workspaces),
    },
    Topic {
        title: "Where apps open",
        about: "Send an app to a place whenever it opens",
        blocks: &[
            Text(
                "**Where apps open**, on the Windows page, sends an app's window to a place whenever it opens, with or without a workspace. **Add an app**, then pick its screen and zone, or the full screen.",
            ),
            Text(
                "**Put apps in place when they open** on Workspaces handles the workspace in use: a window goes where that workspace's row for the app says. An app rule is for any other time. When the workspace in use has a row for an app, it owns every window of that app and the rule never applies to it.",
            ),
            Text(
                "A rule moves a window once, a moment after it opens. Dialogs, windows that open while a workspace switches, apps that run as administrator and apps Seam leaves alone stay where they open, and so does a window whose rule's screen isn't connected.",
            ),
            Text(
                "**...**, **Edit** and **Keep on top** on an app's row pin its windows as you would by hand, once, a moment after they open. Choose **Doesn't move** as its place to only pin it. **Release pinned windows** takes the pin back, and the rule leaves that window alone until it's opened again.",
            ),
            Text(
                "Apps Seam never manages are in **Where apps open** too, as \"Workspaces leave it alone\". Remove an app there to manage it again.",
            ),
            Text(
                "**...**, **Edit** and **Leave out of smart tiling** on an app's row keep its windows floating on a screen where **Arrange new windows automatically** is on. Choose **Doesn't move** as its place to only do that.",
            ),
            Text(
                "**...**, **Edit** and **Send new windows to** on an app's row name a workspace: a new window of the app joins it as a row that doesn't start the app, whether or not **Put apps in place when they open** is on. While that workspace is in use the window goes where its row says; otherwise it stays where it opened, and the next switch to that workspace places it. An app that already has a row there keeps its row. The rule's own place isn't used then, and a rule for a workspace on another desk does nothing.",
            ),
        ],
        settings: &[
            Setting { title: "Where apps open", page: Page::Windows, section: "Where apps open" },
            Setting { title: "Left alone", page: Page::Windows, section: "Where apps open" },
            Setting { title: "Send new windows to", page: Page::Windows, section: "Where apps open" },
            Setting { title: "Put apps in place when they open", page: Page::Workspaces, section: "All workspaces" },
        ],
        related: &["Workspaces", "Zones", "Pins and borders"],
        opens: Some(Page::Windows),
    },
    Topic {
        title: "When you sign in",
        about: "What Seam does on this desk when you sign in",
        blocks: &[
            Text(
                "**When I sign in**, on General, picks what Seam does on this desk when it starts at sign-in: **Nothing** (the default), **Offer my last session** or **Open a workspace**. Starting Seam by hand does none of them.",
            ),
            Text(
                "**Offer my last session** keeps a hidden last session for each desk: which apps are where, and which are pinned. At sign-in Seam asks whether to restore it. A click puts the windows back in their zones and pins them again. Nothing starts without the click.",
            ),
            Text(
                "**Open a workspace** switches to the workspace you pick, like any workspace switch. **Ask first** is on by default: Seam shows \"Open <workspace>? Click to open\" and waits for the click. Off, it switches about 10 seconds after the taskbar is up. If a full-screen app is in front it waits, up to 3 minutes after Seam starts. A pause by hand cancels it. It acts on the desk that is current then. An app Windows starts by itself at sign-in gets up to a minute after Seam starts to show its window: Seam starts the other apps first, and starts that one only if it hasn't shown up by then.",
            ),
            Text(
                "**Who reopens the apps** picks **Windows**, where Seam puts each window back as it appears, or **Seam**, where Seam starts the missing apps itself.",
            ),
        ],
        settings: &[
            Setting { title: "Start with Windows", page: Page::General, section: "Startup" },
            Setting { title: "When I sign in", page: Page::General, section: "Startup" },
            Setting { title: "Who reopens the apps", page: Page::General, section: "Startup" },
        ],
        related: &["Workspaces", "Where apps open"],
        opens: Some(Page::General),
    },
    Topic {
        title: "Pause and full-screen apps",
        about: "When Seam steps aside, and how to pause it yourself",
        blocks: &[
            Text(
                "**Step aside for games and full-screen apps**, on Windows, is on by default. While a game, a video or a slide show fills a screen, Seam gives its shortcuts back to that app, shows no zones when you drag, and turns Spotlight and the focus border off. Everything comes back when you leave it.",
            ),
            Text(
                "**Pause Seam**, in the tray menu or on a shortcut you set on Shortcuts, does the same by hand and also turns the pointer remap off and leaves new windows where they open. It isn't saved, so Seam is running again after a restart.",
            ),
        ],
        settings: &[
            Setting {
                title: "Step aside for games and full-screen apps",
                page: Page::Windows,
                section: "Games and other window managers",
            },
            Setting { title: "Pause Seam", page: Page::Shortcuts, section: "Displays" },
        ],
        related: &["Shortcuts", "Apps running as administrator"],
        opens: Some(Page::Windows),
    },
    Topic {
        title: "Shortcuts",
        about: "Keys that work anywhere in Windows, even with this window closed",
        blocks: &[
            Text("Shortcuts work anywhere in Windows, even with the Seam window closed."),
            List(&[
                "Ctrl+Shift+Alt+L lines up your screens",
                "Ctrl+Shift+Alt+P pauses or resumes the remap",
                "Pause Seam has no key until you set one, and pauses or resumes everything",
                "Shift+Win+Alt+arrows move the focused window, and Ctrl+Shift+Alt+arrows focus the window that way",
                "Swap, grow, shrink, two thirds, tile, next and previous zone, the pins, capture, Snap back, Switch back, quick save, Focus on this window and Spotlight have no key until you set one",
                "Switch to next workspace, Switch to previous workspace, Move window to next workspace and Move window to previous workspace have no key until you set one, and go round the list from the workspace in use",
            ]),
            Text(
                "**Show Seam's shortcuts** has no key until you set one. It opens a sheet over the screen the pointer is on with the shortcuts that are set, in the sections of this page, each as its name and keys. Esc, a click, the shortcut again or another app closes it. You can also open it from the tray menu, the command bar or the local API.",
            ),
            Text(
                "Each workspace can have its own shortcut too. Press **Change** on a row, then the keys. Esc keeps the old ones and Backspace clears them. Ctrl+Shift+Alt plus a number is a good choice, since Ctrl+Alt alone types characters on many keyboards.",
            ),
            Text(
                "The middle mouse button and the two side buttons, **Mouse 4** (back) and **Mouse 5** (forward), work like a key in any shortcut, with Ctrl, Alt or Win held. Press the button while the row records. On their own they do what they always did. The app under the pointer doesn't get the click, and they don't work while an app running as administrator is in front, unless Seam runs as administrator too.",
            ),
            Text("If another app already holds a shortcut, its keys turn red and Seam keeps running without it."),
        ],
        settings: &[
            Setting { title: "Line up screens", page: Page::Shortcuts, section: "Displays" },
            Setting { title: "Capture current windows", page: Page::Shortcuts, section: "Workspaces" },
            Setting { title: "Show Seam's shortcuts", page: Page::Shortcuts, section: "Windows" },
        ],
        related: &["Moving windows", "Focus and Spotlight", "Workspaces"],
        opens: Some(Page::Shortcuts),
    },
    Topic {
        title: "Stream Deck",
        about: "Put Seam on Stream Deck keys",
        blocks: &[
            Text(
                "The Seam plugin puts Seam on Stream Deck keys. It talks to Seam through the local API, so **Let other apps control Seam** on General has to stay on.",
            ),
            List(&[
                "Switch workspace, Snap back and Save windows",
                "Line up screens, Pause or resume remap, and Zones on or off",
                "Next zone, Previous zone, Move window and Focus window",
                "Pin on top, Release pinned windows, and Desk, which shows the desk's name",
                "Switch input, which sends a screen to the other input of its pair, and Night light",
            ]),
            Text(
                "To install it, open the co.f3nn3x.seam.streamDeckPlugin file, and the Stream Deck app adds a Seam group to its actions. When Seam isn't running, every key says so and reconnects by itself.",
            ),
        ],
        settings: &[Setting {
            title: "Let other apps control Seam",
            page: Page::General,
            section: "Other apps and assistants",
        }],
        related: &["Local API", "Assistants (MCP)"],
        opens: Some(Page::General),
    },
    Topic {
        title: "Local API",
        about: "Let tools on this PC read status and switch workspaces",
        blocks: &[
            Text(
                "Tools on this PC can control Seam through its local API, the way the Stream Deck plugin does. They can read status, switch workspaces, line up screens and move windows.",
            ),
            Text(
                "**Let other apps control Seam**, on General, turns it on or off, and says how many apps are connected. The Seam window has its own connection, so it keeps working either way.",
            ),
        ],
        settings: &[Setting {
            title: "Let other apps control Seam",
            page: Page::General,
            section: "Other apps and assistants",
        }],
        related: &["Stream Deck", "Assistants (MCP)"],
        opens: Some(Page::General),
    },
    Topic {
        title: "Assistants (MCP)",
        about: "Let an AI assistant read status and switch workspaces",
        blocks: &[
            Text(
                "An AI assistant that speaks MCP, such as Claude, can use Seam through seam-mcp.exe, which sits next to seam.exe. On General, **Copy setup for…** copies what you need to add it. Seam never runs it or edits another app's settings.",
            ),
            List(&[
                "**Claude Code**: run claude mcp add --scope user seam -- \"<path>\" in a terminal",
                "**Codex**: run codex mcp add seam -- \"<path>\" in a terminal",
                "**Claude Desktop, Cursor and others**: add {\"mcpServers\": {\"seam\": {\"command\": \"<path>\"}}} to the assistant's MCP settings, with each backslash in the path doubled",
                "**Path only** copies the path to seam-mcp.exe",
            ]),
            Text(
                "**Let assistants use Seam (MCP)**, on General, is off until you turn it on, and takes effect at once. **Let other apps control Seam** has to be on too. While it is off, the assistant is told so and can't do anything.",
            ),
            List(&[
                "It can read status and your workspaces, switch workspaces, Snap back and Switch back",
                "A switch from an assistant never closes windows",
                "**Let assistants change workspaces** lets it also Quick save, create, rename and remove rows of a workspace, change where a row goes or how it is shown, and turn on **Bring back minimized windows**. Each change shows a notice you can click to undo.",
                "It can't change which programs a workspace starts, its shortcut, or what happens to other windows, and it can't close windows or change your settings",
            ]),
        ],
        settings: &[
            Setting {
                title: "Let assistants use Seam (MCP)",
                page: Page::General,
                section: "Other apps and assistants",
            },
            Setting {
                title: "Let assistants change workspaces",
                page: Page::General,
                section: "Other apps and assistants",
            },
            Setting { title: "seam-mcp.exe", page: Page::General, section: "Other apps and assistants" },
        ],
        related: &["Local API", "Stream Deck"],
        opens: Some(Page::General),
    },
    Topic {
        title: "Updates",
        about: "How Seam finds, checks and installs new versions",
        blocks: &[
            Text("About shows your version and the result of each update check."),
            List(&[
                "**Check for updates every day** looks once a day, and **Check now** looks straight away",
                "**Install updates on their own** installs only while you're away from the computer",
                "**Include pre-releases** gets new features early. They may have rough edges.",
            ]),
            Text(
                "The updater only installs releases signed with Seam's key. The Store copy is updated by the Microsoft Store.",
            ),
        ],
        settings: &[
            Setting { title: "Check for updates every day", page: Page::About, section: "Updates" },
            Setting { title: "Install updates on their own", page: Page::About, section: "Updates" },
            Setting { title: "Include pre-releases", page: Page::About, section: "Updates" },
        ],
        related: &["Shortcuts", "Backups"],
        opens: Some(Page::About),
    },
    Topic {
        title: "Backups",
        about: "The copies Seam keeps of your settings, and how to put one back",
        blocks: &[
            Text(
                "Seam keeps a copy of all your settings on this PC, in the backups folder next to its settings. A copy holds everything: workspaces with their folders, pages and startup commands, and the display settings. It stays on this PC, even when your settings are in a folder.",
            ),
            List(&[
                "Before each update, import and restore",
                "Once a day, the first time Seam saves your settings that day",
                "When a newer Seam first moves your settings forward",
                "When your settings didn't load, so nothing in them is lost",
                "Whenever you click **Back up now**",
            ]),
            Text(
                "Seam keeps the last 20 made before a change and the last 7 daily ones. The ones you make stay until you delete them, and of settings that didn't load the newest 50 and the first one stay.",
            ),
            Text(
                "**Restore this backup…** in a backup's menu puts those settings back. Your current settings are backed up first. A backup from an older Seam is brought up to date, and one from a newer Seam leaves out the settings this version doesn't know. With your settings in a folder, your other PCs get the restored settings too.",
            ),
            Text(
                "If a setting can't be read, for example one from a newer Seam, only that setting goes back to its default. The rest load as they were.",
            ),
        ],
        settings: &[Setting { title: "Backups", page: Page::General, section: "Backups" }],
        related: &["Updates"],
        opens: Some(Page::General),
    },
];
