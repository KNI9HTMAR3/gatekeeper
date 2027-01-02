//! A summary for bug reports, which people post in public. It must not tell
//! which sites, programs or accounts someone uses.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt::Write,
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use windows_registry::LOCAL_MACHINE;

use crate::{
    config::{Browser, Config, ConfigError, RuleKind},
    paths,
    registry::Registry,
};

const MAX_LOG_LINES: usize = 30;
/// Others are counted without their name, which can be anything.
const KNOWN_BROWSERS: [&str; 8] = [
    "chrome", "edge", "firefox", "brave", "opera", "vivaldi", "arc", "zen",
];

/// `webview` is the version of the engine that shows the settings.
pub fn report(
    config: Result<&Config, &ConfigError>,
    registry: &Registry,
    version: &str,
    webview: &str,
) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let log = match std::fs::read(paths::log_file()) {
        Ok(bytes) => recent(&String::from_utf8_lossy(&bytes), now),
        Err(e) => format!("not readable: {}", e.kind()),
    };
    let summary = summary(config, registry, version, webview);
    format!("{summary}\nLog\n{log}")
}

fn summary(
    config: Result<&Config, &ConfigError>,
    registry: &Registry,
    version: &str,
    webview: &str,
) -> String {
    format!(
        "Betterlink {version}\n{}\nWebView2 {webview}\nDefault for links: {}\nStarts with Windows: {}\n\n{}",
        windows_version(),
        yes_no(registry.is_default()),
        yes_no(registry.autostart().is_some()),
        config.map_or_else(
            |e| format!("Settings not loaded: {}\n", without_private(&e.to_string())),
            settings
        ),
    )
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn windows_version() -> String {
    let Ok(key) = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
        return "Windows, version unknown".into();
    };
    let text = |name| key.get_string(name).unwrap_or_default();
    let patch = key.get_u32("UBR").unwrap_or_default();
    format!(
        "Windows {}, build {}.{patch}",
        text("DisplayVersion"),
        text("CurrentBuildNumber")
    )
}

fn settings(config: &Config) -> String {
    let mut browsers = BTreeMap::new();
    for browser in config.browsers.values() {
        *browsers.entry(family(browser)).or_insert(0) += 1;
    }
    let browsers: Vec<_> = browsers.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let mut kinds = BTreeMap::new();
    for rule in &config.rules {
        let kind = match &rule.kind {
            // Holds the text from the file.
            RuleKind::Other(_) => "Other".into(),
            known => format!("{known:?}"),
        };
        *kinds.entry(kind).or_insert(0) += 1;
    }
    let rules: Vec<_> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let mut out = String::from("Settings\n");
    // Writing to a string cannot fail.
    let _ = writeln!(out, "Browsers: {}", list(&browsers));
    let _ = writeln!(out, "Apps: {}", config.apps.len());
    let _ = writeln!(out, "Rules: {}", list(&rules));
    let _ = writeln!(
        out,
        "Spaces: {}, by time: {}, rules by time: {}, private rules: {}, blocking: {}",
        config.all_spaces().count(),
        config
            .spaces
            .iter()
            .filter(|s| s.schedule.is_some())
            .count(),
        config.rules.iter().filter(|r| r.schedule.is_some()).count(),
        config.rules.iter().filter(|r| r.private).count(),
        config.rules.iter().filter(|r| r.block).count()
    );
    for (i, space) in config.all_spaces().enumerate() {
        let browsers = config.browsers.keys();
        let apps = config.apps.keys();
        let unused = browsers.filter(|k| !config.uses_browser(k, space)).count()
            + apps.filter(|k| !config.uses_app(k, space)).count();
        // Their names are the user's own words, so they are only counted.
        let _ = writeln!(
            out,
            "Space {}: popup {}, {} items, {:?}, click: {:?}, with key: {:?}, unused: {}",
            i + 1,
            if config.is_popup_on_in(space) {
                "on"
            } else {
                "off"
            },
            config.popup_items_in(space).len(),
            config.popup_key_in(space),
            config.click_action_in(space),
            config.key_action_in(space),
            unused
        );
    }
    let _ = writeln!(
        out,
        "Paused: {}, skips redirects: {}, removes tracking: {}, looks up short links: {}, notices: {}, history: {}",
        yes_no(config.paused),
        yes_no(config.skip_redirects),
        yes_no(config.strip_params.enabled),
        yes_no(config.short_links.enabled),
        yes_no(config.notices),
        yes_no(config.history.enabled)
    );
    out
}

/// Older settings have no type, so fall back to the program's name.
fn family(browser: &Browser) -> &'static str {
    let program = browser.command.rsplit(['\\', '/']).next();
    let program = program.unwrap_or_default().to_ascii_lowercase();
    let program = program.strip_prefix("ms").unwrap_or(&program);
    let known = KNOWN_BROWSERS.iter();
    known
        .clone()
        .find(|k| **k == browser.family)
        .or_else(|| {
            known
                .clone()
                .find(|k| program.strip_suffix(".exe") == Some(**k))
        })
        .unwrap_or(&"other")
}

fn list(items: &[String]) -> Cow<'static, str> {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(", ").into()
    }
}

