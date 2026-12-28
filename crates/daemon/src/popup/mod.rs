//! The browser selector. The window is created once, hidden, and reused.

mod clipboard;
mod layout;
mod model;
mod render;

use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use gatekeeper_core::{config::Theme, launch, log, rules::Target};
use windows::{
    core::{w, Result, BOOL},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            },
            Gdi::{
                BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
                UpdateWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{
                GetDoubleClickTime, GetKeyState, SendInput, SetFocus, INPUT, INPUT_MOUSE,
                VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_NUMPAD0, VK_NUMPAD9,
                VK_RETURN, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::{
                CallNextHookEx, CreateWindowExW, DefWindowProcW, EndMenu, FindWindowW,
                GetForegroundWindow, GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW,
                PostMessageW, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowPos,
                SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, CS_DROPSHADOW, HHOOK,
                HWND_TOPMOST, IDC_ARROW, MSLLHOOKSTRUCT, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA,
                WA_INACTIVE, WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_ERASEBKGND,
                WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER,
                WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
};

use self::{
    layout::{Area, Hit, Layout, WIDTH},
    model::{IconSource, Key, Model, Outcome},
    render::{load_icons, palette, to_px, IconKey, LoadedIcons, Renderer, View},
};
use crate::{
    app::{App, Pending},
    work::Click,
};

/// Posted instead of closing at once, because Windows sends the triggering
/// messages in the middle of other window calls. LPARAM names the popup it was
/// meant for, since the next link may be showing by the time it arrives.
const WM_DISMISS: u32 = WM_APP + 1;
/// Posted when `LOADED` has something for the UI thread.
const WM_ICONS: u32 = WM_APP + 2;
static LOADED: Mutex<Vec<LoadedIcons>> = Mutex::new(Vec::new());
/// How long "Copied" stays readable.
const COPIED_MS: u32 = 500;
/// Bit of a key message's LPARAM: the key was already down.
const WAS_DOWN: isize = 1 << 30;
/// Setting this logs how long the popup took to appear.
const TRACE_ENV: &str = "GATEKEEPER_TRACE";

struct Popup {
    app: Arc<App>,
    window: HWND,
    renderer: Renderer,
    current: Option<Shown>,
    waiting: VecDeque<Click>,
    /// Counts shown links, to recognise late messages.
    generation: isize,
    hook: Option<HHOOK>,
    is_tracing: bool,
}

struct Shown {
    pending: Pending,
    model: Model,
    layout: Layout,
    theme: Theme,
    dpi: u32,
    /// Position when shown. The popup may open under a resting pointer, which
    /// must not change the selection.
    mouse: Option<(i32, i32)>,
    /// What the left button went down on.
    pressed: Option<Hit>,
    /// Set when this link replaced another one: until then, a press is the
    /// second half of a double-click on the previous link.
    settles_at: Option<Instant>,
    /// The link was copied. The popup only stays to say so.
    is_copied: bool,
}

impl Shown {
    fn is_settling(&self) -> bool {
        self.settles_at.is_some_and(|t| Instant::now() < t)
    }
}

thread_local! {
    /// Never hold a borrow across a call that can send window messages: those
    /// arrive in `window_proc` on this same thread.
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Popup) -> R) -> Option<R> {
    POPUP.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Create the hidden window and load everything a first click would wait for.
pub fn create(app: Arc<App>) -> Result<()> {
    let class = w!("GatekeeperPopup");
    // SAFETY: standard class and window creation with 'static names.
    let window = unsafe {
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Gatekeeper"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE.0, &DWMWCP_ROUND);
    set_attribute(window, DWMWA_TRANSITIONS_FORCEDISABLED.0, &BOOL::from(true));
    let renderer = Renderer::new()?;
    POPUP.with(|p| {
        *p.borrow_mut() = Some(Popup {
            app,
            window,
            renderer,
            current: None,
            waiting: VecDeque::new(),
            generation: 0,
            hook: None,
            is_tracing: std::env::var_os(TRACE_ENV).is_some(),
        });
    });
    config_changed();
    Ok(())
}

fn set_attribute<T>(window: HWND, attribute: i32, value: &T) {
    // SAFETY: `value` is valid for its own size. Older Windows versions reject
    // unknown attributes, which only affects looks.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(attribute),
            std::ptr::from_ref(value).cast(),
            size_of::<T>() as u32,
        )
    };
}

/// Refresh what was loaded ahead of time.
pub fn config_changed() {
    let missing = with(|p| {
        let active = p.app.active();
        let config = &active.config;
        // SAFETY: no arguments.
        let dpi = unsafe { GetDpiForSystem() };
        let browsers = config
            .popup_items
            .iter()
            .filter_map(|i| config.browsers.get(&i.browser))
            .map(|b| IconSource::Program(b.command.clone()));
        let apps = config.apps.values().map(IconSource::of);
        let missing = p.renderer.missing_icons(browsers.chain(apps), dpi);
        // Draw once off-screen, so fonts and glyphs are ready for the first click.
        let sample = Pending {
            request: Default::default(),
            url: "https://example.com/abcdefghijklmnopqrstuvwxyz?0123456789".into(),
            fallback: false,
        };
        let model = Model::new(&sample, config, 0);
        let view = View {
            model: &model,
            layout: Layout::new(model.len()),
            colors: palette(config.theme),
            dpi,
            is_copied: false,
        };
        if let Err(e) = p.renderer.paint(None, &view) {
            log::write(&format!("popup not prepared: {e}"));
        }
        (p.window, missing)
    });
    if let Some((window, missing)) = missing {
        load_in_background(window, missing);
    }
}

/// Fetch icons without making a link wait for them.
fn load_in_background(window: HWND, keys: Vec<IconKey>) {
    if keys.is_empty() {
        return;
    }
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let loaded = load_icons(keys);
        LOADED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(loaded);
        let window = HWND(window as *mut _);
        // SAFETY: our own window, which lives as long as the process.
        let _ = unsafe { PostMessageW(Some(window), WM_ICONS, WPARAM(0), LPARAM(0)) };
    });
}

