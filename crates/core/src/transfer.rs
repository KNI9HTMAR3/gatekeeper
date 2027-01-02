//! Settings files that come from another computer or another person.
//!
//! They can name any program, so reading one changes nothing and does not even
//! touch the programs on network drives: looking there would sign in to them.

use crate::i18n::tr;
use std::path::Path;

use serde::Serialize;

use crate::{
    config::{Config, ConfigError, CONFIG_VERSION},
    webapps,
};

/// Far above any real settings file.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_PROGRAMS: usize = 500;
const MAX_RULES: usize = 20_000;

#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    #[error("{}", tr("This file is too large to be a settings file"))]
    TooLarge,
    #[error("{}", tr("This is not a Betterlink settings file"))]
    Foreign,
    #[error(
        "{}",
        tr("This file comes from a newer version of Betterlink. Update first")
    )]
    Newer,
}

#[derive(Debug, Serialize)]
pub struct Incoming {
    pub config: Config,
    /// `browser:key` and `app:key` of programs that are not on this computer.
    pub missing: Vec<String>,
}

pub fn read(text: &str) -> Result<Incoming, TransferError> {
    if text.len() > MAX_BYTES {
        return Err(TransferError::TooLarge);
    }
    let config = Config::parse(text).map_err(|_: ConfigError| TransferError::Foreign)?;
    if config.browsers.is_empty() && config.apps.is_empty() && config.rules.is_empty() {
        return Err(TransferError::Foreign);
    }
    if config.version > CONFIG_VERSION {
        return Err(TransferError::Newer);
    }
    if config.browsers.len() + config.apps.len() > MAX_PROGRAMS || config.rules.len() > MAX_RULES {
        return Err(TransferError::TooLarge);
    }
    let missing = missing_programs(&config, |p| p.is_file());
    Ok(Incoming { config, missing })
}

fn missing_programs(config: &Config, exists: impl Fn(&Path) -> bool) -> Vec<String> {
    let is_missing = |command: &str| is_on_a_drive(command) && !exists(Path::new(command));
    let browsers = config
        .browsers
        .iter()
        .filter(|(_, b)| is_missing(&b.command))
        .map(|(key, _)| format!("browser:{key}"));
    let apps = config
        .apps
        .iter()
        .filter(|(_, a)| is_missing(&a.command) || webapps::is_gone(a))
        .map(|(key, _)| format!("app:{key}"));
    browsers.chain(apps).collect()
}

/// `C:\...`, as opposed to `\\server\...` or a bare name.
pub(crate) fn is_on_a_drive(command: &str) -> bool {
    matches!(command.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn only_settings_files_of_a_known_version_are_read() {
        let read = |text: &str| read(text).map(|i| i.config);
        for foreign in ["", "[]", "{}", r#"{"name":"left-pad"}"#, "not json"] {
            assert!(
                matches!(read(foreign), Err(TransferError::Foreign)),
                "{foreign}"
            );
        }
        let newer = r#"{"version":99,"browsers":{"a":{"command":"a.exe"}}}"#;
        assert!(matches!(read(newer), Err(TransferError::Newer)));
        let large = " ".repeat(MAX_BYTES + 1);
        assert!(matches!(read(&large), Err(TransferError::TooLarge)));
        let many: Vec<_> = (0..=MAX_PROGRAMS)
            .map(|i| format!(r#""b{i}":{{"command":"a.exe"}}"#))
            .collect();
        let many = format!(r#"{{"browsers":{{{}}}}}"#, many.join(","));
        assert!(matches!(read(&many), Err(TransferError::TooLarge)));
    }

    #[test]
    fn an_exported_config_comes_back_the_same() {
        let text = r#"{"browsers":{"a":{"command":"a.exe","args":["--x"]}},
            "rules":[{"type":"domain","match":"a.test","browser":"a"}],"theme":"light"}"#;
        let config = Config::parse(text).unwrap();
        assert_eq!(read(&config.to_json()).unwrap().config, config);
    }

    #[test]
    fn files_of_the_first_version_are_upgraded() {
        let config = read(r#"{"domain_rules":{"a.test":"edge"}}"#)
            .unwrap()
            .config;
        assert_eq!(config.rules[0].pattern, "a.test");
    }

    #[test]
    fn missing_programs_are_named_without_asking_the_network() {
        let config = Config::parse(
            r#"{"browsers":{
                "here":{"command":"C:\\here.exe"}, "gone":{"command":"D:/gone.exe"},
                "share":{"command":"\\\\server\\x.exe"}, "slashes":{"command":"//server/x.exe"},
                "device":{"command":"\\\\?\\UNC\\server\\x.exe"}, "bare":{"command":"x.exe"}},
              "apps":{"tool":{"name":"Tool","sites":[],"command":"C:\\tool.exe"},
                      "steam":{"name":"Steam","sites":[],"link":"steam://{url}"}}}"#,
        )
        .unwrap();
        let asked = RefCell::new(Vec::new());
        let missing = missing_programs(&config, |p| {
            asked.borrow_mut().push(p.display().to_string());
            p == Path::new("C:\\here.exe")
        });
        assert_eq!(missing, ["browser:gone", "app:tool"]);
        assert_eq!(
            asked.into_inner(),
            ["C:\\here.exe", "D:/gone.exe", "C:\\tool.exe"]
        );
    }
}
