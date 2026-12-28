//! Popup state and keyboard behaviour, independent of any window.

use std::collections::HashSet;

use gatekeeper_core::{
    apps,
    config::{Config, LinkApp, Rule, RuleKind},
    launch,
    rules::Target,
    webapps, weburl,
};

use crate::app::Pending;

const MAX_FILTER: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub target: Target,
    pub label: String,
    /// Upper-case letter or digit.
    pub shortcut: Option<char>,
    pub icon: IconSource,
    /// Shown for programs without an icon.
    pub initial: char,
    pub has_private: bool,
}

/// Whose icon to show: a program's, or that of the app behind an address.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IconSource {
    Program(String),
    Link(String),
    /// A web app, which has its own icon although its browser starts it.
    WebApp(String, Vec<String>),
}

impl IconSource {
    pub fn of(app: &LinkApp) -> Self {
        if app.command.is_empty() {
            Self::Link(app.link.clone())
        } else if webapps::is_web_app(app) {
            Self::WebApp(app.command.clone(), app.args.clone())
        } else {
            Self::Program(app.command.clone())
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Remember {
    #[default]
    Off,
    Domain,
    App,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Escape,
    Tab,
    Backspace,
    /// Ctrl+K
    Filter,
    /// Ctrl+C
    Copy,
    /// Ctrl+P
    Private,
    /// A letter or digit key by position, regardless of held modifiers. Shift
    /// is often still down from forcing the popup.
    Char(char),
}

impl Key {
    /// Whether holding the key down may repeat it. Keys that close the popup
    /// must not: the repeats would go to the next link in the queue.
    pub fn may_repeat(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Backspace)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Redraw,
    Dismiss,
    Copy,
    Choose(Target),
}

#[derive(Debug, Default)]
pub struct Model {
    items: Vec<Item>,
    /// Indices into `items` that pass the filter.
    visible: Vec<usize>,
    pub selected: usize,
    pub filter: Option<String>,
    pub remember: Remember,
    /// Open in a private window.
    pub is_private: bool,
    pub host: String,
    pub rest: String,
    pub app: Option<String>,
    pub queued: usize,
}

impl Model {
    pub fn new(pending: &Pending, config: &Config, queued: usize) -> Self {
        let browsers = config.popup_items.iter().filter_map(|p| {
            let browser = config.browsers.get(&p.browser)?;
            let label = config.label(&p.browser);
            Some(Item {
                target: Target::Browser(p.browser.clone()),
                initial: initial(&label),
                label,
                shortcut: parse_shortcut(&p.shortcut),
                icon: IconSource::Program(browser.command.clone()),
                has_private: launch::private_switch(browser).is_some(),
            })
        });
        // Apps first: they only show up for the few links they understand.
        let items: Vec<Item> = app_items(&pending.url, config)
            .into_iter()
            .chain(browsers)
            .collect();
        let host = weburl::host(&pending.url).unwrap_or_default();
        Self {
            visible: (0..items.len()).collect(),
            items,
            rest: rest_of(&pending.url),
            host,
            app: pending.request.source_app.clone(),
            queued,
            ..Self::default()
        }
    }

    pub fn visible(&self) -> impl Iterator<Item = &Item> {
        self.visible.iter().map(|&i| &self.items[i])
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn choose(&self, row: usize) -> Outcome {
        self.visible.get(row).map_or(Outcome::Ignored, |&i| {
            Outcome::Choose(self.items[i].target.clone())
        })
    }

    pub fn select(&mut self, row: usize) -> Outcome {
        if row >= self.len() || row == self.selected {
            return Outcome::Ignored;
        }
        self.selected = row;
        Outcome::Redraw
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn has_private(&self) -> bool {
        self.items.iter().any(|i| i.has_private)
    }

    /// Leaves only browsers that can do it, and saves no rule: a private choice
    /// should not be written down.
    pub fn toggle_private(&mut self) -> Outcome {
        if !self.has_private() {
            return Outcome::Ignored;
        }
        self.is_private = !self.is_private;
        self.remember = Remember::Off;
        self.set_filter(self.filter.clone())
    }

    fn is_shown(&self, item: &Item, needle: &str) -> bool {
        (item.has_private || !self.is_private) && item.label.to_lowercase().contains(needle)
    }

    pub fn toggle_remember(&mut self, wanted: Remember) -> Outcome {
        self.remember = if self.remember == wanted {
            Remember::Off
        } else {
            wanted
        };
        Outcome::Redraw
    }

    pub fn can_remember(&self, what: Remember) -> bool {
        match what {
            Remember::Off => true,
            Remember::Domain => !self.is_private && !self.host.is_empty(),
            Remember::App => !self.is_private && self.app.is_some(),
        }
    }

    pub fn press(&mut self, key: Key) -> Outcome {
        match key {
            Key::Up => self.step(self.len().saturating_sub(1)),
            Key::Down => self.step(1),
            Key::Enter => self.choose(self.selected),
            Key::Tab => {
                let order = [Remember::Domain, Remember::App, Remember::Off];
                let at = order.iter().position(|r| *r == self.remember).unwrap_or(2);
                self.remember = (1..=order.len())
                    .map(|i| order[(at + i) % order.len()])
                    .find(|r| self.can_remember(*r))
                    .unwrap_or_default();
                Outcome::Redraw
            }
            Key::Escape if self.filter.is_some() => self.set_filter(None),
            Key::Escape => Outcome::Dismiss,
            Key::Copy => Outcome::Copy,
            Key::Private => self.toggle_private(),
            Key::Filter => {
                let next = self.filter.is_none().then(String::new);
                self.set_filter(next)
            }
            Key::Backspace => match self.filter.clone() {
                Some(mut text) => {
                    text.pop();
                    self.set_filter(Some(text))
                }
                None => Outcome::Ignored,
            },
            // While filtering, characters arrive through `type_char`.
            Key::Char(_) if self.filter.is_some() => Outcome::Ignored,
            Key::Char(c) => self
                .items
                .iter()
                .find(|i| i.shortcut == Some(c))
                .filter(|i| self.is_shown(i, ""))
                .map_or(Outcome::Ignored, |i| Outcome::Choose(i.target.clone())),
        }
    }

    /// Typed text, which only matters while filtering.
    pub fn type_char(&mut self, c: char) -> Outcome {
        match self.filter.clone() {
            Some(mut text) if !c.is_control() && text.chars().count() < MAX_FILTER => {
                text.push(c);
                self.set_filter(Some(text))
            }
            _ => Outcome::Ignored,
        }
    }

    fn step(&mut self, by: usize) -> Outcome {
        if self.len() < 2 {
            return Outcome::Ignored;
        }
        self.selected = (self.selected + by) % self.len();
        Outcome::Redraw
    }

    fn set_filter(&mut self, filter: Option<String>) -> Outcome {
        let needle = filter.as_deref().unwrap_or_default().to_lowercase();
        self.visible = (0..self.items.len())
            .filter(|&i| self.is_shown(&self.items[i], &needle))
            .collect();
        self.selected = 0;
        self.filter = filter;
        Outcome::Redraw
    }

    /// The rule to save if the user asked to remember this choice.
    pub fn rule_for(&self, target: &Target) -> Option<Rule> {
        let (browser, open_app) = match target {
            Target::Browser(key) => (key.clone(), String::new()),
            Target::App(key) => (String::new(), key.clone()),
            Target::Protocol(_) | Target::Ask => return None,
        };
        let (kind, pattern) = match self.remember {
            Remember::Off => return None,
            Remember::Domain => (RuleKind::Domain, self.host.clone()),
            Remember::App => (RuleKind::App, self.app.clone()?),
        };
        (!pattern.is_empty()).then(|| Rule {
            kind,
            pattern,
            browser,
            open_app,
            ..Rule::default()
        })
    }
}

fn initial(name: &str) -> char {
    name.chars().next().unwrap_or('?')
}

fn app_items(url: &str, config: &Config) -> Vec<Item> {
    /// These mean something else while Ctrl is held, which can be the popup key.
    const RESERVED: [char; 3] = ['C', 'K', 'P'];
    let mut used: HashSet<char> = config
        .popup_items
        .iter()
        .filter_map(|p| parse_shortcut(&p.shortcut))
        .chain(RESERVED)
        .collect();
    apps::offers(config, url)
        .into_iter()
        .filter_map(|key| Some((key, config.apps.get(key)?)))
        .map(|(key, app)| {
            let mut letters = app
                .name
                .chars()
                .filter_map(|c| parse_shortcut(&c.to_string()));
            let shortcut =
                parse_shortcut(&app.shortcut).or_else(|| letters.find(|c| !used.contains(c)));
            used.extend(shortcut);
            Item {
                target: Target::App(key.to_owned()),
                label: format!("Open in {}", app.name),
                shortcut,
                icon: IconSource::of(app),
                initial: initial(&app.name),
                has_private: false,
            }
        })
        .collect()
}

fn parse_shortcut(text: &str) -> Option<char> {
    let mut chars = text.trim().chars();
    let c = chars.next()?.to_ascii_uppercase();
    (c.is_ascii_alphanumeric() && chars.next().is_none()).then_some(c)
}

/// The part of a URL after its host, for display.
fn rest_of(url: &str) -> String {
    let after = url.split_once("://").map_or(url, |(_, r)| r);
    after
        .find(['/', '?', '#'])
        .map_or_else(String::new, |i| after[i..].to_owned())
}

#[cfg(test)]
mod tests {
    use gatekeeper_core::route::Request;

    use super::*;

    fn model(app: Option<&str>) -> Model {
        let config = Config::parse(
            r#"{"browsers":{"a":{"command":"a"},"Work":{"command":"w"},"c":{"command":"c"}},
                "popup_items":[{"browser":"a","shortcut":"1"},{"browser":"gone","shortcut":"9"},
                               {"browser":"Work","shortcut":"w"},{"browser":"c","shortcut":"long"}]}"#,
        )
        .unwrap();
        let pending = Pending {
            request: Request {
                source_app: app.map(Into::into),
                ..Request::default()
            },
            url: "https://Sub.a.com/path?q=1".into(),
            fallback: false,
        };
        Model::new(&pending, &config, 0)
    }

    fn browser(key: &str) -> Target {
        Target::Browser(key.into())
    }

    fn chosen(key: &str) -> Outcome {
        Outcome::Choose(browser(key))
    }

    fn with_apps(url: &str) -> Model {
        let config = Config::parse(
            r#"{"browsers":{"a":{"command":"chrome.exe"},"b":{"command":"tool.exe"}},
                "popup_items":[{"browser":"a","shortcut":"s"},{"browser":"b","shortcut":"2"}],
                "apps":{"steam":{"name":"Steam","sites":["steam.test"],"link":"steam:{url}"},
                        "mpv":{"name":"mpv","sites":["steam.test/video"],"command":"mpv.exe","shortcut":"v"}}}"#,
        )
        .unwrap();
        let pending = Pending {
            request: Request::default(),
            url: url.into(),
            fallback: false,
        };
        Model::new(&pending, &config, 0)
    }

    #[test]
    fn apps_show_up_only_for_their_links() {
        let labels = |m: &Model| m.visible().map(|i| i.label.clone()).collect::<Vec<_>>();
        assert_eq!(labels(&with_apps("https://other.test/")), ["A", "B"]);
        let mut m = with_apps("https://steam.test/video/1");
        assert_eq!(labels(&m), ["Open in Steam", "Open in mpv", "A", "B"]);
        // S belongs to a browser, so Steam gets its next letter.
        let keys: Vec<_> = m.visible().filter_map(|i| i.shortcut).collect();
        assert_eq!(keys, ['T', 'V', 'S', '2']);
        let steam = Target::App("steam".into());
        assert_eq!(m.press(Key::Char('T')), Outcome::Choose(steam.clone()));
        m.press(Key::Tab);
        let rule = m.rule_for(&steam).unwrap();
        assert_eq!(
            (rule.open_app.as_str(), rule.browser.as_str()),
            ("steam", "")
        );
    }

    #[test]
    fn private_leaves_only_browsers_that_can_and_saves_nothing() {
        let mut m = with_apps("https://steam.test/video/1");
        m.press(Key::Tab);
        assert_eq!(m.press(Key::Private), Outcome::Redraw);
        assert_eq!(m.len(), 1);
        assert!(m.rule_for(&browser("a")).is_none() && !m.can_remember(Remember::Domain));
        assert_eq!(m.press(Key::Char('2')), Outcome::Ignored);
        assert_eq!(m.press(Key::Char('S')), chosen("a"));
        m.press(Key::Private);
        assert_eq!(m.len(), 4);
        // None of these browsers has a known private mode.
        assert_eq!(model(None).press(Key::Private), Outcome::Ignored);
    }

    #[test]
    fn builds_from_config_and_skips_missing_browsers() {
        let m = model(None);
        let shortcuts: Vec<_> = m.visible().map(|i| i.shortcut).collect();
        assert_eq!(shortcuts, [Some('1'), Some('W'), None]);
        assert_eq!(
            (m.host.as_str(), m.rest.as_str()),
            ("sub.a.com", "/path?q=1")
        );
    }

    #[test]
    fn shortcuts_and_arrows_choose() {
        let mut m = model(None);
        assert_eq!(m.press(Key::Char('W')), chosen("Work"));
        assert_eq!(m.press(Key::Char('Z')), Outcome::Ignored);
        m.press(Key::Up);
        assert_eq!(m.press(Key::Enter), chosen("c"));
        m.press(Key::Down);
        assert_eq!(m.press(Key::Enter), chosen("a"));
    }

    #[test]
    fn held_keys_cannot_answer_the_next_link() {
        for key in [Key::Enter, Key::Escape, Key::Char('1'), Key::Tab, Key::Copy] {
            assert!(!key.may_repeat(), "{key:?}");
        }
        assert!(Key::Down.may_repeat() && Key::Backspace.may_repeat());
    }

    #[test]
    fn filtering_takes_over_letters_until_escape() {
        let mut m = model(None);
        m.press(Key::Filter);
        assert_eq!(m.press(Key::Char('1')), Outcome::Ignored);
        m.type_char('O');
        assert_eq!(m.len(), 1);
        assert_eq!(m.press(Key::Enter), chosen("Work"));
        m.type_char('z');
        assert_eq!(m.press(Key::Enter), Outcome::Ignored);
        assert_eq!(m.press(Key::Escape), Outcome::Redraw);
        assert_eq!(m.len(), 3);
        assert_eq!(m.press(Key::Escape), Outcome::Dismiss);
    }

    #[test]
    fn tab_cycles_only_what_can_be_remembered() {
        let mut m = model(None);
        m.press(Key::Tab);
        assert_eq!(m.remember, Remember::Domain);
        let rule = m.rule_for(&browser("a")).unwrap();
        assert_eq!(
            (rule.kind, rule.pattern.as_str()),
            (RuleKind::Domain, "sub.a.com")
        );
        m.press(Key::Tab);
        assert_eq!(m.remember, Remember::Off);
        assert!(m.rule_for(&browser("a")).is_none());

        let mut m = model(Some("Slack.exe"));
        m.press(Key::Tab);
        m.press(Key::Tab);
        assert_eq!(m.rule_for(&browser("a")).unwrap().pattern, "Slack.exe");
    }
}
