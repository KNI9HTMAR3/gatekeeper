//! Rules to suggest, from what the user keeps picking in the popup.
//!
//! Nothing is guessed from links that opened by themselves: only a choice made
//! by hand says where the user wants something.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{
    config::{ClickAction, Config},
    rules::{CompiledRules, Target},
    safelinks,
    spool::Entry,
};

/// Fewer choices could be chance.
const MIN_CHOICES: usize = 3;
/// An app opens all kinds of links, so it takes choices for different sites.
const MIN_SITES: usize = 3;
/// How many of the choices have to be the same.
const MIN_PERCENT: usize = 80;
/// More would be a list to work through rather than a hint.
const MAX_SUGGESTIONS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    /// Stays the same while the habit does, so that a "no" can be remembered.
    pub id: String,
    /// Host the rule is for, or empty if it is for `app`.
    pub site: String,
    pub app: String,
    /// Key of a browser, or empty if it is `open_app`.
    pub browser: String,
    pub open_app: String,
    /// How often this was picked, out of `total` choices.
    pub count: usize,
    pub total: usize,
}

struct Choice<'a> {
    entry: &'a Entry,
    site: String,
    /// Where it opens without a choice.
    usual: String,
}

/// Going by the space that is on. `choices` are links whose browser was picked by
/// hand, newest first.
pub fn suggestions(choices: &[Entry], config: &Config) -> Vec<Suggestion> {
    // With the popup on every click, a rule would change nothing.
    let space = config.active_space();
    if config.click_action_in(space) != ClickAction::Rules {
        return Vec::new();
    }
    let rules = CompiledRules::new(&config.rules);
    let open: Vec<_> = choices
        .iter()
        .filter(|entry| space.has_opened(&entry.space))
        .filter_map(|entry| {
            let host = safelinks::site(&entry.url)?;
            let site = host.strip_prefix("www.").unwrap_or(&host).to_owned();
            let decision = rules.evaluate(&entry.url, Some(entry.app.as_str()), config);
            let (Target::Browser(usual) | Target::App(usual)) = decision.target else {
                return None;
            };
            let is_open = decision.rule.is_none() && !is_named(&site, &entry.app, config);
            is_open.then_some(Choice { entry, site, usual })
        })
        .collect();

    let is_wanted = |s: &Suggestion| !config.dismissed_suggestions.contains(&s.id);
    let apps: Vec<_> = grouped(&open, |c| c.entry.app.to_lowercase())
        .into_values()
        .filter_map(|choices| for_app(&choices, config))
        .filter(is_wanted)
        .collect();
    let covered: BTreeSet<_> = apps.iter().map(|s| s.app.to_lowercase()).collect();
    let sites = grouped(&open, |c| c.site.clone())
        .into_values()
        .filter(|choices| {
            let is_covered = |c: &&Choice| covered.contains(&c.entry.app.to_lowercase());
            !choices.iter().all(is_covered)
        })
        .filter_map(|choices| for_site(&choices, config))
        .filter(is_wanted);

    let mut found: Vec<_> = apps.iter().cloned().chain(sites).collect();
    found.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
    found.truncate(MAX_SUGGESTIONS);
    found
}

/// Whether there is a rule for it already, even one that is turned off or waits
/// for another space or time.
fn is_named(site: &str, app: &str, config: &Config) -> bool {
    let is_it = |text: &String| {
        let text = text.trim();
        let text = text.strip_prefix("www.").unwrap_or(text);
        !text.is_empty() && (text.eq_ignore_ascii_case(site) || text.eq_ignore_ascii_case(app))
    };
    let mut rules = config.rules.iter();
    rules.any(|r| is_it(&r.pattern) || is_it(&r.domain))
}

fn grouped<'a, 'b>(
    choices: &'b [Choice<'a>],
    key: impl Fn(&Choice) -> String,
) -> BTreeMap<String, Vec<&'b Choice<'a>>> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for choice in choices {
        groups.entry(key(choice)).or_default().push(choice);
    }
    groups.remove("");
    groups
}

/// What was picked nearly every time, the last time included.
fn habit<'a>(choices: &[&Choice<'a>]) -> Option<(&'a str, usize)> {
    let target = choices.first()?.entry.target.as_str();
    let count = choices.iter().filter(|c| c.entry.target == target).count();
    let is_clear = count >= MIN_CHOICES && count * 100 >= choices.len() * MIN_PERCENT;
    // Otherwise it opens there anyway.
    let is_news = choices.iter().any(|c| c.usual != target);
    (is_clear && is_news).then_some((target, count))
}

fn for_site(choices: &[&Choice], config: &Config) -> Option<Suggestion> {
    let (target, count) = habit(choices)?;
    let (browser, open_app) = if config.browsers.contains_key(target) {
        (target, "")
    } else if config.apps.contains_key(target) {
        ("", target)
    } else {
        return None;
    };
    let site = &choices.first()?.site;
    Some(Suggestion {
        id: format!("site:{site}>{target}"),
        site: site.clone(),
        app: String::new(),
        browser: browser.into(),
        open_app: open_app.into(),
        count,
        total: choices.len(),
    })
}

