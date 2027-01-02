//! SQLite history store.

use crate::i18n::tr;
use std::{io, path::Path, time::Duration};

use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{config::Config, route::CHOSEN_BY_HAND, spaces::HOME, spool::Entry};

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);
const CHECKPOINT_ATTEMPTS: u32 = 5;
const CHECKPOINT_DELAY: Duration = Duration::from_millis(100);
/// SQLite's default of 2 MB is wasteful for a table this small.
const CACHE_KIB: i32 = 256;

/// Since this version of the database, links are noted with the id of their space.
const NOTES_IDS: i32 = 1;

/// Noted instead of the id of a space that is gone, if that id is in use again.
const DELETED: &str = "deleted";

/// How far back a choice still says something about what the user wants.
const CHOICE_AGE_SECS: i64 = 90 * 24 * 3600;
const MAX_CHOICES: u32 = 2000;

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(
        "{}",
        tr("The links were deleted, but another program still holds the history log")
    )]
    Busy,
    #[error("old history is not valid: {0}")]
    Legacy(#[from] serde_json::Error),
}

type Result<T> = std::result::Result<T, HistoryError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub id: i64,
    #[serde(flatten)]
    pub entry: Entry,
}

/// How many links were opened on one local day, such as `2026-12-26`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Day {
    pub day: String,
    pub count: u32,
}

/// Which links to show or to delete. As it is by default, all of them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Part of the address, the app or what opened it.
    pub search: String,
    pub space: Option<OfSpace>,
}

/// Decides like `Space::has_opened`.
#[derive(Debug, Clone, Deserialize)]
pub struct OfSpace {
    pub id: String,
}

/// Takes the parameters of [`Filter::params`].
const MATCHES: &str = "(?1 = '' OR url LIKE ?2 ESCAPE '\\' OR app LIKE ?2 ESCAPE '\\'
        OR target LIKE ?2 ESCAPE '\\')
    AND (?3 IS NULL OR space = ?3 OR ?4 AND space = '')";

impl Filter {
    /// Whether it leaves nothing out.
    pub fn is_everything(&self) -> bool {
        self.search.is_empty() && self.space.is_none()
    }

    fn params(&self) -> (&str, String, Option<&str>, bool) {
        let space = self.space.as_ref();
        (
            &self.search,
            like(&self.search),
            space.map(|s| s.id.as_str()),
            space.is_some_and(|s| s.id == HOME),
        )
    }
}

/// Row shape of the Python app's `history.json`.
#[derive(Deserialize)]
struct LegacyRow {
    #[serde(default)]
    timestamp: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    rule_match: String,
    #[serde(default)]
    target: String,
}

