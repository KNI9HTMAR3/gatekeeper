//! What scripts and launchers can ask for: a few commands, and an address of our
//! own for programs that can only open links.

use crate::i18n::{tr, tr_with};
use url::Url;

use crate::{
    apps,
    config::{self, Config},
    paths,
    route::Wish,
    rules::Target,
    weburl,
};

pub const SCHEME: &str = "betterlink";
const USAGE: &str = "betterlink open <link> [--in <browser or app>] [--private]
betterlink ask <link>
betterlink space <name>
betterlink pause
betterlink resume";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Open {
        url: String,
        place: Place,
    },
    /// Turn on the space with this name.
    Space(String),
    Pause(bool),
}

/// Where a link should open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// As if it was clicked.
    Usual,
    /// Shows the popup.
    Ask,
    /// The name of a browser or an app, or its key in the settings.
    In { name: String, is_private: bool },
}

/// What the arguments ask for. `None` if they are not a command, but a link that
/// Windows passes on.
pub fn parse(args: &[String]) -> Option<Result<Command, String>> {
    let (first, rest) = args.split_first()?;
    if weburl::scheme(first).as_deref() == Some(SCHEME) {
        return Some(parse_address(first));
    }
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    Some(match (first.as_str(), rest.as_slice()) {
        ("open", [url, options @ ..]) => {
            place_of(options).and_then(|place| open((*url).to_owned(), place))
        }
        ("ask", [url]) => open((*url).to_owned(), Place::Ask),
        ("space", [name]) => Ok(Command::Space((*name).to_owned())),
        ("pause", []) => Ok(Command::Pause(true)),
        ("resume", []) => Ok(Command::Pause(false)),
        _ if weburl::scheme(first).is_some() => return None,
        _ => Err(help()),
    })
}

fn place_of(options: &[&str]) -> Result<Place, String> {
    let (name, is_private) = match options {
        [] => return Ok(Place::Usual),
        ["--in", name] => (name, false),
        ["--in", name, "--private"] | ["--private", "--in", name] => (name, true),
        _ => return Err(help()),
    };
    Ok(Place::In {
        name: (*name).to_owned(),
        is_private,
    })
}

fn help() -> String {
    format!("{}\n\n{USAGE}", tr("This is how it works:"))
}

/// `betterlink://open?url=…`, with `&in=…` for a certain browser or app, and
/// `betterlink://ask?url=…`. Any website can link to these, so they can do no more
/// than an ordinary link does.
fn parse_address(address: &str) -> Result<Command, String> {
    let help = tr("This Betterlink address is not complete.");
    let parsed = Url::parse(address).map_err(|_| help)?;
    let value = |name: &str| {
        let (_, value) = parsed.query_pairs().find(|(key, _)| key == name)?;
        Some(value.into_owned()).filter(|v| !v.trim().is_empty())
    };
    let url = value("url").ok_or(help)?;
    let action = parsed.host_str().map(str::to_lowercase);
    let place = match (action.as_deref(), value("in")) {
        (Some("open"), None) => Place::Usual,
        (Some("open"), Some(name)) => Place::In {
            name,
            is_private: false,
        },
        (Some("ask"), _) => Place::Ask,
        _ => return Err(help.into()),
    };
    open(url, place)
}

fn open(url: String, place: Place) -> Result<Command, String> {
    let is_web = matches!(weburl::scheme(&url).as_deref(), Some("http" | "https"));
    if !is_web || !weburl::is_safe(&url) || weburl::host(&url).is_none() {
        return Err(tr("Only links that start with http:// or https:// can be opened.").into());
    }
    Ok(Command::Open { url, place })
}

/// What to ask the router for, or why that is not possible.
pub fn wish(place: &Place, url: &str, config: &Config) -> Result<Option<Wish>, String> {
    let (name, is_private) = match place {
        Place::Usual => return Ok(None),
        Place::Ask => return Ok(Some(Wish::Ask)),
        Place::In { name, is_private } => (name.trim(), *is_private),
    };
    match find(name, config) {
        Some(Target::Browser(key)) => Ok(Some(Wish::Browser { key, is_private })),
        Some(Target::App(_)) if is_private => Err(tr_with("{0} has no private window.", &[&name])),
        Some(Target::App(key)) if apps::can_open(&config.apps[&key], url) => {
            Ok(Some(Wish::App { key }))
        }
        Some(_) => Err(tr_with("{0} is not set up for this link.", &[&name])),
        None => Err(tr_with("There is no browser or app called {0}.", &[&name])),
    }
}

/// Keys first: those are unique.
fn find(name: &str, config: &Config) -> Option<Target> {
    let is_it = |text: &str| text.eq_ignore_ascii_case(name);
    let browser = || {
        let mut keys = config.browsers.keys();
        keys.find(|key| is_it(&config.label(key)))
            .map(|key| Target::Browser(key.clone()))
    };
    let app = || {
        let mut apps = config.apps.iter();
        apps.find(|(_, app)| is_it(&app.name))
            .map(|(key, _)| Target::App(key.clone()))
    };
    if config.browsers.contains_key(name) {
        return Some(Target::Browser(name.to_owned()));
    }
    if config.apps.contains_key(name) {
        return Some(Target::App(name.to_owned()));
    }
    browser().or_else(app)
}

/// Change the settings. The running daemon notices by itself.
pub fn change(change: impl FnOnce(&Config) -> Result<Config, String>) -> Result<(), String> {
    let mut result = Ok(());
    config::update(&paths::config_file(), |config| {
        change(&apps::complete(config.clone())).unwrap_or_else(|e| {
            result = Err(e);
            config.clone()
        })
    })
    .map_err(|e| tr_with("The change could not be saved: {0}", &[&e]))?;
    result
}

