//! Routing state shared between the pipe, watcher and UI threads.

use betterlink_core::i18n::{self, tr, tr_with};
use std::{
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::Duration,
};

use betterlink_core::{
    apps,
    config::{self, Config, ConfigError},
    launch, log, paths,
    route::{self, Action, Request, Wish, CHOSEN_BY_HAND},
    rules::{CompiledRules, Decision, Target},
    shortlink,
    spool::Entry,
    sys, weburl,
};

use crate::{
    history::HistoryWriter,
    popup::IconSource,
    work::{Busy, Inbox, Work},
};

/// How long exiting may wait for links that are still being opened.
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

/// One consistent config with its compiled rules.
pub struct Active {
    pub config: Config,
    pub rules: Arc<CompiledRules>,
}

impl Active {
    fn new(config: Config) -> Self {
        let rules = CompiledRules::new(&config.rules);
        for e in rules.errors() {
            log::write(&format!("rule #{} is off: {}", e.index + 1, e.message));
        }
        let rules = Arc::new(rules);
        Self { config, rules }
    }

    fn in_space(&self, id: &str) -> Self {
        Self {
            config: self.config.in_space(id),
            rules: self.rules.clone(),
        }
    }
}

/// Why there is a popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A click that needs an answer. With `fallback`, the rules decide if the
    /// user does not.
    Click { fallback: bool },
    /// The user brought up a link again. It can be closed without losing one.
    Again,
    /// A rule keeps the link from opening.
    Blocked,
    /// There was no link to open.
    NoLink,
    /// Another space is on. Only says so for a moment.
    Switched,
}

/// A click waiting for the user to pick a browser.
#[derive(Debug, Clone)]
pub struct Pending {
    pub request: Request,
    pub url: String,
    pub cause: Cause,
    /// The space the popup shows it in. Until then, the one that is on counts.
    pub space: Option<String>,
}

impl Pending {
    fn is_click(&self) -> bool {
        matches!(self.cause, Cause::Click { .. })
    }
}

/// What a rule opened, as the notice says it.
pub struct Opened {
    /// With where it was clicked.
    pub request: Request,
    pub rule: String,
    pub title: String,
    pub detail: String,
    pub icon: IconSource,
    pub initial: char,
}

impl Opened {
    /// `None` if no rule decided, or if it is nobody's business.
    fn new(target: &str, decision: &Decision, config: &Config, request: Request) -> Option<Self> {
        let rule = config.rules.get(decision.rule?)?;
        if decision.is_private {
            return None;
        }
        let (name, icon) = match (config.browsers.get(target), config.apps.get(target)) {
            (_, Some(app)) if matches!(decision.target, Target::App(_)) => {
                (app.name.clone(), IconSource::of(app))
            }
            (Some(browser), _) => {
                let icon = IconSource::Program(browser.command.clone());
                (config.label(target), icon)
            }
            _ => (
                tr("another app").into(),
                IconSource::Link(target.to_owned()),
            ),
        };
        Some(Self {
            request,
            rule: rule.id.clone(),
            title: tr_with("Opened in {0}", &[&name]),
            detail: tr_with("Your rule for {0}", &[&rule.condition()]),
            icon,
            initial: name.chars().next().unwrap_or('?'),
        })
    }
}

/// A short link becomes the one it leads to, if the settings say so. Takes a
/// moment, so not for the thread with the windows.
fn with_real_address(request: Request, active: &Active) -> Request {
    let (config, source) = (&active.config, request.source());
    let goes_by_rules = matches!(request.wish, None | Some(Wish::Rules));
    let decision = || active.rules.evaluate(&request.url, source, config);
    // A blocked service must not be asked.
    if config.paused || !goes_by_rules || decision().target == Target::Block {
        return request;
    }
    match shortlink::expand(&request.url, &config.short_links) {
        Some(url) => Request { url, ..request },
        None => request,
    }
}

pub struct App {
    active: RwLock<Arc<Active>>,
    history: HistoryWriter,
    work: Arc<Work>,
    /// The last link that was opened, and where it was clicked. Never a private
    /// one, and never written down.
    last: Mutex<Option<Request>>,
    /// What a rule opened just now, until the notice shows it.
    opened: Mutex<Option<Opened>>,
    pub inbox: Inbox,
}

