//! Software brightness: a black window the clicks go through, laid over each screen that answers
//! neither DDC/CI nor WMI. Nothing is written to the screen, and the veil goes when Seam does.
//!
//! The windows belong to the tray thread, which has the message loop: the worker only says what
//! brightness each screen should have and posts `WM_APP_VEILS`, and the tray thread calls `sync`.

use super::vcp::veil_alpha;
use crate::desk::Mon;
use crate::geom::Rect;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// The worker asks the tray thread to bring the veils up to date.
pub const WM_APP_VEILS: u32 = WM_APP + 50;
const CLASS: PCWSTR = w!("SeamVeil");

/// The brightness (%) of each screen that has a veil, by id. A screen that isn't here is at 100.
static LEVELS: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
/// The window the worker posts `WM_APP_VEILS` to.
static OWNER: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// The veil on each screen, by id. The tray thread's own.
    static SHOWN: RefCell<BTreeMap<String, isize>> = const { RefCell::new(BTreeMap::new()) };
}

fn levels() -> MutexGuard<'static, BTreeMap<String, u32>> {
    LEVELS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The tray window, where the veils are asked for.
pub fn bind(owner: HWND) {
    OWNER.store(owner.0 as isize, Ordering::SeqCst);
}

/// Ask the tray thread to bring the veils up to date.
pub fn refresh() {
    let owner = OWNER.load(Ordering::SeqCst);
    if owner != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(owner as *mut _)), WM_APP_VEILS, WPARAM(0), LPARAM(0)) };
    }
}

/// The brightness of a screen with a veil.
pub fn level(id: &str) -> Option<u32> {
    levels().get(id).copied()
}

/// Give a screen a veil of `pct` %.
pub fn set(id: &str, pct: u32) {
    levels().insert(id.to_string(), pct.min(100));
    refresh();
}

/// A screen that has hardware brightness has no veil. True if it had one.
pub fn drop_level(id: &str) -> bool {
    let had = levels().remove(id).is_some();
    if had {
        refresh();
    }
    had
}

/// The veils to show: where, and how dark. A screen at full brightness has none.
fn wanted(levels: &BTreeMap<String, u32>, mons: &[Mon]) -> Vec<(String, Rect, u8)> {
    mons.iter()
        .filter_map(|m| {
            let alpha = veil_alpha(*levels.get(&m.id)?);
            (alpha > 0).then(|| (m.id.clone(), m.rect, alpha))
        })
        .collect()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Create, move or remove the veils to match the brightness of each screen. On the tray thread: a
/// window belongs to the thread that made it.
pub fn sync(mons: &[Mon]) {
    let want = wanted(&levels(), mons);
    SHOWN.with_borrow_mut(|shown| {
        shown.retain(|id, hwnd| {
            let keep = want.iter().any(|(wanted, ..)| wanted == id);
            if !keep {
                let _ = unsafe { DestroyWindow(HWND(*hwnd as *mut _)) };
            }
            keep
        });
        for (id, rect, alpha) in want {
            let known = shown.get(&id).map(|&h| HWND(h as *mut _));
            let Some(veil) = known.or_else(create) else { continue };
            shown.insert(id, veil.0 as isize);
            unsafe {
                let _ = SetLayeredWindowAttributes(veil, COLORREF(0), alpha, LWA_ALPHA);
                let _ = SetWindowPos(
                    veil,
                    Some(HWND_TOPMOST),
                    rect.left,
                    rect.top,
                    rect.width(),
                    rect.height(),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    });
}

/// A veil: click-through, on top, out of the taskbar and Alt+Tab, never active.
fn create() -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassExW(&wc); // fails harmlessly if already registered
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        CreateWindowExW(style, CLASS, w!("Seam dimming"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst.into()), None)
            .ok()
    }
}

/// Forget every screen's veil and ask the tray thread to take them down. True if one was up.
pub fn drop_all() -> bool {
    let had = !levels().is_empty();
    levels().clear();
    refresh();
    had
}

/// Take every veil down: Seam is quitting.
pub fn clear() {
    levels().clear();
    SHOWN.with_borrow_mut(|shown| {
        for hwnd in std::mem::take(shown).into_values() {
            let _ = unsafe { DestroyWindow(HWND(hwnd as *mut _)) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: &str, left: i32) -> Mon {
        Mon {
            id: id.into(),
            gdi: String::new(),
            name: String::new(),
            named: true,
            rect: Rect::new(left, 0, 1920, 1080),
            raw_dpi: 0.0,
            primary: false,
        }
    }

    #[test]
    fn only_a_screen_below_full_brightness_has_a_veil() {
        let levels = BTreeMap::from([("a".to_string(), 100), ("b".to_string(), 50), ("gone".to_string(), 10)]);
        let mons = [mon("a", 0), mon("b", 1920), mon("c", 3840)];
        let list = wanted(&levels, &mons);
        // The one at 100 has none, the one with no level has none, and one not connected has no place.
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].0.as_str(), list[0].1.left, list[0].2), ("b", 1920, 108));
    }
}
