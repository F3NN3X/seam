//! How the preview is painted: the background, the border, each screen's bezel, fill,
//! picture and label, and the outline on the screen under the mouse and the marker. With
//! a contrast theme on, Windows' own colours take the place of the look's, and the
//! pictures stay.

use super::*;
use capture::Image;
use seam::jump::JumpStyle;

/// How far a raised edge's light and dark go from the colour they're on.
const DEPTH_SHADE: f32 = 0.35;
/// The look's sizes are at 100% scale; the label and the outline too.
const LABEL_PX: f64 = 14.0;
const OUTLINE_PX: f64 = 3.0;
const MARKER_PX: f64 = 8.0;

/// The look, ready to paint: colours as RGB, sizes in the window's pixels.
pub(super) struct Look {
    background: (Color, Color),
    border: i32,
    border_colour: Color,
    border_depth: i32,
    padding: i32,
    bezel: i32,
    bezel_colour: Color,
    bezel_depth: i32,
    margin: i32,
    screen: (Color, Color),
    text: Color,
    /// Under the label's text, for a picture of any colour. None in a contrast theme, whose
    /// label sits on a plate of the window colour instead.
    shadow: Option<Color>,
    plate: Option<Color>,
    highlight: Color,
    scale: f64,
}

fn rgb_of(c: u32) -> Color {
    ((c >> 16 & 0xFF) as u8, (c >> 8 & 0xFF) as u8, (c & 0xFF) as u8)
}

/// A colour of the look: `#RRGGBB`, a swatch or Windows' accent, else `default`.
fn colour(value: &str, default: &str) -> Color {
    match palette::colour(value, default) {
        palette::Colour::Rgb(c) => rgb_of(c),
        palette::Colour::Accent => rgb_of(palette::colorref(palette::accent_colorref().unwrap_or(0x00D7_7800))),
        palette::Colour::None => colour(default, "#000000"),
    }
}

/// One or two colours: the first and last, the same for a solid fill.
fn pair(list: &[String], default: &str) -> (Color, Color) {
    let first = list.first().map_or(default, String::as_str);
    let last = list.last().map_or(default, String::as_str);
    (colour(first, default), colour(last, default))
}

fn sys(index: SYS_COLOR_INDEX) -> Color {
    let c = unsafe { GetSysColor(index) };
    ((c & 0xFF) as u8, (c >> 8 & 0xFF) as u8, (c >> 16 & 0xFF) as u8)
}

impl Look {
    pub(super) fn new(style: &JumpStyle, dpi: u32) -> Look {
        let scale = f64::from(dpi.max(96)) / 96.0;
        let px = |v: u32| (f64::from(v) * scale).round() as i32;
        let look = Look {
            background: pair(&style.background, "#0D57D2"),
            border: px(style.border_px),
            border_colour: colour(&style.border_color, "accent"),
            border_depth: px(style.border_depth),
            padding: px(style.padding_px),
            bezel: px(style.bezel_px),
            bezel_colour: colour(&style.bezel_color, "#222222"),
            bezel_depth: px(style.bezel_depth),
            margin: px(style.margin_px),
            screen: pair(&style.screen_color, "#191970"),
            text: (0xFF, 0xFF, 0xFF),
            shadow: Some((0, 0, 0)),
            plate: None,
            highlight: colour("accent", "accent"),
            scale,
        };
        if !winver::high_contrast() {
            return look;
        }
        let (window, text) = (sys(COLOR_WINDOW), sys(COLOR_WINDOWTEXT));
        Look {
            background: (window, window),
            border_colour: text,
            border_depth: 0,
            bezel_colour: text,
            bezel_depth: 0,
            screen: (window, window),
            text,
            shadow: None,
            plate: Some(window),
            highlight: sys(COLOR_HIGHLIGHT),
            ..look
        }
    }

    pub(super) fn frame(&self) -> jump::Frame {
        jump::Frame { border: self.border, padding: self.padding, margin: self.margin, bezel: self.bezel }
    }

    fn t(&self, v: f64) -> i32 {
        (v * self.scale).round().max(1.0) as i32
    }
}

/// A bitmap the size of a screen's picture in the preview, already scaled.
pub(super) struct Bitmap {
    handle: HBITMAP,
    w: i32,
    h: i32,
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.handle.into()) };
    }
}