fn for_app(choices: &[&Choice], config: &Config) -> Option<Suggestion> {
    let (target, count) = habit(choices)?;
    let sites: BTreeSet<_> = choices.iter().map(|c| &c.site).collect();
    if sites.len() < MIN_SITES || !config.browsers.contains_key(target) {
        return None;
    }
    let app = &choices.first()?.entry.app;
    Some(Suggestion {
        id: format!("app:{}>{target}", app.to_lowercase()),
        site: String::new(),
        app: app.clone(),
        browser: target.into(),
        open_app: String::new(),
        count,
        total: choices.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Browser, LinkApp, Rule, RuleKind};

    fn config() -> Config {
        let browsers = ["main", "edge", "work"].map(|k| (k.to_owned(), Browser::default()));
        Config {
            browsers: browsers.into_iter().collect(),
            apps: [("figma".to_owned(), LinkApp::default())].into(),
            default_browser: "main".into(),
            ..Config::default()
        }
    }

    fn picks(list: &[(&str, &str, &str)]) -> Vec<Entry> {
        list.iter()
            .map(|(url, app, target)| Entry::now(url, Some(app), "Popup", target))
            .collect()
    }

    fn ids(choices: &[Entry], config: &Config) -> Vec<String> {
        suggestions(choices, config)
            .into_iter()
            .map(|s| s.id)
            .collect()
    }

    const FIGMA: (&str, &str, &str) = ("https://www.figma.com/x", "", "edge");

    #[test]
    fn a_site_opened_the_same_way_again_and_again() {
        let c = config();
        assert!(ids(&picks(&[FIGMA; 2]), &c).is_empty());
        let found = suggestions(&picks(&[FIGMA; 3]), &c);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].site.as_str(), found[0].count), ("figma.com", 3));
        assert_eq!(found[0].browser, "edge");
        let in_app = picks(&[("https://figma.com/x", "", "figma"); 3]);
        assert_eq!(suggestions(&in_app, &c)[0].open_app, "figma");
    }

    #[test]
    fn choices_count_only_in_their_space() {
        let work = crate::spaces::Space {
            id: "w".into(),
            name: "Work".into(),
            ..Default::default()
        };
        let c = Config {
            spaces: vec![work],
            ..config()
        };
        let made = picks(&[FIGMA; 3]).into_iter().map(|e| e.in_space("w"));
        let made: Vec<_> = made.collect();
        assert!(ids(&made, &c).is_empty());
        assert_eq!(ids(&made, &c.in_space("w")).len(), 1);
        assert_eq!(ids(&picks(&[FIGMA; 3]), &c).len(), 1);
    }

    #[test]
    fn only_a_clear_and_current_habit_counts() {
        let c = config();
        let other = ("https://figma.com/y", "", "work");
        // The last choice was another one.
        assert!(ids(&picks(&[other, FIGMA, FIGMA, FIGMA, FIGMA]), &c).is_empty());
        assert!(ids(&picks(&[FIGMA, FIGMA, FIGMA, other]), &c).is_empty());
        assert_eq!(
            ids(&picks(&[FIGMA, FIGMA, FIGMA, FIGMA, other]), &c).len(),
            1
        );
    }

    #[test]
    fn nothing_that_would_change_nothing() {
        let c = config();
        let to = |target| picks(&[("https://a.test/", "", target); 5]);
        assert!(ids(&to("main"), &c).is_empty());
        assert!(ids(&to("deleted"), &c).is_empty());
        let mut in_app = config();
        in_app.apps[0] = LinkApp {
            sites: vec!["a.test".into()],
            link: "figma://{path}".into(),
            always: true,
            ..LinkApp::default()
        };
        assert!(ids(&to("figma"), &in_app).is_empty());
        assert_eq!(ids(&to("main"), &in_app).len(), 1);
        let always_asks = Config {
            default_click_action: ClickAction::PopupOnly,
            ..config()
        };
        assert!(ids(&to("edge"), &always_asks).is_empty());
    }

    #[test]
    fn rules_and_a_no_are_respected() {
        let figma = picks(&[FIGMA; 5]);
        let with = |rule| Config {
            rules: vec![rule],
            ..config()
        };
        let site = |pattern: &str| Rule {
            kind: RuleKind::Domain,
            pattern: pattern.into(),
            ask: true,
            ..Rule::default()
        };
        assert!(ids(&figma, &with(site("figma.com"))).is_empty());
        let off = Rule {
            enabled: false,
            ..site("www.Figma.com")
        };
        assert!(ids(&figma, &with(off)).is_empty());
        assert_eq!(ids(&figma, &with(site("other.com"))).len(), 1);
        let dismissed = Config {
            dismissed_suggestions: vec!["site:figma.com>edge".into()],
            ..config()
        };
        assert!(ids(&figma, &dismissed).is_empty());
    }

    #[test]
    fn an_app_replaces_the_sites_opened_from_it() {
        let c = config();
        let slack = |url| (url, "Slack.exe", "work");
        let mut list = vec![slack("https://a.test/"); 3];
        assert_eq!(ids(&picks(&list), &c), ["site:a.test>work"]);
        list.extend([slack("https://b.test/"), slack("https://c.test/")]);
        let found = suggestions(&picks(&list), &c);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].app.as_str(), found[0].total), ("Slack.exe", 5));
        let dismissed = Config {
            dismissed_suggestions: vec![found[0].id.clone()],
            ..config()
        };
        assert_eq!(ids(&picks(&list), &dismissed), ["site:a.test>work"]);
    }

    #[test]
    fn only_the_strongest_few() {
        let hosts = ["a", "b", "c", "d"].map(|h| format!("https://{h}.test/"));
        let list: Vec<_> = hosts
            .iter()
            .enumerate()
            .flat_map(|(i, url)| vec![(url.as_str(), "", "edge"); 3 + i])
            .collect();
        let found = ids(&picks(&list), &config());
        assert_eq!(
            found,
            ["d", "c", "b"].map(|h| format!("site:{h}.test>edge"))
        );
    }
}
