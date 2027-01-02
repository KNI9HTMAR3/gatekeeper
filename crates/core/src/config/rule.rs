//! What a rule says, and how a choice in the popup becomes one.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::Config;
use crate::{
    schedule::{Moment, Schedule},
    spaces::Space,
    sys,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    #[default]
    Domain,
    App,
    #[serde(rename = "app+domain")]
    AppDomain,
    Protocol,
    Url,
    Glob,
    Regex,
    /// Written by a newer version; kept on disk but never matched.
    #[serde(untagged)]
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub enabled: bool,
    #[serde(rename = "type")]
    pub kind: RuleKind,
    #[serde(rename = "match", skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    /// Optional extra condition for every kind; required for `app+domain`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// Part of the title of the window the link is clicked in. Optional for every
    /// kind.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub domain: String,
    pub browser: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub protocol: String,
    /// Open in this app instead of `browser`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub open_app: String,
    /// Show the popup instead of opening `browser`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ask: bool,
    /// Do not open these links.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub block: bool,
    /// Open in a private window of `browser`, or not at all.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Ids of the spaces it is for. Empty means all of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<String>,
    /// When it applies, if not always.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Rule {
    /// Whether both look for the same links, whatever they do with them.
    fn has_condition_of(&self, other: &Self) -> bool {
        self.kind == other.kind
            // Case matters in a regex: `\d` is not `\D`.
            && (self.pattern == other.pattern
                || self.kind != RuleKind::Regex
                    && self.pattern.eq_ignore_ascii_case(&other.pattern))
            && self.domain.eq_ignore_ascii_case(&other.domain)
            && self.app.eq_ignore_ascii_case(&other.app)
            && self.title.eq_ignore_ascii_case(&other.title)
    }

    /// Whether it is for certain spaces. Those come before the ones for all.
    pub fn is_for_a_space(&self) -> bool {
        !self.spaces.is_empty()
    }

    /// Whether it applies only in some spaces or at some times.
    pub fn is_limited(&self) -> bool {
        !self.spaces.is_empty() || self.schedule.is_some()
    }

    /// Whether it applies in this space and at this time.
    pub fn applies(&self, space: &Space, now: Moment) -> bool {
        (self.spaces.is_empty() || self.spaces.contains(&space.id))
            && self.schedule.as_ref().is_none_or(|s| s.covers(now))
    }

    fn domain(&self) -> Option<&str> {
        match self.kind {
            RuleKind::Domain => Some(&self.pattern),
            RuleKind::AppDomain => Some(&self.domain),
            _ => None,
        }
    }

    /// Whether this blocks some of the links that `new` is for, going by the
    /// domain where both have one.
    fn blocks_some_of(&self, new: &Self) -> bool {
        let covers = |broad: &str, narrow: &str| {
            let (broad, narrow) = (broad.to_lowercase(), narrow.to_lowercase());
            broad == narrow || narrow.ends_with(&format!(".{broad}"))
        };
        self.block
            && self.enabled
            && match (self.domain(), new.domain()) {
                (Some(a), Some(b)) => covers(a, b) || covers(b, a),
                _ => true,
            }
    }

    /// The app and the link it applies to, as the settings show them.
    pub fn condition(&self) -> String {
        let (app, link) = match self.kind {
            RuleKind::App => (&self.pattern, ""),
            RuleKind::AppDomain => (&self.app, self.domain.as_str()),
            _ => (&self.app, self.pattern.as_str()),
        };
        format!("{app} {link}").trim().to_owned()
    }
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            id: String::new(),
            enabled: true,
            kind: RuleKind::default(),
            pattern: String::new(),
            app: String::new(),
            title: String::new(),
            domain: String::new(),
            browser: String::new(),
            protocol: String::new(),
            open_app: String::new(),
            ask: false,
            block: false,
            private: false,
            spaces: Vec::new(),
            schedule: None,
            extra: Map::new(),
        }
    }
}

impl Config {
    /// Put a rule first, replacing one with the same condition. If there are
    /// several spaces, it is for the one that is on. If there is one for just this
    /// space or time already, that one changes instead. Nothing gets ahead of a
    /// rule that blocks some of the same links.
    pub fn with_remembered(&self, rule: Rule) -> Self {
        let now = sys::local_moment();
        let space = self.space_at(now);
        let is_alike = |r: &&Rule| r.has_condition_of(&rule);
        // A choice in one space says nothing about the others.
        let is_own = |r: &Rule| self.spaces.is_empty() || r.is_for_a_space();
        let own = self
            .rules
            .iter()
            .filter(is_alike)
            .find(|r| r.enabled && r.is_limited() && is_own(r) && r.applies(space, now));
        let (new, limited, others) = if let Some(own) = own {
            let changed = Rule {
                id: own.id.clone(),
                spaces: own.spaces.clone(),
                schedule: own.schedule.clone(),
                ..rule.clone()
            };
            let others = self.rules.iter().filter(|r| !std::ptr::eq(*r, own));
            (changed, Vec::new(), others.cloned().collect::<Vec<_>>())
        } else {
            let spaces = match self.spaces.is_empty() {
                true => Vec::new(),
                false => vec![space.id.clone()],
            };
            let new = Rule {
                spaces,
                ..rule.clone()
            };
            // First, so that it wins over broader rules the user just overrode,
            // but not over those that are only for another space or time.
            let (limited, others): (Vec<_>, Vec<_>) = self
                .rules
                .iter()
                .cloned()
                .partition(|r| r.is_limited() && r.has_condition_of(&rule));
            // A rule for an app leaves other links to the rules after it.
            let is_replaced = |r: &Rule| {
                !new.is_limited() && r.has_condition_of(&rule) && r.open_app == rule.open_app
            };
            let kept = others.into_iter().filter(|r| !is_replaced(r)).collect();
            (new, limited, kept)
        };
        let last_block = others.iter().rposition(|r| r.blocks_some_of(&new));
        let (above, below) = others.split_at(last_block.map_or(0, |i| i + 1));
        let rules = [&limited, above, &[new], below].concat();
        Self {
            rules,
            ..self.clone()
        }
        .normalized()
    }
}