impl Bitmap {
    /// A picture stretched to `(w, h)` with halftone, which also blurs a small one.
    pub(super) fn scaled(image: &Image, (w, h): (i32, i32)) -> Option<Bitmap> {
        let (w, h) = (w.max(1), h.max(1));
        if image.w <= 0 || image.h <= 0 || image.bgra.len() < (image.w * image.h * 4) as usize {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            let (from, to) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: image.w,
                    biHeight: -image.h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let source = CreateDIBSection(Some(from), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
            let target = CreateCompatibleBitmap(screen, w, h);
            let made = match source {
                Some(source) if !target.is_invalid() => {
                    std::ptr::copy_nonoverlapping(image.bgra.as_ptr(), bits as *mut u8, image.bgra.len());
                    let (old_from, old_to) = (SelectObject(from, source.into()), SelectObject(to, target.into()));
                    SetStretchBltMode(to, HALFTONE);
                    let _ = SetBrushOrgEx(to, 0, 0, None);
                    let _ = StretchBlt(to, 0, 0, w, h, Some(from), 0, 0, image.w, image.h, SRCCOPY);
                    SelectObject(from, old_from);
                    SelectObject(to, old_to);
                    let _ = DeleteObject(source.into());
                    Some(Bitmap { handle: target, w, h })
                }
                other => {
                    other.map(|s| DeleteObject(s.into()));
                    if !target.is_invalid() {
                        let _ = DeleteObject(target.into());
                    }
                    None
                }
            };
            let _ = DeleteDC(from);
            let _ = DeleteDC(to);
            ReleaseDC(None, screen);
            made
        }
    }

    /// Copy it to `at` in `dc`, at `alpha` from 0 to 255.
    unsafe fn put(&self, dc: HDC, at: Rect, alpha: u8) {
        unsafe {
            let src = CreateCompatibleDC(Some(dc));
            let old = SelectObject(src, self.handle.into());
            let (w, h) = (self.w.min(at.width()), self.h.min(at.height()));
            if alpha == 255 {
                let _ = BitBlt(dc, at.left, at.top, w, h, Some(src), 0, 0, SRCCOPY);
            } else {
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: 0,
                };
                let _ = AlphaBlend(dc, at.left, at.top, w, h, src, 0, 0, w, h, blend);
            }
            SelectObject(src, old);
            let _ = DeleteDC(src);
        }
    }
}

/// One screen's pictures in the preview.
pub(super) struct Pic {
    /// Its last picture, small, greyed and stretched, or None for the plain screen fill.
    placeholder: Option<Bitmap>,
    pub frame: Option<Bitmap>,
    /// When the picture started fading in, None once it's in.
    pub fading: Option<Instant>,
}

impl Pic {
    /// A screen waiting for its picture, with its placeholder.
    pub(super) fn waiting(id: &str, size: (i32, i32)) -> Pic {
        let placeholder = capture::placeholder(id).and_then(|p| Bitmap::scaled(&p, size));
        Pic { placeholder, frame: None, fading: None }
    }

    /// How far the picture is in, with a quadratic ease out.
    fn alpha(&self) -> u8 {
        let Some(at) = self.fading else { return 255 };
        let t = (at.elapsed().as_millis() as f64 / FADE_MS as f64).clamp(0.0, 1.0);
        (255.0 * (1.0 - (1.0 - t) * (1.0 - t))).round() as u8
    }
}

