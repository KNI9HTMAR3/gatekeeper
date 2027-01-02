//! The hidden main window: tray events and messages from other threads.

use betterlink_core::i18n::{tr, tr_with};
use std::{
    cell::{OnceCell, RefCell},
    process::Command as Process,
    sync::{
        atomic::{AtomicIsize, Ordering},
        Arc,
    },
    time::Instant,
};

use betterlink_core::{
    config::{Config, RULE_FLAG},
    hotkey::{self, Hotkey, Purpose},
    log, sys, update,
};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::Shell::NIN_BALLOONUSERCLICK,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
            KillTimer, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
            SetTimer, TranslateMessage, MSG, PBT_APMRESUMEAUTOMATIC, WINDOW_EX_STYLE, WM_APP,
            WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONUP,
            WM_MOUSEMOVE, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMECHANGE,
            WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
        },
    },
};

use crate::{
    app::App,
    popup::{
        self,
        notice::{self, Choice},
    },
    tray, updates,
};

const WM_TRAY: u32 = WM_APP + 10;
const WM_SHOW_POPUP: u32 = WM_APP + 11;
const WM_CONFIG_CHANGED: u32 = WM_APP + 12;
const WM_UPDATE_CHECKED: u32 = WM_APP + 13;
const WM_SHOW_NOTICE: u32 = WM_APP + 14;
const UPDATE_TIMER: usize = 1;
/// Fires when another space may turn on by itself.
const SPACE_TIMER: usize = 2;
const SETTINGS_EXE: &str = "betterlink-settings.exe";

struct State {
    app: Arc<App>,
    /// Sent by Explorer after it restarted and forgot all tray icons.
    taskbar_created: u32,
}

