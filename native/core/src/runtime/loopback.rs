//! ADR-008 decisions 4 and 5: a minimal HTTP/1.1 client for the owned
//! runtime on 127.0.0.1, and the readiness sequence that must pass before
//! any prompt is sent. Portable `std` only; no process, port choice,
//! randomness or owned-listener observation (per-OS adapters provide those).
//! One request per connection, `Connection: close`, fixed paths, no redirects.
//! Every read and write is bounded by the caller's deadline.

use std::convert::Infallible;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Status line plus headers, including the terminating blank line.
pub const MAX_HEADER_BYTES: usize = 8 * 1024;
/// Upper bound for a declared Content-Length or a single chunk.
pub const MAX_BODY_BYTES: u64 = super::stream::MAX_RESPONSE_BYTES as u64;
/// Chunk-size line without CRLF: at most 8 hex digits, no extensions.
const MAX_CHUNK_DIGITS: u8 = 8;
const HEALTH_BACKOFF_START: Duration = Duration::from_millis(20);
const HEALTH_BACKOFF_MAX: Duration = Duration::from_millis(200);
/// Longest single sleep of a backoff, so cancellation is seen promptly.
const PAUSE_SLICE: Duration = Duration::from_millis(10);

/// Carries no request or response bytes: a server could echo the key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpError {
    NotLoopback,
    InvalidTimeout,
    Deadline,
    Cancelled,
    Io(io::ErrorKind),
    /// The peer closed before the header terminator.
    Closed,
    TooLarge,
    Malformed,
    /// Any 3xx; redirects are never followed.
    Redirect(u16),
    /// Another program than the runtime answered the connection (Windows).
    NotOwned,
}

/// The per-run runtime key: 32 bytes of OS randomness supplied by the
/// per-OS adapter, held as lowercase hex. `Debug` is redacted; there is no
/// `Display` or `Clone`. Not zeroized on drop (no dependency for it).
pub struct ApiKey(String);

