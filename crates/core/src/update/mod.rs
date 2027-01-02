//! Finds, downloads and starts newer versions.
//!
//! The address is fixed. A setup file only runs if it is signed with the key of
//! this project, for the version it is offered as.

pub(crate) mod http;
mod release;
mod signature;

use crate::i18n::tr;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use url::Url;
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

pub use release::{is_newer, Release};
use signature::PublicKey;

use crate::{config, paths};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Shows the settings window with its page about updates.
pub const SHOW_FLAG: &str = "--updates";

const LATEST: &str = "https://api.github.com/repos/KNI9HTMAR3/betterlink/releases/latest";
const REPOSITORY: &str = "https://github.com/KNI9HTMAR3/betterlink/";
/// Replaces the addresses above in a test run, which has its own data folder.
const TEST_SERVER_ENV: &str = "BETTERLINK_UPDATE_SERVER";
const TEST_KEY_ENV: &str = "BETTERLINK_UPDATE_KEY";
/// Written by `scripts/signing.mjs`. Installed copies only accept what is
/// signed with the private key that belongs to it.
const PUBLIC_KEY: &str = include_str!("public-key.txt");
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const MAX_ANSWER: usize = 2 * 1024 * 1024;
const MAX_SETUP: usize = 100 * 1024 * 1024;
const MAX_SIGNATURE: usize = 1024;
const ANSWER_TIME: Duration = Duration::from_secs(60);
const SETUP_TIME: Duration = Duration::from_secs(20 * 60);
const NOT_FOUND: u32 = 404;
const OK: u32 = 200;
const UNINSTALLER: &str = "unins000.exe";

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("{what}: {0}", what = tr("GitHub could not be reached"))]
    Offline(io::Error),
    #[error("{what}: {0}", what = tr("GitHub answered with an error"))]
    Status(u32),
    #[error("{what}: {0}", what = tr("The newest version cannot be used"))]
    Unusable(String),
    #[error("{}", tr("The downloaded file does not have a valid signature"))]
    NotSigned,
    #[error("{}", tr("There is no newer version"))]
    UpToDate,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Kept between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Seconds since 1970, or 0.
    pub checked_at: u64,
    pub latest: Option<Release>,
    /// Version the user was told about.
    pub announced: String,
    /// Version that was installed without asking, or could not be downloaded.
    /// If it is still not here, something is wrong and the user has to decide.
    pub tried: String,
    /// Version that ran last.
    pub running: String,
}

impl State {
    pub fn newer(&self) -> Option<&Release> {
        self.latest
            .as_ref()
            .filter(|r| is_newer(&r.version, CURRENT))
    }

    /// Whether automatic mode still has something to install.
    pub fn waits_for_setup(&self) -> bool {
        can_install() && self.newer().is_some_and(|r| r.version != self.tried)
    }

