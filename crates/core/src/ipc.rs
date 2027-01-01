//! Click hand-off from shim to daemon over a named pipe.
//!
//! Three steps make sure a link opens exactly once:
//! 1. the shim sends the request,
//! 2. the daemon acknowledges it,
//! 3. the shim commits,
//! 4. the daemon confirms, then opens the link.
//!
//! The daemon acts only on a commit, and the shim falls back only if it could
//! not commit. So a daemon that wakes up after the shim gave up does nothing.

use std::time::{Duration, Instant};

use windows::{
    core::{Error, Owned, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_INVALID_DATA, ERROR_IO_PENDING, ERROR_PIPE_BUSY,
            ERROR_PIPE_CONNECTED, ERROR_TIMEOUT, HANDLE, HLOCAL, WAIT_OBJECT_0,
        },
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
                SDDL_REVISION_1, SE_KERNEL_OBJECT,
            },
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::{
            CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
            FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_NONE, OPEN_EXISTING,
            PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
        },
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, WaitNamedPipeW,
                PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
            },
            Threading::{CreateEventW, WaitForSingleObject, INFINITE},
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        },
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
};

use crate::{route::Request, sys};

pub const PIPE_ENV: &str = "BETTERLINK_PIPE";
/// How long a click may wait for the daemon before the shim handles it itself.
pub const CLIENT_TIMEOUT: Duration = Duration::from_millis(700);
const SERVER_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_MESSAGE: usize = 128 * 1024;
const MAX_INSTANCES: u32 = 64;
const BUFFER: u32 = 4096;
const RETRY_DELAY: Duration = Duration::from_millis(20);
const ACK: [u8; 1] = [0x06];
const COMMIT: [u8; 1] = [0x01];
const TAKEN: [u8; 1] = [0x02];

pub fn pipe_name() -> Result<String> {
    if let Some(name) = std::env::var(PIPE_ENV).ok().filter(|n| !n.is_empty()) {
        return Ok(format!(r"\\.\pipe\{name}"));
    }
    Ok(format!(r"\\.\pipe\betterlink-{}", sys::user_sid()?))
}

fn is(e: &Error, code: windows::Win32::Foundation::WIN32_ERROR) -> bool {
    e.code() == code.to_hresult()
}

fn fail<T>(code: windows::Win32::Foundation::WIN32_ERROR) -> Result<T> {
    Err(code.to_hresult().into())
}

/// A pipe end whose reads and writes honour a deadline.
struct Channel {
    pipe: Owned<HANDLE>,
    event: Owned<HANDLE>,
}

// SAFETY: kernel handles may be used from any thread.
unsafe impl Send for Channel {}

impl Channel {
    fn new(pipe: Owned<HANDLE>) -> Result<Self> {
        // SAFETY: unnamed manual-reset event; ownership is taken immediately.
        let event = unsafe { Owned::new(CreateEventW(None, true, false, PCWSTR::null())?) };
        Ok(Self { pipe, event })
    }

    /// Start an overlapped operation and wait for it until `deadline`.
    fn run(
        &self,
        deadline: Option<Instant>,
        start: impl FnOnce(*mut OVERLAPPED) -> Result<()>,
    ) -> Result<usize> {
        let mut op = OVERLAPPED {
            hEvent: *self.event,
            ..Default::default()
        };
        match start(&mut op) {
            Err(e) if is(&e, ERROR_PIPE_CONNECTED) => return Ok(0),
            Err(e) if !is(&e, ERROR_IO_PENDING) => return Err(e),
            _ => {}
        }
        let wait = deadline.map_or(INFINITE, |d| {
            d.saturating_duration_since(Instant::now()).as_millis() as u32
        });
        let mut done = 0;
        // SAFETY: `op` and the caller's buffer stay alive until the operation
        // has finished: after a timeout it is cancelled and then waited for.
        unsafe {
            let timed_out = WaitForSingleObject(*self.event, wait) != WAIT_OBJECT_0;
            if timed_out {
                // Fails only if it completed meanwhile; the wait below covers both.
                let _ = CancelIoEx(*self.pipe, Some(&op));
            }
            let result = GetOverlappedResult(*self.pipe, &op, &mut done, true);
            if timed_out && result.is_err() {
                return fail(ERROR_TIMEOUT);
            }
            result?;
        }
        Ok(done as usize)
    }

    fn connect(&self) -> Result<()> {
        // SAFETY: `run` keeps the OVERLAPPED alive until completion.
        self.run(None, |op| unsafe { ConnectNamedPipe(*self.pipe, Some(op)) })
            .map(drop)
    }

    fn write_all(&self, mut data: &[u8], deadline: Instant) -> Result<()> {
        while !data.is_empty() {
            // SAFETY: `data` outlives the operation, see `run`.
            let n = self.run(Some(deadline), |op| unsafe {
                WriteFile(*self.pipe, Some(data), None, Some(op))
            })?;
            data = &data[n..];
        }
        Ok(())
    }

