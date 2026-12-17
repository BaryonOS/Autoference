//! R01.2 fake executable / server fixtures. The only executable path comes
//! from this test harness. No application, model, arbitrary endpoint or
//! production runtime can be launched by this module.
use autoference_contracts::file_identity::IdentityError;
use autoference_core::runtime::{
    readiness::{
        check_fixture_log_size, ReadinessError, ReadinessNonce, MAX_FIXTURE_LOG_BYTES,
        PEER_FRAME_LEN, READY_FRAME_LEN,
    },
    stream::StreamError, RuntimeError,
};
#[cfg(target_os = "linux")]
use autoference_core::runtime::{
    trust::{RuntimeClosure, TrustDecision, TrustLookup, TrustState},
    ObservedRuntime, RuntimePin, REVIEWED_REVISION,
};
use autoference_core::inference_measurement::MeasurementError;
use autoference_core::supervision::{linux_limits::host_resources::HostResourceError, StopReason};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::process::{self, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[path = "support/owned_child.rs"]
mod owned_child;
use owned_child::OwnedChild;
#[path = "support/guarded_runtime.rs"]
mod guarded_runtime;

const FIXTURE_BYTES: u64 = 512 * 1024 * 1024;
const IDENTITY_TIME: Duration = Duration::from_secs(30);
const READY_TIME: Duration = Duration::from_secs(10);
const NONCE: [u8; 32] = [41; 32];

fn fixture_launch_slot() -> MutexGuard<'static, ()> {
    // Concurrent fixtures otherwise hash the same large debug executable
    // repeatedly and consume each other's launch budget on small CI runners.
    // Each top-level test acquires this slot before any child or digest work,
    // so unrelated-child lifetimes exclude waiting for another test. Both
    // actual identity passes remain inside the one immutable launch budget.
    static SLOT: Mutex<()> = Mutex::new(());
    SLOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FixtureError {
    Identity(RuntimeError),
    Spawn,
    Control,
    Deadline,
    ReadinessIo,
    PeerIo,
    ChildExited,
    Readiness(ReadinessError),
    Cleanup,
    LogRead,
    Host(HostResourceError),
    Stream(StreamError),
    Measurement(MeasurementError),
    Stopped(StopReason),
}

impl From<RuntimeError> for FixtureError {
    fn from(error: RuntimeError) -> Self {
        match error {
            RuntimeError::Identity(IdentityError::Deadline) => Self::Deadline,
            _ => Self::Identity(error),
        }
    }
}

impl From<ReadinessError> for FixtureError {
    fn from(error: ReadinessError) -> Self {
        Self::Readiness(error)
    }
}

/// The ADR-009 closure identity of this test executable, alone in a private
/// directory; empty where no closure can be inspected (not Linux).
fn fixture_identity() -> &'static str {
    static IDENTITY: OnceLock<String> = OnceLock::new();
    IDENTITY.get_or_init(|| {
        #[cfg(target_os = "linux")]
        return fixture_closure(Instant::now() + IDENTITY_TIME).unwrap().0.identity().to_owned();
        #[cfg(not(target_os = "linux"))]
        String::new()
    }).as_str()
}

