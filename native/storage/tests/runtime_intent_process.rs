//! Disposable test owners and direct children only. No runtime or model.
#![forbid(unsafe_code)]
use autoference_core::{
    task_controller::{BackendEvent, ControllerError, JobKind, JobPhase, Outcome, TaskController},
    ResourceAdmission,
};
use autoference_storage::runtime_journal::{
    CleanupObservation, JobError, JobStart, JournalError, RecoveryStatus, RestartDisposition,
    RuntimeJournal,
};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DATABASE: &str = "intent.sqlite";
const TIMEOUT: Duration = Duration::from_secs(15);

struct RestartDirectory(PathBuf);

impl RestartDirectory {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "autoference-restart-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for RestartDirectory {
    fn drop(&mut self) {
        // Only this disposable test directory, also during assertion failure.
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn temporary_intent_is_removed_on_unwind() {
    let fixture = RestartDirectory::new();
    let dir = fixture.0.clone();
    fs::File::create_new(dir.join(DATABASE)).unwrap();
    let failed = std::panic::catch_unwind(move || {
        let _owned = fixture;
        panic!("synthetic early exit");
    });
    assert!(failed.is_err());
    assert!(!dir.try_exists().unwrap());
}

fn reopen(path: &Path) -> RuntimeJournal {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    RuntimeJournal::open_existing(Connection::open_with_flags(path, flags).unwrap()).unwrap()
}

fn start<'a>(
    journal: &'a mut RuntimeJournal,
    controller: &'a TaskController,
) -> autoference_storage::runtime_journal::ControlledJob<'a> {
    journal
        .begin_job(
            controller,
            JobStart::New(JobKind::LocalInference, 1),
            ResourceAdmission::Admitted,
            true,
            [3; 32],
        )
        .unwrap()
}

fn worker() -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "owned_child_teardown_keeps_the_slot_and_never_uses_sqlite_to_stop",
        ])
        .env("AUTOFERENCE_TEST_DIRECT_WORKER", "wait")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn owned_child_teardown_keeps_the_slot_and_never_uses_sqlite_to_stop() {
    if std::env::var("AUTOFERENCE_TEST_DIRECT_WORKER").as_deref() == Ok("wait") {
        return thread::sleep(TIMEOUT * 2);
    }
    let fixture = RestartDirectory::new();
    let db = fixture.0.canonicalize().unwrap().join(DATABASE);
    let mut journal = RuntimeJournal::initialize_new(Connection::open(&db).unwrap(), true).unwrap();
    let controller = TaskController::default();
    let mut job = start(&mut journal, &controller);
    let mut owned = worker();
    let mut output = owned.stdout.take().unwrap();
    let (closed, observed) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        let _ = closed.send(std::io::copy(&mut output, &mut std::io::sink()).is_ok());
    });
    job.retain_child(owned).unwrap();
    assert_eq!(
        job.report(BackendEvent::RunningObserved),
        Err(JobError::Controller(ControllerError::InvalidTransition))
    );
    #[cfg(target_os = "linux")]
    {
        let budget = autoference_core::supervision::linux_limits::CgroupBudget::new(
            1 << 30,
            50_000,
            100_000,
            8,
            &[0],
            &[1],
        )
        .unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let end = Instant::now() + TIMEOUT;
        let invalid = Err(JobError::Controller(ControllerError::InvalidTransition));
        assert_eq!(
            job.prepare_linux_scope(
                fs::File::open(&fixture.0).unwrap(),
                true,
                &budget,
                end,
                end + TIMEOUT,
                &cancel
            ),
            invalid
        );
        assert_eq!(job.report_linux_running(end, &cancel).map(drop), invalid);
        assert_eq!(job.attach_linux_child(end, &cancel), invalid);
    }
    struct Other(std::process::Child);
    impl Drop for Other {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut other = Other(job.retain_child(worker()).unwrap_err());
    let locked = Connection::open(&db).unwrap();
    locked.execute_batch("BEGIN IMMEDIATE").unwrap();
    controller.cancel(job.id()).unwrap();
    let result = job.stop_child(Instant::now() + TIMEOUT);
    assert!(other.0.try_wait().unwrap().is_none());
    drop(other);
    assert_eq!(result, Ok(()));
    assert!(observed.recv_timeout(TIMEOUT).unwrap());
    reader.join().unwrap();
    assert_eq!(
        controller.reserve_inspection().err(),
        Some(ControllerError::Busy)
    );
    locked.execute_batch("ROLLBACK").unwrap();
    job.finish(CleanupObservation::Confirmed).unwrap();
    assert_eq!(
        journal.restart_disposition(),
        RestartDisposition::FreshAdmissionOnly
    );
    assert_eq!(
        controller.snapshot().unwrap().last_terminal.unwrap().phase,
        JobPhase::Terminal(Outcome::Cancelled)
    );
}

