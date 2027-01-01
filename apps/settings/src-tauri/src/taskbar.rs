//! Buttons below the preview of the window that the taskbar shows.
//!
//! The page draws them and decides what they do. Windows takes them once it has
//! made the taskbar button, and can only hide them again afterwards.

use std::{cell::RefCell, mem};

use base64::{engine::general_purpose::STANDARD, Engine};
use betterlink_core::{
    icon::{self, Pixels},
    log,
};
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::{
    core::{w, Owned, Result},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_ENABLED,
                THBF_HIDDEN, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
            },
            WindowsAndMessaging::{RegisterWindowMessageW, HICON, WM_COMMAND},
        },
    },
};

/// As many as Windows has room for.
pub const MAX_BUTTONS: usize = 7;
/// Far above what any screen needs.
const MAX_SIDE: u32 = 256;
const CLICKED: &str = "taskbar-button";
const SUBCLASS_ID: usize = 1;

#[derive(Debug, Clone, Deserialize)]
pub struct Button {
    /// Sent back when it is clicked.
    id: String,
    tip: String,
    /// Width and height of the icon.
    side: u32,
    /// Its pixels as RGBA, in Base64.
    pixels: String,
}

struct Bar {
    app: AppHandle,
    window: HWND,
    /// Message that says the taskbar button is there, also after Explorer restarts.
    created: u32,
    list: Option<ITaskbarList3>,
    buttons: Vec<Button>,
    /// Those that the taskbar shows now.
    icons: Vec<Owned<HICON>>,
}

