//! Rule compilation and evaluation. The router and the settings rule tester
//! both use this, so they cannot disagree.

use std::collections::HashMap;

use regex::{Regex, RegexBuilder};

use crate::{
    apps,
    config::{Config, Rule, RuleKind},
    schedule::{Moment, Schedule},
    spaces::Space,
    sys, weburl,
};

const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// Script-like schemes, plus http(s), which would route straight back to us.
const BLOCKED_TARGET_SCHEMES: [&str; 6] =
    ["javascript", "data", "vbscript", "file", "http", "https"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Browser key as written in the rule; may need `Config::resolve_browser`.
    Browser(String),
    /// Prefix the URL is appended to, e.g. `steam://openurl/`.
    Protocol(String),
    /// Key into `Config::apps`.
    App(String),
    /// Let the user pick in the popup.
    Ask,
    /// Open nothing.
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub target: Target,
    /// Index into `Config::rules`, or `None` for the default browser.
    pub rule: Option<usize>,
    /// Only ever in a private window, and without a trace in the history.
    pub is_private: bool,
}

impl Decision {
    /// Id of the rule that decided, or an empty string.
    pub fn rule_id<'a>(&self, config: &'a Config) -> &'a str {
        let rule = self.rule.and_then(|i| config.rules.get(i));
        rule.map_or("", |r| &r.id)
    }

    /// What to tell the user if nothing opened.
    pub fn failure(&self) -> &'static str {
        if self.is_private {
            "No private window could be opened for this link."
        } else {
            "No browser could open this link."
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    pub index: usize,
    pub message: String,
}

#[derive(Debug)]
enum Pattern {
    Regex(Regex),
    /// Lower-cased prefix that must end at a URL delimiter.
    Prefix(String),
}

/// Indexed rules. The lowest matching index wins, exactly as if the list were
/// scanned from top to bottom, once for the space that is on and once for all.
#[derive(Debug, Default)]
pub struct CompiledRules {
    by_host: HashMap<String, Vec<usize>>,
    by_app: HashMap<String, Vec<usize>>,
    patterns: Vec<(usize, Pattern)>,
    /// Lower-cased app condition per rule; empty means any app.
    app_conditions: Vec<String>,
    /// Rules that apply only in some spaces or at some times.
    limits: Vec<Option<Rule>>,
    targets: Vec<Target>,
    is_private: Vec<bool>,
    errors: Vec<RuleError>,
}

impl CompiledRules {
    pub fn new(rules: &[Rule]) -> Self {
        let mut out = Self {
            app_conditions: rules.iter().map(|r| r.app.trim().to_lowercase()).collect(),
            limits: rules
                .iter()
                .map(|r| r.is_limited().then(|| r.clone()))
                .collect(),
            targets: rules.iter().map(target_of).collect(),
            is_private: rules.iter().map(|r| r.private).collect(),
            ..Self::default()
        };
        for (index, rule) in rules.iter().enumerate().filter(|(_, r)| r.enabled) {
            if let Err(message) = out.add(index, rule) {
                out.errors.push(RuleError { index, message });
            }
        }
        out
    }

    pub fn errors(&self) -> &[RuleError] {
        &self.errors
    }

    fn add(&mut self, index: usize, rule: &Rule) -> Result<(), String> {
        if let Some(problem) = rule.schedule.as_ref().and_then(Schedule::problem) {
            return Err(problem.into());
        }
        match &rule.kind {
            RuleKind::Domain => self.add_host(index, &rule.pattern),
            RuleKind::AppDomain => {
                if rule.app.trim().is_empty() {
                    return Err("App is required".into());
                }
                self.add_host(index, &rule.domain)
            }
            RuleKind::Protocol => {
                if !rule.ask && !rule.block {
                    validate_protocol(&rule.protocol)?;
                }
                self.add_host(index, &rule.pattern)
            }
            RuleKind::App => {
                let app = rule.pattern.trim().to_lowercase();
                if app.is_empty() {
                    return Err("App is required".into());
                }
                self.by_app.entry(app).or_default().push(index);
                Ok(())
            }
            RuleKind::Url | RuleKind::Glob | RuleKind::Regex => {
                let pattern = compile_pattern(&rule.kind, rule.pattern.trim())?;
                self.patterns.push((index, pattern));
                Ok(())
            }
            RuleKind::Other(kind) => Err(format!("Unknown rule type \"{kind}\"")),
        }
    }

