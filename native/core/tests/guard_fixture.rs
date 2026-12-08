//! Independent, software-only process fixtures. No production executable,
//! arbitrary command, model, physical workload, privileged setting or network.
//! The fixture supervisor owns a directly spawned leaf child and never accepts
//! a PID from its controller. Later enforcement must cover descendants and
//! supervisor failure using platform-specific mechanisms.
use autoference_core::supervision::{
    ControllerEvent, GuardBudget, StopReason, StopToken, START_FRAME_LEN, STOP_FRAME_LEN,
};
use std::io::{self, BufRead, Read, Write};
use std::process::{self, Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const CEILING: Duration = Duration::from_secs(8);
const TEST_TIMEOUT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);

fn token() -> StopToken {
    StopToken::from_bytes([7; 32]).unwrap()
}

fn start_frame(millis: u64) -> [u8; START_FRAME_LEN] {
    GuardBudget::new(millis, token(), CEILING).unwrap().start_frame()
}

fn role_command(role: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "fixture_process_entry", "--nocapture"])
        .env("AUTOFERENCE_TEST_GUARD_ROLE", role);
    command
}

/// Only a handle returned from our own spawn can be terminated. Never reuse
/// a PID after reaping; a successful terminal record requires observed reaping.
struct OwnedChild(Child);

impl OwnedChild {
    fn terminate(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_some() {
            return Ok(());
        }
        match self.0.kill() {
            Ok(()) => self.0.wait().map(|_| ()),
            Err(error) => {
                if self.0.try_wait()?.is_some() {
                    Ok(())
                } else {
                    Err(error)
                }
            }
        }
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

enum Input {
    Start([u8; START_FRAME_LEN]),
    Event(ControllerEvent),
}

fn read_controller(tx: mpsc::Sender<Input>) {
    let mut input = io::stdin().lock();
    let mut start = [0; START_FRAME_LEN];
    if input.read_exact(&mut start).is_err() || tx.send(Input::Start(start)).is_err() {
        return;
    }
    let mut stop = [0; STOP_FRAME_LEN];
    let event = match input.read_exact(&mut stop[..1]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => ControllerEvent::ControllerLost,
        Err(_) => ControllerEvent::ProtocolFault,
        Ok(()) => match input.read_exact(&mut stop[1..]) {
            Ok(()) => ControllerEvent::Stop(stop),
            Err(_) => ControllerEvent::ProtocolFault,
        },
    };
    let _ = tx.send(Input::Event(event));
}

fn emit(status: &str) {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "\nAFG1 {status}");
    let _ = output.flush();
}

fn supervise() -> i32 {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || read_controller(tx));
    let frame = match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Input::Start(frame)) => frame,
        _ => {
            emit("REFUSED NO_WORKER");
            return 2;
        }
    };
    let session = match GuardBudget::decode(&frame, CEILING).and_then(|b| b.begin(Instant::now())) {
        Ok(session) => session,
        Err(_) => {
            emit("REFUSED NO_WORKER");
            return 2;
        }
    };
    if !matches!(rx.try_recv(), Err(TryRecvError::Empty))
        || session.stop_reason(Instant::now(), None).is_some()
    {
        emit("REFUSED NO_WORKER");
        return 2;
    }
    let mut worker = match role_command("worker")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => OwnedChild(child),
        Err(_) => {
            emit("SPAWN_FAILED NO_WORKER");
            return 2;
        }
    };
    emit("READY");
    let reason = loop {
        if let Some(reason) = session.stop_reason(Instant::now(), None) {
            break reason_label(reason);
        }
        match worker.0.try_wait() {
            Ok(Some(_)) => break "WORKER_EXITED",
            Ok(None) => {}
            Err(_) => break "OWNERSHIP_FAULT",
        }
        let event = match rx.recv_timeout(session.remaining(Instant::now()).min(POLL)) {
            Ok(Input::Event(event)) => Some(event),
            Ok(Input::Start(_)) => Some(ControllerEvent::ProtocolFault),
            Err(RecvTimeoutError::Disconnected) => Some(ControllerEvent::ControllerLost),
            Err(RecvTimeoutError::Timeout) => None,
        };
        if let Some(reason) = session.stop_reason(Instant::now(), event) {
            break reason_label(reason);
        }
    };
    if worker.terminate().is_err() {
        emit("CLEANUP_UNVERIFIED");
        return 3;
    }
    emit(&format!("{reason} REAPED"));
    0
}

