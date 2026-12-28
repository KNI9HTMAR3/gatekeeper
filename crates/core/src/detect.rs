//! Discovery of installed browsers and their profiles.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;

use crate::config::Browser;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detected {
    /// Same key the Python app generated, so re-detection finds existing entries.
    pub key: String,
    pub browser: Browser,
}

/// Base folders, injectable for tests.
#[derive(Debug, Clone, Default)]
pub struct Folders {
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub programs: PathBuf,
    pub programs_x86: PathBuf,
}

impl Folders {
    pub fn from_env() -> Self {
        let get = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .unwrap_or_default()
        };
        Self {
            local: get("LOCALAPPDATA"),
            roaming: get("APPDATA"),
            programs: get("PROGRAMFILES"),
            programs_x86: get("PROGRAMFILES(X86)"),
        }
    }

    fn base(&self, base: Base) -> &Path {
        match base {
            Base::Local => &self.local,
            Base::Roaming => &self.roaming,
            Base::Programs => &self.programs,
            Base::ProgramsX86 => &self.programs_x86,
        }
    }
}

#[derive(Clone, Copy)]
enum Base {
    Local,
    Roaming,
    Programs,
    ProgramsX86,
}

#[derive(Clone, Copy)]
enum Profiles {
    /// Folder with `Local State` and one folder per profile.
    Chromium(Base, &'static str),
    /// Folder with `profiles.ini`.
    Firefox(Base, &'static str),
    /// No usable profile switch.
    Single,
}

struct Known {
    family: &'static str,
    key: &'static str,
    name: &'static str,
    exes: &'static [(Base, &'static str)],
    profiles: Profiles,
}

impl Known {
    /// Folder with all profiles, if this is a Chromium browser.
    fn user_data(&self, folders: &Folders) -> Option<PathBuf> {
        match self.profiles {
            Profiles::Chromium(base, dir) => Some(folders.base(base).join(dir)),
            _ => None,
        }
    }
}

use Base::{Local, Programs, ProgramsX86, Roaming};

