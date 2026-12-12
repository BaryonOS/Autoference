//! Kill only the disposable test owner of a synthetic intent. No workload.
#![forbid(unsafe_code)]
use autoference_core::{
    task_controller::{BackendEvent, ControllerError, JobKind, TaskController},
    ResourceAdmission,
};
use autoference_storage::runtime_journal::{
    JobError, JobStart, JournalError, RecoveryStatus, RestartDisposition, RuntimeJournal,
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
