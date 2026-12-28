//! Stands in for a browser: records its arguments as a file and exits.
#![windows_subsystem = "windows"]

use std::{env, fs, path::Path, time::SystemTime};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let named = args.first().and_then(|a| a.strip_prefix("--out="));
    // A setup file cannot be told on its command line.
    let (dir, args) = match (named, env::var("GATEKEEPER_STUB_OUT")) {
        (Some(dir), _) => (dir.to_owned(), &args[1..]),
        (None, Ok(dir)) => (dir, &args[..]),
        (None, Err(_)) => return,
    };
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!("{stamp}-{}.json", std::process::id());
    let tmp = Path::new(&dir).join(format!("{name}.tmp"));
    let text = serde_json::to_string(args).unwrap_or_default();
    if fs::write(&tmp, text).is_ok() {
        // Renamed so the test never reads a half-written file.
        let _ = fs::rename(&tmp, Path::new(&dir).join(name));
    }
}
