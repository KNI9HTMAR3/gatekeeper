//! Commands the UI may call. Anything slow is `async` so that it runs off the
//! main thread and the window stays responsive.

use betterlink_core::i18n::{self, tr, tr_with};
use std::{path::PathBuf, process::Command};

use base64::{prelude::BASE64_STANDARD, Engine};
use betterlink_core::{
    apps::{self, DetectedApp},
    bridge,
    config::{self, Browser, Config, ConfigError, LinkApp, Rule},
    containers,
    detect::{self, Detected},
    history::{Day, Filter, History, HistoryError, Row},
    hotkey::{self, Hotkey, Purpose},
    icon, launch, paths,
    registry::{command_for, Registry},
    route::{self, Action},
    rules::{CompiledRules, Target},
    source::Source,
    spool,
    suggest::{self, Suggestion},
    sys,
    transfer::{self, Incoming},
    update, weburl,
};
use serde::Serialize;
use tauri::AppHandle;

use crate::taskbar;

const MAX_PAGE: u32 = 500;
/// Sharp at twice the size they are shown at.
const ICON_SIZE: i32 = 48;
const SHIM: &str = "betterlink-shim.exe";
const DAEMON: &str = "betterlinkd.exe";
/// Also the name of the page in the UI.
pub const ABOUT_PAGE: &str = "about";
const TRY_LINK: &str = "https://example.com/";

/// Error shape the UI can tell apart by `kind`.
#[derive(Debug, Serialize)]
pub struct Failure {
    kind: &'static str,
    message: String,
}

fn other(e: impl std::fmt::Display) -> Failure {
    Failure {
        kind: "other",
        message: e.to_string(),
    }
}

impl From<ConfigError> for Failure {
    fn from(e: ConfigError) -> Self {
        Self {
            kind: match e {
                ConfigError::Conflict => "conflict",
                _ => "other",
            },
            message: e.to_string(),
        }
    }
}

impl From<HistoryError> for Failure {
    fn from(e: HistoryError) -> Self {
        other(e)
    }
}

type Reply<T> = Result<T, Failure>;

#[derive(Serialize)]
pub struct State {
    config: Config,
    /// As text: JavaScript numbers cannot hold every u64.
    stamp: String,
    /// Where an unreadable config was moved to, if that just happened.
    recovered: Option<PathBuf>,
    autostart: bool,
    registered: bool,
    is_default: bool,
    version: &'static str,
    update: Newer,
    is_taskbar_light: bool,
    /// Page to open with.
    page: Option<&'static str>,
    /// Id of a rule to open.
    rule: Option<String>,
}

/// What is known about newer versions.
#[derive(Serialize)]
pub struct Newer {
    /// Seconds since 1970, or 0.
    checked_at: u64,
    version: Option<String>,
    notes: String,
    /// This copy came from the setup, which can replace it.
    can_install: bool,
}

impl Newer {
    fn new(state: &update::State) -> Self {
        let release = state.newer();
        Self {
            checked_at: state.checked_at,
            version: release.map(|r| r.version.clone()),
            notes: release.map_or_else(String::new, |r| r.notes.clone()),
            can_install: update::can_install(),
        }
    }
}

fn sibling(name: &str) -> Reply<PathBuf> {
    let exe = std::env::current_exe().map_err(other)?;
    Ok(exe.with_file_name(name))
}

/// The rule to edit, if the arguments name one.
pub fn wanted_rule(mut args: impl Iterator<Item = String>) -> Option<String> {
    args.find_map(|a| a.strip_prefix(config::RULE_FLAG).map(str::to_owned))
}

/// The code of the language for all texts.
#[tauri::command]
pub fn language() -> &'static str {
    i18n::use_saved_language();
    i18n::language()
}

#[tauri::command(async)]
pub fn load_state() -> Reply<State> {
    let (snapshot, recovered) = config::load_or_recover(&paths::config_file())?;
    let registry = Registry::default();
    let expected = command_for(&sibling(SHIM)?);
    Ok(State {
        config: apps::complete(snapshot.config),
        stamp: snapshot.stamp.to_string(),
        recovered,
        autostart: registry.autostart().is_some(),
        registered: registry
            .current_command()
            .is_some_and(|c| c.eq_ignore_ascii_case(&expected)),
        is_default: registry.is_default(),
        version: update::CURRENT,
        update: Newer::new(&update::load()),
        is_taskbar_light: sys::is_taskbar_light(),
        page: std::env::args()
            .any(|a| a == update::SHOW_FLAG)
            .then_some(ABOUT_PAGE),
        rule: wanted_rule(std::env::args()),
    })
}

