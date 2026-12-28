//! The routing decision, shared by the daemon and the shim's fallback.

use serde::{Deserialize, Serialize};

use crate::{
    config::{ClickAction, Config, Modifier},
    rules::{CompiledRules, Decision, Target},
    weburl,
};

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

/// Everything captured at the moment of the click.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub url: String,
    pub source_app: Option<String>,
    pub modifiers: Modifiers,
    pub cursor: (i32, i32),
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
    if config.paused {
        return Action::Open {
            url: request.url.clone(),
            decision: Decision {
                target: Target::Browser(config.default_browser.clone()),
                rule: None,
            },
            reason: "Paused".into(),
        };
    }
    let url = cleaned(&request.url, config);
    if let Some(fallback) = popup_mode(request, config) {
        return Action::Popup { url, fallback };
    }
    match apply_rules(url, request.source_app.as_deref(), config, rules) {
        Action::Open { url, decision, .. }
            if decision.target == Target::Ask && config.popup_enabled =>
        {
            Action::Popup {
                url,
                fallback: false,
            }
        }
        action => action,
    }
}

/// Route by rules only, ignoring any popup setting. A rule that asks then means
/// the default browser, since there is nobody to ask.
pub fn apply_rules(
    url: String,
    source_app: Option<&str>,
    config: &Config,
    rules: &CompiledRules,
) -> Action {
    let decision = rules.evaluate(&url, source_app, config);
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
    if !config.popup_enabled {
        return None;
    }
    if request.modifiers.holds(config.popup_keybind) {
        return Some(config.keybind_click_action == ClickAction::PopupFallback);
    }
    match config.default_click_action {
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
