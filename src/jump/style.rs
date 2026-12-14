//! Jump's settings, and the looks its preview comes in. The looks are kept in code, so a
//! preset can change here without touching saved settings; Custom is the user's own.

use crate::palette;
use serde::{Deserialize, Serialize};

/// The smallest preview the size settings give, in pixels.
pub const MIN_PREVIEW: (u32, u32) = (160, 120);
/// The largest border, padding, bezel, margin or depth, in pixels.
pub const MAX_STYLE_PX: u32 = 25;

/// How the preview arranges the screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// As Windows has them, with the empty runs between them cut short.
    Windows,
    /// Where they stand on the desk, from the Displays page's physical layout.
    Desk,
}

impl Layout {
    /// "windows" or "desk". Anything else reads as "windows".
    pub fn parse(name: &str) -> Layout {
        if name == "desk" { Layout::Desk } else { Layout::Windows }
    }
}

/// Which look the preview has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Compact,
    Bezelled,
    Custom,
}

impl Style {
    /// "compact", "bezelled" or "custom". Anything else reads as "compact".
    pub fn parse(name: &str) -> Style {
        match name {
            "bezelled" => Style::Bezelled,
            "custom" => Style::Custom,
            _ => Style::Compact,
        }
    }
}

/// One look of the preview. Colours are `#RRGGBB` or a swatch name, "accent" being Windows'
/// accent colour. Sizes are pixels at 100% scale, 0 to `MAX_STYLE_PX`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct JumpStyle {
    /// One colour for a solid fill, or two for a gradient from the top left to the bottom right.
    pub background: Vec<String>,
    pub border_px: u32,
    pub border_color: String,
    /// How far the border's light top-left and dark bottom-right edges reach in, for a raised look.
    pub border_depth: u32,
    /// Between the border and the screens.
    pub padding_px: u32,
    /// Round each screen's picture, with rounded corners.
    pub bezel_px: u32,
    pub bezel_color: String,
    pub bezel_depth: u32,
    /// Round each screen, outside its bezel.
    pub margin_px: u32,
    /// What a screen shows before its picture comes: one colour, or two for a gradient.
    pub screen_color: Vec<String>,
}

impl Default for JumpStyle {
    /// Compact, which is what Custom starts as.
    fn default() -> Self {
        JumpStyle::preset("compact")
    }
}

impl JumpStyle {
    /// The look of a preset by its name: "bezelled", or "compact" for anything else. "Copy to
    /// Custom" copies the one in use into Custom with this.
    pub fn preset(name: &str) -> JumpStyle {
        let compact = JumpStyle {
            background: vec!["#0D57D2".into(), "#0344C0".into()],
            border_px: 6,
            border_color: "accent".into(),
            border_depth: 0,
            padding_px: 0,
            bezel_px: 0,
            bezel_color: "#222222".into(),
            bezel_depth: 0,
            margin_px: 0,
            screen_color: vec!["#191970".into(), "#191970".into()],
        };
        match Style::parse(name) {
            Style::Bezelled => JumpStyle { padding_px: 4, margin_px: 4, bezel_px: 15, bezel_depth: 3, ..compact },
            _ => compact,
        }
    }

    /// The look with every size kept to 0..=`MAX_STYLE_PX`, every colour list to one or two
    /// colours and every colour to one Seam can read; what isn't one reads as Compact's.
    pub fn checked(&self) -> JumpStyle {
        let compact = JumpStyle::preset("compact");
        let px = |v: u32| v.min(MAX_STYLE_PX);
        let colour = |v: &str, default: &str| match palette::colour(v, default) {
            palette::Colour::None => default.to_string(),
            _ => palette::normalise(v, default),
        };
        let colours = |list: &[String], defaults: &[String]| -> Vec<String> {
            if list.is_empty() {
                return defaults.to_vec();
            }
            list.iter().take(2).zip(defaults.iter().cycle()).map(|(v, d)| colour(v, d)).collect()
        };
        JumpStyle {
            background: colours(&self.background, &compact.background),
            border_px: px(self.border_px),
            border_color: colour(&self.border_color, &compact.border_color),
            border_depth: px(self.border_depth),
            padding_px: px(self.padding_px),
            bezel_px: px(self.bezel_px),
            bezel_color: colour(&self.bezel_color, &compact.bezel_color),
            bezel_depth: px(self.bezel_depth),
            margin_px: px(self.margin_px),
            screen_color: colours(&self.screen_color, &compact.screen_color),
        }
    }
}

/// "Jump to a screen": a preview of every screen to put the pointer on one.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct JumpSettings {
    /// The largest the preview gets, in pixels. At least `MIN_PREVIEW` when read.
    pub preview_width_px: u32,
    pub preview_height_px: u32,
    /// "windows" or "desk". Anything else reads as "windows".
    pub layout: String,
    /// "compact", "bezelled" or "custom". Anything else reads as "compact".
    pub style: String,
    /// The Custom look.
    pub custom: JumpStyle,
    /// A jump out of a screen a game holds the pointer on lets go of it, and brings the
    /// window under the pointer to the front, so the game doesn't take it back.
    pub free_game_pointer: bool,
}

impl Default for JumpSettings {
    fn default() -> Self {
        JumpSettings {
            preview_width_px: 1600,
            preview_height_px: 1200,
            layout: "windows".into(),
            style: "compact".into(),
            custom: JumpStyle::default(),
            free_game_pointer: true,
        }
    }
}

impl JumpSettings {
    /// The largest the preview gets, never less than `MIN_PREVIEW`.
    pub fn preview_size(&self) -> (u32, u32) {
        (self.preview_width_px.max(MIN_PREVIEW.0), self.preview_height_px.max(MIN_PREVIEW.1))
    }

    pub fn layout_kind(&self) -> Layout {
        Layout::parse(&self.layout)
    }

    pub fn style_kind(&self) -> Style {
        Style::parse(&self.style)
    }

    /// The look in use: a preset, or Custom checked.
    pub fn look(&self) -> JumpStyle {
        match self.style_kind() {
            Style::Compact => JumpStyle::preset("compact"),
            Style::Bezelled => JumpStyle::preset("bezelled"),
            Style::Custom => self.custom.checked(),
        }
    }
}
