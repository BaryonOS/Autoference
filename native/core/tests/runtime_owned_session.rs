#![cfg(target_os = "linux")]
//! ADR-008 composition against a spawned child we own that serves a scripted
//! runtime on 127.0.0.1 itself. The only executable is this test binary; no
//! real runtime, model or external network.
use autoference_contracts::qualification::v6_workload::{required_requests, Phase};
use autoference_core::inference_measurement::{ColdMeasurement, GuardedStreamError};
use autoference_core::runtime::loopback::{ApiKey, ReadyError};
use autoference_core::runtime::owned_session::{CompletionError, OwnedRuntime, Ownership, Report, POLL_INTERVAL};
use autoference_core::runtime::loopback::HttpError;
use autoference_core::supervision::owned_listener::{prove_owned_listener, OwnedListenerError, OwnedLoopbackListener};
use autoference_core::supervision::{GuardBudget, StopReason, StopToken};
use autoference_core::hardware::resources::{
    BasisPoints, ByteCapacity, PressureObservation, ResourceSnapshot, SwapTraffic, ThermalObservation, Timed,
};
use autoference_core::supervision::linux_limits::host_resources::{DiskBudget, HostResourceError};
use autoference_core::supervision::linux_limits::{CgroupBudget, CpuReferenceSafety};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[path = "support/owned_child.rs"]
mod owned_child;
use owned_child::OwnedChild;

const MODE: &str = "AUTOFERENCE_OWNED_SESSION_MODE";
const PORT: &str = "AUTOFERENCE_OWNED_SESSION_PORT";
const FLAG: &str = "AUTOFERENCE_OWNED_SESSION_FLAG";
const LOADING: usize = 4;
const GIB: u64 = 1024 * 1024 * 1024;
// Above the admission backoff (at most 200 ms between heartbeats); the head
// delay is well beyond it, so an unsampled head wait is a monitoring gap.
const MAX_AGE: Duration = Duration::from_secs(1);
const HEAD_DELAY: Duration = Duration::from_millis(2_500);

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
/// loading; `unbound` exits without binding; `idle` never binds and stays;
/// `stall` stalls the completion; `reject` answers it 503; `bad_tokens` answers
/// `/tokenize` with an empty list (otherwise three IDs); `slow_head` holds the
/// completion's response head for `HEAD_DELAY` (a cold prompt evaluation). After readiness,
/// once `<flag>.go` exists, `exit_ready` exits and `rebind_ready` rebinds,
/// then creates `<flag>.done`.
fn child_role(mode: &str, port: u16, flag: &Path) -> io::Result<()> {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(30));
        process::exit(3)
    });
    thread::sleep(Duration::from_millis(150));
    if mode == "unbound" {
        return Ok(());
    }
    if mode == "idle" {
        thread::sleep(Duration::from_secs(30));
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
        } else if mode == "reject" {
            reply("503 Service Unavailable", "{}")
        } else if line.starts_with("POST /tokenize ") {
            if mode == "truncated" {
                peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 42\r\n\r\n{")?;
                continue;
            }
            reply("200 OK", if mode == "bad_tokens" { r#"{"tokens":[]}"# } else { r#"{"tokens":[1,-2,3]}"# })
        } else if mode == "slow_head" {
            thread::sleep(HEAD_DELAY);
            reply("200 OK", &sse())
        } else if mode == "stall" {
            // Headers and part of one event, then nothing until killed.
            peer.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\ndata:\r\n")?;
            thread::sleep(Duration::from_secs(30));
            continue;
        } else {
            reply("200 OK", &sse())
        };
        peer.write_all(response.as_bytes())?;
        drop(peer);
        if mode == "exit" && health == 2 {
            return Ok(());
        }
        if line.starts_with("GET /props ") && auth && mode.ends_with("_ready") {
            while !flag.with_extension("go").exists() {
                thread::sleep(Duration::from_millis(5));
            }
            if mode == "exit_ready" {
                return Ok(());
            }
            if mode == "rebind_ready" {
                drop(listener);
                listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
                std::fs::write(flag.with_extension("done"), b"")?;
            }
        }
    }
}

#[test]
fn owned_session_process_entry() {
    if let (Ok(mode), Ok(port), Some(flag)) = (std::env::var(MODE), std::env::var(PORT), std::env::var_os(FLAG)) {
        process::exit(if child_role(&mode, port.parse().unwrap(), Path::new(&flag)).is_ok() { 0 } else { 2 });
    }
}

struct Runtime {
    child: OwnedChild,
    port: u16,
    flag: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
    reader: JoinHandle<()>,
}

impl Runtime {
    fn spawn(mode: &str) -> Self {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        Self::spawn_on(mode, port)
    }

    fn spawn_on(mode: &str, port: u16) -> Self {
        let flag = std::env::temp_dir().join(format!("autoference-owned-session-{}-{port}", process::id()));
        let mut child = OwnedChild(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "owned_session_process_entry", "--nocapture"])
                .env(MODE, mode)
                .env(PORT, port.to_string())
                .env(FLAG, &flag)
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
        Self { child, port, flag, log, reader }
    }



    /// Every request line the runtime received, after it was stopped.
    fn requests(mut self) -> Vec<String> {
        self.child.terminate().unwrap();
        self.reader.join().unwrap();
        let _ = std::fs::remove_file(self.flag.with_extension("go"));
        let _ = std::fs::remove_file(self.flag.with_extension("done"));
        let log = self.log.lock().unwrap().clone();
        log
    }
}