    /// Whether it is time to look again. A clock that was set back counts too.
    pub fn is_due(&self, now: u64) -> bool {
        now < self.checked_at || now - self.checked_at >= CHECK_INTERVAL_SECS
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn state_file() -> PathBuf {
    paths::data_dir().join("update.json")
}

/// Holds downloaded setup files.
fn folder() -> PathBuf {
    paths::data_dir().join("updates")
}

/// A missing or damaged file only means that nothing is known yet.
pub fn load() -> State {
    fs::read(state_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(change: impl FnOnce(State) -> State) -> io::Result<State> {
    let path = state_file();
    let _lock = config::lock_for(&path)?;
    let state = change(load());
    config::write_atomic(&path, &serde_json::to_vec_pretty(&state)?)?;
    Ok(state)
}

/// Where releases come from, and who signs them. A test run needs its own.
struct Source {
    key: PublicKey,
    latest: Url,
    repository: Url,
}

impl Source {
    fn new() -> Option<Self> {
        if !paths::has_own_data_dir() {
            return Some(Self {
                key: PublicKey::parse(PUBLIC_KEY)?,
                latest: Url::parse(LATEST).ok()?,
                repository: Url::parse(REPOSITORY).ok()?,
            });
        }
        let server = Url::parse(&std::env::var(TEST_SERVER_ENV).ok()?).ok()?;
        Some(Self {
            key: PublicKey::parse(&std::env::var(TEST_KEY_ENV).ok()?)?,
            latest: server.join("latest").ok()?,
            repository: server,
        })
    }

    /// The newest release, or `None` if there is none yet.
    fn newest(&self) -> Result<Option<Release>, UpdateError> {
        let answer =
            http::get(&self.latest, MAX_ANSWER, ANSWER_TIME).map_err(UpdateError::Offline)?;
        match answer.status {
            OK => Release::parse(&answer.body)
                .map(Some)
                .map_err(UpdateError::Unusable),
            NOT_FOUND => Ok(None),
            status => Err(UpdateError::Status(status)),
        }
    }

    fn fetch(&self, release: &Release, name: &str, limit: usize) -> Result<Vec<u8>, UpdateError> {
        let address = format!("releases/download/v{}/{name}", release.version);
        let address = self
            .repository
            .join(&address)
            .map_err(|e| UpdateError::Unusable(e.to_string()))?;
        let answer = http::get(&address, limit, SETUP_TIME).map_err(UpdateError::Offline)?;
        if answer.status != OK {
            return Err(UpdateError::Status(answer.status));
        }
        Ok(answer.body)
    }

    /// Get the setup file into `folder`, unless it is there already.
    fn download(&self, release: &Release, folder: &Path) -> Result<(), UpdateError> {
        if self.verify(release, folder).is_ok() {
            return Ok(());
        }
        let signature = self.fetch(release, &release.signature_name(), MAX_SIGNATURE)?;
        let setup = self.fetch(release, &release.setup_name(), MAX_SETUP)?;
        self.require_signed(release, &setup, &signature)?;
        fs::create_dir_all(folder)?;
        config::write_atomic(&folder.join(release.signature_name()), &signature)?;
        config::write_atomic(&folder.join(release.setup_name()), &setup)?;
        Ok(())
    }

    fn require_signed(
        &self,
        release: &Release,
        setup: &[u8],
        signature: &[u8],
    ) -> Result<(), UpdateError> {
        let signature = String::from_utf8_lossy(signature);
        if self.key.has_signed(&release.version, setup, &signature) {
            Ok(())
        } else {
            Err(UpdateError::NotSigned)
        }
    }

    /// The downloaded setup file, if it can be trusted. Nothing can change it
    /// while the returned handle is open.
    fn verify(&self, release: &Release, folder: &Path) -> Result<(PathBuf, File), UpdateError> {
        let path = folder.join(release.setup_name());
        let signature = fs::read(folder.join(release.signature_name()))?;
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(&path)?;
        let mut setup = Vec::new();
        file.read_to_end(&mut setup)?;
        self.require_signed(release, &setup, &signature)?;
        Ok((path, file))
    }
}

/// Whether this process may look for updates at all.
pub fn is_available() -> bool {
    Source::new().is_some()
}

/// Ask GitHub for the newest release and remember the answer.
pub fn check() -> Result<State, UpdateError> {
    let source = Source::new().ok_or(UpdateError::UpToDate)?;
    let latest = source.newest()?;
    let state = save(|s| State {
        checked_at: now(),
        latest,
        ..s
    })?;
    if state.newer().is_none() {
        remove_downloads();
    }
    Ok(state)
}

/// Setup files that are no longer needed.
fn remove_downloads() {
    if let Err(e) = fs::remove_dir_all(folder()) {
        if e.kind() != ErrorKind::NotFound {
            crate::log::write(&format!("old setup files not removed: {e}"));
        }
    }
}

pub fn download(release: &Release) -> Result<(), UpdateError> {
    let source = Source::new().ok_or(UpdateError::UpToDate)?;
    source.download(release, &folder())
}

/// Only a copy that the setup installed can be replaced by the setup.
pub fn can_install() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name(UNINSTALLER).is_file())
}

/// Start the downloaded setup, which stops and restarts the running programs.
/// Without `is_quiet` it shows its progress and opens the settings at the end.
pub fn start_setup(release: &Release, is_quiet: bool) -> Result<(), UpdateError> {
    let source = Source::new().ok_or(UpdateError::UpToDate)?;
    // Checked again right before it runs, and locked until it does.
    let (setup, _lock) = source.verify(release, &folder())?;
    let mode: &[&str] = if is_quiet {
        &["/VERYSILENT", "/SUPPRESSMSGBOXES"]
    } else {
        &["/SILENT", "/SHOWUPDATES=1"]
    };
    Command::new(setup)
        .args(["/SP-", "/NORESTART"])
        .args(mode)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "- New".into(),
        }
    }

