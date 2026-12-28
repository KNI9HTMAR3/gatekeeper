//! Routing state shared between the pipe, watcher and UI threads.

use std::{
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

use gatekeeper_core::{
    apps,
    config::{self, Config, ConfigError},
    launch, log, paths,
    route::{self, Action, Request},
    rules::{CompiledRules, Decision, Target},
    spool::Entry,
    sys,
};

use crate::{
    history::HistoryWriter,
    work::{Busy, Inbox, Work},
};

/// How long exiting may wait for links that are still being opened.
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

/// One consistent config with its compiled rules.
pub struct Active {
    pub config: Config,
    pub rules: CompiledRules,
}

impl Active {
    fn new(config: Config) -> Self {
        let rules = CompiledRules::new(&config.rules);
        for e in rules.errors() {
            log::write(&format!("rule #{} is off: {}", e.index + 1, e.message));
        }
        Self { config, rules }
    }
}

/// A click waiting for the user to pick a browser.
#[derive(Debug, Clone)]
pub struct Pending {
    pub request: Request,
    pub url: String,
    pub fallback: bool,
}

pub struct App {
    active: RwLock<Arc<Active>>,
    history: HistoryWriter,
    work: Arc<Work>,
    pub inbox: Inbox,
}

impl App {
    pub fn start() -> Self {
        let config = match config::load_or_recover(&paths::config_file()) {
            Ok((snapshot, backup)) => {
                if let Some(path) = backup {
                    log::write(&format!("unreadable config moved to {}", path.display()));
                }
                apps::complete(snapshot.config)
            }
            Err(e) => {
                log::write(&format!("using defaults, config not loaded: {e}"));
                Config::default()
            }
        };
        let history = HistoryWriter::start(config.history.max_entries);
        Self {
            active: RwLock::new(Arc::new(Active::new(config))),
            history,
            work: Arc::default(),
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

    fn set_active(&self, config: Config) {
        self.history.set_limit(config.history.max_entries);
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
        match route::decide(&request, &active.config, &active.rules) {
            Action::Reject => log::write("rejected a URL with a scheme that is not allowed"),
            Action::Popup { url, fallback } => {
                return Some(Pending {
                    request,
                    url,
                    fallback,
                });
            }
            Action::Open {
                url,
                decision,
                reason,
            } => self.open(&url, &request, &decision, &reason, &active.config),
        }
        None
    }

    /// The popup was dismissed without a choice.
    pub fn dismissed(&self, pending: &Pending) {
        if pending.fallback {
            self.open_by_rules(pending);
        }
    }

    pub fn open_by_rules(&self, pending: &Pending) {
        let active = self.active();
        let app = pending.request.source_app.as_deref();
        let action = route::apply_rules(pending.url.clone(), app, &active.config, &active.rules);
        if let Action::Open {
            url,
            decision,
            reason,
        } = action
        {
            self.open(&url, &pending.request, &decision, &reason, &active.config);
        }
    }

    pub fn open_chosen(&self, pending: &Pending, target: Target) {
        let decision = Decision { target, rule: None };
        let config = &self.active().config;
        self.open(&pending.url, &pending.request, &decision, "Popup", config);
    }

    /// Leaves no trace in the history, and reports a failure instead of falling
    /// back to a window that is not private.
    pub fn open_privately(&self, pending: &Pending, key: &str) {
        let active = self.active();
        let Some(browser) = active.config.browsers.get(key) else {
            return log::write("the chosen browser is gone");
        };
        if let Err(e) = launch::open_private(browser, &pending.url) {
            log::write(&format!("could not open a private window: {e}"));
            let text = format!("No private window could be opened.\n\n{e}");
            std::thread::spawn(move || sys::alert(&text));
        }
    }

    fn open(
        &self,
        url: &str,
        request: &Request,
        decision: &Decision,
        reason: &str,
        config: &Config,
    ) {
        match launch::execute(url, decision, config) {
            Ok(target) if config.history.enabled => {
                let app = request.source_app.as_deref();
                self.history.add(Entry::now(url, app, reason, &target));
            }
            Ok(_) => {}
            Err(e) => {
                log::write(&format!("could not open a link: {e}"));
                let text = format!("No browser could open this link.\n\n{e}");
                // Off this thread: it may be the one running the popup.
                std::thread::spawn(move || sys::alert(&text));
            }
        }
    }

    /// Settle everything that is still open. Call before exiting.
    ///
    /// Links nobody chose a browser for follow the rules. At sign-out Windows
    /// refuses to start programs, so then they can only be counted.
    pub fn shut_down(&self, shown: Vec<Pending>, can_launch: bool) {
        let unseen = self.inbox.close().into_iter().map(|(pending, _)| pending);
        let left: Vec<_> = shown.into_iter().chain(unseen).collect();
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
