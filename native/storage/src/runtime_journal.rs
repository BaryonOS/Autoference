//! R04.2: local-only recovery intent journal, separate from scientific and
//! model storage. A committed intent means an owned workload MAY exist.
//! Neither a journal record nor a clean status grants execution or cleanup.
//! Caller must provide the already opened, exclusive app-private database.
use autoference_core::task_controller::JobKind;
use rusqlite::{params, Connection, TransactionBehavior};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod controlled;
pub use controlled::{ControlledJob, JobError, JobStart};
#[cfg(target_os = "linux")]
pub use controlled::{CpuMonitorError, CpuRunError, CpuStart, CpuUpdate};

const APP_ID: i64 = 0x4155524a; // AURJ
const VERSION: i64 = 1;
const OPERATION_BUDGET: Duration = Duration::from_secs(2);
const SCHEMA: &str = "CREATE TABLE runtime_intent(
    slot INTEGER PRIMARY KEY CHECK(slot=1),
    generation INTEGER NOT NULL CHECK(generation>=0),
    kind INTEGER,
    attempt BLOB,
    CHECK((kind IS NULL AND attempt IS NULL) OR
          (kind IS NOT NULL AND kind IN (1,2,3) AND
           attempt IS NOT NULL AND length(attempt)=32 AND generation>0))
    ) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JournalError {
    NotAuthorized,
    InvalidAttempt,
    WrongSchema,
    InvalidRecord,
    Unavailable,
    Conflict,
    Exhausted,
}
impl From<rusqlite::Error> for JournalError {
    fn from(_: rusqlite::Error) -> Self { Self::Unavailable }
}

/// In-process correlation only. A durable per-attempt nonce is not a device
/// identifier, OS process identity, PID, stop token or authorization.
pub struct IntentTicket {
    generation: i64,
    attempt: [u8; 32],
    kind: JobKind,
    instance: Arc<()>,
}

