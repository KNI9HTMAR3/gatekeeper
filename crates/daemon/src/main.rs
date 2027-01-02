//! Tray daemon: receives clicks from the shim, routes them and shows the popup.
#![windows_subsystem = "windows"]
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod app;
mod history;
mod maintenance;
mod popup;
mod tray;
mod ui;
mod updates;
mod watcher;
mod work;

use betterlink_core::i18n::tr_with;
use std::{process::ExitCode, sync::Arc, time::Instant};

use betterlink_core::{former, ipc, log, paths, sys, update};
use ui::Show;

/// Passed when nobody asked to see a window: at sign-in and by the shim.
const BACKGROUND_FLAG: &str = "--background";

fn main() -> ExitCode {
    if let Some(result) = maintenance::run(std::env::args_os().skip(1)) {
        return result;
    }
    let is_background = std::env::args().any(|a| a == BACKGROUND_FLAG);
    let shows_updates = std::env::args().any(|a| a == update::SHOW_FLAG);
    let start = if shows_updates {
        Show::Updates
    } else {
        Show::Main
    };
    sys::make_dpi_aware();
    let name = match ipc::pipe_name() {
        Ok(name) => name,
        Err(e) => return fail(&format!("no pipe name: {e}"), is_background),
    };
    let server = match ipc::Server::bind(&name) {
        Ok(server) => server,
        Err(_) if ipc::is_our_server(&name) => {
            if !is_background {
                ui::open_settings(start);
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            return fail(
                &format!("the pipe is in use by another account or program: {e}"),
                is_background,
            )
        }
    };

    former::move_data();
    let app = Arc::new(app::App::start());
    let ui = match ui::create(app.clone()) {
        Ok(ui) => ui,
        Err(e) => return fail(&format!("could not create the window: {e}"), is_background),
    };
    let (serving, routes) = (ui.clone(), app.clone());
    std::thread::spawn(move || {
        server.run(move |request| {
            let received = Instant::now();
            let _busy = routes.begin_work();
            let Some(pending) = routes.handle(request) else {
                if routes.has_opened() {
                    serving.show_notice();
                }
                return;
            };
            match routes.inbox.push((pending, received)) {
                Ok(()) => serving.show_popup(),
                Err(pending) => routes.open_by_rules(&pending),
            }
        })
    });
    let watched = app.clone();
    std::thread::spawn(move || {
        watcher::watch(&paths::config_file(), || {
            if watched.reload() {
                ui.config_changed();
            }
        })
    });
    log::write("daemon started");
    if !is_background {
        ui::open_settings(start);
    }
    ui::run();
    app.shut_down(popup::take_all(), true);
    log::write("daemon stopped");
    ExitCode::SUCCESS
}

fn fail(message: &str, is_background: bool) -> ExitCode {
    log::write(message);
    if !is_background {
        sys::alert(&tr_with("Betterlink could not start: {0}", &[&message]));
    }
    ExitCode::FAILURE
}
