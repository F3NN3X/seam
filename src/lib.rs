//! Code shared by the tray app and the settings panel.

pub mod api;
pub mod beside;
pub mod carry;
pub mod classify;
pub mod config;
pub mod cycle;
pub mod desk;
pub mod direction;
pub mod display;
pub mod geom;
pub mod groups;
pub mod hotkey;
pub mod jump;
pub mod layout;
pub mod library;
pub mod locate;
pub mod log;
pub mod margins;
pub mod overview;
pub mod palette;
pub mod safe;
pub mod shortcut_names;
pub mod shortcuts_sheet;
pub mod stack;
pub mod state;
pub mod strip;
pub mod tilemark;
pub mod tiling;
pub mod turn;
pub mod updates;
pub mod wallpaper;
pub mod workspace;
pub mod zones;

#[cfg(windows)]
pub mod appicon;
#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod ease;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod locale;
#[cfg(windows)]
pub mod monitors;
#[cfg(windows)]
pub mod package;
#[cfg(windows)]
pub mod panelwin;
#[cfg(windows)]
pub mod pointer_hide;
#[cfg(windows)]
pub mod process;
#[cfg(windows)]
pub mod quickpanel;
#[cfg(windows)]
pub mod restart_apps;
#[cfg(windows)]
pub mod seal;
#[cfg(windows)]
pub mod startup_apps;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod winutil;
#[cfg(windows)]
pub mod winver;
