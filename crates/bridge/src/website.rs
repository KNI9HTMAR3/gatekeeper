//! What the rules do with the website in the browser, and changing that.

use betterlink_core::i18n::tr;
use betterlink_core::{
    config::{Config, Rule, RuleKind},
    route::{self, Wish},
    rules::{CompiledRules, Decision, Target},
    weburl,
};
use serde_json::{json, Value};

/// The page and the browser it is open in.
pub struct Visit<'a> {
    pub url: &'a str,
    /// The browser, as rules name it.
    pub app: Option<&'a str>,
    /// Entries that open in it.
    pub here: &'a [&'a str],
}

impl Visit<'_> {
    fn decision(&self, config: &Config, rules: &CompiledRules) -> Decision {
        rules.evaluate(&route::cleaned(self.url, config), self.app, config)
    }
}

/// The website a rule made in the browser is for. Without `www.`, it covers both.
fn domain(url: &str) -> Option<String> {
    let host = weburl::host(url)?;
    // Rules cannot name addresses such as [::1].
    (!host.starts_with('[')).then(|| without_www(&host).to_owned())
}

fn without_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

fn is_for(rule: &Rule, domain: &str) -> bool {
    without_www(&rule.pattern.trim().to_lowercase()) == domain
}

fn name_of(target: &Target, config: &Config) -> String {
    match target {
        Target::Browser(key) => config
            .resolve_browser(key)
            .map(|(key, _)| config.label(key))
            .unwrap_or_default(),
        Target::App(key) => config.apps.get(key).map_or(key, |a| &a.name).clone(),
        Target::Protocol(prefix) => prefix.clone(),
        Target::Ask | Target::Block => String::new(),
    }
}

/// Where the rules want this page, if not here. `null` if it may stay, and also
/// if a rule asks, because the answer may well have been this browser.
pub fn belongs(visit: &Visit, config: &Config, rules: &CompiledRules) -> Value {
    if !route::leaves(visit.url, visit.app, visit.here, config, rules) {
        return Value::Null;
    }
    let decision = visit.decision(config, rules);
    match decision.target {
        Target::Ask => Value::Null,
        target => json!({
            "name": name_of(&target, config),
            "isPrivate": decision.is_private,
            "isBlocked": target == Target::Block,
        }),
    }
}

/// Whether the panel may delete a rule: one that is plainly for this website,
/// and not also for other spaces or a certain time.
fn is_simple(rule: &Rule, config: &Config) -> bool {
    let is_only_here = match config.spaces.is_empty() {
        true => rule.spaces.is_empty(),
        false => rule.spaces.len() == 1,
    };
    rule.kind == RuleKind::Domain && rule.app.is_empty() && rule.schedule.is_none() && is_only_here
}

/// For the tab about the website.
pub fn describe(visit: &Visit, config: &Config, rules: &CompiledRules) -> Value {
    let Some(domain) = domain(visit.url) else {
        return Value::Null;
    };
    let decision = visit.decision(config, rules);
    let rule = decision.rule.and_then(|i| config.rules.get(i));
    let is_own = rule.is_some_and(|r| is_simple(r, config) && is_for(r, &domain));
    let (kind, key) = match &decision.target {
        Target::Browser(key) => ("browser", key.as_str()),
        Target::App(key) => ("app", key.as_str()),
        Target::Protocol(_) => ("protocol", ""),
        Target::Ask => ("ask", ""),
        Target::Block => ("block", ""),
    };
    let space = config.active_space();
    json!({
        "domain": domain,
        "kind": kind,
        "key": key,
        "name": name_of(&decision.target, config),
        "isPrivate": decision.is_private,
        "standard": config.label(config.default_browser_in(space)),
        "rule": rule.map(|r| json!({
            "id": r.id,
            "condition": r.condition(),
            "isOwn": is_own,
            "isTimed": r.schedule.is_some(),
            "spaces": config
                .all_spaces()
                .filter(|s| r.spaces.contains(&s.id))
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
        })),
    })
}