#[test]
fn emergency_stop_without_prior_cancel_records_failure() {
    let fixture = RestartDirectory::new();
    let db = fixture.0.canonicalize().unwrap().join(DATABASE);
    let mut journal = RuntimeJournal::initialize_new(Connection::open(&db).unwrap(), true).unwrap();
    let controller = TaskController::default();
    let mut job = start(&mut journal, &controller);
    job.retain_child(worker()).unwrap();
    job.stop_child(Instant::now() + TIMEOUT).unwrap();
    job.finish(CleanupObservation::Confirmed).unwrap();
    assert_eq!(
        controller.snapshot().unwrap().last_terminal.unwrap().phase,
        JobPhase::Terminal(Outcome::Failed)
    );
}

#[test]
fn premature_confirmation_cannot_release_an_owned_child() {
    let fixture = RestartDirectory::new();
    let db = fixture.0.canonicalize().unwrap().join(DATABASE);
    let mut journal = RuntimeJournal::initialize_new(Connection::open(&db).unwrap(), true).unwrap();
    let controller = TaskController::default();
    let mut job = start(&mut journal, &controller);
    controller.cancel(job.id()).unwrap();
    // The child's handoff raced with cancellation. It still needs cleanup.
    job.retain_child(worker()).unwrap();
    assert_eq!(
        job.finish(CleanupObservation::Confirmed),
        Err(JobError::Controller(ControllerError::InvalidTransition))
    );
    assert_eq!(journal.restart_disposition(), RestartDisposition::Blocked);
    assert_eq!(
        controller.reserve_inspection().err(),
        Some(ControllerError::RecoveryRequired)
    );
}

#[test]
fn expired_cleanup_cannot_be_retried_into_success() {
    let fixture = RestartDirectory::new();
    let db = fixture.0.canonicalize().unwrap().join(DATABASE);
    let mut journal = RuntimeJournal::initialize_new(Connection::open(&db).unwrap(), true).unwrap();
    let controller = TaskController::default();
    let mut job = start(&mut journal, &controller);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert!(child.wait().unwrap().success());
    job.retain_child(child).unwrap();
    assert_eq!(
        job.stop_child(Instant::now()),
        Err(JobError::ChildUnconfirmed)
    );
    assert_eq!(
        job.stop_child(Instant::now()),
        Err(JobError::ChildUnconfirmedReport(
            ControllerError::RecoveryRequired
        ))
    );
    job.stop_child(Instant::now() + TIMEOUT).unwrap();
    assert_eq!(job.phase(), Ok(JobPhase::RecoveryRequired));
    assert!(job.finish(CleanupObservation::Confirmed).is_err());
    assert_eq!(journal.restart_disposition(), RestartDisposition::Blocked);
}

fn intent_writer_process() {
    let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(
        cwd.parent().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    assert!(cwd
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("autoference-restart-"));
    let db = cwd.join(DATABASE);
    drop(fs::File::create_new(&db).unwrap());
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let conn = Connection::open_with_flags(db, flags).unwrap();
    let mut journal = RuntimeJournal::initialize_new(conn, true).unwrap();
    let controller = TaskController::default();
    let mut job = journal
        .begin_job(
            &controller,
            JobStart::New(JobKind::InferenceBenchmark, 1),
            ResourceAdmission::Admitted,
            true,
            [1; 32],
        )
        .unwrap();
    job.report(BackendEvent::RunningObserved).unwrap();
    job.report(BackendEvent::WorkComplete).unwrap();
    println!("\nAWAITING_CLEANUP");
    std::io::stdout().flush().unwrap();
    thread::sleep(TIMEOUT * 2);
    drop(job);
}

#[test]
fn abrupt_exit_before_verified_cleanup_blocks_fresh_controller() {
    if std::env::var("AUTOFERENCE_TEST_INTENT_WRITER").as_deref() == Ok("active") {
        return intent_writer_process();
    }
    let fixture = RestartDirectory::new();
    let dir = fixture.0.canonicalize().unwrap();
    let db = dir.join(DATABASE);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .current_dir(&dir)
        .args([
            "--exact",
            "abrupt_exit_before_verified_cleanup_blocks_fresh_controller",
            "--nocapture",
        ])
        .env("AUTOFERENCE_TEST_INTENT_WRITER", "active")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        if BufReader::new(output)
            .lines()
            .map_while(Result::ok)
            .any(|line| line == "AWAITING_CLEANUP")
        {
            let _ = tx.send(());
        }
    });
    let ready = rx.recv_timeout(TIMEOUT);
    let interrupted = child.kill();
    let end = Instant::now() + TIMEOUT;
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "unconfirmed test owner termination");
        thread::sleep(Duration::from_millis(10));
    }
    reader.join().unwrap();
    ready.unwrap();
    interrupted.unwrap();
    assert!(!child.try_wait().unwrap().unwrap().success());
    {
        let mut journal = reopen(&db);
        assert_eq!(journal.restart_disposition(), RestartDisposition::Blocked);
        let fresh = TaskController::default();
        let result = journal.begin_job(
            &fresh,
            JobStart::New(JobKind::LocalInference, 1),
            ResourceAdmission::Admitted,
            true,
            [2; 32],
        );
        assert_eq!(
            result.err(),
            Some(JobError::Journal(JournalError::Conflict))
        );
        assert_eq!(
            fresh.reserve_inspection().err(),
            Some(ControllerError::RecoveryRequired)
        );
        assert_eq!(
            journal.status(),
            Ok(RecoveryStatus::RecoveryRequired { generation: 1 })
        );
    }
    drop(fixture);
    assert!(!dir.try_exists().unwrap());
}