fn icons_loaded() {
    let loaded = std::mem::take(&mut *LOADED.lock().unwrap_or_else(PoisonError::into_inner));
    with(|p| loaded.into_iter().for_each(|l| p.renderer.add_icons(l)));
    redraw();
}

/// The same, asked from another process.
pub fn is_shown_by_any() -> bool {
    // SAFETY: a 'static class name, and a window that may already be gone.
    unsafe { FindWindowW(w!("GatekeeperPopup"), None).is_ok_and(|w| IsWindowVisible(w).as_bool()) }
}

pub fn is_open() -> bool {
    with(|p| p.current.is_some()).unwrap_or(false)
}

/// Show the popup for a click, or queue it behind the one already open.
pub fn show(click: Click) {
    let is_idle = with(|p| {
        p.waiting.push_back(click);
        match &mut p.current {
            Some(shown) => {
                shown.model.queued = p.waiting.len();
                false
            }
            None => true,
        }
    });
    match is_idle {
        Some(true) => show_next(false),
        Some(false) => redraw(),
        None => log::write("popup was busy; a click was dropped"),
    }
}

/// Stop showing links and return those without an answer.
pub fn take_all() -> Vec<Pending> {
    with(|p| {
        let current = p.current.take().filter(|s| !s.is_copied);
        let shown = current.map(|s| s.pending);
        let waiting = p.waiting.drain(..).map(|(pending, _)| pending);
        shown.into_iter().chain(waiting).collect()
    })
    .unwrap_or_default()
}

