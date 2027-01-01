//! One-shot commands for the setup, the scripts and updates. They report through the exit code
//! and the log, since this program has no console.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

use betterlink_core::{
    bridge, config, former,
    history::{Filter, History},
    log, paths,
    registry::{GivenBack, Registry},
    sys,
};
use windows::{
    core::{w, Owned, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WAIT_OBJECT_0, WPARAM},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
        UI::WindowsAndMessaging::{
            FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
        },
    },
};

use crate::updates;

const SHIM_EXE: &str = "betterlink-shim.exe";
/// Unregistered, but the program registered before could not be restored.
const EXIT_PREVIOUS_IS_GONE: u8 = 2;
const STOP_TIMEOUT_MS: u32 = 15_000;
const IMPORTED_MARKER: &str = "history-imported";
const MAX_PATH_LEN: usize = 32_768;

pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Run a maintenance command, or return `None` for a normal start.
pub fn run(args: impl Iterator<Item = OsString>) -> Option<ExitCode> {
    let args: Vec<OsString> = args.collect();
    let command = args.first()?.to_str()?;
    let result = match (command, args.get(1)) {
        ("--import", Some(folder)) => import(Path::new(folder)),
        ("--register", None) => register(),
        ("--unregister", None) => match unregister() {
            Ok(GivenBack::PreviousIsGone) => return Some(ExitCode::from(EXIT_PREVIOUS_IS_GONE)),
            other => other.map(|_| ()),
        },
        ("--stop", None) => stop(),
        (updates::CHECK_COMMAND, None) => match updates::check() {
            Ok(true) => return Some(ExitCode::from(updates::EXIT_INSTALLING)),
            other => other.map(|_| ()),
        },
        (updates::INSTALL_COMMAND, None) => updates::install(),
        _ => return None,
    };
    Some(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::write(&format!("{command} failed: {e}"));
            ExitCode::FAILURE
        }
    })
}

fn sibling(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

fn register() -> Outcome {
    let shim = sibling(SHIM_EXE)?;
    if !shim.is_file() {
        return Err(format!("{} is missing", shim.display()).into());
    }
    // The earlier version has just been stopped.
    former::move_data();
    Registry::default().take_over(&shim, &paths::previous_handler())?;
    let bridge = sibling(bridge::EXE)?;
    if bridge.is_file() {
        bridge::register(&Registry::default(), &bridge)?;
    }
    former::move_entries(&Registry::default(), &std::env::current_exe()?)?;
    Ok(())
}

fn unregister() -> Result<GivenBack, Box<dyn std::error::Error>> {
    bridge::unregister(&Registry::default(), &sibling(bridge::EXE)?)?;
    Ok(Registry::default().give_back(&paths::previous_handler())?)
}

/// Copy the Python app's data. Data that is already here is never replaced, and
/// the originals stay as they are.
fn import(folder: &Path) -> Outcome {
    let (old_config, new_config) = (folder.join("config.json"), paths::config_file());
    if old_config.is_file() && !new_config.exists() {
        // Refuse a broken file now instead of replacing it with defaults later.
        config::load(&old_config)?;
        fs::create_dir_all(paths::data_dir())?;
        fs::copy(&old_config, &new_config)?;
    }
    let old_history = folder.join("history.json");
    // Otherwise reinstalling would bring back a history the user has cleared.
    let marker = paths::data_dir().join(IMPORTED_MARKER);
    if old_history.is_file() && !marker.exists() {
        fs::create_dir_all(paths::data_dir())?;
        let mut history = History::open(&paths::history_db())?;
        if history.count(&Filter::default())? == 0 {
            let limit = config::load(&new_config).map_or(config::DEFAULT_HISTORY_LIMIT, |s| {
                s.config.history.max_entries
            });
            history.import_legacy(&fs::read_to_string(old_history)?, limit)?;
        }
        fs::write(marker, "")?;
    }
    Ok(())
}

/// Ask the daemon started from this same file to exit, and wait for it.
fn stop() -> Outcome {
    let own = std::env::current_exe()?;
    // Browsers keep it running, and start it again when they need it.
    sys::end_all(&own.with_file_name(bridge::EXE));
    let mut window = HWND::default();
    loop {
        // SAFETY: plain window enumeration with a 'static class name.
        window = match unsafe { FindWindowExW(None, Some(window), w!("BetterlinkMain"), None) } {
            Ok(next) if !next.is_invalid() => next,
            _ => return Ok(()),
        };
        let mut pid = 0;
        // SAFETY: valid out pointers and buffer; the handle is closed by `Owned`.
        let is_stopped = unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
            let process = Owned::new(OpenProcess(access, false, pid)?);
            let mut buffer = vec![0u16; MAX_PATH_LEN];
            let mut length = buffer.len() as u32;
            QueryFullProcessImageNameW(
                *process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )?;
            let path = String::from_utf16_lossy(&buffer[..length as usize]);
            if !path.eq_ignore_ascii_case(&own.to_string_lossy()) {
                continue;
            }
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            WaitForSingleObject(*process, STOP_TIMEOUT_MS) == WAIT_OBJECT_0
        };
        return if is_stopped {
            Ok(())
        } else {
            Err("the running daemon did not stop in time".into())
        };
    }
}
