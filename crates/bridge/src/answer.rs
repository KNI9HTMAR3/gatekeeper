//! What the extension can ask for.

use betterlink_core::i18n::{self, tr, tr_with};
use std::path::{Path, PathBuf};

use base64::{prelude::BASE64_STANDARD, Engine};
use betterlink_core::{
    apps, clipboard,
    config::{self, Browser, Config, LinkApp},
    containers::{self, Container},
    handoff, icon, ipc, launch, paths,
    route::{self, Action, Wish},
    rules::{CompiledRules, Target},
    spaces::Space,
    sys, weburl,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::website::{self, Visit};

const ICON_SIZE: i32 = 32;

#[derive(Debug, Deserialize)]
struct Message {
    #[serde(default)]
    id: u64,
    /// Which entry this browser is, if the user has said so.
    #[serde(default)]
    here: String,
    /// The container of the tab this is about.
    #[serde(default)]
    container: String,
    #[serde(flatten)]
    ask: Ask,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Ask {
    /// What the panel shows. `url` is the current page.
    State {
        #[serde(default)]
        url: String,
    },
    Icon {
        kind: Kind,
        key: String,
    },
    /// Whether a rule takes this link somewhere else.
    Check {
        url: String,
    },
    /// Where the rules want the page that is open, if not here.
    Belongs {
        url: String,
    },
    Open {
        url: String,
        wish: Wish,
        /// Remove what only serves to follow people around.
        #[serde(default)]
        clean: bool,
    },
    /// Copy the link without such parts.
    Copy {
        url: String,
    },
    /// Names of these parts.
    Tracking,
    /// Always open the website of `url` this way.
    Remember {
        url: String,
        wish: Wish,
    },
    /// Delete the rule with this id. `id` is that of the message.
    Forget {
        key: String,
    },
    /// Turn on the space with this id.
    Space {
        key: String,
    },
    /// What containers there are, for the settings window.
    Containers {
        list: Vec<Container>,
    },
    /// The link that Betterlink sent here for a container.
    Claim {
        ticket: String,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Browser,
    App,
}

type Reply = Result<Value, String>;

pub struct Bridge {
    /// The browser that started this.
    browser: Option<PathBuf>,
    /// Read again only when the file has changed.
    loaded: Option<(std::time::SystemTime, Config, CompiledRules)>,
}

impl Bridge {
    pub fn new(browser: Option<PathBuf>) -> Self {
        Self {
            browser,
            loaded: None,
        }
    }

    pub fn answer(&mut self, message: &[u8]) -> Value {
        let Message {
            id,
            here,
            container,
            ask,
        } = match serde_json::from_slice(message) {
            Ok(message) => message,
            Err(e) => return json!({"id": 0, "error": format!("not understood: {e}")}),
        };
        match self.reply(&here, &container, ask) {
            Ok(value) => json!({"id": id, "value": value}),
            Err(error) => json!({"id": id, "error": error}),
        }
    }

    fn reply(&mut self, here: &str, container: &str, ask: Ask) -> Reply {
        let app = self.app();
        let browser = self.browser.clone();
        let (config, rules) = self.settings()?;
        let plain = entries_of(browser.as_deref(), here, config);
        let here = in_container(browser.as_deref(), container, config).unwrap_or(plain);
        match ask {
            Ask::State { url } => {
                let choices = entries_of(browser.as_deref(), "", config);
                let mut state = state(&url, &here, &choices, config);
                let visit = Visit {
                    url: &url,
                    app: app.as_deref(),
                    here: &here,
                };
                if is_web(&url) {
                    state["belongs"] = website::belongs(&visit, config, rules);
                    state["website"] = website::describe(&visit, config, rules);
                }
                Ok(state)
            }
            Ask::Icon { kind, key } => Ok(json!(icon_of(kind, &key, config))),
            Ask::Check { url } => {
                let leaves =
                    is_web(&url) && route::leaves(&url, app.as_deref(), &here, config, rules);
                Ok(json!(leaves))
            }
            Ask::Belongs { url } => {
                let visit = Visit {
                    url: &url,
                    app: app.as_deref(),
                    here: &here,
                };
                Ok(match is_web(&url) {
                    true => website::belongs(&visit, config, rules),
                    false => Value::Null,
                })
            }
            Ask::Open { url, wish, clean } => {
                check_wish(&url, &wish, config)?;
                let url = match clean {
                    true => weburl::strip_params(&url, &config.strip_params.params),
                    false => url,
                };
                let request = route::Request {
                    source_app: app,
                    // `leaves` does not know it either.
                    source_title: None,
                    wish: Some(wish),
                    ..sys::capture(url)
                };
                // Otherwise the page must not be closed yet.
                let opens = match route::decide(&request, config, rules) {
                    Action::Open { decision, .. } => is_installed(&decision.target, config),
                    _ => false,
                };
                hand_over(&request).map(|()| json!(opens))
            }
            Ask::Copy { url } => {
                check_wish(&url, &Wish::Ask, config)?;
                clipboard::copy(&bare(&url, config))
                    .map_err(|e| tr_with("Not copied: {0}", &[&e.message()]))?;
                Ok(Value::Null)
            }
            Ask::Tracking => Ok(json!(config.strip_params.params)),
            Ask::Remember { url, wish } => {
                check_wish(&url, &wish, config)?;
                self.change(|c| website::remembering(&url, app.as_deref(), &wish, c))
            }
            Ask::Forget { key } => self.change(|c| website::forgetting(&key, c)),
            Ask::Containers { list } => {
                let Some((entry, label)) = profile(browser.as_deref(), &here, config) else {
                    return Ok(Value::Null);
                };
                containers::remember(&entry, &label, list)
                    .map_err(|e| tr_with("Not saved: {0}", &[&e]))?;
                Ok(Value::Null)
            }
            Ask::Claim { ticket } => Ok(json!(containers::claim(&ticket))),
            Ask::Space { key } => self.change(|c| match c.all_spaces().any(|s| s.id == key) {
                true => Ok(c.in_space(&key)),
                false => Err(tr("This space was deleted.").into()),
            }),
        }
    }

    /// Save a change. Betterlink notices it by itself.
    fn change(&mut self, change: impl Fn(&Config) -> Result<Config, String>) -> Reply {
        // Normally fails here already, before anything is written.
        change(self.settings()?.0)?;
        let mut result = Ok(());
        let saved = config::update(&paths::config_file(), |config| {
            change(&apps::complete(config.clone())).unwrap_or_else(|e| {
                result = Err(e);
                config.clone()
            })
        });
        // Two changes may share a time, so do not go by that.
        self.loaded = None;
        saved.map_err(|e| tr_with("Not saved: {0}", &[&e]))?;
        result.map(|()| Value::Null)
    }

    /// The browser, as rules name it.
    fn app(&self) -> Option<String> {
        let name = self.browser.as_ref()?.file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    fn settings(&mut self) -> Result<(&Config, &CompiledRules), String> {
        let file = paths::config_file();
        let changed = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .map_err(|_| tr("Open Betterlink once to set it up."))?;
        if self.loaded.as_ref().is_none_or(|(at, ..)| *at != changed) {
            let config = config::load(&file).map_err(|e| e.to_string())?.config;
            i18n::use_language(&config.language);
            let config = apps::complete(config);
            let rules = CompiledRules::new(&config.rules);
            self.loaded = Some((changed, config, rules));
        }
        let (_, config, rules) = self.loaded.as_ref().ok_or("no settings")?;
        Ok((config, rules))
    }
}

fn is_web(url: &str) -> bool {
    matches!(weburl::scheme(url).as_deref(), Some("http" | "https"))
}

/// The entry for this container, if the user has made one.
fn in_container<'a>(
    path: Option<&Path>,
    container: &str,
    config: &'a Config,
) -> Option<Vec<&'a str>> {
    let is_it = |b: &Browser| !container.is_empty() && b.container == container;
    let found = config
        .browsers
        .iter()
        .filter(|(_, b)| is_it(b) && is_program(b, path));
    let keys: Vec<&str> = found.map(|(key, _)| key.as_str()).collect();
    (!keys.is_empty()).then_some(keys)
}

/// How to start this browser with the profile it has open, and its name.
fn profile(path: Option<&Path>, here: &[&str], config: &Config) -> Option<(Browser, String)> {
    let path = path?;
    if let [key] = here {
        let entry = config.browsers.get(*key)?;
        return Some((entry.clone(), config.label(key)));
    }
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let plain = Browser {
        command: path.to_string_lossy().into_owned(),
        ..Browser::default()
    };
    Some((plain, config::prettify(&name)))
}

fn is_program(browser: &Browser, path: Option<&Path>) -> bool {
    path.is_some_and(|p| {
        Path::new(browser.command.trim_matches('"'))
            .as_os_str()
            .eq_ignore_ascii_case(p)
    })
}

/// Entries that open in the program at `path`. There is more than one if it has
/// profiles, and only the user knows which one this is.
fn entries_of<'a>(path: Option<&Path>, chosen: &str, config: &'a Config) -> Vec<&'a str> {
    let all: Vec<&str> = config
        .browsers
        .iter()
        .filter(|(_, b)| b.container.is_empty() && is_program(b, path))
        .map(|(key, _)| key.as_str())
        .collect();
    match all.iter().find(|key| **key == chosen) {
        Some(key) => vec![key],
        None => all,
    }
}