impl App {
    pub fn start() -> Self {
        // Without the real names of the spaces, the history has to wait for them.
        let (config, is_real) = match config::load_or_recover(&paths::config_file()) {
            Ok((snapshot, backup)) => {
                if let Some(path) = backup {
                    log::write(&format!("unreadable config moved to {}", path.display()));
                }
                (apps::complete(snapshot.config), true)
            }
            Err(e) => {
                log::write(&format!("using defaults, config not loaded: {e}"));
                (Config::default(), false)
            }
        };
        let history =
            HistoryWriter::start(config.history.max_entries, is_real.then(|| config.clone()));
        Self {
            active: RwLock::new(Arc::new(Active::new(config))),
            history,
            work: Arc::default(),
            last: Mutex::default(),
            opened: Mutex::default(),
            inbox: Inbox::new(),
        }
    }

    /// Hold the result while doing something that exiting must wait for.
    pub fn begin_work(&self) -> Busy {
        self.work.begin()
    }

    pub fn active(&self) -> Arc<Active> {
        // A poisoned lock still holds a complete Arc.
        self.active
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The settings that count for this link.
    pub fn active_for(&self, pending: &Pending) -> Arc<Active> {
        let active = self.active();
        match &pending.space {
            Some(id) => Arc::new(active.in_space(id)),
            None => active,
        }
    }

    /// The same link in another space. `origin` is why there was a popup at first.
    pub fn moved(&self, pending: &Pending, origin: Cause, space: &str) -> Pending {
        let moved = Pending {
            space: Some(space.to_owned()),
            ..pending.clone()
        };
        let active = self.active_for(&moved);
        let source = moved.request.source();
        let decision = active.rules.evaluate(&moved.url, source, &active.config);
        let cause = match (decision.target, origin) {
            (Target::Block, _) if !active.config.paused => Cause::Blocked,
            // Closing the popup opened nothing before, so it still must not.
            (_, Cause::Blocked) => Cause::Again,
            _ => origin,
        };
        Pending { cause, ..moved }
    }

    /// Says which space is on now.
    pub fn announcement(&self) -> Pending {
        Pending {
            request: Request {
                cursor: sys::cursor(),
                ..Request::default()
            },
            url: String::new(),
            cause: Cause::Switched,
            space: None,
        }
    }

    fn set_active(&self, config: Config) {
        self.history.set_limit(config.history.max_entries);
        i18n::use_language(&config.language);
        let next = Arc::new(Active::new(config));
        *self.active.write().unwrap_or_else(PoisonError::into_inner) = next;
    }

    /// Re-read the config file. Returns whether anything changed; an unreadable
    /// file keeps the last good config.
    pub fn reload(&self) -> bool {
        match config::load(&paths::config_file()) {
            Ok(s) => {
                let config = apps::complete(s.config);
                let is_new = config != self.active().config;
                if is_new {
                    self.set_active(config);
                }
                is_new
            }
            Err(ConfigError::Missing) => false,
            Err(e) => {
                log::write(&format!("keeping the previous config: {e}"));
                false
            }
        }
    }

    /// Change the config file and apply the result immediately.
    pub fn update(&self, change: impl FnOnce(&Config) -> Config) -> Result<(), ConfigError> {
        let next = config::update(&paths::config_file(), |c| {
            change(&apps::complete(c.clone()))
        })?;
        self.set_active(next);
        Ok(())
    }

    /// Route a click. Returns it if the popup has to decide.
    pub fn handle(&self, request: Request) -> Option<Pending> {
        let active = self.active();
        let request = with_real_address(request, &active);
        match route::decide(&request, &active.config, &active.rules) {
            Action::Reject => log::write("rejected a URL with a scheme that is not allowed"),
            Action::Popup { url, fallback } => {
                // The page the extension sent it from is still open.
                let cause = match request.wish {
                    Some(_) => Cause::Again,
                    None => Cause::Click { fallback },
                };
                return Some(Pending {
                    request,
                    url,
                    cause,
                    space: None,
                });
            }
            Action::Block { url } => {
                return Some(Pending {
                    request,
                    url,
                    cause: Cause::Blocked,
                    space: None,
                });
            }
            Action::Open {
                url,
                decision,
                reason,
            } => {
                let target = self.open(&url, &request, &decision, &reason, &active.config);
                let is_told = active.config.notices && request.wish.is_none();
                let opened = target.filter(|_| is_told).and_then(|target| {
                    Opened::new(
                        &target,
                        &decision,
                        &active.config,
                        Request { url, ..request },
                    )
                });
                *self.opened() = opened;
            }
        }
        None
    }

    /// The popup was dismissed without a choice.
    pub fn dismissed(&self, pending: &Pending) {
        if pending.cause == (Cause::Click { fallback: true }) {
            self.open_by_rules(pending);
        }
    }

    fn opened(&self) -> std::sync::MutexGuard<'_, Option<Opened>> {
        self.opened.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn has_opened(&self) -> bool {
        self.opened().is_some()
    }

    pub fn take_opened(&self) -> Option<Opened> {
        self.opened().take()
    }

    fn last(&self) -> std::sync::MutexGuard<'_, Option<Request>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn has_last(&self) -> bool {
        self.last().is_some()
    }

