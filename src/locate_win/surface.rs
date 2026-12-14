//! The locator's and the ripple's windows and how they are painted: one layered window of
//! per-pixel alpha each, in a bitmap of its own, click-through, topmost and never active.
//! A window is revealed only once its first frame is composed, so it never flashes. Unless
//! the setting says otherwise, it is kept out of screen captures, as Jump's preview is.

use crate::log;
use seam::locate::{disc_coverage, ring_coverage};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// A colour as red, green and blue.
pub(super) type Rgb = (u8, u8, u8);

/// How dark the halo round a ring is, so it shows on a light screen too.
const HALO: f32 = 0.45;
/// How far the halo reaches past the ring's edge, in pixels.
pub(super) const HALO_PX: f32 = 4.0;

/// One window, with the bitmap it shows.
pub(super) struct Surface {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    shown: bool,
}

impl Surface {
    /// A hidden window of the class, with a bitmap of `w` by `h` pixels. `None` if Windows won't make
    /// one. With `recorded` off it is kept out of screen captures.
    pub fn new(class: PCWSTR, w: i32, h: i32, recorded: bool) -> Option<Surface> {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?;
            keep_out_of_captures(hwnd, recorded);
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let made = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
            match made {
                Ok(bitmap) if !bits.is_null() => {
                    let old = SelectObject(dc, bitmap.into());
                    Some(Surface { hwnd, dc, bitmap, old, bits: bits.cast(), w, h, shown: false })
                }
                other => {
                    if let Ok(bitmap) = other {
                        let _ = DeleteObject(bitmap.into());
                    }
                    let _ = DeleteDC(dc);
                    let _ = DestroyWindow(hwnd);
                    None
                }
            }
        }
    }

    /// Only how clear it is changes: the bitmap isn't sent again.
    pub fn blend(&self, alpha: u8) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, None, None, None, None, COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    /// Only where it is changes.
    pub fn move_to(&self, at: (i32, i32)) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, at.0, at.1, 0, 0, flags);
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    /// Put the bitmap on the screen with its top left at `at`, all of it as clear as `alpha` says
    /// out of 255. The first time it also shows the window, without activating it.
    pub fn present(&mut self, at: (i32, i32), alpha: u8) {
        unsafe {
            let _ = GdiFlush();
            let (pt, size) = (POINT { x: at.0, y: at.1 }, SIZE { cx: self.w, cy: self.h });
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pt),
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            self.shown_once();
        }
    }

    /// The window shows, without activating it, the first time.
    fn shown_once(&mut self) {
        unsafe {
            if !self.shown {
                self.shown = true;
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }
}

/// Keep the window out of screen captures, unless `recorded`.
pub(super) fn keep_out_of_captures(hwnd: HWND, recorded: bool) {
    if !recorded && unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }.is_err() {
        log::info!("locate: the cue can't be kept out of captures");
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// A premultiplied pixel from an opacity and colour channels already multiplied by it.
fn pack(a: f32, (r, g, b): (f32, f32, f32)) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 255.0) + 0.5) as u32;
    byte(a * 255.0) << 24 | byte(r) << 16 | byte(g) << 8 | byte(b)
}

/// A ring of `radius` and `thickness` in the middle of a square of `side`, with a halo round it
/// and, with `fill` above 0, a faint disc of the colour inside. `alpha` is the whole's opacity.
pub(super) fn paint_ring(
    px: &mut [u32],
    side: i32,
    (r, g, b): Rgb,
    radius: f32,
    thickness: f32,
    alpha: f32,
    fill: f32,
) {
    let centre = side as f32 / 2.0;
    let reach = radius + thickness / 2.0 + HALO_PX + 1.0;
    for (i, p) in px.iter_mut().enumerate() {
        let (dx, dy) = ((i as i32 % side) as f32 + 0.5 - centre, (i as i32 / side) as f32 + 0.5 - centre);
        let d2 = dx * dx + dy * dy;
        if d2 > reach * reach {
            *p = 0;
            continue;
        }
        let d = d2.sqrt();
        let ring = ring_coverage(d, radius, thickness) * alpha;
        let inside = disc_coverage(d, radius) * fill * alpha;
        let colour = ring + inside * (1.0 - ring);
        let halo = ring_coverage(d, radius, thickness + HALO_PX) * HALO * alpha;
        let a = colour + halo * (1.0 - colour);
        *p = pack(a, (f32::from(r) * colour, f32::from(g) * colour, f32::from(b) * colour));
    }
}
