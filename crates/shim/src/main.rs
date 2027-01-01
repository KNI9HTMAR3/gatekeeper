//! Registered as the http/https handler. Hands the URL to the daemon and exits;
//! without a daemon it routes the link itself, so links never break.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use gatekeeper_core::{
    config::{self, Config},
    handoff::{send_when_ready, start_daemon},
    ipc, launch, log, paths,
    route::{self, Action, Request},
    rules::CompiledRules,
    spool::{self, Entry},
    sys,
};

fn main() -> ExitCode {
    let Some(url) = std::env::args_os().nth(1) else {
        // Started by hand: behave like the app icon.
        start_daemon(false);
        return ExitCode::SUCCESS;
    };
    sys::make_dpi_aware();
    let request = sys::capture(url.to_string_lossy().into_owned());
    let pipe = match ipc::pipe_name() {
        Ok(name) => name,
        Err(e) => {
            log::write(&format!("no pipe name: {e}"));
            return route_here(&request, &load_config());
        }
    };
    if ipc::send(&pipe, &request, ipc::CLIENT_TIMEOUT).is_ok() {
        return ExitCode::SUCCESS;
    }
    start_daemon(true);
    let config = load_config();
    let wants_popup = matches!(
        route::decide(&request, &config, &CompiledRules::new(&config.rules)),
        Action::Popup { .. } | Action::Block { .. }
    );
    if wants_popup && send_when_ready(&pipe, &request) {
        return ExitCode::SUCCESS;
    }
    route_here(&request, &config)
}

fn load_config() -> Config {
    config::load(&paths::config_file()).map_or_else(
        |e| {
            log::write(&format!("shim is using defaults: {e}"));
            Config::default()
        },
        |s| s.config,
    )
}

fn route_here(request: &Request, config: &Config) -> ExitCode {
    let rules = CompiledRules::new(&config.rules);
    let app = request.source_app.as_deref();
    let action = match route::decide(request, config, &rules) {
        // No popup without the daemon.
        Action::Popup { url, .. } => route::apply_rules(url, app, config, &rules),
        other => other,
    };
    let (url, decision, reason) = match action {
        Action::Open {
            url,
            decision,
            reason,
        } => (url, decision, reason),
        Action::Block { .. } => {
            sys::alert("One of your rules blocks this link.");
            return ExitCode::SUCCESS;
        }
        _ => {
            log::write("rejected a URL with a scheme that is not allowed");
            return ExitCode::from(2);
        }
    };
    match launch::execute(&url, &decision, config) {
        Ok(target) => {
            if config.history.enabled && !decision.is_private {
                let entry = Entry::now(&url, app, &reason, &target)
                    .in_space(config.space_note())
                    .by_rule(decision.rule_id(config));
                if let Err(e) = spool::append(&paths::spool_file(), &entry) {
                    log::write(&format!("history not saved: {e}"));
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            log::write(&format!("could not open a link: {e}"));
            sys::alert(&format!("{}\n\n{e}", decision.failure()));
            ExitCode::FAILURE
        }
    }
}