impl ApiKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, HttpError> {
        if bytes == [0; 32] {
            return Err(HttpError::Malformed);
        }
        let mut hex = String::with_capacity(64);
        for byte in bytes {
            hex.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
            hex.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
        }
        Ok(Self(hex))
    }

    /// The `LLAMA_API_KEY` value for the launcher's closed environment only.
    pub fn expose_hex(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

#[derive(Clone, Copy)]
pub(super) enum Route<'a> {
    Standard(Request<'a>),
    Quality { body: &'a [u8], tool: bool },
}

/// The public request set. Only an owned session sends fixed quality checks.
#[derive(Clone, Copy)]
pub enum Request<'a> {
    Health,
    Props,
    /// `POST /completion` with an R03.1 `ColdRequest::body` (path as in
    /// `adapter.py:273`; unverified at the pin until physical evidence).
    Completion(&'a [u8]),
    /// `POST /tokenize` with a JSON body (`adapter.py` `Server.tokens`).
    Tokenize(&'a [u8]),
}

impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Health => "Health",
            Self::Props => "Props",
            Self::Completion(_) => "Completion",
            Self::Tokenize(_) => "Tokenize",
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LoopbackClient {
    endpoint: SocketAddrV4,
    io_timeout: Duration,
    /// The only program that may answer; see `answered_by`.
    #[cfg(windows)]
    owner: Option<u32>,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: Body,
}

impl LoopbackClient {
    /// `io_timeout` caps each connect, read and write; for a measurement
    /// stream it must not exceed the guard poll interval.
    pub fn new(endpoint: SocketAddrV4, io_timeout: Duration) -> Result<Self, HttpError> {
        if *endpoint.ip() != Ipv4Addr::LOCALHOST || endpoint.port() == 0 {
            return Err(HttpError::NotLoopback);
        }
        if io_timeout.is_zero() {
            return Err(HttpError::InvalidTimeout);
        }
        Ok(Self { endpoint, io_timeout, #[cfg(windows)] owner: None })
    }

    /// From now on send nothing over a connection that another program than
    /// `pid` answers: on Windows a second program can join a listening port.
    #[cfg(windows)]
    pub fn answered_by(mut self, pid: u32) -> Self {
        self.owner = Some(pid);
        self
    }

    #[cfg(windows)]
    fn check_owner(&self, stream: &TcpStream, with_key: bool, deadline: Instant, cancel: &AtomicBool) -> Result<(), HttpError> {
        let Some(owner) = self.owner else {
            // The key goes to nobody as long as the one that may have it is not named.
            return if with_key { Err(HttpError::NotOwned) } else { Ok(()) };
        };
        let client = stream.local_addr().map_err(io_error)?.port();
        // No answer in time, for example because the program ended, is no owner.
        let until = Instant::now() + self.io_timeout;
        loop {
            match autoference_windows_fs::listener::answering(client, self.endpoint.port()) {
                Ok(Some(pid)) if pid == owner => return Ok(()),
                Ok(None) if Instant::now() < until => pause(Duration::from_millis(5), deadline, cancel)?,
                _ => return Err(HttpError::NotOwned),
            }
        }
    }

    pub fn endpoint(&self) -> SocketAddrV4 {
        self.endpoint
    }

    /// Send one request and parse the response head. The key is sent only
    /// when `key` is `Some`. Bytes after the head belong to `Response::body`.
    pub fn send(
        &self,
        request: Request<'_>,
        key: Option<&ApiKey>,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Response, HttpError> {
        let sent = self.send_waiting(request, key, deadline, cancel, || Ok::<(), Infallible>(()))?;
        Ok(sent.unwrap_or_else(|never| match never {}))
    }

    /// `send`, calling `waiting` before every write and head read slice (at
    /// most `io_timeout` apart), so a slow response head stays supervised.
    /// Its first error ends the request: the inner `Err`.
    pub fn send_waiting<E>(
        &self,
        request: Request<'_>,
        key: Option<&ApiKey>,
        deadline: Instant,
        cancel: &AtomicBool,
        waiting: impl FnMut() -> Result<(), E>,
    ) -> Result<Result<Response, E>, HttpError> {
        self.send_route(Route::Standard(request), key, deadline, cancel, waiting)
    }

    pub(super) fn send_route<E>(
        &self,
        request: Route<'_>,
        key: Option<&ApiKey>,
        deadline: Instant,
        cancel: &AtomicBool,
        mut waiting: impl FnMut() -> Result<(), E>,
    ) -> Result<Result<Response, E>, HttpError> {
        check(deadline, cancel)?;
        let (method, path, body) = match request {
            Route::Standard(Request::Health) => ("GET", "/health", None),
            Route::Standard(Request::Props) => ("GET", "/props", None),
            Route::Standard(Request::Completion(body)) => ("POST", "/completion", Some(body)),
            Route::Standard(Request::Tokenize(body)) => ("POST", "/tokenize", Some(body)),
            Route::Quality { body, .. } if key.is_some() => ("POST", "/v1/chat/completions", Some(body)),
            Route::Quality { .. } => return Err(HttpError::Malformed),
        };
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
            self.endpoint
        );
        if let Some(body) = body {
            head.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        if let Some(key) = key {
            head.push_str("Authorization: Bearer ");
            head.push_str(&key.0);
            head.push_str("\r\n");
        }
        head.push_str("\r\n");

        let timeout = slice(self.io_timeout, deadline)?;
        let mut stream = TcpStream::connect_timeout(&SocketAddr::V4(self.endpoint), timeout)
            .map_err(io_error)?;
        #[cfg(windows)]
        self.check_owner(&stream, key.is_some(), deadline, cancel)?;
        let mut out = head.into_bytes();
        out.extend_from_slice(body.unwrap_or_default());
        let mut sent = 0;
        while sent < out.len() {
            check(deadline, cancel)?;
            if let Err(error) = waiting() {
                return Ok(Err(error));
            }
            stream
                .set_write_timeout(Some(slice(self.io_timeout, deadline)?))
                .map_err(io_error)?;
            match stream.write(&out[sent..]) {
                Ok(0) => return Err(HttpError::Closed),
                Ok(count) => sent += count,
                Err(error) if retryable(&error) => {}
                Err(error) => return Err(io_error(error)),
            }
        }
        drop(out);

        let mut head = Vec::with_capacity(1024);
        let mut buffer = [0; 1024];
        let end = loop {
            if let Some(at) = head.windows(4).position(|w| w == b"\r\n\r\n") {
                break at;
            }
            if head.len() >= MAX_HEADER_BYTES {
                return Err(HttpError::TooLarge);
            }
            check(deadline, cancel)?;
            if let Err(error) = waiting() {
                return Ok(Err(error));
            }
            stream
                .set_read_timeout(Some(slice(self.io_timeout, deadline)?))
                .map_err(io_error)?;
            match stream.read(&mut buffer) {
                Ok(0) => return Err(HttpError::Closed),
                Ok(count) => head.extend_from_slice(&buffer[..count]),
                Err(error) if retryable(&error) => {}
                Err(error) => return Err(io_error(error)),
            }
        };
        if end + 4 > MAX_HEADER_BYTES {
            return Err(HttpError::TooLarge);
        }
        let (status, framing) = parse_head(&head[..end])?;
        Ok(Ok(Response {
            status,
            body: Body {
                stream,
                buffer: head.split_off(end + 4),
                position: 0,
                framing,
                deadline,
                io_timeout: self.io_timeout,
            },
        }))
    }
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn io_error(error: io::Error) -> HttpError {
    HttpError::Io(error.kind())
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), HttpError> {
    if cancel.load(Ordering::Acquire) {
        return Err(HttpError::Cancelled);
    }
    slice(Duration::MAX, deadline).map(|_| ())
}

/// Sleep for `length`, in slices of at most `PAUSE_SLICE`, stopping early on
/// cancellation or the deadline.
pub(crate) fn pause(length: Duration, deadline: Instant, cancel: &AtomicBool) -> Result<(), HttpError> {
    let wake = Instant::now() + length;
    loop {
        check(deadline, cancel)?;
        let left = wake.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        thread::sleep(left.min(PAUSE_SLICE));
    }
}

/// The next I/O timeout: never zero, never past the deadline.
fn slice(limit: Duration, deadline: Instant) -> Result<Duration, HttpError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err(HttpError::Deadline)
    } else {
        Ok(remaining.min(limit))
    }
}

/// HTTP/1.1 status line and headers, CRLF only. Rejects obs-fold, bare CR or
/// LF, 1xx, 3xx, duplicate Content-Length, any Transfer-Encoding other than a
/// single `chunked`, both framings together, and neither framing (a body
/// read to EOF cannot distinguish truncation from its end).
fn parse_head(head: &[u8]) -> Result<(u16, Framing), HttpError> {
    let head = std::str::from_utf8(head).map_err(|_| HttpError::Malformed)?;
    let unsafe_byte = |b: u8| b == b'\r' || b == b'\n' || (b < 0x20 && b != b'\t') || b == 0x7f;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or(HttpError::Malformed)?;
    if status_line.bytes().any(unsafe_byte) {
        return Err(HttpError::Malformed);
    }
    let rest = status_line
        .strip_prefix("HTTP/1.1 ")
        .ok_or(HttpError::Malformed)?;
    let code = rest.get(..3).ok_or(HttpError::Malformed)?;
    if !code.bytes().all(|b| b.is_ascii_digit()) || !matches!(rest.as_bytes().get(3), None | Some(b' ')) {
        return Err(HttpError::Malformed);
    }
    let status: u16 = code.parse().map_err(|_| HttpError::Malformed)?;
    if !(200..600).contains(&status) {
        return Err(HttpError::Malformed);
    }
    let mut length = None;
    let mut chunked = false;
    let mut encodings = 0;
    for line in lines {
        if line.bytes().any(unsafe_byte) {
            return Err(HttpError::Malformed);
        }
        let (name, value) = line.split_once(':').ok_or(HttpError::Malformed)?;
        let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
        if name.is_empty() || !name.bytes().all(token) {
            return Err(HttpError::Malformed); // also obs-fold and "Name :"
        }
        let value = value.trim_matches(|c| c == ' ' || c == '\t');
        if name.eq_ignore_ascii_case("content-length") {
            if length.is_some() || value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(HttpError::Malformed);
            }
            let declared: u64 = value.parse().map_err(|_| HttpError::TooLarge)?;
            if declared > MAX_BODY_BYTES {
                return Err(HttpError::TooLarge);
            }
            length = Some(declared);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            encodings += 1;
            chunked = value.eq_ignore_ascii_case("chunked");
        }
    }
    if (300..400).contains(&status) {
        return Err(HttpError::Redirect(status));
    }
    match (length, encodings, chunked) {
        (Some(length), 0, _) => Ok((status, Framing::Length(length))),
        (None, 1, true) => Ok((status, Framing::Chunk(Chunk::Size { value: 0, digits: 0, cr: false }))),
        _ => Err(HttpError::Malformed),
    }
}

#[derive(Clone, Copy)]
enum Framing {
    Length(u64),
    Chunk(Chunk),
}

#[derive(Clone, Copy)]
enum Chunk {
    Size { value: u64, digits: u8, cr: bool },
    Data(u64),
    /// CRLF after chunk data, or the empty trailer after the last chunk.
    Crlf { matched: u8, last: bool },
    Done,
}

/// The response body as a `Read`. `Ok(0)` only after the declared length or
/// the terminal chunk; a premature EOF or a framing error is an `Err`
/// (`UnexpectedEof` or `InvalidData`). A timed-out read returns a retryable
/// kind (`WouldBlock` on Linux, `TimedOut` elsewhere) and keeps the decoder
/// state. After the request deadline every read fails with a non-retryable
/// error, so a consumer that retries timeouts cannot spin; the request deadline
/// should equal the guard deadline. Cancellation is the consumer's to check.
pub struct Body {
    stream: TcpStream,
    buffer: Vec<u8>,
    position: usize,
    framing: Framing,
    deadline: Instant,
    io_timeout: Duration,
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Body")
    }
}

impl Body {
    /// Ensure at least one buffered byte; `Ok(false)` at peer EOF.
    fn fill(&mut self) -> io::Result<bool> {
        if self.position < self.buffer.len() {
            return Ok(true);
        }
        let timeout = slice(self.io_timeout, self.deadline).map_err(|_| io::Error::other(DeadlinePassed))?;
        self.stream.set_read_timeout(Some(timeout))?;
        self.buffer.clear();
        self.buffer.resize(4096, 0);
        self.position = 0;
        match self.stream.read(&mut self.buffer) {
            Ok(count) => {
                self.buffer.truncate(count);
                Ok(count > 0)
            }
            Err(error) => {
                self.buffer.clear();
                Err(error)
            }
        }
    }

    fn copy(&mut self, out: &mut [u8], remaining: u64) -> usize {
        let available = &self.buffer[self.position..];
        let count = available.len().min(out.len()).min(remaining.try_into().unwrap_or(usize::MAX));
        out[..count].copy_from_slice(&available[..count]);
        self.position += count;
        count
    }
}

/// The only `Body` read error that means "the request deadline passed";
/// every transport, framing or EOF error stays distinct from it.
#[derive(Debug)]
pub(crate) struct DeadlinePassed;

impl fmt::Display for DeadlinePassed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("request deadline passed")
    }
}

impl std::error::Error for DeadlinePassed {}

pub(crate) fn deadline_passed(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<DeadlinePassed>())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid chunked framing")
}

