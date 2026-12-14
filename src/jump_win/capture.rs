//! The pictures of the screens, one capture per screen on a thread of its own. Windows'
//! screen capture takes each screen through the GPU, which keeps HDR screens right: their
//! frames come as half floats, scaled by the screen's SDR white level and turned to sRGB
//! here, at the size the preview needs. The GPU makes the small copies (a mip chain), and
//! its device is kept between opens. A screen it can't take is copied with GDI instead.
//!
//! Every open bumps `GENERATION`, and a frame of an older open is dropped, here or when
//! the preview takes it.

use crate::geom::Rect;
use crate::log;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{E_FAIL, ERROR_SUCCESS, HMODULE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, factory};

/// A frame for the preview is waiting: `take` has it.
pub(super) const WM_APP_JUMP_FRAME: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 41;
/// How long the captures of one open may take before the rest are copied with GDI.
const CAPTURE_WAIT: Duration = Duration::from_millis(1500);
/// A placeholder older than this isn't shown.
const KEEP_FOR: Duration = Duration::from_secs(120);
/// A placeholder is the picture this many times smaller, which the stretch blurs.
const SHRINK: i32 = 8;

/// Bumped by every open: a frame of an older one is dropped.
pub(super) static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Frames for the preview, in the order they came.
static FRAMES: Mutex<Vec<Frame>> = Mutex::new(Vec::new());
static ARRIVED: Condvar = Condvar::new();
/// Each screen's last picture, small, greyed and darkened, by device path, with when it was taken.
static KEPT: Mutex<Vec<(String, Instant, Image)>> = Mutex::new(Vec::new());
/// Screens whose capture fell back to GDI, logged once each.
static FELL_BACK: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A picture in 32-bit BGRA, top row first.
#[derive(Clone)]
pub(super) struct Image {
    pub w: i32,
    pub h: i32,
    pub bgra: Vec<u8>,
}

/// One screen's picture for one open.
pub(super) struct Frame {
    pub generation: u64,
    pub index: usize,
    pub picture: Image,
}

/// One screen to take: its index in the preview, its device path, where it is and the
/// size its picture shows at.
pub(super) struct Job {
    pub index: usize,
    pub id: String,
    pub rect: Rect,
    pub size: (i32, i32),
}

struct Request {
    generation: u64,
    jobs: Vec<Job>,
    notify: isize,
}

fn current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

/// Take these screens for this open, the first first. Frames come to `notify` as
/// `WM_APP_JUMP_FRAME`.
pub(super) fn start(generation: u64, jobs: Vec<Job>, notify: HWND) {
    static WORKER: OnceLock<Option<Mutex<Sender<Request>>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (send, receive) = channel();
        let spawned = std::thread::Builder::new().name("seam-jump-capture".into()).spawn(move || run(receive));
        spawned.map_err(|e| log::info!("jump: couldn't start the capture: {e}")).ok().map(|_| Mutex::new(send))
    });
    let request = Request { generation, jobs, notify: notify.0 as isize };
    if worker.as_ref().is_none_or(|w| locked(w).send(request).is_err()) {
        log::info!("jump: the capture isn't running");
    }
}

/// The frames of this open that came, taken. Frames of older opens go.
pub(super) fn take(generation: u64) -> Vec<Frame> {
    let mut frames = locked(&FRAMES);
    std::mem::take(&mut *frames).into_iter().filter(|f| f.generation == generation).collect()
}

/// Wait until screen `index`'s frame for this open came, up to `most`. Says whether it did.
pub(super) fn wait_for(generation: u64, index: usize, most: Duration) -> bool {
    let came = |f: &Vec<Frame>| f.iter().any(|f| f.generation == generation && f.index == index);
    let waited = ARRIVED.wait_timeout_while(locked(&FRAMES), most, |f| !came(f));
    let (frames, _) = waited.unwrap_or_else(|e| e.into_inner());
    came(&frames)
}

/// The placeholder for a screen: its last picture, small, unless that is too old.
pub(super) fn placeholder(id: &str) -> Option<Image> {
    let mut kept = locked(&KEPT);
    kept.retain(|(_, at, _)| at.elapsed() < KEEP_FOR);
    kept.iter().find(|(k, ..)| k == id).map(|(.., image)| image.clone())
}