pub struct History {
    db: Connection,
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(path, flags)?;
        db.busy_timeout(BUSY_TIMEOUT)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "cache_size", -CACHE_KIB)?;
        // Cleared URLs should not linger in free pages.
        db.pragma_update(None, "secure_delete", "ON")?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY,
                 time INTEGER NOT NULL,
                 url TEXT NOT NULL,
                 app TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 target TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS history_time ON history (time DESC, id DESC);",
        )?;
        for name in ["space", "rule"] {
            add_column(&db, name)?;
        }
        Ok(Self { db })
    }

    /// Version 0.7.0 noted the name of a space, which can change and be given to
    /// another one. Does something only once, while the names are still those.
    pub fn note_spaces_by_id(&mut self, config: &Config) -> Result<()> {
        // At once, so that nobody else writes between reading and changing.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version >= NOTES_IDS {
            return Ok(());
        }
        // The first one comes last: its id could be the name of another.
        for space in config.spaces.iter().chain([&config.home]) {
            tx.execute(
                "UPDATE history SET space = ?1 WHERE space = ?2",
                [&space.id, &space.name],
            )?;
        }
        tx.pragma_update(None, "user_version", NOTES_IDS)?;
        Ok(tx.commit()?)
    }

    /// The first space was deleted and the one called `id` took its place, which
    /// comes with the id of the first. Links of the deleted one belong to none.
    pub fn replace_home(&mut self, id: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE history SET space = ?1 WHERE space IN ('', ?2)",
            [DELETED, HOME],
        )?;
        tx.execute("UPDATE history SET space = ?1 WHERE space = ?2", [HOME, id])?;
        Ok(tx.commit()?)
    }

    /// Insert a batch in one transaction, then trim to `max_entries`.
    pub fn append(&mut self, entries: &[Entry], max_entries: u32) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO history (time, url, app, reason, target, space, rule)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for e in entries {
                insert.execute(params![
                    e.time, e.url, e.app, e.reason, e.target, e.space, e.rule
                ])?;
            }
            tx.prepare_cached(
                "DELETE FROM history WHERE id IN
                 (SELECT id FROM history ORDER BY time DESC, id DESC LIMIT -1 OFFSET ?1)",
            )?
            .execute([max_entries])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Newest first.
    pub fn page(&self, filter: &Filter, limit: u32, offset: u32) -> Result<Vec<Row>> {
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT id, time, url, app, reason, target, space, rule FROM history
             WHERE {MATCHES} ORDER BY time DESC, id DESC LIMIT ?5 OFFSET ?6"
        ))?;
        let (search, like, id, is_home) = filter.params();
        let rows = stmt.query_map(params![search, like, id, is_home, limit, offset], |r| {
            Ok(Row {
                id: r.get(0)?,
                entry: Entry {
                    time: r.get(1)?,
                    url: r.get(2)?,
                    app: r.get(3)?,
                    reason: r.get(4)?,
                    target: r.get(5)?,
                    space: r.get(6)?,
                    rule: r.get(7)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Links whose browser was picked by hand lately, newest first.
    pub fn choices(&self) -> Result<Vec<Entry>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT time, url, app, reason, target, space, rule FROM history
             WHERE reason = ?1 AND time > unixepoch() - ?2
             ORDER BY time DESC, id DESC LIMIT ?3",
        )?;
        let limits = params![CHOSEN_BY_HAND, CHOICE_AGE_SECS, MAX_CHOICES];
        let entries = stmt.query_map(limits, |r| {
            Ok(Entry {
                time: r.get(0)?,
                url: r.get(1)?,
                app: r.get(2)?,
                reason: r.get(3)?,
                target: r.get(4)?,
                space: r.get(5)?,
                rule: r.get(6)?,
            })
        })?;
        Ok(entries.collect::<rusqlite::Result<_>>()?)
    }

    /// Matches per day, newest first. Enough to lay out a list of any length
    /// without reading it.
    pub fn days(&self, filter: &Filter) -> Result<Vec<Day>> {
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT date(time, 'unixepoch', 'localtime') AS day, count(*) FROM history
             WHERE {MATCHES} GROUP BY day ORDER BY day DESC"
        ))?;
        let days = stmt.query_map(filter.params(), |r| {
            Ok(Day {
                day: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                count: r.get(1)?,
            })
        })?;
        Ok(days.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count(&self, filter: &Filter) -> Result<u32> {
        Ok(self.days(filter)?.iter().map(|d| d.count).sum())
    }

    /// Delete the links that match.
    pub fn clear(&self, filter: &Filter) -> Result<()> {
        let delete = format!("DELETE FROM history WHERE {MATCHES}");
        self.db.execute(&delete, filter.params())?;
        self.forget_deleted()
    }

    /// Delete the links of one day, as named by [`History::days`], that match.
    pub fn remove_day(&self, day: &str, filter: &Filter) -> Result<()> {
        let (search, like, id, is_home) = filter.params();
        self.db.execute(
            &format!(
                "DELETE FROM history WHERE {MATCHES}
                 AND ifnull(date(time, 'unixepoch', 'localtime'), '') = ?5"
            ),
            params![search, like, id, is_home, day],
        )?;
        self.forget_deleted()
    }

    /// The write-ahead log still holds deleted rows until truncated, which has
    /// to wait for other readers.
    fn forget_deleted(&self) -> Result<()> {
        for _ in 0..CHECKPOINT_ATTEMPTS {
            let busy: i64 = self
                .db
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
            if busy == 0 {
                return Ok(());
            }
            std::thread::sleep(CHECKPOINT_DELAY);
        }
        Err(HistoryError::Busy)
    }

    pub fn remove(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM history WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Import the Python app's history. Its timestamps are local time.
    pub fn import_legacy(&mut self, json: &str, max_entries: u32) -> Result<usize> {
        let rows: Vec<LegacyRow> = serde_json::from_str(json)?;
        let mut entries = Vec::with_capacity(rows.len());
        // Stored newest first; insert oldest first so ids stay chronological.
        for row in rows.into_iter().rev() {
            let app = match row.app_name.as_str() {
                "Unknown Source" => String::new(),
                _ => row.app_name,
            };
            entries.push(Entry {
                time: self.legacy_time(&row.timestamp)?,
                url: row.url,
                app,
                reason: row.rule_match,
                target: row.target,
                space: String::new(),
                rule: String::new(),
            });
        }
        self.append(&entries, max_entries)?;
        Ok(entries.len())
    }

    fn legacy_time(&self, text: &str) -> Result<i64> {
        let Some(iso) = to_24h(text) else {
            return Ok(0);
        };
        let time: Option<i64> = self
            .db
            .query_row("SELECT unixepoch(?1, 'utc')", [iso], |r| r.get(0))?;
        Ok(time.unwrap_or(0))
    }
}

/// Databases from older versions do not have every column.
fn add_column(db: &Connection, name: &str) -> Result<()> {
    let has_it = || {
        db.prepare(&format!("SELECT {name} FROM history LIMIT 0"))
            .is_ok()
    };
    if has_it() {
        return Ok(());
    }
    let added = db.execute_batch(&format!(
        "ALTER TABLE history ADD COLUMN {name} TEXT NOT NULL DEFAULT ''"
    ));
    // Another program may have been faster.
    if has_it() {
        return Ok(());
    }
    Ok(added?)
}

fn like(search: &str) -> String {
    let escaped = search
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// `2026-12-26 07:03 PM` -> `2026-12-26 19:03`.
fn to_24h(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let (date, clock, half) = (parts.next()?, parts.next()?, parts.next()?);
    let (hour, minute) = clock.split_once(':')?;
    let hour = hour.parse::<u32>().ok()? % 12 + if half == "PM" { 12 } else { 0 };
    Some(format!("{date} {hour:02}:{minute}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(time: i64, url: &str) -> Entry {
        Entry {
            time,
            url: url.into(),
            app: "Discord.exe".into(),
            reason: "Default".into(),
            target: "Work".into(),
            space: String::new(),
            rule: String::new(),
        }
    }

    fn find(search: &str) -> Filter {
        Filter {
            search: search.into(),
            space: None,
        }
    }

    fn open() -> (tempfile::TempDir, History) {
        let dir = tempfile::tempdir().unwrap();
        let h = History::open(&dir.path().join("sub/h.db")).unwrap();
        (dir, h)
    }

    #[test]
    fn newest_first_paged_and_trimmed() {
        let (_d, mut h) = open();
        let all: Vec<_> = (0..10).map(|i| entry(i, &format!("https://{i}"))).collect();
        h.append(&all, 6).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 6);
        let page = h.page(&find(""), 2, 1).unwrap();
        let times: Vec<_> = page.iter().map(|r| r.entry.time).collect();
        assert_eq!(times, [8, 7]);
    }

    #[test]
    fn an_older_database_gains_the_space_and_the_rule() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE history (id INTEGER PRIMARY KEY, time INTEGER NOT NULL,
                 url TEXT NOT NULL, app TEXT NOT NULL, reason TEXT NOT NULL, target TEXT NOT NULL);
                 INSERT INTO history (time, url, app, reason, target) VALUES (1, 'u', '', '', '');",
            )
            .unwrap();
        for i in 2..4 {
            let mut h = History::open(&path).unwrap();
            let new = entry(i, "https://a").in_space("Work").by_rule("r1");
            h.append(&[new], 99).unwrap();
        }
        let rows = History::open(&path).unwrap().page(&find(""), 9, 0).unwrap();
        let spaces: Vec<_> = rows.iter().map(|r| r.entry.space.as_str()).collect();
        assert_eq!(spaces, ["Work", "Work", ""]);
        let rules: Vec<_> = rows.iter().map(|r| r.entry.rule.as_str()).collect();
        assert_eq!(rules, ["r1", "r1", ""]);
    }

    #[test]
    fn another_space_takes_the_place_of_the_first() {
        let (_d, mut h) = open();
        let all: Vec<_> = (0..)
            .zip(["", HOME, "w", "x"])
            .map(|(i, id)| entry(-i, "https://a").in_space(id))
            .collect();
        h.append(&all, 99).unwrap();
        h.replace_home("w").unwrap();
        let rows = h.page(&find(""), 9, 0).unwrap();
        let spaces: Vec<_> = rows.iter().map(|r| r.entry.space.as_str()).collect();
        assert_eq!(spaces, [DELETED, DELETED, HOME, "x"]);
    }

    #[test]
    fn names_of_spaces_become_ids_once() {
        let (_d, mut h) = open();
        let config = Config::parse(
            r#"{"home":{"name":"Me"},"spaces":[{"id":"w","name":"Work"},{"id":"x","name":"home"}]}"#,
        )
        .unwrap();
        let noted = ["Me", "Work", "home", "", "Gone"];
        let all: Vec<_> = (0..)
            .zip(noted)
            .map(|(i, name)| entry(-i, "https://a").in_space(name))
            .collect();
        h.append(&all, 99).unwrap();
        let spaces = |h: &History| -> Vec<String> {
            let rows = h.page(&find(""), 9, 0).unwrap();
            rows.into_iter().map(|r| r.entry.space).collect()
        };
        h.note_spaces_by_id(&config).unwrap();
        assert_eq!(spaces(&h), [HOME, "w", "x", "", "Gone"]);
        h.note_spaces_by_id(&config).unwrap();
        assert_eq!(spaces(&h), [HOME, "w", "x", "", "Gone"]);
    }

    #[test]
    fn choices_are_recent_and_made_by_hand() {
        let (_d, mut h) = open();
        let now = Entry::now("https://new", None, CHOSEN_BY_HAND, "a");
        let old = Entry {
            time: now.time - CHOICE_AGE_SECS - 60,
            ..now.clone()
        };
        let by_rule = Entry::now("https://rule", None, "Rule #1: x", "a");
        h.append(&[old, now.clone(), by_rule], 99).unwrap();
        assert_eq!(h.choices().unwrap(), [now]);
    }

    #[test]
    fn days_are_counted_newest_first() {
        const DAY: i64 = 24 * 3600;
        let (_d, mut h) = open();
        let at = |time| entry(time, "https://a");
        h.append(&[at(DAY * 9), at(DAY * 5), at(DAY * 9 + 1)], 99)
            .unwrap();
        let days = h.days(&find("")).unwrap();
        assert_eq!(days.iter().map(|d| d.count).collect::<Vec<_>>(), [2, 1]);
        assert!(days[0].day > days[1].day && days[0].day.starts_with("1970-01-"));
        assert!(h.days(&find("nothing")).unwrap().is_empty());
    }

    #[test]
    fn search_treats_wildcards_literally() {
        let (_d, mut h) = open();
        h.append(&[entry(1, "https://a/100%"), entry(2, "https://a/b_c")], 99)
            .unwrap();
        assert_eq!(h.count(&find("%")).unwrap(), 1);
        assert_eq!(h.count(&find("_")).unwrap(), 1);
        assert_eq!(h.count(&find("discord")).unwrap(), 2);
        assert_eq!(h.page(&find("' OR 1=1 --"), 9, 0).unwrap().len(), 0);
    }

    #[test]
    fn each_space_has_its_own_links() {
        let (_d, mut h) = open();
        let links: Vec<_> = ["w", "w", "", HOME, "Gone"]
            .iter()
            .zip(1..)
            .map(|(space, time)| entry(time, "https://a").in_space(space))
            .collect();
        h.append(&links, 99).unwrap();
        let of = |id: &str, search: &str| Filter {
            space: Some(OfSpace { id: id.into() }),
            ..find(search)
        };
        let (work, home) = (of("w", ""), of(HOME, ""));
        let times = |f: &Filter| {
            let rows = h.page(f, 9, 0).unwrap();
            rows.iter().map(|r| r.entry.time).collect::<Vec<_>>()
        };
        assert_eq!((times(&work), times(&home)), (vec![2, 1], vec![4, 3]));
        assert_eq!(times(&find("")).len(), 5);
        assert!(find("").is_everything() && !home.is_everything() && !find("a").is_everything());
        assert_eq!(h.count(&of("w", "nothing")).unwrap(), 0);
        let day = h.days(&work).unwrap()[0].day.clone();
        h.remove_day(&day, &work).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 3);
        h.clear(&home).unwrap();
        assert_eq!(h.page(&find(""), 9, 0).unwrap()[0].entry.space, "Gone");
    }

    #[test]
    fn clear_and_remove() {
        let (dir, mut h) = open();
        h.append(&[entry(1, "https://secret-one"), entry(2, "https://b")], 99)
            .unwrap();
        let id = h.page(&find(""), 1, 0).unwrap()[0].id;
        h.remove(id).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 1);
        h.clear(&find("")).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 0);
        for file in std::fs::read_dir(dir.path().join("sub")).unwrap() {
            let bytes = std::fs::read(file.unwrap().path()).unwrap_or_default();
            assert!(!bytes.windows(10).any(|w| w == b"secret-one"));
        }
    }

    #[test]
    fn a_day_is_removed_alone_and_only_where_it_matches() {
        const DAY: i64 = 24 * 3600;
        let (dir, mut h) = open();
        let links = [
            entry(DAY * 5, "https://older/b_c"),
            entry(DAY * 9, "https://secret-one"),
            entry(DAY * 9 + 1, "https://b_c"),
            entry(DAY * 9 + 2, "https://bxc"),
        ];
        h.append(&links, 99).unwrap();
        let day = h.days(&find("")).unwrap()[0].day.clone();

        h.remove_day(&day, &find("b_c")).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 3);
        assert_eq!(h.count(&find("b_c")).unwrap(), 1);

        h.remove_day("", &find("")).unwrap();
        h.remove_day("no such day", &find("")).unwrap();
        assert_eq!(h.count(&find("")).unwrap(), 3);

        h.remove_day(&day, &find("discord")).unwrap();
        let left = h.page(&find(""), 9, 0).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].entry.url, "https://older/b_c");
        for file in std::fs::read_dir(dir.path().join("sub")).unwrap() {
            let bytes = std::fs::read(file.unwrap().path()).unwrap_or_default();
            assert!(!bytes.windows(10).any(|w| w == b"secret-one"));
        }
    }

    #[test]
    fn imports_python_history_in_order() {
        let (_d, mut h) = open();
        let json = r#"[
            {"timestamp":"2026-12-26 07:03 PM","url":"https://new","app_name":"Unknown Source","rule_match":"Rule Match","target":"k"},
            {"timestamp":"2026-12-26 12:05 AM","url":"https://old"}
        ]"#;
        assert_eq!(h.import_legacy(json, 99).unwrap(), 2);
        let rows = h.page(&find(""), 9, 0).unwrap();
        assert_eq!(rows[0].entry.url, "https://new");
        assert_eq!(rows[0].entry.app, "");
        assert_eq!(rows[0].entry.time - rows[1].entry.time, 18 * 3600 + 58 * 60);
        assert!(h.import_legacy("{", 9).is_err());
    }

    #[test]
    fn twelve_hour_clock_edges() {
        assert_eq!(to_24h("2026-01-01 12:00 AM").unwrap(), "2026-01-01 00:00");
        assert_eq!(to_24h("2026-01-01 12:30 PM").unwrap(), "2026-01-01 12:30");
        assert!(to_24h("garbage").is_none());
    }
}