/// Launcher and runtime roles for the gate test. The runtime role only ever
/// runs if a start frame was released; it then leaves a marker.
#[cfg(target_os = "linux")]
#[test]
fn gate_fixture_entry() {
    use autoference_core::supervision::launch::{run_launcher, RUNTIME_ARG0};
    let mut args = std::env::args();
    if args.next().as_deref() == Some(RUNTIME_ARG0) {
        fs::write(args.next_back().unwrap(), b"ran").unwrap();
        std::process::exit(0);
    }
    if let Some(marker) = std::env::var_os("AUTOFERENCE_TEST_GATE_MARKER") {
        let args = [std::ffi::OsString::from("--exact"), "gate_fixture_entry".into(), marker];
        std::process::exit(run_launcher(args, TIMEOUT));
    }
}

/// Retain a gated launcher, refuse its attachment and release, and check the
/// gate closed: the launcher exits on EOF without running the runtime.
#[cfg(target_os = "linux")]
fn refuse_gated_launch(
    cancelled: bool,
    deadline: Instant,
) -> (Result<autoference_core::supervision::linux_limits::Placement, JobError>, Result<JobPhase, JobError>) {
    use autoference_core::supervision::{launch::gate, GuardBudget, StopToken};
    let fixture = RestartDirectory::new();
    let db = fixture.0.canonicalize().unwrap().join(DATABASE);
    let marker = fixture.0.join("runtime-ran");
    let mut journal = RuntimeJournal::initialize_new(Connection::open(&db).unwrap(), true).unwrap();
    let controller = TaskController::default();
    let mut job = start(&mut journal, &controller);
    let exe = std::env::current_exe().unwrap();
    let mut launcher = Command::new(&exe);
    launcher
        .args(["--exact", "gate_fixture_entry"])
        .env("AUTOFERENCE_TEST_GATE_MARKER", &marker)
        .stderr(Stdio::null());
    let child = gate(&mut launcher, fs::File::open(&exe).unwrap()).spawn().unwrap();
    let pid = child.id();
    job.retain_child(child).unwrap();
    let budget = GuardBudget::new(1000, StopToken::from_bytes([7; 32]).unwrap(), TIMEOUT).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(cancelled);
    let result = job.attach_and_release_linux(&budget, deadline, &cancel);
    let phase = job.phase();
    // The launcher must leave on its own (EOF on the closed gate), before any
    // stop from the job, and without running the runtime.
    let end = Instant::now() + TIMEOUT;
    let exited = || {
        fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|stat| stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z')))
    };
    while !exited() {
        assert!(Instant::now() < end, "launcher kept waiting on a closed gate");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!marker.exists(), "runtime ran without an attached, released gate");
    // proc(5) field 52 is the wait status: the launcher refused on EOF, not a crash.
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let status: i32 = stat.split_ascii_whitespace().next_back().unwrap().parse().unwrap();
    assert_eq!(status, autoference_core::supervision::launch::LAUNCH_REFUSED << 8);
    job.stop_child(Instant::now() + TIMEOUT).unwrap();
    (result, phase)
}

#[cfg(target_os = "linux")]
#[test]
fn refused_attachment_closes_the_gate_and_the_launcher_never_execs() {
    // No prepared leaf: attachment is refused, so no frame may be released.
    let (result, _) = refuse_gated_launch(false, Instant::now() + TIMEOUT);
    assert_eq!(result, Err(JobError::Controller(ControllerError::InvalidTransition)));
}

#[cfg(target_os = "linux")]
#[test]
fn cancelled_or_expired_release_closes_the_gate_and_drains_the_attempt() {
    use autoference_core::supervision::linux_limits::scope::ScopeReadError;
    use autoference_core::task_controller::DrainReason;
    // Shared by `attach_and_release_linux` and `CpuStart::retain_gated_child`.
    let (result, phase) = refuse_gated_launch(true, Instant::now() + TIMEOUT);
    assert_eq!(result, Err(JobError::Scope(ScopeReadError::Cancelled.into())));
    assert_eq!(phase, Ok(JobPhase::Draining(DrainReason::Cancel)));
    let (result, phase) = refuse_gated_launch(false, Instant::now());
    assert_eq!(result, Err(JobError::Scope(ScopeReadError::Deadline.into())));
    assert_eq!(phase, Ok(JobPhase::Draining(DrainReason::Fault)));
}