/// With a rule that this website always opens there.
pub fn remembering(
    url: &str,
    app: Option<&str>,
    wish: &Wish,
    config: &Config,
) -> Result<Config, String> {
    let pattern = domain(url).ok_or(tr("There can be no rule for this address."))?;
    // Those it replaces. Otherwise they would count again once it is deleted.
    let space = &config.active_space().id;
    let is_old = |r: &Rule| {
        r.enabled
            && is_simple(r, config)
            && is_for(r, &pattern)
            && (r.spaces.is_empty() || r.spaces.contains(space))
    };
    let rules = config.rules.iter().filter(|r| !is_old(r)).cloned();
    let config = Config {
        rules: rules.collect(),
        ..config.clone()
    };
    let rule = Rule {
        kind: RuleKind::Domain,
        pattern,
        ..Rule::default()
    };
    let rule = match wish {
        Wish::Browser { key, is_private } => Rule {
            browser: key.clone(),
            private: *is_private,
            ..rule
        },
        Wish::App { key } => Rule {
            open_app: key.clone(),
            ..rule
        },
        Wish::Ask => Rule { ask: true, ..rule },
        Wish::Rules => return Err(tr("A rule needs to know where to.").into()),
    };
    let next = config.with_remembered(rule);
    let decision = CompiledRules::new(&next.rules).evaluate(url, app, &next);
    if decision.target == Target::Block {
        return Err(tr("Another rule blocks this website. Change that one in Betterlink.").into());
    }
    Ok(next)
}

