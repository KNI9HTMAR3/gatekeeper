//! Per-user registration as a browser. Uses the same ProgID as the Python app
//! so Windows keeps us as the default when the command changes. It is the one thing
//! that keeps the former name of the app, and only shows up in the registry: with
//! another, everybody would have to choose Betterlink as the default again.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{command::SCHEME, former};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows_registry::{Key, Result, CURRENT_USER};

const SHIM_EXE: &str = "betterlink-shim.exe";
const DAEMON_EXE: &str = "betterlinkd.exe";
const APP_NAME: &str = "Betterlink";
/// Our entry among the programs that start with Windows.
const RUN_NAME: &str = "Betterlink";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const PROG_ID: &str = "Gatekeeper.Url";
/// Lets people start the shim as `betterlink` from the Run box, shortcuts and
/// `start`, without a change to the search path.
const COMMAND_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\betterlink.exe";
const DESCRIPTION: &str = "Link router for Windows";
const HTTPS_CHOICE: &str = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const ROOT_ENV: &str = "BETTERLINK_REGISTRY_ROOT";

/// What `Registry::give_back` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GivenBack {
    /// Another program had the registration, so nothing changed.
    WasNotOurs,
    Restored,
    /// Nothing had been registered before us.
    Removed,
    /// The earlier program no longer exists. Its command stays noted.
    PreviousIsGone,
}

/// Registry location. The root is `HKCU`, or a key below it for tests.
pub struct Registry {
    root: String,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new(&std::env::var(ROOT_ENV).unwrap_or_default())
    }
}

impl Registry {
    pub fn new(root: &str) -> Self {
        let root = match root.trim_matches('\\') {
            "" => String::new(),
            r => format!(r"{r}\"),
        };
        Self { root }
    }

    pub(crate) fn path(&self, sub: &str) -> String {
        format!("{}{sub}", self.root)
    }

    pub(crate) fn create(&self, sub: &str) -> Result<Key> {
        CURRENT_USER.create(self.path(sub))
    }

    fn class_key() -> String {
        format!(r"Software\Classes\{PROG_ID}")
    }

    fn client_key() -> String {
        format!(r"Software\Clients\StartMenuInternet\{PROG_ID}")
    }

    /// Command Windows runs for our ProgID, if registered.
    pub fn current_command(&self) -> Option<String> {
        let key = self.path(&format!(r"{}\shell\open\command", Self::class_key()));
        CURRENT_USER.open(key).ok()?.get_string("").ok()
    }

    /// Whether Windows opens https links with us. Newer Windows versions store
    /// the choice in a second place, which then takes precedence.
    pub fn is_default(&self) -> bool {
        [r"UserChoiceLatest\ProgId", "UserChoice"]
            .iter()
            .find_map(|sub| {
                let key = self.path(&format!(r"{HTTPS_CHOICE}\{sub}"));
                CURRENT_USER.open(key).ok()?.get_string("ProgId").ok()
            })
            .is_some_and(|id| id == PROG_ID)
    }

    pub fn register(&self, shim: &Path) -> Result<()> {
        self.set_handler(&command_for(shim), &format!("{},0", shim.display()))?;
        self.set_own_address(shim)
    }

    fn address_key() -> String {
        format!(r"Software\Classes\{SCHEME}")
    }

    /// For scripts and launchers. See `crate::command`.
    fn set_own_address(&self, shim: &Path) -> Result<()> {
        let address = Self::address_key();
        let key = self.create(&address)?;
        key.set_string("", "URL:Betterlink")?;
        key.set_string("URL Protocol", "")?;
        self.create(&format!(r"{address}\shell\open\command"))?
            .set_string("", command_for(shim))?;
        self.create(COMMAND_KEY)?
            .set_string("", shim.display().to_string())
    }

    fn remove_own_address(&self) -> Result<()> {
        self.remove_trees(&[Self::address_key(), COMMAND_KEY.to_owned()])
    }

    fn remove_trees(&self, keys: &[String]) -> Result<()> {
        for path in keys.iter().map(|key| self.path(key)) {
            if CURRENT_USER.open(&path).is_ok() {
                CURRENT_USER.remove_tree(&path)?;
            }
        }
        Ok(())
    }

    /// Register `shim`, first noting in `backup` which program had our entry, so
    /// that `give_back` can undo it.
    pub fn take_over(&self, shim: &Path, backup: &Path) -> io::Result<()> {
        // Another copy of the shim is not worth going back to.
        let previous = self.current_command().filter(|c| {
            program_of(c).is_some_and(|p| !is_shim(&p) && p.file_name() != shim.file_name())
        });
        if let Some(command) = previous {
            if let Some(folder) = backup.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(backup, command)?;
        }
        Ok(self.register(shim)?)
    }

    /// Undo `take_over`. Leaves the registration alone if it is not ours.
    pub fn give_back(&self, backup: &Path) -> io::Result<GivenBack> {
        if self.autostart().is_some_and(|c| c.contains(DAEMON_EXE)) {
            self.set_autostart(None)?;
        }
        let previous = match fs::read_to_string(backup) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let is_ours = self
            .current_command()
            .and_then(|c| program_of(&c))
            .is_some_and(|p| is_shim(&p));
        let result = match previous {
            _ if !is_ours => GivenBack::WasNotOurs,
            Some(command) if can_run(&command) => {
                self.restore(&command)?;
                self.remove_own_address()?;
                GivenBack::Restored
            }
            previous => {
                self.unregister()?;
                if previous.is_some() {
                    // Keep the note: it is the only record of that command.
                    return Ok(GivenBack::PreviousIsGone);
                }
                GivenBack::Removed
            }
        };
        match fs::remove_file(backup) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(result),
        }
    }

