//! Takes over what versions up to 0.13 left under the former name of the app.
//! Nothing else may use that name, except for the ProgID in `registry`.

use std::{fs, io, path::Path, time::Duration};

use windows_registry::CURRENT_USER;

use crate::{bridge, log, paths, registry::Registry};

const NAME: &str = "Gatekeeper";
pub(crate) const SHIM_EXE: &str = "gatekeeper-shim.exe";
const BRIDGE: &str = "app.gatekeeper.bridge";
const LOG: &str = "gatekeeper.log";
/// Window layout and cache of the settings window.
const SETTINGS_DIRS: [&str; 2] = ["app.gatekeeper.settings", "app.betterlink.settings"];
/// Programs that were just closed can hold a folder for a moment.
const ATTEMPTS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(100);

pub(crate) fn data_dir(roaming: &Path) -> std::path::PathBuf {
    roaming.join(NAME)
}

/// Give the folders their new names. Until that works, `paths::data_dir` goes on
/// with the one that is there.
pub fn move_data() {
    if paths::has_own_data_dir() {
        return;
    }
    let folder = |variable: &str| std::env::var_os(variable).map(std::path::PathBuf::from);
    if let Some(roaming) = folder("APPDATA") {
        let (from, to) = (data_dir(&roaming), roaming.join(paths::DATA_DIR));
        match move_folder(&from, &to) {
            Ok(true) => move_log(&to),
            Ok(false) => {}
            Err(e) => log::write(&format!("the data folder could not be renamed: {e}")),
        }
    }
    if let Some(local) = folder("LOCALAPPDATA") {
        let [from, to] = SETTINGS_DIRS.map(|name| local.join(name));
        if let Err(e) = move_folder(&from, &to) {
            log::write(&format!("the settings cache could not be renamed: {e}"));
        }
    }
}

/// Returns whether there was something to move. What is at `to` is never replaced.
fn move_folder(from: &Path, to: &Path) -> io::Result<bool> {
    let mut left = ATTEMPTS;
    loop {
        if !from.is_dir() {
            return Ok(false);
        }
        // Only works for an empty one, which would hide what is at `from`.
        let _ = fs::remove_dir(to);
        if to.exists() {
            return Ok(false);
        }
        left -= 1;
        match fs::rename(from, to) {
            Ok(()) => return Ok(true),
            Err(e) if left == 0 => return Err(e),
            Err(_) => std::thread::sleep(PAUSE),
        }
    }
}

fn move_log(folder: &Path) {
    let to = folder.join(paths::LOG_FILE);
    for (from, to) in [
        (folder.join(LOG), to.clone()),
        (folder.join(format!("{LOG}.1")), to.with_extension("log.1")),
    ] {
        if from.is_file() && !to.exists() {
            // An old log that stays behind does no harm.
            let _ = fs::rename(from, to);
        }
    }
}

/// Replace the entries of an earlier version by those for `daemon`.
pub fn move_entries(registry: &Registry, daemon: &Path) -> windows_registry::Result<()> {
    registry.rename_autostart(NAME, daemon)?;
    for key in bridge::host_keys(BRIDGE) {
        if CURRENT_USER.open(registry.path(&key)).is_ok() {
            registry.remove(&key)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_moves_once_and_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("old"), dir.path().join("new"));
        assert!(!move_folder(&from, &to).unwrap());
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        fs::write(from.join("config.json"), "{}").unwrap();
        fs::write(from.join(LOG), "x").unwrap();
        assert!(move_folder(&from, &to).unwrap());
        move_log(&to);
        assert!(!from.exists() && to.join("config.json").is_file());
        assert!(to.join(paths::LOG_FILE).is_file() && !to.join(LOG).exists());

        fs::create_dir(&from).unwrap();
        fs::write(from.join("config.json"), "other").unwrap();
        assert!(!move_folder(&from, &to).unwrap());
        assert_eq!(fs::read_to_string(to.join("config.json")).unwrap(), "{}");
    }

    #[test]
    fn entries_get_the_new_name() {
        let root = format!(r"Software\BetterlinkTest-former-{}", std::process::id());
        let registry = Registry::new(&root);
        let run = registry
            .create(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .unwrap();
        run.set_string(NAME, r#""C:\old.exe" --background"#)
            .unwrap();
        let approved = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
        let approved = registry.create(approved).unwrap();
        approved.set_u32(NAME, 3).unwrap();
        let host = bridge::host_keys(BRIDGE).next().unwrap();
        registry.create(&host).unwrap();

        move_entries(&registry, Path::new(r"C:\new.exe")).unwrap();
        move_entries(&registry, Path::new(r"C:\new.exe")).unwrap();
        assert_eq!(
            registry.autostart().unwrap(),
            r#""C:\new.exe" --background"#
        );
        assert!(run.get_string(NAME).is_err());
        // Whoever turned it off in the Task Manager wants it to stay off.
        assert_eq!(approved.get_u32("Betterlink").unwrap(), 3);
        assert!(CURRENT_USER.open(registry.path(&host)).is_err());
        CURRENT_USER.remove_tree(&root).unwrap();
    }
}
