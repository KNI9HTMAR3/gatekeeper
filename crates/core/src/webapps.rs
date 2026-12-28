//! Web apps installed from Chrome, Edge and other Chromium browsers, which open
//! in a window of their own. They are started through their browser.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;
use url::Url;

use crate::{
    config::LinkApp,
    detect::{self, Folders, Install},
    sys::sha256,
    transfer, weburl,
};

const APP_ID: &str = "--app-id=";
const PROFILE: &str = "--profile-directory=";
const USER_DATA: &str = "--user-data-dir=";
/// Opens a link inside the app. Without it, the app shows its start page.
const OPEN_LINK: &str = "--app-launch-url-for-shortcuts-menu-item=";
const ID_LENGTH: usize = 32;
/// Real ones have one or two megabytes.
const MAX_PREFERENCES: u64 = 64 * 1024 * 1024;

/// An installed web app.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: String,
    /// Key of the browser profile it belongs to.
    pub browser: String,
    /// Such as `Chrome – Work`.
    pub browser_name: String,
    pub app: LinkApp,
}

/// What the arguments of a web app say about it.
struct WebApp<'a> {
    id: &'a str,
    profile: &'a str,
    user_data: Option<&'a str>,
}

impl<'a> WebApp<'a> {
    fn of(app: &'a LinkApp) -> Option<Self> {
        let value = |name| app.args.iter().find_map(|a| a.strip_prefix(name));
        let id = value(APP_ID).filter(|id| is_id(id))?;
        let is_folder = |p: &&str| Path::new(p).file_name() == Some(OsStr::new(p));
        Some(Self {
            id,
            profile: value(PROFILE).filter(is_folder)?,
            user_data: value(USER_DATA),
        })
    }

    /// The browser's folder with all profiles, if it is known.
    fn user_data(&self, app: &LinkApp, folders: &Folders) -> Option<PathBuf> {
        if let Some(dir) = self.user_data {
            return transfer::is_on_a_drive(dir).then(|| dir.into());
        }
        detect::user_data_of(&app.command, folders)
    }
}

fn is_id(text: &str) -> bool {
    text.len() == ID_LENGTH && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

fn apps_folder(user_data: &Path, profile: &str) -> PathBuf {
    user_data.join(profile).join("Web Applications")
}

/// The browser keeps this for as long as the app is installed.
fn is_installed(folder: &Path, id: &str) -> bool {
    folder.join("Manifest Resources").join(id).is_dir()
}

pub fn is_web_app(app: &LinkApp) -> bool {
    app.args.iter().any(|a| a.starts_with(APP_ID))
}

/// The argument that opens `url`, if this is a web app.
pub fn link_argument(app: &LinkApp, url: &str) -> Option<String> {
    is_web_app(app).then(|| format!("{OPEN_LINK}{url}"))
}

/// Whether this is a web app that was removed. Its browser would then ignore
/// the link without a word.
pub fn is_gone(app: &LinkApp) -> bool {
    is_gone_in(app, &Folders::from_env())
}

fn is_gone_in(app: &LinkApp, folders: &Folders) -> bool {
    let Some(web) = WebApp::of(app) else {
        return false;
    };
    web.user_data(app, folders)
        .filter(|dir| dir.is_dir())
        .is_some_and(|dir| !is_installed(&apps_folder(&dir, web.profile), web.id))
}

/// The web app's own icon, as its browser's icon would say little.
pub fn icon_file(app: &LinkApp) -> Option<PathBuf> {
    icon_file_in(app, &Folders::from_env())
}

fn icon_file_in(app: &LinkApp, folders: &Folders) -> Option<PathBuf> {
    let web = WebApp::of(app)?;
    let folder = apps_folder(&web.user_data(app, folders)?, web.profile);
    icon_in(&folder.join(format!("_crx_{}", web.id)))
}

fn icon_in(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|f| f.path())
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ico")))
}

pub fn detect() -> Vec<Found> {
    detect_in(&Folders::from_env())
}

fn detect_in(folders: &Folders) -> Vec<Found> {
    detect::chromium_installs(folders)
        .iter()
        .flat_map(|install| {
            let profiles = install.profiles.iter();
            profiles.flat_map(|(folder, name)| in_profile(install, folder, name))
        })
        .collect()
}