fn show_next(is_follow_up: bool) {
    // SAFETY: no arguments. An open tray menu would take our key presses; this
    // fails when there is none.
    let _ = unsafe { EndMenu() };
    // SAFETY: no arguments.
    let double_click = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
    let Some((window, area, theme, received, missing)) = with(|p| {
        let (pending, received) = p.waiting.pop_front()?;
        let active = p.app.active();
        let model = Model::new(&pending, &active.config, p.waiting.len());
        let layout = Layout::new(model.len());
        let (work, dpi) = monitor_at(pending.request.cursor);
        let size = (to_px(WIDTH, dpi), to_px(layout.height(), dpi));
        let (x, y) = layout::place(pending.request.cursor, size, work);
        let theme = active.config.theme;
        // Normally none. A screen with another scale needs other sizes.
        let icons = model.items().iter().map(|i| i.icon.clone());
        let missing = p.renderer.missing_icons(icons, dpi);
        p.generation += 1;
        p.current = Some(Shown {
            pending,
            model,
            layout,
            theme,
            dpi,
            mouse: None,
            pressed: None,
            settles_at: is_follow_up.then(|| Instant::now() + double_click),
            is_copied: false,
        });
        let area = (x, y, size.0, size.1);
        Some((p.window, area, theme, received, missing))
    })
    .flatten() else {
        return;
    };
    let border = COLORREF(palette(theme).border_colorref());
    set_attribute(window, DWMWA_BORDER_COLOR.0, &border);
    // SAFETY: our own window, and no borrow of POPUP is held.
    let (painted, has_focus) = unsafe {
        let (x, y, cx, cy) = area;
        if let Err(e) = SetWindowPos(window, Some(HWND_TOPMOST), x, y, cx, cy, SWP_NOACTIVATE) {
            log::write(&format!("popup not placed: {e}"));
        }
        // Paint first: taking the focus can wait for the app that has it.
        let _ = ShowWindow(window, SW_SHOWNA);
        redraw();
        let painted = received.elapsed();
        (painted, take_focus(window))
    };
    load_in_background(window, missing);
    with(|p| {
        if p.is_tracing {
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            log::write(&format!(
                "popup painted in {:.2} ms, ready in {:.2} ms, focus: {has_focus}",
                ms(painted),
                ms(received.elapsed())
            ));
        }
        if !has_focus {
            watch_mouse(p);
        }
    });
}

/// Without focus there will be no WM_ACTIVATE when clicking away.
fn watch_mouse(p: &mut Popup) {
    if p.current.is_some() && p.hook.is_none() {
        // SAFETY: a low-level hook runs on this thread's message loop.
        p.hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) }.ok();
    }
}

/// Windows only lets the app that received the last input take the focus. A link
/// opened by a background program carries no such right, so claim it with an
/// empty mouse event, which moves and clicks nothing.
fn take_focus(window: HWND) -> bool {
    let nothing = INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    };
    // SAFETY: our own window; the input struct is passed with its size.
    unsafe {
        let _ = SetForegroundWindow(window);
        if GetForegroundWindow() != window {
            SendInput(&[nothing], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(window);
        }
        let _ = SetFocus(Some(window));
        GetForegroundWindow() == window
    }
}

