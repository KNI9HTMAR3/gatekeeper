//! Desktop apps that can open certain links themselves, such as Steam for its
//! store pages. They are offered in the popup only for links they understand.

use crate::i18n::tr;
use serde::Serialize;
use url::Url;
use windows_registry::CLASSES_ROOT;

use crate::{
    config::{Config, LinkApp},
    rules::validate_protocol,
    spaces::Space,
    webapps, weburl,
};

/// An app as it is known before the user has changed anything.
struct Known {
    key: &'static str,
    name: &'static str,
    sites: &'static [&'static str],
    link: &'static str,
}

const KNOWN: &[Known] = &[
    Known {
        key: "steam",
        name: "Steam",
        sites: &["store.steampowered.com", "steamcommunity.com"],
        link: "steam://openurl/{url}",
    },
    Known {
        key: "spotify",
        name: "Spotify",
        sites: &[
            "open.spotify.com/track",
            "open.spotify.com/album",
            "open.spotify.com/artist",
            "open.spotify.com/playlist",
            "open.spotify.com/episode",
            "open.spotify.com/show",
        ],
        link: "spotify:{1}:{2}",
    },
    Known {
        key: "discord",
        name: "Discord",
        sites: &["discord.com/channels", "discord.com/invite"],
        link: "discord://-/{path}",
    },
    Known {
        key: "teams",
        name: "Microsoft Teams",
        sites: &["teams.microsoft.com/l"],
        link: "msteams:/{path}",
    },
    Known {
        key: "figma",
        name: "Figma",
        sites: &["figma.com/file", "figma.com/design", "figma.com/board"],
        link: "figma://{path}",
    },
    Known {
        key: "notion",
        name: "Notion",
        sites: &["notion.so"],
        link: "notion://www.notion.so/{path}",
    },
    Known {
        key: "store",
        name: "Microsoft Store",
        sites: &["apps.microsoft.com/detail"],
        link: "ms-windows-store://pdp/?productid={2}",
    },
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DetectedApp {
    pub key: String,
    pub app: LinkApp,
}

/// Installed apps: known ones, and those installed from a browser.
pub fn detect() -> Vec<DetectedApp> {
    let known = detect_with(is_registered);
    let web = named_apart(&known, webapps::detect());
    known.into_iter().chain(web).collect()
}

/// Web apps with keys that stay the same, and names that differ.
fn named_apart(known: &[DetectedApp], found: Vec<webapps::Found>) -> Vec<DetectedApp> {
    let has_name = |app: &LinkApp, name: &str| app.name.to_lowercase() == name.to_lowercase();
    let is_shared = |name: &str| {
        known.iter().any(|d| has_name(&d.app, name))
            || found.iter().filter(|f| has_name(&f.app, name)).count() > 1
    };
    found
        .iter()
        .map(|f| DetectedApp {
            key: format!("web_{}_{}", f.id, f.browser),
            app: LinkApp {
                name: match is_shared(&f.app.name) {
                    true => format!("{} ({})", f.app.name, f.browser_name),
                    false => f.app.name.clone(),
                },
                ..f.app.clone()
            },
        })
        .collect()
}

fn detect_with(is_registered: impl Fn(&str) -> bool) -> Vec<DetectedApp> {
    KNOWN
        .iter()
        .filter(|k| weburl::scheme(k.link).is_some_and(|s| is_registered(&s)))
        .map(|k| DetectedApp {
            key: k.key.into(),
            app: LinkApp {
                name: k.name.into(),
                sites: k.sites.iter().map(|s| (*s).to_owned()).collect(),
                link: k.link.into(),
                ..LinkApp::default()
            },
        })
        .collect()
}

fn is_registered(scheme: &str) -> bool {
    CLASSES_ROOT
        .open(scheme)
        .is_ok_and(|key| key.get_string("URL Protocol").is_ok())
}

/// The config with installed apps, unless it was saved by a version that knows
/// about them: from then on the user decides what is in the list.
///
/// Nothing is written here. The apps are stored with the next change, so that
/// merely starting never overwrites what someone else is editing.
pub fn complete(config: Config) -> Config {
    if config.apps_found {
        return config;
    }
    // Not web apps: searching for those takes longer, and this runs often.
    with_found(&config, detect_with(is_registered))
}

fn with_found(config: &Config, found: Vec<DetectedApp>) -> Config {
    let new = found
        .into_iter()
        .filter(|d| !config.apps.contains_key(&d.key))
        .map(|d| (d.key, d.app));
    Config {
        apps: config.apps.clone().into_iter().chain(new).collect(),
        apps_found: true,
        ..config.clone()
    }
}

/// Keys of the apps used in `space` that can open `url`, in the user's order.
pub fn offers<'a>(config: &'a Config, space: &Space, url: &str) -> Vec<&'a str> {
    config
        .apps
        .iter()
        .filter(|(key, app)| config.uses_app(key, space) && can_open(app, url))
        .map(|(key, _)| key.as_str())
        .collect()
}