/// Whether the program is still there, as far as that can be told.
fn is_installed(target: &Target, config: &Config) -> bool {
    let command = match target {
        Target::Browser(key) => config.resolve_browser(key).map(|(_, b)| &b.command),
        Target::App(key) => config.apps.get(key).map(|a| &a.command),
        _ => None,
    };
    command.is_none_or(|command| {
        let path = Path::new(command.trim_matches('"'));
        !path.is_absolute() || path.exists()
    })
}

/// `url` without detours and tracking.
fn bare(url: &str, config: &Config) -> String {
    weburl::strip_params(&weburl::skip_redirects(url), &config.strip_params.params)
}

fn state(url: &str, here: &[&str], choices: &[&str], config: &Config) -> Value {
    let space = config.active_space();
    let offered = if is_web(url) {
        apps::offers(config, space, url)
    } else {
        Vec::new()
    };
    let apps = offered.into_iter().filter_map(|key| {
        let app = config.apps.get(key)?;
        Some(json!({"kind": "app", "key": key, "name": app.name, "canBePrivate": false}))
    });
    let browsers = config
        .popup_items_in(space)
        .iter()
        .filter(|item| config.uses_browser(&item.browser, space))
        .filter_map(|item| {
            let key = item.browser.as_str();
            let browser = config.browsers.get(key)?;
            Some(json!({
                "kind": "browser",
                "key": key,
                "name": config.label(key),
                "shortcut": item.shortcut,
                "canBePrivate": launch::private_switch(browser).is_some(),
                "isHere": here == [key],
            }))
        });
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "theme": config.theme,
        "isPaused": config.paused,
        "space": {
            "name": space.name,
            "color": color_of(space, config),
        },
        "spaces": config
            .all_spaces()
            .map(|s| json!({
                "id": s.id,
                "name": s.name,
                "glyph": s.glyph(),
                "color": color_of(s, config),
                "isOn": s.id == space.id,
            }))
            .collect::<Vec<_>>(),
        "entries": apps.chain(browsers).collect::<Vec<_>>(),
        "choices": choices
            .iter()
            .map(|key| json!({"key": key, "name": config.label(key)}))
            .collect::<Vec<_>>(),
    })
}

