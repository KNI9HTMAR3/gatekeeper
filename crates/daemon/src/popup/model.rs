//! Popup state and keyboard behaviour, independent of any window.

use betterlink_core::i18n::{tr, tr_with};
use std::collections::HashSet;

use betterlink_core::{
    apps,
    config::{ClickAction, Config, LinkApp, Rule, RuleKind},
    launch,
    rules::Target,
    safelinks,
    spaces::Space,
    webapps, weburl,
};

use super::code::Code;
use crate::app::{Cause, Pending};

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

/// What the popup shows of the space it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub name: String,
    /// In the icon font of Windows.
    pub glyph: char,
    /// `0xRRGGBB`
    pub color: u32,
}

/// What the popup shows below its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Where the link can open.
    List,
    /// The link as a QR code.
    Code,
    /// A message.
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Close,
    OpenAnyway,
    Back,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Self::Close => tr("Close"),
            Self::OpenAnyway => tr("Open anyway"),
            Self::Back => tr("Back"),
        }
    }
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
    /// Ctrl+Q
    Code,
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
    /// Shows something of another size now.
    Resize,
    Dismiss,
    OpenAnyway,
    Copy,
    Choose(Target),
}

#[derive(Debug)]
pub struct Model {
    items: Vec<Item>,
    pub cause: Cause,
    url: String,
    /// Indices into `items` that pass the filter.
    visible: Vec<usize>,
    pub selected: usize,
    pub filter: Option<String>,
    pub remember: Remember,
    /// Open in a private window.
    pub is_private: bool,
    /// Asked for, even if no browser of this space can do it.
    wants_private: bool,
    pub host: String,
    pub rest: String,
    pub app: Option<String>,
    pub queued: usize,
    is_code: bool,
    /// Made when first asked for. `None` also if the link is too long.
    pub code: Option<Code>,
    /// The code was on screen, so the link may be open on a phone.
    pub was_scanned: bool,
    /// The one that counts for this link.
    pub space: Badge,
    /// What a message says.
    pub note: String,
    /// The one Enter presses.
    pub button: usize,
}

impl Model {
    pub fn new(pending: &Pending, config: &Config, queued: usize) -> Self {
        let space = config.active_space();
        let browsers = config
            .popup_items_in(space)
            .iter()
            .filter(|p| config.uses_browser(&p.browser, space))
            .filter_map(|p| browser_item(config, &p.browser, &p.shortcut));
        // Apps first: they only show up for the few links they understand.
        let items: Vec<Item> = app_items(&pending.url, config, space)
            .into_iter()
            .chain(browsers)
            .collect();
        let host = safelinks::site(&pending.url).unwrap_or_default();
        Self {
            visible: (0..items.len()).collect(),
            items,
            rest: rest_of(&pending.url),
            host,
            app: pending.request.source_app.clone(),
            queued,
            cause: pending.cause,
            url: pending.url.clone(),
            space: Badge {
                name: space.name.clone(),
                glyph: space.glyph(),
                color: space.rgb(config.theme),
            },
            selected: 0,
            filter: None,
            remember: Remember::Off,
            is_private: false,
            wants_private: false,
            is_code: false,
            code: None,
            was_scanned: false,
            note: match pending.cause {
                Cause::NoLink => tr("Copy a web address first, then try again.").into(),
                Cause::Switched => what_happens_in(space, config),
                _ => String::new(),
            },
            button: 0,
        }
    }

    /// Say which kind of rule keeps the link from opening.
    pub fn blocked_by(self, rule: Option<&Rule>, config: &Config) -> Self {
        let note = match rule {
            Some(r) if !r.spaces.is_empty() => {
                tr_with("Blocked while {0} is on", &[&config.active_space().name])
            }
            Some(r) if r.schedule.is_some() => {
                tr("Blocked at this time by one of your rules").into()
            }
            _ => tr("Blocked by one of your rules").into(),
        };
        Self { note, ..self }
    }

    /// Keep what the user did before this space was turned on.
    pub fn after(mut self, before: &Self) -> Self {
        if before.wants_private && !self.is_private {
            self.toggle_private();
            // A space with other browsers brings it back.
            self.wants_private = true;
        }
        if self.can_remember(before.remember) {
            self.remember = before.remember;
        }
        if before.is_code {
            self.toggle_code();
        }
        self.was_scanned |= before.was_scanned;
        self
    }

    /// Colour of what is turned on in the popup.
    pub fn accent(&self) -> Option<u32> {
        Some(self.space.color)
    }

    pub fn face(&self) -> Face {
        match self.cause {
            Cause::Blocked | Cause::NoLink | Cause::Switched => Face::Note,
            _ if self.is_code => Face::Code,
            _ => Face::List,
        }
    }

