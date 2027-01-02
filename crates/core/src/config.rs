//! Configuration schema, v1 migration and atomic persistence.
//!
//! Parsing is deliberately lenient: one bad value falls back to its default
//! instead of discarding the whole file, and unknown fields survive a round trip.

use crate::i18n::tr;
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use indexmap::IndexMap;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::spaces::{self, Space, HOME};

mod rule;

pub use rule::{Rule, RuleKind};

pub const CONFIG_VERSION: u32 = 2;
/// Argument of the settings window, followed by the id of a rule to edit.
pub const RULE_FLAG: &str = "--rule=";
pub const DEFAULT_HISTORY_LIMIT: u32 = 10_000;
const DEFAULT_COPIED_LINK_KEY: &str = "Ctrl+Alt+G";
/// Value the Python app stored in `browser` for protocol rules.
const PROTOCOL_PLACEHOLDER: &str = "__protocol__";
const MAX_NUMBERED_SHORTCUT: usize = 9;
const REPLACE_ATTEMPTS: u32 = 5;
const REPLACE_RETRY_DELAY: Duration = Duration::from_millis(20);

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{}", tr("The settings file does not exist"))]
    Missing,
    #[error("{what}: {0}", what = tr("The settings file is not valid"))]
    Corrupt(String),
    #[error("{}", tr("The settings were changed by something else"))]
    Conflict,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modifier {
    #[default]
    Shift,
    Ctrl,
    Alt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickAction {
    Rules,
    PopupOnly,
    PopupFallback,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// What to do about newer versions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Updates {
    #[default]
    Ask,
    Auto,
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Browser {
    pub command: String,
    pub args: Vec<String>,
    #[serde(rename = "_browser_type", skip_serializing_if = "String::is_empty")]
    pub family: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    /// Opens in this container of Firefox. See `crate::containers`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub container: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A desktop app that opens certain links itself. See `crate::apps`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkApp {
    pub name: String,
    /// `example.com` or `example.com/part`.
    #[serde(deserialize_with = "lenient_list")]
    pub sites: Vec<String>,
    /// The app's own address with placeholders, unless `command` is set.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// A program to start with the link instead.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Key in the popup. Empty picks a free one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shortcut: String,
    /// Open matching links here when no rule says otherwise.
    #[serde(deserialize_with = "lenient")]
    pub always: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PopupItem {
    pub browser: String,
    pub shortcut: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StripParams {
    #[serde(deserialize_with = "lenient")]
    pub enabled: bool,
    /// Parameter names; a trailing `*` matches any suffix.
    #[serde(deserialize_with = "lenient_list")]
    pub params: Vec<String>,
}

impl Default for StripParams {
    fn default() -> Self {
        Self {
            enabled: false,
            params: ["utm_*", "fbclid", "gclid", "msclkid", "mc_eid", "igshid"]
                .map(String::from)
                .to_vec(),
        }
    }
}

/// Looking up where short links lead. See `crate::shortlink`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortLinks {
    /// Off at first, because the service behind the link is asked.
    #[serde(deserialize_with = "lenient")]
    pub enabled: bool,
    #[serde(deserialize_with = "lenient_list")]
    pub sites: Vec<String>,
}

impl Default for ShortLinks {
    fn default() -> Self {
        Self {
            enabled: false,
            sites: [
                "aka.ms",
                "amzn.to",
                "bit.ly",
                "buff.ly",
                "cutt.ly",
                "dub.sh",
                "fb.me",
                "goo.gl",
                "is.gd",
                "lnkd.in",
                "ow.ly",
                "rb.gy",
                "rebrand.ly",
                "s.id",
                "t.co",
                "t.ly",
                "tiny.cc",
                "tinyurl.com",
                "v.gd",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    #[serde(deserialize_with = "lenient_true")]
    pub enabled: bool,
    #[serde(deserialize_with = "history_limit")]
    pub max_entries: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_entries: DEFAULT_HISTORY_LIMIT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(deserialize_with = "lenient")]
    pub version: u32,
    #[serde(deserialize_with = "lenient_map")]
    pub browsers: IndexMap<String, Browser>,
    #[serde(deserialize_with = "lenient_map")]
    pub apps: IndexMap<String, LinkApp>,
    /// Installed apps have been added once.
    #[serde(deserialize_with = "lenient")]
    pub apps_found: bool,
    #[serde(deserialize_with = "lenient_list")]
    pub rules: Vec<Rule>,
    /// Name and look of the first space, whose settings are the ones here.
    #[serde(deserialize_with = "lenient")]
    pub home: Space,
    #[serde(deserialize_with = "lenient_list")]
    pub spaces: Vec<Space>,
    /// Id of the space picked by hand, or empty to go by time.
    #[serde(deserialize_with = "lenient")]
    pub space: String,
    /// When that was, as in `Moment::total`. It lasts until the next scheduled
    /// change.
    #[serde(deserialize_with = "lenient")]
    pub picked_at: i64,
    /// Goes to the next space in any program. Empty means off.
    #[serde(deserialize_with = "lenient")]
    pub next_space_key: String,
    /// Ids of suggested rules the user does not want.
    #[serde(deserialize_with = "lenient_list")]
    pub dismissed_suggestions: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub default_browser: String,
    #[serde(deserialize_with = "lenient_list")]
    pub popup_items: Vec<PopupItem>,
    /// Keys of the browsers that are not used in the first space.
    #[serde(deserialize_with = "lenient_list")]
    pub unused_browsers: Vec<String>,
    #[serde(deserialize_with = "lenient_list")]
    pub unused_apps: Vec<String>,
    #[serde(deserialize_with = "lenient_true")]
    pub popup_enabled: bool,
    #[serde(deserialize_with = "lenient")]
    pub popup_keybind: Modifier,
    #[serde(deserialize_with = "default_click")]
    pub default_click_action: ClickAction,
    #[serde(deserialize_with = "keybind_click")]
    pub keybind_click_action: ClickAction,
    /// Opens the popup for a copied link in any program. Empty means off. See
    /// `crate::hotkey`.
    #[serde(deserialize_with = "copied_link_key")]
    pub copied_link_key: String,
    #[serde(deserialize_with = "lenient")]
    pub theme: Theme,
    /// Code of one of `crate::i18n`, or empty for the language of Windows.
    #[serde(deserialize_with = "lenient")]
    pub language: String,
    #[serde(deserialize_with = "lenient")]
    pub updates: Updates,
    #[serde(deserialize_with = "lenient")]
    pub paused: bool,
    #[serde(deserialize_with = "lenient")]
    pub strip_params: StripParams,
    #[serde(deserialize_with = "lenient")]
    pub skip_redirects: bool,
    #[serde(deserialize_with = "lenient")]
    pub short_links: ShortLinks,
    /// Say for a moment which rule opened a link, and where.
    #[serde(deserialize_with = "lenient_true")]
    pub notices: bool,
    #[serde(deserialize_with = "lenient")]
    pub history: HistorySettings,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            browsers: IndexMap::new(),
            apps: IndexMap::new(),
            apps_found: false,
            rules: Vec::new(),
            home: Space::default().into_home(),
            spaces: Vec::new(),
            space: String::new(),
            picked_at: 0,
            next_space_key: String::new(),
            dismissed_suggestions: Vec::new(),
            default_browser: String::new(),
            popup_items: Vec::new(),
            unused_browsers: Vec::new(),
            unused_apps: Vec::new(),
            popup_enabled: true,
            popup_keybind: Modifier::default(),
            default_click_action: ClickAction::Rules,
            keybind_click_action: ClickAction::PopupOnly,
            copied_link_key: DEFAULT_COPIED_LINK_KEY.into(),
            theme: Theme::default(),
            language: String::new(),
            updates: Updates::default(),
            paused: false,
            strip_params: StripParams::default(),
            skip_redirects: false,
            short_links: ShortLinks::default(),
            notices: true,
            history: HistorySettings::default(),
            extra: Map::new(),
        }
    }
}

fn parse_or<T: DeserializeOwned>(value: Value, fallback: T) -> T {
    serde_json::from_value(value).unwrap_or(fallback)
}

pub(crate) fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    d: D,
) -> Result<T, D::Error> {
    Ok(parse_or(Value::deserialize(d)?, T::default()))
}

fn lenient_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(parse_or(Value::deserialize(d)?, true))
}

fn history_limit<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(parse_or(Value::deserialize(d)?, DEFAULT_HISTORY_LIMIT))
}

