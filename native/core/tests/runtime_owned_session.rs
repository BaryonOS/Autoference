#![cfg(target_os = "linux")]
//! ADR-008 composition against a spawned child we own that serves a scripted
//! runtime on 127.0.0.1 itself. The only executable is this test binary; no
//! real runtime, model or external network.
use autoference_contracts::qualification::v6_workload::{required_requests, Phase};
use autoference_core::inference_measurement::{ColdMeasurement, GuardedStreamError};
use autoference_core::runtime::loopback::{ApiKey, ReadyError};
use autoference_core::runtime::owned_session::{CompletionError, OwnedRuntime, Ownership, Report};
use autoference_core::supervision::owned_listener::prove_owned_listener;
use autoference_core::supervision::{GuardBudget, StopReason, StopToken};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::{self, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[path = "support/owned_child.rs"]
mod owned_child;
use owned_child::OwnedChild;

const MODE: &str = "AUTOFERENCE_OWNED_SESSION_MODE";
const PORT: &str = "AUTOFERENCE_OWNED_SESSION_PORT";
const LOADING: usize = 4;

fn key() -> ApiKey {
    ApiKey::from_bytes([0xab; 32]).unwrap()
}

fn sse() -> String {
    let ids: Vec<String> = (0..64).map(|id| id.to_string()).collect();
    format!(
        "data: {{\"stop\":false,\"content\":\"fixture\",\"tokens\":[{}]}}\n\n\
         data: {{\"stop\":true,\"truncated\":false,\"timings\":{{\"prompt_n\":512,\"predicted_n\":64,\
         \"prompt_ms\":512.0,\"predicted_ms\":64.0,\"cache_n\":0}}}}\n\ndata: [DONE]\n\n",
        ids.join(",")
    )
}

fn read_request(peer: &mut TcpStream) -> String {
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let (mut raw, mut byte) = (Vec::new(), [0; 1]);
    while !raw.ends_with(b"\r\n\r\n") && peer.read(&mut byte).unwrap_or(0) == 1 {
        raw.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&raw).into_owned();
    let length = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |v| v.trim().parse().unwrap());
    let mut body = vec![0; length];
    let _ = peer.read_exact(&mut body);
    head
}

fn reply(status: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
}

/// The scripted runtime. Binds late, so admission must wait for the bind;
/// `/health` is 503 `LOADING` times. Modes: `serve`; `replace` rebinds the same
/// port (a new socket inode, still ours) during loading; `exit` exits while
/// loading; `unbound` exits without binding; `stall` stalls the completion.
fn child_role(mode: &str, port: u16) -> io::Result<()> {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(30));
        process::exit(3)
    });
    thread::sleep(Duration::from_millis(150));
    if mode == "unbound" {
        return Ok(());
    }
    let mut listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let mut health = 0;
    loop {
        let (mut peer, _) = listener.accept()?;
        let request = read_request(&mut peer);
        let line = request.lines().next().unwrap_or_default().to_owned();
        let auth = request.contains(&format!("Authorization: Bearer {}", "ab".repeat(32)));
        writeln!(io::stderr(), "{line} auth={auth}")?;
        let response = if line.starts_with("GET /health ") {
            health += 1;
            if mode == "replace" && health == 2 {
                drop(listener);
                listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
            }
            if health <= LOADING { reply("503 Service Unavailable", "{}") } else { reply("200 OK", "{}") }
        } else if line.starts_with("GET /props ") {
            if auth { reply("200 OK", "{}") } else { reply("401 Unauthorized", "{}") }
        } else if mode == "stall" {
            // Headers and part of one event, then nothing until killed.
            peer.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\ndata:\r\n")?;
            thread::sleep(Duration::from_secs(30));
            continue;
        } else {
            reply("200 OK", &sse())
        };
        peer.write_all(response.as_bytes())?;
        if mode == "exit" && health == 2 {
            return Ok(());
        }
    }
}

#[test]
fn owned_session_process_entry() {
    if let (Ok(mode), Ok(port)) = (std::env::var(MODE), std::env::var(PORT)) {
        process::exit(if child_role(&mode, port.parse().unwrap()).is_ok() { 0 } else { 2 });
    }
}

struct Runtime {
    child: OwnedChild,
    port: u16,
    log: Arc<Mutex<Vec<String>>>,
    reader: JoinHandle<()>,
}

impl Runtime {
    fn spawn(mode: &str) -> Self {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        let mut child = OwnedChild(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "owned_session_process_entry", "--nocapture"])
                .env(MODE, mode)
                .env(PORT, port.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let stderr = child.0.stderr.take().unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&log);
        let reader = thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                record.lock().unwrap().push(line);
            }
        });
        Self { child, port, log, reader }
    }

    /// Every request line the runtime received, after it was stopped.
    fn requests(mut self) -> Vec<String> {
        self.child.terminate().unwrap();
        self.reader.join().unwrap();
        let log = self.log.lock().unwrap().clone();
        log
    }
}

fn guard(millis: u64) -> autoference_core::supervision::GuardSession {
    GuardBudget::new(millis, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(10))
        .unwrap()
        .begin(Instant::now())
        .unwrap()
}

