//! Spaces, such as Work or Gaming: each has its own default browser, popup,
//! rules, and browsers and apps in use. One is always on.
//!
//! The settings of `Config` itself are those of the first space, `Config::home`.
//! The others have the same ones in `Space`. Older files may lack some, which are
//! then copied from the first space when reading.

use std::{collections::HashMap, sync::LazyLock};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    config::{lenient, lenient_list, ClickAction, Config, Modifier, PopupItem, Theme},
    schedule::{Moment, Schedule},
    sys,
};

/// Id of the first space.
pub const HOME: &str = "home";
const HOME_NAME: &str = "Home";
const FALLBACK_ICON: &str = "star";
const FALLBACK_COLOR: &str = "green";
/// Clocks are set back by an hour or two. More than that is a wrong clock.
const CLOCK_SLACK: i64 = 120;
/// The settings window reads the same file.
const LOOKS: &str = include_str!("../../../assets/spaces.json");

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub id: String,
    pub name: String,
    /// Names from `assets/spaces.json`.
    #[serde(deserialize_with = "lenient")]
    pub icon: String,
    #[serde(deserialize_with = "lenient")]
    pub color: String,
    /// Empty means that of the first space.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_browser: String,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub popup_items: Option<Vec<PopupItem>>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub default_click_action: Option<ClickAction>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub popup_enabled: Option<bool>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub popup_keybind: Option<Modifier>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub keybind_click_action: Option<ClickAction>,
    /// Keys of the browsers that are not used here.
    #[serde(
        deserialize_with = "lenient_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub unused_browsers: Vec<String>,
    #[serde(
        deserialize_with = "lenient_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub unused_apps: Vec<String>,
    /// Keys of the apps that open their links without asking. In the first space
    /// that is `LinkApp::always`.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub always_apps: Option<Vec<String>>,
    /// When it turns on by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Deserialize)]
struct Shade {
    dark: String,
    light: String,
}

#[derive(Default, Deserialize)]
struct Looks {
    icons: HashMap<String, String>,
    colors: serde_json::Map<String, Value>,
}

static KNOWN: LazyLock<Looks> = LazyLock::new(|| serde_json::from_str(LOOKS).unwrap_or_default());

/// An icon that suits the name, for spaces that have none yet.
fn icon_for(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match () {
        () if has(&["work", "office", "job"]) => "work",
        () if has(&["game", "gaming", "play"]) => "game",
        () if has(&["school", "study", "uni"]) => "study",
        () if has(&["personal", "private"]) => "person",
        () => FALLBACK_ICON,
    }
}

impl Space {
    pub fn is_home(&self) -> bool {
        self.id == HOME
    }

    /// The character for its icon in the icon font of Windows.
    pub fn glyph(&self) -> char {
        let code = |icon: &str| {
            let code = KNOWN.icons.get(icon)?;
            char::from_u32(u32::from_str_radix(code, 16).ok()?)
        };
        code(&self.icon)
            .or_else(|| code(FALLBACK_ICON))
            .unwrap_or('•')
    }

    /// As `0xRRGGBB`, readable on the background of `theme`.
    pub fn rgb(&self, theme: Theme) -> u32 {
        let shade = |color: &str| {
            let shade = Shade::deserialize(KNOWN.colors.get(color)?).ok()?;
            let text = match theme {
                Theme::Dark => shade.dark,
                Theme::Light => shade.light,
            };
            u32::from_str_radix(&text, 16).ok()
        };
        shade(&self.color)
            .or_else(|| shade(FALLBACK_COLOR))
            .unwrap_or_default()
    }

    /// Whether a link in the history was opened in this space. While there
    /// is only one, nothing is noted.
    pub fn has_opened(&self, noted: &str) -> bool {
        noted == self.id || self.is_home() && noted.is_empty()
    }

