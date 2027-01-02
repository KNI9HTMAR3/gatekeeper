//! Starting browsers and protocol handlers. Nothing goes through a shell
//! command line, so URL content cannot be interpreted as a command.

use crate::i18n::tr;
use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

use url::Url;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
        },
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
            WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL},
        },
    },
};

use crate::{
    apps,
    config::{Browser, Config, LinkApp},
    containers, detect, paths,
    rules::{validate_protocol, Decision, Target},
    webapps, weburl,
};

const ASFW_ANY: u32 = u32::MAX;

fn exe_name(browser: &Browser) -> String {
    Path::new(&browser.command)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_firefox_family(browser: &Browser) -> bool {
    const NAMES: [&str; 6] = [
        "firefox",
        "zen",
        "waterfox",
        "librewolf",
        "floorp",
        "mullvadbrowser",
    ];
    let exe = exe_name(browser);
    NAMES.contains(&exe.as_str()) || NAMES.contains(&browser.family.as_str())
}

/// Arguments that open `url`. Chromium honours `--` as "end of switches".
/// Firefox instead skips the argument that follows an unknown flag, so `--`
/// would make it drop the URL.
pub fn arguments(browser: &Browser, url: &str) -> Vec<String> {
    let guard = if is_firefox_family(browser) {
        "-url"
    } else {
        "--"
    };
    browser
        .args
        .iter()
        .cloned()
        .chain([guard.to_owned(), url.to_owned()])
        .collect()
}

/// The switch that opens a private window, if this browser is known to have one.
pub fn private_switch(browser: &Browser) -> Option<&'static str> {
    // Private windows have no containers.
    if !browser.container.is_empty() {
        return None;
    }
    if is_firefox_family(browser) {
        return Some("-private-window");
    }
    let exe = exe_name(browser);
    let is = |name: &str| browser.family == name || exe == name;
    if is("edge") || exe == "msedge" {
        Some("--inprivate")
    } else if is("opera") {
        Some("--private")
    } else if ["chrome", "brave", "vivaldi", "chromium"]
        .into_iter()
        .any(is)
    {
        Some("--incognito")
    } else {
        None
    }
}

/// Open `url` in a private window. Never falls back to a normal one.
pub fn open_private(browser: &Browser, url: &str) -> io::Result<()> {
    let switch = private_switch(browser).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            tr("This browser has no private window that Betterlink knows"),
        )
    })?;
    if is_firefox_family(browser) {
        // Here the link is the value of the switch.
        let args = browser.args.iter().map(String::as_str);
        return start(&browser.command, args.chain([switch, url]), url);
    }
    let private = Browser {
        args: browser
            .args
            .iter()
            .cloned()
            .chain([switch.to_owned()])
            .collect(),
        ..browser.clone()
    };
    open_browser(&private, url)
}

pub fn open_browser(browser: &Browser, url: &str) -> io::Result<()> {
    let is_web = matches!(weburl::scheme(url).as_deref(), Some("http" | "https"));
    if is_web && containers::is_id(&browser.container) && is_firefox_family(browser) {
        return containers::open(browser, url);
    }
    let args = arguments(browser, url);
    start(&browser.command, args.iter().map(String::as_str), url)
}

/// Hand over `address`, made by us to stand for `url`.
pub(crate) fn open_in_place_of(browser: &Browser, address: &str, url: &str) -> io::Result<()> {
    let args = arguments(browser, address);
    start(&browser.command, args.iter().map(String::as_str), url)
}

/// Open `url` in a desktop app.
pub fn open_app(app: &LinkApp, url: &str) -> io::Result<()> {
    if app.command.is_empty() {
        let address = apps::fill(&app.link, url).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                tr("This is not a link for this app"),
            )
        })?;
        return open_protocol(&address, url);
    }
    if webapps::is_gone(app) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            tr("This web app is no longer installed"),
        ));
    }
    let has_place = app.args.iter().any(|a| a.contains("{url}"));
    let args: Vec<String> = app
        .args
        .iter()
        .map(|a| a.replace("{url}", url))
        .chain(
            (!has_place)
                .then(|| webapps::link_argument(app, url).unwrap_or_else(|| url.to_owned())),
        )
        .collect();
    start(&app.command, args.iter().map(String::as_str), url)
}