/// The last lines of the log, newest last, with ages instead of times.
fn recent(log: &str, now: u64) -> String {
    let entries: Vec<_> = log.lines().filter_map(entry).collect();
    let entries = &entries[entries.len().saturating_sub(MAX_LOG_LINES)..];
    let lines: Vec<_> = entries
        .iter()
        .map(|(time, message)| {
            let age = age(now.saturating_sub(*time));
            format!("{age}  {}", without_private(message))
        })
        .collect();
    lines.join("\n")
}

/// Time and message of a log line. Older logs also hold the rest of messages
/// that span several lines, such as the pattern of a broken rule.
fn entry(line: &str) -> Option<(u64, &str)> {
    let (time, rest) = line.split_once(" [")?;
    let (process, message) = rest.split_once("] ")?;
    process.parse::<u32>().ok()?;
    Some((time.parse().ok()?, message))
}

fn age(secs: u64) -> String {
    match secs / 60 {
        m @ 0..60 => format!("{m}m ago"),
        m @ 60..2880 => format!("{}h ago", m / 60),
        m => format!("{}d ago", m / 1440),
    }
}

/// Messages can quote the settings file, a rule or a path. Where a path ends is
/// not always clear, so everything up to the next part of the message goes.
fn without_private(line: &str) -> String {
    #[allow(clippy::unwrap_used)] // Constant patterns, covered by the tests.
    static PATTERNS: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
        [
            (r"(?s)(rule #\d+ is off).*", "$1"),
            (r#"(?s)"[^"]*("|$)"#, "<text>"),
            (r"(?s)`[^`]*(`|$)", "<text>"),
            (r"(?i)\b[a-z][a-z0-9+.-]+://\S*", "<link>"),
            (r"(?i)(\b[a-z]:[\\/]|\\\\).*?(: |$)", "<path>$2"),
        ]
        .map(|(pattern, with)| (Regex::new(pattern).unwrap(), with))
    });
    PATTERNS.iter().fold(line.to_owned(), |line, (p, with)| {
        p.replace_all(&line, *with).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_lines_lose_everything_private() {
        for (line, expected) in [
            ("rule #3 is off: bad pattern secret.test(", "rule #3 is off"),
            (
                r#"config not loaded: invalid type: string "secret.test", expected a map"#,
                "config not loaded: invalid type: string <text>, expected a map",
            ),
            (
                "unknown variant `secret.test`, x",
                "unknown variant <text>, x",
            ),
            ("cut off \"secret.te", "cut off <text>"),
            (
                "no program for steam://run/secret?a=b now",
                "no program for <link> now",
            ),
            (r"moved to C:\Users\Jo Smith\x.json", "moved to <path>"),
            (r"moved to \\server\jo\x.json", "moved to <path>"),
            (r"C:/Users/Jo Smith/x.exe: not found", "<path>: not found"),
            ("daemon started", "daemon started"),
        ] {
            assert_eq!(without_private(line), expected);
        }
    }

    #[test]
    fn only_recent_lines_are_shown_with_their_age() {
        let log: String = (0..100).map(|i| format!("{} [7] n{i}\n", i * 60)).collect();
        let text = recent(&log, 99 * 60);
        assert_eq!(text.lines().count(), MAX_LOG_LINES);
        assert!(text.starts_with("29m ago  n70"), "{text}");
        assert!(text.ends_with("0m ago  n99"));
        assert_eq!(recent("", 0), "");
        let rule =
            "5 [7] rule #1 is off: regex parse error:\n    secret(\n    ^\n6 [7] x\n9 [no] y\n";
        assert_eq!(recent(rule, 6), "0m ago  rule #1 is off\n0m ago  x");
        assert_eq!([age(7200), age(3 * 86400)], ["2h ago", "3d ago"]);
    }

    #[test]
    fn settings_are_counted_but_not_named() {
        let config = Config::parse(
            r#"{"browsers":{
                "work":{"command":"C:\\secret.exe","_browser_type":"chrome","display_name":"Secret"},
                "old":{"command":"C:\\x\\MSEdge.exe"},
                "own":{"command":"C:\\secret.exe","_browser_type":"secret"}},
              "apps":{"secret":{"name":"Secret","sites":["secret.test"],"link":"secret://{url}"}},
              "rules":[{"type":"domain","match":"secret.test","browser":"work"},{"type":"secret","match":"x"}]}"#,
        )
        .unwrap();
        let text = summary(
            Ok(&config),
            &Registry::new(r"Software\BetterlinkTest-none"),
            "1.2.3",
            "9",
        );
        assert!(text.starts_with("Betterlink 1.2.3\nWindows "), "{text}");
        assert!(
            text.contains(
                "Browsers: 1 chrome, 1 edge, 1 other\nApps: 1\nRules: 1 Domain, 1 Other\n"
            ),
            "{text}"
        );
        assert!(text.contains("Default for links: no"));
        assert!(!text.to_lowercase().contains("secret"), "{text}");
        let broken = Config::parse(r#"{"rules":"secret.test"#).unwrap_err();
        let text = summary(
            Err(&broken),
            &Registry::new(r"Software\BetterlinkTest-none"),
            "1",
            "9",
        );
        assert!(
            text.contains("Settings not loaded: ") && !text.contains("secret"),
            "{text}"
        );
        assert!(settings(&Config::default()).contains("Rules: none"));
    }
}