/// Without that rule, if the panel may delete it.
pub fn forgetting(id: &str, config: &Config) -> Result<Config, String> {
    let is_it = |r: &Rule| r.id == id && is_simple(r, config);
    if !config.rules.iter().any(is_it) {
        return Err(tr("Change this rule in Betterlink.").into());
    }
    let rules = config.rules.iter().filter(|r| !is_it(r)).cloned().collect();
    Ok(Config {
        rules,
        ..config.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use betterlink_core::spaces::Space;

    fn config(rules: &str) -> Config {
        let text = format!(
            r#"{{"browsers": {{"one": {{"command": "a.exe", "display_name": "One"}},
                             "two": {{"command": "b.exe", "display_name": "Two"}}}},
                "default_browser": "one", "apps_found": true, "rules": {rules}}}"#
        );
        Config::parse(&text).unwrap()
    }

    fn visit(url: &str) -> Visit<'_> {
        Visit {
            url,
            app: Some("a.exe"),
            here: &["one"],
        }
    }

    fn about(url: &str, config: &Config) -> Value {
        describe(&visit(url), config, &CompiledRules::new(&config.rules))
    }

    fn placed(url: &str, config: &Config) -> Value {
        belongs(&visit(url), config, &CompiledRules::new(&config.rules))
    }

    fn remember(url: &str, wish: &Wish, config: &Config) -> Result<Config, String> {
        remembering(url, Some("a.exe"), wish, config)
    }

    fn browser(key: &str) -> Wish {
        Wish::Browser {
            key: key.into(),
            is_private: false,
        }
    }

    #[test]
    fn says_what_happens_to_a_website() {
        let config = config(
            r#"[{"type": "domain", "match": "www.two.test", "browser": "two", "private": true},
                {"type": "domain", "match": "ask.test", "ask": true},
                {"type": "domain", "match": "no.test", "block": true}]"#,
        );
        let two = about("https://two.test/a", &config);
        // That rule is only for the address with www.
        assert_eq!(two["rule"], Value::Null);
        assert_eq!(
            (&two["name"], &two["standard"]),
            (&json!("One"), &json!("One"))
        );
        let two = about("https://www.two.test/a", &config);
        assert_eq!(two["domain"], "two.test");
        assert_eq!(two["name"], "Two");
        assert_eq!(two["isPrivate"], true);
        assert_eq!(two["rule"]["isOwn"], true);
        // It is for a website above this one.
        let sub = about("https://sub.ask.test/", &config);
        assert_eq!(
            (&sub["kind"], &sub["rule"]["isOwn"]),
            (&json!("ask"), &json!(false))
        );
        assert_eq!(about("https://no.test/", &config)["kind"], "block");
        assert_eq!(about("about:blank", &config), Value::Null);
    }

    #[test]
    fn says_where_a_page_belongs() {
        let config = config(
            r#"[{"type": "domain", "match": "two.test", "browser": "two"},
                {"type": "domain", "match": "one.test", "browser": "one"},
                {"type": "domain", "match": "ask.test", "ask": true},
                {"type": "domain", "match": "no.test", "block": true}]"#,
        );
        assert_eq!(placed("https://two.test/", &config)["name"], "Two");
        for stays in ["https://one.test/", "https://ask.test/", "https://x.test/"] {
            assert_eq!(placed(stays, &config), Value::Null, "{stays}");
        }
        assert_eq!(placed("https://no.test/", &config)["isBlocked"], true);
        let paused = Config {
            paused: true,
            ..config
        };
        assert_eq!(placed("https://two.test/", &paused), Value::Null);
    }

    #[test]
    fn a_rule_can_be_made_changed_and_deleted_again() {
        let url = "https://www.new.test/page?q=1";
        let config = config("[]");
        let first = remember(url, &browser("two"), &config).unwrap();
        assert_eq!(first.rules[0].pattern, "new.test");
        assert_eq!(about(url, &first)["key"], "two");
        assert_eq!(about(url, &first)["rule"]["isOwn"], true);

        let second = remember(url, &Wish::Ask, &first).unwrap();
        assert_eq!(second.rules.len(), 1);
        assert_eq!(about(url, &second)["kind"], "ask");

        let none = forgetting(&second.rules[0].id, &second).unwrap();
        assert!(none.rules.is_empty());
        assert!(forgetting("gone", &none).is_err());
        assert!(remember(url, &Wish::Rules, &none).is_err());
        assert!(remember("about:blank", &Wish::Ask, &none).is_err());
        assert!(remember("http://[::1]/", &Wish::Ask, &none).is_err());
    }

    #[test]
    fn a_new_rule_leaves_no_older_one_behind() {
        let config = config(
            r#"[{"type": "domain", "match": "www.new.test", "browser": "one"},
                {"type": "domain", "match": "new.test", "open_app": "notes"},
                {"type": "domain", "match": "new.test", "app": "x.exe", "browser": "one"}]"#,
        );
        let next = remember("https://new.test/", &browser("two"), &config).unwrap();
        // The one for a certain program is something else.
        assert_eq!(next.rules.len(), 2);
        assert_eq!(about("https://new.test/", &next)["key"], "two");
    }

    #[test]
    fn a_rule_for_all_spaces_is_not_deleted_from_one() {
        let config = Config {
            spaces: vec![Space {
                id: "w".into(),
                name: "Work".into(),
                ..Space::default()
            }],
            ..config(r#"[{"id": "x", "type": "domain", "match": "two.test", "browser": "two"}]"#)
        };
        let url = "https://two.test/";
        assert_eq!(about(url, &config)["rule"]["isOwn"], false);
        assert!(forgetting("x", &config).is_err());
        let next = remember(url, &browser("one"), &config).unwrap();
        assert_eq!(next.rules.len(), 2);
        assert_eq!(about(url, &next)["rule"]["isOwn"], true);
        assert_eq!(about(url, &next.in_space("w"))["key"], "two");
    }

    #[test]
    fn says_so_if_another_rule_blocks_the_website() {
        let config = config(r#"[{"type": "domain", "match": "no.test", "block": true}]"#);
        assert!(remember("https://sub.no.test/", &browser("two"), &config).is_err());
        // Its own rule is simply replaced.
        assert!(remember("https://no.test/", &browser("two"), &config).is_ok());
    }

    #[test]
    fn leaves_other_rules_to_the_settings() {
        for rule in [
            r#"{"id": "x", "type": "glob", "match": "*two*", "browser": "two"}"#,
            r#"{"id": "x", "type": "domain", "match": "two.test", "app": "a.exe", "browser": "two"}"#,
            r#"{"id": "x", "type": "domain", "match": "two.test", "browser": "two", "spaces": ["a", "b"]}"#,
        ] {
            assert!(
                forgetting("x", &config(&format!("[{rule}]"))).is_err(),
                "{rule}"
            );
        }
    }
}
