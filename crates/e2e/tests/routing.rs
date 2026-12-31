//! Runs the real shim and daemon against a stub browser in an isolated folder.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use gatekeeper_core::{
    history::{Filter, History},
    ipc,
};
use serde_json::{json, Value};

struct Sandbox {
    dir: tempfile::TempDir,
    pipe: String,
    daemon: Option<Child>,
}

fn bin(name: &str) -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_stub-browser")).with_file_name(name);
    assert!(exe.exists(), "run `cargo build --workspace` first: {exe:?}");
    exe
}

impl Sandbox {
    fn new(extra: Value) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = tempfile::tempdir().unwrap();
        let pipe = format!(
            "gatekeeper-e2e-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        );
        let this = Self {
            dir,
            pipe,
            daemon: None,
        };
        fs::create_dir(this.out()).unwrap();
        this.write_config(extra);
        this
    }

    fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    fn write_config(&self, extra: Value) {
        let stub = env!("CARGO_BIN_EXE_stub-browser");
        let out = format!("--out={}", self.out().display());
        let mut config = json!({
            "browsers": {
                "one": {"command": stub, "args": [out, "ONE"]},
                "two": {"command": stub, "args": [out, "TWO"]}
            },
            "default_browser": "one",
            "rules": [{"type": "domain", "match": "two.test", "browser": "two"}],
            "popup_enabled": false
        });
        for (k, v) in extra.as_object().unwrap() {
            config[k] = v.clone();
        }
        fs::write(self.dir.path().join("config.json"), config.to_string()).unwrap();
    }

    fn command(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.env("GATEKEEPER_DATA_DIR", self.dir.path())
            .env("GATEKEEPER_PIPE", &self.pipe)
            .env("GATEKEEPER_REGISTRY_ROOT", r"Software\GatekeeperTest-e2e");
        c
    }

    fn start_daemon(&mut self) {
        let mut command = self.command(&bin("gatekeeperd.exe"));
        self.daemon = Some(command.arg("--background").spawn().unwrap());
        wait_until("daemon pipe", || {
            // Listing does not touch the pipe, unlike trying to bind it.
            fs::read_dir(r"\\.\pipe\")
                .unwrap()
                .flatten()
                .any(|p| p.file_name().to_string_lossy() == self.pipe)
        });
    }

    fn click(&self, url: &str) -> Child {
        self.command(&self.shim()).arg(url).spawn().unwrap()
    }

    /// The shim alone in a folder, so that it cannot start a daemon.
    fn shim(&self) -> PathBuf {
        let copy = self.dir.path().join("shim.exe");
        if !copy.exists() {
            fs::copy(bin("gatekeeper-shim.exe"), &copy).unwrap();
        }
        copy
    }

    fn opened(&self) -> Vec<Vec<String>> {
        let mut files: Vec<_> = fs::read_dir(self.out())
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|f| serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap())
            .collect()
    }

    fn wait_opened(&self, count: usize) -> Vec<Vec<String>> {
        wait_until("browser start", || self.opened().len() >= count);
        // Catch duplicates that arrive late.
        std::thread::sleep(Duration::from_millis(300));
        let opened = self.opened();
        assert_eq!(opened.len(), count);
        opened
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Some(mut d) = self.daemon.take() {
            let _ = d.kill();
            let _ = d.wait();
        }
    }
}

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn daemon_routes_by_rule_and_default_and_records_history() {
    let mut s = Sandbox::new(json!({}));
    s.start_daemon();
    assert!(s
        .click("https://x.two.test/?a=1&b=%20c")
        .wait()
        .unwrap()
        .success());
    s.wait_opened(1);
    s.click("https://other.test/").wait().unwrap();
    let opened = s.wait_opened(2);
    assert_eq!(opened[0], ["TWO", "--", "https://x.two.test/?a=1&b=%20c"]);
    assert_eq!(opened[1], ["ONE", "--", "https://other.test/"]);
    let db = s.dir.path().join("history.db");
    wait_until("history", || {
        db.exists()
            && History::open(&db)
                .unwrap()
                .count(&Filter::default())
                .unwrap()
                == 2
    });
}

#[test]
fn shim_routes_alone_and_daemon_imports_its_history() {
    let mut s = Sandbox::new(json!({}));
    assert!(s.click("https://two.test/").wait().unwrap().success());
    assert_eq!(s.wait_opened(1)[0][0], "TWO");
    s.start_daemon();
    let db = s.dir.path().join("history.db");
    let two = Filter {
        search: "two.test".into(),
        space: None,
    };
    wait_until("import", || {
        db.exists() && History::open(&db).unwrap().count(&two).unwrap() == 1
    });
}