fn guard(millis: u64) -> autoference_core::supervision::GuardSession {
    GuardBudget::new(millis, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_millis(millis.max(10_000)))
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
            assert!(
                matches!(
                    error,
                    ReadyError::Owned(Ownership::ChildExited | Ownership::Listener(_))
                        | ReadyError::Http(HttpError::Io(io::ErrorKind::ConnectionRefused))
                ),
                "{error:?}"
            );
        }
        assert!(runtime.requests().iter().all(|r| r.ends_with("auth=false")));
    }
}

/// `/tokenize` is keyed and checked like a completion, and an unusable reply
/// poisons the session.
#[test]
fn tokenize_returns_the_runtime_ids_and_an_unusable_reply_poisons_the_session() {
    for (mode, expected) in [("serve", Ok(vec![1, -2, 3])), ("bad_tokens", Err(CompletionError::Tokens)),
        ("truncated", Err(CompletionError::Http(HttpError::Io(io::ErrorKind::UnexpectedEof)))),
        ("reject", Err(CompletionError::Status(503)))]
    {
        let mut runtime = Runtime::spawn(mode);
        let pid = runtime.child.0.id();
        let (key, cancel) = (key(), AtomicBool::new(false));
        let child = &mut runtime.child.0;
        let mut session = OwnedRuntime::admit(
            runtime.port,
            &key,
            Instant::now() + Duration::from_secs(5),
            &cancel,
            || matches!(child.try_wait(), Ok(None)),
            |port| prove_owned_listener(pid, port),
            |_| Ok::<(), ()>(()),
        )
        .unwrap();
        let tokens = session.tokenize(&guard(5_000), &cancel, br#"{"content":"x","add_special":true}"#, now);
        assert_eq!(tokens, expected, "{mode}");
        let next = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
        assert_eq!(next.is_ok(), mode == "serve", "{mode}");
        if mode != "serve" {
            assert_eq!(next.err(), Some(CompletionError::Poisoned));
        }
        let requests = runtime.requests();
        assert_eq!(requests.iter().filter(|r| *r == "POST /tokenize HTTP/1.1 auth=true").count(), 1, "{requests:?}");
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
    // The guard budget, two read timeouts and scheduling slack.
    assert!(started.elapsed() < Duration::from_millis(600) + 2 * POLL_INTERVAL + Duration::from_millis(200));
    assert!(samples > LOADING);
    drop(runtime.requests());
}

type Proof = Result<OwnedLoopbackListener, OwnedListenerError>;

/// Admit the child's runtime with `update` as the monitor.
// The `impl Trait` parts of the return type cannot be named by a type alias.
#[allow(clippy::type_complexity)]
fn admit<'a, E, U: FnMut(Report) -> Result<(), E> + 'a>(
    child: &'a mut Child,
    port: u16,
    key: &'a ApiKey,
    deadline: Instant,
    cancel: &AtomicBool,
    update: U,
) -> Result<OwnedRuntime<'a, impl FnMut() -> bool + 'a, impl FnMut(u16) -> Proof, U>, ReadyError<Ownership<E>>> {
    let pid = child.id();
    OwnedRuntime::admit(
        port,
        key,
        deadline,
        cancel,
        move || matches!(child.try_wait(), Ok(None)),
        move |port| prove_owned_listener(pid, port),
        update,
    )
}

fn soon(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

/// Wait until the child can be reaped, without reaping it. The `Z` state comes
/// earlier: the main thread can be gone while another thread still exits.
fn wait_for_exit(pid: u32) {
    use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
    let end = soon(5_000);
    let child = Pid::from_raw(pid as i32).unwrap();
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
    while waitid(WaitId::Pid(child), options).unwrap().is_none() {
        assert!(Instant::now() < end, "child did not exit");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Ask a `rebind_ready` child to rebind and wait until it has.
fn rebind(flag: &Path) {
    std::fs::write(flag.with_extension("go"), b"").unwrap();
    let end = soon(5_000);
    while !flag.with_extension("done").exists() {
        assert!(Instant::now() < end, "child did not rebind");
        thread::sleep(Duration::from_millis(5));
    }
}

fn posted(requests: &[String]) -> bool {
    requests.iter().any(|r| r.starts_with("POST "))
}

#[test]
fn a_failed_completion_poisons_the_session_and_complete_refuses() {
    let mut runtime = Runtime::spawn("reject");
    let (key, cancel) = (key(), AtomicBool::new(false));
    let reports = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&reports);
    let update = move |report| {
        record.lock().unwrap().push(report);
        Ok::<(), ()>(())
    };
    let mut session = admit(&mut runtime.child.0, runtime.port, &key, soon(5_000), &cancel, update).unwrap();
    let guard = guard(5_000);
    let first = session.measure(&guard, &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(first.err(), Some(CompletionError::Status(503)));
    let second = session.measure(&guard, &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(second.err(), Some(CompletionError::Poisoned));
    // The job must never end as completed after a failed measurement.
    assert_eq!(session.complete(), Err(CompletionError::Poisoned));
    assert!(!reports.lock().unwrap().contains(&Report::Complete));
    let requests = runtime.requests();
    assert_eq!(requests.iter().filter(|r| r.starts_with("POST ")).count(), 1);
}

#[test]
fn ownership_lost_between_admit_and_measure_sends_no_completion() {
    let (key, cancel) = (key(), AtomicBool::new(false));
    // The child rebinds the same port: another socket, still ours.
    let mut runtime = Runtime::spawn("rebind_ready");
    let (port, flag) = (runtime.port, runtime.flag.clone());
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, |_| Ok::<(), ()>(())).unwrap();
    rebind(&flag);
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(result.err(), Some(CompletionError::Ownership(Ownership::Replaced)));
    drop(session);
    assert!(!posted(&runtime.requests()));

    // The child exits after readiness.
    let mut runtime = Runtime::spawn("exit_ready");
    let (port, pid, flag) = (runtime.port, runtime.child.0.id(), runtime.flag.clone());
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, |_| Ok::<(), ()>(())).unwrap();
    std::fs::write(flag.with_extension("go"), b"").unwrap();
    wait_for_exit(pid);
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(result.err(), Some(CompletionError::Ownership(Ownership::ChildExited)));
    drop(session);
    assert!(!posted(&runtime.requests()));
}

#[test]
fn a_foreign_listener_on_the_port_is_never_contacted_and_refuses_at_the_deadline() {
    // This test process, not the child, holds the port.
    let foreign = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    foreign.set_nonblocking(true).unwrap();
    let port = foreign.local_addr().unwrap().port();
    let mut runtime = Runtime::spawn_on("idle", port);
    let (key, cancel) = (key(), AtomicBool::new(false));
    let result = admit(&mut runtime.child.0, port, &key, soon(500), &cancel, |_| Ok::<(), ()>(())).err();
    assert_eq!(result, Some(ReadyError::Deadline));
    assert_eq!(foreign.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert!(runtime.requests().is_empty());
}

#[test]
fn a_monitor_refusal_ends_admission_or_the_completion_before_the_post() {
    let (key, cancel) = (key(), AtomicBool::new(false));
    // In admission: the first heartbeat, while the child has not bound yet.
    let mut runtime = Runtime::spawn("serve");
    let port = runtime.port;
    let result = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, |_| Err("monitor gap"));
    assert_eq!(result.err(), Some(ReadyError::Owned(Ownership::Monitor("monitor gap"))));
    assert!(runtime.requests().is_empty());

    // In measurement: the heartbeat of the ownership check before the POST.
    let mut runtime = Runtime::spawn("serve");
    let port = runtime.port;
    let fail = Arc::new(AtomicBool::new(false));
    let failing = Arc::clone(&fail);
    let update = move |_| if failing.load(Ordering::Acquire) { Err("monitor gap") } else { Ok(()) };
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, update).unwrap();
    fail.store(true, Ordering::Release);
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(result.err(), Some(CompletionError::Ownership(Ownership::Monitor("monitor gap"))));
    assert_eq!(session.complete(), Err(CompletionError::Poisoned));
    assert!(!posted(&runtime.requests()));
}

#[test]
fn cancel_while_a_live_child_never_binds_ends_the_wait() {
    let mut runtime = Runtime::spawn("idle");
    let port = runtime.port;
    let (key, cancel) = (key(), Arc::new(AtomicBool::new(false)));
    let canceller = Arc::clone(&cancel);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        canceller.store(true, Ordering::Release);
    });
    let started = Instant::now();
    let result = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, |_| Ok::<(), ()>(())).err();
    assert_eq!(result, Some(ReadyError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(runtime.requests().is_empty());
}

#[test]
fn complete_without_a_successful_completion_is_refused() {
    let mut runtime = Runtime::spawn("serve");
    let port = runtime.port;
    let (key, cancel) = (key(), AtomicBool::new(false));
    let reports = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&reports);
    let update = move |report| {
        record.lock().unwrap().push(report);
        Ok::<(), ()>(())
    };
    let session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, update).unwrap();
    assert_eq!(session.complete(), Err(CompletionError::Unmeasured));
    assert!(!reports.lock().unwrap().contains(&Report::Complete));
    assert!(!posted(&runtime.requests()));
}