fn start<'a>(command: &str, args: impl Iterator<Item = &'a str>, url: &str) -> io::Result<()> {
    if !weburl::is_safe(url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe URL"));
    }
    allow_foreground();
    Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Pass on our right to take the foreground, so the browser can raise itself.
pub fn allow_foreground() {
    // SAFETY: no pointers involved. Failure only means we had no such right.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Windows pastes this into the handler's command line, normally between quotes.
/// A quote, or a backslash before the closing one, would add extra arguments.
fn quoted_safely(address: &str) -> String {
    address
        .trim()
        .replace('"', "%22")
        .replace(' ', "%20")
        .replace('\\', "%5C")
}

/// The link is written as it was understood when its site was checked, because
/// the app may read an unusual one differently.
fn protocol_address(prefix: &str, url: &str) -> String {
    let link = Url::parse(url).map_or_else(|_| url.to_owned(), String::from);
    format!("{}{link}", prefix.trim())
}

/// Open `address`, which was made from `url`, with the app registered for it.
fn open_protocol(address: &str, url: &str) -> io::Result<()> {
    validate_protocol(address).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if !weburl::is_safe(url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe URL"));
    }
    shell_open(&quoted_safely(address))
}

/// Open a fixed address chosen by us, such as a Windows Settings page.
pub fn open_system_page(address: &'static str) -> io::Result<()> {
    shell_open(address)
}

fn shell_open(target: &str) -> io::Result<()> {
    allow_foreground();
    let target = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Finish before returning: this thread may exit right afterwards.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `target` outlives the call; CoUninitialize is only called to
    // balance a successful CoInitializeEx.
    let result = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = ShellExecuteExW(&mut info);
        if com.is_ok() {
            CoUninitialize();
        }
        result
    };
    result.map_err(|e| io::Error::other(format!("{}: {}", tr("No app opened it"), e.message())))
}

/// Installed browsers to try when nothing in the config works. A separate
/// installation, such as a test run, must never reach the user's own browsers.
fn last_resorts(is_isolated: bool) -> Vec<detect::Detected> {
    if is_isolated {
        Vec::new()
    } else {
        detect::detect()
    }
}

/// Carry out a decision and return the name of what was opened. A target that
/// cannot start degrades to another browser, so a click is never lost.
pub fn execute(url: &str, decision: &Decision, config: &Config) -> io::Result<String> {
    if decision.target == Target::Block {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            tr("One of your rules blocks this link."),
        ));
    }
    if let (true, Target::Browser(key)) = (decision.is_private, &decision.target) {
        // The one exception: a window that is not private would be worse.
        let browser = config.browsers.get(key).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                tr("The browser of this rule was removed"),
            )
        })?;
        return open_private(browser, url).map(|()| key.clone());
    }
    let default = config.default_browser_in(config.active_space());
    let first_error = match &decision.target {
        Target::Protocol(prefix) => match open_protocol(&protocol_address(prefix, url), url) {
            Ok(()) => return Ok(prefix.clone()),
            Err(e) => e,
        },
        Target::Browser(key) => match open_key(key, url, config) {
            Ok(name) => return Ok(name),
            Err(e) => e,
        },
        Target::App(key) => match open_app_key(key, url, config) {
            Ok(()) => return Ok(key.clone()),
            Err(e) => e,
        },
        Target::Ask | Target::Block => match open_key(default, url, config) {
            Ok(name) => return Ok(name),
            Err(e) => e,
        },
    };
    crate::log::write(&format!("target failed, trying others: {first_error}"));
    let others = [default, &config.default_browser]
        .into_iter()
        .chain(config.browsers.keys().map(String::as_str));
    for key in others {
        if let Ok(name) = open_key(key, url, config) {
            return Ok(name);
        }
    }
    for found in last_resorts(paths::has_own_data_dir()) {
        if open_browser(&found.browser, url).is_ok() {
            return Ok(found.key);
        }
    }
    Err(first_error)
}