impl Read for Body {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            match self.framing {
                Framing::Length(0) | Framing::Chunk(Chunk::Done) => return Ok(0),
                Framing::Length(remaining) => {
                    if !self.fill()? {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    let count = self.copy(out, remaining);
                    self.framing = Framing::Length(remaining - count as u64);
                    return Ok(count);
                }
                Framing::Chunk(Chunk::Data(remaining)) => {
                    if !self.fill()? {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    let count = self.copy(out, remaining);
                    let left = remaining - count as u64;
                    self.framing = Framing::Chunk(if left == 0 {
                        Chunk::Crlf { matched: 0, last: false }
                    } else {
                        Chunk::Data(left)
                    });
                    return Ok(count);
                }
                Framing::Chunk(state) => {
                    // One framing byte at a time; the state survives a timeout.
                    if !self.fill()? {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    let byte = self.buffer[self.position];
                    self.position += 1;
                    self.framing = Framing::Chunk(match state {
                        Chunk::Size { value, digits, cr: true } => {
                            if byte != b'\n' || digits == 0 {
                                return Err(invalid());
                            }
                            if value == 0 {
                                Chunk::Crlf { matched: 0, last: true }
                            } else if value > MAX_BODY_BYTES {
                                return Err(invalid());
                            } else {
                                Chunk::Data(value)
                            }
                        }
                        Chunk::Size { value, digits, cr: false } => match byte {
                            b'\r' => Chunk::Size { value, digits, cr: true },
                            _ if digits < MAX_CHUNK_DIGITS => {
                                let digit = char::from(byte).to_digit(16).ok_or_else(invalid)?;
                                Chunk::Size { value: value * 16 + u64::from(digit), digits: digits + 1, cr: false }
                            }
                            _ => return Err(invalid()),
                        },
                        Chunk::Crlf { matched, last } => match (matched, byte) {
                            (0, b'\r') => Chunk::Crlf { matched: 1, last },
                            (1, b'\n') if last => Chunk::Done,
                            (1, b'\n') => Chunk::Size { value: 0, digits: 0, cr: false },
                            _ => return Err(invalid()), // includes trailers
                        },
                        Chunk::Data(_) | Chunk::Done => unreachable!("handled above"),
                    });
                }
            }
        }
    }
}

/// Why the runtime was not admitted as ready.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadyError<E> {
    /// The caller's owned-child and owned-listener check refused.
    Owned(E),
    Deadline,
    Cancelled,
    Http(HttpError),
    /// `/health` returned neither 200 nor 503.
    Health(u16),
    /// Unauthenticated `/props` was not 401: the key is not enforced.
    KeyNotEnforced(u16),
    /// Keyed `/props` was not 200.
    Props(u16),
}