fn default_click<'de, D: Deserializer<'de>>(d: D) -> Result<ClickAction, D::Error> {
    Ok(parse_or(Value::deserialize(d)?, ClickAction::Rules))
}

fn keybind_click<'de, D: Deserializer<'de>>(d: D) -> Result<ClickAction, D::Error> {
    Ok(parse_or(Value::deserialize(d)?, ClickAction::PopupOnly))
}

fn copied_link_key<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(parse_or(
        Value::deserialize(d)?,
        DEFAULT_COPIED_LINK_KEY.into(),
    ))
}

pub(crate) fn lenient_list<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        _ => Vec::new(),
    })
}

fn lenient_map<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<IndexMap<String, T>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Object(items) => items
            .into_iter()
            .filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?)))
            .collect(),
        _ => IndexMap::new(),
    })
}

impl Config {
    /// Parse any supported schema version and normalize it to the current one.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        Self::parse_checked(text).map(|(config, _)| config)
    }

    /// Also reports whether saving the result would lose something from `text`.
    fn parse_checked(text: &str) -> Result<(Self, bool), ConfigError> {
        let text = text.trim_start_matches('\u{feff}');
        let value: Value =
            serde_json::from_str(text).map_err(|e| ConfigError::Corrupt(e.to_string()))?;
        let Value::Object(root) = value else {
            return Err(ConfigError::Corrupt("root is not an object".into()));
        };
        let upgraded = Value::Object(upgrade_modes(upgrade_v1(root)));
        let config: Self = serde_json::from_value(upgraded.clone())
            .map_err(|e| ConfigError::Corrupt(e.to_string()))?;
        let is_lossy = serde_json::to_value(&config).map_or(true, |v| !is_preserved(&upgraded, &v));
        Ok((config.normalized(), is_lossy))
    }

    pub fn to_json(&self) -> String {
        // Every field is a string-keyed map, list or scalar, so this cannot fail.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Fill in values the schema requires but older files lack.
    pub fn normalized(self) -> Self {
        let ids = unique_ids(self.rules.iter().map(|r| r.id.as_str()), 'r');
        let rules = self.rules.into_iter().zip(ids);
        let home = self.home.into_home();
        // The first space keeps its id, whatever the others say theirs is.
        let taken = std::iter::once(HOME);
        let ids = unique_ids(taken.chain(self.spaces.iter().map(|s| s.id.as_str())), 's');
        let spaces = self.spaces.into_iter().zip(ids.into_iter().skip(1));
        let spaces = spaces.map(|(space, id)| Space { id, ..space }).collect();
        let spaces = spaces::with_looks(spaces, &home);
        let config = Self {
            version: self.version.max(CONFIG_VERSION),
            rules: rules.map(|(rule, id)| Rule { id, ..rule }).collect(),
            spaces: Vec::new(),
            home,
            ..self
        };
        let spaces = spaces.into_iter().map(|s| config.completed(s)).collect();
        Self { spaces, ..config }
    }

    /// Browser for `key`, degrading to a usable one so links still open when
    /// the config references something that was removed.
    pub fn resolve_browser(&self, key: &str) -> Option<(&str, &Browser)> {
        std::iter::once(key)
            .chain(std::iter::once(self.default_browser.as_str()))
            .chain(self.popup_items.iter().map(|i| i.browser.as_str()))
            .chain(self.browsers.keys().map(String::as_str))
            .filter_map(|k| self.browsers.get_key_value(k))
            .find(|(_, b)| !b.command.is_empty())
            .map(|(k, b)| (k.as_str(), b))
    }

    pub fn label(&self, key: &str) -> String {
        match self.browsers.get(key) {
            Some(b) if !b.display_name.is_empty() => b.display_name.clone(),
            _ => prettify(key),
        }
    }
}