fn to_rect(r: Rect) -> RECT {
    RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn mix(c: Color, to: u8, by: f32) -> Color {
    let m = |v: u8| (f32::from(v) + (f32::from(to) - f32::from(v)) * by).round() as u8;
    (m(c.0), m(c.1), m(c.2))
}

fn light(c: Color) -> Color {
    mix(c, 255, DEPTH_SHADE)
}

fn dark(c: Color) -> Color {
    mix(c, 0, DEPTH_SHADE)
}

/// One colour, or a gradient from the top left to the bottom right.
unsafe fn shade(dc: HDC, r: Rect, (from, to): (Color, Color)) {
    unsafe {
        if from == to || r.width() <= 0 || r.height() <= 0 {
            fill(dc, to_rect(r), from);
            return;
        }
        let corner = |x: i32, y: i32, (red, green, blue): Color| TRIVERTEX {
            x,
            y,
            Red: u16::from(red) << 8,
            Green: u16::from(green) << 8,
            Blue: u16::from(blue) << 8,
            Alpha: 0xFF00,
        };
        let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
        let middle = (half(from.0, to.0), half(from.1, to.1), half(from.2, to.2));
        let corners = [
            corner(r.left, r.top, from),
            corner(r.right, r.top, middle),
            corner(r.right, r.bottom, to),
            corner(r.left, r.bottom, middle),
        ];
        let halves = [
            GRADIENT_TRIANGLE { Vertex1: 0, Vertex2: 1, Vertex3: 2 },
            GRADIENT_TRIANGLE { Vertex1: 0, Vertex2: 3, Vertex3: 2 },
        ];
        let _ = GradientFill(dc, &corners, halves.as_ptr().cast(), 2, GRADIENT_FILL_TRIANGLE);
    }
}

/// A band `width` wide inside the edge of `r`.
unsafe fn outline(dc: HDC, r: Rect, width: i32, c: Color) {
    unsafe {
        let r = to_rect(r);
        fill(dc, RECT { bottom: r.top + width, ..r }, c);
        fill(dc, RECT { top: r.bottom - width, ..r }, c);
        fill(dc, RECT { right: r.left + width, ..r }, c);
        fill(dc, RECT { left: r.right - width, ..r }, c);
    }
}

/// The window's border, raised by its depth: light on the top and left, dark on the others.
unsafe fn border(dc: HDC, r: Rect, look: &Look) {
    if look.border <= 0 {
        return;
    }
    unsafe {
        outline(dc, r, look.border, look.border_colour);
        let d = look.border_depth.min(look.border);
        if d > 0 {
            let lit = light(look.border_colour);
            let shaded = dark(look.border_colour);
            fill(dc, to_rect(Rect { bottom: r.top + d, ..r }), lit);
            fill(dc, to_rect(Rect { right: r.left + d, ..r }), lit);
            fill(dc, to_rect(Rect { top: r.bottom - d, left: r.left + d, ..r }), shaded);
            fill(dc, to_rect(Rect { left: r.right - d, top: r.top + d, ..r }), shaded);
        }
    }
}

/// A rect with corners rounded by `radius`.
unsafe fn round(dc: HDC, r: Rect, radius: i32, c: Color) {
    unsafe {
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, 2 * radius, 2 * radius);
        let brush = CreateSolidBrush(rgb(c));
        let _ = FillRgn(dc, region, brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(region.into());
    }
}

/// A screen's bezel, its corners rounded, lit from the top left by its depth.
unsafe fn bezel(dc: HDC, r: Rect, look: &Look) {
    if look.bezel <= 0 {
        return;
    }
    unsafe {
        let radius = look.bezel;
        let d = look.bezel_depth.min(look.bezel);
        if d > 0 {
            round(dc, r, radius, light(look.bezel_colour));
            round(dc, Rect { left: r.left + d, top: r.top + d, ..r }, radius, dark(look.bezel_colour));
            round(
                dc,
                Rect { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d },
                radius,
                look.bezel_colour,
            );
        } else {
            round(dc, r, radius, look.bezel_colour);
        }
    }
}

/// A screen's label in the top left of its picture, as Line Up's: "2 (DELL U2723QE)".
unsafe fn label(dc: HDC, s: &jump::Screen, r: Rect, look: &Look) {
    let px = look.t(LABEL_PX);
    let pad = look.t(6.0);
    if r.height() < px + 2 * pad || r.width() < 2 * px {
        return;
    }
    unsafe {
        let words = jump::label(s);
        let at = RECT { left: r.left + pad, top: r.top + pad, right: r.right - pad, bottom: r.top + pad + px * 3 / 2 };
        let flags = DT_LEFT | DT_TOP | DT_END_ELLIPSIS;
        if let Some(plate) = look.plate {
            fill(dc, RECT { left: r.left, top: r.top, right: r.right, bottom: at.bottom + pad / 2 }, plate);
        }
        if let Some(shadow) = look.shadow {
            let off = look.t(1.0);
            let below = RECT { left: at.left + off, top: at.top + off, right: at.right + off, bottom: at.bottom + off };
            text(dc, &words, below, px, shadow, flags);
        }
        text(dc, &words, at, px, look.text, flags);
    }
}

/// The marker: a ring where Enter goes.
unsafe fn marker(dc: HDC, (x, y): (i32, i32), look: &Look) {
    unsafe {
        let r = look.t(MARKER_PX);
        let pen = CreatePen(PS_SOLID, look.t(2.0), rgb(look.highlight));
        let old_pen = SelectObject(dc, pen.into());
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = Ellipse(dc, x - r, y - r, x + r + 1, y + r + 1);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(pen.into());
    }
}

/// Paint the whole preview.
pub(super) unsafe fn paint(dc: HDC, s: &State, client: RECT) {
    let look = &s.look;
    let whole = Rect { left: client.left, top: client.top, right: client.right, bottom: client.bottom };
    unsafe {
        shade(dc, whole, look.background);
        border(dc, whole, look);
        for (i, (t, screen)) in s.preview.thumbs.iter().zip(&s.screens).enumerate() {
            bezel(dc, t.outer, look);
            shade(dc, t.content, look.screen);
            if let Some(pic) = s.pics.get(i) {
                let alpha = pic.alpha();
                if let Some(placeholder) = pic.placeholder.as_ref().filter(|_| alpha < 255 || pic.frame.is_none()) {
                    placeholder.put(dc, t.content, 255);
                }
                if let Some(frame) = &pic.frame {
                    frame.put(dc, t.content, alpha);
                }
            }
            label(dc, screen, t.content, look);
            if s.hover == Some(i) {
                outline(dc, t.outer, look.t(OUTLINE_PX), look.highlight);
            }
        }
        if let Some(m) = s.marker
            && let (Some(t), Some(screen)) = (s.preview.thumbs.get(m.screen), s.screens.get(m.screen))
        {
            outline(dc, t.outer, look.t(OUTLINE_PX), look.highlight);
            marker(dc, jump::to_preview(t.content, screen.rect, m.at), look);
        }
    }
}
