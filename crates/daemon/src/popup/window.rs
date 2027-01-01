//! Questions to Windows about windows and screens.

use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE},
            Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{SendInput, SetFocus, INPUT, INPUT_MOUSE},
            WindowsAndMessaging::{
                FindWindowW, GetForegroundWindow, IsWindowVisible, SetForegroundWindow,
            },
        },
    },
};

use super::layout::Area;

pub fn set_attribute<T>(window: HWND, attribute: i32, value: &T) {
    // SAFETY: `value` is valid for its own size. Older Windows versions reject
    // unknown attributes, which only affects looks.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWINDOWATTRIBUTE(attribute),
            std::ptr::from_ref(value).cast(),
            size_of::<T>() as u32,
        )
    };
}

/// Whether the popup shows, even if that of another process.
pub fn is_shown_by_any() -> bool {
    // SAFETY: a 'static class name, and a window that may already be gone.
    unsafe { FindWindowW(w!("BetterlinkPopup"), None).is_ok_and(|w| IsWindowVisible(w).as_bool()) }
}

/// Windows only lets the app that received the last input take the focus. A link
/// opened by a background program carries no such right, so claim it with an
/// empty mouse event, which moves and clicks nothing.
pub fn take_focus(window: HWND) -> bool {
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

pub fn monitor_at(cursor: (i32, i32)) -> (Area, u32) {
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