/// The ids themselves where possible, and new ones for those missing or taken.
fn unique_ids<'a>(ids: impl Iterator<Item = &'a str>, prefix: char) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    // Never looked at twice, so that a hostile file cannot make this slow.
    let mut next = 1;
    ids.enumerate()
        .map(|(i, id)| {
            let mut id = id.to_owned();
            next = next.max(i + 1);
            while id.is_empty() || !used.insert(id.clone()) {
                id = format!("{prefix}{next}");
                next += 1;
            }
            id
        })
        .collect()
}

/// Whether everything in `old` is still present in `new`.
fn is_preserved(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| match b.get(k) {
            Some(n) => k == "version" || is_preserved(v, n),
            // Empty strings are left out when saving.
            None => v == "",
        }),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| is_preserved(x, y))
        }
        (a, b) => a == b,
    }
}

/// `chrome_profile_1` -> `Chrome Profile 1`, leaving deliberate casing alone.
pub fn prettify(key: &str) -> String {
    let spaced = key.replace('_', " ");
    if spaced.chars().any(char::is_uppercase) {
        return spaced;
    }
    spaced
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn legacy_rules(map: &Map<String, Value>, kind: &str) -> Vec<Value> {
    map.iter()
        .map(|(k, v)| serde_json::json!({ "type": kind, "match": k, "browser": v }))
        .collect()
}

/// Spaces were called focus modes, and the first one was having none.
fn upgrade_modes(mut root: Map<String, Value>) -> Map<String, Value> {
    const NO_MODE: &str = "off";
    let rename = |object: &mut Map<String, Value>, from: &str, to: &str| {
        if let Some(value) = object.remove(from) {
            object.entry(to).or_insert(value);
        }
    };
    if root.get("mode").and_then(Value::as_str) == Some(NO_MODE) {
        root.insert("mode".into(), HOME.into());
    }
    rename(&mut root, "mode", "space");
    rename(&mut root, "modes", "spaces");
    if let Some(Value::Array(rules)) = root.get_mut("rules") {
        for rule in rules.iter_mut().filter_map(Value::as_object_mut) {
            rename(rule, "modes", "spaces");
        }
    }
    root
}

/// Settings of the Python app, whose rules had two older shapes.
fn upgrade_v1(mut root: Map<String, Value>) -> Map<String, Value> {
    let mut rules = match root.remove("domain_rules") {
        Some(Value::Object(m)) => legacy_rules(&m, "domain"),
        _ => Vec::new(),
    };
    match root.remove("rules") {
        Some(Value::Object(m)) => rules.extend(legacy_rules(&m, "app")),
        Some(Value::Array(a)) => rules.extend(a),
        _ => {}
    }
    for rule in rules.iter_mut().filter_map(Value::as_object_mut) {
        if rule.get("browser").and_then(Value::as_str) == Some(PROTOCOL_PLACEHOLDER) {
            rule.remove("browser");
        }
    }
    root.insert("rules".into(), Value::Array(rules));

    if !matches!(root.get("popup_items"), Some(Value::Array(_))) {
        let items = default_popup_items(root.get("browsers"));
        root.insert("popup_items".into(), items);
    }
    if let Some(Value::Object(browsers)) = root.get_mut("browsers") {
        for browser in browsers.values_mut().filter_map(Value::as_object_mut) {
            browser.remove("show_in_popup");
        }
    }
    root
}

fn default_popup_items(browsers: Option<&Value>) -> Value {
    let Some(Value::Object(browsers)) = browsers else {
        return Value::Array(Vec::new());
    };
    let mut names: Vec<&String> = browsers
        .iter()
        .filter(|(_, b)| b.get("show_in_popup") != Some(&Value::Bool(false)))
        .map(|(k, _)| k)
        .collect();
    names.sort();
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let shortcut = if i < MAX_NUMBERED_SHORTCUT {
                (i + 1).to_string()
            } else {
                String::new()
            };
            serde_json::json!({ "browser": name, "shortcut": shortcut })
        })
        .collect()
}

