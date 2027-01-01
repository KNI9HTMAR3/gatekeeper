//! History entries, and the append-only file the shim uses when no daemon runs.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix seconds.
    pub time: i64,
    pub url: String,
    pub app: String,
    pub reason: String,
    pub target: String,
    /// Id of the space it was opened in, if there was more than one. See
    /// `Space::has_opened`.
    #[serde(default)]
    pub space: String,
    /// Id of the rule that decided, if one did. Unlike its place in the list and
    /// what it applies to, this never changes.
    #[serde(default)]
    pub rule: String,
}

impl Entry {
    pub fn now(url: &str, app: Option<&str>, reason: &str, target: &str) -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        Self {
            time,
            url: url.into(),
            app: app.unwrap_or_default().into(),
            reason: reason.into(),
            target: target.into(),
            space: String::new(),
            rule: String::new(),
        }
    }

    pub fn in_space(self, id: &str) -> Self {
        Self {
            space: id.into(),
            ..self
        }
    }

    pub fn by_rule(self, id: &str) -> Self {
        Self {
            rule: id.into(),
            ..self
        }
    }
}

pub fn append(path: &Path, entry: &Entry) -> io::Result<()> {
    let _lock = lock(path)?;
    let mut line = serde_json::to_string(entry)?;
    line.push('\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

/// Shims append while the daemon or the settings window drains.
fn lock(path: &Path) -> io::Result<fs::File> {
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

/// Delete spooled entries without importing them.
pub fn discard(path: &Path) -> io::Result<()> {
    let _lock = lock(path)?;
    for file in [path.to_owned(), path.with_extension("importing")] {
        match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Hand all spooled entries to `store`; the file is removed only if that works.
pub fn drain<E: From<io::Error>>(
    path: &Path,
    store: impl FnOnce(&[Entry]) -> Result<(), E>,
) -> Result<usize, E> {
    let _lock = lock(path)?;
    // A leftover claim means an earlier drain was interrupted; finish it first.
    let claimed = path.with_extension("importing");
    if !claimed.exists() {
        match fs::rename(path, &claimed) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            other => other?,
        }
    }
    let entries: Vec<Entry> = String::from_utf8_lossy(&fs::read(&claimed)?)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    store(&entries)?;
    fs::remove_file(&claimed)?;
    Ok(entries.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drains_once_and_skips_torn_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.jsonl");
        let e = Entry::now("https://a", None, "Default", "x");
        append(&path, &e).unwrap();
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"{torn \xc3\n")
            .unwrap();
        append(&path, &e).unwrap();
        let mut got = Vec::new();
        let n = drain::<io::Error>(&path, |x| {
            got = x.to_vec();
            Ok(())
        });
        assert_eq!((n.unwrap(), got), (2, vec![e.clone(), e]));
        assert_eq!(drain::<io::Error>(&path, |_| Ok(())).unwrap(), 0);
    }

    #[test]
    fn discard_removes_everything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.jsonl");
        discard(&path).unwrap();
        append(&path, &Entry::now("https://a", None, "", "")).unwrap();
        discard(&path).unwrap();
        assert_eq!(drain::<io::Error>(&path, |_| Ok(())).unwrap(), 0);
    }

    #[test]
    fn failed_store_keeps_entries_for_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.jsonl");
        append(&path, &Entry::now("https://a", None, "", "")).unwrap();
        assert!(drain::<io::Error>(&path, |_| Err(io::Error::other("full"))).is_err());
        assert_eq!(drain::<io::Error>(&path, |_| Ok(())).unwrap(), 1);
    }
}
