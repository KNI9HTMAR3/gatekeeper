//! Getting a link to the daemon when it is not running.

use std::{
    io,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::{ipc, log, route::Request};

const DAEMON_EXE: &str = "betterlinkd.exe";
/// How long to wait for a cold daemon when only it can show the popup.
const DAEMON_START_TIMEOUT: Duration = Duration::from_secs(3);
const DAEMON_POLL: Duration = Duration::from_millis(25);
/// Firefox ends everything its helpers started, unless it was started apart.
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

pub fn send_when_ready(pipe: &str, request: &Request) -> bool {
    let deadline = Instant::now() + DAEMON_START_TIMEOUT;
    while Instant::now() < deadline {
        if ipc::send(pipe, request, ipc::CLIENT_TIMEOUT).is_ok() {
            return true;
        }
        std::thread::sleep(DAEMON_POLL);
    }
    false
}

pub fn start_daemon(background: bool) {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(DAEMON_EXE)))
        .unwrap_or_else(|| PathBuf::from(DAEMON_EXE));
    let start = |flags: u32| -> io::Result<()> {
        let mut command = Command::new(&exe);
        if background {
            command.arg("--background");
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags)
            .spawn()
            .map(drop)
    };
    // Not every job allows leaving it.
    if let Err(e) = start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(0)) {
        log::write(&format!("could not start the daemon: {e}"));
    }
}