/// ADR-008 decision 4, in order: (a+b) `owned()`; (c) `GET /health` until
/// 200, polling 503 with a bounded backoff and calling `owned()` after every
/// 503, so a long model load keeps proving ownership and lets the caller
/// publish monitor heartbeats; (d) unauthenticated `GET /props` is 401;
/// `owned()` again; (e) keyed `GET /props` is 200; (f) `owned()` again.
/// `owned` must check that the owned child has not exited and that the
/// listener on the client's port is the owned one. The key is sent only in
/// step (e). Deadline and cancel are checked before every step and request.
/// Within one request, read and write timeouts are retried until the
/// deadline (`Deadline`); any other transport error, including a refused or
/// timed-out connect, refuses at once. A retry is a new launch.
pub fn await_ready<E>(
    client: &LoopbackClient,
    key: &ApiKey,
    deadline: Instant,
    cancel: &AtomicBool,
    mut owned: impl FnMut() -> Result<(), E>,
) -> Result<(), ReadyError<E>> {
    let step = || match check(deadline, cancel) {
        Err(HttpError::Cancelled) => Err(ReadyError::Cancelled),
        Err(_) => Err(ReadyError::Deadline),
        Ok(()) => Ok(()),
    };
    let send = |request: Request<'_>, key: Option<&ApiKey>| match client.send(request, key, deadline, cancel) {
        Ok(response) => Ok(response.status),
        Err(HttpError::Cancelled) => Err(ReadyError::Cancelled),
        Err(HttpError::Deadline) => Err(ReadyError::Deadline),
        Err(error) => Err(ReadyError::Http(error)),
    };
    step()?;
    owned().map_err(ReadyError::Owned)?;
    let mut backoff = HEALTH_BACKOFF_START;
    loop {
        step()?;
        match send(Request::Health, None)? {
            200 => break,
            503 => {}
            status => return Err(ReadyError::Health(status)),
        }
        owned().map_err(ReadyError::Owned)?;
        pause(backoff, deadline, cancel).map_err(|error| match error {
            HttpError::Cancelled => ReadyError::Cancelled,
            _ => ReadyError::Deadline,
        })?;
        backoff = (backoff * 2).min(HEALTH_BACKOFF_MAX);
    }
    step()?;
    match send(Request::Props, None)? {
        401 => {}
        status => return Err(ReadyError::KeyNotEnforced(status)),
    }
    step()?;
    // The runtime may have exited while loading and freed the port: prove
    // ownership again right before the key leaves (ADR-008).
    owned().map_err(ReadyError::Owned)?;
    match send(Request::Props, Some(key))? {
        200 => {}
        status => return Err(ReadyError::Props(status)),
    }
    step()?;
    owned().map_err(ReadyError::Owned)
}