thread_local! {
    static STATE: OnceCell<State> = const { OnceCell::new() };
    /// The keys as last registered, in the order of `Purpose::ALL`, and whether
    /// that worked.
    static KEYS: RefCell<[(String, bool); Purpose::ALL.len()]> =
        const { RefCell::new([(String::new(), true), (String::new(), true)]) };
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

    /// Tell the UI what a rule opened.
    pub fn show_notice(&self) {
        if let Err(e) = self.post(WM_SHOW_NOTICE) {
            log::write(&format!("notice not shown: {e}"));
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
    let class = w!("BetterlinkMain");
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
            w!("Betterlink"),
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
    tray::add(window, WM_TRAY, &app.active().config);
    use_keys(window, &app.active().config);
    wait_for_space(window, &app.active().config);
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

/// Another space can turn on by itself, which changes the icon. Links do not
/// depend on this: they look at the clock themselves.
fn wait_for_space(window: HWND, config: &Config) {
    let now = sys::local_moment();
    // SAFETY: our own window. Killing a timer that is not set does nothing.
    unsafe {
        let _ = KillTimer(Some(window), SPACE_TIMER);
        if let Some(minutes) = config.minutes_to_change(now) {
            let delay = u32::from(minutes) * 60_000;
            // Fires up to a minute late, but never before the time has come.
            SetTimer(Some(window), SPACE_TIMER, delay, None);
        }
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

/// Bring the keys in line with the settings. One that another program had is
/// tried again.
fn use_keys(window: HWND, config: &Config) {
    let known = KEYS.with_borrow(Clone::clone);
    let is_stale = |(purpose, (key, is_working)): &(Purpose, (String, bool))| {
        purpose.key_in(config) != key || !is_working
    };
    let stale: Vec<_> = Purpose::ALL
        .into_iter()
        .zip(known)
        .filter(is_stale)
        .collect();
    // All of them first, so that two keys can trade places.
    for (purpose, _) in &stale {
        hotkey::unregister(window, purpose.id());
    }
    for (purpose, (known, _)) in stale {
        let wanted = purpose.key_in(config);
        let result = match Hotkey::parse(wanted) {
            Some(key) => key.register(window, purpose.id()).map_err(|e| e.message()),
            None if wanted.is_empty() => Ok(()),
            None => Err("not a key that can be used".into()),
        };
        if let (Err(e), true) = (&result, known != wanted) {
            log::write(&format!("key for {purpose:?} not set: {e}"));
        }
        hotkey::report(window, purpose, result.is_ok());
        let state = (wanted.to_owned(), result.is_ok());
        KEYS.with_borrow_mut(|keys| {
            for (_, slot) in Purpose::ALL
                .iter()
                .zip(keys)
                .filter(|(p, _)| **p == purpose)
            {
                *slot = state.clone();
            }
        });
    }
}

/// The popup shows the new space, whether or not it is asking about a link.
fn next_space(window: HWND, app: &App) {
    change_config(app, |c| c.in_space(&c.next_space().id));
    refresh(window, app);
    if popup::is_open() {
        popup::space_changed();
    } else {
        popup::show((app.announcement(), Instant::now()));
    }
}

fn show_notice(app: &Arc<App>) {
    let links = app.clone();
    notice::show(app, move |choice, opened| match choice {
        Choice::Elsewhere => {
            let again = links.once_more(opened.request.clone());
            popup::show((again, Instant::now()));
        }
        Choice::EditRule => open_settings(Show::Rule(opened.rule.clone())),
        Choice::Close => {}
    });
}

fn open_copied(window: HWND, app: &App) {
    // Pressed twice, perhaps because it took a moment.
    if popup::is_open() {
        return;
    }
    let text = betterlink_core::clipboard::text(window).unwrap_or_else(|e| {
        log::write(&format!(
            "nothing to open on the clipboard: {}",
            e.message()
        ));
        String::new()
    });
    popup::show((app.copied(&text), Instant::now()));
}

fn tell_news(window: HWND, app: &App) {
    if let Some((title, text)) = updates::news(&app.active().config) {
        tray::notify(window, WM_TRAY, &title, &text);
    }
}

/// What the settings show first.
pub enum Show {
    Main,
    Updates,
    /// Id of a rule.
    Rule(String),
}

pub fn open_settings(show: Show) {
    let argument = match show {
        Show::Main => None,
        Show::Updates => Some(update::SHOW_FLAG.to_owned()),
        Show::Rule(id) => Some(format!("{RULE_FLAG}{id}")),
    };
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(SETTINGS_EXE)))
        .unwrap_or_else(|| SETTINGS_EXE.into());
    if let Err(e) = Process::new(exe).args(argument).spawn() {
        log::write(&format!("settings not opened: {e}"));
        let text = format!("{}\n\n{e}", tr("Settings could not be opened."));
        std::thread::spawn(move || sys::alert(&text));
    }
}

/// Show what the settings say now.
fn refresh(window: HWND, app: &App) {
    let config = &app.active().config;
    tray::update(window, WM_TRAY, config);
    use_keys(window, config);
    wait_for_space(window, config);
}

fn change_config(app: &App, change: impl FnOnce(&Config) -> Config) {
    if let Err(e) = app.update(change) {
        log::write(&format!("config not saved: {e}"));
        let text = tr_with("The change could not be saved: {0}", &[&e]);
        std::thread::spawn(move || sys::alert(&text));
    }
}

fn tray_event(window: HWND, app: &App, event: u32) {
    match event {
        WM_LBUTTONUP => return open_settings(Show::Main),
        NIN_BALLOONUSERCLICK => return open_settings(Show::Updates),
        WM_RBUTTONUP | WM_CONTEXTMENU => {}
        WM_MOUSEMOVE => return tray::hovered(window, WM_TRAY, &app.active().config),
        _ => return,
    }
    let active = app.active();
    let offered = updates::offered(&active.config);
    let picked = tray::menu(window, &active.config, offered.as_deref(), app.has_last());
    match picked {
        Some(tray::Command::Settings) => open_settings(Show::Main),
        Some(tray::Command::Update) => open_settings(Show::Updates),
        Some(tray::Command::Again) => {
            if let Some(link) = app.last_again() {
                popup::show((link, Instant::now()));
            }
            return;
        }
        Some(tray::Command::TogglePause) => change_config(app, |c| Config {
            paused: !c.paused,
            ..c.clone()
        }),
        Some(tray::Command::SetDefault(key)) => {
            change_config(app, |c| c.with_default_browser(&key, c.active_space()));
        }
        Some(tray::Command::SetSpace(space)) => change_config(app, |c| c.in_space(&space)),
        // SAFETY: our own window, on its own thread.
        Some(tray::Command::Exit) => unsafe {
            let _ = DestroyWindow(window);
        },
        None => return,
    }
    refresh(window, app);
}

fn dispatch(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, state: &State) -> bool {
    match message {
        WM_TRAY => tray_event(window, &state.app, lparam.0 as u32),
        WM_SHOW_POPUP => {
            while let Some(click) = state.app.inbox.pop() {
                popup::show(click);
            }
        }
        WM_SHOW_NOTICE => show_notice(&state.app),
        WM_HOTKEY if wparam.0 == Purpose::CopiedLink.id() as usize => {
            open_copied(window, &state.app);
        }
        WM_HOTKEY if wparam.0 == Purpose::NextSpace.id() as usize => {
            next_space(window, &state.app);
        }
        WM_TIMER if wparam.0 == SPACE_TIMER => refresh(window, &state.app),
        // Timers do not count sleep, nor changes of the clock.
        WM_TIMECHANGE => refresh(window, &state.app),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            refresh(window, &state.app);
        }
        WM_TIMER if wparam.0 == UPDATE_TIMER => check_for_updates(window, &state.app),
        WM_UPDATE_CHECKED => tell_news(window, &state.app),
        WM_CONFIG_CHANGED => {
            popup::config_changed();
            refresh(window, &state.app);
        }
        // Perhaps the taskbar went from dark to light, which needs another icon.
        WM_SETTINGCHANGE => tray::update(window, WM_TRAY, &state.app.active().config),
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
            tray::add(window, WM_TRAY, &state.app.active().config);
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