fn color_of(space: &Space, config: &Config) -> String {
    format!("#{:06x}", space.rgb(config.theme))
}

fn icon_of(kind: Kind, key: &str, config: &Config) -> Option<String> {
    let app = match kind {
        Kind::App => config.apps.get(key)?.clone(),
        Kind::Browser => LinkApp {
            command: config.browsers.get(key)?.command.clone(),
            ..LinkApp::default()
        },
    };
    let pixels = icon::pixels(*icon::of_app(&app, ICON_SIZE)?)?;
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, pixels.width, pixels.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels.rgba).ok()?;
    writer.finish().ok()?;
    let data = BASE64_STANDARD.encode(file);
    Some(format!("data:image/png;base64,{data}"))
}

fn check_wish(url: &str, wish: &Wish, config: &Config) -> Result<(), String> {
    if !is_web(url) {
        return Err(tr("Only web addresses can be opened.").into());
    }
    if !weburl::is_safe(url) {
        return Err(tr("This address is too long or not valid.").into());
    }
    let is_known = match wish {
        Wish::Browser { key, .. } => config.browsers.contains_key(key),
        Wish::App { key } => config.apps.get(key).is_some_and(|a| apps::can_open(a, url)),
        Wish::Ask | Wish::Rules => true,
    };
    is_known
        .then_some(())
        .ok_or_else(|| tr("It was removed from Betterlink.").into())
}

