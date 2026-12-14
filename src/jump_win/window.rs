//! The preview's window and thread: opening it, keys and the mouse, the jump, and closing.

use super::*;
use capture::WM_APP_JUMP_FRAME;

/// The state, unless a call made while it is borrowed came back into the window procedure.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

/// Close the preview if it's open. Returns whether it was.
pub fn close() -> bool {
    let open = OPEN.swap(false, Ordering::SeqCst);
    let thread = THREAD.load(Ordering::SeqCst);
    if open && thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_APP_JUMP_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    open
}

/// Seam is quitting: the preview's thread ends.
pub fn shutdown() {
    let thread = THREAD.swap(0, Ordering::SeqCst);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Open the preview, or move one that's open to the pointer. The thread starts on first
/// use and stays; this doesn't wait for it.
pub fn show(spec: Spec) {
    if spec.screens.is_empty() {
        return;
    }
    *locked(&PENDING) = Some(spec);
    let mut thread = THREAD.load(Ordering::SeqCst);
    if thread == 0 {
        let (ready, wait) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("seam-jump".into()).spawn(move || run(ready));
        thread = match spawned {
            Ok(_) => wait.recv().unwrap_or(0),
            Err(e) => {
                log::info!("jump: couldn't start: {e}");
                0
            }
        };
        if thread == 0 {
            return;
        }
        THREAD.store(thread, Ordering::SeqCst);
    }
    unsafe {
        let _ = PostThreadMessageW(thread, WM_APP_JUMP_SHOW, WPARAM(0), LPARAM(0));
    }
}

fn redraw(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Tell a screen reader a screen: the window takes it as its name, and a name-change event
/// has Narrator read it.
fn announce(s: &mut State, said: String) {
    if s.spoken == said {
        return;
    }
    unsafe {
        let _ = SetWindowTextW(s.hwnd, &HSTRING::from(&said));
        if GetFocus() == s.hwnd {
            NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, s.hwnd, OBJID_WINDOW.0, CHILDID_SELF as i32);
        }
    }
    s.spoken = said;
}

/// Mouse input that came from a pen or a finger carries this signature. Only the mouse jumps.
fn from_pen_or_touch() -> bool {
    const SIGNATURE_MASK: u32 = 0xFFFF_FF00;
    const PEN_OR_TOUCH: u32 = 0xFF51_5700;
    (unsafe { GetMessageExtraInfo() }.0 as u32 & SIGNATURE_MASK) == PEN_OR_TOUCH
}

fn point_of(lparam: LPARAM) -> (i32, i32) {
    ((lparam.0 & 0xffff) as i16 as i32, ((lparam.0 >> 16) & 0xffff) as i16 as i32)
}

/// Empty the window's region, so nothing of it shows.
fn clip_away(hwnd: HWND) {
    unsafe {
        let empty = CreateRectRgn(0, 0, 0, 0);
        // The window owns the region from here.
        if SetWindowRgn(hwnd, Some(empty), false) == 0 {
            let _ = DeleteObject(empty.into());
        }
    }
}

/// Close: the region goes empty, then the window hides, and Windows gives the focus back.
/// A capture still running for this open is dropped.
fn hide(s: &mut State) {
    OPEN.store(false, Ordering::SeqCst);
    capture::GENERATION.fetch_add(1, Ordering::SeqCst);
    s.shown = false;
    s.tracking = false;
    (s.hover, s.marker, s.press) = (None, None, None);
    unsafe {
        let _ = KillTimer(Some(s.hwnd), TIMER_FADE);
        let _ = ReleaseCapture();
        clip_away(s.hwnd);
        let _ = ShowWindow(s.hwnd, SW_HIDE);
    }
    s.pics.clear();
}

/// Close on Esc, a right-click or the key: the focus goes back to the window that had it.
fn cancel(s: &mut State) {
    pointer::give_back(s.before);
    hide(s);
}

/// The jump: the pointer goes to `to`, then the preview closes. When a clip held the pointer
/// and is let go, the window under `to` comes to the front while the preview still is, its
/// region already empty so it is never the window found; only then does it hide, so Windows
/// never gives the game the focus back in between. A little later it looks once more whether
/// the game clipped the pointer again. Otherwise the window that had the focus gets it back.
fn go(s: &mut State, to: (i32, i32)) {
    let rects = s.rects();
    if pointer::jump(to, &rects, s.clip) && s.free_game_pointer {
        clip_away(s.hwnd);
        pointer::bring_forward(to);
        hide(s);
        pointer::settle(to, &rects);
        s.settle = Some((to, pointer::last_input()));
        SETTLE_WAITED.set(0);
        unsafe {
            let _ = SetTimer(Some(s.hwnd), TIMER_SETTLE, SETTLE_MS, None);
        }
    } else {
        cancel(s);
    }
}

/// The look a little after a jump: a clip back that keeps the pointer from where it went is
/// let go of again.
fn on_settle(hwnd: HWND) -> LRESULT {
    // Busy with a call that came back in: the timer fires again, a few times at most.
    if borrowed() && SETTLE_WAITED.get() < SETTLE_TRIES {
        SETTLE_WAITED.set(SETTLE_WAITED.get() + 1);
        return LRESULT(0);
    }
    SETTLE_WAITED.set(0);
    let _ = unsafe { KillTimer(Some(hwnd), TIMER_SETTLE) };
    with_state(|s| {
        if let Some((to, since)) = s.settle.take() {
            pointer::recheck(to, &s.rects(), since);
        }
    });
    LRESULT(0)
}

thread_local! {
    /// Times the check after a jump found the state busy.
    static SETTLE_WAITED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The state is borrowed by a call that came back into the window procedure.
fn borrowed() -> bool {
    STATE.with(|s| s.try_borrow_mut().is_err())
}

fn act(s: &mut State, action: jump::Action) -> bool {
    match action {
        jump::Action::Nothing => return false,
        jump::Action::Cancel => cancel(s),
        jump::Action::Jump { to, .. } => go(s, to),
        jump::Action::Mark(m) => {
            s.marker = Some(m);
            let said = jump::spoken(&s.screens[m.screen]);
            announce(s, said);
            redraw(s.hwnd);
        }
    }
    true
}

fn key_of(vk: VIRTUAL_KEY) -> Option<jump::Key> {
    let digit = |base: u16| vk.0.checked_sub(base).filter(|d| (1..=9).contains(d)).map(|d| jump::Key::Number(d.into()));
    Some(match vk {
        VK_ESCAPE => jump::Key::Escape,
        VK_P => jump::Key::Main,
        VK_LEFT => jump::Key::Left,
        VK_RIGHT => jump::Key::Right,
        VK_UP => jump::Key::Up,
        VK_DOWN => jump::Key::Down,
        VK_HOME => jump::Key::Home,
        VK_END => jump::Key::End,
        VK_RETURN => jump::Key::Enter,
        _ => return digit(VK_0.0).or_else(|| digit(VK_NUMPAD0.0)),
    })
}

fn on_key(vk: u16) -> bool {
    let Some(key) = key_of(VIRTUAL_KEY(vk)) else { return false };
    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
    with_state(|s| {
        let action = jump::on_key(&s.screens, &s.all, s.here, s.marker, key, shift);
        act(s, action)
    })
    .unwrap_or(false)
}

fn on_mouse_move(lparam: LPARAM) -> LRESULT {
    if from_pen_or_touch() {
        return LRESULT(0);
    }
    with_state(|s| {
        if !s.tracking {
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: s.hwnd,
                dwHoverTime: 0,
            };
            s.tracking = unsafe { TrackMouseEvent(&mut leave) }.is_ok();
        }
        let hover = jump::hit(&s.preview.thumbs, point_of(lparam));
        if hover != s.hover {
            s.hover = hover;
            if let Some(i) = hover {
                let said = jump::spoken(&s.screens[i]);
                announce(s, said);
            }
            redraw(s.hwnd);
        }
    });
    LRESULT(0)
}

fn on_left_down(lparam: LPARAM) -> LRESULT {
    if from_pen_or_touch() {
        return LRESULT(0);
    }
    with_state(|s| {
        s.press = jump::hit(&s.preview.thumbs, point_of(lparam));
        if s.press.is_some() {
            unsafe { SetCapture(s.hwnd) };
        }
    });
    LRESULT(0)
}

/// The jump goes on the button's release, so the release doesn't land on the app underneath.
fn on_left_up(lparam: LPARAM) -> LRESULT {
    if from_pen_or_touch() {
        return LRESULT(0);
    }
    with_state(|s| {
        let _ = unsafe { ReleaseCapture() };
        let at = point_of(lparam);
        let (Some(i), true) = (s.press.take(), s.shown) else { return };
        if jump::hit(&s.preview.thumbs, at) == Some(i) {
            let to = jump::to_desk(s.preview.thumbs[i].content, s.screens[i].rect, at);
            go(s, to);
        }
    });
    LRESULT(0)
}

/// Frames that came: each replaces its screen's placeholder, fading in once the preview shows.
fn on_frames() -> LRESULT {
    with_state(|s| {
        let fade = s.shown && s.animate;
        let mut fading = false;
        for f in capture::take(s.generation) {
            let (Some(pic), Some(t)) = (s.pics.get_mut(f.index), s.preview.thumbs.get(f.index)) else { continue };
            let size = (t.content.width(), t.content.height());
            pic.frame = draw::Bitmap::scaled(&f.picture, size);
            pic.fading = fade.then(Instant::now);
            fading |= fade;
        }
        if fading {
            unsafe {
                let _ = SetTimer(Some(s.hwnd), TIMER_FADE, FADE_STEP_MS, None);
            }
        }
        redraw(s.hwnd);
    });
    LRESULT(0)
}

fn on_fade() -> LRESULT {
    with_state(|s| {
        for pic in &mut s.pics {
            if pic.fading.is_some_and(|at| at.elapsed().as_millis() >= FADE_MS) {
                pic.fading = None;
            }
        }
        if s.pics.iter().all(|p| p.fading.is_none()) {
            let _ = unsafe { KillTimer(Some(s.hwnd), TIMER_FADE) };
        }
        redraw(s.hwnd);
    });
    LRESULT(0)
}

unsafe fn on_paint(hwnd: HWND) -> LRESULT {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        // Drawn off screen and copied over, so a change doesn't flicker.
        let back = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, client.right, client.bottom);
        let old = SelectObject(back, bitmap.into());
        with_state(|s| draw::paint(back, s, client));
        let _ = BitBlt(dc, 0, 0, client.right, client.bottom, Some(back), 0, 0, SRCCOPY);
        SelectObject(back, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(back);
        let _ = EndPaint(hwnd, &ps);
        LRESULT(0)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => on_paint(hwnd),
            WM_ERASEBKGND => LRESULT(1),
            WM_KEYDOWN if on_key(wparam.0 as u16) => LRESULT(0),
            WM_MOUSEMOVE => on_mouse_move(lparam),
            WM_LBUTTONDOWN => on_left_down(lparam),
            WM_LBUTTONUP => on_left_up(lparam),
            // On the release, so it doesn't open a menu in the app underneath.
            WM_RBUTTONUP if !from_pen_or_touch() => {
                with_state(cancel);
                LRESULT(0)
            }
            // The mouse left the preview: the outline comes off, later if the state is busy.
            WM_MOUSELEAVE => {
                with_state(|s| {
                    s.tracking = false;
                    if s.hover.take().is_some() {
                        redraw(s.hwnd);
                    }
                });
                if borrowed() {
                    let _ = PostMessageW(Some(hwnd), WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => LRESULT(0),
            WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                with_state(|s| {
                    if s.shown {
                        hide(s);
                    }
                });
                LRESULT(0)
            }
            WM_SETFOCUS => {
                NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, hwnd, OBJID_WINDOW.0, CHILDID_SELF as i32);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_APP_JUMP_FRAME => on_frames(),
            WM_TIMER if wparam.0 == TIMER_FADE => on_fade(),
            WM_TIMER if wparam.0 == TIMER_SETTLE => on_settle(hwnd),
            // It is sized for the screen it opens on, in that screen's pixels.
            WM_DPICHANGED => LRESULT(0),
            WM_DISPLAYCHANGE | WM_CLOSE => {
                with_state(hide);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// A screen's window for screen readers: it draws nothing and lets the mouse through.
unsafe extern "system" fn screen_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// The window, made once and kept, with its region empty.
unsafe fn make_window() -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hCursor: cursor,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let child = WNDCLASSEXW { lpfnWndProc: Some(screen_proc), lpszClassName: SCREEN_CLASS, ..wc };
        RegisterClassExW(&child);
        // A tool window has no taskbar button and stays out of Alt+Tab.
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Jump to a screen"),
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
        clip_away(hwnd);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as _,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
            log::info!("jump: the preview can't be kept out of captures");
        }
        Some(hwnd)
    }
}

/// One child per screen over its thumbnail, named for Narrator.
unsafe fn make_children(hwnd: HWND, screens: &[jump::Screen], preview: &Preview) -> Vec<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        screens
            .iter()
            .zip(&preview.thumbs)
            .filter_map(|(s, t)| {
                let r = t.outer;
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    SCREEN_CLASS,
                    &HSTRING::from(jump::spoken(s)),
                    WS_CHILD | WS_VISIBLE,
                    r.left,
                    r.top,
                    r.width(),
                    r.height(),
                    Some(hwnd),
                    None,
                    Some(hinst.into()),
                    None,
                )
                .ok()
            })
            .collect()
    }
}