/// Fresh observations, all taken at `now` (as in `support/guarded_runtime.rs`).
fn snapshot(now: Instant) -> ResourceSnapshot {
    fn timed<T>(observed_at: Instant, value: T) -> Option<Timed<T>> {
        Some(Timed { observed_at, value })
    }
    ResourceSnapshot {
        host_memory: timed(now, ByteCapacity { total_bytes: 64 * GIB, available_bytes: 32 * GIB }),
        disk: timed(now, ByteCapacity { total_bytes: 32 * GIB, available_bytes: 8 * GIB }),
        eligible_logical_threads: timed(now, 4),
        pressure: timed(
            now,
            PressureObservation {
                memory_some: BasisPoints::new(100),
                memory_full: BasisPoints::new(10),
                io_full: BasisPoints::new(20),
            },
        ),
        thermal: timed(now, ThermalObservation { cpu_millidegrees_celsius: Some(70_000), ..Default::default() }),
        swap_traffic: timed(now, SwapTraffic { input_bytes: 100, output_bytes: 200 }),
        ..Default::default()
    }
}

/// A real CPU monitor with a `MAX_AGE` freshness bound, fed on every heartbeat.
fn cpu_monitor() -> impl FnMut(Report) -> Result<(), HostResourceError> {
    let now = Instant::now();
    let budget = CgroupBudget::new(16 * GIB, 200_000, 100_000, 32, &[0, 1], &[2, 3]).unwrap();
    let disk = DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 1 };
    let mut monitor = CpuReferenceSafety::new(0, MAX_AGE)
        .unwrap()
        .begin_cpu_monitor(&snapshot(now), &budget, disk, now)
        .unwrap();
    move |report| {
        if report != Report::Sample {
            return Ok(());
        }
        let now = Instant::now();
        monitor.observe(&snapshot(now), now).map(drop)
    }
}

