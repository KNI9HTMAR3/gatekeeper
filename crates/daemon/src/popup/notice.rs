//! Says for a moment which rule opened a link. Never takes the keyboard, and
//! waits in the corner instead of at the pointer.

use std::{cell::RefCell, sync::Arc};

use betterlink_core::{
    config::{Config, Theme},
    log, sys,
};
use windows::{
    core::{w, Result, BOOL},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            },
            Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            Shell::{
                SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
                QUNS_RUNNING_D3D_FULL_SCREEN,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, KillTimer, LoadCursorW, RegisterClassExW,
                SetTimer, SetWindowPos, ShowWindow, CS_DROPSHADOW, HWND_TOPMOST, IDC_ARROW,
                MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA, WM_ERASEBKGND, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_TIMER, WNDCLASSEXW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
};

use super::{
    layout::{Area, Rect, WIDTH},
    model::IconSource,
    notice_leaving, point_from,
    render::{load_icons, to_px, Palette, Renderer},
    window::{monitor_at, set_attribute},
};
use crate::app::{App, Opened};

const HEADER: f32 = 56.0;
const FOOTER: f32 = 44.0;
pub const HEIGHT: f32 = HEADER + FOOTER;
/// Between the notice and the edges of the screen.
const MARGIN: f32 = 14.0;
const EDGE: f32 = 16.0;
const CLOSE: f32 = 28.0;
const STAY_MS: u32 = 6000;
/// After the pointer has left it again.
const LEAVE_MS: u32 = 2000;
const TIMER: usize = 1;

/// What the user can do with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Elsewhere,
    EditRule,
    Close,
}

impl Choice {
    pub const ALL: [Self; 3] = [Self::Elsewhere, Self::EditRule, Self::Close];

    pub fn area(self) -> Rect {
        let half = WIDTH / 2.0;
        let button = |left, right| Rect {
            left,
            top: HEADER + 6.0,
            right,
            bottom: HEIGHT - 8.0,
        };
        match self {
            Self::Elsewhere => button(8.0, half - 3.0),
            Self::EditRule => button(half + 3.0, WIDTH - 8.0),
            Self::Close => Rect {
                left: WIDTH - CLOSE - 8.0,
                top: 8.0,
                right: WIDTH - 8.0,
                bottom: 8.0 + CLOSE,
            },
        }
    }

    fn at(x: f32, y: f32) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.area().contains(x, y))
    }
}

/// Where its parts are drawn.
pub fn footer() -> Rect {
    Rect {
        left: 0.0,
        top: HEADER,
        right: WIDTH,
        bottom: HEIGHT,
    }
}

pub fn icon_corner() -> (f32, f32) {
    (EDGE, 18.0)
}

pub fn line(top: f32, bottom: f32) -> Rect {
    Rect {
        left: EDGE + 32.0,
        top,
        right: WIDTH - CLOSE - 14.0,
        bottom,
    }
}

/// In the corner where Windows has its own.
fn corner(size: (i32, i32), area: Area, margin: i32) -> (i32, i32) {
    (
        (area.right - size.0 - margin).max(area.left),
        (area.bottom - size.1 - margin).max(area.top),
    )
}

/// Everything that decides what it looks like.
pub struct Sight<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub icon: &'a IconSource,
    pub initial: char,
    pub pointed: Option<Choice>,
    pub colors: &'a Palette,
    pub dpi: u32,
}

struct Shown {
    opened: Opened,
    colors: Palette,
    dpi: u32,
    pointed: Option<Choice>,
    pressed: Option<Choice>,
}

type Act = Box<dyn Fn(Choice, &Opened)>;

struct Notice {
    window: HWND,
    renderer: Renderer,
    shown: Option<Shown>,
    /// Told what the user picked.
    act: Act,
}

thread_local! {
    /// As with the popup, never borrowed while Windows may call back.
    static NOTICE: RefCell<Option<Notice>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Notice) -> R) -> Option<R> {
    NOTICE.with(|n| n.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Made at the first notice, so that it costs nothing where they are off.
fn create(act: Act) -> Result<()> {
    let class = w!("BetterlinkNotice");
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
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Betterlink"),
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
    NOTICE.with(|n| {
        *n.borrow_mut() = Some(Notice {
            window,
            renderer,
            shown: None,
            act,
        });
    });
    Ok(())
}

/// Whether something fills the screen that a notice would disturb, such as a
/// game or a presentation.
fn is_screen_taken() -> bool {
    // SAFETY: no arguments. A failure is no reason to stay silent.
    let state = unsafe { SHQueryUserNotificationState() };
    state.is_ok_and(|s| {
        [
            QUNS_BUSY,
            QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        ]
        .contains(&s)
    })
}

/// Show what the last link did, instead of an earlier notice. `act` carries out
/// what the user picks.
pub fn show(app: &Arc<App>, act: impl Fn(Choice, &Opened) + 'static) {
    let Some(opened) = app.take_opened() else {
        return;
    };
    if is_screen_taken() {
        return;
    }
    if with(|_| ()).is_none() {
        if let Err(e) = create(Box::new(act)) {
            return log::write(&format!("no notices: {e}"));
        }
    }
    let active = app.active();
    place(opened, &active.config);
}

fn place(opened: Opened, config: &Config) {
    let (work, dpi) = monitor_at(sys::cursor());
    let size = (to_px(WIDTH, dpi), to_px(HEIGHT, dpi));
    let (x, y) = corner(size, work, to_px(MARGIN, dpi));
    let colors = Palette::of(config.theme, config.active_space().rgb(config.theme));
    let Some(window) = with(|n| {
        // Small and seldom new, and nothing waits for a notice.
        let missing = n
            .renderer
            .missing_icons(std::iter::once(opened.icon.clone()), dpi);
        if !missing.is_empty() {
            n.renderer.add_icons(load_icons(missing));
        }
        n.shown = Some(Shown {
            opened,
            colors,
            dpi,
            pointed: None,
            pressed: None,
        });
        n.window
    }) else {
        return;
    };
    let border = COLORREF(colors.border_colorref());
    set_attribute(window, DWMWA_BORDER_COLOR.0, &border);
    // SAFETY: our own window, and no borrow is held.
    unsafe {
        let top = Some(HWND_TOPMOST);
        if let Err(e) = SetWindowPos(window, top, x, y, size.0, size.1, SWP_NOACTIVATE) {
            log::write(&format!("notice not placed: {e}"));
        }
        let _ = ShowWindow(window, SW_SHOWNA);
    }
    redraw(window);
    close_in(window, STAY_MS);
}

fn redraw(window: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(window), None, false) };
}