    fn add_host(&mut self, index: usize, raw: &str) -> Result<(), String> {
        let host = raw.trim().trim_matches('.').to_lowercase();
        if host.is_empty() {
            return Err("Domain is required".into());
        }
        if host.contains(['/', ':', '*', ' ']) {
            return Err("Enter only a domain, such as example.com".into());
        }
        // Same normalization as for links, e.g. `bücher.de` -> `xn--bcher-kva.de`.
        let Some(host) = weburl::host(&format!("http://{host}/")) else {
            return Err("This is not a valid domain".into());
        };
        self.by_host.entry(host).or_default().push(index);
        Ok(())
    }

    fn app_ok(&self, index: usize, app: &str) -> bool {
        let wanted = &self.app_conditions[index];
        wanted.is_empty() || wanted == app
    }

    /// A rule that leads to an app covers only the links which that app can
    /// open. For others the search goes on. One whose app was deleted still
    /// matches and then falls back to the default browser.
    fn target_ok(&self, index: usize, url: &str, config: &Config) -> bool {
        let Target::App(key) = &self.targets[index] else {
            return true;
        };
        let app = config.apps.get(key);
        app.is_none_or(|a| apps::can_open(a, url))
    }

    /// The rule that decides among those for which `is_wanted` holds, if any. The
    /// ones for certain spaces come before the ones for all, except that nothing
    /// gets around a block further up.
    fn find(
        &self,
        url: &str,
        source_app: Option<&str>,
        config: &Config,
        now: Moment,
        is_wanted: impl Fn(&Target) -> bool,
    ) -> Option<usize> {
        let space = config.space_at(now);
        let app = source_app.unwrap_or_default().to_lowercase();
        let first = |is_own: bool| {
            self.first(url, &app, |i| {
                let limit = self.limits[i].as_ref();
                limit.is_some_and(Rule::is_for_a_space) == is_own
                    && is_wanted(&self.targets[i])
                    && self.app_ok(i, &app)
                    && limit.is_none_or(|r| r.applies(space, now))
                    && self.target_ok(i, url, config)
            })
        };
        match (first(true), first(false)) {
            (Some(own), Some(shared)) if shared < own && self.targets[shared] == Target::Block => {
                Some(shared)
            }
            (own, shared) => own.or(shared),
        }
    }

    /// The first rule that matches the link and for which `is_ok` holds.
    fn first(&self, url: &str, app: &str, is_ok: impl Fn(usize) -> bool) -> Option<usize> {
        // An unknown source has an empty name, which no rule can have.
        let by_app = self.by_app.get(app);
        let mut best = by_app.and_then(|v| v.iter().copied().find(|&i| is_ok(i)));
        let lower = |best: Option<usize>, i: usize| Some(best.map_or(i, |b| b.min(i)));

        if let Some(host) = weburl::host(url) {
            for suffix in host_suffixes(&host) {
                let hit = self
                    .by_host
                    .get(suffix)
                    .and_then(|v| v.iter().copied().find(|&i| is_ok(i)));
                if let Some(i) = hit {
                    best = lower(best, i);
                }
            }
        }
        let pattern_hit = self
            .patterns
            .iter()
            .take_while(|(i, _)| best.is_none_or(|b| *i < b))
            .find(|(i, p)| is_ok(*i) && p.matches(url))
            .map(|(i, _)| *i);
        pattern_hit.or(best)
    }

    pub fn evaluate(&self, url: &str, source_app: Option<&str>, config: &Config) -> Decision {
        self.evaluate_at(url, source_app, config, sys::local_moment())
    }

    fn evaluate_at(
        &self,
        url: &str,
        source_app: Option<&str>,
        config: &Config,
        now: Moment,
    ) -> Decision {
        let rule = self.find(url, source_app, config, now, |_| true);
        self.decide(url, rule, config, now)
    }