#[test]
fn a_response_head_slower_than_the_monitor_bound_keeps_the_monitor_fed() {
    let mut runtime = Runtime::spawn("slow_head");
    let port = runtime.port;
    let (key, cancel) = (key(), AtomicBool::new(false));
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, cpu_monitor()).unwrap();
    let started = Instant::now();
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
    assert!(started.elapsed() >= HEAD_DELAY);
    let sample = result.unwrap();
    assert_eq!(sample.record()["gen"].as_f64().map(|g| g > 0.0), Some(true));
    session.complete().unwrap();
    assert!(posted(&runtime.requests()));
}

#[test]
fn a_monitor_refusal_or_controller_loss_while_waiting_for_the_head_ends_the_completion() {
    use autoference_core::supervision::ControllerEvent;
    let (key, cancel) = (key(), AtomicBool::new(false));
    // The monitor refuses from a time after the POST, while the head is held.
    let mut runtime = Runtime::spawn("slow_head");
    let port = runtime.port;
    let refuse_at = Arc::new(Mutex::new(None));
    let refusing = Arc::clone(&refuse_at);
    let update = move |_| match *refusing.lock().unwrap() {
        Some(at) if Instant::now() >= at => Err("monitor gap"),
        _ => Ok(()),
    };
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, update).unwrap();
    let started = Instant::now();
    *refuse_at.lock().unwrap() = Some(started + 3 * POLL_INTERVAL);
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now);
    assert_eq!(result.err(), Some(CompletionError::Stream(GuardedStreamError::Caller("monitor gap"))));
    assert!(started.elapsed() < HEAD_DELAY);
    drop(session);
    assert!(posted(&runtime.requests()));

    // The controller: lost while the head is held.
    let mut runtime = Runtime::spawn("slow_head");
    let port = runtime.port;
    let mut session = admit(&mut runtime.child.0, port, &key, soon(5_000), &cancel, |_| Ok::<(), ()>(())).unwrap();
    let started = Instant::now();
    let lost_at = started + 3 * POLL_INTERVAL;
    let poll = || {
        let now = Instant::now();
        (now, (now >= lost_at).then_some(ControllerEvent::ControllerLost))
    };
    let result = session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), poll);
    assert_eq!(result.err(), Some(CompletionError::Stream(GuardedStreamError::Stopped(StopReason::ControllerLost))));
    assert!(started.elapsed() < HEAD_DELAY);
    drop(session);
    assert!(posted(&runtime.requests()));
}