    /// The first space has a fixed id and nothing that differs from the shared
    /// settings, because those are its own.
    pub(crate) fn into_home(self) -> Self {
        let or = |text: String, other: &str| match text.trim() {
            "" => other.to_owned(),
            _ => text,
        };
        Self {
            id: HOME.into(),
            name: or(self.name, HOME_NAME),
            icon: or(self.icon, HOME),
            color: or(self.color, FALLBACK_COLOR),
            extra: self.extra,
            ..Self::default()
        }
    }
}

/// Give an icon and a colour to those without, such as former focus modes.
pub(crate) fn with_looks(spaces: Vec<Space>, home: &Space) -> Vec<Space> {
    let mut used: Vec<String> = spaces.iter().map(|s| s.color.clone()).collect();
    used.push(home.color.clone());
    spaces
        .into_iter()
        .map(|space| {
            let color = if space.color.is_empty() {
                let mut names = KNOWN.colors.keys();
                let free = names.find(|c| !used.contains(c));
                free.map_or_else(|| FALLBACK_COLOR.to_owned(), Clone::clone)
            } else {
                space.color
            };
            used.push(color.clone());
            let icon = match space.icon.as_str() {
                "" => icon_for(&space.name).to_owned(),
                _ => space.icon,
            };
            Space {
                icon,
                color,
                ..space
            }
        })
        .collect()
}

impl Config {
    /// All of them, the first space first.
    pub fn all_spaces(&self) -> impl Iterator<Item = &Space> {
        std::iter::once(&self.home).chain(&self.spaces)
    }

    /// The space that is on at `now`: the one picked by hand, else the one whose
    /// time it is.
    pub fn space_at(&self, now: Moment) -> &Space {
        self.picked_space(now)
            .unwrap_or_else(|| self.scheduled_space(now))
    }

    /// The first space whose time it is.
    fn scheduled_space(&self, now: Moment) -> &Space {
        let is_its_time = |s: &&Space| s.schedule.as_ref().is_some_and(|s| s.covers(now));
        self.spaces.iter().find(is_its_time).unwrap_or(&self.home)
    }

    /// The one picked by hand, until some space is next scheduled to begin or
    /// end. One that was deleted counts as not picked.
    fn picked_space(&self, now: Moment) -> Option<&Space> {
        let picked = self.all_spaces().find(|s| s.id == self.space)?;
        let mut changes = self
            .spaces
            .iter()
            .filter_map(|s| s.schedule.as_ref()?.next_change(self.picked_at));
        let is_over = changes.any(|at| at <= now.total());
        let is_odd = self.picked_at > now.total() + CLOCK_SLACK && self.has_timed_space();
        (!is_over && !is_odd).then_some(picked)
    }

    pub fn active_space(&self) -> &Space {
        // Asking for the time is pointless for most people.
        if self.spaces.is_empty() {
            return &self.home;
        }
        self.space_at(sys::local_moment())
    }

    /// With this space picked by hand. If it is its time anyway, nothing has to be
    /// remembered.
    pub fn picking(&self, id: &str, now: Moment) -> Self {
        let is_its_time = self.scheduled_space(now).id == id;
        Self {
            space: if is_its_time {
                String::new()
            } else {
                id.to_owned()
            },
            picked_at: if is_its_time { 0 } else { now.total() },
            ..self.clone()
        }
    }

    /// As if the user had just picked this space.
    pub fn in_space(&self, id: &str) -> Self {
        self.picking(id, sys::local_moment())
    }

    /// The one after the one that is on, for a key that goes through them all.
    pub fn next_space(&self) -> &Space {
        let active = &self.active_space().id;
        let mut after = self.all_spaces().skip_while(|s| s.id != *active).skip(1);
        after.next().unwrap_or(&self.home)
    }

    /// What to note in the history about the space that is on. Empty if there is
    /// only one.
    pub fn space_note(&self) -> &str {
        match self.spaces.is_empty() {
            true => "",
            false => &self.active_space().id,
        }
    }

