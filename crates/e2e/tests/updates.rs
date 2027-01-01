//! Updates from a server on this computer. The "setup" is the stub, which only
//! records how it was started.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};

const SETUP: &str = "/releases/download/v999.0.0/Betterlink-Setup-999.0.0.exe";
const SIGNATURE: &str = "/releases/download/v999.0.0/Betterlink-Setup-999.0.0.exe.sig";
const TIMEOUT: Duration = Duration::from_secs(15);
/// Long enough for something unwanted to show up.
const QUIET: Duration = Duration::from_millis(1500);

struct Copy {
    dir: tempfile::TempDir,
    pipe: String,
    server: String,
    key: String,
    requests: Arc<Mutex<Vec<String>>>,
    daemon: Option<Child>,
}

fn stub() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_stub-browser"))
}

/// Creates a key and signs the stub with the script that signs real releases.
fn sign_stub(dir: &Path) -> (String, Vec<u8>) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/signing.mjs");
    let (key, public) = (dir.join("key.pem"), dir.join("key.txt"));
    let setup = dir.join("Betterlink-Setup-999.0.0.exe");
    fs::copy(stub(), &setup).unwrap();
    for command in [vec!["create"], vec!["sign", setup.to_str().unwrap()]] {
        let status = Command::new("node")
            .arg(&script)
            .args(command)
            .arg("--key")
            .arg(&key)
            .arg("--public")
            .arg(&public)
            .env("BETTERLINK_TEST_PASSPHRASE", "only for this test")
            .status()
            .unwrap();
        assert!(status.success());
    }
    let signature = fs::read(dir.join("Betterlink-Setup-999.0.0.exe.sig")).unwrap();
    (fs::read_to_string(public).unwrap(), signature)
}

fn serve(latest: Vec<u8>, setup: Vec<u8>, signature: Vec<u8>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            lines
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .for_each(drop);
            let path = first.split(' ').nth(1).unwrap().to_owned();
            let (status, body) = match path.as_str() {
                "/latest" => (200, &latest),
                SETUP => (200, &setup),
                SIGNATURE => (200, &signature),
                _ => (404, &Vec::new()),
            };
            seen.lock().unwrap().push(path);
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });
    (address, requests)
}

impl Copy {
    /// `setup` is what the server sends; the signature is always for the stub.
    fn new(mode: &str, setup: Vec<u8>) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = tempfile::tempdir().unwrap();
        for sub in ["app", "data", "out", "sign"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
        }
        let app = dir.path().join("app");
        fs::copy(
            stub().with_file_name("betterlinkd.exe"),
            app.join("betterlinkd.exe"),
        )
        .unwrap();
        // What tells an installed copy from others.
        fs::write(app.join("unins000.exe"), "").unwrap();
        let config = json!({ "updates": mode }).to_string();
        fs::write(dir.path().join("data/config.json"), config).unwrap();
        let latest = json!({
            "tag_name": "v999.0.0",
            "body": "- Something new",
            "assets": [
                { "name": "Betterlink-Setup-999.0.0.exe" },
                { "name": "Betterlink-Setup-999.0.0.exe.sig" }
            ]
        });
        let (key, signature) = sign_stub(&dir.path().join("sign"));
        let latest = latest.to_string().into_bytes();
        let (server, requests) = serve(latest, setup, signature);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let pipe = format!("betterlink-update-{}-{n}", std::process::id());
        Self {
            dir,
            pipe,
            server,
            key,
            requests,
            daemon: None,
        }
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    fn command(&self, flag: &str) -> Command {
        let mut command = Command::new(self.path("app/betterlinkd.exe"));
        command
            .arg(flag)
            .env("BETTERLINK_DATA_DIR", self.path("data"))
            .env("BETTERLINK_PIPE", &self.pipe)
            .env("BETTERLINK_REGISTRY_ROOT", r"Software\BetterlinkTest-e2e")
            .env("BETTERLINK_UPDATE_SERVER", &self.server)
            .env("BETTERLINK_UPDATE_KEY", &self.key)
            .env("BETTERLINK_STUB_OUT", self.path("out"));
        command
    }

    fn start(&mut self) {
        self.daemon = Some(self.command("--background").spawn().unwrap());
    }

    fn stop(&mut self) {
        assert!(self.command("--stop").status().unwrap().success());
        self.daemon.take().unwrap().wait().unwrap();
    }