#[tauri::command(async)]
pub fn check_update() -> Reply<Newer> {
    update::check()
        .map(|s| Newer::new(&s))
        .map_err(|e| other(tr_with("Not checked: {0}", &[&e])))
}

#[tauri::command(async)]
pub fn download_update() -> Reply<()> {
    let state = update::load();
    let release = state
        .newer()
        .ok_or_else(|| other(tr("There is no newer version")))?;
    update::download(release).map_err(|e| other(tr_with("Not updated: {0}", &[&e])))?;
    Ok(())
}

/// Hand over to the daemon, which runs the downloaded setup once this window
/// has closed. That happens at once: unsaved edits are the caller's concern.
#[tauri::command(async)]
pub fn install_update(app: AppHandle) -> Reply<()> {
    Command::new(sibling(DAEMON)?)
        .arg("--install-update")
        .spawn()
        .map_err(other)?;
    app.exit(0);
    Ok(())
}

#[derive(Serialize)]
pub struct Saved {
    config: Config,
    stamp: String,
}

#[tauri::command(async)]
pub fn save_config(config: Config, stamp: &str) -> Reply<Saved> {
    let config = config.normalized();
    let expected = stamp.parse().map_err(other)?;
    let stamp = config::save_if_unchanged(&paths::config_file(), &config, expected)?;
    Ok(Saved {
        config,
        stamp: stamp.to_string(),
    })
}

#[derive(Serialize)]
pub struct Problem {
    index: usize,
    message: String,
}

#[tauri::command]
pub fn check_rules(rules: Vec<Rule>) -> Vec<Problem> {
    CompiledRules::new(&rules)
        .errors()
        .iter()
        .map(|e| Problem {
            index: e.index,
            message: e.message.clone(),
        })
        .collect()
}

#[derive(Serialize)]
pub struct TestResult {
    /// Index of the matching rule, or none for the default browser.
    rule: Option<usize>,
    browser: Option<String>,
    protocol: Option<String>,
    /// The app that opens it.
    app: Option<String>,
    /// The popup asks where to open it.
    ask: bool,
    /// A rule keeps it from opening.
    block: bool,
    /// It opens in a private window.
    private: bool,
    /// Apps the popup would offer.
    offers: Vec<String>,
    /// The link as it would be opened.
    url: String,
}

/// What the router would do, or `None` if it would refuse the link.
#[tauri::command]
pub fn test_link(config: Config, url: &str, app: &str, title: &str) -> Option<TestResult> {
    if !weburl::is_safe(url) {
        return None;
    }
    let rules = CompiledRules::new(&config.rules);
    let source = Source {
        app: Some(app.trim()).filter(|a| !a.is_empty()),
        title: Some(title.trim()).filter(|t| !t.is_empty()),
    };
    let cleaned = route::cleaned(url, &config);
    let decision = rules.evaluate(&cleaned, source, &config);
    let resolved = |key: &str| config.resolve_browser(key).map(|(k, _)| k.to_owned());
    let default = config.default_browser_in(config.active_space());
    let mut result = TestResult {
        rule: decision.rule,
        browser: None,
        protocol: None,
        app: None,
        ask: false,
        block: decision.target == Target::Block,
        private: decision.is_private,
        offers: apps::offers(&config, config.active_space(), &cleaned)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        url: cleaned,
    };
    match decision.target {
        // Nothing else opens instead of a private window.
        Target::Browser(key) if decision.is_private => {
            let browser = config.browsers.get(&key);
            let can_open = browser.is_some_and(|b| launch::private_switch(b).is_some());
            result.browser = can_open.then_some(key);
        }
        Target::Browser(key) => result.browser = resolved(&key),
        Target::Protocol(prefix) => result.protocol = Some(prefix),
        // One that was deleted falls back to the default browser.
        Target::App(key) if config.apps.contains_key(&key) => result.app = Some(key),
        Target::App(_) => result.browser = resolved(default),
        Target::Block => {}
        Target::Ask => {
            result.ask = config.is_popup_on_in(config.active_space());
            result.browser = resolved(default);
        }
    }
    Some(result)
}

