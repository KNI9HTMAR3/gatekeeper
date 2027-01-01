//! Locations of user data. `BETTERLINK_DATA_DIR` redirects everything, which
//! keeps development and test runs away from the live installation.

use std::path::PathBuf;

use crate::former;

pub const DATA_DIR_ENV: &str = "BETTERLINK_DATA_DIR";

pub(crate) const DATA_DIR: &str = "Betterlink";
pub(crate) const LOG_FILE: &str = "betterlink.log";

fn own_data_dir() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|d| !d.is_empty())
        .map(Into::into)
}

pub fn has_own_data_dir() -> bool {
    own_data_dir().is_some()
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = own_data_dir() {
        return dir;
    }
    let roaming = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let (dir, former) = (roaming.join(DATA_DIR), former::data_dir(&roaming));
    // Until it has been renamed, settings and history are still there.
    if !dir.exists() && former.is_dir() {
        return former;
    }
    dir
}

pub fn config_file() -> PathBuf {
    data_dir().join("config.json")
}

pub fn history_db() -> PathBuf {
    data_dir().join("history.db")
}

/// History written by the shim while the daemon was not running.
pub fn spool_file() -> PathBuf {
    data_dir().join("pending-history.jsonl")
}

/// The command that handled links before we were registered.
pub fn previous_handler() -> PathBuf {
    data_dir().join("previous-handler.txt")
}

pub fn log_file() -> PathBuf {
    data_dir().join(LOG_FILE)
}