fn reason_label(reason: StopReason) -> &'static str {
    match reason {
        StopReason::Cancelled => "CANCELLED",
        StopReason::ControllerLost => "CONTROLLER_LOST",
        StopReason::Deadline => "DEADLINE",
        StopReason::ProtocolFault => "PROTOCOL_FAULT",
    }
}

fn controller() -> i32 {
    let mut supervisor = OwnedChild(role_command("supervisor")
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::null())
        .spawn().unwrap());
    supervisor.0.stdin.as_mut().unwrap().write_all(&start_frame(8000)).unwrap();
    // The test kills this process while its independent supervisor remains
    // alive. Only this process holds the controller end of the private pipe.
    thread::sleep(Duration::from_secs(10));
    drop(supervisor.0.stdin.take());
    supervisor.0.wait().unwrap().code().unwrap_or(3)
}

#[test]
fn fixture_process_entry() {
    // Normally this test does nothing. Only explicit invocations of this test
    // executable enter these fixed fixture roles.
    if let Ok(role) = std::env::var("AUTOFERENCE_TEST_GUARD_ROLE") {
        match role.as_str() {
            "worker" => {
                // A finite, idle leaf process; never run a real workload.
                thread::sleep(Duration::from_secs(12));
                process::exit(0);
            }
            "supervisor" => process::exit(supervise()),
            "controller" => process::exit(controller()),
            _ => process::exit(2),
        }
    }
}

fn spawn_observed(role: &str) -> (OwnedChild, Receiver<String>) {
    let mut child = OwnedChild(role_command(role)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn().unwrap());
    let output = child.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in io::BufReader::new(output).lines().map_while(Result::ok) {
            if let Some(status) = line.strip_prefix("AFG1 ") {
                if tx.send(status.to_owned()).is_err() {
                    break;
                }
            }
        }
    });
    (child, rx)
}

fn expect_status(rx: &Receiver<String>, expected: &str) {
    assert_eq!(rx.recv_timeout(TEST_TIMEOUT).unwrap(), expected);
}

fn wait_exit(child: &mut OwnedChild, expected: i32) {
    let deadline = Instant::now() + TEST_TIMEOUT;
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert_eq!(status.code(), Some(expected));
            return;
        }
        assert!(Instant::now() < deadline, "fixture did not exit");
        thread::sleep(POLL);
    }
}

fn start_guard(millis: u64) -> (OwnedChild, Receiver<String>) {
    let (mut child, rx) = spawn_observed("supervisor");
    child.0.stdin.as_mut().unwrap().write_all(&start_frame(millis)).unwrap();
    expect_status(&rx, "READY");
    (child, rx)
}

#[test]
fn cancellation_reaps_only_owned_worker() {
    let mut unrelated = OwnedChild(role_command("worker")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().unwrap());
    let (mut guard, rx) = start_guard(8000);
    guard.0.stdin.as_mut().unwrap().write_all(&token().stop_frame()).unwrap();
    expect_status(&rx, "CANCELLED REAPED");
    wait_exit(&mut guard, 0);
    assert!(unrelated.0.try_wait().unwrap().is_none());
    unrelated.terminate().unwrap();
}

#[test]
fn abrupt_controller_death_reaps_owned_worker() {
    let (mut parent, rx) = spawn_observed("controller");
    expect_status(&rx, "READY");
    parent.terminate().unwrap();
    expect_status(&rx, "CONTROLLER_LOST REAPED");
}

#[test]
fn monotonic_deadline_reaps_worker_with_controller_still_alive() {
    let (mut guard, rx) = start_guard(1500);
    expect_status(&rx, "DEADLINE REAPED");
    wait_exit(&mut guard, 0);
}

#[test]
fn wrong_token_and_truncated_stop_fail_closed() {
    for truncated in [false, true] {
        let (mut guard, rx) = start_guard(8000);
        let frame = StopToken::from_bytes([9; 32]).unwrap().stop_frame();
        if truncated {
            guard.0.stdin.as_mut().unwrap().write_all(&frame[..8]).unwrap();
            drop(guard.0.stdin.take());
        } else {
            guard.0.stdin.as_mut().unwrap().write_all(&frame).unwrap();
        }
        expect_status(&rx, "PROTOCOL_FAULT REAPED");
        wait_exit(&mut guard, 0);
    }
}

#[test]
fn invalid_budget_never_starts_worker() {
    let (mut guard, rx) = spawn_observed("supervisor");
    let mut frame = start_frame(1000);
    frame[4..12].copy_from_slice(&0u64.to_be_bytes());
    guard.0.stdin.as_mut().unwrap().write_all(&frame).unwrap();
    expect_status(&rx, "REFUSED NO_WORKER");
    wait_exit(&mut guard, 2);
}