    fn state(&self) -> Value {
        let text = fs::read_to_string(self.path("data/update.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.path("data/betterlink.log")).unwrap_or_default()
    }

    /// The arguments of every setup that was started.
    fn setups(&self) -> Vec<Vec<String>> {
        let files = fs::read_dir(self.path("out")).unwrap().flatten();
        files
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .map(|f| serde_json::from_str(&fs::read_to_string(f.path()).unwrap()).unwrap())
            .collect()
    }

    fn asked_for(&self, path: &str) -> usize {
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|r| *r == path).count()
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        if let Some(daemon) = &mut self.daemon {
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
    }
}

fn wait_until(what: &str, mut is_done: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !is_done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn automatic_updates_run_the_setup_once() {
    let mut app = Copy::new("auto", fs::read(stub()).unwrap());
    app.start();
    wait_until("the setup", || !app.setups().is_empty());
    let args = app.setups().remove(0);
    assert!(args.iter().any(|a| a == "/VERYSILENT"), "{args:?}");
    std::thread::sleep(QUIET);
    assert!(!app.log().contains("is available"), "{}", app.log());
    app.stop();

    // This setup changed nothing. The user is told instead of trying again.
    let old = json!({"checked_at": 0, "latest": app.state()["latest"], "tried": "999.0.0"});
    fs::write(app.path("data/update.json"), old.to_string()).unwrap();
    app.start();
    wait_until("the message", || app.log().contains("999.0.0 is available"));
    wait_until("the second check", || app.asked_for("/latest") == 2);
    std::thread::sleep(QUIET);
    assert_eq!(app.setups().len(), 1);
}

#[test]
fn asking_only_tells_the_user_once() {
    let mut app = Copy::new("ask", fs::read(stub()).unwrap());
    app.start();
    wait_until("the message", || app.log().contains("999.0.0 is available"));
    app.stop();
    assert_eq!(app.asked_for(SETUP), 0);
    assert_eq!(app.state()["latest"]["notes"], "- Something new");

    app.start();
    std::thread::sleep(QUIET);
    assert_eq!(app.asked_for("/latest"), 1, "one check a day is enough");
    assert_eq!(app.log().matches("is available").count(), 1);
    assert!(app.setups().is_empty());
}

#[test]
fn a_changed_setup_never_runs() {
    let forged = [fs::read(stub()).unwrap(), b"x".to_vec()].concat();
    let app = Copy::new("auto", forged);
    let status = app.command("--check-updates").status().unwrap();
    assert!(!status.success());
    assert_eq!(app.asked_for(SETUP), 1);
    assert!(app.setups().is_empty() && !app.path("data/updates").exists());
    assert!(app.log().contains("does not have a valid signature"));
    // From now on the user is told instead.
    assert_eq!(app.state()["tried"], "999.0.0");
}

#[test]
fn turned_off_means_no_connection() {
    let mut app = Copy::new("off", vec![]);
    app.start();
    std::thread::sleep(QUIET);
    assert!(app.command("--check-updates").status().unwrap().success());
    assert!(app.requests.lock().unwrap().is_empty());
}

#[test]
fn installs_what_the_settings_window_downloaded() {
    let app = Copy::new("ask", vec![]);
    assert!(app.command("--check-updates").status().unwrap().success());
    fs::create_dir(app.path("data/updates")).unwrap();
    let setup = app.path("data/updates/Betterlink-Setup-999.0.0.exe");
    fs::copy(stub(), setup).unwrap();
    let signature = "Betterlink-Setup-999.0.0.exe.sig";
    fs::copy(
        app.path("sign").join(signature),
        app.path("data/updates").join(signature),
    )
    .unwrap();
    assert!(app.command("--install-update").status().unwrap().success());
    wait_until("the setup", || !app.setups().is_empty());
    let args = app.setups().remove(0);
    assert!(args.iter().any(|a| a == "/SHOWUPDATES=1"), "{args:?}");
    assert!(!args.iter().any(|a| a == "/VERYSILENT"));
}

#[test]
fn an_installation_that_had_to_wait_does_not_wait_for_a_day() {
    let mut app = Copy::new("ask", fs::read(stub()).unwrap());
    assert!(app.command("--check-updates").status().unwrap().success());
    fs::write(app.path("data/config.json"), r#"{"updates":"auto"}"#).unwrap();
    app.start();
    wait_until("the setup", || app.setups().len() == 1);
}