fn deliver(request: &Request, job: &Job, picture: Image) {
    if !current(request.generation) {
        return;
    }
    let small = placeholder_of(&picture);
    {
        let mut kept = locked(&KEPT);
        kept.retain(|(k, ..)| *k != job.id);
        kept.push((job.id.clone(), Instant::now(), small));
    }
    locked(&FRAMES).push(Frame { generation: request.generation, index: job.index, picture });
    ARRIVED.notify_all();
    unsafe {
        let _ = PostMessageW(Some(HWND(request.notify as *mut _)), WM_APP_JUMP_FRAME, WPARAM(0), LPARAM(0));
    }
}

/// The capture thread: one request at a time, the newest when several wait.
fn run(requests: Receiver<Request>) {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let mut gpu: Option<Gpu> = None;
    while let Ok(first) = requests.recv() {
        let request = requests.try_iter().last().unwrap_or(first);
        if !current(request.generation) {
            continue;
        }
        if gpu.is_none() {
            gpu = Gpu::new().map_err(|e| log::info!("jump: no GPU capture, so GDI copies the screens: {e}")).ok();
        }
        let left = match &gpu {
            Some(g) => g.take_all(&request),
            None => (0..request.jobs.len()).collect(),
        };
        // A device that failed is made again for the next open. One whose open was closed or
        // replaced before a frame came hasn't failed, and is kept.
        if current(request.generation) && left.len() == request.jobs.len() && !left.is_empty() {
            gpu = None;
        }
        for i in left {
            if !current(request.generation) {
                break;
            }
            let job = &request.jobs[i];
            let mut fell = locked(&FELL_BACK);
            if !fell.contains(&job.id) {
                log::info!("jump: screen {} is copied with GDI", job.index + 1);
                fell.push(job.id.clone());
            }
            drop(fell);
            if let Some(picture) = gdi(job.rect, job.size) {
                deliver(&request, job, picture);
            }
        }
    }
}

/// The SDR white level of the screen at `rect` when it shows advanced colour (HDR), as a
/// multiple of 80 nits, which is 1.0 in the frames it gives. None for an SDR screen.
fn sdr_white(rect: Rect) -> Option<f32> {
    unsafe {
        let r = RECT { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
        let monitor = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let gdi = wide(&info.szDevice);
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None)
            != ERROR_SUCCESS
        {
            return None;
        }
        paths.truncate(np as usize);
        let path = paths.iter().find(|p| {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            DisplayConfigGetDeviceInfo(&mut source.header) == 0 && wide(&source.viewGdiDeviceName) == gdi
        })?;
        let mut colour = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        colour.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        colour.header.size = size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        colour.header.adapterId = path.targetInfo.adapterId;
        colour.header.id = path.targetInfo.id;
        // Bit 1 is advancedColorEnabled.
        if DisplayConfigGetDeviceInfo(&mut colour.header) != 0 || colour.Anonymous.value & 0b10 == 0 {
            return None;
        }
        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        white.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
        white.header.size = size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32;
        white.header.adapterId = path.targetInfo.adapterId;
        white.header.id = path.targetInfo.id;
        // 1000 is 80 nits. Without it, Windows' default of 200 nits.
        let level = if DisplayConfigGetDeviceInfo(&mut white.header) == 0 { white.SDRWhiteLevel } else { 2500 };
        Some((level as f32 / 1000.0).max(1.0))
    }
}

fn wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// The D3D device the captures use, kept between opens.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

/// One screen's capture under way.
struct Live {
    job: usize,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    white: Option<f32>,
}

impl Gpu {
    fn new() -> windows::core::Result<Gpu> {
        if !GraphicsCaptureSession::IsSupported()? {
            return Err(E_FAIL.into());
        }
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let (Some(device), Some(context)) = (device, context) else { return Err(E_FAIL.into()) };
        let dxgi: IDXGIDevice = device.cast()?;
        let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        Ok(Gpu { device, context, winrt })
    }