    fn read_exact(&self, out: &mut [u8], deadline: Instant) -> Result<()> {
        let mut filled = 0;
        while filled < out.len() {
            let rest = &mut out[filled..];
            // SAFETY: `rest` outlives the operation, see `run`.
            let n = self.run(Some(deadline), |op| unsafe {
                ReadFile(*self.pipe, Some(rest), None, Some(op))
            })?;
            if n == 0 {
                return fail(ERROR_INVALID_DATA);
            }
            filled += n;
        }
        Ok(())
    }
}

/// Send a click to the daemon. `Ok` means the daemon has taken it over;
/// `Err` means it has not and will not.
pub fn send(name: &str, request: &Request, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    let channel = Channel::new(open_client(name, deadline)?)?;
    let server = verified_server(*channel.pipe)?;

    let Ok(body) = serde_json::to_vec(request) else {
        return fail(ERROR_INVALID_DATA);
    };
    if body.len() > MAX_MESSAGE {
        return fail(ERROR_INVALID_DATA);
    }
    let mut message = (body.len() as u32).to_le_bytes().to_vec();
    message.extend(body);
    channel.write_all(&message, deadline)?;

    let mut ack = [0];
    channel.read_exact(&mut ack, deadline)?;
    if ack != ACK {
        return fail(ERROR_INVALID_DATA);
    }
    // Without this Windows may open the popup behind other windows.
    // SAFETY: no pointers; failing only affects focus.
    let _ = unsafe { AllowSetForegroundWindow(server) };
    channel.write_all(&COMMIT, deadline)?;
    match channel.read_exact(&mut ack, deadline) {
        Ok(()) => Ok(()),
        // The daemon has the commit and may still act. Falling back now could
        // open the link twice.
        Err(e) if is(&e, ERROR_TIMEOUT) => Ok(()),
        // It died before confirming, so it never got to open the link.
        Err(e) => Err(e),
    }
}

fn open_client(name: &str, deadline: Instant) -> Result<Owned<HANDLE>> {
    let name = HSTRING::from(name);
    loop {
        // SAFETY: valid string; ownership of the handle is taken immediately.
        // Identification level stops a fake server from impersonating us.
        let opened = unsafe {
            CreateFileW(
                &name,
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
            .map(|h| Owned::new(h))
        };
        match opened {
            Err(e) if is(&e, ERROR_PIPE_BUSY) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(e);
                }
                // SAFETY: valid string. The result is irrelevant: we retry until
                // the deadline either way. Zero would mean "server default".
                let _ = unsafe { WaitNamedPipeW(&name, (left.as_millis() as u32).max(1)) };
            }
            other => return other,
        }
    }
}

/// Process id of the server, provided it runs as the current user. Otherwise
/// another account could claim the name first and collect links.
fn verified_server(pipe: HANDLE) -> Result<u32> {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let mut pid = 0;
    // SAFETY: out pointers are valid; `owner` points into `descriptor`, which
    // is freed only after the comparison.
    unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let _free = Owned::new(HLOCAL(descriptor.0));
        if sys::sid_to_string(owner)? != sys::user_sid()? {
            return fail(ERROR_ACCESS_DENIED);
        }
        GetNamedPipeServerProcessId(pipe, &mut pid)?;
    }
    Ok(pid)
}

/// Whether a daemon of the current user is serving `name`, as opposed to
/// another account that claimed the name first.
pub fn is_our_server(name: &str) -> bool {
    open_client(name, Instant::now() + CLIENT_TIMEOUT)
        .and_then(|pipe| verified_server(*pipe))
        .is_ok()
}

pub struct Server {
    name: HSTRING,
    next: Channel,
}

impl Server {
    /// Claim the pipe name. Fails if another server already owns it.
    pub fn bind(name: &str) -> Result<Self> {
        let name = HSTRING::from(name);
        let next = create_instance(&name, true)?;
        Ok(Self { name, next })
    }

    /// Serve forever. `handler` runs on a separate thread per click, so a slow
    /// one never blocks the next.
    pub fn run(mut self, handler: impl Fn(Request) + Clone + Send + 'static) -> ! {
        loop {
            let connected = self.next.connect();
            // Create the next instance first so the name never disappears.
            let next = loop {
                match create_instance(&self.name, false) {
                    Ok(c) => break c,
                    Err(_) => std::thread::sleep(RETRY_DELAY),
                }
            };
            let current = std::mem::replace(&mut self.next, next);
            if connected.is_err() {
                continue;
            }
            let handler = handler.clone();
            let spawned = std::thread::Builder::new()
                .stack_size(256 * 1024)
                .spawn(move || {
                    // The pipe stays open until the handler is done, so the
                    // confirmation cannot be discarded before it is read.
                    if let Ok(request) = receive(&current) {
                        handler(request);
                    }
                });
            if let Err(e) = spawned {
                // Dropping the pipe makes the shim fall back.
                crate::log::write(&format!("cannot start pipe thread: {e}"));
            }
        }
    }
}