    /// Restore a previously saved command.
    pub fn restore(&self, command: &str) -> Result<()> {
        if let Some(program) = program_of(command) {
            self.create(&format!(r"{}\DefaultIcon", Self::class_key()))?
                .set_string("", format!("{},0", program.display()))?;
        }
        CURRENT_USER
            .create(self.path(&format!(r"{}\shell\open\command", Self::class_key())))?
            .set_string("", command)?;
        self.create(&format!(r"{}\shell\open\command", Self::client_key()))?
            .set_string("", command)?;
        self.notify();
        Ok(())
    }

    fn set_handler(&self, command: &str, icon: &str) -> Result<()> {
        let class = Self::class_key();
        let key = self.create(&class)?;
        key.set_string("", APP_NAME)?;
        key.set_string("FriendlyTypeName", APP_NAME)?;
        key.set_string("URL Protocol", "")?;
        self.create(&format!(r"{class}\DefaultIcon"))?
            .set_string("", icon)?;
        self.create(&format!(r"{class}\shell\open\command"))?
            .set_string("", command)?;

        let client = Self::client_key();
        self.create(&client)?.set_string("", APP_NAME)?;
        self.create(&format!(r"{client}\shell\open\command"))?
            .set_string("", command)?;
        let caps = self.create(&format!(r"{client}\Capabilities"))?;
        caps.set_string("ApplicationName", APP_NAME)?;
        caps.set_string("ApplicationDescription", DESCRIPTION)?;
        caps.set_string("ApplicationIcon", icon)?;
        caps.create("StartMenu")?
            .set_string("StartMenuInternet", PROG_ID)?;
        let urls = caps.create("URLAssociations")?;
        urls.set_string("http", PROG_ID)?;
        urls.set_string("https", PROG_ID)?;

        self.create(r"Software\RegisteredApplications")?
            .set_string(PROG_ID, format!(r"{client}\Capabilities"))?;
        self.notify();
        Ok(())
    }

    /// Remove everything `register` created. Missing keys are fine.
    pub fn unregister(&self) -> Result<()> {
        self.remove_trees(&[Self::class_key(), Self::client_key()])?;
        self.remove_own_address()?;
        self.remove_value(r"Software\RegisteredApplications", PROG_ID)?;
        self.set_autostart(None)?;
        self.notify();
        Ok(())
    }