fn open_app_key(key: &str, url: &str, config: &Config) -> io::Result<()> {
    let app = config
        .apps
        .get(key)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no app \"{key}\"")))?;
    open_app(app, url)
}

fn open_key(key: &str, url: &str, config: &Config) -> io::Result<String> {
    let (name, browser) = config
        .resolve_browser(key)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no browser configured"))?;
    open_browser(browser, url).map(|()| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_link_never_opens_in_another_way() {
        // Would start, if anything fell back to it.
        let normal = Browser {
            command: r"C:\Windows\System32\where.exe".into(),
            ..Browser::default()
        };
        let config = Config {
            browsers: [("a".to_owned(), normal)].into_iter().collect(),
            default_browser: "a".into(),
            ..Config::default()
        };
        for key in ["a", "removed"] {
            let decision = Decision {
                target: Target::Browser(key.into()),
                rule: Some(0),
                is_private: true,
            };
            assert!(execute("https://a.test", &decision, &config).is_err());
        }
    }

    #[test]
    fn a_blocked_link_opens_nothing() {
        let decision = Decision {
            target: Target::Block,
            rule: Some(0),
            is_private: false,
        };
        let result = execute("https://a.test", &decision, &Config::default());
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }

    fn browser(command: &str) -> Browser {
        Browser {
            command: command.into(),
            args: vec!["-P".into(), "Me".into()],
            ..Browser::default()
        }
    }

    #[test]
    fn url_guard_depends_on_browser_family() {
        let args = |c| arguments(&browser(c), "https://a");
        assert_eq!(args(r"C:\x\chrome.exe"), ["-P", "Me", "--", "https://a"]);
        assert_eq!(args(r"C:\x\Zen.exe"), ["-P", "Me", "-url", "https://a"]);
        assert_eq!(args("C:/x/firefox.exe")[2], "-url");
    }

    #[test]
    fn protocol_target_cannot_break_out_of_quotes() {
        let url = r#"https://store.steampowered.com/x" --injected=1 "\"#;
        let target = quoted_safely(&format!("steam://openurl/{url}"));
        assert_eq!(
            target,
            "steam://openurl/https://store.steampowered.com/x%22%20--injected=1%20%22%5C"
        );
    }

    #[test]
    fn protocol_rules_pass_on_the_site_that_was_checked() {
        assert_eq!(
            protocol_address("steam://openurl/ ", r"https://a.test\@evil.test/x"),
            "steam://openurl/https://a.test/@evil.test/x"
        );
    }

    #[test]
    fn unsafe_input_never_starts_a_process() {
        let kind = |r: io::Result<()>| r.unwrap_err().kind();
        assert_eq!(
            kind(open_browser(&browser("cmd.exe"), "--help")),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(open_protocol("javascript:https://a", "https://a")),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn private_windows_only_where_the_switch_is_known() {
        let with = |command: &str, family: &str| Browser {
            family: family.into(),
            ..browser(command)
        };
        for (command, family, expected) in [
            (r"C:\x\chrome.exe", "", Some("--incognito")),
            (r"C:\x\msedge.exe", "", Some("--inprivate")),
            (r"C:\x\launcher.exe", "opera", Some("--private")),
            (r"C:\x\zen.exe", "", Some("-private-window")),
            (r"C:\x\mytool.exe", "", None),
        ] {
            assert_eq!(private_switch(&with(command, family)), expected);
        }
        let unknown = open_private(&browser("mytool.exe"), "https://a");
        assert_eq!(unknown.unwrap_err().kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn a_missing_app_or_part_is_an_error() {
        let config = Config::default();
        assert!(open_app_key("gone", "https://a", &config).is_err());
        let app = LinkApp {
            link: "x-none:{2}".into(),
            ..LinkApp::default()
        };
        assert!(open_app(&app, "https://a.com/1").is_err());
    }

    #[test]
    fn a_test_run_never_reaches_real_browsers() {
        assert!(last_resorts(true).is_empty());
    }
}
