use autoference_core::participation::Disclosure;
use autoference_storage::collective_outbox::{
    FixtureOutbox, OutboxError, OutboxState, ReceiptEffect,
};
use std::path::{Path, PathBuf};

struct Fixture {
    directory: PathBuf,
    path: PathBuf,
    disclosure: Disclosure,
    response: Vec<u8>,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "autoference-outbox-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("outbox.sqlite3");
        let disclosure = Disclosure::new(1, 1, [1; 32], [0xaa; 32]).unwrap();
        let response = format!(
            r#"{{"receipt":"{}","eligibility":"fixture","production_eligible":false,"wake":false}}"#,
            "a".repeat(64)
        ).into_bytes();
        Self {
            directory,
            path,
            disclosure,
            response,
        }
    }

    fn session(&self) -> FixtureOutbox {
        FixtureOutbox::new(self.path.clone(), self.disclosure)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn retry_requires_fresh_acknowledgement_and_exclusive_unexpired_claim() {
    let fixture = Fixture::new("retry");
    let mut first = fixture.session();
    assert_eq!(first.state(), Ok(OutboxState::Empty));
    assert!(!fixture.path.exists());
    assert_eq!(first.enqueue(1), Err(OutboxError::Refused));
    first.acknowledge_fixture(1).unwrap();
    assert_eq!(first.enqueue(1), Ok(OutboxState::Pending));
    assert_eq!(first.enqueue(1), Ok(OutboxState::Pending));
    assert_eq!(first.claim(1), Ok(()));
    assert_eq!(first.claim(1), Err(OutboxError::Refused));

    let mut second = fixture.session();
    assert_eq!(second.state(), Ok(OutboxState::Claimed));
    assert_eq!(second.claim(9), Err(OutboxError::Refused));
    second.acknowledge_fixture(9).unwrap();
    assert_eq!(second.claim(10), Err(OutboxError::Refused));
    assert_eq!(second.claim(11), Ok(()));
    assert_eq!(
        first.reconcile_submit(10, &fixture.response),
        Err(OutboxError::Refused)
    );
    assert_eq!(
        second.reconcile_submit(11, &vec![b' '; 513]),
        Err(OutboxError::InvalidReceipt)
    );
    let wrong =
        String::from_utf8_lossy(&fixture.response).replace(&"a".repeat(64), &"b".repeat(64));
    assert_eq!(
        second.reconcile_submit(11, wrong.as_bytes()),
        Err(OutboxError::InvalidReceipt)
    );
    assert_eq!(
        second.reconcile_lookup(11, br#"{"receipt":null}"#),
        Ok(ReceiptEffect::Missing)
    );
    assert_eq!(second.state(), Ok(OutboxState::Claimed));
    assert_eq!(
        second.reconcile_submit(11, &fixture.response),
        Ok(ReceiptEffect::Recorded)
    );
    assert_eq!(
        second.reconcile_submit(11, &fixture.response),
        Ok(ReceiptEffect::Duplicate)
    );

    let mut third = fixture.session();
    assert_eq!(third.state(), Ok(OutboxState::Received));
    assert_eq!(
        third.reconcile_submit(12, &fixture.response),
        Err(OutboxError::Refused)
    );
    third.acknowledge_fixture(12).unwrap();
    assert_eq!(
        third.reconcile_submit(12, &fixture.response),
        Ok(ReceiptEffect::Duplicate)
    );
    assert_eq!(third.enqueue(12), Ok(OutboxState::Received));
    assert_eq!(third.claim(12), Err(OutboxError::Refused));
}

#[test]
fn persists_withdrawal_and_refuses_a_late_matching_receipt_from_another_session() {
    let fixture = Fixture::new("withdrawal");
    let incumbent = fixture.directory.join("incumbent.sqlite3");
    std::fs::write(&incumbent, b"local fixture incumbent").unwrap();
    let mut holder = fixture.session();
    holder.acknowledge_fixture(1).unwrap();
    holder.enqueue(1).unwrap();
    holder.claim(1).unwrap();
    let mut other = fixture.session();
    other.withdraw().unwrap();
    other.withdraw().unwrap();
    assert_eq!(
        holder.reconcile_submit(2, &fixture.response),
        Err(OutboxError::Refused)
    );
    assert_eq!(holder.enqueue(2), Err(OutboxError::Refused));

    let mut reopened = fixture.session();
    assert_eq!(reopened.state(), Ok(OutboxState::Withdrawn));
    assert_eq!(reopened.acknowledge_fixture(3), Err(OutboxError::Refused));
    assert_eq!(reopened.claim(3), Err(OutboxError::Refused));
    let conn = rusqlite::Connection::open(&fixture.path).unwrap();
    let cleared: (bool, bool) = conn
        .query_row(
            "SELECT binding IS NULL, lease_until IS NULL FROM outbox",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(cleared, (true, true));
    assert_eq!(
        std::fs::read(incumbent).unwrap(),
        b"local fixture incumbent"
    );
}

#[test]
fn expires_claim_and_grant_and_refuses_a_different_disclosure() {
    let fixture = Fixture::new("binding");
    let mut holder = fixture.session();
    holder.acknowledge_fixture(1).unwrap();
    holder.enqueue(1).unwrap();
    holder.claim(1).unwrap();
    assert_eq!(
        holder.reconcile_submit(11, &fixture.response),
        Err(OutboxError::Refused)
    );

    let mut other = FixtureOutbox::new(
        fixture.path.clone(),
        Disclosure::new(2, 1, [1; 32], [0xaa; 32]).unwrap(),
    );
    assert_eq!(other.state(), Err(OutboxError::Refused));
    assert_eq!(other.acknowledge_fixture(20), Err(OutboxError::Refused));
    assert_eq!(holder.claim(61), Err(OutboxError::Refused));
    holder.acknowledge_fixture(62).unwrap();
    holder.claim(62).unwrap();
    assert_eq!(
        holder.reconcile_submit(63, &fixture.response),
        Ok(ReceiptEffect::Recorded)
    );
}

#[test]
fn preserves_foreign_database() {
    let fixture = Fixture::new("foreign");
    let conn = rusqlite::Connection::open(&fixture.path).unwrap();
    conn.execute_batch(
        "CREATE TABLE unrelated (value TEXT); INSERT INTO unrelated VALUES ('kept');",
    )
    .unwrap();
    drop(conn);
    let before = std::fs::read(&fixture.path).unwrap();
    let mut outbox = fixture.session();
    assert_eq!(outbox.withdraw(), Err(OutboxError::Unavailable));
    assert_eq!(std::fs::read(&fixture.path).unwrap(), before);
}

// Invoked as an isolated child of the crash recovery test. It exits without
// destructors, leaving the pager to recover an uncommitted receipt update.
#[test]
#[ignore = "spawned by the parent crash recovery test"]
fn outbox_child_interrupted_receipt() {
    let path = std::env::var_os("AUTOFERENCE_TEST_OUTBOX_CRASH_PATH").unwrap();
    let conn = rusqlite::Connection::open(Path::new(&path)).unwrap();
    conn.execute_batch(
        "PRAGMA synchronous=FULL; BEGIN IMMEDIATE;
        UPDATE outbox SET state='received', lease_until=NULL;",
    )
    .unwrap();
    conn.cache_flush().unwrap();
    std::process::exit(83);
}

#[test]
fn interrupted_receipt_write_rolls_back_after_process_death() {
    let fixture = Fixture::new("crash");
    let mut first = fixture.session();
    first.acknowledge_fixture(1).unwrap();
    first.enqueue(1).unwrap();
    first.claim(1).unwrap();
    drop(first);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "outbox_child_interrupted_receipt", "--ignored"])
        .env("AUTOFERENCE_TEST_OUTBOX_CRASH_PATH", &fixture.path)
        .status()
        .unwrap();
    assert_eq!(child.code(), Some(83));
    assert!(fixture.directory.join("outbox.sqlite3-journal").is_file());
    let mut recovered = fixture.session();
    assert_eq!(recovered.state(), Ok(OutboxState::Claimed));
    recovered.acknowledge_fixture(11).unwrap();
    recovered.claim(11).unwrap();
    assert_eq!(
        recovered.reconcile_submit(11, &fixture.response),
        Ok(ReceiptEffect::Recorded)
    );
}

#[test]
#[cfg(unix)]
fn resolves_app_directory_alias_but_refuses_a_database_symlink() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new("alias");
    let owned = fixture.directory.join("owned");
    let alias = fixture.directory.join("alias");
    std::fs::create_dir(&owned).unwrap();
    symlink(&owned, &alias).unwrap();

    let mut outbox = FixtureOutbox::new(alias.join("outbox.sqlite3"), fixture.disclosure);
    outbox.acknowledge_fixture(1).unwrap();
    assert_eq!(outbox.enqueue(1), Ok(OutboxState::Pending));
    assert!(owned.join("outbox.sqlite3").is_file());

    let unrelated = fixture.directory.join("unrelated");
    std::fs::write(&unrelated, b"preserve").unwrap();
    symlink(&unrelated, owned.join("another.sqlite3")).unwrap();
    let mut alternate = FixtureOutbox::new(alias.join("another.sqlite3"), fixture.disclosure);
    assert_eq!(alternate.withdraw(), Err(OutboxError::Unavailable));
    assert_eq!(std::fs::read(unrelated).unwrap(), b"preserve");
}

#[test]
fn failed_durable_withdrawal_keeps_session_closed_and_can_be_retried() {
    let fixture = Fixture::new("withdrawal-retry");
    let mut session = fixture.session();
    session.acknowledge_fixture(1).unwrap();
    session.enqueue(1).unwrap();
    session.claim(1).unwrap();

    let lock = rusqlite::Connection::open(&fixture.path).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert_eq!(session.withdraw(), Err(OutboxError::Unavailable));
    lock.execute_batch("ROLLBACK").unwrap();
    assert_eq!(session.state(), Ok(OutboxState::Claimed));
    assert_eq!(session.acknowledge_fixture(2), Err(OutboxError::Refused));
    assert_eq!(
        session.reconcile_submit(2, &fixture.response),
        Err(OutboxError::Refused)
    );
    session.withdraw().unwrap();
    assert_eq!(fixture.session().state(), Ok(OutboxState::Withdrawn));
}
