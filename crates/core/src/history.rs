//! SQLite history store.

use std::{io, path::Path, time::Duration};

use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::spool::Entry;

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);
const CHECKPOINT_ATTEMPTS: u32 = 5;
const CHECKPOINT_DELAY: Duration = Duration::from_millis(100);
/// SQLite's default of 2 MB is wasteful for a table this small.
const CACHE_KIB: i32 = 256;

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("the links were deleted, but another program still holds the history log")]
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
        Ok(Self { db })
    }

    /// Insert a batch in one transaction, then trim to `max_entries`.
    pub fn append(&mut self, entries: &[Entry], max_entries: u32) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO history (time, url, app, reason, target) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for e in entries {
                insert.execute(params![e.time, e.url, e.app, e.reason, e.target])?;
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

    /// Newest first. An empty `search` matches everything.
    pub fn page(&self, search: &str, limit: u32, offset: u32) -> Result<Vec<Row>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT id, time, url, app, reason, target FROM history
             WHERE ?1 = '' OR url LIKE ?2 ESCAPE '\\' OR app LIKE ?2 ESCAPE '\\'
                OR target LIKE ?2 ESCAPE '\\'
             ORDER BY time DESC, id DESC LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(params![search, like(search), limit, offset], |r| {
            Ok(Row {
                id: r.get(0)?,
                entry: Entry {
                    time: r.get(1)?,
                    url: r.get(2)?,
                    app: r.get(3)?,
                    reason: r.get(4)?,
                    target: r.get(5)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Matches per day, newest first. Enough to lay out a list of any length
    /// without reading it.
    pub fn days(&self, search: &str) -> Result<Vec<Day>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT date(time, 'unixepoch', 'localtime') AS day, count(*) FROM history
             WHERE ?1 = '' OR url LIKE ?2 ESCAPE '\\' OR app LIKE ?2 ESCAPE '\\'
                OR target LIKE ?2 ESCAPE '\\'
             GROUP BY day ORDER BY day DESC",
        )?;
        let days = stmt.query_map(params![search, like(search)], |r| {
            Ok(Day {
                day: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                count: r.get(1)?,
            })
        })?;
        Ok(days.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count(&self, search: &str) -> Result<u32> {
        Ok(self.days(search)?.iter().map(|d| d.count).sum())
    }

    pub fn clear(&self) -> Result<()> {
        self.db.execute("DELETE FROM history", [])?;
        self.forget_deleted()
    }

    /// Delete the links of one day, as named by [`History::days`], that match.
    pub fn remove_day(&self, day: &str, search: &str) -> Result<()> {
        self.db.execute(
            "DELETE FROM history
             WHERE ifnull(date(time, 'unixepoch', 'localtime'), '') = ?3
               AND (?1 = '' OR url LIKE ?2 ESCAPE '\\' OR app LIKE ?2 ESCAPE '\\'
                OR target LIKE ?2 ESCAPE '\\')",
            params![search, like(search), day],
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
        assert_eq!(h.count("").unwrap(), 6);
        let page = h.page("", 2, 1).unwrap();
        let times: Vec<_> = page.iter().map(|r| r.entry.time).collect();
        assert_eq!(times, [8, 7]);
    }

    #[test]
    fn days_are_counted_newest_first() {
        const DAY: i64 = 24 * 3600;
        let (_d, mut h) = open();
        let at = |time| entry(time, "https://a");
        h.append(&[at(DAY * 9), at(DAY * 5), at(DAY * 9 + 1)], 99)
            .unwrap();
        let days = h.days("").unwrap();
        assert_eq!(days.iter().map(|d| d.count).collect::<Vec<_>>(), [2, 1]);
        assert!(days[0].day > days[1].day && days[0].day.starts_with("1970-01-"));
        assert!(h.days("nothing").unwrap().is_empty());
    }

    #[test]
    fn search_treats_wildcards_literally() {
        let (_d, mut h) = open();
        h.append(&[entry(1, "https://a/100%"), entry(2, "https://a/b_c")], 99)
            .unwrap();
        assert_eq!(h.count("%").unwrap(), 1);
        assert_eq!(h.count("_").unwrap(), 1);
        assert_eq!(h.count("discord").unwrap(), 2);
        assert_eq!(h.page("' OR 1=1 --", 9, 0).unwrap().len(), 0);
    }

    #[test]
    fn clear_and_remove() {
        let (dir, mut h) = open();
        h.append(&[entry(1, "https://secret-one"), entry(2, "https://b")], 99)
            .unwrap();
        let id = h.page("", 1, 0).unwrap()[0].id;
        h.remove(id).unwrap();
        assert_eq!(h.count("").unwrap(), 1);
        h.clear().unwrap();
        assert_eq!(h.count("").unwrap(), 0);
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
        let day = h.days("").unwrap()[0].day.clone();

        h.remove_day(&day, "b_c").unwrap();
        assert_eq!(h.count("").unwrap(), 3);
        assert_eq!(h.count("b_c").unwrap(), 1);

        h.remove_day("", "").unwrap();
        h.remove_day("no such day", "").unwrap();
        assert_eq!(h.count("").unwrap(), 3);

        h.remove_day(&day, "discord").unwrap();
        let left = h.page("", 9, 0).unwrap();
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
        let rows = h.page("", 9, 0).unwrap();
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
