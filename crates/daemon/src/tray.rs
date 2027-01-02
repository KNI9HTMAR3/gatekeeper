//! Tray icon and its menu.

use betterlink_core::i18n::{tr, tr_with};
use std::cell::RefCell;

use betterlink_core::{
    config::{Config, Theme},
    icon, log, paths, sys,
};
use windows::{
    core::{Owned, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, POINT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
                NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
                NOTIFY_ICON_MESSAGE,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics,
                LoadImageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, IMAGE_ICON,
                LR_SHARED, MENU_ITEM_FLAGS, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
                MF_STRING, SM_CXSMICON, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            },
        },
    },
};

const ICON_ID: u32 = 1;
/// The icon in our own resources, numbered in `build.rs`. Only its shape counts.
const SHAPE: u16 = 2;
/// While paused, on a dark and on a light taskbar.
const GREY: u32 = 0x95_9c_a8;
const GREY_ON_LIGHT: u32 = 0x59_61_6e;
const SETTINGS: usize = 1;
const PAUSE: usize = 2;
const EXIT: usize = 3;
const UPDATE: usize = 4;
const AGAIN: usize = 7;
const FIRST_BROWSER: usize = 100;
/// Far above any number of browsers.
const FIRST_SPACE: usize = 40_000;

thread_local! {
    /// The tooltip and the colour as Windows has them.
    static SHOWN: RefCell<(String, u32)> = const { RefCell::new((String::new(), 0)) };
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Settings,
    Update,
    /// Open the last link once more.
    Again,
    TogglePause,
    SetDefault(String),
    /// Turn on the space with this id.
    SetSpace(String),
    Exit,
}

/// The tooltip, and the colour of the icon: that of the space that is on.
fn look(config: &Config, is_light: bool) -> (String, u32) {
    let (theme, grey) = match is_light {
        true => (Theme::Light, GREY_ON_LIGHT),
        false => (Theme::Dark, GREY),
    };
    if config.paused {
        return (tr("Betterlink (paused)").into(), grey);
    }
    let space = config.active_space();
    let tip = match config.spaces.is_empty() {
        true => "Betterlink".into(),
        false => format!("Betterlink ({})", space.name),
    };
    (tip, space.rgb(theme))
}

fn data(window: HWND, message: u32, tip: &str, icon: HICON) -> NOTIFYICONDATAW {
    let mut out = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: message,
        hIcon: icon,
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
    // SAFETY: loads a shared icon from our own resources by its number.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let icon = LoadImageW(
            Some(GetModuleHandleW(None)?.into()),
            PCWSTR(usize::from(SHAPE) as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        )?;
        Ok(HICON(icon.0))
    }
}

/// Add or change the icon to fit the settings.
fn show(window: HWND, message: u32, how: NOTIFY_ICON_MESSAGE, config: &Config) -> bool {
    let (tip, rgb) = look(config, sys::is_taskbar_light());
    let plain = load_icon().unwrap_or_default();
    // Windows makes its own copy, so this may go afterwards.
    let tinted: Option<Owned<HICON>> = icon::tinted(plain, rgb);
    let icon = tinted.as_deref().copied().unwrap_or(plain);
    // SAFETY: the struct is fully initialized with its size, and the icon lives
    // until after the call.
    let is_done = unsafe { Shell_NotifyIconW(how, &data(window, message, &tip, icon)) };
    SHOWN.set((tip, rgb));
    is_done.as_bool()
}

pub fn add(window: HWND, message: u32, config: &Config) {
    if !show(window, message, NIM_ADD, config) {
        // Explorer may still be starting; it broadcasts TaskbarCreated later.
        log::write("tray icon not added yet");
    }
}

pub fn update(window: HWND, message: u32, config: &Config) {
    show(window, message, NIM_MODIFY, config);
}

/// The pointer is over the icon, so the tooltip is about to show. Another space
/// can have begun since it was set, for example while the computer slept.
pub fn hovered(window: HWND, message: u32, config: &Config) {
    if SHOWN.with_borrow(|shown| *shown != look(config, sys::is_taskbar_light())) {
        update(window, message, config);
    }
}

/// A Windows notification. Clicking it sends `NIN_BALLOONUSERCLICK`.
pub fn notify(window: HWND, message: u32, title: &str, text: &str) {
    log::write(&format!("notification: {title}"));
    // A test run has nothing to tell the user.
    if paths::has_own_data_dir() {
        return;
    }
    let mut out = data(window, message, "", HICON::default());
    out.uFlags = NIF_INFO;
    out.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
    copy(title, &mut out.szInfoTitle);
    copy(text, &mut out.szInfo);
    // SAFETY: as in `show`.
    if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &out) }.as_bool() {
        log::write("notification not shown");
    }
}

pub fn remove(window: HWND) {
    // SAFETY: as in `show`.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window, 0, "", HICON::default())) };
}