/// A config together with a fingerprint of the bytes it came from.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub config: Config,
    pub stamp: u64,
    /// Parts of the file were not understood and would vanish on save.
    pub is_lossy: bool,
}

fn stamp(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

pub fn load(path: &Path) -> Result<Snapshot, ConfigError> {
    let bytes = fs::read(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ConfigError::Missing,
        _ => ConfigError::Io(e),
    })?;
    let text = std::str::from_utf8(&bytes).map_err(|e| ConfigError::Corrupt(e.to_string()))?;
    let (config, is_lossy) = Config::parse_checked(text)?;
    Ok(Snapshot {
        config,
        stamp: stamp(&bytes),
        is_lossy,
    })
}

/// Load for a process that may later save. An unreadable file is moved aside so
/// a save cannot destroy recoverable data. Returns the backup path if one was made.
pub fn load_or_recover(path: &Path) -> Result<(Snapshot, Option<PathBuf>), ConfigError> {
    let empty = Snapshot {
        config: Config::default(),
        stamp: 0,
        is_lossy: false,
    };
    // Locked, so that a file another process just repaired is not moved.
    let _lock = lock_for(path)?;
    match load(path) {
        Ok(s) => Ok((s, None)),
        Err(ConfigError::Missing) => Ok((empty, None)),
        Err(ConfigError::Corrupt(_)) => {
            let backup = backup_name(path, "corrupt");
            fs::rename(path, &backup)?;
            Ok((empty, Some(backup)))
        }
        Err(e) => Err(e),
    }
}