    /// As if no rule blocked anything.
    pub fn evaluate_unblocked(
        &self,
        url: &str,
        source_app: Option<&str>,
        config: &Config,
    ) -> Decision {
        let now = sys::local_moment();
        let rule = self.find(url, source_app, config, now, |t| *t != Target::Block);
        self.decide(url, rule, config, now)
    }

    fn decide(&self, url: &str, rule: Option<usize>, config: &Config, now: Moment) -> Decision {
        match rule {
            Some(i) => Decision {
                target: self.targets[i].clone(),
                rule: Some(i),
                is_private: self.is_private[i] && matches!(self.targets[i], Target::Browser(_)),
            },
            None => Decision {
                target: default_target(url, config, config.space_at(now)),
                rule: None,
                is_private: false,
            },
        }
    }
}

/// Without a matching rule: an app that always takes such links, else the
/// default browser.
fn default_target(url: &str, config: &Config, space: &Space) -> Target {
    config
        .apps
        .iter()
        .find(|(key, app)| config.always_opens(key, space) && apps::can_open(app, url))
        .map_or_else(
            || Target::Browser(config.default_browser_in(space).to_owned()),
            |(key, _)| Target::App(key.clone()),
        )
}

fn target_of(rule: &Rule) -> Target {
    match rule.kind {
        _ if rule.block => Target::Block,
        _ if rule.ask => Target::Ask,
        RuleKind::Protocol => Target::Protocol(rule.protocol.trim().to_owned()),
        _ if !rule.open_app.is_empty() => Target::App(rule.open_app.clone()),
        _ => Target::Browser(rule.browser.clone()),
    }
}

/// `a.b.com` -> `a.b.com`, `b.com`, `com`.
fn host_suffixes(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, rest)| rest))
}

pub fn validate_protocol(prefix: &str) -> Result<(), String> {
    let prefix = prefix.trim();
    let Some(scheme) = weburl::scheme(prefix) else {
        return Err("Enter a protocol prefix, such as steam://openurl/".into());
    };
    if BLOCKED_TARGET_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!("\"{scheme}:\" cannot be used as a target"));
    }
    Ok(())
}

fn compile_pattern(kind: &RuleKind, text: &str) -> Result<Pattern, String> {
    if text.is_empty() {
        return Err("Pattern is required".into());
    }
    let source = match kind {
        RuleKind::Url => return Ok(Pattern::Prefix(text.to_lowercase())),
        RuleKind::Glob => glob_to_regex(text),
        _ => text.to_owned(),
    };
    RegexBuilder::new(&source)
        .case_insensitive(true)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
        .map(Pattern::Regex)
        .map_err(|e| e.to_string())
}

/// Globs cover the whole URL; without `://` any scheme matches. In the host part
/// wildcards stop at a delimiter, so `*.a.com/*` cannot match `evil.net/x.a.com/`.
fn glob_to_regex(glob: &str) -> String {
    const ANY_SCHEME: &str = "[a-z][a-z0-9+.-]*";
    const HOST_CHAR: &str = "[^/?#@\\\\]";
    let translate = |text: &str, any: &str| -> String {
        text.chars()
            .map(|c| match c {
                '*' => format!("{any}*"),
                '?' => any.to_owned(),
                c => regex::escape(c.encode_utf8(&mut [0; 4])),
            })
            .collect()
    };
    let (scheme, rest) = match glob.split_once("://") {
        Some((s, rest)) => (translate(s, "[a-z0-9+.-]"), rest),
        None => (ANY_SCHEME.to_owned(), glob),
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], translate(&rest[i..], ".")),
        // Only a host was given: accept any path.
        None => (rest, "(?:[/?#].*)?".to_owned()),
    };
    format!("^{scheme}://{}{path}$", translate(host, HOST_CHAR))
}