fn close_in(window: HWND, delay: u32) {
    // SAFETY: our own window. Starts again if it was running.
    unsafe { SetTimer(Some(window), TIMER, delay, None) };
}

fn stay(window: HWND) {
    // SAFETY: our own window. Fails if the timer is not running.
    let _ = unsafe { KillTimer(Some(window), TIMER) };
}

/// Take it away. Returns what it was about.
fn close(window: HWND) -> Option<Opened> {
    stay(window);
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
    with(|n| n.shown.take()).flatten().map(|s| s.opened)
}

fn choice_at(at: (i32, i32), dpi: u32) -> Option<Choice> {
    let scale = dpi as f32 / 96.0;
    Choice::at(at.0 as f32 / scale, at.1 as f32 / scale)
}

fn on_shown<R>(f: impl FnOnce(&mut Shown) -> R) -> Option<R> {
    with(|n| n.shown.as_mut().map(f)).flatten()
}

fn point(window: HWND, pointed: Option<Choice>) {
    let has_changed = on_shown(|s| std::mem::replace(&mut s.pointed, pointed) != pointed);
    if has_changed == Some(true) {
        redraw(window);
    }
}

/// A click counts only if it began on the same button.
fn released(window: HWND, at: (i32, i32)) {
    let picked = on_shown(|s| {
        let choice = choice_at(at, s.dpi);
        s.pressed.take().filter(|p| Some(*p) == choice)
    });
    let Some(Some(choice)) = picked else {
        return;
    };
    let Some(opened) = close(window) else {
        return;
    };
    // The action may show other windows, so nothing is borrowed meanwhile.
    let act = with(|n| std::mem::replace(&mut n.act, Box::new(|_, _| ())));
    if let Some(act) = act {
        act(choice, &opened);
        with(|n| n.act = act);
    }
}

fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint and EndPaint are paired within WM_PAINT.
    unsafe {
        let dc = BeginPaint(window, &mut ps);
        let result = with(|n| {
            let shown = n.shown.as_ref()?;
            let sight = Sight {
                title: &shown.opened.title,
                detail: &shown.opened.detail,
                icon: &shown.opened.icon,
                initial: shown.opened.initial,
                pointed: shown.pointed,
                colors: &shown.colors,
                dpi: shown.dpi,
            };
            Some(n.renderer.paint_notice(Some(dc), &sight))
        });
        if let Some(Some(Err(e))) = result {
            log::write(&format!("notice not drawn: {e}"));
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
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => drop(close(window)),
        WM_MOUSEMOVE => {
            // Somebody reads it.
            stay(window);
            notice_leaving(window);
            let at = point_from(lparam);
            let pointed = on_shown(|s| choice_at(at, s.dpi)).flatten();
            point(window, pointed);
        }
        WM_MOUSELEAVE => {
            point(window, None);
            close_in(window, LEAVE_MS);
        }
        WM_LBUTTONDOWN => {
            let at = point_from(lparam);
            on_shown(|s| s.pressed = choice_at(at, s.dpi));
        }
        WM_LBUTTONUP => released(window, point_from(lparam)),
        // SAFETY: forwarding unchanged arguments.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// The colours without a popup.
impl Palette {
    fn of(theme: Theme, accent: u32) -> Self {
        super::render::plain(theme).with_accent(accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_is_found_where_it_is_drawn_and_none_overlap() {
        for choice in Choice::ALL {
            let r = choice.area();
            assert!(r.left >= 0.0 && r.right <= WIDTH && r.bottom <= HEIGHT);
            let middle = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            assert_eq!(Choice::at(middle.0, middle.1), Some(choice));
        }
        assert_eq!(Choice::at(WIDTH / 2.0, 20.0), None);
    }

    #[test]
    fn stays_on_its_own_screen() {
        let area = Area {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        assert_eq!(corner((340, 100), area, 14), (-354, 926));
        assert_eq!(corner((3000, 2000), area, 14), (-1920, 0));
    }
}
