//! Minimal size-bounded log. Never pass URLs here: they can carry tokens.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 512 * 1024;

pub fn write(message: &str) {
    write_to(&crate::paths::log_file(), message);
}

fn write_to(path: &Path, message: &str) {
    if let Some(dir) = path.parent() {
        // A failure here surfaces when opening the file below.
        let _ = fs::create_dir_all(dir);
    }
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = fs::rename(path, path.with_extension("log.1"));
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // One line each, so that a reader can tell entries apart.
    let message = message.replace(['\r', '\n'], " ");
    let line = format!("{secs} [{}] {message}\n", std::process::id());
    let result = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(e) = result {
        // Nowhere better to report a broken log.
        eprintln!("betterlink: {message} (log unavailable: {e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_rotates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/x.log");
        write_to(&path, "one");
        write_to(&path, "two\r\nlines");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        write_to(&path, "three");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1);
        assert!(path.with_extension("log.1").exists());
    }
}
