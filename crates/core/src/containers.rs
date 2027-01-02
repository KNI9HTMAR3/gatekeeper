//! Containers of Firefox, which keep several accounts apart in one window.
//!
//! Only our extension can open a tab in one. It gets a ticket for the link
//! instead of the link, because every website could use its address too, and
//! must not be able to open anything in a container.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

use crate::{
    config::{write_atomic, Browser},
    detect::Detected,
    launch, log, paths,
};

/// What the extension is registered for in Firefox.
const SCHEME: &str = "ext+betterlink:";
const ID_PREFIX: &str = "firefox-container-";
/// Long enough for Firefox to start.
const PATIENCE: Duration = Duration::from_secs(15);
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Nobody waits for a ticket this old, because its program was ended.
const TOO_OLD: Duration = Duration::from_secs(60);
const MAX_KNOWN: usize = 200;

/// A link on its way into a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub url: String,
    pub container: String,
}

/// What the extension says there is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    pub id: String,
    pub name: String,
}

/// The containers of one profile.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// The entry of this profile.
    pub browser: Browser,
    pub label: String,
    pub containers: Vec<Container>,
}

pub fn is_id(id: &str) -> bool {
    id.strip_prefix(ID_PREFIX)
        .is_some_and(|n| (1..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

fn is_ticket(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn folder() -> PathBuf {
    paths::data_dir().join("tickets")
}

fn known_file() -> PathBuf {
    paths::data_dir().join("containers.json")
}

fn random_name() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    // SAFETY: a valid buffer. Without an algorithm the flag is required.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn issue(folder: &Path, ticket: &Ticket) -> io::Result<String> {
    fs::create_dir_all(folder)?;
    remove_old(folder);
    let name = random_name()?;
    write_atomic(&folder.join(&name), &serde_json::to_vec(ticket)?)?;
    Ok(name)
}

/// Best effort: what stays is tried again with the next link.
fn remove_old(folder: &Path) {
    let now = SystemTime::now();
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let made = file.metadata().and_then(|m| m.modified());
        let age = made.ok().and_then(|at| now.duration_since(at).ok());
        if age.is_some_and(|age| age > TOO_OLD) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Whoever renames the file first gets the link, and nobody else after that.
fn claim_in(folder: &Path, name: &str) -> Option<Ticket> {
    if !is_ticket(name) {
        return None;
    }
    let taken = folder.join(format!("{name}.taken"));
    fs::rename(folder.join(name), &taken).ok()?;
    let text = fs::read(&taken);
    if let Err(e) = fs::remove_file(&taken) {
        log::write(&format!("a used ticket was not removed: {e}"));
    }
    serde_json::from_slice(&text.ok()?).ok()
}

/// The link for what came after our scheme, once.
pub fn claim(name: &str) -> Option<Ticket> {
    claim_in(&folder(), name)
}

/// How many links are on their way.
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// Open `url` in the container of `browser`. Opens it without one if the
/// extension does not answer, so that no link is lost.
pub fn open(browser: &Browser, url: &str) -> io::Result<()> {
    let folder = folder();
    let ticket = Ticket {
        url: url.to_owned(),
        container: browser.container.clone(),
    };
    let name = issue(&folder, &ticket)?;
    let plain = Browser {
        container: String::new(),
        ..browser.clone()
    };
    if let Err(e) = launch::open_in_place_of(&plain, &format!("{SCHEME}{name}"), url) {
        claim_in(&folder, &name);
        return Err(e);
    }
    WAITING.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let deadline = Instant::now() + PATIENCE;
        while folder.join(&name).exists() && Instant::now() < deadline {
            std::thread::sleep(LOOK_EVERY);
        }
        if let Some(Ticket { url, .. }) = claim_in(&folder, &name) {
            log::write("the extension in Firefox did not answer; opened without a container");
            if let Err(e) = launch::open_browser(&plain, &url) {
                log::write(&format!("could not open a link: {e}"));
            }
        }
        WAITING.fetch_sub(1, Ordering::SeqCst);
    });
    Ok(())
}

/// For programs that would exit before their links have arrived.
pub fn wait_for_links() {
    while WAITING.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(LOOK_EVERY);
    }
}

fn read_known(file: &Path) -> Vec<Known> {
    let text = fs::read(file).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// Keep what the extension in `browser` says, for the settings window.
pub fn remember(browser: &Browser, label: &str, containers: Vec<Container>) -> io::Result<()> {
    remember_in(&known_file(), browser, label, containers)
}

fn remember_in(
    file: &Path,
    browser: &Browser,
    label: &str,
    containers: Vec<Container>,
) -> io::Result<()> {
    let known = read_known(file);
    let is_usable = |c: &Container| is_id(&c.id) && !c.name.trim().is_empty();
    let fresh = Known {
        browser: browser.clone(),
        label: label.to_owned(),
        containers: containers
            .into_iter()
            .filter(is_usable)
            .take(MAX_KNOWN)
            .collect(),
    };
    let next: Vec<Known> = known
        .iter()
        .filter(|k| !is_same_profile(&k.browser, browser))
        .cloned()
        .chain((!fresh.containers.is_empty()).then_some(fresh))
        .collect();
    if next == known {
        return Ok(());
    }
    write_atomic(file, &serde_json::to_vec_pretty(&next)?)
}

fn is_same_profile(one: &Browser, other: &Browser) -> bool {
    one.command.eq_ignore_ascii_case(&other.command) && one.args == other.args
}

/// Containers as browsers to choose from.
pub fn detect() -> Vec<Detected> {
    found_in(&read_known(&known_file()))
}

fn found_in(known: &[Known]) -> Vec<Detected> {
    let of = |(at, k): (usize, &Known)| -> Vec<Detected> {
        let entry = |c: &Container| Detected {
            key: format!("{}_{at}", c.id.replace('-', "_")),
            browser: Browser {
                container: c.id.clone(),
                display_name: format!("{} {}", k.label, c.name.trim()),
                ..k.browser.clone()
            },
        };
        k.containers.iter().map(entry).collect()
    };
    known.iter().enumerate().flat_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fox(args: &[&str]) -> Browser {
        Browser {
            command: r"C:\f\firefox.exe".into(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            ..Browser::default()
        }
    }

    fn container(id: &str, name: &str) -> Container {
        Container {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn a_ticket_works_once() {
        let dir = tempfile::tempdir().unwrap();
        let ticket = Ticket {
            url: "https://a.test/?x=1".into(),
            container: "firefox-container-1".into(),
        };
        let (one, two) = (
            issue(dir.path(), &ticket).unwrap(),
            issue(dir.path(), &ticket).unwrap(),
        );
        assert!(is_ticket(&one) && one != two);
        assert_eq!(claim_in(dir.path(), &one), Some(ticket));
        assert_eq!(claim_in(dir.path(), &one), None);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn other_names_are_never_looked_for() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("config.json"), "{}").unwrap();
        for name in ["", "config.json", "../config.json", r"..\config.json", "ab"] {
            assert_eq!(claim_in(dir.path(), name), None);
        }
        assert!(dir.path().join("config.json").exists());
    }

    #[test]
    fn knows_what_an_id_looks_like() {
        assert!(is_id("firefox-container-12"));
        for id in [
            "",
            "firefox-default",
            "firefox-container-",
            "firefox-container-1 -x",
        ] {
            assert!(!is_id(id), "{id}");
        }
    }

    #[test]
    fn keeps_the_containers_of_each_profile() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("containers.json");
        let (home, work) = (fox(&[]), fox(&["-P", "work"]));
        let bad = container("firefox-default", "No");
        let set = |b: &Browser, label: &str, list| remember_in(&file, b, label, list).unwrap();
        set(
            &home,
            "Firefox",
            vec![container("firefox-container-1", "Bank"), bad],
        );
        set(
            &work,
            "Firefox work",
            vec![container("firefox-container-1", "Shop")],
        );
        set(
            &home,
            "Firefox",
            vec![container("firefox-container-2", "Club")],
        );

        let found = found_in(&read_known(&file));
        let names: Vec<_> = found.iter().map(|d| &*d.browser.display_name).collect();
        assert_eq!(names, ["Firefox work Shop", "Firefox Club"]);
        assert_eq!(found[0].browser.args, work.args);
        assert_eq!(found[1].browser.container, "firefox-container-2");
        assert_ne!(found[0].key, found[1].key);

        set(&home, "Firefox", vec![]);
        assert_eq!(read_known(&file).len(), 1);
    }
}