/// Removes the private closure directory; the hard link only, never the
/// test executable it names.
#[cfg(target_os = "linux")]
struct ClosureDir(std::path::PathBuf);
#[cfg(target_os = "linux")]
impl Drop for ClosureDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Copy this test executable alone into a fresh private directory and
/// inspect that closure. The cargo output directories are not a valid
/// runtime directory (shared, possibly group-writable, foreign libraries).
/// The base is the per-user runtime directory where set, since the ADR-009
/// ancestor walk refuses `/tmp` and group-writable homes.
#[cfg(target_os = "linux")]
fn fixture_closure(deadline: Instant) -> Result<(RuntimeClosure, ClosureDir), RuntimeError> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|dir| dir.is_dir());
    let path = base.unwrap_or_else(|| env!("CARGO_TARGET_TMPDIR").into())
        .join(format!("runtime-closure-{}-{}", process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    std::fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let dir = ClosureDir(path);
    let copy = dir.0.join("runtime");
    std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let directory = File::open(&dir.0).unwrap();
    let executable = File::open(&copy).unwrap();
    let closure = RuntimeClosure::inspect(directory, &executable, FIXTURE_BYTES, deadline, &AtomicBool::new(false))?;
    Ok((closure, dir))
}

/// Test lookup: exactly `self.0` is locally trusted for the reviewed revision.
#[cfg(target_os = "linux")]
struct TrustOnly<'a>(&'a str);
#[cfg(target_os = "linux")]
impl TrustLookup for TrustOnly<'_> {
    fn decision(&self, identity: &str) -> Result<TrustDecision, RuntimeError> {
        let state = if identity == self.0 { TrustState::LocallyTrusted } else { TrustState::Unverified };
        Ok(TrustDecision { state, claimed_revision: Some(REVIEWED_REVISION.to_owned()) })
    }
}

fn role_command(mode: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "fixture_process_entry", "--nocapture"])
        .env("AUTOFERENCE_RUNTIME_FIXTURE_MODE", mode);
    command
}

fn child_role(mode: &str) -> io::Result<()> {
    if mode == "idle" {
        // Unrelated test child; finite fallback even if the test fails.
        thread::sleep(Duration::from_secs(30));
        return Ok(());
    }

    let mut init = [0u8; 34];
    io::stdin().read_exact(&mut init)?;
    let requested = u16::from_be_bytes([init[0], init[1]]);
    let mut bytes = [0; 32];
    bytes.copy_from_slice(&init[2..]);
    let nonce = ReadinessNonce::from_bytes(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid fixture nonce"))?;

    if mode == "silent" {
        thread::sleep(READY_TIME);
        return Ok(());
    }
    if !matches!(mode, "normal" | "bad-ready" | "bad-peer" | "noisy")
        && guarded_runtime::served_body(mode).is_none()
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown fixture mode"));
    }

    // Child binds and retains its own socket. Port zero is normal; a specific
    // port is used only by the negative collision fixture. No parent-side
    // find-free-port / close / rebind sequence.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, requested))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();

    if mode == "noisy" {
        let _ = io::stdout().write_all(&vec![b'x'; MAX_FIXTURE_LOG_BYTES as usize + 1]);
        let _ = io::stdout().flush();
    }

    let mut frame = nonce.ready_frame(port)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid fixture port"))?;
    if mode == "bad-ready" {
        frame[0] = b'X';
    }
    // Private child stderr pipe carries one fixed-size frame, separate from
    // discarded stdout fixture logs and the test harness's ordinary output.
    io::stderr().write_all(&frame)?;
    io::stderr().flush()?;

    let deadline = Instant::now() + READY_TIME;
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                // Use bounded blocking I/O even if accept inherited listener flags.
                stream.set_nonblocking(false)?;
                let mut proof = nonce.peer_frame();
                if mode == "bad-peer" {
                    proof[4] ^= 1;
                }
                stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                stream.write_all(&proof)?;
                if mode.starts_with("stream-") {
                    guarded_runtime::serve_fixture_body(&mut stream, mode)?;
                    if mode == "stream-crash" {
                        process::exit(2);
                    }
                }
                drop(stream);
                // Keep the bound listener and process alive during parent
                // validation. No requests, prompts or user data are read.
                thread::sleep(READY_TIME);
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "fixture accept"));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    }
}

#[test]
fn fixture_process_entry() {
    if let Ok(mode) = std::env::var("AUTOFERENCE_RUNTIME_FIXTURE_MODE") {
        process::exit(if child_role(&mode).is_ok() { 0 } else { 2 });
    }
}