impl Pattern {
    fn matches(&self, url: &str) -> bool {
        match self {
            Self::Regex(r) => r.is_match(url),
            Self::Prefix(prefix) => {
                let url = url.to_lowercase();
                let subject = if prefix.contains("://") {
                    url.as_str()
                } else {
                    url.split_once("://").map_or(url.as_str(), |(_, rest)| rest)
                };
                // Without the delimiter check `github.com` would also match
                // `github.com.evil.net` and `github.com@evil.net`.
                subject.strip_prefix(prefix.as_str()).is_some_and(|rest| {
                    rest.is_empty()
                        || prefix.ends_with(['/', '?', '#', '=', '&'])
                        || rest.starts_with(['/', '?', '#'])
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: RuleKind, pattern: &str, browser: &str) -> Rule {
        Rule {
            kind,
            pattern: pattern.into(),
            browser: browser.into(),
            ..Rule::default()
        }
    }

    fn find(rules: &[Rule], url: &str, app: Option<&str>) -> Option<usize> {
        CompiledRules::new(rules).find(url, app, &Config::default(), sys::local_moment(), |_| true)
    }

    #[test]
    fn domain_matches_exact_and_subdomains_only() {
        let r = [rule(RuleKind::Domain, ".Google.com", "b")];
        for ok in ["https://google.com", "http://MAIL.google.com/x"] {
            assert_eq!(find(&r, ok, None), Some(0), "{ok}");
        }
        for no in [
            "https://mygoogle.com",
            "https://google.com.evil.net",
            "https://google.com@evil.net",
            "https://evil.net/google.com",
            "about:blank",
        ] {
            assert_eq!(find(&r, no, None), None, "{no}");
        }
    }

    #[test]
    fn rules_of_a_space_come_first_but_not_around_a_block() {
        let own = |browser: &str| Rule {
            spaces: vec!["home".into()],
            ..rule(RuleKind::Domain, "a.com", browser)
        };
        let shared = |browser: &str| rule(RuleKind::Domain, "a.com", browser);
        let block = || Rule {
            block: true,
            ..shared("")
        };
        for (rules, expected) in [
            (vec![shared("s"), own("o")], 1),
            (vec![block(), own("o")], 0),
            (vec![own("o"), block()], 0),
            (vec![shared("s"), block(), own("o")], 2),
            (vec![shared("s"), block()], 0),
        ] {
            assert_eq!(find(&rules, "https://a.com", None), Some(expected));
        }
        let c = Config::default();
        let rules = [block(), shared("s"), own("o")];
        let anyway = CompiledRules::new(&rules).evaluate_unblocked("https://a.com", None, &c);
        assert_eq!(anyway.rule, Some(2));
    }

    #[test]
    fn rules_for_a_space_wait_for_it() {
        let only_in = |space: &str, browser: &str| Rule {
            spaces: vec![space.into()],
            ..rule(RuleKind::Domain, "a.com", browser)
        };
        let config = |picked: &str| {
            Config {
                spaces: ["work", "play"]
                    .map(|id| Space {
                        id: id.into(),
                        ..Space::default()
                    })
                    .to_vec(),
                space: picked.into(),
                rules: vec![
                    only_in("work", "job"),
                    only_in("home", "own"),
                    rule(RuleKind::Domain, "a.com", "any"),
                ],
                ..Config::default()
            }
            .normalized()
        };
        for (picked, expected) in [("work", 0), ("home", 1), ("", 1), ("play", 2)] {
            let c = config(picked);
            let rules = CompiledRules::new(&c.rules);
            let decision = rules.evaluate("https://a.com", None, &c);
            assert_eq!(decision.rule, Some(expected), "{picked}");
        }
    }

    #[test]
    fn rules_with_times_wait_for_them() {
        let work_hours = Schedule {
            days: vec![1, 2, 3, 4, 5],
            from: "09:00".into(),
            to: "17:00".into(),
            last_day: "2026-12-29".into(),
            ..Schedule::default()
        };
        let timed = Rule {
            schedule: Some(work_hours.clone()),
            ..rule(RuleKind::Domain, "a.com", "job")
        };
        let c = Config::default();
        let rules = CompiledRules::new(&[timed.clone(), rule(RuleKind::Domain, "a.com", "any")]);
        // 2026-12-29 is a Tuesday.
        for (day, hour, expected) in [(29, 10, 0), (29, 18, 1), (27, 10, 1), (30, 10, 1)] {
            let now = Moment {
                date: crate::schedule::date_of(2026, 12, day).unwrap(),
                minute: hour * 60,
            };
            let found = rules.evaluate_at("https://a.com", None, &c, now).rule;
            assert_eq!(found, Some(expected), "{day} {hour}");
        }
        // Without a day it would never apply, which is worth saying.
        let never = Rule {
            schedule: Some(Schedule {
                days: Vec::new(),
                ..work_hours
            }),
            ..timed
        };
        assert_eq!(CompiledRules::new(&[never]).errors().len(), 1);
    }

    #[test]
    fn only_a_browser_can_be_private() {
        let private = Rule {
            private: true,
            ..rule(RuleKind::Domain, "a.com", "b")
        };
        let asks = Rule {
            ask: true,
            ..private.clone()
        };
        for (r, expected) in [(private, true), (asks, false)] {
            let decision =
                CompiledRules::new(&[r]).evaluate("https://a.com", None, &Config::default());
            assert_eq!(decision.is_private, expected);
        }
    }

    #[test]
    fn international_domains_match_in_either_form() {
        let r = [rule(RuleKind::Domain, "bücher.de", "b")];
        for url in ["https://www.BÜCHER.de/", "https://xn--bcher-kva.de"] {
            assert_eq!(find(&r, url, None), Some(0), "{url}");
        }
    }

    #[test]
    fn app_is_case_insensitive_and_exact() {
        let r = [rule(RuleKind::App, "Discord.exe", "b")];
        assert_eq!(find(&r, "https://a.com", Some("discord.EXE")), Some(0));
        assert_eq!(find(&r, "https://a.com", Some("NotDiscord.exe")), None);
        assert_eq!(find(&r, "https://a.com", None), None);
    }

    #[test]
    fn app_domain_needs_both() {
        let r = [Rule {
            app: "Slack.exe".into(),
            domain: "a.com".into(),
            ..rule(RuleKind::AppDomain, "", "b")
        }];
        assert_eq!(find(&r, "https://x.a.com", Some("slack.exe")), Some(0));
        assert_eq!(find(&r, "https://a.com", None), None);
        assert_eq!(find(&r, "https://b.com", Some("slack.exe")), None);
    }

    #[test]
    fn lowest_index_wins_across_every_index_type() {
        let kinds = [
            rule(RuleKind::Regex, r"a\.com", "0"),
            rule(RuleKind::App, "x.exe", "1"),
            rule(RuleKind::Domain, "a.com", "2"),
            rule(RuleKind::Url, "a.com", "3"),
            rule(RuleKind::Domain, "sub.a.com", "4"),
        ];
        // Every rotation matches everything, so index 0 must always win.
        for shift in 0..kinds.len() {
            let mut r = kinds.to_vec();
            r.rotate_left(shift);
            // `Url` does not match a subdomain; the rest do.
            let expected = usize::from(r[0].kind == RuleKind::Url);
            assert_eq!(
                find(&r, "https://sub.a.com/", Some("x.exe")),
                Some(expected)
            );
        }
    }

    #[test]
    fn app_condition_does_not_shadow_later_rules_for_the_same_host() {
        let r = [
            Rule {
                app: "x.exe".into(),
                ..rule(RuleKind::Domain, "a.com", "b")
            },
            rule(RuleKind::Domain, "a.com", "c"),
        ];
        assert_eq!(find(&r, "https://a.com", Some("y.exe")), Some(1));
        assert_eq!(find(&r, "https://a.com", Some("x.exe")), Some(0));
    }

    #[test]
    fn url_prefix_stops_at_a_delimiter() {
        let r = [rule(RuleKind::Url, "github.com/Org", "b")];
        assert_eq!(find(&r, "https://github.com/org/repo", None), Some(0));
        assert_eq!(find(&r, "https://github.com/org?x=1", None), Some(0));
        assert_eq!(find(&r, "https://github.com/organic", None), None);
        let host = [rule(RuleKind::Url, "github.com", "b")];
        assert_eq!(find(&host, "https://github.com.evil.net", None), None);
        assert_eq!(find(&host, "https://github.com@evil.net", None), None);
    }

    #[test]
    fn globs_are_anchored_and_escaped() {
        let r = [rule(RuleKind::Glob, "*.a.com/docs/*", "b")];
        assert_eq!(find(&r, "https://x.a.com/docs/1", None), Some(0));
        assert_eq!(find(&r, "https://x.aXcom/docs/1", None), None);
        assert_eq!(find(&r, "https://x.a.com/other", None), None);
        assert_eq!(find(&r, "https://evil.net/x.a.com/docs/1", None), None);
        assert_eq!(find(&r, "https://evil.net?x.a.com/docs/1", None), None);
        let host = [rule(RuleKind::Glob, "*shop*", "b")];
        assert_eq!(find(&host, "https://myshop.com/cart", None), Some(0));
        assert_eq!(find(&host, "https://a.com/shop", None), None);
        let scheme = [rule(RuleKind::Glob, "http://*/x?z", "b")];
        assert_eq!(find(&scheme, "http://a.com/xyz", None), Some(0));
        assert_eq!(find(&scheme, "https://a.com/xyz", None), None);
    }

    #[test]
    fn broken_rules_are_reported_and_skipped() {
        let r = [
            rule(RuleKind::Regex, "(", "a"),
            rule(RuleKind::Domain, "", "a"),
            rule(RuleKind::Domain, "https://a.com/x", "a"),
            rule(RuleKind::Other("new".into()), "x", "a"),
            Rule {
                protocol: "javascript:".into(),
                ..rule(RuleKind::Protocol, "a.com", "")
            },
            rule(RuleKind::Domain, "a.com", "ok"),
        ];
        let c = CompiledRules::new(&r);
        let bad: Vec<_> = c.errors().iter().map(|e| e.index).collect();
        assert_eq!(bad, [0, 1, 2, 3, 4]);
        assert_eq!(find(&r, "https://a.com", None), Some(5));
    }

    #[test]
    fn disabled_rules_do_not_match() {
        let r = [Rule {
            enabled: false,
            ..rule(RuleKind::Domain, "a.com", "b")
        }];
        assert_eq!(find(&r, "https://a.com", None), None);
    }

    #[test]
    fn evaluate_returns_protocol_or_default() {
        let config = Config {
            default_browser: "def".into(),
            rules: vec![Rule {
                protocol: "steam://openurl/".into(),
                ..rule(RuleKind::Protocol, "s.com", "")
            }],
            ..Config::default()
        };
        let c = CompiledRules::new(&config.rules);
        assert_eq!(
            c.evaluate("https://s.com/1", None, &config).target,
            Target::Protocol("steam://openurl/".into())
        );
        assert_eq!(
            c.evaluate("https://z.com", None, &config),
            Decision {
                target: Target::Browser("def".into()),
                rule: None,
                is_private: false,
            }
        );
    }

    #[test]
    fn protocol_targets_cannot_loop_or_run_script() {
        assert!(validate_protocol("steam://openurl/").is_ok());
        assert!(validate_protocol("spotify:").is_ok());
        for bad in ["https://x/?u=", "JavaScript:", "file:///", "nonsense", ""] {
            assert!(validate_protocol(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rules_can_name_an_app_or_ask() {
        let mut c = Config::parse(
            r#"{"default_browser":"d","apps":{"steam":{"name":"Steam","sites":["steam.test"],
                "link":"steam://openurl/{url}","always":true}},
                "rules":[{"type":"domain","match":"ask.steam.test","ask":true},
                         {"type":"app","match":"Slack.exe","open_app":"steam"},
                         {"type":"domain","match":"web.steam.test","browser":"b"}]}"#,
        )
        .unwrap();
        let target = |c: &Config, url| CompiledRules::new(&c.rules).evaluate(url, None, c).target;
        let browser = |key: &str| Target::Browser(key.into());
        let steam = Target::App("steam".into());
        assert_eq!(target(&c, "https://ask.steam.test/"), Target::Ask);
        assert_eq!(target(&c, "https://web.steam.test/"), browser("b"));
        assert_eq!(target(&c, "https://steam.test/"), steam);
        assert_eq!(target(&c, "https://other.test/"), browser("d"));
        c.apps["steam"].always = false;
        // "Always in Steam" for Slack must not send all links from Slack there.
        let rules = CompiledRules::new(&c.rules);
        let from_slack = |url| rules.evaluate(url, Some("slack.exe"), &c).target;
        assert_eq!(from_slack("https://steam.test/x"), steam);
        assert_eq!(from_slack("https://other.test/"), browser("d"));
        assert_eq!(target(&c, "https://steam.test/"), browser("d"));
    }
}
