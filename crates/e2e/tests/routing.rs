//! Runs the real shim and daemon against a stub browser in an isolated folder.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use betterlink_core::{
    bridge,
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
            "betterlink-e2e-{}-{}",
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
            "popup_enabled": false,
            // They would show up on the screen of whoever runs this.
            "notices": false
        });
        for (k, v) in extra.as_object().unwrap() {
            config[k] = v.clone();
        }
        fs::write(self.dir.path().join("config.json"), config.to_string()).unwrap();
    }

    fn command(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.env("BETTERLINK_DATA_DIR", self.dir.path())
            .env("BETTERLINK_PIPE", &self.pipe)
            .env("BETTERLINK_REGISTRY_ROOT", r"Software\BetterlinkTest-e2e");
        c
    }

    fn start_daemon(&mut self) {
        let mut command = self.command(&bin("betterlinkd.exe"));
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
            fs::copy(bin("betterlink-shim.exe"), &copy).unwrap();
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
    let rows = History::open(&db).unwrap().page(&two, 9, 0).unwrap();
    assert!(!rows[0].entry.rule.is_empty(), "{rows:?}");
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
    let log = s.dir.path().join("betterlink.log");
    wait_until("complaint", || log.exists());
    std::thread::sleep(Duration::from_millis(1000));
    s.click("https://a.test/").wait().unwrap();
    assert_eq!(s.wait_opened(2)[1][0], "TWO");
    let log = fs::read_to_string(log).unwrap();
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

/// The bridge, started the way Chromium does it.
struct Extension(Child);

impl Extension {
    fn start(sandbox: &Sandbox, args: &[&str]) -> Self {
        Self::start_program(sandbox, &bin(bridge::EXE), args)
    }

    fn start_program(sandbox: &Sandbox, program: &Path, args: &[&str]) -> Self {
        let mut command = sandbox.command(program);
        command.args(args);
        let pipes = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        Self(pipes.spawn().unwrap())
    }

    fn ask(&mut self, message: &Value) -> Value {
        let body = message.to_string();
        let input = self.0.stdin.as_mut().unwrap();
        input.write_all(&(body.len() as u32).to_ne_bytes()).unwrap();
        input.write_all(body.as_bytes()).unwrap();
        let output = self.0.stdout.as_mut().unwrap();
        let mut length = [0; 4];
        output.read_exact(&mut length).unwrap();
        let mut answer = vec![0; u32::from_ne_bytes(length) as usize];
        output.read_exact(&mut answer).unwrap();
        serde_json::from_slice(&answer).unwrap()
    }
}

impl Drop for Extension {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn extension_origin() -> String {
    let ids: Value = serde_json::from_str(include_str!("../../../extension/id.json")).unwrap();
    format!("chrome-extension://{}/", ids["chromium"].as_str().unwrap())
}

#[test]
fn the_browser_extension_can_open_links_in_the_running_daemon() {
    let mut s = Sandbox::new(json!({"history": {"enabled": true}}));
    s.start_daemon();
    let mut extension = Extension::start(&s, &[&extension_origin(), "--parent-window=0"]);
    let check = |url: &str| json!({"id": 7, "type": "check", "url": url});
    assert_eq!(
        extension.ask(&check("https://two.test/")),
        json!({"id": 7, "value": true})
    );
    assert_eq!(extension.ask(&check("https://a.test/"))["value"], false);

    let open = |url: &str, wish: Value| json!({"id": 8, "type": "open", "url": url, "wish": wish});
    let two = json!({"browser": {"key": "two", "is_private": false}});
    assert_eq!(
        extension.ask(&open("https://a.test/", two))["value"],
        json!(true)
    );
    assert_eq!(
        extension.ask(&open("https://two.test/x", json!("rules")))["value"],
        json!(true)
    );
    let refused = extension.ask(&open("file:///C:/Windows", json!("rules")));
    assert!(refused["error"].is_string());
    let opened = s.wait_opened(2);
    assert!(opened.iter().all(|o| o[0] == "TWO"));
}

#[test]
fn a_daemon_started_for_the_extension_leaves_the_browser_alone() {
    let s = Sandbox::new(json!({}));
    // Their own copies, so that stopping one leaves those of other tests alone.
    let copy = |name: &str| {
        let copy = s.dir.path().join(name);
        fs::copy(bin(name), &copy).unwrap();
        copy
    };
    let (daemon, program) = (copy("betterlinkd.exe"), copy(bridge::EXE));
    let mut extension = Extension::start_program(&s, &program, &[&extension_origin()]);
    let open = json!({"id": 1, "type": "open", "url": "https://two.test/", "wish": "rules"});
    assert_eq!(extension.ask(&open)["value"], true);
    s.wait_opened(1);
    // The browser goes away: it must see the end, although the daemon runs on.
    drop(extension.0.stdin.take());
    let mut output = extension.0.stdout.take().unwrap();
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(output.read_to_end(&mut Vec::new()).is_ok()));
    let result = ended.recv_timeout(Duration::from_secs(5));
    let stopped = s.command(&daemon).arg("--stop").status();
    assert_eq!(result, Ok(true));
    assert!(stopped.unwrap().success());
}

#[test]
fn the_browser_extension_notices_changed_rules() {
    let s = Sandbox::new(json!({}));
    let mut extension = Extension::start(&s, &[&extension_origin()]);
    let check = json!({"id": 1, "type": "check", "url": "https://new.test/"});
    assert_eq!(extension.ask(&check)["value"], false);
    std::thread::sleep(Duration::from_millis(30));
    s.write_config(json!({"rules": [{"type": "domain", "match": "new.test", "browser": "two"}]}));
    assert_eq!(extension.ask(&check)["value"], true);
}

#[test]
fn the_browser_extension_can_change_rules_and_spaces() {
    let mut s = Sandbox::new(json!({"spaces": [{"id": "w", "name": "Work"}]}));
    s.start_daemon();
    let mut extension = Extension::start(&s, &[&extension_origin()]);
    let url = "https://www.new.test/?utm_source=x&id=1";
    let mut ask = |kind: &str, more: Value| {
        let mut message = json!({"id": 1, "type": kind});
        message
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let answer = extension.ask(&message);
        assert_eq!(answer["error"], Value::Null, "{kind}");
        answer["value"].clone()
    };
    ask("space", json!({"key": "w"}));
    let two = json!({"browser": {"key": "two", "is_private": false}});
    ask("remember", json!({"url": url, "wish": two}));
    let state = ask("state", json!({"url": url}));
    assert_eq!(state["space"]["name"], "Work");
    assert_eq!(state["website"]["key"], "two");
    assert_eq!(state["website"]["rule"]["spaces"], json!(["Work"]));

    // The daemon has noticed, too.
    wait_until("the new rule", || {
        s.click(url).wait().unwrap().success() && {
            std::thread::sleep(Duration::from_millis(200));
            s.opened().last().is_some_and(|o| o[0] == "TWO")
        }
    });
    let before = s.opened().len();
    let open = json!({"url": url, "wish": "rules", "clean": true});
    assert_eq!(ask("open", open), true);
    let opened = s.wait_opened(before + 1);
    assert_eq!(opened[before].last().unwrap(), "https://www.new.test/?id=1");

    ask("forget", json!({"key": state["website"]["rule"]["id"]}));
    let state = ask("state", json!({"url": url}));
    assert_eq!(state["website"]["rule"], Value::Null);
    assert!(ask("tracking", json!({}))
        .as_array()
        .is_some_and(|p| !p.is_empty()));
    let popup = json!({"url": url, "wish": "ask"});
    assert_eq!(ask("open", popup), false);
}

#[test]
fn nothing_else_can_use_the_bridge() {
    let s = Sandbox::new(json!({}));
    let other = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/";
    for args in [vec![], vec![other], vec!["https://two.test/"]] {
        let mut extension = Extension::start(&s, &args);
        assert!(!extension.0.wait().unwrap().success());
    }
    assert!(s.opened().is_empty());
}

#[test]
fn scripts_can_open_links_and_change_the_space() {
    let mut s = Sandbox::new(json!({"home": {"name": "Home"}, "spaces": [
        {"id": "w", "name": "Work", "default_browser": "two"}
    ]}));
    s.start_daemon();
    let run = |args: &[&str]| {
        let mut command = s.command(&s.shim());
        let output = command.args(args).stderr(Stdio::piped()).output().unwrap();
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code().unwrap(), text)
    };
    assert_eq!(run(&["open", "https://a.test/1"]).0, 0);
    s.wait_opened(1);
    assert_eq!(run(&["open", "https://a.test/2", "--in", "Two"]).0, 0);
    s.wait_opened(2);
    let address = "betterlink://open?url=https%3A%2F%2Ftwo.test%2F3%3Fa%3D1%26b";
    assert_eq!(run(&[address]).0, 0);
    s.wait_opened(3);
    assert_eq!(run(&["space", "work"]).0, 0);
    let config = || -> Value {
        let text = fs::read_to_string(s.dir.path().join("config.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(config()["space"], "w");
    assert_eq!(run(&["pause"]).0, 0);
    assert_eq!(config()["paused"], true);
    assert_eq!(run(&["resume"]).0, 0);
    assert_eq!(config()["paused"], false);

    let opened = s.opened();
    assert_eq!(opened[0], ["ONE", "--", "https://a.test/1"]);
    assert_eq!(opened[1], ["TWO", "--", "https://a.test/2"]);
    assert_eq!(opened[2], ["TWO", "--", "https://two.test/3?a=1&b"]);

    for (args, part) in [
        (&["open", "https://a.test/", "--in", "Opera"][..], "Opera"),
        (&["space", "Play"], "Play"),
        (&["open", "file:///C:/x"], "https://"),
        (&["fly"], "betterlink open"),
    ] {
        let (code, text) = run(args);
        assert!(code == 2 && text.contains(part), "{args:?}: {code} {text}");
    }
    assert_eq!(s.opened().len(), 3);
}