fn in_profile(install: &Install, profile: &str, profile_name: &str) -> Vec<Found> {
    let folder = apps_folder(&install.user_data, profile);
    let Ok(entries) = fs::read_dir(&folder) else {
        return Vec::new();
    };
    // Only apps with a shortcut have a folder with an icon named after them.
    // The others came with the browser.
    let mut named: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.strip_prefix("_crx_")?.to_owned();
            let name = icon_in(&e.path())?.file_stem()?.to_str()?.trim().to_owned();
            (is_id(&id) && is_installed(&folder, &id) && !name.is_empty()).then_some((name, id))
        })
        .collect();
    if named.is_empty() {
        return Vec::new();
    }
    named.sort();
    let addresses = addresses_in(&install.user_data.join(profile).join("Preferences"));
    named
        .into_iter()
        .map(|(name, id)| {
            let address = addresses.iter().find(|a| id_of(a).as_ref() == Some(&id));
            Found {
                browser: detect::profile_key(install.key, profile),
                browser_name: format!("{} – {profile_name}", install.name),
                app: LinkApp {
                    name,
                    sites: address.map(|a| sites_of(a)).unwrap_or_default(),
                    command: install.exe.to_string_lossy().into_owned(),
                    args: vec![format!("{PROFILE}{profile}"), format!("{APP_ID}{id}")],
                    ..LinkApp::default()
                },
                id,
            }
        })
        .collect()
}