fn remaining(deadline: Instant) -> Result<Duration, FixtureError> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(FixtureError::Deadline)
    } else {
        Ok(left)
    }
}

fn peer_error(error: io::Error) -> FixtureError {
    if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) {
        FixtureError::Deadline
    } else {
        FixtureError::PeerIo
    }
}

fn read_peer(
    stream: &mut TcpStream,
    mut buffer: &mut [u8],
    deadline: Instant,
) -> Result<(), FixtureError> {
    while !buffer.is_empty() {
        stream.set_read_timeout(Some(remaining(deadline)?)).map_err(peer_error)?;
        match stream.read(buffer) {
            Ok(0) => return Err(FixtureError::PeerIo),
            Ok(n) => buffer = &mut buffer[n..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(peer_error(error)),
        }
    }
    remaining(deadline)?;
    Ok(())
}

/// Fixture-only observation of the known test executable followed by a fixed
/// test-role launch. The inspected open handle is kept through spawn; standard
/// Command still reopens a path. This is NOT immutable production execution.
fn run_fixture(
    mode: &str,
    port: u16,
    identity: &str,
    timeout: Duration,
) -> Result<SocketAddrV4, FixtureError> {
    with_ready_fixture(mode, port, identity, Instant::now() + timeout, || Ok(()),
        |_, _, ()| Ok(())).map(|(endpoint, ())| endpoint)
}

fn with_ready_fixture<A, T>(
    mode: &str,
    port: u16,
    identity: &str,
    deadline: Instant,
    preflight: impl FnOnce() -> Result<A, FixtureError>,
    use_peer: impl FnOnce(&mut TcpStream, Instant, A) -> Result<T, FixtureError>,
) -> Result<(SocketAddrV4, T), FixtureError> {
    remaining(deadline)?;
    #[cfg(target_os = "linux")]
    let verified = {
        let cancel = AtomicBool::new(false);
        let identity_deadline = deadline.min(Instant::now() + IDENTITY_TIME);
        let (closure, dir) = fixture_closure(identity_deadline)?;
        let trusted = closure.trust(&TrustOnly(identity))?;
        let mut verified = ObservedRuntime::inspect(
            trusted, RuntimePin::reviewed_reference()?, identity_deadline, &cancel,
        )?;
        // Each pass has its own cap, bounded by the original launch deadline.
        verified.recheck(deadline.min(Instant::now() + IDENTITY_TIME), &cancel)?;
        (verified, dir)
    };
    #[cfg(not(target_os = "linux"))]
    let verified = identity;

    let nonce = ReadinessNonce::from_bytes(NONCE)?;
    remaining(deadline)?;
    let admitted = preflight()?;
    remaining(deadline)?;
    let mut child = OwnedChild(role_command(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn().map_err(|_| FixtureError::Spawn)?);

    let stdout = child.0.stdout.take().expect("piped fixture stdout");
    let (log_tx, log_rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut capped = stdout.take(MAX_FIXTURE_LOG_BYTES + 1);
        let count = io::copy(&mut capped, &mut io::sink());
        let _ = log_tx.send(count);
    });

    let mut stderr = child.0.stderr.take().expect("piped fixture readiness");
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut frame = [0; READY_FRAME_LEN];
        let result = stderr.read_exact(&mut frame).map(|_| frame);
        let _ = ready_tx.send(result);
    });

    let result = (|| {
        let mut init = [0; 34];
        init[..2].copy_from_slice(&port.to_be_bytes());
        init[2..].copy_from_slice(&NONCE);
        child.0.stdin.take().ok_or(FixtureError::Control)?
            .write_all(&init).map_err(|_| FixtureError::Control)?;

        let frame = ready_rx.recv_timeout(remaining(deadline)?)
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => FixtureError::Deadline,
                mpsc::RecvTimeoutError::Disconnected => FixtureError::ReadinessIo,
            })?
            .map_err(|_| FixtureError::ReadinessIo)?;
        let endpoint = nonce.verify_ready(&frame)?;
        if child.0.try_wait().map_err(|_| FixtureError::Cleanup)?.is_some() {
            return Err(FixtureError::ChildExited);
        }

        // No secret or request is sent to the endpoint before its proof.
        let mut stream = TcpStream::connect_timeout(
            &SocketAddr::V4(endpoint), remaining(deadline)?,
        ).map_err(peer_error)?;
        let mut proof = [0; PEER_FRAME_LEN];
        read_peer(&mut stream, &mut proof, deadline)?;
        nonce.verify_peer(&proof)?;
        if child.0.try_wait().map_err(|_| FixtureError::Cleanup)?.is_some() {
            return Err(FixtureError::ChildExited);
        }
        use_peer(&mut stream, deadline, admitted).map(|result| (endpoint, result))
    })();

    // A success or ordinary refusal is returned only after this exact child
    // has been reaped. No PID supplied by a peer/controller is ever signalled.
    child.terminate().map_err(|_| FixtureError::Cleanup)?;
    if child.0.try_wait().map_err(|_| FixtureError::Cleanup)?.is_none() {
        return Err(FixtureError::Cleanup);
    }
    drop(verified);
    let count = log_rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| FixtureError::LogRead)?
        .map_err(|_| FixtureError::LogRead)?;
    check_fixture_log_size(count)?;
    result
}

