//! The routing decision, shared by the daemon and the shim's fallback.

use serde::{Deserialize, Serialize};

use crate::{
    config::{ClickAction, Config, Modifier},
    rules::{CompiledRules, Decision, Target},
    source::Source,
    weburl,
};

/// Reason in the history for a link whose browser was picked in the popup.
pub const CHOSEN_BY_HAND: &str = "Popup";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Modifiers {
    pub fn holds(self, key: Modifier) -> bool {
        match key {
            Modifier::Shift => self.shift,
            Modifier::Ctrl => self.ctrl,
            Modifier::Alt => self.alt,
        }
    }
}

/// What the browser extension asks for, instead of what the settings say about
/// clicks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wish {
    /// Show the popup.
    Ask,
    /// Only the rules count.
    Rules,
    Browser {
        key: String,
        is_private: bool,
    },
    App {
        key: String,
    },
}

impl Wish {
    /// `None` if it does not say where to.
    pub fn decision(&self) -> Option<Decision> {
        let (target, is_private) = match self {
            Self::Browser { key, is_private } => (Target::Browser(key.clone()), *is_private),
            Self::App { key } => (Target::App(key.clone()), false),
            Self::Ask | Self::Rules => return None,
        };
        Some(Decision {
            target,
            rule: None,
            is_private,
        })
    }
}

/// Everything captured at the moment of the click.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub url: String,
    pub source_app: Option<String>,
    /// Title of the window it was clicked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_title: Option<String>,
    pub modifiers: Modifiers,
    pub cursor: (i32, i32),
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wish: Option<Wish>,
}

impl Request {
    pub fn source(&self) -> Source<'_> {
        Source {
            app: self.source_app.as_deref(),
            title: self.source_title.as_deref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The scheme is not on the allow-list.
    Reject,
    Popup {
        url: String,
        /// Apply the rules if the popup is dismissed.
        fallback: bool,
    },
    /// A rule keeps it from opening.
    Block { url: String },
    Open {
        url: String,
        decision: Decision,
        reason: String,
    },
}

pub fn decide(request: &Request, config: &Config, rules: &CompiledRules) -> Action {
    if !weburl::is_safe(&request.url) {
        return Action::Reject;
    }
    match &request.wish {
        // What was asked for by hand still works while the rules are paused.
        Some(wish) if *wish != Wish::Rules => return grant(wish, request, config, rules),
        _ => {}
    }
    if config.paused {
        return Action::Open {
            url: request.url.clone(),
            decision: Decision {
                target: Target::Browser(
                    config.default_browser_in(config.active_space()).to_owned(),
                ),
                rule: None,
                is_private: false,
            },
            reason: "Paused".into(),
        };
    }
    let url = cleaned(&request.url, config);
    let popup = popup_mode(request, config);
    match apply_rules(url, request.source(), config, rules) {
        // Even before the popup, which would otherwise be a way around it.
        Action::Block { url } => Action::Block { url },
        Action::Open { url, .. } if popup.is_some() => Action::Popup {
            url,
            fallback: popup.unwrap_or_default(),
        },
        Action::Open { url, decision, .. }
            if decision.target == Target::Ask && config.is_popup_on_in(config.active_space()) =>
        {
            Action::Popup {
                url,
                fallback: false,
            }
        }
        action => action,
    }
}

fn grant(wish: &Wish, request: &Request, config: &Config, rules: &CompiledRules) -> Action {
    let url = match config.paused {
        true => request.url.clone(),
        false => cleaned(&request.url, config),
    };
    if !config.paused && rules.evaluate(&url, request.source(), config).target == Target::Block {
        return Action::Block { url };
    }
    match wish.decision() {
        Some(decision) => Action::Open {
            url,
            decision,
            reason: CHOSEN_BY_HAND.into(),
        },
        None => Action::Popup {
            url,
            fallback: false,
        },
    }
}

/// Whether a link clicked in a browser should leave it. `here` are the entries
/// that open in that same browser. Without a rule, a link stays where it is.
pub fn leaves(
    url: &str,
    source_app: Option<&str>,
    here: &[&str],
    config: &Config,
    rules: &CompiledRules,
) -> bool {
    if config.paused || !weburl::is_safe(url) {
        return false;
    }
    let decision = rules.evaluate(&cleaned(url, config), source_app, config);
    match &decision.target {
        Target::Browser(_) if decision.is_private => true,
        Target::Browser(key) => {
            decision.rule.is_some()
                && config
                    .resolve_browser(key)
                    .is_some_and(|(key, _)| !here.contains(&key))
        }
        Target::Ask => config.is_popup_on_in(config.active_space()),
        Target::Protocol(_) | Target::App(_) | Target::Block => true,
    }
}

/// Route by rules only, ignoring any popup setting. A rule that asks then means
/// the default browser, since there is nobody to ask.
pub fn apply_rules<'a>(
    url: String,
    source: impl Into<Source<'a>>,
    config: &Config,
    rules: &CompiledRules,
) -> Action {
    let decision = rules.evaluate(&url, source, config);
    if decision.target == Target::Block {
        return Action::Block { url };
    }
    open(url, decision, config)
}