pub fn can_open(app: &LinkApp, url: &str) -> bool {
    app.sites.iter().any(|site| site_matches(site, url))
        && (!app.command.is_empty() || fill(&app.link, url).is_some())
}

/// `example.com` covers subdomains, `example.com/docs` only that part of it.
fn site_matches(site: &str, url: &str) -> bool {
    let site = site.trim().to_lowercase();
    let site = site.split_once("://").map_or(site.as_str(), |(_, s)| s);
    let (host, path) = site.split_once('/').unwrap_or((site, ""));
    // Same form as in links, so that international names match too.
    let host = host.trim_start_matches("*.").trim_matches('.');
    let Some(host) = weburl::host(&format!("http://{host}/")) else {
        return false;
    };
    let Some(url) = web_link(url) else {
        return false;
    };
    let is_host = weburl::host(url.as_str())
        .as_deref()
        .and_then(|actual| actual.strip_suffix(host.as_str()))
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
    let path = path.trim_end_matches(['/', '*']);
    is_host
        && url
            .path()
            .trim_start_matches('/')
            .to_lowercase()
            .strip_prefix(path)
            .is_some_and(|rest| path.is_empty() || rest.is_empty() || rest.starts_with('/'))
}

fn web_link(url: &str) -> Option<Url> {
    Url::parse(url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
}

/// What to put into the app's own address, or `None` if this link lacks a part
/// that the address needs.
///
/// `{url}` is the whole link, `{path}` everything after the site, and `{1}` to
/// `{9}` single parts of the path.
pub fn fill(template: &str, url: &str) -> Option<String> {
    let parsed = web_link(url)?;
    let mut out = String::new();
    let mut rest = template.trim();
    while let Some((before, after)) = rest.split_once('{') {
        let (name, after) = after.split_once('}')?;
        out.push_str(before);
        out.push_str(&match name {
            // As it was understood here. Apps may read the original differently:
            // for some, `https://a.com\@b.com` leads to b.com.
            "url" => parsed.to_string(),
            "path" => after_host(&parsed),
            n => segment(&parsed, n.parse().ok()?)?,
        });
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

fn after_host(url: &Url) -> String {
    let start = url::Position::BeforePath;
    url[start..].trim_start_matches('/').to_owned()
}

/// A part of the path, counted from 1. Characters with a meaning in addresses
/// are encoded, so a link cannot add anything to the app's address.
fn segment(url: &Url, number: usize) -> Option<String> {
    let text = url.path_segments()?.nth(number.checked_sub(1)?)?;
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~%+@".contains(&b);
    (!text.is_empty()).then(|| {
        text.bytes()
            .map(|b| match is_plain(b) {
                true => char::from(b).to_string(),
                false => format!("%{b:02X}"),
            })
            .collect()
    })
}

/// Why an app cannot work as configured, if so.
pub fn check(app: &LinkApp) -> Result<(), String> {
    if app.sites.iter().all(|s| s.trim().is_empty()) {
        return Err(tr("Add at least one site").into());
    }
    if !app.command.trim().is_empty() {
        return Ok(());
    }
    validate_protocol(&app.link)?;
    // Every part exists in this link, so only a wrong placeholder can fail.
    fill(&app.link, "https://a.b/1/2/3/4/5/6/7/8/9")
        .map(drop)
        .ok_or_else(|| tr("Use only {url}, {path} or {1} to {9} in braces").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(key: &str) -> LinkApp {
        let all = detect_with(|_| true);
        all.into_iter().find(|d| d.key == key).unwrap().app
    }

    #[test]
    fn known_apps_get_their_own_kind_of_address() {
        for (key, url, expected) in [
            (
                "steam",
                "https://store.steampowered.com/app/620/?l=english",
                "steam://openurl/https://store.steampowered.com/app/620/?l=english",
            ),
            (
                "spotify",
                "https://open.spotify.com/track/4uLU6hMC?si=abc",
                "spotify:track:4uLU6hMC",
            ),
            (
                "discord",
                "https://discord.com/channels/1/2",
                "discord://-/channels/1/2",
            ),
            (
                "teams",
                "https://teams.microsoft.com/l/meetup-join/19%3a?context=x",
                "msteams:/l/meetup-join/19%3a?context=x",
            ),
            (
                "figma",
                "https://www.figma.com/design/KEY/Name?node-id=1-2",
                "figma://design/KEY/Name?node-id=1-2",
            ),
            (
                "store",
                "https://apps.microsoft.com/detail/9NBLGGH4NNS1?hl=en",
                "ms-windows-store://pdp/?productid=9NBLGGH4NNS1",
            ),
        ] {
            let app = known(key);
            assert_eq!(check(&app), Ok(()), "{key}");
            assert!(can_open(&app, url), "{key}");
            assert_eq!(fill(&app.link, url).unwrap(), expected);
        }
    }

    #[test]
    fn apps_are_only_offered_for_links_they_can_open() {
        for (key, url) in [
            ("steam", "https://example.com/?u=store.steampowered.com"),
            ("steam", "https://store.steampowered.com.evil.test/app/1"),
            ("steam", "https://notstore.steampowered.com@evil.test/"),
            ("discord", "https://discord.com/blog"),
            ("discord", "https://discord.com/channelsx/1"),
            ("spotify", "https://open.spotify.com/track"),
            ("spotify", "https://open.spotify.com/track/"),
            ("steam", "file:///C:/store.steampowered.com"),
        ] {
            assert!(!can_open(&known(key), url), "{key} {url}");
        }
        assert!(can_open(&known("figma"), "https://FIGMA.com/File/a"));
    }

    #[test]
    fn a_link_cannot_add_parameters() {
        let link = "https://apps.microsoft.com/detail/X&mode=mini=1\"?a";
        assert_eq!(
            fill(&known("store").link, link).unwrap(),
            "ms-windows-store://pdp/?productid=X%26mode%3Dmini%3D1%22"
        );
    }

    #[test]
    fn apps_get_the_site_that_was_checked() {
        let link = r"https://store.steampowered.com\@evil.test/login";
        assert!(can_open(&known("steam"), link));
        assert_eq!(
            fill(&known("steam").link, link).unwrap(),
            "steam://openurl/https://store.steampowered.com/@evil.test/login"
        );
    }

    #[test]
    fn unusual_links_and_sites_are_handled() {
        assert!(!can_open(
            &known("steam"),
            "chrome://store.steampowered.com"
        ));
        assert!(site_matches("bücher.de", "https://www.xn--bcher-kva.de/x"));
        assert!(site_matches("https://*.a.com/x/*", "https://b.a.com/x/y"));
        assert!(!site_matches("", "https://a.com/"));
    }

    #[test]
    fn bad_apps_are_explained() {
        let app = |sites: &[&str], link: &str, command: &str| LinkApp {
            sites: sites.iter().map(|s| (*s).to_owned()).collect(),
            link: link.into(),
            command: command.into(),
            ..LinkApp::default()
        };
        assert!(check(&app(&[" "], "steam://x", "")).is_err());
        for link in [
            "",
            "{url}",
            "javascript:{url}",
            "x://{0}",
            "x://{no}",
            "x://{1",
        ] {
            assert!(check(&app(&["a.com"], link, "")).is_err(), "{link}");
        }
        assert_eq!(check(&app(&["a.com"], "", "mpv.exe")), Ok(()));
    }

    #[test]
    fn apps_of_the_same_name_can_be_told_apart() {
        let found = |id: &str, name: &str, profile: &str| webapps::Found {
            id: id.into(),
            browser: format!("chrome_{}", profile.to_lowercase()),
            browser_name: format!("Chrome – {profile}"),
            app: LinkApp {
                name: name.into(),
                ..LinkApp::default()
            },
        };
        let known = detect_with(|s| s == "spotify");
        let got = named_apart(
            &known,
            vec![
                found("a", "YouTube", "Home"),
                found("a", "YouTube", "Work"),
                found("b", "Spotify", "Home"),
                found("c", "メモ", "Home"),
                found("d", "地図", "Home"),
            ],
        );
        let names: Vec<_> = got.iter().map(|d| d.app.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "YouTube (Chrome – Home)",
                "YouTube (Chrome – Work)",
                "Spotify (Chrome – Home)",
                "メモ",
                "地図"
            ]
        );
        let keys: std::collections::HashSet<_> = got.iter().map(|d| &d.key).collect();
        assert_eq!(keys.len(), 5);
        assert_eq!(got[1].key, "web_a_chrome_work");
    }

    #[test]
    fn found_apps_are_added_once_and_never_replace_edits() {
        let mut c = Config::default();
        let mine = LinkApp {
            name: "Mine".into(),
            ..LinkApp::default()
        };
        c.apps.insert("steam".into(), mine.clone());
        let next = with_found(&c, detect_with(|s| s == "steam" || s == "figma"));
        assert_eq!(next.apps.keys().collect::<Vec<_>>(), ["steam", "figma"]);
        assert_eq!(next.apps["steam"], mine);
        assert!(next.apps_found && !c.apps_found);
        // Without Steam in the list, it was removed on purpose.
        let removed = Config {
            apps_found: true,
            ..Config::default()
        };
        assert!(complete(removed).apps.is_empty());
    }
}