    fn source(pages: Vec<(&'static str, u32, Vec<u8>)>) -> Source {
        let repository = http::tests::serve(pages);
        Source {
            key: PublicKey::parse(signature::tests::KEY).unwrap(),
            latest: repository.join("latest").unwrap(),
            repository,
        }
    }

    #[test]
    fn the_real_addresses_are_encrypted() {
        for address in [LATEST, REPOSITORY] {
            assert_eq!(Url::parse(address).unwrap().scheme(), "https");
        }
    }

    #[test]
    fn knows_what_is_newer_and_when_to_look() {
        let with = |version: &str| State {
            latest: Some(release(version)),
            ..State::default()
        };
        assert!(with("999.0.0").newer().is_some());
        assert!(with(CURRENT).newer().is_none() && State::default().newer().is_none());
        let checked = State {
            checked_at: 1_000_000,
            ..State::default()
        };
        assert!(!checked.is_due(1_000_000 + CHECK_INTERVAL_SECS - 1));
        assert!(checked.is_due(1_000_000 + CHECK_INTERVAL_SECS) && checked.is_due(5));
    }

    #[test]
    fn no_release_yet_is_not_an_error() {
        assert_eq!(source(vec![]).newest().unwrap(), None);
        let broken = source(vec![("/latest", 500, vec![])]);
        assert!(matches!(broken.newest(), Err(UpdateError::Status(500))));
        let page = source(vec![("/latest", 200, b"<html>".to_vec())]);
        assert!(matches!(page.newest(), Err(UpdateError::Unusable(_))));
    }

    #[test]
    fn keeps_only_a_signed_file() {
        const SETUP: &str = "/releases/download/v9.0.0/Betterlink-Setup-9.0.0.exe";
        const SIGNATURE: &str = "/releases/download/v9.0.0/Betterlink-Setup-9.0.0.exe.sig";
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("updates");
        let wanted = release("9.0.0");
        let signed = signature::tests::SIGNATURE.as_bytes().to_vec();

        for (setup, signature) in [
            (&b"something else"[..], signed.clone()),
            (&b"the setup"[..], b"no signature".to_vec()),
        ] {
            let forged = source(vec![
                (SETUP, 200, setup.to_vec()),
                (SIGNATURE, 200, signature),
            ]);
            let result = forged.download(&wanted, &folder);
            assert!(matches!(result, Err(UpdateError::NotSigned)));
            assert!(!folder.exists());
        }

        let honest = source(vec![
            (SETUP, 200, b"the setup".to_vec()),
            (SIGNATURE, 200, signed),
        ]);
        honest.download(&wanted, &folder).unwrap();
        let (path, lock) = honest.verify(&wanted, &folder).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"the setup");
        assert!(fs::write(&path, b"changed").is_err());
        drop(lock);

        // Not fetched again, but no longer trusted if someone changed it.
        let empty = source(vec![]);
        assert!(empty.download(&wanted, &folder).is_ok());
        fs::write(&path, b"changed").unwrap();
        assert!(matches!(
            empty.verify(&wanted, &folder),
            Err(UpdateError::NotSigned)
        ));
        assert!(empty.download(&wanted, &folder).is_err());
    }
}