/// Every address in the profile's settings. Those of its web apps are among
/// them, and `id_of` tells which ones they are.
fn addresses_in(preferences: &Path) -> Vec<String> {
    let is_sane = fs::metadata(preferences).is_ok_and(|m| m.len() <= MAX_PREFERENCES);
    let value: Option<Value> = is_sane
        .then(|| fs::read(preferences).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let mut out = Vec::new();
    if let Some(value) = value {
        collect_addresses(&value, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

fn collect_addresses(value: &Value, out: &mut Vec<String>) {
    let mut add = |text: &String| {
        if text.starts_with("https://") {
            out.push(text.clone());
        }
    };
    match value {
        Value::String(text) => add(text),
        Value::Array(items) => items.iter().for_each(|v| collect_addresses(v, out)),
        Value::Object(map) => {
            map.keys().for_each(add);
            map.values().for_each(|v| collect_addresses(v, out));
        }
        _ => {}
    }
}

/// Chromium's id of the web app with this address: a hash written with a to p.
fn id_of(address: &str) -> Option<String> {
    let hash = sha256(&sha256(address.as_bytes())?)?;
    let letters = hash
        .iter()
        .take(ID_LENGTH / 2)
        .flat_map(|b| [b >> 4, b & 15]);
    Some(letters.map(|n| char::from(b'a' + n)).collect())
}

/// Hosts that several apps share, each in its own folder.
const SHARED_HOSTS: [&str; 2] = ["google.com", "docs.google.com"];

fn sites_of(address: &str) -> Vec<String> {
    let Some(host) = weburl::host(address) else {
        return Vec::new();
    };
    let site = host.strip_prefix("www.").unwrap_or(&host);
    if SHARED_HOSTS.contains(&site) {
        let path = Url::parse(address).ok();
        let folder = path.as_ref().and_then(|u| u.path_segments()?.next());
        let folder = folder.filter(|f| !f.is_empty());
        return vec![folder.map_or_else(|| site.to_owned(), |f| format!("{site}/{f}"))];
    }
    // What YouTube's own "Share" button gives out.
    let short = (site == "youtube.com").then(|| "youtu.be".to_owned());
    std::iter::once(site.to_owned()).chain(short).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOUTUBE: &str = "agimnkijcaahngcdmfeangaknmldooml";
    const OTHER: &str = "abcdefghijklmnopabcdefghijklmnop";

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    struct Chrome {
        _dir: tempfile::TempDir,
        folders: Folders,
        profile: PathBuf,
    }

    impl Chrome {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let folders = Folders {
                local: dir.path().join("local"),
                programs: dir.path().join("pf"),
                ..Folders::default()
            };
            let exe = r"Google\Chrome\Application\chrome.exe";
            put(folders.programs.join(exe), "");
            let data = folders.local.join(r"Google\Chrome\User Data");
            let state = r#"{"profile":{"info_cache":{"Profile 2":{"name":"Work"}}}}"#;
            put(data.join("Local State"), state);
            let profile = data.join("Profile 2");
            fs::create_dir_all(&profile).unwrap();
            Self {
                _dir: dir,
                folders,
                profile,
            }
        }

        fn install(&self, id: &str, name: &str) {
            let apps = self.profile.join("Web Applications");
            fs::create_dir_all(apps.join("Manifest Resources").join(id)).unwrap();
            put(
                apps.join(format!("_crx_{id}"))
                    .join(format!("{name}.ico.md5")),
                "",
            );
            put(
                apps.join(format!("_crx_{id}")).join(format!("{name}.ico")),
                "",
            );
        }

        fn remove(&self, id: &str) {
            let resources = self.profile.join(r"Web Applications\Manifest Resources");
            fs::remove_dir(resources.join(id)).unwrap();
        }

        fn preferences(&self, text: &str) {
            put(self.profile.join("Preferences"), text);
        }

        fn found(&self) -> Vec<Found> {
            detect_in(&self.folders)
        }
    }

    #[test]
    fn ids_are_those_of_chromium() {
        let id = id_of("https://www.youtube.com/?feature=ytca");
        assert_eq!(id.as_deref(), Some(YOUTUBE));
    }

    #[test]
    fn finds_apps_with_their_site_and_profile() {
        let chrome = Chrome::new();
        chrome.install(YOUTUBE, "YouTube");
        chrome.preferences(
            r#"{"a":[{"https://x.test/":1}],"web_apps":{"daily_metrics":{"https://www.youtube.com/?feature=ytca":{}}}}"#,
        );
        let found = chrome.found();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].browser, "chrome_profile_2");
        assert_eq!(found[0].browser_name, "Chrome – Work");
        let app = &found[0].app;
        assert_eq!(app.name, "YouTube");
        assert_eq!(app.sites, ["youtube.com", "youtu.be"]);
        assert!(app.command.ends_with("chrome.exe"));
        let id = format!("--app-id={YOUTUBE}");
        assert_eq!(app.args, ["--profile-directory=Profile 2", &id]);
        assert!(!app.always);
        let icon = icon_file_in(app, &chrome.folders).unwrap();
        assert!(icon.ends_with(format!(r"_crx_{YOUTUBE}\YouTube.ico")));
    }

    #[test]
    fn apps_without_a_known_address_are_still_found() {
        let chrome = Chrome::new();
        chrome.install(OTHER, "Notes");
        for preferences in ["{broken", r#"{"a":"https://notes.test/"}"#] {
            chrome.preferences(preferences);
            let found = chrome.found();
            assert_eq!(found[0].app.name, "Notes");
            assert!(found[0].app.sites.is_empty());
        }
    }

    #[test]
    fn apps_on_a_shared_host_get_only_their_part() {
        for (address, site) in [
            ("https://www.google.com/maps?force=pwa", "google.com/maps"),
            (
                "https://docs.google.com/document/?usp=x",
                "docs.google.com/document",
            ),
            ("https://www.google.com/", "google.com"),
            ("https://www.linkedin.com/feed/", "linkedin.com"),
            (
                "https://calendar.google.com/calendar/r",
                "calendar.google.com",
            ),
        ] {
            assert_eq!(sites_of(address), [site]);
        }
    }

    #[test]
    fn leftovers_and_built_in_apps_are_not_offered() {
        let chrome = Chrome::new();
        chrome.install(YOUTUBE, "YouTube");
        chrome.remove(YOUTUBE);
        let apps = chrome.profile.join("Web Applications");
        fs::create_dir_all(apps.join("Manifest Resources").join(OTHER)).unwrap();
        put(apps.join(r"_crx_short\X.ico"), "");
        assert!(chrome.found().is_empty());
    }

    #[test]
    fn a_removed_app_is_noticed() {
        let chrome = Chrome::new();
        chrome.install(YOUTUBE, "YouTube");
        let app = chrome.found()[0].app.clone();
        assert!(!is_gone_in(&app, &chrome.folders));
        // Shortcuts name a helper next to the browser.
        let proxy = app.command.replace("chrome.exe", "chrome_proxy.exe");
        let shortcut = LinkApp {
            command: proxy.to_uppercase(),
            ..app.clone()
        };
        chrome.remove(YOUTUBE);
        assert!(is_gone_in(&app, &chrome.folders));
        assert!(is_gone_in(&shortcut, &chrome.folders));
    }

    #[test]
    fn what_cannot_be_checked_is_not_called_gone() {
        let chrome = Chrome::new();
        let with = |command: &str, args: &[&str]| LinkApp {
            command: command.into(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            ..LinkApp::default()
        };
        let id = format!("--app-id={YOUTUBE}");
        let exe = r"C:\elsewhere\browser.exe";
        for app in [
            with(exe, &[]),
            with(exe, &[&id]),
            with(exe, &[&id, "--profile-directory=Default"]),
            with(exe, &[&id, r"--profile-directory=..\x"]),
            with(exe, &["--app-id=x", "--profile-directory=Default"]),
            with(
                exe,
                &[
                    &id,
                    "--profile-directory=Default",
                    r"--user-data-dir=\\server\x",
                ],
            ),
        ] {
            assert!(!is_gone_in(&app, &chrome.folders), "{:?}", app.args);
        }
    }

    #[test]
    fn only_web_apps_get_the_link_as_a_switch() {
        let app = |args: &[&str]| LinkApp {
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            ..LinkApp::default()
        };
        let argument = link_argument(&app(&["--app-id=x"]), "https://a.test/?b=1");
        assert_eq!(
            argument.as_deref(),
            Some("--app-launch-url-for-shortcuts-menu-item=https://a.test/?b=1")
        );
        assert_eq!(link_argument(&app(&["-x"]), "https://a.test/"), None);
    }
}