    /// Start the daemon at sign-in, or stop doing so.
    pub fn set_autostart(&self, daemon: Option<&Path>) -> Result<()> {
        match daemon {
            Some(exe) => self
                .create(RUN_KEY)?
                .set_string(RUN_NAME, format!("\"{}\" --background", exe.display())),
            None => self.remove_value(RUN_KEY, RUN_NAME),
        }
    }

    /// Keep starting with Windows if the entry `former` did, and stay off if that
    /// was turned off in the Task Manager.
    pub(crate) fn rename_autostart(&self, former: &str, daemon: &Path) -> Result<()> {
        let run = self.create(RUN_KEY)?;
        if run.get_value(former).is_err() {
            return Ok(());
        }
        if let Ok(approved) = CURRENT_USER.open(self.path(APPROVED_KEY)) {
            if let Ok(state) = approved.get_value(former) {
                self.create(APPROVED_KEY)?.set_value(RUN_NAME, &state)?;
                self.remove_value(APPROVED_KEY, former)?;
            }
        }
        self.set_autostart(Some(daemon))?;
        self.remove_value(RUN_KEY, former)
    }

    pub fn autostart(&self) -> Option<String> {
        let key = CURRENT_USER.open(self.path(RUN_KEY)).ok()?;
        key.get_string(RUN_NAME).ok()
    }

    pub(crate) fn text(&self, sub: &str) -> Option<String> {
        let key = CURRENT_USER.open(self.path(sub)).ok()?;
        key.get_string("").ok()
    }

    pub(crate) fn remove(&self, sub: &str) -> Result<()> {
        CURRENT_USER.remove_tree(self.path(sub))
    }

    fn remove_value(&self, sub: &str, name: &str) -> Result<()> {
        let path = self.path(sub);
        let exists = CURRENT_USER
            .open(&path)
            .is_ok_and(|k| k.get_value(name).is_ok());
        if exists {
            self.create(sub)?.remove_value(name)?;
        }
        Ok(())
    }

    /// Tell Explorer to re-read associations; pointless for a test root.
    fn notify(&self) {
        if self.root.is_empty() {
            // SAFETY: this event takes no item pointers.
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
    }
}

/// Whether it is ours, from this or an earlier version.
fn is_shim(program: &Path) -> bool {
    program.file_name().is_some_and(|name| {
        [SHIM_EXE, former::SHIM_EXE]
            .iter()
            .any(|own| name.eq_ignore_ascii_case(own))
    })
}

/// Whether the program and any files named in the command still exist.
fn can_run(command: &str) -> bool {
    program_of(command).is_some_and(|p| p.is_file())
        && command
            .split('"')
            .map(Path::new)
            .filter(|part| part.is_absolute())
            .all(Path::exists)
}

/// The program a registered command starts.
fn program_of(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command.split_whitespace().next(),
    };
    program.filter(|p| !p.is_empty()).map(PathBuf::from)
}

