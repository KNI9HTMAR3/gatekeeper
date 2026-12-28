//! Wakes up when the config file changes. Sleeps in the kernel otherwise.

use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use gatekeeper_core::log;
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        },
        System::Threading::{WaitForSingleObject, INFINITE},
    },
};

/// Editors save in several steps; wait for them to finish.
const SETTLE: Duration = Duration::from_millis(80);

struct Notification(HANDLE);

impl Notification {
    fn new(dir: &Path) -> Result<Self> {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: valid string; Drop releases the handle.
        unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir), false, filter).map(Self) }
    }

    fn wait(&self) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of `self`.
        unsafe {
            if WaitForSingleObject(self.0, INFINITE) != WAIT_OBJECT_0 {
                return Err(windows::core::Error::from_thread());
            }
            // Re-arm before looking at the file, so no later change is missed.
            FindNextChangeNotification(self.0)
        }
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        // SAFETY: created by FindFirstChangeNotificationW and closed only here.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

fn fingerprint(file: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Call `on_change` once now, to catch edits made before watching began, and
/// then whenever `file` changed. Blocks forever.
///
/// Windows can only watch whole folders, and this one also holds the log and
/// history. Reacting to those would loop: a failed reload writes to the log.
pub fn watch(file: &Path, mut on_change: impl FnMut()) {
    let Some(dir) = file.parent() else { return };
    let created = std::fs::create_dir_all(dir)
        .map_err(Into::into)
        .and_then(|()| Notification::new(dir));
    let notification = match created {
        Ok(n) => n,
        Err(e) => return log::write(&format!("config changes need a restart: {e}")),
    };
    let mut last = fingerprint(file);
    on_change();
    loop {
        if let Err(e) = notification.wait() {
            return log::write(&format!("config changes need a restart: {e}"));
        }
        std::thread::sleep(SETTLE);
        let now = fingerprint(file);
        if now != last {
            last = now;
            on_change();
        }
    }
}