fn backup_name(path: &Path, reason: &str) -> PathBuf {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    path.with_extension(format!("json.{reason}.{millis}"))
}

/// Keep the original if it holds anything the next save would drop.
/// Call with the lock held.
fn preserve_lossy(path: &Path) -> io::Result<()> {
    if load(path).is_ok_and(|s| s.is_lossy) {
        fs::copy(path, backup_name(path, "original"))?;
    }
    Ok(())
}

pub(crate) fn lock_for(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Save only if the file still matches `expected` (0 = did not exist).
/// Returns the new stamp.
pub fn save_if_unchanged(path: &Path, config: &Config, expected: u64) -> Result<u64, ConfigError> {
    let _lock = lock_for(path)?;
    let current = match fs::read(path) {
        Ok(bytes) => stamp(&bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e.into()),
    };
    if current != expected {
        return Err(ConfigError::Conflict);
    }
    preserve_lossy(path)?;
    let text = config.to_json();
    write_atomic(path, text.as_bytes())?;
    Ok(stamp(text.as_bytes()))
}

/// Read-modify-write under the cross-process lock.
pub fn update(path: &Path, change: impl FnOnce(&Config) -> Config) -> Result<Config, ConfigError> {
    let _lock = lock_for(path)?;
    let current = match load(path) {
        Ok(s) => s.config,
        Err(ConfigError::Missing) => Config::default(),
        Err(e) => return Err(e),
    };
    preserve_lossy(path)?;
    let next = change(&current);
    write_atomic(path, next.to_json().as_bytes())?;
    Ok(next)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let result = write_and_replace(&tmp, path, bytes);
    if result.is_err() {
        // Best effort: the original error is the one worth reporting.
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_and_replace(tmp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // Readers and antivirus can hold the target open for a moment.
    let mut attempt = 1;
    loop {
        match fs::rename(tmp, path) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < REPLACE_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(REPLACE_RETRY_DELAY);
            }
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests;