/// Route a blocked link after all: to where the user asked, else by the other
/// rules.
pub fn apply_unblocked(
    url: String,
    request: &Request,
    config: &Config,
    rules: &CompiledRules,
) -> Action {
    if let Some(decision) = request.wish.as_ref().and_then(Wish::decision) {
        return Action::Open {
            url,
            decision,
            reason: CHOSEN_BY_HAND.into(),
        };
    }
    let decision = rules.evaluate_unblocked(&url, request.source(), config);
    open(url, decision, config)
}

fn open(url: String, decision: Decision, config: &Config) -> Action {
    let reason = decision.rule.and_then(|i| Some((i, config.rules.get(i)?)));
    // The settings read this back. The number alone would soon be wrong,
    // because rules move.
    let reason = reason.map_or_else(
        || "Default".into(),
        |(i, rule)| format!("Rule #{}: {}", i + 1, rule.condition()),
    );
    Action::Open {
        url,
        decision,
        reason,
    }
}

pub fn cleaned(url: &str, config: &Config) -> String {
    let url = match config.skip_redirects {
        true => weburl::skip_redirects(url),
        false => url.to_owned(),
    };
    match config.strip_params.enabled {
        true => weburl::strip_params(&url, &config.strip_params.params),
        false => url,
    }
}