/// Bring the preview to the front with the keyboard. One opened from the API first sends
/// Seam's empty move, which earns it the right; failing that, Windows lets a window take
/// the focus while its thread shares input with the one in front. Failing both, it stays
/// shown, on top and clickable.
fn take_focus(hwnd: HWND, from_api: bool) {
    unsafe {
        if from_api {
            let mi = MOUSEINPUT {
                dwFlags: MOUSEEVENTF_MOVE,
                dwExtraInfo: crate::hook::SEAM_INPUT_TAG,
                ..Default::default()
            };
            let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
            SendInput(&[input], size_of::<INPUT>() as i32);
        }
        if SetForegroundWindow(hwnd).as_bool() {
            return;
        }
        let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        if front != 0 && front != me && AttachThreadInput(me, front, true).as_bool() {
            let _ = BringWindowToTop(hwnd);
            let taken = SetForegroundWindow(hwnd).as_bool();
            let _ = AttachThreadInput(me, front, false);
            if taken {
                return;
            }
        }
        log::info!("jump: Windows kept the focus elsewhere, so the preview stays without it");
    }
}

/// Open the preview: laid out for the screen under the pointer, sized there, with each
/// screen's placeholder, revealed once the picture of that screen came or 60 ms passed.
/// One already open skips the wait.
fn open(hwnd: HWND, spec: Spec) {
    // Before anything changes the front window or the clip.
    let clip = pointer::clip_now();
    let before = unsafe { GetForegroundWindow() }.0 as isize;
    let was = with_state(|s| s.shown).unwrap_or(false);
    if !was {
        clip_away(hwnd);
    }
    let rects: Vec<Rect> = spec.screens.iter().map(|s| s.rect).collect();
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let here = jump::nearest(&rects, (p.x, p.y)).unwrap_or(0);
    let screen = rects[here];
    let look = draw::Look::new(&spec.settings.look(), dpi_at(screen));
    let preview = jump::lay_out(
        &spec.screens,
        spec.settings.layout_kind(),
        look.frame(),
        jump::room(spec.settings.preview_size(), screen),
    );
    let at = jump::place(preview.size, (p.x, p.y), screen);
    unsafe {
        // Moved first and sized after, so the size is taken at that screen's DPI.
        let quiet = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, None, at.left, at.top, 0, 0, quiet | SWP_NOSIZE);
        let _ = SetWindowPos(hwnd, None, 0, 0, at.width(), at.height(), quiet | SWP_NOMOVE);
    }
    let generation = capture::GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let pics: Vec<draw::Pic> = spec
        .screens
        .iter()
        .zip(&preview.thumbs)
        .map(|(s, t)| draw::Pic::waiting(&s.id, (t.content.width(), t.content.height())))
        .collect();
    let mut jobs: Vec<capture::Job> = spec
        .screens
        .iter()
        .zip(&preview.thumbs)
        .enumerate()
        .map(|(index, (s, t))| capture::Job {
            index,
            id: s.id.clone(),
            rect: s.rect,
            size: (t.content.width(), t.content.height()),
        })
        .collect();
    // The screen under the pointer is the one waited for, so it goes first.
    jobs.sort_by_key(|j| j.index != here);
    let old = STATE.with(|cell| cell.borrow_mut().take());
    for child in old.iter().flat_map(|s| &s.children) {
        let _ = unsafe { DestroyWindow(*child) };
    }
    let children = unsafe { make_children(hwnd, &spec.screens, &preview) };
    let fell_back = preview.fell_back;
    let state = State {
        hwnd,
        children,
        screens: spec.screens,
        all: spec.all,
        preview,
        look,
        pics,
        here,
        hover: None,
        marker: None,
        press: None,
        generation,
        // Open already, the preview is in front: what was there before it stays.
        before: if was { old.as_ref().map_or(before, |s| s.before) } else { before },
        clip: if was { old.and_then(|s| s.clip) } else { clip },
        tracking: false,
        settle: None,
        free_game_pointer: spec.settings.free_game_pointer,
        animate: winver::animation_effects(),
        shown: was,
        spoken: String::new(),
    };
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
    if fell_back {
        log::info!("jump: a screen has no place on the desk yet, so the preview shows Windows' layout");
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        capture::start(generation, jobs, hwnd);
        let came = was || capture::wait_for(generation, here, std::time::Duration::from_millis(FIRST_PICTURE_MS));
        on_frames();
        // Off and on again, so it comes above another topmost window opened since.
        let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, still);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, still);
        SetWindowRgn(hwnd, None, true);
        let _ = UpdateWindow(hwnd);
        let _ = DwmFlush();
        with_state(|s| {
            s.shown = true;
            announce(s, "Jump to a screen".to_string());
        });
        OPEN.store(true, Ordering::SeqCst);
        take_focus(hwnd, spec.from_api);
        log::info!(
            "jump: shown {} ms after the key, {} screens, the first picture {}",
            spec.pressed.elapsed().as_millis(),
            rects.len(),
            if came { "in" } else { "not in yet" }
        );
    }
}

/// The preview's thread: makes the window, says it's ready, and opens and closes it as asked.
fn run(ready: std::sync::mpsc::Sender<u32>) {
    unsafe {
        let mut msg = MSG::default();
        // The queue exists before the tray hears of it, so a request is never lost.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let Some(hwnd) = make_window() else {
            log::info!("jump: couldn't make its window");
            let _ = ready.send(0);
            return;
        };
        let _ = ready.send(GetCurrentThreadId());
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match (msg.hwnd.is_invalid(), msg.message) {
                (true, WM_APP_JUMP_SHOW) => {
                    if let Some(spec) = locked(&PENDING).take() {
                        open(hwnd, spec);
                    }
                }
                (true, WM_APP_JUMP_CLOSE) => {
                    with_state(cancel);
                }
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        STATE.with(|s| s.borrow_mut().take());
        let _ = DestroyWindow(hwnd);
    }
}