impl IntentTicket {
    pub fn generation(&self) -> u64 { self.generation as u64 }
    pub fn kind(&self) -> JobKind { self.kind }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryStatus {
    Clean { generation: u64 },
    RecoveryRequired { generation: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestartDisposition {
    /// Fresh, independently authorized admission only; never auto-resume.
    FreshAdmissionOnly,
    Blocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CleanupObservation {
    Unknown,
    /// Trusted independent owner has verified that no owned workload/scope
    /// remains. This enum does not establish that fact by itself.
    Confirmed,
}

fn kind_code(kind: JobKind) -> i64 {
    match kind {
        JobKind::LocalInference => 1,
        JobKind::InferenceBenchmark => 2,
        JobKind::GeneratedExperiment => 3,
    }
}
fn decode_kind(code: i64) -> Result<JobKind, JournalError> {
    match code {
        1 => Ok(JobKind::LocalInference),
        2 => Ok(JobKind::InferenceBenchmark),
        3 => Ok(JobKind::GeneratedExperiment),
        _ => Err(JournalError::InvalidRecord),
    }
}

fn install_deadline(conn: &mut Connection, deadline: Instant) -> Result<(), JournalError> {
    conn.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
    Ok(())
}

fn configure(conn: &mut Connection) -> Result<(), JournalError> {
    conn.busy_timeout(Duration::from_millis(250))?;
    install_deadline(conn, Instant::now() + OPERATION_BUDGET)?;
    // This does not open or create a path. Reject memory/temp and attached
    // databases. The caller establishes exclusive private file ownership and
    // durable parent-directory creation before passing the connection.
    {
        let mut stmt = conn.prepare("PRAGMA database_list")?;
        let mut rows = stmt.query([])?;
        let first = rows.next()?.ok_or(JournalError::WrongSchema)?;
        let schema: String = first.get(1)?;
        let filename: String = first.get(2)?;
        if schema != "main" || filename.is_empty() || rows.next()?.is_some() {
            return Err(JournalError::WrongSchema);
        }
    }
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
    let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    let sync: i64 = conn.query_row("PRAGMA synchronous", [], |r| r.get(0))?;
    // Require the reviewed rollback-journal mode, not memory/off, or
    // silently change the mode of an unrelated database.
    if mode != "delete" || sync != 2 {
        return Err(JournalError::WrongSchema);
    }
    Ok(())
}

fn identity(conn: &Connection) -> Result<(i64, i64), JournalError> {
    Ok((
        conn.query_row("PRAGMA application_id", [], |r| r.get(0))?,
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))?,
    ))
}

fn check_schema(conn: &Connection) -> Result<(), JournalError> {
    if identity(conn)? != (APP_ID, VERSION) {
        return Err(JournalError::WrongSchema);
    }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
    if count != 1 { return Err(JournalError::WrongSchema); }
    let sql: String = conn.query_row(
        "SELECT sql FROM sqlite_schema WHERE name='runtime_intent' AND type='table' AND tbl_name='runtime_intent'",
        [], |r| r.get(0),
    ).map_err(|_| JournalError::WrongSchema)?;
    if sql != SCHEMA { return Err(JournalError::WrongSchema); }
    Ok(())
}

struct PendingRecord {
    generation: i64,
    attempt: [u8; 32],
    kind: JobKind,
}

enum Record {
    Clean(i64),
    Pending(PendingRecord),
}

fn read_record(conn: &Connection) -> Result<Record, JournalError> {
    // Limit rows and returned BLOB length even if a corrupted record bypassed
    // the constraints. Never expose raw database contents in errors.
    let mut stmt = conn.prepare(
        "SELECT slot,generation,kind,length(attempt),
            CASE WHEN length(attempt)=32 THEN attempt ELSE NULL END
         FROM runtime_intent LIMIT 2"
    )?;
    let mut rows = stmt.query([])?;
    let row = rows.next()?.ok_or(JournalError::InvalidRecord)?;
    let slot: i64 = row.get(0)?;
    let generation: i64 = row.get(1)?;
    let kind: Option<i64> = row.get(2)?;
    let length: Option<i64> = row.get(3)?;
    let attempt: Option<Vec<u8>> = row.get(4)?;
    if slot != 1 || generation < 0 || rows.next()?.is_some() {
        return Err(JournalError::InvalidRecord);
    }
    match (kind, length, attempt) {
        (None, None, None) => Ok(Record::Clean(generation)),
        (Some(kind), Some(32), Some(attempt)) if generation > 0 => {
            let attempt: [u8; 32] = attempt.try_into().map_err(|_| JournalError::InvalidRecord)?;
            if attempt == [0; 32] { return Err(JournalError::InvalidRecord); }
            Ok(Record::Pending(PendingRecord { generation, attempt, kind: decode_kind(kind)? }))
        }
        _ => Err(JournalError::InvalidRecord),
    }
}

pub struct RuntimeJournal {
    conn: Connection,
    instance: Arc<()>,
}

impl RuntimeJournal {
    /// Explicit, trusted first-use initialization only. Never call this to
    /// recover an absent/corrupted old journal. The native caller must have
    /// established a new private file and made its directory entry durable.
    /// No path acquisition, file creation or shared DB migration here.
    pub fn initialize_new(mut conn: Connection, affirmative_first_use: bool) -> Result<Self, JournalError> {
        if !affirmative_first_use { return Err(JournalError::NotAuthorized); }
        configure(&mut conn)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if identity(&tx)? != (0, 0) {
            return Err(JournalError::WrongSchema);
        }
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
        if count != 0 { return Err(JournalError::WrongSchema); }
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "application_id", APP_ID)?;
        tx.pragma_update(None, "user_version", VERSION)?;
        tx.execute("INSERT INTO runtime_intent(slot,generation,kind,attempt) VALUES(1,0,NULL,NULL)", [])?;
        check_schema(&tx)?;
        match read_record(&tx)? {
            Record::Clean(0) => {},
            _ => return Err(JournalError::InvalidRecord),
        }
        tx.commit()?;
        Ok(Self { conn, instance: Arc::new(()) })
    }

    /// The caller must open an existing private database without CREATE.
    /// No fallback to a new journal, even if the old one is unreadable.
    pub fn open_existing(mut conn: Connection) -> Result<Self, JournalError> {
        configure(&mut conn)?;
        let mut journal = Self { conn, instance: Arc::new(()) };
        journal.status()?;
        Ok(journal)
    }

    fn record(&mut self) -> Result<Record, JournalError> {
        install_deadline(&mut self.conn, Instant::now() + OPERATION_BUDGET)?;
        let tx = self.conn.unchecked_transaction()?;
        check_schema(&tx)?;
        let result = read_record(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn status(&mut self) -> Result<RecoveryStatus, JournalError> {
        Ok(match self.record()? {
            Record::Clean(generation) => RecoveryStatus::Clean { generation: generation as u64 },
            Record::Pending(ticket) => RecoveryStatus::RecoveryRequired { generation: ticket.generation as u64 },
        })
    }

    pub fn restart_disposition(&mut self) -> RestartDisposition {
        match self.status() {
            Ok(RecoveryStatus::Clean { .. }) => RestartDisposition::FreshAdmissionOnly,
            _ => RestartDisposition::Blocked,
        }
    }

    /// Commit a single dirty intent BEFORE any owned scope/process side effect.
    /// This does not authorize or start a workload. The caller must be the
    /// trusted native owner and must use fresh per-attempt local randomness.
    /// A dirty, malformed or unavailable journal refuses all new attempts.
    pub fn record_intent(
        &mut self, kind: JobKind, attempt: [u8; 32], affirmative: bool,
    ) -> Result<IntentTicket, JournalError> {
        if !affirmative { return Err(JournalError::NotAuthorized); }
        if attempt == [0; 32] { return Err(JournalError::InvalidAttempt); }
        install_deadline(&mut self.conn, Instant::now() + OPERATION_BUDGET)?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_schema(&tx)?;
        let Record::Clean(old) = read_record(&tx)? else { return Err(JournalError::Conflict); };
        let generation = old.checked_add(1).ok_or(JournalError::Exhausted)?;
        let changed = tx.execute(
            "UPDATE runtime_intent SET generation=?1,kind=?2,attempt=?3
             WHERE slot=1 AND generation=?4 AND kind IS NULL AND attempt IS NULL",
            params![generation, kind_code(kind), attempt.as_slice(), old],
        )?;
        if changed != 1 { return Err(JournalError::Conflict); }
        tx.commit()?;
        Ok(IntentTicket { generation, attempt, kind, instance: Arc::clone(&self.instance) })
    }

    /// Retrieve only a local correlation ticket for explicit trusted recovery.
    /// It does NOT identify a live worker or authorize signaling/reattachment.
    pub fn pending_for_recovery(&mut self, affirmative: bool) -> Result<Option<IntentTicket>, JournalError> {
        if !affirmative { return Err(JournalError::NotAuthorized); }
        Ok(match self.record()? {
            Record::Clean(_) => None,
            Record::Pending(record) => Some(IntentTicket {
                generation: record.generation, attempt: record.attempt, kind: record.kind,
                instance: Arc::clone(&self.instance),
            }),
        })
    }

    fn current_intent(&mut self, ticket: &IntentTicket) -> Result<rusqlite::Transaction<'_>, JournalError> {
        // Even a matching nonce and generation never cross journal instances.
        if !Arc::ptr_eq(&ticket.instance, &self.instance) {
            return Err(JournalError::Conflict);
        }
        install_deadline(&mut self.conn, Instant::now() + OPERATION_BUDGET)?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_schema(&tx)?;
        let Record::Pending(current) = read_record(&tx)? else { return Err(JournalError::Conflict); };
        if current.generation != ticket.generation || current.attempt != ticket.attempt || current.kind != ticket.kind {
            return Err(JournalError::Conflict);
        }
        Ok(tx)
    }

    /// Only clear the exact pending generation/attempt after separately
    /// verified cleanup. Unknown/failed cleanup remains dirty, even after
    /// restart; no resume, guessed PID, endpoint or process kill is implied.
    pub fn confirm_cleanup(
        &mut self, ticket: &IntentTicket, observed: CleanupObservation,
    ) -> Result<(), JournalError> {
        if observed != CleanupObservation::Confirmed {
            return Err(JournalError::NotAuthorized);
        }
        let tx = self.current_intent(ticket)?;
        let changed = tx.execute(
            "UPDATE runtime_intent SET kind=NULL,attempt=NULL
             WHERE slot=1 AND generation=?1 AND kind=?2 AND attempt=?3",
            params![ticket.generation, kind_code(ticket.kind), ticket.attempt.as_slice()],
        )?;
        if changed != 1 { return Err(JournalError::Conflict); }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::{
        task_controller::{BackendEvent, ControllerError, DrainReason, JobPhase, Outcome, TaskController},
        ResourceAdmission,
    };
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}, time::{SystemTime, UNIX_EPOCH}};
    use rusqlite::OpenFlags;
    static SEQ: AtomicU64 = AtomicU64::new(0);

    pub(super) struct Fixture(PathBuf);
    impl Fixture {
        pub(super) fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "autoference-runtime-intent-{}-{}-{}", std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            // Resolve the test-owned directory, as model_journal fixtures do.
            // macOS /var is a symlink; SQLite NOFOLLOW correctly rejects
            // that alias. Never disable NOFOLLOW to make a test pass.
            Self(fs::canonicalize(path).unwrap())
        }
        fn path(&self) -> PathBuf { self.0.join("intent.sqlite") }
        fn new_conn(&self) -> Connection { Connection::open(self.path()).unwrap() }
        fn existing_conn(&self) -> Connection {
            Connection::open_with_flags(self.path(), OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW).unwrap()
        }
        pub(super) fn init(&self) -> RuntimeJournal { RuntimeJournal::initialize_new(self.new_conn(), true).ok().unwrap() }
        fn reopen(&self) -> RuntimeJournal { RuntimeJournal::open_existing(self.existing_conn()).ok().unwrap() }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn controlled_pause_resume_and_cancel_bind_fresh_intent() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let mut job = journal.begin_job(&controller, JobStart::New(JobKind::InferenceBenchmark, 2),
            ResourceAdmission::Admitted, true, [1; 32]).unwrap();
        assert_eq!(job.phase(), Ok(JobPhase::Starting));
        assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::RecoveryRequired { generation: 1 }));
        job.report(BackendEvent::RunningObserved).unwrap();
        job.report(BackendEvent::Progress(1)).unwrap();
        let id = job.id();
        controller.pause(id).unwrap();
        assert_eq!(job.report(BackendEvent::CleanupObserved { confirmed: true }),
            Err(JobError::Controller(ControllerError::InvalidTransition)));
        assert_eq!(controller.reserve_inspection().err(), Some(ControllerError::Busy));
        assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
        job.finish(CleanupObservation::Confirmed).unwrap();
        assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::Clean { generation: 1 }));
        assert_eq!(journal.begin_job(&controller, JobStart::Resume(id),
            ResourceAdmission::Unknown, true, [2; 32]).err(), Some(JobError::Refused));
        let mut next = journal.begin_job(&controller, JobStart::Resume(id),
            ResourceAdmission::Admitted, true, [2; 32]).unwrap();
        assert_ne!(id, next.id());
        assert_eq!(controller.cancel(id), Err(ControllerError::StaleJob));
        controller.cancel(next.id()).unwrap();
        controller.cancel(next.id()).unwrap();
        assert_eq!(next.phase(), Ok(JobPhase::Draining(DrainReason::Cancel)));
        next.finish(CleanupObservation::Confirmed).unwrap();
        assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::Clean { generation: 2 }));
        assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(Outcome::Cancelled));
    }

    #[test]
    fn job_refusal_and_conflict_do_not_mutate_a_clean_journal() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let new = || JobStart::New(JobKind::LocalInference, 1);
        for (admission, approved) in [(ResourceAdmission::Unknown, true),
            (ResourceAdmission::Rejected, true), (ResourceAdmission::Admitted, false)] {
            assert_eq!(journal.begin_job(&controller, new(), admission, approved, [1; 32]).err(),
                Some(JobError::Refused));
        }
        assert_eq!(journal.begin_job(&controller, new(), ResourceAdmission::Admitted, true, [0; 32]).err(),
            Some(JobError::Journal(JournalError::InvalidAttempt)));
        let permit = controller.reserve_inspection().unwrap();
        assert_eq!(journal.begin_job(&controller, new(), ResourceAdmission::Admitted, true, [1; 32]).err(),
            Some(JobError::Controller(ControllerError::Busy)));
        assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::Clean { generation: 0 }));
        drop(permit);
        let mut job = journal.begin_job(&controller, new(), ResourceAdmission::Admitted, true, [1; 32]).unwrap();
        job.report(BackendEvent::RunningObserved).unwrap();
        job.report(BackendEvent::WorkComplete).unwrap();
        assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
        job.finish(CleanupObservation::Confirmed).unwrap();
        assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(Outcome::Completed));
        assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::FreshAdmissionOnly);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn refused_linux_scope_never_runs_or_clears_an_unconfirmed_attempt() {
        use autoference_core::supervision::linux_limits::{CgroupBudget, scope::prepare::SetupError};
        use std::sync::atomic::AtomicBool;
        let budget = CgroupBudget::new(1 << 30, 50_000, 100_000, 8, &[0], &[1]).unwrap();
        for case in ["declined", "cancelled", "timeout", "ordinary", "stale", "draining"] {
            let fixture = Fixture::new();
            let mut journal = fixture.init();
            let controller = TaskController::default();
            let mut job = journal.begin_job(&controller, JobStart::New(JobKind::InferenceBenchmark, 1),
                ResourceAdmission::Admitted, true, [1; 32]).unwrap();
            assert!(job.linux_scope().is_err());
            if case == "draining" { controller.cancel(job.id()).unwrap(); }
            if case == "stale" {
                let mut other = fixture.reopen();
                let old = other.pending_for_recovery(true).unwrap().unwrap();
                other.confirm_cleanup(&old, CleanupObservation::Confirmed).unwrap();
                other.record_intent(JobKind::LocalInference, [2; 32], true).unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            let cleanup = if case == "timeout" { deadline } else { deadline + Duration::from_secs(1) };
            let result = job.prepare_linux_scope(fs::File::open(&fixture.0).unwrap(),
                case != "declined", &budget, deadline, cleanup, &AtomicBool::new(case == "cancelled"));
            match case {
                "declined" => assert_eq!(result, Err(JobError::Scope(SetupError::NotAuthorized))),
                "timeout" => assert_eq!(result, Err(JobError::Scope(SetupError::InvalidDeadline))),
                "stale" => assert_eq!(result, Err(JobError::Journal(JournalError::Conflict))),
                "draining" => assert_eq!(result, Err(JobError::Controller(ControllerError::InvalidTransition))),
                _ => assert!(matches!(result, Err(JobError::Scope(_)))),
            }
            assert!(job.report(BackendEvent::RunningObserved).is_err());
            assert!(job.linux_scope().is_err());
            assert!(job.remove_empty_linux_scope(cleanup).is_err());
            assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
            assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
            if case == "stale" {
                assert!(job.finish(CleanupObservation::Confirmed).is_err());
                assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::RecoveryRequired { generation: 2 }));
            } else {
                assert!(matches!(job.phase(), Ok(JobPhase::Draining(_))));
                job.finish(CleanupObservation::Confirmed).unwrap();
                let expected = if matches!(case, "cancelled" | "draining") {
                    Outcome::Cancelled
                } else {
                    Outcome::Failed
                };
                assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase,
                    JobPhase::Terminal(expected));
                assert_eq!(journal.restart_disposition(), RestartDisposition::FreshAdmissionOnly);
            }
        }
    }

    #[test]
    fn replacement_blocks_stale_start_progress_and_completion_before_cleanup() {
        for event in [None, Some(BackendEvent::RunningObserved), Some(BackendEvent::Progress(1)),
                      Some(BackendEvent::WorkComplete)] {
            let fixture = Fixture::new();
            let mut journal = fixture.init();
            let controller = TaskController::default();
            let kind = JobKind::InferenceBenchmark;
            let mut job = journal.begin_job(&controller, JobStart::New(kind, 1),
                ResourceAdmission::Admitted, true, [1; 32]).unwrap();
            if matches!(event, Some(BackendEvent::Progress(_) | BackendEvent::WorkComplete)) {
                job.report(BackendEvent::RunningObserved).unwrap();
            }
            let mut recovery = fixture.reopen();
            let prior = recovery.pending_for_recovery(true).unwrap().unwrap();
            recovery.confirm_cleanup(&prior, CleanupObservation::Confirmed).unwrap();
            let replacement = recovery.record_intent(kind, [2; 32], true).unwrap();
            let result = match event {
                None => job.phase().map(|_| ()),
                Some(event) => job.report(event),
            };
            assert_eq!(result, Err(JobError::Journal(JournalError::Conflict)));
            assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::RecoveryRequired);
            assert!(job.finish(CleanupObservation::Confirmed).is_err());
            assert_eq!(recovery.status(), Ok(RecoveryStatus::RecoveryRequired {
                generation: replacement.generation(),
            }));
        }
    }

    #[test]
    fn fault_does_not_need_sql_but_a_busy_start_latches_recovery() {
        for event in [BackendEvent::Fault, BackendEvent::RunningObserved] {
            let fixture = Fixture::new();
            let mut journal = fixture.init();
            let controller = TaskController::default();
            let mut job = journal.begin_job(&controller, JobStart::New(JobKind::LocalInference, 1),
                ResourceAdmission::Admitted, true, [1; 32]).unwrap();
            let lock = fixture.existing_conn();
            lock.execute_batch("BEGIN IMMEDIATE").unwrap();
            let observed = job.report(event);
            lock.execute_batch("ROLLBACK").unwrap();
            if event == BackendEvent::Fault {
                observed.unwrap();
                assert_eq!(job.phase(), Ok(JobPhase::Draining(DrainReason::Fault)));
                job.finish(CleanupObservation::Confirmed).unwrap();
            } else {
                assert_eq!(observed, Err(JobError::Journal(JournalError::Unavailable)));
                assert_eq!(job.phase(), Ok(JobPhase::RecoveryRequired));
                assert!(job.report(BackendEvent::RunningObserved).is_err());
                assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
            }
        }
    }

    #[test]
    fn unverified_or_abandoned_attempt_never_releases_either_gate() {
        for fault in ["unknown", "abandon", "early", "lost", "busy", "replaced"] {
            let fixture = Fixture::new();
            let mut journal = fixture.init();
            let controller = TaskController::default();
            let kind = JobKind::GeneratedExperiment;
            let mut job = journal.begin_job(&controller, JobStart::New(kind, 1),
                ResourceAdmission::Admitted, true, [1; 32]).unwrap();
            if fault != "early" {
                job.report(BackendEvent::Fault).unwrap();
            }
            match fault {
                "unknown" => assert_eq!(job.finish(CleanupObservation::Unknown),
                    Err(JobError::Journal(JournalError::NotAuthorized))),
                "abandon" => drop(job),
                "early" => assert!(job.finish(CleanupObservation::Confirmed).is_err()),
                "lost" => {
                    job.report(BackendEvent::OwnershipLost).unwrap();
                    assert!(job.finish(CleanupObservation::Confirmed).is_err());
                }
                "busy" => {
                    let lock = fixture.existing_conn();
                    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
                    assert_eq!(job.finish(CleanupObservation::Confirmed),
                        Err(JobError::Journal(JournalError::Unavailable)));
                    lock.execute_batch("ROLLBACK").unwrap();
                }
                _ => {
                    let mut other = fixture.reopen();
                    let ticket = other.pending_for_recovery(true).unwrap().unwrap();
                    other.confirm_cleanup(&ticket, CleanupObservation::Confirmed).unwrap();
                    other.record_intent(kind, [2; 32], true).unwrap();
                    assert_eq!(job.finish(CleanupObservation::Confirmed),
                        Err(JobError::Journal(JournalError::Conflict)));
                }
            }
            assert_eq!(controller.reserve(kind, 1).err(), Some(ControllerError::RecoveryRequired));
            let mut reopened = fixture.reopen();
            assert_eq!(reopened.restart_disposition(), RestartDisposition::Blocked);
            let restart = TaskController::default();
            assert_eq!(reopened.begin_job(&restart, JobStart::New(kind, 1),
                ResourceAdmission::Admitted, true, [3; 32]).err(),
                Some(JobError::Journal(JournalError::Conflict)));
            assert_eq!(restart.reserve(kind, 1).err(), Some(ControllerError::RecoveryRequired));
        }
    }

    #[test]
    fn expired_sqlite_deadline_interrupts_write_and_preserves_pending_intent() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let ticket = journal.record_intent(JobKind::GeneratedExperiment, [1; 32], true).unwrap();
        install_deadline(&mut journal.conn, Instant::now()).unwrap();

        let error = journal.conn.execute(
            "WITH RECURSIVE ticks(n) AS (
                VALUES(0) UNION ALL SELECT n+1 FROM ticks WHERE n<10000
             )
             UPDATE runtime_intent SET kind=NULL,attempt=NULL
             WHERE slot=1 AND (SELECT max(n) FROM ticks)=10000",
            [],
        ).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::OperationInterrupted));
        assert_eq!(journal.restart_disposition(), RestartDisposition::Blocked);

        journal.confirm_cleanup(&ticket, CleanupObservation::Confirmed).unwrap();
        assert_eq!(fixture.reopen().status(), Ok(RecoveryStatus::Clean { generation: 1 }));
    }

    #[test]
    fn dirty_intent_survives_reopen_and_never_automatically_restarts() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        assert_eq!(journal.restart_disposition(), RestartDisposition::FreshAdmissionOnly);
        let ticket = journal.record_intent(JobKind::GeneratedExperiment, [1; 32], true).ok().unwrap();
        assert_eq!(ticket.generation(), 1);
        drop(journal);
        let mut reopened = fixture.reopen();
        assert_eq!(reopened.status(), Ok(RecoveryStatus::RecoveryRequired { generation: 1 }));
        assert_eq!(reopened.restart_disposition(), RestartDisposition::Blocked);
        assert!(matches!(reopened.record_intent(JobKind::LocalInference, [2; 32], true), Err(JournalError::Conflict)));
        assert!(matches!(reopened.pending_for_recovery(false), Err(JournalError::NotAuthorized)));
        let recovered = reopened.pending_for_recovery(true).ok().flatten().unwrap();
        assert_eq!(recovered.kind(), JobKind::GeneratedExperiment);
        assert_eq!(reopened.confirm_cleanup(&recovered, CleanupObservation::Unknown), Err(JournalError::NotAuthorized));
        assert_eq!(reopened.restart_disposition(), RestartDisposition::Blocked);
        reopened.confirm_cleanup(&recovered, CleanupObservation::Confirmed).unwrap();
        drop(reopened);
        let mut clean = fixture.reopen();
        assert_eq!(clean.status(), Ok(RecoveryStatus::Clean { generation: 1 }));
        assert_eq!(clean.restart_disposition(), RestartDisposition::FreshAdmissionOnly);
    }

    #[test]
    fn independent_connections_and_stale_tickets_cannot_clear_new_intent() {
        let fixture = Fixture::new();
        let mut first = fixture.init();
        let mut second = fixture.reopen();
        let old = first.record_intent(JobKind::InferenceBenchmark, [3; 32], true).ok().unwrap();
        assert!(matches!(second.record_intent(JobKind::LocalInference, [4; 32], true), Err(JournalError::Conflict)));
        first.confirm_cleanup(&old, CleanupObservation::Confirmed).unwrap();
        let new = second.record_intent(JobKind::LocalInference, [4; 32], true).ok().unwrap();
        assert_eq!(new.generation(), 2);
        assert_eq!(first.confirm_cleanup(&old, CleanupObservation::Confirmed), Err(JournalError::Conflict));
        let wrong_nonce = IntentTicket { generation: new.generation, attempt: [5; 32], kind: new.kind, instance: Arc::clone(&second.instance) };
        assert_eq!(second.confirm_cleanup(&wrong_nonce, CleanupObservation::Confirmed), Err(JournalError::Conflict));
        assert_eq!(first.restart_disposition(), RestartDisposition::Blocked);
        second.confirm_cleanup(&new, CleanupObservation::Confirmed).unwrap();
    }

    #[test]
    fn foreign_journal_and_prior_open_tickets_never_clear_matching_fixture_nonce() {
        let a = Fixture::new();
        let b = Fixture::new();
        let mut first = a.init();
        let mut second = b.init();
        let ticket = first.record_intent(JobKind::LocalInference, [8; 32], true).ok().unwrap();
        let other = second.record_intent(JobKind::LocalInference, [8; 32], true).ok().unwrap();
        assert_eq!(ticket.generation(), other.generation());
        assert_eq!(second.confirm_cleanup(&ticket, CleanupObservation::Confirmed), Err(JournalError::Conflict));
        drop(first);
        let mut reopened = a.reopen();
        assert_eq!(reopened.confirm_cleanup(&ticket, CleanupObservation::Confirmed), Err(JournalError::Conflict));
        assert_eq!(reopened.restart_disposition(), RestartDisposition::Blocked);
        let recovered = reopened.pending_for_recovery(true).ok().flatten().unwrap();
        reopened.confirm_cleanup(&recovered, CleanupObservation::Confirmed).unwrap();
        assert_eq!(second.restart_disposition(), RestartDisposition::Blocked);
    }

    #[test]
    fn explicit_first_use_never_resets_existing_or_unknown_journal() {
        let fixture = Fixture::new();
        assert!(matches!(RuntimeJournal::initialize_new(fixture.new_conn(), false), Err(JournalError::NotAuthorized)));
        assert!(matches!(RuntimeJournal::open_existing(fixture.existing_conn()), Err(JournalError::WrongSchema)));
        let mut journal = fixture.init();
        journal.record_intent(JobKind::LocalInference, [1; 32], true).ok().unwrap();
        drop(journal);
        assert!(matches!(RuntimeJournal::initialize_new(fixture.existing_conn(), true), Err(JournalError::WrongSchema)));
        assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
        assert!(matches!(RuntimeJournal::initialize_new(Connection::open_in_memory().unwrap(), true), Err(JournalError::WrongSchema)));
    }

    #[test]
    fn malformed_schema_missing_row_and_generation_exhaustion_refuse() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        journal.conn.execute("UPDATE runtime_intent SET generation=?1", [i64::MAX]).unwrap();
        assert!(matches!(journal.record_intent(JobKind::LocalInference, [1; 32], true), Err(JournalError::Exhausted)));
        journal.conn.execute("DELETE FROM runtime_intent", []).unwrap();
        assert_eq!(journal.restart_disposition(), RestartDisposition::Blocked);
        drop(journal);
        assert!(matches!(RuntimeJournal::open_existing(fixture.existing_conn()), Err(JournalError::InvalidRecord)));
        let conn = fixture.existing_conn();
        conn.execute_batch("DROP TABLE runtime_intent; CREATE TABLE runtime_intent(slot INTEGER);").unwrap();
        assert!(matches!(RuntimeJournal::open_existing(conn), Err(JournalError::WrongSchema)));
    }

    #[test]
    fn uncommitted_transaction_rolls_back_but_committed_intent_stays_dirty() {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        {
            let tx = journal.conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
            tx.execute("UPDATE runtime_intent SET generation=1,kind=1,attempt=?1", [vec![1u8; 32]]).unwrap();
            // Dropping an uncommitted transaction is a software fault fixture,
            // not a simulated guarantee of physical power-loss durability.
        }
        drop(journal);
        let mut reopened = fixture.reopen();
        assert_eq!(reopened.status(), Ok(RecoveryStatus::Clean { generation: 0 }));
        assert!(matches!(reopened.record_intent(JobKind::LocalInference, [0; 32], true), Err(JournalError::InvalidAttempt)));
        assert!(matches!(reopened.record_intent(JobKind::LocalInference, [1; 32], false), Err(JournalError::NotAuthorized)));
        reopened.record_intent(JobKind::LocalInference, [1; 32], true).ok().unwrap();
        drop(reopened);
        assert_eq!(fixture.reopen().restart_disposition(), RestartDisposition::Blocked);
    }

    #[test]
    fn attached_or_unsafe_journaling_mode_refuses_without_schema_creation() {
        let fixture = Fixture::new();
        let conn = fixture.new_conn();
        conn.execute_batch("ATTACH DATABASE ':memory:' AS other;").unwrap();
        assert!(matches!(RuntimeJournal::initialize_new(conn, true), Err(JournalError::WrongSchema)));
        let conn = fixture.existing_conn();
        conn.execute_batch("PRAGMA journal_mode=OFF;").unwrap();
        assert!(matches!(RuntimeJournal::initialize_new(conn, true), Err(JournalError::WrongSchema)));
        let conn = fixture.existing_conn();
        assert_eq!(identity(&conn).unwrap(), (0, 0));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }
}
