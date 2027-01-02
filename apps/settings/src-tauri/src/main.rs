//! Settings window. Started on demand; closing it ends the process.
#![windows_subsystem = "windows"]

mod commands;
mod taskbar;

use betterlink_core::i18n::tr;
use betterlink_core::{log, paths, sys, update};
use tauri::{Emitter, Manager};

fn main() {
    let mut context = tauri::generate_context!();
    // With its own data this is a separate installation, such as a test run. It
    // must not hand over to the window of the normal one.
    if paths::has_own_data_dir() {
        context.config_mut().identifier += ".isolated";
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(window) = app.get_webview_window("main") {
                // Failing to raise a window is not worth interrupting for.
                let _ = window.unminimize();
                let _ = window.set_focus();
                if args.iter().any(|a| a == update::SHOW_FLAG) {
                    let _ = window.emit("show-page", commands::ABOUT_PAGE);
                }
                if let Some(rule) = commands::wanted_rule(args.into_iter()) {
                    let _ = window.emit("show-rule", rule);
                }
            }
        }))
        .invoke_handler(tauri::generate_handler![
            commands::language,
            commands::load_state,
            commands::save_config,
            commands::check_rules,
            commands::test_link,
            commands::detect_browsers,
            commands::detect_apps,
            commands::check_app,
            commands::program_icon,
            commands::is_key_free,
            commands::is_key_useless,
            commands::open_apps,
            commands::open_titles,
            commands::suggestions,
            commands::private_browsers,
            commands::history_days,
            commands::history_page,
            commands::history_remove,
            commands::history_remove_day,
            commands::history_replace_home,
            commands::history_clear,
            commands::open_link,
            commands::set_autostart,
            commands::register,
            commands::open_default_apps,
            commands::check_import,
            commands::export_settings,
            commands::try_link,
            commands::check_update,
            commands::download_update,
            commands::install_update,
            commands::diagnostics,
            commands::set_taskbar_buttons,
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                taskbar::watch(&window)?;
            }
            Ok(())
        })
        .run(context);
    if let Err(e) = result {
        log::write(&format!("settings window failed: {e}"));
        sys::alert(&format!("{}\n\n{e}", tr("Settings could not be opened.")));
    }
}
