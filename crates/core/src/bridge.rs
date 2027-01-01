//! Lets the browser extension, and nothing else, start `betterlink-bridge.exe`.
//!
//! Browsers find such a program through a small file, which names the extensions
//! that may use it, and the registry, which says where that file is.

use std::{fs, io, path::Path, sync::LazyLock};

use serde::Deserialize;
use serde_json::json;

use crate::registry::Registry;

pub const EXE: &str = "betterlink-bridge.exe";
/// What the extension asks the browser for.
const NAME: &str = "app.betterlink.bridge";
const CHROMIUM_FILE: &str = "bridge-chromium.json";
const FIREFOX_FILE: &str = "bridge-firefox.json";
/// Where each family looks. Relatives of Firefox share its key.
const CHROMIUM_KEYS: [&str; 5] = [
    r"Software\Google\Chrome\NativeMessagingHosts",
    r"Software\Chromium\NativeMessagingHosts",
    r"Software\Microsoft\Edge\NativeMessagingHosts",
    r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    r"Software\Vivaldi\NativeMessagingHosts",
];
const FIREFOX_KEY: &str = r"Software\Mozilla\NativeMessagingHosts";
/// The build of the extension reads the same file.
const IDS: &str = include_str!("../../../extension/id.json");

#[derive(Default, Deserialize)]
struct Ids {
    chromium: String,
    firefox: String,
}

static KNOWN: LazyLock<Ids> = LazyLock::new(|| serde_json::from_str(IDS).unwrap_or_default());

fn origin() -> String {
    format!("chrome-extension://{}/", KNOWN.chromium)
}

/// Whether a browser started the bridge for our extension. Chromium passes the
/// origin first. Firefox passes the file that describes the bridge, then the id.
pub fn is_from_extension(args: &[String]) -> bool {
    args.first() == Some(&origin()) || args.get(1) == Some(&KNOWN.firefox)
}

/// Where the browsers look for a program called `name`, those of Chromium first.
pub(crate) fn host_keys(name: &str) -> impl Iterator<Item = String> + '_ {
    let browsers = CHROMIUM_KEYS.into_iter().chain([FIREFOX_KEY]);
    browsers.map(move |key| format!(r"{key}\{name}"))
}

fn registry_keys() -> impl Iterator<Item = (String, &'static str)> {
    let files = [CHROMIUM_FILE; CHROMIUM_KEYS.len()]
        .into_iter()
        .chain([FIREFOX_FILE]);
    host_keys(NAME).zip(files)
}

/// Tell the browsers about `bridge`, whose folder also gets the two files.
pub fn register(registry: &Registry, bridge: &Path) -> io::Result<()> {
    let about = |field: &str, allowed: String| {
        let mut file = json!({
            "name": NAME,
            "description": "Passes links from the browser to Betterlink",
            "path": bridge,
            "type": "stdio",
        });
        file[field] = json!([allowed]);
        format!("{file:#}")
    };
    let chromium = about("allowed_origins", origin());
    fs::write(bridge.with_file_name(CHROMIUM_FILE), chromium)?;
    let firefox = about("allowed_extensions", KNOWN.firefox.clone());
    fs::write(bridge.with_file_name(FIREFOX_FILE), firefox)?;
    for (key, file) in registry_keys() {
        let path = bridge.with_file_name(file);
        registry
            .create(&key)?
            .set_string("", path.to_string_lossy())?;
    }
    Ok(())
}

/// Undo `register`, unless another copy of Betterlink has taken over since.
pub fn unregister(registry: &Registry, bridge: &Path) -> io::Result<()> {
    for (key, file) in registry_keys() {
        let path = bridge.with_file_name(file);
        if registry.text(&key).is_some_and(|p| Path::new(&p) == path) {
            registry.remove(&key)?;
        }
    }
    for file in [CHROMIUM_FILE, FIREFOX_FILE] {
        match fs::remove_file(bridge.with_file_name(file)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_registry::CURRENT_USER;

    #[test]
    fn only_our_extension_may_use_the_bridge() {
        let args = |list: &[&str]| list.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        assert_eq!(KNOWN.chromium.len(), 32);
        assert!(is_from_extension(&args(&[&origin(), "--parent-window=0"])));
        assert!(is_from_extension(&args(&["C:\\x.json", &KNOWN.firefox])));
        assert!(!is_from_extension(&args(&[])));
        assert!(!is_from_extension(&args(&["https://example.com/"])));
        assert!(!is_from_extension(&args(&[
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"
        ])));
    }

    #[test]
    fn registering_can_be_undone_and_leaves_another_copy_alone() {
        let root = format!(r"Software\BetterlinkTest-bridge-{}", std::process::id());
        let registry = Registry::new(&root);
        let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (first, second) = (one.path().join(EXE), two.path().join(EXE));

        register(&registry, &first).unwrap();
        for (key, _) in registry_keys() {
            let file = registry.text(&key).unwrap();
            let text = fs::read_to_string(file).unwrap();
            let about: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(about["path"], json!(first));
        }
        register(&registry, &second).unwrap();
        unregister(&registry, &first).unwrap();
        assert!(registry_keys().all(|(key, _)| registry.text(&key).is_some()));
        assert_eq!(fs::read_dir(one.path()).unwrap().count(), 0);

        unregister(&registry, &second).unwrap();
        assert!(registry_keys().all(|(key, _)| registry.text(&key).is_none()));
        unregister(&registry, &second).unwrap();
        CURRENT_USER.remove_tree(&root).unwrap();
    }
}