const KNOWN: &[Known] = &[
    Known {
        family: "chrome",
        key: "chrome",
        name: "Chrome",
        exes: &[
            (Programs, r"Google\Chrome\Application\chrome.exe"),
            (ProgramsX86, r"Google\Chrome\Application\chrome.exe"),
            (Local, r"Google\Chrome\Application\chrome.exe"),
        ],
        profiles: Profiles::Chromium(Local, r"Google\Chrome\User Data"),
    },
    Known {
        family: "edge",
        key: "edge",
        name: "Edge",
        exes: &[
            (ProgramsX86, r"Microsoft\Edge\Application\msedge.exe"),
            (Programs, r"Microsoft\Edge\Application\msedge.exe"),
        ],
        profiles: Profiles::Chromium(Local, r"Microsoft\Edge\User Data"),
    },
    Known {
        family: "firefox",
        key: "firefox",
        name: "Firefox",
        exes: &[
            (Programs, r"Mozilla Firefox\firefox.exe"),
            (ProgramsX86, r"Mozilla Firefox\firefox.exe"),
            (Local, r"Mozilla Firefox\firefox.exe"),
        ],
        profiles: Profiles::Firefox(Roaming, r"Mozilla\Firefox"),
    },
    Known {
        family: "brave",
        key: "brave",
        name: "Brave",
        exes: &[
            (
                Programs,
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
            (
                ProgramsX86,
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
            (Local, r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        ],
        profiles: Profiles::Chromium(Local, r"BraveSoftware\Brave-Browser\User Data"),
    },
    Known {
        family: "opera",
        key: "opera",
        name: "Opera",
        exes: &[
            (Local, r"Programs\Opera\opera.exe"),
            (Programs, r"Opera\opera.exe"),
            (ProgramsX86, r"Opera\opera.exe"),
        ],
        profiles: Profiles::Single,
    },
    Known {
        family: "opera",
        key: "opera_gx",
        name: "Opera GX",
        exes: &[
            (Local, r"Programs\Opera GX\opera.exe"),
            (Programs, r"Opera GX\opera.exe"),
            (ProgramsX86, r"Opera GX\opera.exe"),
        ],
        profiles: Profiles::Single,
    },
    Known {
        family: "vivaldi",
        key: "vivaldi",
        name: "Vivaldi",
        exes: &[
            (Local, r"Vivaldi\Application\vivaldi.exe"),
            (Programs, r"Vivaldi\Application\vivaldi.exe"),
        ],
        profiles: Profiles::Chromium(Local, r"Vivaldi\User Data"),
    },
    Known {
        family: "arc",
        key: "arc",
        name: "Arc",
        exes: &[
            (Local, r"Arc\Application\Arc.exe"),
            // Store installs run through an execution alias.
            (Local, r"Microsoft\WindowsApps\Arc.exe"),
        ],
        profiles: Profiles::Chromium(Local, r"Arc\User Data"),
    },
    Known {
        family: "zen",
        key: "zen",
        name: "Zen",
        exes: &[
            (Programs, r"Zen Browser\zen.exe"),
            (Local, r"Zen Browser\zen.exe"),
            (Local, r"Programs\Zen Browser\zen.exe"),
        ],
        profiles: Profiles::Firefox(Roaming, "zen"),
    },
];

pub fn detect() -> Vec<Detected> {
    detect_in(&Folders::from_env())
}

pub fn detect_in(folders: &Folders) -> Vec<Detected> {
    KNOWN.iter().flat_map(|k| detect_one(k, folders)).collect()
}

/// A Chromium browser with its profiles.
pub struct Install {
    pub key: &'static str,
    pub name: &'static str,
    pub exe: PathBuf,
    /// The folder with all profiles.
    pub user_data: PathBuf,
    /// `(folder, display name)`
    pub profiles: Vec<(String, String)>,
}

pub fn chromium_installs(folders: &Folders) -> Vec<Install> {
    let install = |known: &Known| {
        let user_data = known.user_data(folders)?;
        Some(Install {
            key: known.key,
            name: known.name,
            exe: find_exe(known, folders)?,
            profiles: chromium_profiles(&user_data),
            user_data,
        })
    };
    KNOWN.iter().filter_map(install).collect()
}

/// The folder with all profiles of the Chromium browser that `command`, or
/// another program in its folder, belongs to.
pub fn user_data_of(command: &str, folders: &Folders) -> Option<PathBuf> {
    let folder = |p: &Path| Some(p.parent()?.to_string_lossy().to_lowercase());
    let wanted = folder(Path::new(command)).filter(|f| !f.is_empty())?;
    let is_here = |(base, exe): &(Base, &str)| {
        folder(&folders.base(*base).join(exe)).as_ref() == Some(&wanted)
    };
    KNOWN
        .iter()
        .find(|k| k.exes.iter().any(is_here))?
        .user_data(folders)
}

/// Key of a browser profile.
pub fn profile_key(browser: &str, folder: &str) -> String {
    format!("{browser}_{}", folder.replace(' ', "_").to_lowercase())
}

fn detect_one(known: &Known, folders: &Folders) -> Vec<Detected> {
    let Some(exe) = find_exe(known, folders) else {
        return Vec::new();
    };
    let exe = exe.to_string_lossy().into_owned();
    let entry = |key: String, label: String, args: Vec<String>| Detected {
        key,
        browser: Browser {
            command: exe.clone(),
            args,
            family: known.family.into(),
            display_name: label,
            ..Browser::default()
        },
    };
    let found: Vec<Detected> = match known.profiles {
        Profiles::Single => Vec::new(),
        Profiles::Chromium(base, dir) => chromium_profiles(&folders.base(base).join(dir))
            .into_iter()
            .map(|(folder, name)| {
                entry(
                    profile_key(known.key, &folder),
                    format!("{} – {name}", known.name),
                    vec![format!("--profile-directory={folder}")],
                )
            })
            .collect(),
        Profiles::Firefox(base, dir) => firefox_profiles(&folders.base(base).join(dir))
            .into_iter()
            .map(|name| {
                entry(
                    format!("{}_{}", known.key, sanitize(&name)),
                    format!("{} – {name}", known.name),
                    vec!["-P".into(), name],
                )
            })
            .collect(),
    };
    if found.is_empty() {
        return vec![entry(known.key.into(), known.name.into(), Vec::new())];
    }
    found
}

fn find_exe(known: &Known, folders: &Folders) -> Option<PathBuf> {
    known
        .exes
        .iter()
        .map(|(base, path)| folders.base(*base).join(path))
        // `symlink_metadata`: execution aliases cannot be opened normally.
        .find(|p| p.is_absolute() && fs::symlink_metadata(p).is_ok())
}

/// `(folder, display name)` for each profile.
fn chromium_profiles(user_data: &Path) -> Vec<(String, String)> {
    let state: Option<Value> = fs::read_to_string(user_data.join("Local State"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let cache = state
        .as_ref()
        .and_then(|s| s.pointer("/profile/info_cache"))
        .and_then(Value::as_object);
    if let Some(cache) = cache {
        return cache
            .iter()
            .map(|(folder, info)| {
                let name = info
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .unwrap_or(folder);
                (folder.clone(), name.to_owned())
            })
            .collect();
    }
    let Ok(dirs) = fs::read_dir(user_data) else {
        return Vec::new();
    };
    dirs.flatten()
        .map(|d| d.file_name().to_string_lossy().into_owned())
        .filter(|n| n == "Default" || n.starts_with("Profile "))
        .map(|n| (n.clone(), n))
        .collect()
}

/// Names from `profiles.ini` whose folder exists.
fn firefox_profiles(root: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(root.join("profiles.ini")) else {
        return Vec::new();
    };
    ini_sections(&text)
        .into_iter()
        .filter(|(section, _)| section.starts_with("Profile"))
        .filter_map(|(_, values)| {
            let get = |key: &str| {
                let hit = values.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
                hit.map(|(_, v)| *v)
            };
            let path = get("Path")?;
            let dir = if get("IsRelative") == Some("0") {
                PathBuf::from(path)
            } else {
                root.join(path)
            };
            let name = get("Name").filter(|n| !n.is_empty())?;
            dir.is_dir().then(|| name.to_owned())
        })
        .collect()
}

type Section<'a> = (&'a str, Vec<(&'a str, &'a str)>);

fn ini_sections(text: &str) -> Vec<Section<'_>> {
    let mut out: Vec<Section> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name, Vec::new()));
        } else if let (Some((k, v)), Some(section)) = (line.split_once('='), out.last_mut()) {
            section.1.push((k.trim(), v.trim()));
        }
    }
    out
}