fn monitor_at(cursor: (i32, i32)) -> (Area, u32) {
    let point = POINT {
        x: cursor.0,
        y: cursor.1,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: valid out pointers; on failure the defaults remain.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    let r = info.rcWork;
    let area = Area {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    };
    (area, dpi)
}

fn redraw() {
    if let Some(window) = with(|p| p.window) {
        // SAFETY: our own window. UpdateWindow paints before returning.
        unsafe {
            let _ = InvalidateRect(Some(window), None, false);
            let _ = UpdateWindow(window);
        }
    }
}

enum Close {
    Dismiss,
    Choose(Target),
}

fn close(how: Close) {
    let Some((app, window, hook, shown)) = with(|p| {
        let shown = p.current.take()?;
        Some((p.app.clone(), p.window, p.hook.take(), shown))
    })
    .flatten() else {
        return;
    };
    // While we are still the foreground app, allow the browser to come forward.
    launch::allow_foreground();
    // SAFETY: our own window and hook, and no borrow of POPUP is held.
    unsafe {
        if let Some(hook) = hook {
            let _ = UnhookWindowsHookEx(hook);
        }
        let _ = ShowWindow(window, SW_HIDE);
    }
    let busy = app.begin_work();
    std::thread::spawn(move || {
        let _busy = busy;
        finish(&app, &shown, how);
    });
    show_next(true);
}

/// Runs off the UI thread: starting a process and saving a rule can be slow.
fn finish(app: &App, shown: &Shown, how: Close) {
    let target = match how {
        Close::Dismiss if shown.is_copied => return,
        Close::Dismiss => return app.dismissed(&shown.pending),
        Close::Choose(target) => target,
    };
    let rule = shown.model.rule_for(&target);
    match target {
        Target::Browser(key) if shown.model.is_private => {
            return app.open_privately(&shown.pending, &key);
        }
        target => app.open_chosen(&shown.pending, target),
    }
    if let Some(rule) = rule {
        if let Err(e) = app.update(|c| c.with_remembered(rule)) {
            log::write(&format!("choice not remembered: {e}"));
        }
    }
}

fn apply(outcome: Outcome) {
    match outcome {
        Outcome::Ignored => {}
        Outcome::Redraw => redraw(),
        Outcome::Dismiss => close(Close::Dismiss),
        Outcome::Copy => copy_link(),
        Outcome::Choose(target) => close(Close::Choose(target)),
    }
}

/// Copy the link, say so for a moment, then close.
fn copy_link() {
    let Some(Some((window, url, generation))) = with(|p| {
        let shown = p.current.as_ref()?;
        Some((p.window, shown.pending.url.clone(), p.generation))
    }) else {
        return;
    };
    if let Err(e) = clipboard::set_text(window, &url) {
        return log::write(&format!("link not copied: {e}"));
    }
    with(|p| {
        if let Some(shown) = &mut p.current {
            shown.is_copied = true;
        }
    });
    redraw();
    // SAFETY: our own window. The timer is named after the link it belongs to.
    let timer = unsafe { SetTimer(Some(window), generation as usize, COPIED_MS, None) };
    if timer == 0 {
        close(Close::Dismiss);
    }
}

fn copied_long_enough(window: HWND, timer: usize) {
    // SAFETY: our own window and timer.
    let _ = unsafe { KillTimer(Some(window), timer) };
    if with(|p| p.current.is_some() && p.generation as usize == timer) == Some(true) {
        close(Close::Dismiss);
    }
}

fn on_model(f: impl FnOnce(&mut Shown) -> Outcome) {
    let outcome = with(|p| p.current.as_mut().filter(|s| !s.is_copied).map(f));
    if let Some(Some(outcome)) = outcome {
        apply(outcome);
    }
}

fn key_from(vk: VIRTUAL_KEY) -> Option<Key> {
    // SAFETY: no pointers. The sign bit means "down".
    let has_ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) < 0 };
    Some(match vk {
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_BACK => Key::Backspace,
        VIRTUAL_KEY(0x4B) if has_ctrl => Key::Filter,
        VIRTUAL_KEY(0x43) if has_ctrl => Key::Copy,
        VIRTUAL_KEY(0x50) if has_ctrl => Key::Private,
        VIRTUAL_KEY(c @ (0x30..=0x39 | 0x41..=0x5A)) => Key::Char(char::from(c as u8)),
        VIRTUAL_KEY(c) if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&c) => {
            Key::Char(char::from(b'0' + (c - VK_NUMPAD0.0) as u8))
        }
        _ => return None,
    })
}