fn hand_over(request: &route::Request) -> Result<(), String> {
    let pipe = ipc::pipe_name().map_err(|e| e.to_string())?;
    if ipc::send(&pipe, request, ipc::CLIENT_TIMEOUT).is_ok() {
        return Ok(());
    }
    handoff::start_daemon(true);
    if handoff::send_when_ready(&pipe, request) {
        return Ok(());
    }
    Err(tr("Betterlink is not running and could not be started.").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::parse(
            r#"{"browsers": {
                    "work": {"command": "C:\\b\\chrome.exe", "args": ["--profile-directory=Work"]},
                    "home": {"command": "c:\\B\\Chrome.exe"},
                    "fox": {"command": "C:\\f\\firefox.exe"}},
                "default_browser": "home",
                "popup_items": [{"browser": "work", "shortcut": "1"}, {"browser": "fox", "shortcut": "2"}],
                "apps_found": true,
                "apps": {"notes": {"name": "Notes", "sites": ["notes.test"], "command": "C:\\n.exe"}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn knows_which_entries_are_this_browser() {
        let config = config();
        let chrome = Path::new(r"C:\b\chrome.exe");
        let mut both = entries_of(Some(chrome), "", &config);
        both.sort_unstable();
        assert_eq!(both, ["home", "work"]);
        assert_eq!(entries_of(Some(chrome), "work", &config), ["work"]);
        // Another browser cannot be this one, whatever was chosen earlier.
        assert_eq!(entries_of(Some(chrome), "fox", &config).len(), 2);
        assert!(entries_of(None, "work", &config).is_empty());
    }

    #[test]
    fn a_container_is_another_place_than_its_browser() {
        let mut config = config();
        let fox = Browser {
            container: "firefox-container-2".into(),
            ..config.browsers["fox"].clone()
        };
        config.browsers.insert("bank".into(), fox);
        let path = Some(Path::new(r"C:\f\firefox.exe"));
        assert_eq!(entries_of(path, "", &config), ["fox"]);
        let of = |id: &str| in_container(path, id, &config);
        assert_eq!(of("firefox-container-2"), Some(vec!["bank"]));
        // Not set up in Betterlink, so it counts as the browser.
        assert_eq!(of("firefox-container-3"), None);
        assert_eq!(of(""), None);
    }

    #[test]
    fn the_panel_gets_the_apps_for_the_page_and_the_browsers_of_the_space() {
        let config = config();
        let keys = |url: &str| -> Vec<String> {
            let state = state(url, &["work"], &["work"], &config);
            let entries = state["entries"].as_array().unwrap();
            entries
                .iter()
                .map(|e| e["key"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(keys("https://notes.test/1"), ["notes", "work", "fox"]);
        assert_eq!(keys("chrome://settings"), ["work", "fox"]);
        let state = state("", &["work"], &["work", "home"], &config);
        assert_eq!(state["entries"][0]["isHere"], json!(true));
        assert_eq!(state["entries"][1]["isHere"], json!(false));
    }

    #[test]
    fn copies_links_without_detours_and_tracking() {
        let url = "https://www.google.com/url?q=https%3A%2F%2Fa.test%2F%3Fid%3D1%26utm_source%3Dx";
        assert_eq!(bare(url, &config()), "https://a.test/?id=1");
    }

    #[test]
    fn notices_programs_that_are_gone() {
        let mut config = config();
        assert!(!is_installed(&Target::Browser("fox".into()), &config));
        assert!(!is_installed(&Target::App("notes".into()), &config));
        assert!(is_installed(&Target::Protocol("steam://".into()), &config));
        let here = std::env::current_exe().unwrap();
        let browser = Browser {
            command: here.to_string_lossy().into_owned(),
            ..Browser::default()
        };
        config.browsers.insert("here".into(), browser);
        assert!(is_installed(&Target::Browser("here".into()), &config));
    }

    #[test]
    fn lists_the_spaces() {
        let config = Config {
            spaces: vec![Space {
                id: "w".into(),
                name: "Work".into(),
                ..Space::default()
            }],
            ..config()
        };
        let state = state("", &[], &[], &config.normalized().in_space("w"));
        assert_eq!(state["spaces"][1]["name"], "Work");
        assert_eq!(state["spaces"][1]["isOn"], json!(true));
        assert_eq!(state["spaces"][0]["isOn"], json!(false));
    }

    #[test]
    fn refuses_what_it_cannot_open() {
        let config = config();
        let browser = |key: &str| Wish::Browser {
            key: key.into(),
            is_private: false,
        };
        let app = Wish::App {
            key: "notes".into(),
        };
        assert!(check_wish("https://a.test/", &browser("fox"), &config).is_ok());
        assert!(check_wish("https://a.test/", &browser("gone"), &config).is_err());
        assert!(check_wish("file:///C:/x", &Wish::Ask, &config).is_err());
        let long = format!("https://a.test/{}", "a".repeat(40_000));
        assert!(check_wish(&long, &Wish::Ask, &config).is_err());
        assert!(check_wish("javascript:1", &Wish::Rules, &config).is_err());
        assert!(check_wish("https://a.test/", &app, &config).is_err());
        assert!(check_wish("https://notes.test/", &app, &config).is_ok());
    }

    #[test]
    fn understands_the_messages_of_the_extension() {
        for text in [
            r#"{"id":1,"type":"state"}"#,
            r#"{"id":1,"type":"icon","kind":"app","key":"x"}"#,
            r#"{"id":1,"type":"check","url":"https://a.test/","here":"work"}"#,
            r#"{"id":1,"type":"open","url":"https://a.test/","wish":"ask"}"#,
            r#"{"id":1,"type":"open","url":"https://a.test/","wish":"rules","clean":true}"#,
            r#"{"id":1,"type":"belongs","url":"https://a.test/"}"#,
            r#"{"id":1,"type":"copy","url":"https://a.test/"}"#,
            r#"{"id":1,"type":"tracking","here":""}"#,
            r#"{"id":1,"type":"remember","url":"https://a.test/","wish":{"app":{"key":"x"}}}"#,
            r#"{"id":1,"type":"space","key":"s2"}"#,
            r#"{"id":1,"type":"containers","list":[{"id":"firefox-container-1","name":"Work"}]}"#,
            r#"{"id":1,"type":"claim","ticket":"00"}"#,
            r#"{"id":1,"type":"check","url":"https://a.test/","container":"firefox-container-1"}"#,
            r#"{"id":1,"type":"open","url":"https://a.test/","wish":{"browser":{"key":"x","is_private":true}}}"#,
        ] {
            assert!(serde_json::from_str::<Message>(text).is_ok(), "{text}");
        }
        let answer = Bridge::new(None).answer(b"{}");
        assert!(answer["error"].is_string());
    }
}