thread_local! {
    /// On the thread of the window.
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

/// Call on the thread of the window, before it shows.
pub fn watch(window: &WebviewWindow) -> tauri::Result<()> {
    let handle = HWND(window.hwnd()?.0);
    // SAFETY: a constant string, and a window of this thread. The procedure has
    // no data of its own.
    let (created, is_set) = unsafe {
        let created = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
        (
            created,
            SetWindowSubclass(handle, Some(procedure), SUBCLASS_ID, 0),
        )
    };
    if !is_set.as_bool() {
        log::write("no buttons in the taskbar: the window cannot be watched");
        return Ok(());
    }
    let app = window.app_handle().clone();
    BAR.set(Some(Bar {
        app,
        window: handle,
        created,
        list: None,
        buttons: Vec::new(),
        icons: Vec::new(),
    }));
    Ok(())
}

/// Replace the buttons. Call on the thread of the window.
pub fn set(buttons: Vec<Button>) {
    BAR.with_borrow_mut(|bar| {
        if let Some(bar) = bar {
            bar.buttons = buttons.into_iter().take(MAX_BUTTONS).collect();
        }
    });
    show(false);
}

fn decode(button: &Button) -> Option<Owned<HICON>> {
    if button.side > MAX_SIDE {
        return None;
    }
    icon::from_pixels(&Pixels {
        width: button.side,
        height: button.side,
        rgba: STANDARD.decode(&button.pixels).ok()?,
    })
}

/// What Windows gets: always the same number, with those not needed hidden.
fn entries(buttons: &[Button], icons: &[Owned<HICON>]) -> Vec<THUMBBUTTON> {
    (0..MAX_BUTTONS)
        .map(|i| {
            let mut entry = THUMBBUTTON {
                dwMask: THB_FLAGS,
                iId: i as u32,
                dwFlags: THBF_HIDDEN,
                ..Default::default()
            };
            if let (Some(button), Some(icon)) = (buttons.get(i), icons.get(i)) {
                entry.dwMask = THB_FLAGS | THB_ICON | THB_TOOLTIP;
                entry.dwFlags = THBF_ENABLED;
                entry.hIcon = **icon;
                let room = entry.szTip.len() - 1;
                for (to, from) in entry.szTip[..room]
                    .iter_mut()
                    .zip(button.tip.encode_utf16())
                {
                    *to = from;
                }
            }
            entry
        })
        .collect()
}

/// Nothing stays borrowed while Windows is called, which can send messages back.
fn show(is_new: bool) {
    let Some((window, known, buttons)) = BAR.with_borrow(|bar| {
        let bar = bar.as_ref()?;
        Some((bar.window, bar.list.clone(), bar.buttons.clone()))
    }) else {
        return;
    };
    if known.is_none() && !is_new {
        return; // The taskbar button is not there yet.
    }
    let Some(icons) = buttons.iter().map(decode).collect::<Option<Vec<_>>>() else {
        return log::write("no buttons in the taskbar: an icon is damaged");
    };
    match send(
        window,
        known.filter(|_| !is_new),
        &entries(&buttons, &icons),
    ) {
        Ok(list) => {
            // The previous icons go once the new ones are in place.
            let previous = BAR.with_borrow_mut(|bar| {
                bar.as_mut().map(|bar| {
                    bar.list = Some(list);
                    mem::replace(&mut bar.icons, icons)
                })
            });
            drop(previous);
        }
        Err(e) => log::write(&format!("no buttons in the taskbar: {e}")),
    }
}

fn send(window: HWND, known: Option<ITaskbarList3>, all: &[THUMBBUTTON]) -> Result<ITaskbarList3> {
    // SAFETY: COM is set up on this thread for the web view, and the window and
    // the entries with their icons live until after the calls.
    unsafe {
        if let Some(list) = known {
            list.ThumbBarUpdateButtons(window, all)?;
            return Ok(list);
        }
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        list.HrInit()?;
        list.ThumbBarAddButtons(window, all)?;
        Ok(list)
    }
}

/// The button a message is about, if it is a click on one.
fn clicked(message: u32, wparam: WPARAM) -> Option<usize> {
    let (id, event) = (wparam.0 & 0xffff, wparam.0 >> 16 & 0xffff);
    (message == WM_COMMAND && event == THBN_CLICKED as usize).then_some(id)
}

/// SAFETY: only for `SetWindowSubclass`, which passes valid messages.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let index = clicked(message, wparam);
    // Messages can arrive while the state is being changed. Those are not ours.
    let (is_created, pressed) = BAR.with(|bar| {
        let bar = bar.try_borrow().ok();
        let Some(bar) = bar.as_ref().and_then(|b| b.as_ref()) else {
            return (false, None);
        };
        let pressed = index
            .and_then(|i| bar.buttons.get(i))
            .map(|b| (bar.app.clone(), b.id.clone()));
        (message == bar.created, pressed)
    });
    if is_created {
        show(true);
    }
    if let Some((app, id)) = pressed {
        if let Err(e) = app.emit(CLICKED, id) {
            log::write(&format!("a click in the taskbar was lost: {e}"));
        }
        return LRESULT(0);
    }
    // SAFETY: passes on what came in.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn button(side: u32, bytes: usize) -> Button {
        Button {
            id: "power".into(),
            tip: "x".repeat(300),
            side,
            pixels: STANDARD.encode(vec![u8::MAX; bytes]),
        }
    }

    #[test]
    fn hides_what_is_not_needed_and_cuts_long_tips() {
        let buttons = [button(2, 16)];
        let icons = [decode(&buttons[0]).unwrap()];
        let all = entries(&buttons, &icons);
        assert_eq!(all.len(), MAX_BUTTONS);
        let (tip, first, second) = (all[0].szTip, all[0].dwFlags, all[1].dwFlags);
        assert_eq!((first, second), (THBF_ENABLED, THBF_HIDDEN));
        assert_eq!((tip[258], tip[259]), (u16::from(b'x'), 0));
    }

    #[test]
    fn refuses_damaged_icons() {
        assert!(decode(&button(2, 15)).is_none());
        assert!(decode(&button(MAX_SIDE + 1, 16)).is_none());
        let broken = Button {
            pixels: "?".into(),
            ..button(2, 16)
        };
        assert!(decode(&broken).is_none());
    }

    #[test]
    fn knows_clicks_from_other_commands() {
        let click = (THBN_CLICKED as usize) << 16 | 3;
        assert_eq!(clicked(WM_COMMAND, WPARAM(click)), Some(3));
        assert_eq!(clicked(WM_COMMAND, WPARAM(3)), None);
        assert_eq!(clicked(WM_COMMAND + 1, WPARAM(click)), None);
    }
}