    fn begin(&self, i: usize, job: &Job) -> windows::core::Result<Live> {
        let r = RECT { left: job.rect.left, top: job.rect.top, right: job.rect.right, bottom: job.rect.bottom };
        let monitor = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) };
        if monitor.is_invalid() {
            return Err(E_FAIL.into());
        }
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        let white = sdr_white(job.rect);
        let format = if white.is_some() {
            DirectXPixelFormat::R16G16B16A16Float
        } else {
            DirectXPixelFormat::B8G8R8A8UIntNormalized
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.winrt, format, 1, item.Size()?)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        // Not on every Windows 11, and the frame is the same without it.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Live { job: i, pool, session, white })
    }

    /// Take every screen of the request at once, delivering each as it comes. Returns the
    /// jobs it couldn't take.
    fn take_all(&self, request: &Request) -> Vec<usize> {
        let mut left = Vec::new();
        let mut live = Vec::new();
        for (i, job) in request.jobs.iter().enumerate() {
            match self.begin(i, job) {
                Ok(l) => live.push(l),
                Err(e) => {
                    log::info!("jump: screen {} can't be captured: {e}", job.index + 1);
                    left.push(i);
                }
            }
        }
        let deadline = Instant::now() + CAPTURE_WAIT;
        while !live.is_empty() && Instant::now() < deadline && current(request.generation) {
            let mut i = 0;
            while i < live.len() {
                let Ok(frame) = live[i].pool.TryGetNextFrame() else {
                    i += 1;
                    continue;
                };
                let l = live.swap_remove(i);
                let job = &request.jobs[l.job];
                match self.read(&frame, job.size, l.white) {
                    Ok(picture) => deliver(request, job, picture),
                    Err(e) => {
                        log::info!("jump: screen {}'s frame couldn't be read: {e}", job.index + 1);
                        left.push(l.job);
                    }
                }
                let _ = frame.Close();
                let _ = l.session.Close();
                let _ = l.pool.Close();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        for l in live {
            let _ = l.session.Close();
            let _ = l.pool.Close();
            left.push(l.job);
        }
        left
    }

    /// The frame at the mip nearest `size` and no smaller, as BGRA.
    fn read(
        &self,
        frame: &Direct3D11CaptureFrame,
        size: (i32, i32),
        white: Option<f32>,
    ) -> windows::core::Result<Image> {
        unsafe {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let source: ID3D11Texture2D = access.GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            source.GetDesc(&mut desc);
            let content = frame.ContentSize()?;
            let w = (content.Width.max(1) as u32).min(desc.Width);
            let h = (content.Height.max(1) as u32).min(desc.Height);
            let chain = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 0,
                ArraySize: 1,
                Format: desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let mut mipped = None;
            self.device.CreateTexture2D(&chain, None, Some(&mut mipped))?;
            let mipped = mipped.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            let whole = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            self.context.CopySubresourceRegion(&mipped, 0, 0, 0, 0, &source, 0, Some(&whole));
            let mut view = None;
            self.device.CreateShaderResourceView(&mipped, None, Some(&mut view))?;
            let view = view.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            self.context.GenerateMips(&view);
            let level = mip_for((w, h), size);
            let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: lw,
                Height: lh,
                MipLevels: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..chain
            };
            let mut staging = None;
            self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
            let staging = staging.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            self.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &mipped, level, None);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let float = desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
            let mut bgra = Vec::with_capacity((lw * lh * 4) as usize);
            for y in 0..lh as usize {
                let row = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                match white {
                    Some(white) if float => {
                        let row = std::slice::from_raw_parts(row as *const u16, lw as usize * 4);
                        for px in row.as_chunks::<4>().0 {
                            let c = |v: u16| srgb(half(v) / white);
                            bgra.extend_from_slice(&[c(px[2]), c(px[1]), c(px[0]), 255]);
                        }
                    }
                    _ => {
                        let row = std::slice::from_raw_parts(row, lw as usize * 4);
                        bgra.extend(row.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]));
                    }
                }
            }
            self.context.Unmap(&staging, 0);
            Ok(Image { w: lw as i32, h: lh as i32, bgra })
        }
    }
}

/// The smallest mip level of a `(w, h)` texture still at least `size`.
fn mip_for((w, h): (u32, u32), (sw, sh): (i32, i32)) -> u32 {
    let (sw, sh) = (sw.max(1) as u32, sh.max(1) as u32);
    let levels = 32 - w.max(h).max(1).leading_zeros();
    (0..levels).rev().find(|&l| (w >> l).max(1) >= sw && (h >> l).max(1) >= sh).unwrap_or(0)
}