#[tauri::command(async)]
pub fn detect_browsers() -> Vec<Detected> {
    let mut found = detect::detect();
    found.extend(containers::detect());
    found
}

#[tauri::command(async)]
pub fn detect_apps() -> Vec<DetectedApp> {
    apps::detect()
}

/// Why this app cannot work as configured, if so.
#[tauri::command]
pub fn check_app(app: LinkApp) -> Option<String> {
    apps::check(&app).err()
}

/// The icon of a program, or of the app behind an address, as a data URL.
#[tauri::command(async)]
pub fn program_icon(command: String, link: String, args: Vec<String>) -> Option<String> {
    let app = LinkApp {
        command,
        link,
        args,
        ..LinkApp::default()
    };
    let pixels = icon::pixels(*icon::of_app(&app, ICON_SIZE)?)?;
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, pixels.width, pixels.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&pixels.rgba))
        .ok()?;
    let data = BASE64_STANDARD.encode(file);
    Some(format!("data:image/png;base64,{data}"))
}

fn max_entries() -> u32 {
    config::load(&paths::config_file()).map_or(config::DEFAULT_HISTORY_LIMIT, |s| {
        s.config.history.max_entries
    })
}

/// Rules that would save the user from picking the same browser again and again.
#[tauri::command(async)]
pub fn suggestions(config: Config) -> Reply<Vec<Suggestion>> {
    if !config.history.enabled {
        return Ok(Vec::new());
    }
    let choices = History::open(&paths::history_db())?.choices()?;
    Ok(suggest::suggestions(&choices, &config))
}

/// Keys of the browsers that can open a link in a private window.
#[tauri::command]
pub fn private_browsers(config: Config) -> Vec<String> {
    let known = |b: &Browser| launch::private_switch(b).is_some();
    let browsers = config.browsers.into_iter();
    browsers.filter(|(_, b)| known(b)).map(|(k, _)| k).collect()
}

/// Whether a key for every program can be used. The one set now is taken, but by
/// Betterlink itself.
#[tauri::command]
pub fn is_key_free(key: &str, purpose: &str) -> Reply<bool> {
    let purpose = Purpose::from_name(purpose).ok_or_else(|| other("Unknown key"))?;
    let known = config::load(&paths::config_file()).map(|s| purpose.key_in(&s.config).to_owned());
    let wanted = Hotkey::parse(key).ok_or_else(|| other(tr("This key cannot be used")))?;
    let is_ours = known.is_ok_and(|k| k == key) && !hotkey::is_useless(purpose);
    Ok(is_ours || wanted.is_free())
}

/// Whether the key set now does nothing, because it could not be had.
#[tauri::command]
pub fn is_key_useless(purpose: &str) -> bool {
    Purpose::from_name(purpose).is_some_and(hotkey::is_useless)
}

/// Programs to suggest for a rule: those that have a window open.
#[tauri::command(async)]
pub fn open_apps() -> Vec<String> {
    sys::open_apps()
}

/// Titles of the windows of one program.
#[tauri::command(async)]
pub fn open_titles(app: &str) -> Vec<String> {
    sys::open_titles(app)
}

/// With the links that were still waiting to be written.
fn whole_history() -> Reply<History> {
    let mut history = History::open(&paths::history_db())?;
    spool::drain::<HistoryError>(&paths::spool_file(), |e| history.append(e, max_entries()))?;
    Ok(history)
}

/// Links per day, which is enough to lay out the whole list.
#[tauri::command(async)]
pub fn history_days(filter: Filter) -> Reply<Vec<Day>> {
    Ok(whole_history()?.days(&filter)?)
}

#[tauri::command(async)]
pub fn history_page(filter: Filter, limit: u32, offset: u32) -> Reply<Vec<Row>> {
    let history = History::open(&paths::history_db())?;
    Ok(history.page(&filter, limit.min(MAX_PAGE), offset)?)
}

#[tauri::command(async)]
pub fn history_remove(id: i64) -> Reply<()> {
    Ok(History::open(&paths::history_db())?.remove(id)?)
}

/// The first space was deleted, and the one called `id` took its place.
#[tauri::command(async)]
pub fn history_replace_home(id: &str) -> Reply<()> {
    Ok(whole_history()?.replace_home(id)?)
}