    pub fn buttons(&self) -> &'static [Button] {
        match self.face() {
            Face::List => &[],
            Face::Code => &[Button::Close, Button::Back],
            Face::Note if self.cause == Cause::Blocked => &[Button::Close, Button::OpenAnyway],
            Face::Note if self.cause == Cause::Switched => &[],
            Face::Note => &[Button::Close],
        }
    }

    /// The pointer is over a button.
    pub fn point_at(&mut self, index: usize) -> Outcome {
        if index >= self.buttons().len() || index == self.button {
            return Outcome::Ignored;
        }
        self.button = index;
        Outcome::Redraw
    }

    /// The pointer is over nothing any more. Enter must not open a blocked link
    /// only because the pointer once crossed that choice.
    pub fn point_away(&mut self) -> Outcome {
        match self.face() {
            Face::Note => self.point_at(0),
            _ => Outcome::Ignored,
        }
    }

    pub fn push(&mut self, index: usize) -> Outcome {
        match self.buttons().get(index) {
            Some(Button::Close) => Outcome::Dismiss,
            Some(Button::OpenAnyway) => Outcome::OpenAnyway,
            Some(Button::Back) => self.toggle_code(),
            None => Outcome::Ignored,
        }
    }

    /// Only web links mean anything to a phone.
    pub fn can_show_code(&self) -> bool {
        matches!(weburl::scheme(&self.url).as_deref(), Some("http" | "https"))
    }

    pub fn toggle_code(&mut self) -> Outcome {
        if !self.can_show_code() || self.face() == Face::Note {
            return Outcome::Ignored;
        }
        self.is_code = !self.is_code;
        self.button = 0;
        if self.is_code && self.code.is_none() {
            self.code = Code::of(&self.url);
            self.was_scanned = self.code.is_some();
        }
        Outcome::Resize
    }

    /// Keys while there are buttons instead of the list.
    fn press_button(&mut self, key: Key) -> Outcome {
        let is_code = self.face() == Face::Code;
        match key {
            Key::Enter => self.push(self.button),
            Key::Escape | Key::Code if is_code => self.toggle_code(),
            Key::Escape => Outcome::Dismiss,
            Key::Copy if is_code => Outcome::Copy,
            Key::Tab | Key::Up | Key::Down if self.buttons().len() > 1 => {
                self.button = (self.button + 1) % self.buttons().len();
                Outcome::Redraw
            }
            _ => Outcome::Ignored,
        }
    }

    /// Start with private windows, because a rule wants `browser` to open the
    /// link in one. The user can still switch that off.
    pub fn privately(mut self, browser: &str, config: &Config) -> Self {
        let is_it = |i: &Item| matches!(&i.target, Target::Browser(key) if key == browser);
        if !self.items.iter().any(is_it) {
            self.items.extend(browser_item(config, browser, ""));
        }
        self.toggle_private();
        self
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
        self.wants_private = self.is_private;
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
        if self.face() != Face::List {
            return self.press_button(key);
        }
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
            Key::Code => self.toggle_code(),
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
            Some(mut text)
                if self.face() == Face::List
                    && !c.is_control()
                    && text.chars().count() < MAX_FILTER =>
            {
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
            Target::Protocol(_) | Target::Ask | Target::Block => return None,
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

fn what_happens_in(space: &Space, config: &Config) -> String {
    match config.click_action_in(space) {
        ClickAction::Rules => {
            let default = config.default_browser_in(space);
            tr_with("Default browser: {0}", &[&config.label(default)])
        }
        _ => tr("Asks where to open links").into(),
    }
}

fn initial(name: &str) -> char {
    name.chars().next().unwrap_or('?')
}

fn browser_item(config: &Config, key: &str, shortcut: &str) -> Option<Item> {
    let browser = config.browsers.get(key)?;
    let label = config.label(key);
    Some(Item {
        target: Target::Browser(key.to_owned()),
        initial: initial(&label),
        label,
        shortcut: parse_shortcut(shortcut),
        icon: IconSource::Program(browser.command.clone()),
        has_private: launch::private_switch(browser).is_some(),
    })
}

fn app_items(url: &str, config: &Config, space: &Space) -> Vec<Item> {
    /// These mean something else while Ctrl is held, which can be the popup key.
    const RESERVED: [char; 4] = ['C', 'K', 'P', 'Q'];
    let mut used: HashSet<char> = config
        .popup_items_in(space)
        .iter()
        .filter_map(|p| parse_shortcut(&p.shortcut))
        .chain(RESERVED)
        .collect();
    apps::offers(config, space, url)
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
                label: tr_with("Open in {0}", &[&app.name]),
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
mod tests;