/// Lower-case, with every run of other characters collapsed to one `_`.
fn sanitize(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' {
            c
        } else {
            '_'
        };
        if c != '_' || !out.ends_with('_') {
            out.push(c.to_ascii_lowercase());
        }
    }
    out.trim_matches('_').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        _dir: tempfile::TempDir,
        folders: Folders,
    }

    fn fake() -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        let folders = Folders {
            local: at("local"),
            roaming: at("roaming"),
            programs: at("pf"),
            programs_x86: at("pf86"),
        };
        Fake { _dir: dir, folders }
    }

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn keys(f: &Fake) -> Vec<String> {
        detect_in(&f.folders).into_iter().map(|d| d.key).collect()
    }

    #[test]
    fn nothing_installed_and_empty_env() {
        assert!(keys(&fake()).is_empty());
        assert!(detect_in(&Folders::default()).is_empty());
    }

    #[test]
    fn chromium_profiles_use_real_names() {
        let f = fake();
        put(
            f.folders
                .programs
                .join(r"Google\Chrome\Application\chrome.exe"),
            "",
        );
        put(
            f.folders.local.join(r"Google\Chrome\User Data\Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"Me"},"Profile 12":{}}}}"#,
        );
        let got = detect_in(&f.folders);
        assert_eq!(got[0].key, "chrome_default");
        assert_eq!(got[0].browser.display_name, "Chrome – Me");
        assert_eq!(got[1].key, "chrome_profile_12");
        assert_eq!(got[1].browser.args, ["--profile-directory=Profile 12"]);
    }

    #[test]
    fn chromium_falls_back_to_folders_then_to_bare_entry() {
        let f = fake();
        put(
            f.folders
                .programs
                .join(r"Google\Chrome\Application\chrome.exe"),
            "",
        );
        assert_eq!(keys(&f), ["chrome"]);
        let data = f.folders.local.join(r"Google\Chrome\User Data");
        put(data.join("Local State"), "{broken");
        put(data.join(r"Profile 3\x"), "");
        put(data.join(r"Crashpad\x"), "");
        assert_eq!(keys(&f), ["chrome_profile_3"]);
    }

    #[test]
    fn firefox_profiles_need_an_existing_folder() {
        let f = fake();
        put(f.folders.programs.join(r"Zen Browser\zen.exe"), "");
        let root = f.folders.roaming.join("zen");
        put(
            root.join("profiles.ini"),
            "[General]\nVersion=2\n[Profile0]\nName=Default (release)\nIsRelative=1\nPath=Profiles/a\n\
             [Profile1]\nName=gone\nIsRelative=1\nPath=Profiles/b\n",
        );
        put(root.join(r"Profiles\a\x"), "");
        let got = detect_in(&f.folders);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].key, "zen_default_release");
        assert_eq!(got[0].browser.args, ["-P", "Default (release)"]);
    }

    #[test]
    fn opera_variants_are_distinct() {
        let f = fake();
        put(f.folders.local.join(r"Programs\Opera\opera.exe"), "");
        put(f.folders.local.join(r"Programs\Opera GX\opera.exe"), "");
        assert_eq!(keys(&f), ["opera", "opera_gx"]);
    }
}