/// Show the menu at the cursor and return what was picked. `update` is a newer
/// version to offer, and `has_last` means there is a link to open again.
pub fn menu(
    window: HWND,
    config: &Config,
    update: Option<&str>,
    has_last: bool,
) -> Option<Command> {
    let picked = match track(window, config, update, has_last) {
        Ok(id) => id,
        Err(e) => {
            log::write(&format!("tray menu failed: {e}"));
            return None;
        }
    };
    match picked {
        SETTINGS => Some(Command::Settings),
        UPDATE => Some(Command::Update),
        AGAIN => Some(Command::Again),
        PAUSE => Some(Command::TogglePause),
        EXIT => Some(Command::Exit),
        id if id >= FIRST_SPACE => {
            let space = config.all_spaces().nth(id - FIRST_SPACE)?;
            Some(Command::SetSpace(space.id.clone()))
        }
        id => {
            let index = id.checked_sub(FIRST_BROWSER)?;
            let (key, _) = config.browsers.get_index(index)?;
            Some(Command::SetDefault(key.clone()))
        }
    }
}

fn track(window: HWND, config: &Config, update: Option<&str>, has_last: bool) -> Result<usize> {
    // SAFETY: the menu lives until DestroyMenu, which also frees the submenu.
    unsafe {
        let menu = CreatePopupMenu()?;
        let result = fill(menu, config, update, has_last).map(|()| {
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

fn check(is_on: bool) -> MENU_ITEM_FLAGS {
    if is_on {
        MF_CHECKED
    } else {
        MF_STRING
    }
}

/// A single & would underline the next letter.
fn label(text: &str) -> HSTRING {
    HSTRING::from(text.replace('&', "&&"))
}

fn fill_spaces(menu: HMENU, config: &Config) -> Result<()> {
    let active = config.active_space();
    // SAFETY: a valid menu and strings that outlive each call.
    unsafe {
        for (i, space) in config.all_spaces().enumerate() {
            let is_on = check(space.id == active.id);
            AppendMenuW(menu, is_on, FIRST_SPACE + i, &label(&space.name))?;
        }
    }
    Ok(())
}

fn fill(menu: HMENU, config: &Config, update: Option<&str>, has_last: bool) -> Result<()> {
    let active = config.active_space();
    let default = config.default_browser_in(active);
    // SAFETY: valid menus and strings that outlive each call.
    unsafe {
        if let Some(version) = update {
            let label = HSTRING::from(tr_with("Update to {0}", &[&version]));
            AppendMenuW(menu, MF_STRING, UPDATE, &label)?;
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        }
        let again = if has_last { MF_STRING } else { MF_GRAYED };
        AppendMenuW(
            menu,
            again,
            AGAIN,
            &HSTRING::from(tr("Open last link somewhere else")),
        )?;
        AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        AppendMenuW(menu, MF_STRING, SETTINGS, &HSTRING::from(tr("Settings")))?;
        AppendMenuW(
            menu,
            check(config.paused),
            PAUSE,
            &HSTRING::from(tr("Pause routing")),
        )?;
        if !config.spaces.is_empty() {
            let submenu = CreatePopupMenu()?;
            let title = label(&tr_with("Space: {0}", &[&config.active_space().name]));
            AppendMenuW(menu, MF_POPUP, submenu.0 as usize, &title)?;
            fill_spaces(submenu, config)?;
        }
        let browsers = CreatePopupMenu()?;
        let title = match config.spaces.is_empty() {
            true => label(tr("Default browser")),
            false => label(&tr_with("Default browser in {0}", &[&active.name])),
        };
        AppendMenuW(menu, MF_POPUP, browsers.0 as usize, &title)?;
        for (i, key) in config.browsers.keys().enumerate() {
            let id = FIRST_BROWSER + i;
            AppendMenuW(
                browsers,
                check(key == default),
                id,
                &label(&config.label(key)),
            )?;
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        AppendMenuW(menu, MF_STRING, EXIT, &HSTRING::from(tr("Exit")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use betterlink_core::spaces::Space;

    #[test]
    fn has_the_colour_of_the_space_that_is_on() {
        let work = Space {
            id: "w".into(),
            name: "Work".into(),
            color: "blue".into(),
            ..Space::default()
        };
        let alone = Config::default();
        let both = Config {
            spaces: vec![work.clone()],
            space: "w".into(),
            ..Config::default()
        };
        let off = Config {
            paused: true,
            ..both.clone()
        };

        assert_eq!(look(&alone, false).0, "Betterlink");
        assert_eq!(look(&alone, false).1, alone.home.rgb(Theme::Dark));
        assert_eq!(
            look(&both, false),
            ("Betterlink (Work)".into(), work.rgb(Theme::Dark))
        );
        assert_eq!(look(&both, true).1, work.rgb(Theme::Light));
        assert_eq!(look(&off, false), ("Betterlink (paused)".into(), GREY));
    }
}