fn create_instance(name: &HSTRING, first: bool) -> Result<Channel> {
    let sid = sys::user_sid()?;
    // Owned by and accessible to this user only. The explicit owner matters
    // when elevated, where the default would be the Administrators group.
    let sddl = HSTRING::from(format!("O:{sid}D:P(A;;GA;;;{sid})"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: the descriptor stays alive until the pipe has been created.
    let pipe = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let _free = Owned::new(HLOCAL(descriptor.0));
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let pipe = CreateNamedPipeW(
            name,
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            MAX_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&attributes),
        );
        if pipe.is_invalid() {
            return Err(Error::from_thread());
        }
        Owned::new(pipe)
    };
    Channel::new(pipe)
}

fn receive(channel: &Channel) -> Result<Request> {
    let deadline = Instant::now() + SERVER_TIMEOUT;
    let mut len = [0; 4];
    channel.read_exact(&mut len, deadline)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return fail(ERROR_INVALID_DATA);
    }
    let mut body = vec![0; len];
    channel.read_exact(&mut body, deadline)?;
    let Ok(request) = serde_json::from_slice(&body) else {
        return fail(ERROR_INVALID_DATA);
    };
    channel.write_all(&ACK, deadline)?;
    let mut commit = [0];
    channel.read_exact(&mut commit, deadline)?;
    if commit != COMMIT {
        return fail(ERROR_INVALID_DATA);
    }
    // If this fails the shim has left after committing; the click is still ours.
    let _ = channel.write_all(&TAKEN, deadline);
    Ok(request)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    };

    use super::*;

    fn unique() -> String {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        format!(r"\\.\pipe\betterlink-test-{}-{n}", std::process::id())
    }

    fn request(url: &str) -> Request {
        Request {
            url: url.into(),
            ..Request::default()
        }
    }

    #[test]
    fn delivers_each_of_a_burst_exactly_once() {
        const CLICKS: usize = 50;
        let name = unique();
        let server = Server::bind(&name).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            server.run(move |r| {
                let _ = tx.send(r.url);
            })
        });
        std::thread::scope(|s| {
            for i in 0..CLICKS {
                let name = &name;
                s.spawn(move || {
                    send(
                        name,
                        &request(&format!("https://{i}")),
                        Duration::from_secs(5),
                    )
                    .unwrap()
                });
            }
        });
        let mut got: Vec<_> = rx.iter().take(CLICKS).collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), CLICKS);
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn missing_server_fails_fast() {
        let start = Instant::now();
        assert!(send(&unique(), &request("https://a"), CLIENT_TIMEOUT).is_err());
        assert!(start.elapsed() < CLIENT_TIMEOUT);
    }

    #[test]
    fn second_server_cannot_claim_the_name() {
        let name = unique();
        assert!(!is_our_server(&name));
        let _first = Server::bind(&name).unwrap();
        assert!(Server::bind(&name).is_err());
        assert!(is_our_server(&name));
    }

    #[test]
    fn hung_server_times_out_and_later_drops_the_request() {
        let name = unique();
        // Bound but not serving: the client connects and gets no answer.
        let server = Server::bind(&name).unwrap();
        let start = Instant::now();
        let r = send(&name, &request("https://a"), Duration::from_millis(150));
        assert!(r.is_err());
        assert!(start.elapsed() < Duration::from_secs(1));

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            server.run(move |r| {
                let _ = tx.send(r.url);
            })
        });
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        send(&name, &request("https://b"), Duration::from_secs(2)).unwrap();
        assert_eq!(rx.recv().unwrap(), "https://b");
    }

    #[test]
    fn server_dying_after_ack_is_reported() {
        let name = unique();
        let server = Server::bind(&name).unwrap();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(2);
            server.next.connect().unwrap();
            let mut len = [0; 4];
            server.next.read_exact(&mut len, deadline).unwrap();
            let mut body = vec![0; u32::from_le_bytes(len) as usize];
            server.next.read_exact(&mut body, deadline).unwrap();
            server.next.write_all(&ACK, deadline).unwrap();
        });
        assert!(send(&name, &request("https://a"), Duration::from_secs(2)).is_err());
    }

    #[test]
    fn server_survives_garbage() {
        let name = unique();
        let server = Server::bind(&name).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            server.run(move |r| {
                let _ = tx.send(r.url);
            })
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        for bad in [&[0xff; 4][..], &[2, 0, 0, 0, b'{', b'}'], &[1]] {
            let c = Channel::new(open_client(&name, deadline).unwrap()).unwrap();
            c.write_all(bad, deadline).unwrap();
        }
        send(&name, &request("https://ok"), Duration::from_secs(2)).unwrap();
        assert_eq!(rx.recv().unwrap(), "https://ok");
    }
}
