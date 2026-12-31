//! W04 local generated-workload measurements, keyed by scenario content
//! reference. A separate app-private database; the caller supplies the
//! connection. Rows hold only the reference, phase, metric identity, summary,
//! repetition count and a UTC day: no host, path or hardware identifier.
//! No transmission, admission or qualification authority.
use autoference_core::supervision::GuardSession;
use autoference_core::workload::executor::{self, ExecError, Limits, PhaseMeasurement};
use autoference_core::workload::{identity, PlanError, Scenario, ValidatedScenario};
use rusqlite::{params, Connection, ErrorCode, TransactionBehavior};
use std::sync::atomic::AtomicBool;

const APP_ID: i64 = 0x4155_574d; // AUWM
const VERSION: i64 = 1;
const SCHEMA: &str = "CREATE TABLE workload_measurement(
    scenario TEXT NOT NULL CHECK(length(scenario)=64),
    phase INTEGER NOT NULL CHECK(phase>=0),
    metric TEXT NOT NULL CHECK(metric IN ('correct-work-rate','byte-rate')),
    median REAL CHECK(median IS NULL OR median>0),
    spread REAL CHECK(spread IS NULL OR spread>=0),
    repetitions INTEGER NOT NULL CHECK(repetitions>=3),
    day TEXT NOT NULL CHECK(length(day)=10),
    CHECK((median IS NULL)=(spread IS NULL)),
    PRIMARY KEY(scenario,phase,metric)
    ) STRICT, WITHOUT ROWID";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    WrongSchema,
    InvalidRecord,
    /// Not a database, a broken one, or one that nobody can write to.
    Damaged,
    Unavailable,
}
impl StoreError {
    /// Whether trying again cannot help. A person may then replace the file, unless a
    /// newer build wrote it: `remove_private` keeps that one.
    pub(crate) fn stays(self) -> bool { self != Self::Unavailable }
}
impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::Error::{FromSqlConversionFailure, IntegralValueOutOfRange, Utf8Error};
        if matches!(error, FromSqlConversionFailure(..) | IntegralValueOutOfRange(..) | Utf8Error(..)) {
            return Self::InvalidRecord;
        }
        // The plain codes of an unknown form of table and of an unknown form of file.
        if matches!(error.sqlite_error().map(|e| e.extended_code.get()), Some(rusqlite::ffi::SQLITE_ERROR | rusqlite::ffi::SQLITE_READONLY)) {
            return Self::Damaged;
        }
        match error.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Self::Damaged,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoredRate {
    pub median: f64,
    /// Range (maximum minus minimum); the minimum itself is not stored here.
    pub spread: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredMeasurement {
    pub phase: usize,
    pub metric: String,
    /// `None` is a stored unavailable measurement, not a zero rate.
    pub rate: Option<StoredRate>,
    pub repetitions: u32,
    /// UTC `YYYY-MM-DD`.
    pub day: String,
}

pub(crate) fn check_schema(conn: &Connection, app_id: i64, schema: &[&str]) -> Result<(), StoreError> {
    let identity: (i64, i64) = (conn.query_row("PRAGMA application_id", [], |r| r.get(0))?,
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))?);
    let objects: Vec<String> = conn.prepare("SELECT sql FROM sqlite_schema")?
        .query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if identity != (app_id, VERSION) || objects != schema {
        return Err(StoreError::WrongSchema);
    }
    Ok(())
}

/// Initializes an empty database; any other existing content is refused.
pub(crate) fn initialize(conn: &mut Connection, app_id: i64, schema: &[&str]) -> Result<(), StoreError> {
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let objects: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if objects == 0 && version == 0 {
        for table in schema {
            tx.execute_batch(table)?;
        }
        tx.pragma_update(None, "application_id", app_id)?;
        tx.pragma_update(None, "user_version", VERSION)?;
    }
    check_schema(&tx, app_id, schema)?;
    // A real write, so that a file that cannot be written is refused here.
    tx.pragma_update(None, "user_version", VERSION)?;
    Ok(tx.commit()?)
}