pub fn command_for(shim: &Path) -> String {
    format!("\"{}\" \"%1\"", shim.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_restores_and_cleans_up() {
        let root = format!(r"Software\BetterlinkTest-{}", std::process::id());
        let reg = Registry::new(&root);
        assert!(reg.current_command().is_none() && !reg.is_default());
        for (sub, id, expected) in [
            ("UserChoice", PROG_ID, true),
            (r"UserChoiceLatest\ProgId", "ChromeHTML", false),
        ] {
            reg.create(&format!(r"{HTTPS_CHOICE}\{sub}"))
                .unwrap()
                .set_string("ProgId", id)
                .unwrap();
            assert_eq!(reg.is_default(), expected);
        }
        reg.unregister().unwrap();

        reg.register(Path::new(r"C:\A b\shim.exe")).unwrap();
        assert_eq!(reg.current_command().unwrap(), r#""C:\A b\shim.exe" "%1""#);
        let own = |key: &str| reg.text(key);
        assert_eq!(
            own(r"Software\Classes\betterlink\shell\open\command").unwrap(),
            r#""C:\A b\shim.exe" "%1""#
        );
        assert_eq!(own(COMMAND_KEY).unwrap(), r"C:\A b\shim.exe");
        let apps = CURRENT_USER
            .open(format!(r"{root}\Software\RegisteredApplications"))
            .unwrap();
        // Windows resolves this relative to HKCU, so it must not have the root.
        assert_eq!(
            apps.get_string(PROG_ID).unwrap(),
            r"Software\Clients\StartMenuInternet\Gatekeeper.Url\Capabilities"
        );
        apps.get_value("someone-else").unwrap_err();

        reg.set_autostart(Some(Path::new(r"C:\d.exe"))).unwrap();
        assert_eq!(reg.autostart().unwrap(), r#""C:\d.exe" --background"#);
        reg.restore("old \"%1\"").unwrap();
        assert_eq!(reg.current_command().unwrap(), "old \"%1\"");

        reg.unregister().unwrap();
        assert!(reg.current_command().is_none() && reg.autostart().is_none());
        let clients = CURRENT_USER.open(format!(r"{root}\{}", Registry::client_key()));
        assert!(clients.is_err());
        assert!(own(COMMAND_KEY).is_none() && own(r"Software\Classes\betterlink").is_none());
        CURRENT_USER.remove_tree(&root).unwrap();
    }

    #[test]
    fn taking_over_can_be_undone() {
        let reg = Registry::new(&format!(
            r"Software\BetterlinkTest-undo-{}",
            std::process::id()
        ));
        let folder = std::env::temp_dir().join(format!("gk-undo-{}", std::process::id()));
        let backup = folder.join("previous-handler.txt");
        let shim = Path::new(r"C:\new\betterlink-shim.exe");
        // This test program stands in for the one registered before.
        let old = format!(
            "\"{}\" \"router.py\" \"%1\"",
            std::env::current_exe().unwrap().display()
        );

        reg.restore(&old).unwrap();
        reg.take_over(shim, &backup).unwrap();
        assert_eq!(reg.current_command().unwrap(), command_for(shim));
        // Registering again, even from another folder, keeps the note.
        reg.take_over(Path::new(r"D:\betterlink-shim.exe"), &backup)
            .unwrap();
        assert_eq!(reg.give_back(&backup).unwrap(), GivenBack::Restored);
        assert_eq!(reg.current_command().unwrap(), old);
        assert!(reg.text(COMMAND_KEY).is_none());
        assert!(!backup.exists());

        // Never ours, or taken back by the other program since.
        for has_note in [false, true] {
            if has_note {
                fs::write(&backup, r#""C:\stale.exe" "%1""#).unwrap();
            }
            assert_eq!(reg.give_back(&backup).unwrap(), GivenBack::WasNotOurs);
            assert_eq!(reg.current_command().unwrap(), old);
        }

        reg.unregister().unwrap();
        reg.take_over(shim, &backup).unwrap();
        assert_eq!(reg.give_back(&backup).unwrap(), GivenBack::Removed);
        assert!(reg.current_command().is_none());

        // The program or the script it runs is gone, or cannot be told apart.
        let script_gone = old.replace("router.py", r"C:\gone\router.py");
        for previous in [
            r#""C:\gone.exe" "%1""#,
            &script_gone,
            r"C:\Program Files\x.exe %1",
        ] {
            reg.restore(previous).unwrap();
            reg.take_over(shim, &backup).unwrap();
            assert_eq!(reg.give_back(&backup).unwrap(), GivenBack::PreviousIsGone);
            assert!(reg.current_command().is_none());
            assert_eq!(fs::read_to_string(&backup).unwrap(), previous);
        }
        fs::remove_dir_all(folder).unwrap();
        CURRENT_USER
            .remove_tree(reg.root.trim_end_matches('\\'))
            .unwrap();
    }
}