fn point_from(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    (
        i32::from(v as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

fn hit(shown: &Shown, at: (i32, i32)) -> Hit {
    let scale = shown.dpi as f32 / 96.0;
    let (x, y) = (at.0 as f32 / scale, at.1 as f32 / scale);
    shown
        .layout
        .hit(x, y, shown.model.selected, shown.model.len())
}

fn mouse_moved(at: (i32, i32)) {
    on_model(|s| {
        let has_moved = s.mouse.is_some_and(|m| m != at);
        s.mouse = Some(at);
        match hit(s, at) {
            Hit::Row(row) if has_moved => s.model.select(row),
            _ => Outcome::Ignored,
        }
    });
}

fn pressed(at: (i32, i32)) {
    on_model(|s| {
        s.pressed = (!s.is_settling()).then(|| hit(s, at));
        Outcome::Ignored
    });
}

/// A click counts only if it began on the same item of the same popup.
fn released(at: (i32, i32)) {
    on_model(|s| {
        let target = hit(s, at);
        if s.pressed.take() != Some(target) {
            return Outcome::Ignored;
        }
        match target {
            Hit::Row(row) => s.model.choose(row),
            Hit::Remember(what) if s.model.can_remember(what) => s.model.toggle_remember(what),
            Hit::Private => s.model.toggle_private(),
            Hit::Copy => Outcome::Copy,
            _ => Outcome::Ignored,
        }
    });
}

fn dismissed(window: HWND, generation: isize, is_click_outside: bool) {
    // SAFETY: no arguments.
    let has_focus = unsafe { GetForegroundWindow() } == window;
    let should_close = with(|p| {
        let shown = p.current.as_ref()?;
        // It may also have regained the focus since.
        if p.generation != generation || (has_focus && !is_click_outside) {
            return None;
        }
        let is_settling = shown.is_settling();
        if is_settling {
            // Stay open, and notice the next click outside.
            watch_mouse(p);
        }
        Some(!is_settling)
    });
    if should_close.flatten() == Some(true) {
        close(Close::Dismiss);
    }
}

fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint and EndPaint are paired within WM_PAINT.
    unsafe {
        let dc = BeginPaint(window, &mut ps);
        let result = with(|p| {
            let shown = p.current.as_ref()?;
            let view = View {
                model: &shown.model,
                layout: shown.layout,
                colors: palette(shown.theme),
                dpi: shown.dpi,
                is_copied: shown.is_copied,
            };
            Some(p.renderer.paint(Some(dc), &view))
        });
        if let Some(Some(Err(e))) = result {
            log::write(&format!("popup not drawn: {e}"));
        }
        let _ = EndPaint(window, &ps);
    }
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => paint(window),
        WM_ERASEBKGND => return LRESULT(1),
        WM_ACTIVATE if (wparam.0 & 0xffff) as u32 == WA_INACTIVE => {
            post_dismiss(false);
        }
        WM_ICONS => icons_loaded(),
        WM_DISMISS => dismissed(window, lparam.0, wparam.0 == 1),
        WM_TIMER => copied_long_enough(window, wparam.0),
        WM_CLOSE => close(Close::Dismiss),
        // Alt can be the popup key, which turns key presses into WM_SYSKEYDOWN.
        WM_KEYDOWN | WM_SYSKEYDOWN => match key_from(VIRTUAL_KEY(wparam.0 as u16)) {
            Some(key) if lparam.0 & WAS_DOWN != 0 && !key.may_repeat() => {}
            Some(key) => on_model(|s| s.model.press(key)),
            // SAFETY: forwarding unchanged arguments.
            None => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
        },
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32) {
                on_model(|s| s.model.type_char(c));
            }
        }
        // Default handling would beep.
        WM_SYSCHAR => {}
        WM_MOUSEMOVE => mouse_moved(point_from(lparam)),
        WM_LBUTTONDOWN => pressed(point_from(lparam)),
        WM_LBUTTONUP => released(point_from(lparam)),
        WM_MOUSEWHEEL => {
            let is_up = (wparam.0 >> 16) as u16 as i16 > 0;
            on_model(|s| s.model.press(if is_up { Key::Up } else { Key::Down }));
        }
        // SAFETY: forwarding unchanged arguments.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn post_dismiss(is_click_outside: bool) {
    let Some((window, generation)) = with(|p| (p.window, p.generation)) else {
        return;
    };
    let wparam = WPARAM(usize::from(is_click_outside));
    // SAFETY: our own window. If the queue is full the popup simply stays.
    let _ = unsafe { PostMessageW(Some(window), WM_DISMISS, wparam, LPARAM(generation)) };
}

extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let is_press = matches!(
        wparam.0 as u32,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
    );
    if code >= 0 && is_press {
        // SAFETY: for WH_MOUSE_LL with code >= 0, lparam points to this struct.
        let at = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        if let Some(window) = with(|p| p.window) {
            let mut r = RECT::default();
            // SAFETY: valid out pointer and our own window.
            let is_known = unsafe { GetWindowRect(window, &mut r) }.is_ok();
            let is_inside = at.x >= r.left && at.x < r.right && at.y >= r.top && at.y < r.bottom;
            if is_known && !is_inside {
                post_dismiss(true);
            }
        }
    }
    // SAFETY: passing the event on is required.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
