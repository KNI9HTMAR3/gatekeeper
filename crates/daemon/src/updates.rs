//! Looks for newer versions and installs them, each in a short-lived process of
//! its own. The daemon only decides when, so that it stays small.

use betterlink_core::i18n::{tr, tr_with};
use std::{
    io,
    os::windows::process::CommandExt,
    process::Command,
    time::{Duration, Instant},
};

use betterlink_core::{
    config::{self, Config, Updates},
    log, paths, sys, update,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::{maintenance::Outcome, popup};

pub const CHECK_COMMAND: &str = "--check-updates";
/// Used by the settings window, which has to close for it.
pub const INSTALL_COMMAND: &str = "--install-update";
/// Signing in is busy enough already.
const FIRST_LOOK: Duration = Duration::from_secs(90);
const NEXT_LOOK: Duration = Duration::from_secs(60 * 60);
const TEST_LOOK: Duration = Duration::from_millis(300);
/// The check has started a setup.
pub const EXIT_INSTALLING: u8 = 3;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(100);

/// Until the first and between later looks at whether a check is due.
pub fn delay(is_first: bool) -> Duration {
    match (paths::has_own_data_dir(), is_first) {
        (true, true) => TEST_LOOK,
        (false, true) => FIRST_LOOK,
        (_, false) => NEXT_LOOK,
    }
}

pub fn is_due(config: &Config) -> bool {
    if config.updates == Updates::Off || !update::is_available() {
        return false;
    }
    let state = update::load();
    // An installation that had to wait does not wait for another day.
    state.is_due(update::now()) || config.updates == Updates::Auto && state.waits_for_setup()
}

/// Run the check and wait for it. Not on the UI thread. Returns whether a setup
/// is running now, which will soon stop this process.
pub fn check_in_own_process() -> io::Result<bool> {
    let status = Command::new(std::env::current_exe()?)
        .arg(CHECK_COMMAND)
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()?;
    Ok(status.code() == Some(EXIT_INSTALLING.into()))
}

/// A title and a text the user should see, at most once per version.
pub fn news(config: &Config) -> Option<(String, String)> {
    let state = update::load();
    if state.running != update::CURRENT {
        let is_updated = update::is_newer(update::CURRENT, &state.running);
        remember(|s| update::State {
            running: update::CURRENT.into(),
            ..s
        });
        if is_updated && config.updates == Updates::Auto {
            let title = tr_with("Betterlink was updated to {0}", &[&update::CURRENT]);
            return Some((title, tr("Click to see what is new.").into()));
        }
    }
    let version = state.newer()?.version.clone();
    let installs_itself = config.updates == Updates::Auto && state.waits_for_setup();
    if config.updates == Updates::Off || installs_itself || state.announced == version {
        return None;
    }
    let title = tr_with("Betterlink {0} is available", &[&version]);
    remember(|s| update::State {
        announced: version,
        ..s
    });
    Some((title, tr("Click to see what is new and to update.").into()))
}

/// The version the tray menu offers.
pub fn offered(config: &Config) -> Option<String> {
    let state = update::load();
    let version = state.newer()?.version.clone();
    (config.updates != Updates::Off).then_some(version)
}

fn remember(change: impl FnOnce(update::State) -> update::State) {
    if let Err(e) = update::save(change) {
        log::write(&format!("update state not saved: {e}"));
    }
}

/// The check itself, and in automatic mode the installation. Returns whether
/// that was started.
pub fn check() -> Result<bool, Box<dyn std::error::Error>> {
    let mode = match config::load(&paths::config_file()) {
        Ok(snapshot) => snapshot.config.updates,
        Err(config::ConfigError::Missing) => Updates::default(),
        Err(e) => return Err(e.into()),
    };
    if mode == Updates::Off {
        return Ok(false);
    }
    let is_auto = mode == Updates::Auto && update::can_install();
    // The setup would refuse. Nothing is noted, so it is tried again soon.
    if is_auto && sys::is_settings_open() {
        return Ok(false);
    }
    let state = update::check()?;
    let Some(release) = state.newer().filter(|_| is_auto && state.waits_for_setup()) else {
        return Ok(false);
    };
    let give_up = || {
        remember(|s| update::State {
            tried: release.version.clone(),
            ..s
        })
    };
    if let Err(e) = update::download(release) {
        // Being offline passes. Anything else is for the user to know.
        if !matches!(e, update::UpdateError::Offline(_)) {
            give_up();
        }
        return Err(e.into());
    }
    // Either may have opened meanwhile. The setup would close the popup.
    if sys::is_settings_open() || popup::is_shown_by_any() {
        return Ok(false);
    }
    // Noted first: a setup that fails must not come back every day.
    give_up();
    log::write(&format!("updating to {}", release.version));
    update::start_setup(release, true)?;
    Ok(true)
}

/// Install what the settings window has downloaded, once that has closed.
pub fn install() -> Outcome {
    let result = install_downloaded();
    if let Err(e) = &result {
        sys::alert(&format!(
            "{}\n\n{e}",
            tr("The update could not be installed.")
        ));
    }
    result
}

fn install_downloaded() -> Outcome {
    let deadline = Instant::now() + CLOSE_TIMEOUT;
    while sys::is_settings_open() {
        if Instant::now() > deadline {
            return Err(tr("The settings window is still open").into());
        }
        std::thread::sleep(POLL);
    }
    let state = update::load();
    let release = state.newer().ok_or(update::UpdateError::UpToDate)?;
    Ok(update::start_setup(release, false)?)
}
