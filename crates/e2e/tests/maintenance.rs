//! The commands behind the install scripts, run from an installed copy.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use betterlink_core::{
    history::{Filter, History},
    ipc,
    registry::Registry,
};

struct Installed {
    dir: tempfile::TempDir,
    registry: String,
}

impl Installed {
    fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let built = Path::new(env!("CARGO_BIN_EXE_stub-browser"));
        fs::create_dir(dir.path().join("app")).unwrap();
        for exe in ["betterlinkd.exe", "betterlink-shim.exe"] {
            fs::copy(built.with_file_name(exe), dir.path().join("app").join(exe)).unwrap();
        }
        let registry = format!(r"Software\BetterlinkTest-{name}-{}", std::process::id());
        Self { dir, registry }
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.path("app/betterlinkd.exe"));
        command
            .args(args)
            .env("BETTERLINK_DATA_DIR", self.path("data"))
            .env("BETTERLINK_REGISTRY_ROOT", &self.registry)
            .env("BETTERLINK_PIPE", self.pipe());
        command
    }

    fn pipe(&self) -> String {
        self.registry.replace('\\', "-")
    }

    fn run(&self, args: &[&str]) -> bool {
        self.command(args).status().unwrap().success()
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let key = format!(r"HKCU\{}", self.registry);
        // Fails when the test never registered anything.
        let _ = Command::new("reg").args(["delete", &key, "/f"]).output();
    }
}

#[test]
fn import_copies_once_and_leaves_the_originals() {
    let app = Installed::new("import");
    let old = app.path("old");
    fs::create_dir(&old).unwrap();
    let config = r#"{"browsers":{"b":{"command":"b.exe","args":[]}},"default_browser":"b"}"#;
    let history = r#"[{"timestamp":"2026-12-26 07:03 PM","url":"https://a.test"}]"#;
    fs::write(old.join("config.json"), config).unwrap();
    fs::write(old.join("history.json"), history).unwrap();
    let args = ["--import", old.to_str().unwrap()];
    let count = || {
        let db = History::open(&app.path("data/history.db")).unwrap();
        db.count(&Filter::default()).unwrap()
    };

    assert!(app.run(&args));
    assert_eq!(count(), 1);
    let imported = app.path("data/config.json");
    assert_eq!(fs::read_to_string(&imported).unwrap(), config);

    fs::write(&imported, r#"{"mine":1}"#).unwrap();
    let db = History::open(&app.path("data/history.db")).unwrap();
    db.clear(&Filter::default()).unwrap();
    drop(db);
    assert!(app.run(&args));
    assert_eq!(count(), 0, "a cleared history stays cleared");
    assert_eq!(fs::read_to_string(&imported).unwrap(), r#"{"mine":1}"#);
    assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), config);

    fs::remove_file(&imported).unwrap();
    fs::write(old.join("config.json"), "{broken").unwrap();
    assert!(!app.run(&args));
    assert!(!imported.exists());
}

#[test]
fn registering_and_unregistering_returns_to_the_start() {
    let app = Installed::new("register");
    let registry = Registry::new(&app.registry);
    assert!(app.run(&["--register"]));
    let command = registry.current_command().unwrap();
    assert!(command.contains("betterlink-shim.exe") && command.ends_with("\"%1\""));
    assert!(app.run(&["--unregister"]));
    assert!(registry.current_command().is_none());

    fs::remove_file(app.path("app/betterlink-shim.exe")).unwrap();
    assert!(!app.run(&["--register"]));
    assert!(registry.current_command().is_none());
}

#[test]
fn stop_ends_only_the_daemon_of_this_installation() {
    let (app, other) = (Installed::new("stop"), Installed::new("other"));
    let start = |a: &Installed| a.command(&["--background"]).spawn().unwrap();
    let (mut mine, mut theirs) = (start(&app), start(&other));
    let deadline = Instant::now() + Duration::from_secs(10);
    let is_up = |a: &Installed| ipc::is_our_server(&format!(r"\\.\pipe\{}", a.pipe()));
    while !(is_up(&app) && is_up(&other)) {
        assert!(Instant::now() < deadline, "daemons did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The window follows shortly after the pipe.
    std::thread::sleep(Duration::from_millis(700));

    assert!(app.run(&["--stop"]));
    assert!(mine.try_wait().unwrap().is_some_and(|s| s.success()));
    assert!(theirs.try_wait().unwrap().is_none());
    assert!(app.run(&["--stop"]), "nothing to stop is fine");
    assert!(other.run(&["--stop"]));
    assert!(theirs.wait().unwrap().success());
}
