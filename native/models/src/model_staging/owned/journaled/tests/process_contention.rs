//! Test-only actual process contention for one disposable journaled stage.
//! No external files, privileged operations or physical failure claims.
use super::*;
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Child,Command,ExitStatus,Stdio};
use std::time::Duration;

const CHILD_ROOT:&str="AUTOFERENCE_TEST_QUARANTINE_LOCK_CHILD";
const READY:&str="fixture-lock-ready";
const RELEASE:&str="fixture-lock-release";
const CHILD_EXIT:i32=74;

fn marker(path:&Path) {
    fs::OpenOptions::new().create_new(true).write(true).mode(0o600)
        .open(path).unwrap().sync_all().unwrap();
}

/// Only the exact child spawned by this test is terminated on a failure.
/// Reap on every path, including a parent assertion panic.
struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(),Ok(Some(_))) {let _=self.0.kill();}
        let _=self.0.wait();
    }
}
impl OwnedChild {
    fn wait_until(&mut self,until:Instant)->ExitStatus {
        loop {
            if let Some(status)=self.0.try_wait().unwrap() {return status;}
            assert!(Instant::now()<until,"owned lock fixture exceeded deadline");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
#[ignore = "child of actual_process_contention_preserves_journal_and_releases_lock"]
fn hold_lock_child() {
    let _serial = serial_fixture();
    let path=std::env::var_os(CHILD_ROOT).expect("parent-created fixture");
    let path=Path::new(&path);
    // The test runner's temporary fixture, never a user-selected model root.
    assert_eq!(path.file_name().and_then(|n|n.to_str()),Some("quarantine"));
    assert!(path.parent().and_then(Path::file_name).and_then(|n|n.to_str())
        .is_some_and(|n|n.starts_with("autoference-owned-stage-")));
    let q=JournaledQuarantine::from_trusted_directory(path).unwrap();
    let cancel=AtomicBool::new(false);
    let held=q.resume(ticket(),deadline(),&cancel).unwrap();
    assert_eq!(held.offset(),3);
    marker(&path.join(READY));
    let until=Instant::now()+Duration::from_secs(20);
    while !path.join(RELEASE).exists() {
        assert!(Instant::now()<until,"owned lock child exceeded deadline");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Use the live lock after the release signal to make its lifetime
    // explicit. Exit skips Rust drops, but the OS must release the handle.
    assert_eq!(held.offset(),3);
    std::process::exit(CHILD_EXIT);
}

#[test]
fn actual_process_contention_preserves_journal_and_releases_lock() {
    let _serial = serial_fixture();
    let fixture=Fixture::new();
    let q=JournaledQuarantine::from_trusted_directory(&fixture.root).unwrap();
    let cancel=AtomicBool::new(false);
    let first=q.begin(ticket(),deadline(),&cancel).unwrap();
    assert!(first.stage_with_interval(&mut Cursor::new(b"abc"),deadline(),&cancel,
        |_,_|{},2).is_err());
    let before=entry(&q);
    assert_eq!(before.checkpoint.offset,3);
    let path=fixture.root.join(leaf(&ticket()));
    assert_eq!(fs::read(&path).unwrap(),b"abc");
    let mut child=OwnedChild(Command::new(std::env::current_exe().unwrap())
        .args(["--exact","model_staging::owned::journaled::tests::process_contention::hold_lock_child",
            "--ignored","--nocapture"])
        .env(CHILD_ROOT,&fixture.root).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let until=Instant::now()+Duration::from_secs(12);
    while !fixture.root.join(READY).exists() {
        assert!(child.0.try_wait().unwrap().is_none(),"child exited before holding lock");
        assert!(Instant::now()<until,"child failed to acquire lock before deadline");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(child.0.try_wait().unwrap().is_none());
    let held=entry(&q);
    assert_eq!(held.checkpoint,before.checkpoint);
    assert_ne!(held,before,"resume must acquire a new journal generation");
    // All competing entry points must acquire the physical lock first.
    assert!(matches!(q.resume(ticket(),deadline(),&cancel),
        Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
    assert!(matches!(q.recover_complete(ticket(),deadline(),&cancel),
        Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
    assert!(matches!(q.prepare_pending_tail(ticket(),deadline(),&cancel),
        Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
    assert_eq!(entry(&q),held);
    assert_eq!(fs::read(&path).unwrap(),b"abc");
    marker(&fixture.root.join(RELEASE));
    let status=child.wait_until(Instant::now()+Duration::from_secs(12));
    assert_eq!(status.code(),Some(CHILD_EXIT));
    let resumed=q.resume(ticket(),deadline(),&cancel).unwrap();
    assert_eq!(resumed.offset(),3);
    let verified=resumed.stage(&mut Cursor::new(b"def"),deadline(),&cancel,|_,_|{}).unwrap();
    assert_eq!(verified.spec().expected_sha256,sha(b"abcdef"));
    assert_eq!(entry(&q).state,State::VerifiedBytes);
    assert_eq!(fs::read(&path).unwrap(),b"abcdef");
}