#[test]
fn shim_takes_over_when_the_daemon_hangs() {
    let s = Sandbox::new(json!({}));
    let _hung = ipc::Server::bind(&format!(r"\\.\pipe\{}", s.pipe)).unwrap();
    assert!(s.click("https://two.test/").wait().unwrap().success());
    s.wait_opened(1);
}

#[test]
fn burst_opens_every_link_once() {
    const CLICKS: usize = 50;
    let mut s = Sandbox::new(json!({}));
    s.start_daemon();
    let shims: Vec<_> = (0..CLICKS)
        .map(|i| s.click(&format!("https://a.test/{i}")))
        .collect();
    for mut c in shims {
        assert!(c.wait().unwrap().success());
    }
    let mut urls: Vec<_> = s
        .wait_opened(CLICKS)
        .into_iter()
        .map(|a| a[2].clone())
        .collect();
    urls.sort();
    urls.dedup();
    assert_eq!(urls.len(), CLICKS);
}

#[test]
fn killing_the_daemon_mid_burst_loses_nothing() {
    const CLICKS: usize = 20;
    let mut s = Sandbox::new(json!({}));
    s.start_daemon();
    let mut shims = Vec::new();
    for i in 0..CLICKS {
        shims.push(s.click(&format!("https://a.test/{i}")));
        if i == CLICKS / 2 {
            // Let accepted clicks finish: a kill between commit and launch is
            // the one window no protocol can close.
            for c in &mut shims {
                c.wait().unwrap();
            }
            wait_until("first half", || s.opened().len() == shims.len());
            s.daemon.take().unwrap().kill().unwrap();
        }
    }
    for c in &mut shims {
        assert!(c.wait().unwrap().success());
    }
    s.wait_opened(CLICKS);
}

#[test]
fn config_edits_apply_live_and_broken_ones_are_ignored() {
    let mut s = Sandbox::new(json!({}));
    s.start_daemon();
    // Right away, because starting must not overwrite an edit either.
    s.write_config(json!({"rules": [], "default_browser": "two"}));
    let edited = fs::read(s.dir.path().join("config.json")).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(fs::read(s.dir.path().join("config.json")).unwrap(), edited);
    s.click("https://a.test/").wait().unwrap();
    assert_eq!(s.wait_opened(1)[0][0], "TWO");

    fs::write(s.dir.path().join("config.json"), "{broken").unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    s.click("https://a.test/").wait().unwrap();
    assert_eq!(s.wait_opened(2)[1][0], "TWO");
    let log = fs::read_to_string(s.dir.path().join("gatekeeper.log")).unwrap();
    // More would mean that logging the failure triggers another reload.
    assert_eq!(log.matches("keeping the previous config").count(), 1);
}

#[test]
fn unsafe_schemes_open_nothing() {
    let s = Sandbox::new(json!({}));
    assert_eq!(
        s.click("javascript:alert(1)").wait().unwrap().code(),
        Some(2)
    );
    assert_eq!(s.click("--evil").wait().unwrap().code(), Some(2));
    assert!(s.opened().is_empty());
}

#[test]
fn dangling_rule_target_still_opens_the_link() {
    let s = Sandbox::new(json!({
        "rules": [{"type": "domain", "match": "two.test", "browser": "deleted"}]
    }));
    s.click("https://two.test/").wait().unwrap();
    assert_eq!(s.wait_opened(1)[0][0], "ONE");
}

#[test]
fn links_open_in_a_web_app_until_it_is_removed() {
    const ID: &str = "abcdefghijklmnopabcdefghijklmnop";
    let mut s = Sandbox::new(json!({}));
    let data = s.dir.path().join("chrome");
    let installed = data
        .join(r"Default\Web Applications\Manifest Resources")
        .join(ID);
    fs::create_dir_all(&installed).unwrap();
    let args = [
        format!("--out={}", s.out().display()),
        format!("--user-data-dir={}", data.display()),
        "--profile-directory=Default".into(),
        format!("--app-id={ID}"),
    ];
    s.write_config(json!({"apps": {"video": {
        "name": "Video", "sites": ["video.test"], "always": true,
        "command": env!("CARGO_BIN_EXE_stub-browser"), "args": args,
    }}}));
    s.start_daemon();
    s.click("https://video.test/watch?v=1&t=2").wait().unwrap();
    let opened = s.wait_opened(1);
    assert_eq!(
        opened[0].last().unwrap(),
        "--app-launch-url-for-shortcuts-menu-item=https://video.test/watch?v=1&t=2"
    );
    fs::remove_dir(&installed).unwrap();
    s.click("https://video.test/watch?v=3").wait().unwrap();
    assert_eq!(
        s.wait_opened(2)[1],
        ["ONE", "--", "https://video.test/watch?v=3"]
    );
}