/// The settings with the space of this name turned on.
pub fn in_space(name: &str, config: &Config) -> Result<Config, String> {
    let name = name.trim();
    let space = config
        .all_spaces()
        .find(|s| s.id == name || s.name.to_lowercase() == name.to_lowercase())
        .ok_or_else(|| tr_with("There is no space called {0}.", &[&name]))?;
    Ok(config.in_space(&space.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Option<Result<Command, String>> {
        parse(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
    }

    fn opens(url: &str, place: Place) -> Option<Result<Command, String>> {
        let url = url.to_owned();
        Some(Ok(Command::Open { url, place }))
    }

    fn inside(name: &str, is_private: bool) -> Place {
        let name = name.to_owned();
        Place::In { name, is_private }
    }

    #[test]
    fn links_from_windows_are_no_commands() {
        for args in [
            &["https://a.test/open"][..],
            &["https://a.test/", "pause"],
            &["file:///C:/x.html"],
            &[],
        ] {
            assert_eq!(parsed(args), None, "{args:?}");
        }
    }

    #[test]
    fn understands_commands() {
        const URL: &str = "https://a.test/?x=1&y=2";
        assert_eq!(parsed(&["open", URL]), opens(URL, Place::Usual));
        assert_eq!(parsed(&["ask", URL]), opens(URL, Place::Ask));
        let work = |is_private| opens(URL, inside("Chrome Work", is_private));
        assert_eq!(parsed(&["open", URL, "--in", "Chrome Work"]), work(false));
        let both = ["open", URL, "--in", "Chrome Work", "--private"];
        assert_eq!(parsed(&both), work(true));
        let turned = ["open", URL, "--private", "--in", "Chrome Work"];
        assert_eq!(parsed(&turned), work(true));
        let space = Some(Ok(Command::Space("Work".into())));
        assert_eq!(parsed(&["space", "Work"]), space);
        assert_eq!(parsed(&["pause"]), Some(Ok(Command::Pause(true))));
        assert_eq!(parsed(&["resume"]), Some(Ok(Command::Pause(false))));
        for wrong in [
            &["open"][..],
            &["open", "a.test"],
            &["open", "file:///C:/x"],
            &["open", URL, "--in"],
            &["open", URL, "--private"],
            &["ask", "javascript:alert(1)"],
            &["pause", "now"],
            &["--help"],
        ] {
            assert!(parsed(wrong).unwrap().is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn understands_its_own_address() {
        const URL: &str = "https://a.test/?x=1&y=2";
        const CODED: &str = "https%3A%2F%2Fa.test%2F%3Fx%3D1%26y%3D2";
        let of = |address: &str| parsed(&[&format!("{address}{CODED}")]);
        assert_eq!(of("betterlink://open?url="), opens(URL, Place::Usual));
        assert_eq!(of("BETTERLINK://Open/?url="), opens(URL, Place::Usual));
        assert_eq!(of("betterlink://ask?url="), opens(URL, Place::Ask));
        let work = opens(URL, inside("Chrome Work", false));
        assert_eq!(of("betterlink://open?in=Chrome%20Work&url="), work);
        // Websites can use these, so nothing else works.
        for wrong in [
            "betterlink://open",
            "betterlink://open?url=",
            "betterlink://open?url=file%3A%2F%2F%2FC%3A%2Fx",
            "betterlink://open?url=betterlink%3A%2F%2Fopen",
            "betterlink://space?name=Work&url=https%3A%2F%2Fa.test",
            "betterlink://pause?url=https%3A%2F%2Fa.test",
            "betterlink:open?url=https%3A%2F%2Fa.test",
        ] {
            assert!(parsed(&[wrong]).unwrap().is_err(), "{wrong}");
        }
    }

    #[test]
    fn finds_browsers_apps_and_spaces_by_name() {
        let config = Config::parse(
            r#"{"browsers":{"chrome_work":{"command":"c.exe","display_name":"Chrome Work"},
                            "firefox":{"command":"f.exe"}},
                "apps":{"zoom":{"name":"Zoom","sites":["zoom.us"],"command":"z.exe"}},
                "home":{"name":"Personal"},
                "spaces":[{"id":"w","name":"Work"}]}"#,
        )
        .unwrap();
        let wish = |name, url| super::wish(&inside(name, false), url, &config);
        let chrome = Wish::Browser {
            key: "chrome_work".into(),
            is_private: false,
        };
        for name in ["chrome_work", "chrome work", " Chrome Work "] {
            assert_eq!(wish(name, "https://a.test"), Ok(Some(chrome.clone())));
        }
        assert!(wish("Firefox", "https://a.test").is_ok());
        let zoom = Ok(Some(Wish::App { key: "zoom".into() }));
        assert_eq!(wish("zoom", "https://zoom.us/j/1"), zoom);
        assert!(wish("Zoom", "https://a.test").is_err());
        assert!(wish("Opera", "https://a.test").is_err());
        let private = super::wish(&inside("Zoom", true), "https://zoom.us/j/1", &config);
        assert!(private.is_err());
        assert_eq!(super::wish(&Place::Usual, "", &config), Ok(None));
        assert_eq!(super::wish(&Place::Ask, "", &config), Ok(Some(Wish::Ask)));

        let work = in_space("work", &config).unwrap();
        assert_eq!(work.active_space().id, "w");
        let home = in_space("PERSONAL", &work).unwrap();
        assert_eq!(home.active_space().name, "Personal");
        assert!(in_space("Play", &config).is_err());
    }
}