/// Delete the links of one day. Only those that match, as with `history_days`.
#[tauri::command(async)]
pub fn history_remove_day(day: &str, filter: Filter) -> Reply<()> {
    Ok(History::open(&paths::history_db())?.remove_day(day, &filter)?)
}

#[tauri::command(async)]
pub fn history_clear(filter: Filter) -> Reply<()> {
    if !filter.is_everything() {
        // Waiting links of other spaces have to stay.
        return Ok(whole_history()?.clear(&filter)?);
    }
    spool::discard(&paths::spool_file()).map_err(other)?;
    Ok(History::open(&paths::history_db())?.clear(&filter)?)
}

/// Open a link from the history the way a click would, without the popup.
#[tauri::command(async)]
pub fn open_link(url: String) -> Reply<()> {
    if !weburl::is_safe(&url) {
        return Err(other(tr("This link cannot be opened")));
    }
    let config = config::load(&paths::config_file())?.config;
    let rules = CompiledRules::new(&config.rules);
    match route::apply_rules(url, None, &config, &rules) {
        Action::Open { url, decision, .. } => {
            launch::execute(&url, &decision, &config).map_err(other)?;
            Ok(())
        }
        _ => Err(other(tr("One of your rules blocks this link."))),
    }
}

#[tauri::command(async)]
pub fn set_autostart(enabled: bool) -> Reply<()> {
    let daemon = sibling(DAEMON)?;
    Registry::default()
        .set_autostart(enabled.then_some(daemon.as_path()))
        .map_err(other)
}

/// Point the http/https handler at the shim next to this program.
#[tauri::command(async)]
pub fn register() -> Reply<()> {
    let shim = sibling(SHIM)?;
    if !shim.exists() {
        return Err(other(format!("{} is missing", shim.display())));
    }
    let registry = Registry::default();
    registry
        .take_over(&shim, &paths::previous_handler())
        .map_err(other)?;
    let bridge = sibling(bridge::EXE)?;
    if bridge.is_file() {
        bridge::register(&registry, &bridge).map_err(other)?;
    }
    Ok(())
}

/// What is in a settings file, for the UI to show before anything is used.
#[tauri::command(async)]
pub fn check_import(text: &str) -> Reply<Incoming> {
    transfer::read(text).map_err(other)
}

/// Ask where to save the settings. Returns the file, or nothing if cancelled.
#[tauri::command(async)]
pub fn export_settings(
    window: tauri::WebviewWindow,
    config: Config,
    name: &str,
) -> Reply<Option<PathBuf>> {
    let file = rfd::FileDialog::new()
        .set_parent(&window)
        .set_title(tr("Export settings"))
        .set_file_name(name)
        .add_filter(tr("Settings"), &["json"])
        .save_file();
    if let Some(file) = &file {
        config::write_atomic(file, config.normalized().to_json().as_bytes()).map_err(other)?;
    }
    Ok(file)
}

/// Send a link through the router, just as Windows does after a click.
#[tauri::command(async)]
pub fn try_link() -> Reply<()> {
    Command::new(sibling(SHIM)?)
        .arg(TRY_LINK)
        .spawn()
        .map(drop)
        .map_err(other)
}

/// Text for a bug report, without anything private.
#[tauri::command(async)]
pub fn diagnostics() -> String {
    let loaded = config::load(&paths::config_file());
    let webview = tauri::webview_version().unwrap_or_else(|e| e.to_string());
    let version = env!("CARGO_PKG_VERSION");
    betterlink_core::diagnostics::report(
        loaded.as_ref().map(|s| &s.config),
        &Registry::default(),
        version,
        &webview,
    )
}

/// Windows lets only the user change the default browser, on this page.
#[tauri::command(async)]
pub fn open_default_apps() -> Reply<()> {
    launch::open_system_page("ms-settings:defaultapps?registeredAppUser=Gatekeeper.Url")
        .map_err(other)
}

/// The buttons below the preview of the window in the taskbar.
#[tauri::command]
pub fn set_taskbar_buttons(app: AppHandle, buttons: Vec<taskbar::Button>) -> Reply<()> {
    app.run_on_main_thread(|| taskbar::set(buttons))
        .map_err(other)
}