    /// Minutes until another space may turn on by itself, if that can happen.
    pub fn minutes_to_change(&self, now: Moment) -> Option<u16> {
        let schedules = self.spaces.iter().filter_map(|s| s.schedule.as_ref());
        schedules
            .filter_map(|s| s.minutes_to_change(now.minute))
            .min()
    }

    /// Whether some space turns on by itself.
    pub fn has_timed_space(&self) -> bool {
        self.spaces.iter().any(|s| s.schedule.is_some())
    }

    /// Where links go in `space` when no rule says otherwise.
    pub fn default_browser_in<'a>(&'a self, space: &'a Space) -> &'a str {
        Some(space.default_browser.as_str())
            .filter(|key| self.browsers.contains_key(*key))
            .unwrap_or(&self.default_browser)
    }

    pub fn popup_items_in<'a>(&'a self, space: &'a Space) -> &'a [PopupItem] {
        space.popup_items.as_deref().unwrap_or(&self.popup_items)
    }

    pub fn click_action_in(&self, space: &Space) -> ClickAction {
        space
            .default_click_action
            .unwrap_or(self.default_click_action)
    }

    pub fn is_popup_on_in(&self, space: &Space) -> bool {
        space.popup_enabled.unwrap_or(self.popup_enabled)
    }

    /// Key to hold for the popup.
    pub fn popup_key_in(&self, space: &Space) -> Modifier {
        space.popup_keybind.unwrap_or(self.popup_keybind)
    }

    /// What to do if the popup was called with the key.
    pub fn key_action_in(&self, space: &Space) -> ClickAction {
        space
            .keybind_click_action
            .unwrap_or(self.keybind_click_action)
    }

    pub fn uses_browser(&self, key: &str, space: &Space) -> bool {
        let unused = match space.is_home() {
            true => &self.unused_browsers,
            false => &space.unused_browsers,
        };
        !unused.iter().any(|u| u == key)
    }

    pub fn uses_app(&self, key: &str, space: &Space) -> bool {
        let unused = match space.is_home() {
            true => &self.unused_apps,
            false => &space.unused_apps,
        };
        !unused.iter().any(|u| u == key)
    }

    /// Whether this app opens its links in `space` when no rule says otherwise.
    pub fn always_opens(&self, key: &str, space: &Space) -> bool {
        let is_always = match &space.always_apps {
            Some(keys) if !space.is_home() => keys.iter().any(|k| k == key),
            _ => self.apps.get(key).is_some_and(|a| a.always),
        };
        is_always && self.uses_app(key, space)
    }

    /// `space` with a value for every setting, so that later changes to the first
    /// space leave it alone.
    pub(crate) fn completed(&self, space: Space) -> Space {
        let always = || {
            let apps = self.apps.iter().filter(|(_, a)| a.always);
            apps.map(|(key, _)| key.clone()).collect()
        };
        Space {
            default_browser: match space.default_browser.is_empty() {
                true => self.default_browser.clone(),
                false => space.default_browser,
            },
            popup_items: space.popup_items.or_else(|| Some(self.popup_items.clone())),
            default_click_action: space
                .default_click_action
                .or(Some(self.default_click_action)),
            popup_enabled: space.popup_enabled.or(Some(self.popup_enabled)),
            popup_keybind: space.popup_keybind.or(Some(self.popup_keybind)),
            keybind_click_action: space
                .keybind_click_action
                .or(Some(self.keybind_click_action)),
            always_apps: space.always_apps.or_else(|| Some(always())),
            ..space
        }
    }

    /// Change the default browser of `space` only.
    pub fn with_default_browser(&self, key: &str, space: &Space) -> Self {
        if space.is_home() {
            return Self {
                default_browser: key.to_owned(),
                ..self.clone()
            };
        }
        let spaces = self.spaces.iter().map(|s| Space {
            default_browser: if s.id == space.id {
                key.to_owned()
            } else {
                s.default_browser.clone()
            },
            ..s.clone()
        });
        Self {
            spaces: spaces.collect(),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests;