    /// The last link once more, to open it somewhere else.
    pub fn last_again(&self) -> Option<Pending> {
        let last = self.last().clone()?;
        Some(self.once_more(last))
    }

    /// A link that was opened already, to open it somewhere else.
    pub fn once_more(&self, last: Request) -> Pending {
        let cause = self.again(&last);
        let request = Request {
            cursor: sys::cursor(),
            ..last
        };
        Pending {
            url: request.url.clone(),
            request,
            cause,
            space: None,
        }
    }

    /// Rules may keep the user from opening a link again, too.
    fn again(&self, link: &Request) -> Cause {
        let active = self.active();
        let decision = active
            .rules
            .evaluate(&link.url, link.source(), &active.config);
        match decision.target {
            Target::Block if !active.config.paused => Cause::Blocked,
            _ => Cause::Again,
        }
    }

    /// A popup for the link in `text`, which the user copied.
    pub fn copied(&self, text: &str) -> Pending {
        let active = self.active();
        let request = Request {
            cursor: sys::cursor(),
            ..Request::default()
        };
        let Some(link) = weburl::find_link(text) else {
            return Pending {
                request,
                url: String::new(),
                cause: Cause::NoLink,
                space: None,
            };
        };
        let url = match active.config.paused {
            true => link,
            false => route::cleaned(&link, &active.config),
        };
        let request = Request { url, ..request };
        let cause = self.again(&request);
        Pending {
            url: request.url.clone(),
            request,
            cause,
            space: None,
        }
    }

    pub fn open_by_rules(&self, pending: &Pending) {
        let active = self.active_for(pending);
        let source = pending.request.source();
        let action = route::apply_rules(pending.url.clone(), source, &active.config, &active.rules);
        self.carry_out(action, pending, &active.config);
    }

    /// Whether a rule would ask where to open a link that another one blocks.
    pub fn asks_unblocked(&self, pending: &Pending) -> bool {
        if pending
            .request
            .wish
            .as_ref()
            .and_then(Wish::decision)
            .is_some()
        {
            return false;
        }
        let active = self.active_for(pending);
        let decision =
            active
                .rules
                .evaluate_unblocked(&pending.url, pending.request.source(), &active.config);
        decision.target == Target::Ask
    }

    /// The user wants a blocked link to open after all.
    pub fn open_anyway(&self, pending: &Pending) {
        let active = self.active_for(pending);
        let (url, request) = (pending.url.clone(), &pending.request);
        let action = route::apply_unblocked(url, request, &active.config, &active.rules);
        self.carry_out(action, pending, &active.config);
    }

    fn carry_out(&self, action: Action, pending: &Pending, config: &Config) {
        if let Action::Open {
            url,
            decision,
            reason,
        } = action
        {
            self.open(&url, &pending.request, &decision, &reason, config);
        }
    }