#[test]
fn private_rules_open_privately_or_not_at_all_and_leave_no_trace() {
    let mut s = Sandbox::new(json!({}));
    let out = format!("--out={}", s.out().display());
    let stub = env!("CARGO_BIN_EXE_stub-browser");
    s.write_config(json!({
        "browsers": {
            "one": {"command": stub, "args": [out, "ONE"]},
            "p": {"command": stub, "args": [out, "P"], "_browser_type": "chrome"}
        },
        "rules": [{"type": "domain", "match": "secret.test", "browser": "p", "private": true}]
    }));
    // By the shim alone first, then by the daemon.
    s.click("https://secret.test/1").wait().unwrap();
    let expected = ["P", "--incognito", "--", "https://secret.test/1"];
    assert_eq!(s.wait_opened(1)[0], expected);
    s.start_daemon();
    s.click("https://secret.test/2").wait().unwrap();
    assert_eq!(s.wait_opened(2)[1][1], "--incognito");
    s.click("https://other.test/").wait().unwrap();
    s.wait_opened(3);
    let db = s.dir.path().join("history.db");
    wait_until("history", || {
        db.exists()
            && History::open(&db)
                .unwrap()
                .count(&Filter::default())
                .unwrap()
                == 1
    });
    let rows = History::open(&db)
        .unwrap()
        .page(&Filter::default(), 9, 0)
        .unwrap();
    assert_eq!(rows[0].entry.url, "https://other.test/");
}

#[test]
fn a_space_brings_its_rules_and_default_browser() {
    let mut s = Sandbox::new(json!({}));
    let work = |space: &str| {
        json!({
            "spaces": [{"id": "w", "name": "Work", "default_browser": "two"}],
            "space": space,
            "rules": [{"type": "domain", "match": "a.test", "browser": "one", "spaces": ["w"]}]
        })
    };
    s.write_config(work("w"));
    s.start_daemon();
    s.click("https://a.test/").wait().unwrap();
    s.click("https://b.test/").wait().unwrap();
    let opened = s.wait_opened(2);
    let by_url = |url: &str| opened.iter().find(|o| o[2] == url).unwrap()[0].clone();
    assert_eq!(by_url("https://a.test/"), "ONE");
    assert_eq!(by_url("https://b.test/"), "TWO");
    s.write_config(work("home"));
    std::thread::sleep(Duration::from_millis(500));
    s.click("https://c.test/").wait().unwrap();
    assert_eq!(s.wait_opened(3)[2][0], "ONE");
}

#[test]
fn a_rule_applies_only_at_its_times() {
    let mut s = Sandbox::new(json!({}));
    let rule = |site: &str, last_day: &str| {
        json!({"type": "domain", "match": site, "browser": "two", "schedule":
            {"days": [1, 2, 3, 4, 5, 6, 7], "from": "00:00", "to": "00:00", "last_day": last_day}})
    };
    s.write_config(json!({"rules": [rule("now.test", ""), rule("over.test", "2020-01-01")]}));
    s.start_daemon();
    s.click("https://now.test/").wait().unwrap();
    s.click("https://over.test/").wait().unwrap();
    let opened = s.wait_opened(2);
    let by_url = |url: &str| opened.iter().find(|o| o[2] == url).unwrap()[0].clone();
    assert_eq!(by_url("https://now.test/"), "TWO");
    assert_eq!(by_url("https://over.test/"), "ONE");
}

#[test]
fn blocked_links_open_nothing_with_or_without_the_daemon() {
    let block = json!({"type": "domain", "match": "no.test", "browser": "", "block": true});
    let mut s = Sandbox::new(json!({"rules": [block]}));
    // Alone, the shim says so in a message that waits for an answer.
    let mut alone = s.click("https://no.test/");
    std::thread::sleep(Duration::from_secs(1));
    alone.kill().unwrap();
    alone.wait().unwrap();
    s.start_daemon();
    assert!(s.click("https://www.no.test/").wait().unwrap().success());
    assert!(s.click("https://yes.test/").wait().unwrap().success());
    wait_until("the other link", || !s.opened().is_empty());
    std::thread::sleep(Duration::from_millis(300));
    let urls: Vec<_> = s
        .opened()
        .iter()
        .map(|a| a.last().unwrap().clone())
        .collect();
    assert_eq!(urls, ["https://yes.test/"]);
}
