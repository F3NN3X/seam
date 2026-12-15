//! The Seam window, a separate process so its UI can never delay the mouse
//! hook. It reaches the tray only through the local API.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod chrome;
mod glyphs;
mod help;
mod icons;
mod names;
mod pages;
mod panel;
mod quick;
mod search;
mod theme;
mod ui;
mod update;

use gpui_kit::*;
use panel::{Page, Panel};
use seam::api::Client;
use seam::panelwin;
use seam::quickpanel;
use seam::tray;
use serde_json::json;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const TRAY_START_TIMEOUT: Duration = Duration::from_secs(3);

static STARTED: OnceLock<Instant> = OnceLock::new();

/// Milliseconds since `main` began, for the debug log's open-time lines.
pub fn since_start_ms() -> u128 {
    STARTED.get().map_or(0, |at| at.elapsed().as_millis())
}

fn arg_after(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

fn next_to_this_exe(name: &str) -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(name))
}

/// Only a panel the tray started has the session's token, so any other launch
/// makes sure the tray is up and asks it for one.
fn hand_over_to_tray(page: Option<String>) {
    if Client::connect("seam-settings", None).is_err()
        && let Some(tray) = next_to_this_exe("seam.exe")
    {
        // Only the window was asked for, so the tray needn't open another.
        let _ = std::process::Command::new(tray).arg("--tray-only").spawn();
    }
    let started = Instant::now();
    while started.elapsed() < TRAY_START_TIMEOUT {
        if let Ok(mut client) = Client::connect("seam-settings", None) {
            let params = page.map_or_else(|| json!({}), |p| json!({ "page": p }));
            let _ = client.call("panel.open", params);
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Leave this window for one with a fresh token, starting the tray if needed.
pub fn restart_panel(cx: &mut App) {
    if let Some(panel) = next_to_this_exe("seam-settings.exe") {
        let _ = std::process::Command::new(panel).spawn();
    }
    cx.quit();
}

/// The window's logical size, which is the same on every screen.
const WINDOW_SIZE: (f32, f32) = (1160., 780.);

/// The screen under the pointer: its gpui display, work area (physical pixels)
/// and DPI.
struct Target {
    display: DisplayId,
    work: seam::zones::Rect,
    dpi: u32,
}

impl Target {
    fn under_pointer() -> Option<Target> {
        let (monitor, work, dpi) = panelwin::screen_under_pointer()?;
        Some(Target { display: DisplayId::new(monitor), work, dpi })
    }

    /// The work area in logical pixels at this screen's scale.
    fn logical_work(&self) -> Bounds<Pixels> {
        let scale = self.dpi as f32 / 96.;
        let at = |v: i32| px(v as f32 / scale);
        Bounds::new(point(at(self.work.x), at(self.work.y)), size(at(self.work.w), at(self.work.h)))
    }
}

/// The quick panel: a small window the tray starts on each click, with its own mutex and window title so
/// it never refuses or is refused by the Seam window. A second start while it shows closes it, and so
/// does one that comes right after it closed on losing focus to the click.
fn quick_panel(token: String) {
    if quickpanel::close_open_one() || quickpanel::closed_just_now() {
        return;
    }
    let at = arg_after("--at").and_then(|a| quickpanel::parse_anchor(&a));
    let edge = arg_after("--edge").and_then(|e| quickpanel::Edge::parse(&e));
    // Asking the tray runs beside gpui starting.
    let loading = {
        let token = token.clone();
        std::thread::spawn(move || quick::load(&token))
    };
    application().with_assets(glyphs::Glyphs).run(move |cx| {
        // Only once gpui has made the process aware of each screen's scale does Windows say it right.
        let screen = quickpanel::screen_at(at, edge);
        let (Some(loaded), Some(screen)) = (loading.join().ok().flatten(), screen) else {
            cx.quit();
            return;
        };
        theme::init_kit(cx);
        quick::bind_keys(cx);
        let look = chrome::init_clear(cx);
        quick::open(loaded, token, screen, look, cx);
    });
}

fn main() {
    let _ = STARTED.set(Instant::now());
    // The updater's headless modes, and the installer's. None opens a window.
    if std::env::args().any(|a| a == "--check-updates") {
        std::process::exit(update::check_main());
    }
    if std::env::args().any(|a| a == "--quit-tray") {
        std::process::exit(update::quit_main());
    }
    if let Some(version) = arg_after("--install") {
        std::process::exit(update::install_main(&version));
    }
    let page = arg_after("--page");
    let quick = std::env::args().any(|a| a == "--quick");
    let Some(token) = arg_after("--token") else {
        // The quick panel is only ever started by the tray, which gives it the token.
        if !quick {
            hand_over_to_tray(page);
        }
        return;
    };
    if quick {
        quick_panel(token);
        return;
    }
    if tray::raise_open_panel() {
        return;
    }
    // On only with `--log` or SEAM_LOG=1.
    seam::log::apply(false);
    application().with_assets(glyphs::Glyphs).run(move |cx| {
        seam::log::info!("panel: app running at {} ms", since_start_ms());
        theme::init_kit(cx);
        Panel::bind_keys(cx);
        let (w, h) = WINDOW_SIZE;
        let target = Target::under_pointer();
        // gpui puts the window on the screen under the pointer, so it never shows
        // on the primary. It sizes it with the scale of the screen it was made on,
        // not that screen's, so the position and size are set again in physical
        // pixels straight after, by `panelwin::open_centred`.
        let (bounds, display_id, work) = match &target {
            Some(t) => {
                let work = t.logical_work();
                (Bounds::centered_at(work.center(), size(px(w), px(h))), Some(t.display), Some(work.size))
            }
            None => (Bounds::centered(None, size(px(w), px(h)), cx), None, None),
        };
        // A screen smaller than the window needs a smaller least size, or the
        // window couldn't shrink to fit (64 is room for the title bar and frame).
        let room = |work: Option<Pixels>, least: f32| {
            work.map_or_else(|| px(least), |v| px(least).min(v - px(64.)).max(px(300.)))
        };
        // The title bar is drawn by the app, so the options are the kit's with ours on top.
        let kit = component::TitleBar::window_options();
        let options = WindowOptions {
            titlebar: kit.titlebar.map(|t| TitlebarOptions { title: Some(tray::PANEL_TITLE.into()), ..t }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            window_min_size: Some(size(room(work.map(|s| s.width), 900.), room(work.map(|s| s.height), 640.))),
            window_background: chrome::init(cx),
            ..kit
        };
        let page = page.as_deref().and_then(Page::from_arg);
        let close = arg_after("--close");
        let select = arg_after("--select");
        let opening = open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let mut panel = Panel::new(page, token, window, cx);
                panel.close_ask = close;
                panel.workspace = select;
                panel
            })
        });
        cx.spawn(async move |_| {
            opening.await.expect("failed to open the Seam window");
            // gpui only hears about the new size if it isn't mid-update when Win32
            // sends it, which it isn't here, between updates.
            if let Some(t) = target {
                panelwin::open_centred(tray::PANEL_TITLE, t.work, t.dpi, WINDOW_SIZE);
            }
        })
        .detach();
    });
}