    pub fn open_chosen(&self, pending: &Pending, target: Target) {
        let decision = Decision {
            target,
            rule: None,
            is_private: false,
        };
        let config = &self.active_for(pending).config;
        self.open(
            &pending.url,
            &pending.request,
            &decision,
            CHOSEN_BY_HAND,
            config,
        );
    }

    /// Leaves no trace in the history, and reports a failure instead of falling
    /// back to a window that is not private.
    pub fn open_privately(&self, pending: &Pending, key: &str) {
        let active = self.active_for(pending);
        let Some(browser) = active.config.browsers.get(key) else {
            return log::write("the chosen browser is gone");
        };
        if let Err(e) = launch::open_private(browser, &pending.url) {
            log::write(&format!("could not open a private window: {e}"));
            let text = format!("{}\n\n{e}", tr("No private window could be opened."));
            std::thread::spawn(move || sys::alert(&text));
            return;
        }
        *self.last() = None;
    }

    /// Returns the key of what opened it.
    fn open(
        &self,
        url: &str,
        request: &Request,
        decision: &Decision,
        reason: &str,
        config: &Config,
    ) -> Option<String> {
        match launch::execute(url, decision, config) {
            Ok(target) if decision.is_private => {
                *self.last() = None;
                Some(target)
            }
            Ok(target) => {
                *self.last() = Some(Request {
                    url: url.to_owned(),
                    source_app: request.source_app.clone(),
                    source_title: request.source_title.clone(),
                    ..Request::default()
                });
                if config.history.enabled {
                    let app = request.source_app.as_deref();
                    self.history.add(
                        Entry::now(url, app, reason, &target)
                            .in_space(config.space_note())
                            .by_rule(decision.rule_id(config)),
                    );
                }
                Some(target)
            }
            Err(e) => {
                log::write(&format!("could not open a link: {e}"));
                let text = format!("{}\n\n{e}", decision.failure());
                // Off this thread: it may be the one running the popup.
                std::thread::spawn(move || sys::alert(&text));
                None
            }
        }
    }

    /// Settle everything that is still open. Call before exiting.
    ///
    /// Links nobody chose a browser for follow the rules. At sign-out Windows
    /// refuses to start programs, so then they can only be counted.
    pub fn shut_down(&self, shown: Vec<Pending>, can_launch: bool) {
        let unseen = self.inbox.close().into_iter().map(|(pending, _)| pending);
        let left = shown.into_iter().chain(unseen);
        let left: Vec<_> = left.filter(Pending::is_click).collect();
        if can_launch {
            left.iter().for_each(|p| self.open_by_rules(p));
        } else if !left.is_empty() {
            log::write(&format!("signed out with {} links not opened", left.len()));
        }
        if !self.work.wait(EXIT_TIMEOUT) {
            log::write("exiting although a link is still being opened");
        }
        self.history.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use betterlink_core::i18n;

    const CONFIG: &str = r#"{"version": 2,
        "browsers": {"work": {"name": "Work", "command": "C:\\b.exe"}},
        "rules": [{"id": "r1", "type": "domain", "match": "example.com", "target": "work"}]}"#;

    fn opened(rule: Option<usize>, is_private: bool, target: &str) -> Option<Opened> {
        let config = Config::parse(CONFIG).unwrap();
        let decision = Decision {
            target: Target::Browser(target.into()),
            rule,
            is_private,
        };
        let request = Request {
            url: "https://example.com/".into(),
            ..Request::default()
        };
        i18n::in_language("en", || Opened::new(target, &decision, &config, request))
    }

    #[test]
    fn a_notice_names_the_browser_and_the_rule() {
        let opened = opened(Some(0), false, "work").unwrap();
        assert_eq!(opened.title, "Opened in Work");
        assert_eq!(opened.rule, "r1");
        assert!(opened.detail.contains("example.com"));
    }

    #[test]
    fn no_notice_without_a_rule_or_for_private_windows() {
        assert!(opened(None, false, "work").is_none());
        assert!(opened(Some(9), false, "work").is_none());
        assert!(opened(Some(0), true, "work").is_none());
    }
}