/// A 16-bit float as f32.
fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exp, man) = (i32::from((h >> 10) & 0x1F), f32::from(h & 0x3FF));
    match exp {
        0 => sign * man * 2f32.powi(-24),
        31 if man == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        e => sign * (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    }
}

/// A linear value, 1.0 being white, as an sRGB byte.
fn srgb(v: f32) -> u8 {
    let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    let e = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (e * 255.0).round() as u8
}

/// A picture as a placeholder: an eighth of its size, at half the colour and a little over
/// half the light.
fn placeholder_of(p: &Image) -> Image {
    let (w, h) = ((p.w / SHRINK).max(1), (p.h / SHRINK).max(1));
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            // A box filter over the pixels this one stands for.
            let (x0, y0) = (x * p.w / w, y * p.h / h);
            let (x1, y1) = (((x + 1) * p.w / w).max(x0 + 1), ((y + 1) * p.h / h).max(y0 + 1));
            let mut sum = [0u32; 3];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = ((sy * p.w + sx) * 4) as usize;
                    (0..3).for_each(|c| sum[c] += u32::from(p.bgra[at + c]));
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as f32;
            let [b, g, r] = sum.map(|s| s as f32 / n);
            let grey = 0.114 * b + 0.587 * g + 0.299 * r;
            let tone = |c: f32| ((grey + 0.5 * (c - grey)) * 0.55).round().clamp(0.0, 255.0) as u8;
            bgra.extend_from_slice(&[tone(b), tone(g), tone(r), 255]);
        }
    }
    Image { w, h, bgra }
}

/// A screen copied with GDI and shrunk with halftone, for one the capture couldn't take.
fn gdi(rect: Rect, (w, h): (i32, i32)) -> Option<Image> {
    let (w, h) = (w.max(1), h.max(1));
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let picture = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(dib) => {
                let old = SelectObject(mem, dib.into());
                SetStretchBltMode(mem, HALFTONE);
                let _ = SetBrushOrgEx(mem, 0, 0, None);
                let copied = StretchBlt(
                    mem,
                    0,
                    0,
                    w,
                    h,
                    Some(screen),
                    rect.left,
                    rect.top,
                    rect.width(),
                    rect.height(),
                    SRCCOPY,
                )
                .as_bool();
                let _ = GdiFlush();
                let picture = copied.then(|| {
                    let bytes = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                    Image {
                        w,
                        h,
                        bgra: bytes.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
                    }
                });
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
                picture
            }
            Err(_) => None,
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_read_right() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0x4000), 2.0);
        assert_eq!(half(0xBC00), -1.0);
        assert_eq!(half(0x0000), 0.0);
        assert_eq!(half(0x3800), 0.5);
        assert!(half(0x7C00).is_infinite());
    }

    #[test]
    fn linear_light_goes_to_srgb_bytes_clamped() {
        assert_eq!(srgb(0.0), 0);
        assert_eq!(srgb(1.0), 255);
        assert_eq!(srgb(4.0), 255);
        assert_eq!(srgb(-1.0), 0);
        assert_eq!(srgb(f32::NAN), 0);
        // Middle grey: 18% linear is about 118 in sRGB.
        assert_eq!(srgb(0.18), 118);
    }

    #[test]
    fn the_mip_is_the_smallest_still_as_big_as_the_picture() {
        assert_eq!(mip_for((3840, 2160), (3840, 2160)), 0);
        assert_eq!(mip_for((3840, 2160), (900, 500)), 2);
        assert_eq!(mip_for((3840, 2160), (961, 500)), 1);
        assert_eq!(mip_for((3840, 2160), (1, 1)), 11);
    }

    #[test]
    fn a_placeholder_is_small_grey_and_dark() {
        let red = Image { w: 16, h: 8, bgra: [0, 0, 255, 255].repeat(16 * 8) };
        let p = placeholder_of(&red);
        assert_eq!((p.w, p.h), (2, 1));
        let [b, g, r, a] = [p.bgra[0], p.bgra[1], p.bgra[2], p.bgra[3]];
        assert_eq!(a, 255);
        assert!(r > g && g == b && r < 140, "{r} {g} {b}");
    }
}
