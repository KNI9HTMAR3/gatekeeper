//! The hidden main window: tray events and messages from other threads.

use std::{
    cell::OnceCell,
    process::Command as Process,
    sync::{
        atomic::{AtomicIsize, Ordering},
        Arc,
    },
};

use gatekeeper_core::{config::Config, log, sys, update};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::Shell::NIN_BALLOONUSERCLICK,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
            PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer,
            TranslateMessage, MSG, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
            WM_ENDSESSION, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
            WS_OVERLAPPED,
        },
    },
};

use crate::{app::App, popup, tray, updates};

const WM_TRAY: u32 = WM_APP + 10;
const WM_SHOW_POPUP: u32 = WM_APP + 11;
const WM_CONFIG_CHANGED: u32 = WM_APP + 12;
const WM_UPDATE_CHECKED: u32 = WM_APP + 13;
const UPDATE_TIMER: usize = 1;
const SETTINGS_EXE: &str = "gatekeeper-settings.exe";

struct State {
    app: Arc<App>,
    /// Sent by Explorer after it restarted and forgot all tray icons.
    taskbar_created: u32,
}

thread_local! {
    static STATE: OnceCell<State> = const { OnceCell::new() };
}

/// Lets other threads reach the UI thread.
#[derive(Clone)]
pub struct Handle(Arc<AtomicIsize>);

impl Handle {
    fn new(window: HWND) -> Self {
        Self(Arc::new(AtomicIsize::new(window.0 as isize)))
    }

    fn post(&self, message: u32) -> Result<()> {
        let window = HWND(self.0.load(Ordering::Acquire) as *mut _);
        // SAFETY: posting is allowed from any thread.
        unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) }
    }

    /// Tell the UI that the inbox has a click. If this fails because the window
    /// is gone, shutting down takes care of the inbox.
    pub fn show_popup(&self) {
        if let Err(e) = self.post(WM_SHOW_POPUP) {
            log::write(&format!("popup not notified: {e}"));
        }
    }

    pub fn config_changed(&self) {
        if let Err(e) = self.post(WM_CONFIG_CHANGED) {
            log::write(&format!("UI not refreshed: {e}"));
        }
    }
}

/// Create the windows. Call `run` on the same thread afterwards.
pub fn create(app: Arc<App>) -> Result<Handle> {
    let class = w!("GatekeeperMain");
    // SAFETY: standard class and window creation with 'static names. A normal
    // window rather than a message-only one: those get no broadcasts.
    let (window, taskbar_created) = unsafe {
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Gatekeeper"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        (window, RegisterWindowMessageW(w!("TaskbarCreated")))
    };
    popup::create(app.clone())?;
    tray::add(window, WM_TRAY, app.active().config.paused);
    tell_news(window, &app);
    STATE.with(|s| {
        let _ = s.set(State {
            app,
            taskbar_created,
        });
    });
    wait_for_update_check(window, true);
    Ok(Handle::new(window))
}

/// Process messages until Exit.
pub fn run() {
    let mut message = MSG::default();
    // SAFETY: the standard message loop. GetMessage returns -1 on errors.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// (Re)start the timer after which `check_for_updates` runs.
fn wait_for_update_check(window: HWND, is_first: bool) {
    let delay = updates::delay(is_first).as_millis() as u32;
    // SAFETY: our own window, which handles WM_TIMER.
    if unsafe { SetTimer(Some(window), UPDATE_TIMER, delay, None) } == 0 {
        log::write("updates are not checked: no timer");
    }
}

fn check_for_updates(window: HWND, app: &App) {
    wait_for_update_check(window, false);
    // An automatic update would close the popup.
    if popup::is_open() || !updates::is_due(&app.active().config) {
        return;
    }
    let ui = Handle::new(window);
    std::thread::spawn(move || {
        match updates::check_in_own_process() {
            Ok(false) => {}
            Ok(true) => return,
            Err(e) => return log::write(&format!("updates not checked: {e}")),
        }
        if let Err(e) = ui.post(WM_UPDATE_CHECKED) {
            log::write(&format!("result of the update check not shown: {e}"));
        }
    });
}

fn tell_news(window: HWND, app: &App) {
    if let Some((title, text)) = updates::news(&app.active().config) {
        tray::notify(window, WM_TRAY, &title, &text);
    }
}

pub fn open_settings(shows_updates: bool) {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(SETTINGS_EXE)))
        .unwrap_or_else(|| SETTINGS_EXE.into());
    if let Err(e) = Process::new(exe)
        .args(shows_updates.then_some(update::SHOW_FLAG))
        .spawn()
    {
        log::write(&format!("settings not opened: {e}"));
        let text = format!("Settings could not be opened.\n\n{e}");
        std::thread::spawn(move || sys::alert(&text));
    }
}

fn change_config(app: &App, change: impl FnOnce(&Config) -> Config) {
    if let Err(e) = app.update(change) {
        log::write(&format!("config not saved: {e}"));
        let text = format!("The change could not be saved.\n\n{e}");
        std::thread::spawn(move || sys::alert(&text));
    }
}

fn tray_event(window: HWND, app: &App, event: u32) {
    match event {
        WM_LBUTTONUP => return open_settings(false),
        NIN_BALLOONUSERCLICK => return open_settings(true),
        WM_RBUTTONUP | WM_CONTEXTMENU => {}
        _ => return,
    }
    let active = app.active();
    let offered = updates::offered(&active.config);
    match tray::menu(window, &active.config, offered.as_deref()) {
        Some(tray::Command::Settings) => open_settings(false),
        Some(tray::Command::Update) => open_settings(true),
        Some(tray::Command::TogglePause) => change_config(app, |c| Config {
            paused: !c.paused,
            ..c.clone()
        }),
        Some(tray::Command::SetDefault(key)) => change_config(app, |c| Config {
            default_browser: key,
            ..c.clone()
        }),
        // SAFETY: our own window, on its own thread.
        Some(tray::Command::Exit) => unsafe {
            let _ = DestroyWindow(window);
        },
        None => return,
    }
    tray::update(window, WM_TRAY, app.active().config.paused);
}

fn dispatch(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, state: &State) -> bool {
    match message {
        WM_TRAY => tray_event(window, &state.app, lparam.0 as u32),
        WM_SHOW_POPUP => {
            while let Some(click) = state.app.inbox.pop() {
                popup::show(click);
            }
        }
        WM_TIMER if wparam.0 == UPDATE_TIMER => check_for_updates(window, &state.app),
        WM_UPDATE_CHECKED => tell_news(window, &state.app),
        WM_CONFIG_CHANGED => {
            popup::config_changed();
            tray::update(window, WM_TRAY, state.app.active().config.paused);
        }
        // Perhaps the taskbar went from dark to light, which needs another icon.
        WM_SETTINGCHANGE => tray::update(window, WM_TRAY, state.app.active().config.paused),
        WM_ENDSESSION if wparam.0 != 0 => state.app.shut_down(popup::take_all(), false),
        // SAFETY: our own window, on its own thread.
        WM_CLOSE => unsafe {
            let _ = DestroyWindow(window);
        },
        WM_DESTROY => {
            tray::remove(window);
            // SAFETY: no pointers.
            unsafe { PostQuitMessage(0) };
        }
        m if m == state.taskbar_created => {
            tray::add(window, WM_TRAY, state.app.active().config.paused);
        }
        _ => return false,
    }
    true
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let is_handled = STATE.with(|s| {
        s.get()
            .is_some_and(|state| dispatch(window, message, wparam, lparam, state))
    });
    if is_handled {
        return LRESULT(0);
    }
    // SAFETY: forwarding unchanged arguments.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
