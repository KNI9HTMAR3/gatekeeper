//! Tray icon and its menu.

use gatekeeper_core::{config::Config, log, paths, sys};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, POINT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
                NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics,
                LoadImageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, IMAGE_ICON,
                LR_SHARED, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, SM_CXSMICON,
                TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            },
        },
    },
};

const ICON_ID: u32 = 1;
/// Icons in our own resources, numbered in `build.rs`.
const ON_DARK: u16 = 2;
const ON_LIGHT: u16 = 3;
const SETTINGS: usize = 1;
const PAUSE: usize = 2;
const EXIT: usize = 3;
const UPDATE: usize = 4;
const FIRST_BROWSER: usize = 100;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Settings,
    Update,
    TogglePause,
    SetDefault(String),
    Exit,
}

fn data(window: HWND, message: u32, is_paused: bool) -> NOTIFYICONDATAW {
    let tip = if is_paused {
        "Gatekeeper (paused)"
    } else {
        "Gatekeeper"
    };
    let mut out = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: message,
        hIcon: load_icon().unwrap_or_default(),
        ..Default::default()
    };
    copy(tip, &mut out.szTip);
    out
}

/// Cut to what fits. The rest is zero already, and so is the last character.
fn copy(text: &str, to: &mut [u16]) {
    let room = to.len() - 1;
    for (to, from) in to[..room].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

fn load_icon() -> Result<HICON> {
    let number = if sys::is_taskbar_light() {
        ON_LIGHT
    } else {
        ON_DARK
    };
    // SAFETY: loads a shared icon from our own resources by its number.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let icon = LoadImageW(
            Some(GetModuleHandleW(None)?.into()),
            PCWSTR(usize::from(number) as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        )?;
        Ok(HICON(icon.0))
    }
}

pub fn add(window: HWND, message: u32, is_paused: bool) {
    // SAFETY: the struct is fully initialized with its size.
    let is_added = unsafe { Shell_NotifyIconW(NIM_ADD, &data(window, message, is_paused)) };
    if !is_added.as_bool() {
        // Explorer may still be starting; it broadcasts TaskbarCreated later.
        log::write("tray icon not added yet");
    }
}

pub fn update(window: HWND, message: u32, is_paused: bool) {
    // SAFETY: as in `add`.
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(window, message, is_paused)) };
}

/// A Windows notification. Clicking it sends `NIN_BALLOONUSERCLICK`.
pub fn notify(window: HWND, message: u32, title: &str, text: &str) {
    log::write(&format!("notification: {title}"));
    // A test run has nothing to tell the user.
    if paths::has_own_data_dir() {
        return;
    }
    let mut out = data(window, message, false);
    out.uFlags = NIF_INFO;
    out.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
    copy(title, &mut out.szInfoTitle);
    copy(text, &mut out.szInfo);
    // SAFETY: as in `add`.
    if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &out) }.as_bool() {
        log::write("notification not shown");
    }
}

pub fn remove(window: HWND) {
    // SAFETY: as in `add`.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window, 0, false)) };
}

/// Show the menu at the cursor and return what was picked. `update` is a newer
/// version to offer.
pub fn menu(window: HWND, config: &Config, update: Option<&str>) -> Option<Command> {
    let picked = match track(window, config, update) {
        Ok(id) => id,
        Err(e) => {
            log::write(&format!("tray menu failed: {e}"));
            return None;
        }
    };
    match picked {
        SETTINGS => Some(Command::Settings),
        UPDATE => Some(Command::Update),
        PAUSE => Some(Command::TogglePause),
        EXIT => Some(Command::Exit),
        id => {
            let index = id.checked_sub(FIRST_BROWSER)?;
            let (key, _) = config.browsers.get_index(index)?;
            Some(Command::SetDefault(key.clone()))
        }
    }
}

fn track(window: HWND, config: &Config, update: Option<&str>) -> Result<usize> {
    // SAFETY: the menu lives until DestroyMenu, which also frees the submenu.
    unsafe {
        let menu = CreatePopupMenu()?;
        let result = fill(menu, config, update).map(|()| {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Otherwise the menu would not close when clicking elsewhere.
            let _ = SetForegroundWindow(window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            TrackPopupMenu(menu, flags, at.x, at.y, None, window, None).0 as usize
        });
        let _ = DestroyMenu(menu);
        result
    }
}

fn fill(menu: HMENU, config: &Config, update: Option<&str>) -> Result<()> {
    let check = |on| if on { MF_CHECKED } else { MF_STRING };
    // SAFETY: valid menus and strings that outlive each call.
    unsafe {
        if let Some(version) = update {
            let label = HSTRING::from(format!("Update to {version}"));
            AppendMenuW(menu, MF_STRING, UPDATE, &label)?;
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        }
        AppendMenuW(menu, MF_STRING, SETTINGS, w!("Settings"))?;
        AppendMenuW(menu, check(config.paused), PAUSE, w!("Pause routing"))?;
        let browsers = CreatePopupMenu()?;
        AppendMenuW(menu, MF_POPUP, browsers.0 as usize, w!("Default browser"))?;
        for (i, key) in config.browsers.keys().enumerate() {
            // A single & would underline the next letter.
            let label = HSTRING::from(config.label(key).replace('&', "&&"));
            let is_default = *key == config.default_browser;
            AppendMenuW(browsers, check(is_default), FIRST_BROWSER + i, &label)?;
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        AppendMenuW(menu, MF_STRING, EXIT, w!("Exit"))
    }
}