#[test]
fn verified_fixture_binds_loopback_and_reaps_only_owned_child() {
    let _slot = fixture_launch_slot();
    let identity = fixture_identity();
    let mut unrelated = OwnedChild(role_command("idle")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().unwrap());
    let endpoint = run_fixture("normal", 0, identity, READY_TIME).unwrap();
    assert_eq!(*endpoint.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(endpoint.port(), 0);
    assert!(unrelated.0.try_wait().unwrap().is_none());
    unrelated.terminate().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn an_untrusted_closure_refuses_before_launch() {
    let _slot = fixture_launch_slot();
    assert_eq!(run_fixture("normal", 0, &"0".repeat(64), READY_TIME),
        Err(FixtureError::Identity(RuntimeError::Untrusted(TrustState::Unverified))));
}

#[test]
fn expired_budget_takes_precedence_over_runtime_inspection() {
    let _slot = fixture_launch_slot();
    assert_eq!(run_fixture("normal", 0, &"0".repeat(64), Duration::ZERO),
        Err(FixtureError::Deadline));
}

#[test]
fn occupied_port_refuses_without_displacing_listener() {
    let _slot = fixture_launch_slot();
    let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = other.local_addr().unwrap();
    assert_eq!(run_fixture("normal", address.port(), fixture_identity(), READY_TIME),
        Err(FixtureError::ReadinessIo));
    assert_eq!(other.local_addr().unwrap(), address);
}

#[test]
fn malformed_readiness_and_wrong_peer_fail_closed() {
    let _slot = fixture_launch_slot();
    assert_eq!(run_fixture("bad-ready", 0, fixture_identity(), READY_TIME),
        Err(FixtureError::Readiness(ReadinessError::InvalidFrame)));
    assert_eq!(run_fixture("bad-peer", 0, fixture_identity(), READY_TIME),
        Err(FixtureError::Readiness(ReadinessError::PeerMismatch)));
}

#[test]
fn missing_readiness_deadline_still_reaps_child() {
    let _slot = fixture_launch_slot();
    assert_eq!(run_fixture("silent", 0, fixture_identity(), Duration::from_secs(2)),
        Err(FixtureError::Deadline));
}

#[test]
fn excessive_fixture_logs_are_refused() {
    let _slot = fixture_launch_slot();
    assert_eq!(run_fixture("noisy", 0, fixture_identity(), READY_TIME),
        Err(FixtureError::Readiness(ReadinessError::LogLimit)));
}
