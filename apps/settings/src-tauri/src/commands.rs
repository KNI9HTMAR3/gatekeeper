//! Commands the UI may call. Anything slow is `async` so that it runs off the
//! main thread and the window stays responsive.

use std::{path::PathBuf, process::Command};

use base64::{prelude::BASE64_STANDARD, Engine};
use gatekeeper_core::{
    apps::{self, DetectedApp},
    config::{self, Config, ConfigError, LinkApp, Rule},
    detect::{self, Detected},
    history::{Day, History, HistoryError, Row},
    icon, launch, paths,
    registry::{command_for, Registry},
    route::{self, Action},
    rules::{CompiledRules, Target},
    spool, sys,
    transfer::{self, Incoming},
    update, weburl,
};
use serde::Serialize;
use tauri::AppHandle;

const MAX_PAGE: u32 = 500;
/// Sharp at twice the size they are shown at.
const ICON_SIZE: i32 = 48;
const SHIM: &str = "gatekeeper-shim.exe";
const DAEMON: &str = "gatekeeperd.exe";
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
    /// Page to open with.
    page: Option<&'static str>,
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
        page: std::env::args()
            .any(|a| a == update::SHOW_FLAG)
            .then_some(ABOUT_PAGE),
    })
}

#[tauri::command(async)]
pub fn check_update() -> Reply<Newer> {
    update::check()
        .map(|s| Newer::new(&s))
        .map_err(|e| other(format!("Not checked: {e}")))
}

#[tauri::command(async)]
pub fn download_update() -> Reply<()> {
    let state = update::load();
    let release = state
        .newer()
        .ok_or_else(|| other("There is no newer version"))?;
    update::download(release).map_err(|e| other(format!("Not updated: {e}")))?;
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
    /// Apps the popup would offer.
    offers: Vec<String>,
    /// The link as it would be opened.
    url: String,
}

/// What the router would do, or `None` if it would refuse the link.
#[tauri::command]
pub fn test_link(config: Config, url: &str, app: &str) -> Option<TestResult> {
    if !weburl::is_safe(url) {
        return None;
    }
    let rules = CompiledRules::new(&config.rules);
    let app = Some(app.trim()).filter(|a| !a.is_empty());
    let cleaned = route::cleaned(url, &config);
    let decision = rules.evaluate(&cleaned, app, &config);
    let resolved = |key: &str| config.resolve_browser(key).map(|(k, _)| k.to_owned());
    let mut result = TestResult {
        rule: decision.rule,
        browser: None,
        protocol: None,
        app: None,
        ask: false,
        offers: apps::offers(&config, &cleaned)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        url: cleaned,
    };
    match decision.target {
        Target::Browser(key) => result.browser = resolved(&key),
        Target::Protocol(prefix) => result.protocol = Some(prefix),
        // One that was deleted falls back to the default browser.
        Target::App(key) if config.apps.contains_key(&key) => result.app = Some(key),
        Target::App(_) => result.browser = resolved(&config.default_browser),
        Target::Ask => {
            result.ask = config.popup_enabled;
            result.browser = resolved(&config.default_browser);
        }
    }
    Some(result)
}

#[tauri::command(async)]
pub fn detect_browsers() -> Vec<Detected> {
    detect::detect()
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

/// Programs to suggest for a rule: those that have a window open.
#[tauri::command(async)]
pub fn open_apps() -> Vec<String> {
    sys::open_apps()
}

/// Links per day, which is enough to lay out the whole list.
#[tauri::command(async)]
pub fn history_days(search: &str) -> Reply<Vec<Day>> {
    let mut history = History::open(&paths::history_db())?;
    spool::drain::<HistoryError>(&paths::spool_file(), |e| history.append(e, max_entries()))?;
    Ok(history.days(search)?)
}

#[tauri::command(async)]
pub fn history_page(search: &str, limit: u32, offset: u32) -> Reply<Vec<Row>> {
    let history = History::open(&paths::history_db())?;
    Ok(history.page(search, limit.min(MAX_PAGE), offset)?)
}

#[tauri::command(async)]
pub fn history_remove(id: i64) -> Reply<()> {
    Ok(History::open(&paths::history_db())?.remove(id)?)
}

/// Delete the links of one day. Only those that match, as with `history_days`.
#[tauri::command(async)]
pub fn history_remove_day(day: &str, search: &str) -> Reply<()> {
    Ok(History::open(&paths::history_db())?.remove_day(day, search)?)
}

#[tauri::command(async)]
pub fn history_clear() -> Reply<()> {
    spool::discard(&paths::spool_file()).map_err(other)?;
    Ok(History::open(&paths::history_db())?.clear()?)
}

/// Open a link from the history the way a click would, without the popup.
#[tauri::command(async)]
pub fn open_link(url: String) -> Reply<()> {
    if !weburl::is_safe(&url) {
        return Err(other("This link cannot be opened"));
    }
    let config = config::load(&paths::config_file())?.config;
    let rules = CompiledRules::new(&config.rules);
    if let Action::Open { url, decision, .. } = route::apply_rules(url, None, &config, &rules) {
        launch::execute(&url, &decision, &config).map_err(other)?;
    }
    Ok(())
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
    Registry::default()
        .take_over(&shim, &paths::previous_handler())
        .map_err(other)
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
        .set_title("Export settings")
        .set_file_name(name)
        .add_filter("Settings", &["json"])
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
    gatekeeper_core::diagnostics::report(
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