/// As `initialize`, for a database from which the person deletes: deleted
/// content is overwritten.
pub(crate) fn initialize_erasable(conn: &mut Connection, app_id: i64, schema: &[&str]) -> Result<(), StoreError> {
    conn.busy_timeout(std::time::Duration::from_millis(250))?;
    initialize(conn, app_id, schema)?;
    // A write-ahead log would keep deleted content in a second file.
    let journal: String = conn.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
    let secure_delete: i64 = conn.query_row("PRAGMA secure_delete=ON", [], |r| r.get(0))?;
    if (journal.as_str(), secure_delete) != ("delete", 1) {
        return Err(StoreError::Unavailable);
    }
    Ok(())
}

pub struct MeasurementStore {
    conn: Connection,
}

impl MeasurementStore {
    /// Initializes an empty database; any other existing content is refused.
    pub fn open(mut conn: Connection) -> Result<Self, StoreError> {
        initialize(&mut conn, APP_ID, &[SCHEMA])?;
        Ok(Self { conn })
    }

    /// All stored phases for this scenario reference; empty if none.
    pub fn lookup(&self, scenario: &str) -> Result<Vec<StoredMeasurement>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT phase,metric,median,spread,repetitions,day FROM workload_measurement
             WHERE scenario=?1 ORDER BY phase,metric")?;
        let rows = stmt.query_map([scenario], |r| Ok((
            r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<f64>>(2)?,
            r.get::<_, Option<f64>>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?)))?;
        rows.map(|row| {
            let (phase, metric, median, spread, repetitions, day) = row?;
            let rate = match (median, spread) {
                (Some(median), Some(spread)) if median.is_finite() && spread.is_finite() =>
                    Some(StoredRate { median, spread }),
                (None, None) => None,
                _ => return Err(StoreError::InvalidRecord),
            };
            Ok(StoredMeasurement {
                phase: usize::try_from(phase).map_err(|_| StoreError::InvalidRecord)?,
                metric, rate,
                repetitions: u32::try_from(repetitions).map_err(|_| StoreError::InvalidRecord)?,
                day,
            })
        }).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunOutcome {
    Measured(Vec<StoredMeasurement>),
    /// An earlier measurement of the same scenario reference; nothing executed.
    AlreadyMeasured(Vec<StoredMeasurement>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunError {
    Plan(PlanError),
    /// No content reference or metric identity; abstain.
    Identity,
    Execution(ExecError),
    /// A phase produced no usable rate; nothing was stored.
    Unmeasured,
    Store(StoreError),
}
impl From<StoreError> for RunError {
    fn from(error: StoreError) -> Self { Self::Store(error) }
}

/// Validate, skip a duplicate, execute and persist one complete run. A stored
/// run is reused whatever `limits` asks for: repeating an equivalent experiment
/// is avoided on purpose, and each returned row states its own repetitions, but not
/// how long they were: use one length in one store. A failed,
/// cancelled or stopped run stores nothing, so it never suppresses a retry.
/// The scope the executor accepts applies here too: phases may not overlap in part, and
/// the ceiling covers the working sets of all phases together.
pub fn run_synthetic_scenario(
    store: &mut MeasurementStore,
    scenario: Scenario,
    limits: Limits,
    guard: &GuardSession,
    cancel: &AtomicBool,
) -> Result<RunOutcome, RunError> {
    let plan = scenario.validate().map_err(RunError::Plan)?;
    let reference = identity::scenario_content_reference(&plan).ok_or(RunError::Identity)?;
    let existing = store.lookup(&reference)?;
    if !existing.is_empty() {
        return Ok(RunOutcome::AlreadyMeasured(existing));
    }
    let phases = executor::execute(&plan, limits, guard, cancel).map_err(RunError::Execution)?;
    // Store only fully measured runs: an unavailable rate must not suppress a retry.
    if phases.iter().any(|phase| phase.rate.is_none()) {
        return Err(RunError::Unmeasured);
    }
    persist(store, &plan, &reference, &phases)
}

/// Write one complete run. The duplicate check is repeated under the write
/// lock, so a run stored by another connection meanwhile is returned, not an error.
fn persist(
    store: &mut MeasurementStore,
    plan: &ValidatedScenario,
    reference: &str,
    phases: &[PhaseMeasurement],
) -> Result<RunOutcome, RunError> {
    let tx = store.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(StoreError::from)?;
    let stored: i64 = tx.query_row("SELECT count(*) FROM workload_measurement WHERE scenario=?1",
        [reference], |r| r.get(0)).map_err(StoreError::from)?;
    if stored > 0 {
        drop(tx);
        return Ok(RunOutcome::AlreadyMeasured(store.lookup(reference)?));
    }
    for phase in phases {
        let metric = identity::phase_metric(plan, phase.phase_index, phase.metric).ok_or(RunError::Identity)?;
        tx.execute("INSERT INTO workload_measurement VALUES(?1,?2,?3,?4,?5,?6,date('now'))",
            params![reference, phase.phase_index as i64, metric.metric,
                phase.rate.map(|r| r.median), phase.rate.map(|r| r.spread), phase.repetitions])
            .map_err(StoreError::from)?;
    }
    tx.commit().map_err(StoreError::from)?;
    Ok(RunOutcome::Measured(store.lookup(reference)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::supervision::{GuardBudget, StopToken};
    use autoference_core::workload::{Arrival, DeclaredEnvironment, Envelope, Locality, Phase,
        ScenarioFamily, Workload, SCENARIO_VERSION};
    use std::time::{Duration, Instant};

    const LIMITS: Limits = Limits { memory_ceiling_bytes: 1 << 20, repetitions: 3, repetition_ms: 0 };

    fn scenario(seed: u64) -> Scenario {
        let phase = |workload, start_ms, working_set_bytes, locality, depends_on| Phase {
            workload, generator_version: workload.definition().generator_version, depends_on, start_ms, duration_ms: 100,
            max_units: 4096, workers: 1, working_set_bytes, locality, arrival: Arrival::FixedWork,
        };
        Scenario {
            version: SCENARIO_VERSION, family: ScenarioFamily::Component, seed, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![
                phase(Workload::CpuInteger, 0, 0, Locality::None, vec![]),
                phase(Workload::MemoryAccess, 100, 1 << 16, Locality::Sequential, vec![0]),
            ],
            envelope: Envelope { max_elapsed_ms: 1_000, max_workers: 1,
                max_working_set_bytes: 1 << 20, max_work_units: 1 << 16 },
        }
    }

    fn guard() -> GuardSession {
        GuardBudget::new(30_000, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(60))
            .unwrap().begin(Instant::now()).unwrap()
    }

    struct Dir(std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    fn dir() -> Dir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("autoference-wm-{}-{}",
            std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&path).unwrap();
        Dir(path)
    }

    #[test]
    fn a_run_stored_by_another_connection_meanwhile_is_returned_not_an_error() {
        let dir = dir();
        let path = dir.0.join("race.sqlite3");
        let mut first = MeasurementStore::open(Connection::open(&path).unwrap()).unwrap();
        let mut second = MeasurementStore::open(Connection::open(&path).unwrap()).unwrap();
        let plan = scenario(5).validate().unwrap();
        let reference = identity::scenario_content_reference(&plan).unwrap();
        // Both passed the early duplicate check and executed; the first commits.
        let phases = executor::execute(&plan, LIMITS, &guard(), &AtomicBool::new(false)).unwrap();
        let RunOutcome::Measured(stored) = persist(&mut first, &plan, &reference, &phases).unwrap()
        else { panic!("expected a new measurement") };
        assert_eq!(persist(&mut second, &plan, &reference, &phases), Ok(RunOutcome::AlreadyMeasured(stored)));
    }

    #[test]
    fn a_proxy_phase_is_stored_and_overlapping_phases_store_nothing() {
        let dir = dir();
        let mut store = MeasurementStore::open(Connection::open(dir.0.join("proxy.sqlite3")).unwrap()).unwrap();
        let mut proxy = scenario(6);
        proxy.family = ScenarioFamily::Mixed;
        proxy.phases[0].workload = Workload::OfficeLayout;
        proxy.phases[0].max_units = 64;
        proxy.phases[0].working_set_bytes =
            autoference_core::workload::productivity::DECLARED_SCRATCH_PER_WORKER;
        let RunOutcome::Measured(rows) = run_synthetic_scenario(&mut store, proxy.clone(), LIMITS,
            &guard(), &AtomicBool::new(false)).unwrap() else { panic!("expected a new measurement") };
        assert_eq!(rows.iter().map(|m| m.metric.as_str()).collect::<Vec<_>>(),
            ["correct-work-rate", "byte-rate"]);

        proxy.seed = 7;
        proxy.envelope.max_workers = 2;
        proxy.phases[1].start_ms = 50;
        proxy.phases[1].depends_on.clear();
        let reference = identity::scenario_content_reference(&proxy.clone().validate().unwrap()).unwrap();
        assert!(matches!(
            run_synthetic_scenario(&mut store, proxy, LIMITS, &guard(), &AtomicBool::new(false)),
            Err(RunError::Execution(ExecError::Overlap { .. }))));
        assert!(store.lookup(&reference).unwrap().is_empty());
    }

    #[test]
    fn measurements_round_trip_and_a_duplicate_is_skipped_without_executing() {
        let dir = dir();
        let path = dir.0.join("workload.sqlite3");
        let mut store = MeasurementStore::open(Connection::open(&path).unwrap()).unwrap();
        // A cancelled run stores nothing and does not count as a duplicate.
        assert_eq!(run_synthetic_scenario(&mut store, scenario(3), LIMITS, &guard(), &AtomicBool::new(true)),
            Err(RunError::Execution(ExecError::Stopped(
                autoference_core::supervision::StopReason::Cancelled))));
        let RunOutcome::Measured(first) =
            run_synthetic_scenario(&mut store, scenario(3), LIMITS, &guard(), &AtomicBool::new(false)).unwrap()
        else { panic!("expected a new measurement") };
        assert_eq!(first.iter().map(|m| (m.phase, m.metric.as_str())).collect::<Vec<_>>(),
            [(0, "correct-work-rate"), (1, "byte-rate")]);
        for row in &first {
            let rate = row.rate.unwrap();
            assert!(rate.median.is_finite() && rate.median > 0.0 && rate.spread >= 0.0);
            assert_eq!((row.repetitions, row.day.len()), (3, 10));
        }
        drop(store);
        let mut store = MeasurementStore::open(Connection::open(&path).unwrap()).unwrap();
        let reference = identity::scenario_content_reference(&scenario(3).validate().unwrap()).unwrap();
        assert_eq!(store.lookup(&reference).unwrap(), first);
        // A pre-set cancel would stop any execution, so success proves the skip.
        assert_eq!(run_synthetic_scenario(&mut store, scenario(3), LIMITS, &guard(), &AtomicBool::new(true)),
            Ok(RunOutcome::AlreadyMeasured(first)));
        assert!(matches!(run_synthetic_scenario(&mut store, scenario(4), LIMITS, &guard(),
            &AtomicBool::new(false)), Ok(RunOutcome::Measured(_))));
    }

    #[test]
    fn foreign_or_extended_schema_is_refused() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE unrelated(value)").unwrap();
        assert_eq!(MeasurementStore::open(conn).err(), Some(StoreError::WrongSchema));
        let dir = dir();
        let path = dir.0.join("workload.sqlite3");
        drop(MeasurementStore::open(Connection::open(&path).unwrap()).unwrap());
        Connection::open(&path).unwrap().execute_batch("CREATE TABLE unrelated(value)").unwrap();
        assert_eq!(MeasurementStore::open(Connection::open(&path).unwrap()).err(), Some(StoreError::WrongSchema));
    }
}
