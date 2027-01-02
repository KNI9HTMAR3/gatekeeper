//! Texts in the language of the user. The English text is the key, so one that
//! was not translated yet still shows up. `scripts/texts.mjs` finds those.

use std::{
    cell::Cell,
    collections::HashMap,
    fmt::Display,
    sync::{
        atomic::{AtomicUsize, Ordering},
        OnceLock,
    },
};

use windows::{
    core::PWSTR,
    Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
};

use crate::{config, paths};

type Table = HashMap<String, String>;

struct Language {
    code: &'static str,
    texts: &'static str,
    table: OnceLock<Table>,
}

macro_rules! languages {
    ($($code:literal),* $(,)?) => {
        [$(Language {
            code: $code,
            texts: include_str!(concat!("../../../i18n/native/", $code, ".json")),
            table: OnceLock::new(),
        }),*]
    };
}

const ENGLISH: &str = "en";
static LANGUAGES: [Language; 12] =
    languages!["de", "es", "fr", "it", "nl", "pl", "pt-BR", "tr", "ru", "uk", "ja", "zh-Hans",];
/// Index into `LANGUAGES`. Anything else is English.
static CURRENT: AtomicUsize = AtomicUsize::new(UNKNOWN);
const IN_ENGLISH: usize = usize::MAX;
/// Nobody has asked for a text yet. Most links need none, so that is when to look.
const UNKNOWN: usize = IN_ENGLISH - 1;
thread_local! {
    /// Used by this thread instead, if known.
    static HERE: Cell<usize> = const { Cell::new(UNKNOWN) };
}

fn current() -> Option<&'static Language> {
    if HERE.get() != UNKNOWN {
        return LANGUAGES.get(HERE.get());
    }
    if CURRENT.load(Ordering::Relaxed) == UNKNOWN {
        use_saved_language();
    }
    LANGUAGES.get(CURRENT.load(Ordering::Relaxed))
}

/// Code of the language in use.
pub fn language() -> &'static str {
    current().map_or(ENGLISH, |l| l.code)
}

/// Codes of all languages but English.
pub fn codes() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(|l| l.code)
}

/// Use the language from the settings, or that of Windows if it is empty.
pub fn use_language(setting: &str) {
    let found = match setting {
        "" => of_windows(&preferred()),
        code => position(code),
    };
    CURRENT.store(found.unwrap_or(IN_ENGLISH), Ordering::Relaxed);
}

/// Do something in this language, without changing it for other threads.
pub fn in_language<T>(code: &str, work: impl FnOnce() -> T) -> T {
    let before = HERE.replace(position(code).unwrap_or(IN_ENGLISH));
    let done = work();
    HERE.set(before);
    done
}

/// As the settings on disk say.
pub fn use_saved_language() {
    if cfg!(test) {
        return use_language(ENGLISH);
    }
    let saved = config::load(&paths::config_file()).map(|s| s.config.language);
    use_language(&saved.unwrap_or_default());
}

fn position(code: &str) -> Option<usize> {
    LANGUAGES.iter().position(|l| l.code == code)
}

/// The first language that is there, or English if that comes earlier.
fn of_windows(names: &[String]) -> Option<usize> {
    names
        .iter()
        .find_map(|name| {
            let name = name.to_lowercase();
            let main = name.split('-').next().unwrap_or_default();
            match main {
                ENGLISH => Some(None),
                "pt" => Some(position("pt-BR")),
                // Readers of traditional Chinese would not want the simplified one.
                "zh" if !["hant", "tw", "hk", "mo"].iter().any(|p| name.contains(p)) => {
                    Some(position("zh-Hans"))
                }
                _ => position(main).map(Some),
            }
        })
        .flatten()
}

/// Names such as `de-DE`, the most wanted first.
fn preferred() -> Vec<String> {
    let (mut count, mut length) = (0, 0);
    let mut buffer = Vec::new();
    // SAFETY: the first call only asks for the length, and the second gets a
    // buffer of that length.
    let is_done = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length).is_ok() && {
            buffer.resize(length as usize, 0u16);
            let to = Some(PWSTR(buffer.as_mut_ptr()));
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, to, &mut length).is_ok()
        }
    };
    if !is_done {
        return Vec::new();
    }
    String::from_utf16_lossy(&buffer)
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The text in the language of the user.
pub fn tr(text: &'static str) -> &'static str {
    let Some(language) = current() else {
        return text;
    };
    let table = language
        .table
        .get_or_init(|| serde_json::from_str(language.texts).unwrap_or_default());
    table.get(text).map_or(text, String::as_str)
}

/// Likewise, with values for `{0}`, `{1}` and so on.
pub fn tr_with(text: &'static str, values: &[&dyn Display]) -> String {
    fill(tr(text), values)
}

/// In one go, so that braces in a value mean nothing.
fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut pieces = text.split('{');
    let mut filled = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        let place = piece.split_once('}').and_then(|(at, rest)| {
            let value = values.get(at.parse::<usize>().ok()?)?;
            Some((value, rest))
        });
        filled += &match place {
            Some((value, rest)) => format!("{value}{rest}"),
            None => format!("{{{piece}"),
        };
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(names: &[&str]) -> &'static str {
        let names: Vec<_> = names.iter().map(|n| (*n).to_owned()).collect();
        of_windows(&names).map_or(ENGLISH, |i| LANGUAGES[i].code)
    }

    #[test]
    fn finds_the_language_of_windows() {
        assert_eq!(code(&["de-AT"]), "de");
        assert_eq!(code(&["pt-PT"]), "pt-BR");
        assert_eq!(code(&["zh-CN"]), "zh-Hans");
        assert_eq!(code(&["zh-TW", "ja-JP"]), "ja");
        assert_eq!(code(&["si-LK", "fr-FR"]), "fr");
        assert_eq!(code(&["en-GB", "fr-FR"]), "en");
        assert_eq!(code(&["si-LK"]), "en");
        assert_eq!(code(&[]), "en");
    }

    #[test]
    fn every_language_can_be_read() {
        for language in &LANGUAGES {
            let table: Table = serde_json::from_str(language.texts).unwrap();
            assert!(table.values().all(|t| !t.is_empty()), "{}", language.code);
        }
    }

    #[test]
    fn a_thread_can_have_its_own_language() {
        assert_eq!(
            in_language("de", || (language(), tr("Copied"))),
            ("de", "Kopiert")
        );
        assert_eq!((language(), tr("Copied")), ("en", "Copied"));
    }

    #[test]
    fn puts_values_where_the_language_wants_them() {
        assert_eq!(fill("{1}: {0}", &[&"a", &2]), "2: a");
        assert_eq!(fill("{0} {1}", &[&"{1}", &"x"]), "{1} x");
        assert_eq!(fill("{url} or {9", &[&"a"]), "{url} or {9");
    }
}