fn open(deadline: Instant, cancel: &AtomicBool) -> Result<ColdMeasurement, autoference_core::inference_measurement::MeasurementError> {
    ColdMeasurement::new(required_requests(Phase::Screen)[1], &vec![1; 520], Instant::now(), deadline, cancel)
}

fn now() -> (Instant, Option<autoference_core::supervision::ControllerEvent>) {
    (Instant::now(), None)
}

#[test]
fn admitted_runtime_measures_one_completion_with_one_ready_report() {
    let mut runtime = Runtime::spawn("serve");
    let pid = runtime.child.0.id();
    let (key, cancel) = (key(), AtomicBool::new(false));
    let reports = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&reports);
    let child = &mut runtime.child.0;
    let mut session = OwnedRuntime::admit(
        runtime.port,
        &key,
        Instant::now() + Duration::from_secs(5),
        &cancel,
        || matches!(child.try_wait(), Ok(None)),
        |port| prove_owned_listener(pid, port),
        |report| {
            record.lock().unwrap().push(report);
            Ok::<(), ()>(())
        },
    )
    .unwrap();
    let sample = session
        .measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now)
        .unwrap();
    assert_eq!(sample.record()["gen"].as_f64().map(|g| g > 0.0), Some(true));
    session.complete().unwrap();

    let reports = reports.lock().unwrap().clone();
    let ready = reports.iter().position(|r| *r == Report::Ready).unwrap();
    assert_eq!(reports.iter().filter(|r| **r == Report::Ready).count(), 1);
    // Heartbeats while waiting for the bind and while loading.
    assert!(reports[..ready].iter().all(|r| *r == Report::Sample) && ready > LOADING, "{reports:?}");
    assert_eq!(reports.iter().filter(|r| matches!(r, Report::Progress(_))).count(), 1);
    assert!(reports.contains(&Report::Progress(64)));
    assert_eq!(reports.last(), Some(&Report::Complete));

    let requests = runtime.requests();
    let expected = [
        vec!["GET /health HTTP/1.1 auth=false"; LOADING + 1],
        vec!["GET /props HTTP/1.1 auth=false", "GET /props HTTP/1.1 auth=true", "POST /completion HTTP/1.1 auth=true"],
    ]
    .concat();
    assert_eq!(requests, expected);
}

#[test]
fn replacement_listener_on_the_same_port_refuses_before_the_key() {
    let mut runtime = Runtime::spawn("replace");
    let pid = runtime.child.0.id();
    let (key, cancel) = (key(), AtomicBool::new(false));
    let child = &mut runtime.child.0;
    let result = OwnedRuntime::admit(
        runtime.port,
        &key,
        Instant::now() + Duration::from_secs(5),
        &cancel,
        || matches!(child.try_wait(), Ok(None)),
        |port| prove_owned_listener(pid, port),
        |_| Ok::<(), ()>(()),
    );
    // Still a listener of our own child on our port, but another socket.
    assert_eq!(result.err(), Some(ReadyError::Owned(Ownership::Replaced)));
    let requests = runtime.requests();
    assert_eq!(requests, ["GET /health HTTP/1.1 auth=false"; 2]);
}

#[test]
fn child_exiting_before_or_while_loading_never_receives_the_key() {
    let (key, cancel) = (key(), AtomicBool::new(false));
    for mode in ["unbound", "exit"] {
        let mut runtime = Runtime::spawn(mode);
        let pid = runtime.child.0.id();
        let child = &mut runtime.child.0;
        let result = OwnedRuntime::admit(
            runtime.port,
            &key,
            Instant::now() + Duration::from_secs(5),
            &cancel,
            || matches!(child.try_wait(), Ok(None)),
            |port| prove_owned_listener(pid, port),
            |_| Ok::<(), ()>(()),
        );
        let error = result.err().unwrap();
        if mode == "unbound" {
            // Waiting for the bind ends with the exit itself, not the deadline.
            assert_eq!(error, ReadyError::Owned(Ownership::ChildExited));
        } else {
            // The exit races the next check: it shows as the exit, the vanished
            // listener, or a refused connection. Never as the deadline.
            assert!(matches!(error, ReadyError::Owned(_) | ReadyError::Http(_)), "{error:?}");
        }
        assert!(runtime.requests().iter().all(|r| r.ends_with("auth=false")));
    }
}

#[test]
fn stalled_completion_ends_on_the_guard_deadline_not_as_a_disconnect() {
    let mut runtime = Runtime::spawn("stall");
    let pid = runtime.child.0.id();
    let (key, cancel) = (key(), AtomicBool::new(false));
    let child = &mut runtime.child.0;
    let mut samples = 0;
    let mut session = OwnedRuntime::admit(
        runtime.port,
        &key,
        Instant::now() + Duration::from_secs(5),
        &cancel,
        || matches!(child.try_wait(), Ok(None)),
        |port| prove_owned_listener(pid, port),
        |report| {
            samples += usize::from(report == Report::Sample);
            Ok::<(), ()>(())
        },
    )
    .unwrap();
    let started = Instant::now();
    let result = session.measure(&guard(600), &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(result.err(), Some(CompletionError::Stream(GuardedStreamError::Stopped(StopReason::Deadline))));
    assert!(started.elapsed() < Duration::from_millis(600) + Duration::from_millis(900));
    assert!(samples > LOADING);
    drop(runtime.requests());
}
