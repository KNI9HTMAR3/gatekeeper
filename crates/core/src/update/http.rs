//! A download through Windows itself, which brings its proxy settings,
//! certificates and TLS along.

use std::{
    ffi::c_void,
    io,
    time::{Duration, Instant},
};

use url::Url;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_COOKIES,
        WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
        WINHTTP_QUERY_STATUS_CODE,
    },
};

/// GitHub refuses requests without a name. It tells nothing about the user.
const AGENT: PCWSTR = w!("Betterlink");
const TIMEOUT_MS: i32 = 20_000;
/// Somebody waits for these.
const LOOKUP_TIMEOUT_MS: i32 = 2000;
/// Longer addresses would not be opened anyway.
const MAX_LOCATION: usize = 32 * 1024;
const CHUNK: usize = 64 * 1024;

pub struct Response {
    pub status: u32,
    pub body: Vec<u8>,
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a valid handle that nothing else closes.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Fetch `url`. Fails when the answer is longer than `limit` bytes or takes
/// longer than `time`, however slowly it keeps coming. Windows follows redirects, but never from https to http.
pub fn get(url: &Url, limit: usize, time: Duration) -> io::Result<Response> {
    let deadline = Instant::now() + time;
    let exchange = Exchange::start(url, TIMEOUT_MS, 0)?;
    Ok(Response {
        status: status(&exchange.request)?,
        body: read(&exchange.request, limit, deadline)?,
    })
}

/// Where `url` forwards to, if anywhere, without going there. Sends and keeps no
/// cookies.
pub(crate) fn location(url: &Url) -> io::Result<Option<String>> {
    let features = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES;
    let request = Exchange::start(url, LOOKUP_TIMEOUT_MS, features)?.request;
    if !(300..400).contains(&status(&request)?) {
        return Ok(None);
    }
    let mut buffer = vec![0u16; MAX_LOCATION];
    let mut size = size_of_val(buffer.as_slice()) as u32;
    // SAFETY: the buffer is passed with its size in bytes, which then becomes
    // that of the text.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr().cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
    }
    let length = size as usize / size_of::<u16>();
    Ok(Some(String::from_utf16_lossy(&buffer[..length])))
}

/// A request whose answer has begun to arrive. Closed in this order.
struct Exchange {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

impl Exchange {
    /// `disabled` are features of Windows that this request goes without.
    fn start(url: &Url, timeout: i32, disabled: u32) -> io::Result<Self> {
        let invalid = |what| io::Error::new(io::ErrorKind::InvalidInput, what);
        let host = HSTRING::from(url.host_str().ok_or_else(|| invalid("no host"))?);
        let port = url
            .port_or_known_default()
            .ok_or_else(|| invalid("no port"))?;
        let path = HSTRING::from(&url[url::Position::BeforePath..url::Position::AfterQuery]);
        let flags = match url.scheme() {
            "https" => WINHTTP_FLAG_SECURE,
            "http" => WINHTTP_OPEN_REQUEST_FLAGS(0),
            _ => return Err(invalid("not a web address")),
        };
        // SAFETY: strings outlive the calls, and an option is passed with its size.
        unsafe {
            let session = Handle::new(WinHttpOpen(
                AGENT,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout)?;
            let connection = Handle::new(WinHttpConnect(session.0, &host, port, 0))?;
            let request = Handle::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &path,
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            ))?;
            if disabled != 0 {
                let option = Some(disabled.to_ne_bytes());
                WinHttpSetOption(
                    Some(request.0.cast_const()),
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    option.as_ref().map(<[u8; 4]>::as_slice),
                )?;
            }
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            Ok(Self {
                request,
                _connection: connection,
                _session: session,
            })
        }
    }
}

fn status(request: &Handle) -> io::Result<u32> {
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: with this flag the answer is one u32, whose size is passed along.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
    }
    Ok(status)
}

fn read(request: &Handle, limit: usize, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut chunk = vec![0u8; CHUNK];
    loop {
        if Instant::now() > deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut length = 0u32;
        // SAFETY: the buffer is passed with its length.
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut length,
            )?;
        }
        if length == 0 {
            return Ok(body);
        }
        if body.len() + length as usize > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the answer is too long",
            ));
        }
        body.extend_from_slice(&chunk[..length as usize]);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    use super::*;

    const TIME: Duration = Duration::from_secs(20);

    /// Serves these pages on this computer until the test ends.
    pub fn serve(pages: Vec<(&'static str, u32, Vec<u8>)>) -> Url {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<_> = lines
                    .map_while(|l| l.ok().filter(|l| !l.is_empty()))
                    .collect();
                let path = head[0].split(' ').nth(1).unwrap().to_owned();
                let page = pages.iter().find(|(p, ..)| *p == path);
                let (status, body) = page.map_or((404, &[][..]), |(_, s, b)| (*s, b));
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                // The reader hangs up when it has had enough.
                let _ = stream.write_all(body);
            }
        });
        Url::parse(&address).unwrap()
    }

    /// Serves a page that forwards to `target`, and nothing else.
    pub fn serve_redirect(path: &'static str, target: &'static str) -> Url {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut first = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut first).unwrap();
                let (status, more) = match first.contains(&format!(" {path} ")) {
                    true => (301, format!("Location: {target}\r\n")),
                    false => (200, String::new()),
                };
                let head = format!("HTTP/1.1 {status} X\r\n{more}");
                write!(
                    stream,
                    "{head}Content-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
        });
        Url::parse(&address).unwrap()
    }

    #[test]
    fn tells_where_a_page_forwards_to() {
        let base = serve_redirect("/a", "/b?c=1");
        let of = |path: &str| location(&base.join(path).unwrap()).unwrap();
        assert_eq!(of("a").as_deref(), Some("/b?c=1"));
        assert_eq!(of("b"), None);
        assert!(location(&Url::parse("http://127.0.0.1:1/").unwrap()).is_err());
    }

    #[test]
    fn fetches_whole_answers_and_their_status() {
        let long = vec![7u8; 300_000];
        let base = serve(vec![("/long?x=1", 200, long.clone())]);
        let page = get(&base.join("long?x=1").unwrap(), 300_000, TIME).unwrap();
        assert_eq!((page.status, page.body), (200, long));
        assert_eq!(
            get(&base.join("gone").unwrap(), 10, TIME).unwrap().status,
            404
        );
    }

    #[test]
    fn refuses_long_answers_and_other_addresses() {
        let base = serve(vec![("/long", 200, vec![7u8; 1000])]);
        let long = base.join("long").unwrap();
        assert!(get(&long, 999, TIME).is_err());
        assert!(get(&long, 1000, Duration::ZERO).is_err());
        assert!(get(&long, 1000, TIME).is_ok());
        assert!(get(
            &Url::parse("file:///C:/Windows/win.ini").unwrap(),
            999,
            TIME
        )
        .is_err());
        assert!(get(&Url::parse("http://127.0.0.1:1/").unwrap(), 999, TIME).is_err());
    }

    /// Run by hand: `cargo test --features update real_server -- --ignored`
    #[test]
    #[ignore = "needs the internet"]
    fn follows_the_redirect_of_a_real_server() {
        let file = "https://github.com/cli/cli/releases/download/v2.85.0/gh_2.85.0_checksums.txt";
        let page = get(&Url::parse(file).unwrap(), 100_000, TIME).unwrap();
        assert_eq!(page.status, 200);
        assert!(String::from_utf8(page.body).unwrap().contains("windows"));
        assert!(get(
            &Url::parse("https://expired.badssl.com/").unwrap(),
            100_000,
            TIME
        )
        .is_err());
    }
}