/// Whether a program can listen on `port` of this computer now.
#[cfg(windows)]
pub(crate) fn can_open(port: u16) -> bool { std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok() }

#[cfg(all(test, windows))]
mod owner_tests {
    use super::*;

    #[test]
    fn a_port_that_cannot_be_opened_is_not_drawn() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(!can_open(taken.local_addr().unwrap().port()));
        for _ in 0..64 { assert!(crate::supervision::launch_windows::draw_port().unwrap() >= 49152); }
    }

    #[test]
    fn nothing_is_sent_when_another_program_answers() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(endpoint) = listener.local_addr().unwrap() else { panic!() };
        let client = LoopbackClient::new(endpoint, Duration::from_millis(100)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let send = |client: LoopbackClient| client.send(Request::Health, None, deadline, &AtomicBool::new(false)).map(|_| ());
        assert_eq!(send(client.answered_by(std::process::id() + 4)), Err(HttpError::NotOwned));
        let key = ApiKey::generate().unwrap();
        let unnamed = client.send(Request::Props, Some(&key), deadline, &AtomicBool::new(false)).map(|_| ());
        assert_eq!(unnamed, Err(HttpError::NotOwned));
        for _ in 0..2 {
            let mut seen = Vec::new();
            listener.accept().unwrap().0.read_to_end(&mut seen).unwrap();
            assert!(seen.is_empty());
        }
        // The same listener, now with the right owner, does get the request.
        let answer = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            byte
        });
        assert!(send(client.answered_by(std::process::id())).is_err());
        assert_eq!(&answer.join().unwrap(), b"G");
    }
}