/// `Some(fallback)` if the popup should be shown.
fn popup_mode(request: &Request, config: &Config) -> Option<bool> {
    if request.wish.is_some() {
        return None;
    }
    let space = config.active_space();
    if !config.is_popup_on_in(space) {
        return None;
    }
    if request.modifiers.holds(config.popup_key_in(space)) {
        return Some(config.key_action_in(space) == ClickAction::PopupFallback);
    }
    match config.click_action_in(space) {
        ClickAction::Rules => None,
        ClickAction::PopupOnly => Some(false),
        ClickAction::PopupFallback => Some(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ctrl: false,
        alt: false,
    };

    fn wish(config: &Config, url: &str, wish: Wish) -> Action {
        let request = Request {
            url: url.into(),
            // Held for the shortcut, or left over from Alt+click.
            modifiers: SHIFT,
            wish: Some(wish),
            ..Request::default()
        };
        decide(&request, config, &CompiledRules::new(&config.rules))
    }

    fn with_rules() -> Config {
        Config::parse(
            r#"{"browsers": {"one": {"command": "a.exe"}, "two": {"command": "b.exe"}},
                "default_browser": "one",
                "rules": [
                    {"type": "domain", "match": "two.test", "browser": "two"},
                    {"type": "domain", "match": "one.test", "browser": "one"},
                    {"type": "domain", "match": "hidden.test", "browser": "one", "private": true},
                    {"type": "domain", "match": "ask.test", "ask": true},
                    {"type": "domain", "match": "no.test", "block": true}
                ]}"#,
        )
        .unwrap()
    }

    #[test]
    fn a_wish_of_the_extension_beats_the_click_settings() {
        let config = with_rules();
        let ask = wish(&config, "https://two.test/", Wish::Ask);
        assert!(matches!(
            ask,
            Action::Popup {
                fallback: false,
                ..
            }
        ));
        let one = Wish::Browser {
            key: "one".into(),
            is_private: true,
        };
        let Action::Open { decision, .. } = wish(&config, "https://two.test/", one) else {
            panic!("not opened")
        };
        assert_eq!(decision.target, Target::Browser("one".into()));
        assert!(decision.is_private && decision.rule.is_none());
        let rules = wish(&config, "https://two.test/", Wish::Rules);
        assert!(matches!(rules, Action::Open { decision, .. } if decision.rule == Some(0)));
        let asks = wish(&config, "https://ask.test/", Wish::Rules);
        assert!(matches!(asks, Action::Popup { .. }));
        assert_eq!(
            wish(&config, "javascript:alert(1)", Wish::Ask),
            Action::Reject
        );
    }

    #[test]
    fn a_wish_does_not_get_around_a_block_unless_paused() {
        let config = with_rules();
        let app = || Wish::App { key: "x".into() };
        for w in [Wish::Ask, Wish::Rules, app()] {
            let action = wish(&config, "https://no.test/", w);
            assert!(matches!(action, Action::Block { .. }));
        }
        let paused = Config {
            paused: true,
            ..config
        };
        let action = wish(&paused, "https://no.test/", Wish::Ask);
        assert!(matches!(action, Action::Popup { .. }));
    }

    #[test]
    fn opening_a_blocked_link_anyway_keeps_what_was_picked() {
        let config = with_rules();
        let rules = CompiledRules::new(&config.rules);
        let open = |wish: Option<Wish>| {
            let request = Request {
                wish,
                ..Request::default()
            };
            match apply_unblocked("https://no.test/".into(), &request, &config, &rules) {
                Action::Open { decision, .. } => decision,
                other => panic!("{other:?}"),
            }
        };
        let picked = open(Some(Wish::Browser {
            key: "two".into(),
            is_private: true,
        }));
        assert_eq!(picked.target, Target::Browser("two".into()));
        assert!(picked.is_private);
        assert_eq!(open(Some(Wish::Ask)).target, Target::Browser("one".into()));
    }

    #[test]
    fn links_leave_a_browser_only_for_another_one() {
        let config = with_rules();
        let rules = CompiledRules::new(&config.rules);
        let leaves = |url: &str, here: &[&str], config: &Config| {
            super::leaves(url, Some("a.exe"), here, config, &rules)
        };
        assert!(leaves("https://two.test/", &["one"], &config));
        assert!(!leaves("https://two.test/", &["two"], &config));
        assert!(!leaves("https://one.test/", &["one"], &config));
        // No rule: the default browser is not a reason to leave.
        assert!(!leaves("https://other.test/", &["two"], &config));
        assert!(leaves("https://hidden.test/", &["one"], &config));
        assert!(leaves("https://no.test/", &["one"], &config));
        assert!(leaves("https://ask.test/", &["one"], &config));
        assert!(!leaves("mailto:a@two.test", &["one"], &config));
        let paused = Config {
            paused: true,
            ..config
        };
        assert!(!leaves("https://two.test/", &["one"], &paused));
    }

    #[test]
    fn requests_without_a_wish_look_as_before() {
        let text = serde_json::to_string(&Request::default()).unwrap();
        assert!(!text.contains("wish"));
        let wish = Wish::App { key: "x".into() };
        let request = Request {
            wish: Some(wish),
            ..Request::default()
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    }

    fn run(config: &Config, url: &str, modifiers: Modifiers) -> Action {
        let request = Request {
            url: url.into(),
            modifiers,
            ..Request::default()
        };
        decide(&request, config, &CompiledRules::new(&config.rules))
    }

    fn popup(fallback: bool) -> Action {
        Action::Popup {
            url: "https://a.com".into(),
            fallback,
        }
    }

    #[test]
    fn unsafe_urls_are_rejected_even_when_paused() {
        let c = Config {
            paused: true,
            ..Config::default()
        };
        assert_eq!(run(&c, "javascript:1", SHIFT), Action::Reject);
    }

    #[test]
    fn paused_bypasses_popup_rules_and_cleaning() {
        let mut c = Config {
            paused: true,
            default_browser: "d".into(),
            default_click_action: ClickAction::PopupOnly,
            ..Config::default()
        };
        c.strip_params.enabled = true;
        let Action::Open { url, reason, .. } = run(&c, "https://a.com/?utm_x=1", SHIFT) else {
            panic!("expected Open");
        };
        assert_eq!(
            (url.as_str(), reason.as_str()),
            ("https://a.com/?utm_x=1", "Paused")
        );
    }

    #[test]
    fn click_action_matrix() {
        use ClickAction::*;
        for (default, keybind, mods, expected) in [
            (Rules, PopupOnly, SHIFT, Some(false)),
            (Rules, PopupFallback, SHIFT, Some(true)),
            (PopupFallback, PopupOnly, SHIFT, Some(false)),
            (PopupOnly, PopupFallback, Modifiers::default(), Some(false)),
            (PopupFallback, PopupOnly, Modifiers::default(), Some(true)),
            (Rules, PopupOnly, Modifiers::default(), None),
        ] {
            let c = Config {
                default_click_action: default,
                keybind_click_action: keybind,
                ..Config::default()
            };
            let got = run(&c, "https://a.com", mods);
            match expected {
                Some(f) => assert_eq!(got, popup(f)),
                None => assert!(matches!(got, Action::Open { .. })),
            }
            let off = Config {
                popup_enabled: false,
                ..c
            };
            assert!(matches!(
                run(&off, "https://a.com", mods),
                Action::Open { .. }
            ));
        }
    }

    #[test]
    fn each_space_decides_when_the_popup_shows() {
        let work = crate::spaces::Space {
            id: "w".into(),
            popup_enabled: Some(false),
            default_browser: "b".into(),
            ..Default::default()
        };
        let c = Config {
            browsers: [("b".to_owned(), crate::config::Browser::default())].into(),
            spaces: vec![work.clone()],
            space: "w".into(),
            paused: true,
            ..Config::default()
        };
        let Action::Open { decision, .. } = run(&c, "https://a.com", SHIFT) else {
            panic!("expected Open");
        };
        assert_eq!(decision.target, Target::Browser("b".into()));
        let with = |space| Config {
            spaces: vec![space],
            paused: false,
            ..c.clone()
        };
        let is_open = |c: &Config| matches!(run(c, "https://a.com", SHIFT), Action::Open { .. });
        assert!(is_open(&with(work.clone())));
        let other_key = crate::spaces::Space {
            popup_enabled: Some(true),
            popup_keybind: Some(Modifier::Alt),
            ..work.clone()
        };
        assert!(is_open(&with(other_key)));
        let falls_back = crate::spaces::Space {
            popup_enabled: Some(true),
            keybind_click_action: Some(ClickAction::PopupFallback),
            ..work
        };
        assert_eq!(run(&with(falls_back), "https://a.com", SHIFT), popup(true));
    }

    #[test]
    fn only_the_configured_modifier_counts() {
        let c = Config {
            popup_keybind: Modifier::Alt,
            ..Config::default()
        };
        assert!(matches!(
            run(&c, "https://a.com", SHIFT),
            Action::Open { .. }
        ));
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(run(&c, "https://a.com", alt), popup(false));
    }

    #[test]
    fn cleaning_happens_before_rules() {
        let mut c = Config::default();
        c.strip_params.enabled = true;
        let Action::Open { url, .. } = run(&c, "https://a.com/?utm_x=1&b=2", Modifiers::default())
        else {
            panic!("expected Open");
        };
        assert_eq!(url, "https://a.com/?b=2");
    }

    #[test]
    fn a_rule_that_asks_shows_the_popup_if_it_is_on() {
        let mut c = Config {
            rules: vec![crate::config::Rule {
                pattern: "a.com".into(),
                ask: true,
                ..Default::default()
            }],
            ..Config::default()
        };
        assert_eq!(run(&c, "https://a.com", Modifiers::default()), popup(false));
        c.popup_enabled = false;
        assert!(matches!(
            run(&c, "https://a.com", Modifiers::default()),
            Action::Open { .. }
        ));
    }

    #[test]
    fn a_block_comes_before_the_popup_but_not_while_paused() {
        let rule = |browser: &str, block| crate::config::Rule {
            pattern: "a.com".into(),
            browser: browser.into(),
            block,
            ..Default::default()
        };
        let c = Config {
            rules: vec![rule("", true), rule("b", false)],
            ..Config::default()
        };
        let blocked = Action::Block {
            url: "https://a.com".into(),
        };
        assert_eq!(run(&c, "https://a.com", Modifiers::default()), blocked);
        assert_eq!(run(&c, "https://a.com", SHIFT), blocked);
        // Opening it anyway follows the other rules.
        let compiled = CompiledRules::new(&c.rules);
        let action = apply_unblocked("https://a.com".into(), &Request::default(), &c, &compiled);
        let Action::Open {
            decision, reason, ..
        } = action
        else {
            panic!("expected Open");
        };
        assert_eq!(decision.target, Target::Browser("b".into()));
        assert_eq!(reason, "Rule #2: a.com");
        // A rule above it wins, as always.
        let allowed = Config {
            rules: vec![rule("b", false), rule("", true)],
            ..Config::default()
        };
        let is_open = |c: &Config| {
            let action = run(c, "https://a.com", Modifiers::default());
            matches!(action, Action::Open { .. })
        };
        assert!(is_open(&allowed));
        assert!(is_open(&Config { paused: true, ..c }));
    }

    #[test]
    fn the_reason_names_the_rule() {
        use crate::config::{Rule, RuleKind};
        let rule = |kind, pattern: &str, app: &str, domain: &str| Rule {
            kind,
            pattern: pattern.into(),
            app: app.into(),
            domain: domain.into(),
            ..Rule::default()
        };
        let c = Config {
            rules: vec![
                rule(RuleKind::Domain, "other.com", "", ""),
                rule(RuleKind::AppDomain, "", "Slack.exe", "a.com"),
                rule(RuleKind::App, "Code.exe", "", ""),
                rule(RuleKind::Url, "a.com/x", "", ""),
            ],
            ..Config::default()
        };
        let compiled = CompiledRules::new(&c.rules);
        for (url, app, expected) in [
            ("https://a.com", "slack.exe", "Rule #2: Slack.exe a.com"),
            ("https://a.com", "Code.exe", "Rule #3: Code.exe"),
            ("https://a.com/x", "", "Rule #4: a.com/x"),
            ("https://a.com", "", "Default"),
        ] {
            let action = apply_rules(url.into(), Some(app), &c, &compiled);
            let Action::Open { reason, .. } = action else {
                panic!("expected Open");
            };
            assert_eq!(reason, expected);
        }
    }

    #[test]
    fn rules_see_the_link_behind_a_redirect() {
        let c = Config {
            skip_redirects: true,
            ..Config::default()
        };
        let link = "https://www.google.com/url?q=https://a.com";
        assert_eq!(cleaned(link, &c), "https://a.com");
        assert_eq!(cleaned(link, &Config::default()), link);
    }
}
