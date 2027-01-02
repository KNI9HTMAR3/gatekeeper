//! Rule compilation and evaluation. The router and the settings rule tester
//! both use this, so they cannot disagree.

use crate::i18n::{tr, tr_with};
use std::collections::HashMap;

use regex::{Regex, RegexBuilder};

use crate::{
    apps, command,
    config::{Config, Rule, RuleKind},
    safelinks,
    schedule::{Moment, Schedule},
    source::Source,
    spaces::Space,
    sys, weburl,
};

const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// Script-like schemes, plus those that would lead straight back to us.
const BLOCKED_TARGET_SCHEMES: [&str; 7] = [
    "javascript",
    "data",
    "vbscript",
    "file",
    "http",
    "https",
    command::SCHEME,
];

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
            tr("No private window could be opened for this link.")
        } else {
            tr("No browser could open this link.")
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
    /// The same for a part of the window title.
    title_conditions: Vec<String>,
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
            title_conditions: rules
                .iter()
                .map(|r| r.title.trim().to_lowercase())
                .collect(),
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
                    return Err(tr("App is required").into());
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
                    return Err(tr("App is required").into());
                }
                self.by_app.entry(app).or_default().push(index);
                Ok(())
            }
            RuleKind::Url | RuleKind::Glob | RuleKind::Regex => {
                let pattern = compile_pattern(&rule.kind, rule.pattern.trim())?;
                self.patterns.push((index, pattern));
                Ok(())
            }
            RuleKind::Other(kind) => Err(tr_with("Unknown rule type: {0}", &[kind])),
        }
    }

    fn add_host(&mut self, index: usize, raw: &str) -> Result<(), String> {
        let host = raw.trim().trim_matches('.').to_lowercase();
        if host.is_empty() {
            return Err(tr("Domain is required").into());
        }
        if host.contains(['/', ':', '*', ' ']) {
            return Err(tr("Enter only a domain, such as example.com").into());
        }
        // Same normalization as for links, e.g. `bücher.de` -> `xn--bcher-kva.de`.
        let Some(host) = weburl::host(&format!("http://{host}/")) else {
            return Err(tr("This is not a valid domain").into());
        };
        self.by_host.entry(host).or_default().push(index);
        Ok(())
    }

    /// Both in lower case, and empty if they are not known.
    fn source_ok(&self, index: usize, app: &str, title: &str) -> bool {
        let wanted = &self.app_conditions[index];
        // Every title contains nothing at all.
        (wanted.is_empty() || wanted == app) && title.contains(&self.title_conditions[index])
    }

    /// A rule that leads to an app covers only the links which that app can
    /// open. For others the search goes on. One whose app was deleted still
    /// matches and then falls back to the default browser. An app cannot open a
    /// Safe Link, so those go on to a browser, which checks them.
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
        source: Source,
        config: &Config,
        now: Moment,
        is_wanted: impl Fn(&Target) -> bool,
    ) -> Option<usize> {
        let space = config.space_at(now);
        let app = source.app.unwrap_or_default().to_lowercase();
        let title = source.title.unwrap_or_default().to_lowercase();
        let real = safelinks::behind(url);
        // A rule may be about either of the two.
        let urls: Vec<&str> = std::iter::once(url).chain(real.as_deref()).collect();
        let first = |is_own: bool| {
            self.first(&urls, &app, |i| {
                let limit = self.limits[i].as_ref();
                limit.is_some_and(Rule::is_for_a_space) == is_own
                    && is_wanted(&self.targets[i])
                    && self.source_ok(i, &app, &title)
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
    fn first(&self, urls: &[&str], app: &str, is_ok: impl Fn(usize) -> bool) -> Option<usize> {
        // An unknown source has an empty name, which no rule can have.
        let by_app = self.by_app.get(app);
        let mut best = by_app.and_then(|v| v.iter().copied().find(|&i| is_ok(i)));
        let lower = |best: Option<usize>, i: usize| Some(best.map_or(i, |b| b.min(i)));

        for host in urls.iter().filter_map(|url| weburl::host(url)) {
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
            .find(|(i, p)| is_ok(*i) && urls.iter().any(|url| p.matches(url)))
            .map(|(i, _)| *i);
        pattern_hit.or(best)
    }

    /// Where a link goes. A Safe Link goes where the address behind it would.
    pub fn evaluate<'a>(
        &self,
        url: &str,
        source: impl Into<Source<'a>>,
        config: &Config,
    ) -> Decision {
        self.evaluate_at(url, source.into(), config, sys::local_moment())
    }

    fn evaluate_at(&self, url: &str, source: Source, config: &Config, now: Moment) -> Decision {
        let rule = self.find(url, source, config, now, |_| true);
        self.decide(url, rule, config, now)
    }

    /// As if no rule blocked anything.
    pub fn evaluate_unblocked<'a>(
        &self,
        url: &str,
        source: impl Into<Source<'a>>,
        config: &Config,
    ) -> Decision {
        let now = sys::local_moment();
        let rule = self.find(url, source.into(), config, now, |t| *t != Target::Block);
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
        return Err(tr("Enter a protocol prefix, such as steam://openurl/").into());
    };
    if BLOCKED_TARGET_SCHEMES.contains(&scheme.as_str()) {
        return Err(tr_with("“{0}:” cannot be used as a target", &[&scheme]));
    }
    Ok(())
}

fn compile_pattern(kind: &RuleKind, text: &str) -> Result<Pattern, String> {
    if text.is_empty() {
        return Err(tr("Pattern is required").into());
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
mod tests;