#[test]
fn quality_requires_a_fresh_listener_witness_before_the_first_write() {
    quality_refusal(30_000, true, CompletionError::Ownership(Ownership::Listener(OwnedListenerError::NotOwned)));
}

#[test]
fn short_quality_budget_refuses_after_a_completed_measurement() {
    quality_refusal(11_000, false, CompletionError::Stream(GuardedStreamError::Stopped(StopReason::Deadline)));
}

fn quality_refusal(millis: u64, deny_witness: bool, expected: CompletionError<()>) {
    let mut runtime = Runtime::spawn("serve");
    let pid = runtime.child.0.id();
    let (key, cancel) = (key(), AtomicBool::new(false));
    let child = &mut runtime.child.0;
    let refuse = std::cell::Cell::new(false);
    let mut session = OwnedRuntime::admit(
        runtime.port, &key, Instant::now() + Duration::from_secs(5), &cancel,
        || matches!(child.try_wait(), Ok(None)),
        |port| if refuse.get() { Err(OwnedListenerError::NotOwned) } else { prove_owned_listener(pid, port) },
        |_| Ok::<(), ()>(()),
    ).unwrap();
    session.measure(&guard(5_000), &cancel, (open, ColdMeasurement::finish), now).unwrap();
    let mut started = false;
    let result = session.check_quality(&guard(millis), &cancel, || {
        // Allow preflight, then deny the proof at the first connected I/O slice.
        refuse.set(deny_witness && started);
        started = true;
        now()
    });
    assert_eq!(result, Err(expected));
    assert_eq!(session.complete(), Err(CompletionError::Poisoned));
    assert!(!runtime.requests().iter().any(|line| line.starts_with("POST /v1/chat/completions")));
}
