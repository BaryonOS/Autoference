//! W04 local record of research sessions: every attempt with its reason and
//! outcome, so that a next session continues and the person can list, export
//! and delete it. A separate app-private database; the caller supplies the
//! connection. Rows hold the coarse class of the computer, but no host, path, user
//! or hardware identifier.
//! No transmission, admission or qualification authority.
use crate::workload_measurement::{check_schema, initialize_erasable, StoreError};
use autoference_core::hardware::Class;
use autoference_core::supervision::linux_limits::SafetyRefusal;
use autoference_core::supervision::StopReason;
use autoference_core::workload::executor::{ExecError, RateSummary};
use autoference_core::workload::change::{answering, change, measured_answer, session_shape};
use autoference_core::workload::{identity, reviewed, Metric, ValidatedScenario};
use autoference_core::workload::session::{engine_version, uses_current_protocol, Attempt, Earlier, EarlierResult, End,
    GuardStop, NothingToRun, NextRun, Outcome, Progress, Reason, REPETITIONS};
use rusqlite::{params, Connection, Params, Transaction, TransactionBehavior};
use serde_json::{json, Value};

pub const EXPORT_FORMAT: &str = "autoference-experiment-record-v1";
const APP_ID: i64 = 0x4155_4552; // AUER
const SCHEMA: [&str; 3] = ["CREATE TABLE session_counter(
    slot INTEGER PRIMARY KEY CHECK(slot=1),
    last INTEGER NOT NULL CHECK(last>0)
    ) STRICT",
    "CREATE TABLE attempt(
    session INTEGER NOT NULL CHECK(session>0),
    number INTEGER NOT NULL CHECK(number>0),
    day TEXT NOT NULL CHECK(length(day)=10),
    engine TEXT NOT NULL,
    question TEXT NOT NULL CHECK(length(question)=64),
    scenario TEXT NOT NULL CHECK(length(scenario)=64),
    replicate INTEGER NOT NULL CHECK(replicate>=0),
    reason TEXT NOT NULL CHECK(reason IN ('never-measured','high-spread','replication')),
    reason_value REAL CHECK((reason_value IS NULL)=(reason='never-measured')),
    outcome TEXT NOT NULL CHECK(outcome IN ('complete','unmeasured','failed','stopped','interrupted')),
    cause TEXT CHECK((cause IS NULL)=(outcome IN ('complete','unmeasured','interrupted'))),
    used_ms INTEGER CHECK(used_ms>=0),
    isa TEXT,
    cores INTEGER CHECK(cores>0),
    threads INTEGER CHECK(threads>0),
    memory_gib INTEGER CHECK(memory_gib>0),
    CHECK((used_ms IS NULL)=(outcome='interrupted')),
    CHECK((isa IS NULL)=(cores IS NULL) AND (isa IS NULL)=(threads IS NULL) AND (isa IS NULL)=(memory_gib IS NULL)),
    PRIMARY KEY(session,number)
    ) STRICT, WITHOUT ROWID",
    "CREATE TABLE attempt_phase(
    session INTEGER NOT NULL,
    number INTEGER NOT NULL,
    phase INTEGER NOT NULL CHECK(phase>=0),
    workload TEXT NOT NULL,
    metric TEXT,
    median REAL CHECK(median>0 AND median<9e999),
    minimum REAL CHECK(minimum>0 AND minimum<=median),
    spread REAL CHECK(spread>=0 AND spread<9e999),
    repetitions INTEGER CHECK(repetitions>0),
    CHECK((metric IS NULL)=(repetitions IS NULL)),
    CHECK((median IS NULL)=(minimum IS NULL) AND (median IS NULL)=(spread IS NULL)),
    CHECK(metric IS NOT NULL OR median IS NULL),
    PRIMARY KEY(session,number,phase)
    ) STRICT, WITHOUT ROWID"];

// An earlier reader sees an unknown cause and cannot reuse this evidence.
const WITHHELD: &str = "withheld:";
const FAILURES: [&str; 7] = ["repetitions", "unsupported", "over-ceiling", "overlap", "allocation",
    "plan", "incorrect-output"];
/// Stops that count against the question; every other stop came from outside.
const OWN_STOPS: [&str; 3] = ["controller-lost", "deadline", "protocol-fault"];
const OUTSIDE_STOPS: [&str; 19] = ["person", "cancelled", "no-reading", "invalid-policy",
    "stale-or-future-reading", "missing-memory", "invalid-memory", "memory-reserve",
    "missing-cpu-temperature", "invalid-cpu-temperature", "cpu-temperature", "missing-pressure",
    "invalid-pressure", "memory-pressure", "io-pressure", "missing-swap", "swap-counter-regression",
    "swap-activity", "accelerator-unverified"];

#[derive(Clone, Debug, PartialEq)]
pub struct RecordedAttempt {
    /// Counted in this database only; a number is never used twice.
    pub session: u32,
    /// Position in its session, from one.
    pub number: u32,
    /// UTC `YYYY-MM-DD` on which the attempt started.
    pub day: String,
    pub engine: String,
    pub question: String,
    pub scenario: String,
    pub replicate: u32,
    pub reason: String,
    /// Relative spread or number of complete results, as `reason` says.
    pub reason_value: Option<f64>,
    /// `interrupted` while it runs, and for good when the program ended first.
    pub outcome: String,
    /// Why the attempt failed, or which limit or person stopped it.
    pub cause: Option<String>,
    /// `None` for an interrupted attempt.
    pub used_ms: Option<u32>,
    /// `None` when the system did not tell.
    pub class: Option<Class>,
    /// False for unknown keys or inconsistent phase evidence. The
    /// attempt can be listed, exported and deleted, but blocks `earlier`.
    pub readable: bool,
    pub phases: Vec<RecordedPhase>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordedPhase {
    pub workload: String,
    /// `None` when the attempt ended without a measurement.
    pub metric: Option<String>,
    pub rate: Option<RateSummary>,
    pub repetitions: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Deletion {
    Attempt { session: u32, number: u32 },
    Session(u32),
    Everything,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Totals {
    pub complete: u32,
    pub unmeasured: u32,
    pub failed: u32,
    pub stopped: u32,
    pub interrupted: u32,
}

pub(crate) fn reason_keys(reason: Reason) -> (&'static str, Option<f64>) {
    match reason {
        Reason::NeverMeasured => ("never-measured", None),
        Reason::HighSpread { relative } => ("high-spread", Some(relative)),
        Reason::Replication { complete } => ("replication", Some(f64::from(complete))),
    }
}

fn outcome_keys(outcome: &Outcome, stop: Option<End>) -> (&'static str, Option<&'static str>) {
    match outcome {
        Outcome::Complete(_) => ("complete", None),
        Outcome::Unmeasured(_) => ("unmeasured", None),
        Outcome::Stopped(reason) | Outcome::Failed(ExecError::Stopped(reason)) =>
            ("stopped", Some(match (reason, stop) {
                (StopReason::Cancelled, Some(End::StoppedByPerson)) => "person",
                (StopReason::Cancelled, Some(End::StoppedByGuard(stop))) => guard_key(stop),
                (StopReason::Cancelled, _) => "cancelled",
                (StopReason::ControllerLost, _) => "controller-lost",
                (StopReason::Deadline, _) => "deadline",
                (StopReason::ProtocolFault, _) => "protocol-fault",
            })),
        Outcome::Failed(error) => ("failed", Some(match error {
            ExecError::Repetitions => "repetitions",
            ExecError::Unsupported { .. } => "unsupported",
            ExecError::OverCeiling { .. } => "over-ceiling",
            ExecError::Overlap { .. } => "overlap",
            ExecError::Allocation { .. } => "allocation",
            ExecError::Plan(_) => "plan",
            ExecError::IncorrectOutput { .. } => "incorrect-output",
            ExecError::Stopped(_) => unreachable!("handled above"),
        })),
    }
}

pub(crate) fn end_key(end: End) -> &'static str {
    match end {
        End::RefusedBeforeFirstRun(stop) | End::StoppedByGuard(stop) => guard_key(stop),
        End::StoppedByPerson => "person",
        End::Planner(NothingToRun::Finished) => "finished",
        End::Planner(NothingToRun::RunsUsed) => "runs-used",
        End::Planner(NothingToRun::TimeUsed) => "time-used",
        End::Planner(NothingToRun::InvalidCandidates) => "invalid-candidates",
    }
}

fn guard_key(stop: GuardStop) -> &'static str {
    match stop {
        GuardStop::NoReading => "no-reading",
        GuardStop::Refused(refusal) => match refusal {
            SafetyRefusal::InvalidPolicy => "invalid-policy",
            SafetyRefusal::StaleOrFuture => "stale-or-future-reading",
            SafetyRefusal::MissingRam => "missing-memory",
            SafetyRefusal::InvalidRam => "invalid-memory",
            SafetyRefusal::RamReserve => "memory-reserve",
            SafetyRefusal::MissingCpuTemperature => "missing-cpu-temperature",
            SafetyRefusal::InvalidCpuTemperature => "invalid-cpu-temperature",
            SafetyRefusal::CpuTemperature => "cpu-temperature",
            SafetyRefusal::MissingPressure => "missing-pressure",
            SafetyRefusal::InvalidPressure => "invalid-pressure",
            SafetyRefusal::MemoryPressure => "memory-pressure",
            SafetyRefusal::IoPressure => "io-pressure",
            SafetyRefusal::MissingSwap => "missing-swap",
            SafetyRefusal::SwapCounterRegression => "swap-counter-regression",
            SafetyRefusal::SwapActivity => "swap-activity",
            SafetyRefusal::AcceleratorUnverified => "accelerator-unverified",
        },
    }
}

impl RecordedAttempt {
    pub(crate) fn withheld_failure(&self) -> Option<&str> {
        if self.outcome != "failed" { return None; }
        self.cause.as_deref()?.strip_prefix(WITHHELD).filter(|cause| FAILURES.contains(cause))
    }

    /// Older sessions could record a result returned at or after the deadline.
    /// Keep the original values for export without treating them as evidence.
    pub(crate) fn in_time(&self) -> bool {
        reviewed::deadline_ms(&self.question).is_none_or(|limit| self.used_ms.is_some_and(|used| u64::from(used) < limit))
    }
}

impl RecordedPhase {
    pub(crate) fn declared_metric(&self, plan: &ValidatedScenario, index: usize) -> Option<&'static str> {
        [Metric::CorrectWorkPerSecond, Metric::BytesPerSecond].into_iter()
            .filter_map(|known| identity::phase_metric(plan, index, known))
            .find(|known| known.workload == self.workload && Some(known.metric) == self.metric.as_deref())
            .map(|known| known.metric)
    }
}

fn matches_plan(attempt: &RecordedAttempt) -> bool {
    let complete = attempt.outcome == "complete";
    // Only completed or unmeasurable work can have observed phases. An
    // unmeasured attempt with no observations still reserves its ordinal.
    let observed = complete || attempt.phases.iter().any(|p| p.metric.is_some());
    if !complete && observed && (attempt.outcome != "unmeasured" || attempt.phases.iter().all(|p| p.rate.is_some())) {
        return false;
    }
    let current = uses_current_protocol(&attempt.engine);
    if observed && attempt.phases.iter().any(|p| p.metric.is_none() || (!complete && p.rate.is_some_and(|r| !r.is_valid()))
        || (current && p.repetitions != Some(REPETITIONS))) {
        return false;
    }
    let rates = if complete {
        let Some(rates) = attempt.phases.iter().map(|p| p.rate).collect::<Option<Vec<_>>>() else { return false };
        rates
    } else {
        Vec::new()
    };
    // Only reviewed questions have a local manifest. Older and custom attempts remain exportable.
    let Some(mut entry) = reviewed::find(&attempt.question) else {
        return !complete || (!rates.is_empty() && rates.into_iter().all(RateSummary::is_valid));
    };
    if complete && answering(&entry.scenario.phases, &rates).is_empty() { return false; }
    entry.scenario.replicate = attempt.replicate;
    let Ok(plan) = entry.scenario.validate() else { return false };
    let phases = &plan.manifest().phases;
    attempt.phases.len() == phases.len()
        && identity::scenario_content_reference(&plan).as_ref() == Some(&attempt.scenario)
        && attempt.phases.iter().enumerate().all(|(index, p)| {
            if observed {
                p.declared_metric(&plan, index).is_some()
            } else {
                identity::workload_id(phases[index].workload) == Some(p.workload.as_str())
            }
        })
}

fn known_keys(attempt: &RecordedAttempt) -> bool {
    matches!(attempt.reason.as_str(), "never-measured" | "high-spread" | "replication")
        && match (attempt.outcome.as_str(), attempt.cause.as_deref()) {
            ("complete" | "unmeasured" | "interrupted", None) => true,
            ("failed", Some(cause)) => FAILURES.contains(&cause) || attempt.withheld_failure().is_some(),
            ("stopped", Some(cause)) => OWN_STOPS.contains(&cause) || OUTSIDE_STOPS.contains(&cause),
            _ => false,
        }
}

/// The record calls an attempt interrupted until its end is written.
pub(crate) fn name_running(attempts: &mut [RecordedAttempt], unfinished: Option<(u32, u32)>) {
    for attempt in attempts {
        if unfinished == Some((attempt.session, attempt.number)) { attempt.outcome = "running".into(); }
    }
}

pub(crate) fn attempt_json(a: RecordedAttempt) -> Value {
    let rates: Option<Vec<_>> = a.phases.iter().map(|phase| phase.rate).collect();
    let entry = reviewed::find(&a.question);
    let change = rates.filter(|_| a.readable && a.outcome == "complete" && a.in_time())
        .zip(entry.as_ref()).and_then(|(rates, entry)| change(&entry.scenario.phases, &rates));
    json!({
        "kind": entry.map(|entry| reviewed::kind(&entry.scenario).id()),
        "session": a.session, "number": a.number, "day": a.day, "engine": a.engine,
        "question": a.question, "scenario": a.scenario, "replicate": a.replicate,
        "reason": a.reason, "reason_value": a.reason_value, "outcome": a.outcome,
        "cause": a.cause, "used_ms": a.used_ms, "readable": a.readable,
        "change": change.map(|c| json!({ "low": c.low, "middle": c.middle, "high": c.high })),
        "computer": a.class.map(|c| json!({ "isa": c.isa, "cores": c.cores, "threads": c.threads,
            "memory_gib": c.memory_gib })),
        "phases": a.phases.into_iter().map(|p| json!({
            "workload": p.workload, "metric": p.metric, "repetitions": p.repetitions,
            "median": p.rate.map(|r| r.median), "minimum": p.rate.map(|r| r.minimum),
            "spread": p.rate.map(|r| r.spread),
        })).collect::<Vec<_>>(),
    })
}

fn start(tx: &Transaction, session: u32, number: u32, run: &NextRun, class: Option<&Class>) -> Result<(), StoreError> {
    if !reviewed::accepts_deadline(&run.question, run.upper_ms) { return Err(StoreError::InvalidRecord); }
    let manifest = run.scenario.manifest();
    let scenario = identity::scenario_content_reference(&run.scenario).ok_or(StoreError::InvalidRecord)?;
    let (reason, reason_value) = reason_keys(run.reason);
    tx.execute("INSERT INTO attempt VALUES(?1,?2,date('now'),?3,?4,?5,?6,?7,?8,'interrupted',NULL,NULL,?9,?10,?11,?12)",
        params![session, number, engine_version(), run.question, scenario, manifest.replicate,
            reason, reason_value, class.map(|c| &c.isa), class.map(|c| c.cores), class.map(|c| c.threads),
            class.map(|c| c.memory_gib)])?;
    for (index, phase) in manifest.phases.iter().enumerate() {
        let workload = identity::workload_id(phase.workload).ok_or(StoreError::InvalidRecord)?;
        tx.execute("INSERT INTO attempt_phase(session,number,phase,workload) VALUES(?1,?2,?3,?4)",
            params![session, number, index as i64, workload])?;
    }
    Ok(())
}

fn finish(tx: &Transaction, session: u32, number: u32, attempt: &Attempt, stop: Option<End>,
    discard: bool) -> Result<(), StoreError> {
    let scenario = &attempt.run.scenario;
    let stopped = if discard && matches!(attempt.outcome, Outcome::Complete(_) | Outcome::Unmeasured(_)
        | Outcome::Stopped(StopReason::Deadline) | Outcome::Failed(ExecError::Stopped(StopReason::Deadline))) {
        Some(Outcome::Stopped(StopReason::Cancelled))
    } else {
        attempt.measurement_stop(stop).map(Outcome::Stopped)
    };
    let result = stopped.as_ref().unwrap_or(&attempt.outcome);
    let (outcome, cause) = outcome_keys(result, stop);
    // Keep diagnostic failures local and distinguishable from ordinary negative evidence.
    let withheld = cause.filter(|_| discard && outcome == "failed").map(|why| format!("{WITHHELD}{why}"));
    let cause = withheld.as_deref().or(cause);
    let used_ms = u32::try_from(attempt.used.as_millis()).map_err(|_| StoreError::InvalidRecord)?;
    let changed = tx.execute("UPDATE attempt SET outcome=?3,cause=?4,used_ms=?5
        WHERE session=?1 AND number=?2 AND outcome='interrupted'",
        params![session, number, outcome, cause, used_ms])?;
    if changed != 1 {
        return Err(StoreError::InvalidRecord);
    }
    let measured = match result {
        Outcome::Complete(phases) | Outcome::Unmeasured(phases) => phases.as_slice(),
        _ => &[],
    };
    if outcome == "complete" {
        measured_answer(&scenario.manifest().phases, measured).ok_or(StoreError::InvalidRecord)?;
    } else if !measured.is_empty() && (!session_shape(&scenario.manifest().phases, measured)
        || measured.iter().all(|p| p.rate.is_some()) || measured.iter().any(|p| p.rate.is_some_and(|r| !r.is_valid()))) {
        return Err(StoreError::InvalidRecord);
    }
    for phase in measured {
        let metric = identity::phase_metric(scenario, phase.phase_index, phase.metric)
            .ok_or(StoreError::InvalidRecord)?;
        tx.execute("UPDATE attempt_phase SET metric=?4,median=?5,minimum=?6,spread=?7,repetitions=?8
            WHERE session=?1 AND number=?2 AND phase=?3",
            params![session, number, phase.phase_index as i64, metric.metric, phase.rate.map(|r| r.median),
                phase.rate.map(|r| r.minimum), phase.rate.map(|r| r.spread), phase.repetitions])?;
    }
    Ok(())
}

pub struct ExperimentStore {
    conn: Connection,
}

/// One session while it runs. It serves a single session: attempts must follow
/// each other from one, so a second session is refused at its first attempt.
pub struct Recording<'a> {
    store: &'a mut ExperimentStore,
    /// Session and number of the latest attempt; `None` before the first.
    latest: Option<(u32, u32)>,
    // Bind the end event to both the run and its committed attempt and phases.
    pending: Option<(NextRun, RecordedAttempt)>,
    class: Option<Class>,
}

impl Recording<'_> {
    /// Session and number of the latest attempt.
    pub fn latest(&self) -> Option<(u32, u32)> { self.latest }

    /// Keep one step of `run_session`. An attempt is written when it starts, so
    /// that it survives a crash, and completed when it ends. On an error the
    /// step was not kept.
    pub fn observe(&mut self, progress: Progress<'_>) -> Result<(), StoreError> {
        self.record(progress, false)
    }

    pub(crate) fn record(&mut self, progress: Progress<'_>, discard: bool) -> Result<(), StoreError> {
        let tx = self.store.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (latest, pending) = match progress {
            Progress::Started { number, run } => {
                if self.pending.is_some() { return Err(StoreError::InvalidRecord); }
                let session = match self.latest {
                    Some((session, last)) if last.checked_add(1) == Some(number) => session,
                    Some(_) => return Err(StoreError::InvalidRecord),
                    None if number != 1 => return Err(StoreError::InvalidRecord),
                    None => tx.query_row("INSERT INTO session_counter VALUES(1,1)
                        ON CONFLICT(slot) DO UPDATE SET last=last+1 RETURNING last", [], |r| r.get(0))?,
                };
                start(&tx, session, number, run, self.class.as_ref())?;
                let saved = ExperimentStore::pending(&tx, session, number)?;
                ((session, number), Some((run.clone(), saved)))
            }
            Progress::Ended { attempt, stop } => {
                let (run, saved) = self.pending.as_ref().ok_or(StoreError::InvalidRecord)?;
                let (session, number) = (saved.session, saved.number);
                if run != &attempt.run || *saved != ExperimentStore::pending(&tx, session, number)? {
                    return Err(StoreError::InvalidRecord);
                }
                finish(&tx, session, number, attempt, stop, discard)?;
                ((session, number), None)
            }
        };
        tx.commit()?;
        self.pending = pending;
        self.latest = Some(latest);
        Ok(())
    }
}

impl ExperimentStore {
    /// Initializes an empty database; any other existing content is refused.
    pub fn open(mut conn: Connection) -> Result<Self, StoreError> {
        initialize_erasable(&mut conn, APP_ID, &SCHEMA)?;
        Ok(Self { conn })
    }

    /// To look only: nothing is written or created. `None` when there is no file.
    pub fn open_to_read(path: &std::path::Path) -> Result<Option<Self>, StoreError> {
        let Some(conn) = crate::open_read_only(path).map_err(|()| StoreError::Unavailable)? else {
            return Ok(None);
        };
        check_schema(&conn, APP_ID, &SCHEMA)?;
        Ok(Some(Self { conn }))
    }

    /// Record one session on a computer of this class. It takes its number at its first attempt.
    pub fn recording(&mut self, class: Option<Class>) -> Recording<'_> {
        Recording { store: self, latest: None, pending: None, class }
    }

    /// At most `limit` attempts, newest first; with `before` (session and
    /// number) only those that come before that attempt.
    pub fn newest(&self, before: Option<(u32, u32)>, limit: u32) -> Result<Vec<RecordedAttempt>, StoreError> {
        let (session, number) = before.unzip();
        self.select("WHERE ?1 IS NULL OR (session,number)<(?1,?2) ORDER BY session DESC,number DESC LIMIT ?3",
            params![session, number, limit])
    }

    /// Every recorded attempt, of all engine versions, in order.
    fn attempts(&self) -> Result<Vec<RecordedAttempt>, StoreError> {
        self.select("ORDER BY session,number", [])
    }

    fn select(&self, clause: &str, values: impl Params) -> Result<Vec<RecordedAttempt>, StoreError> {
        // One snapshot for both tables.
        let tx = self.conn.unchecked_transaction()?;
        Self::select_in(&tx, clause, values)
    }

    // A different attempt may legitimately be deleted while this one runs.
    fn pending(tx: &Transaction, session: u32, number: u32) -> Result<RecordedAttempt, StoreError> {
        Self::select_in(tx, "WHERE session=?1 AND number=?2", [session, number])?
            .pop().filter(|a| a.readable).ok_or(StoreError::InvalidRecord)
    }

    fn select_in(tx: &Transaction, clause: &str, values: impl Params) -> Result<Vec<RecordedAttempt>, StoreError> {
        let mut attempts = tx.prepare(&format!("SELECT session,number,day,engine,question,scenario,replicate,
            reason,reason_value,outcome,cause,used_ms,isa,cores,threads,memory_gib FROM attempt {clause}"))?
            .query_map(values, |r| Ok(RecordedAttempt { session: r.get(0)?, number: r.get(1)?,
                day: r.get(2)?, engine: r.get(3)?, question: r.get(4)?, scenario: r.get(5)?,
                replicate: r.get(6)?, reason: r.get(7)?, reason_value: r.get(8)?, outcome: r.get(9)?,
                cause: r.get(10)?, used_ms: r.get(11)?,
                class: r.get::<_, Option<String>>(12)?.map(|isa| Ok::<_, rusqlite::Error>(Class { isa,
                    cores: r.get(13)?, threads: r.get(14)?, memory_gib: r.get(15)? })).transpose()?,
                readable: false, phases: vec![] }))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut phases = tx.prepare("SELECT workload,metric,median,minimum,spread,repetitions,phase
            FROM attempt_phase WHERE session=?1 AND number=?2 ORDER BY phase")?;
        for attempt in &mut attempts {
            attempt.readable = known_keys(attempt);
            let mut index = 0i64;
            attempt.phases = phases.query_map([attempt.session, attempt.number], |r| {
                attempt.readable &= r.get::<_, i64>(6)? == index;
                index += 1;
                let rate = match (r.get(2)?, r.get(3)?, r.get(4)?) {
                    (Some(median), Some(minimum), Some(spread)) => Some(RateSummary { median, minimum, spread }),
                    _ => None,
                };
                Ok(RecordedPhase { workload: r.get(0)?, metric: r.get(1)?, rate, repetitions: r.get(5)? })
            })?.collect::<Result<_, _>>()?;
            attempt.readable &= matches_plan(attempt);
        }
        Ok(attempts)
    }

    /// Session and number of the first attempt that blocks `earlier`.
    pub fn unreadable(&self) -> Result<Option<(u32, u32)>, StoreError> {
        Ok(self.attempts()?.iter().find(|a| !a.readable).map(|a| (a.session, a.number)))
    }

    pub fn totals(&self) -> Result<Totals, StoreError> {
        Ok(self.conn.query_row("SELECT
            count(*) FILTER (WHERE outcome='complete'), count(*) FILTER (WHERE outcome='unmeasured'),
            count(*) FILTER (WHERE outcome='failed'), count(*) FILTER (WHERE outcome='stopped'),
            count(*) FILTER (WHERE outcome='interrupted') FROM attempt", [], |r| Ok(Totals { complete: r.get(0)?,
                unmeasured: r.get(1)?, failed: r.get(2)?, stopped: r.get(3)?, interrupted: r.get(4)? }))?)
    }

    /// Every attempt, in order, as input for the next session and for
    /// `examined`. An unreadable one is refused: it may hold a result that
    /// would change the choice.
    pub fn earlier(&self) -> Result<Vec<Earlier>, StoreError> {
        self.history(|_| true)
    }

    /// The desktop can reuse evidence only for a known matching class.
    pub(crate) fn earlier_for(&self, current: Option<&Class>) -> Result<Vec<Earlier>, StoreError> {
        self.history(|past| current.is_some() && past == current)
    }

    fn history(&self, compatible: impl Fn(Option<&Class>) -> bool) -> Result<Vec<Earlier>, StoreError> {
        self.attempts()?.into_iter().map(|a| {
            if !a.readable { return Err(StoreError::InvalidRecord); }
            let result = match (a.outcome.as_str(), a.cause.as_deref()) {
                _ if a.withheld_failure().is_some() => EarlierResult::Cancelled,
                ("complete", _) if a.in_time() => EarlierResult::Complete(a.phases.iter().map(|p| p.rate)
                    .collect::<Option<_>>().ok_or(StoreError::InvalidRecord)?),
                ("stopped", Some(cause)) if OUTSIDE_STOPS.contains(&cause) => EarlierResult::Cancelled,
                _ => EarlierResult::Unsuccessful,
            };
            // Keep the ordinal across classes, as for another engine version. The stored row is unchanged.
            let engine = if compatible(a.class.as_ref()) { a.engine } else { String::new() };
            Ok(Earlier { session: a.session, engine, question: a.question,
                replicate: a.replicate, result })
        }).collect()
    }

    /// Everything that is recorded, as one JSON document. The same content
    /// gives the same text.
    pub fn export(&self) -> Result<String, StoreError> { self.export_during(None) }

    /// The same while this attempt (session and number) is `running`.
    pub(crate) fn export_during(&self, unfinished: Option<(u32, u32)>) -> Result<String, StoreError> {
        let mut attempts = self.attempts()?;
        name_running(&mut attempts, unfinished);
        let attempts: Vec<_> = attempts.into_iter().map(attempt_json).collect();
        Ok(format!("{:#}\n", json!({ "format": EXPORT_FORMAT, "attempts": attempts })))
    }

    /// Returns how many attempts were removed. The session counter stays, so
    /// that a later session never gets the number of a deleted one. On an error
    /// nothing was removed.
    pub fn delete(&mut self, what: Deletion) -> Result<usize, StoreError> {
        let (session, number) = match what {
            Deletion::Attempt { session, number } => (Some(session), Some(number)),
            Deletion::Session(session) => (Some(session), None),
            Deletion::Everything => (None, None),
        };
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut removed = 0;
        for table in ["attempt_phase", "attempt"] {
            removed = tx.execute(&format!("DELETE FROM {table}
                WHERE (?1 IS NULL OR session=?1) AND (?2 IS NULL OR number=?2)"), params![session, number])?;
        }
        tx.commit()?;
        Ok(removed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::workload_measurement::MeasurementStore;
    use autoference_core::workload::executor::PhaseMeasurement;
    use autoference_core::workload::session::{examined, plan_next, Authorization, Candidate, Examined,
        NothingToRun, SessionReport};
    use autoference_core::workload::{Arrival, DeclaredEnvironment, Envelope, Locality, Metric, Phase,
        PlanError, Scenario, ScenarioFamily, Workload, SCENARIO_VERSION};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    pub(crate) struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    impl Dir {
        pub(crate) fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!("autoference-er-{}-{}",
                std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        pub(crate) fn file(&self) -> PathBuf { self.0.join("record.sqlite3") }
    }

    pub(crate) fn open(path: &Path) -> ExperimentStore {
        ExperimentStore::open(Connection::open(path).unwrap()).unwrap()
    }

    /// Integer work, then memory reads.
    fn candidate(seed: u64) -> Candidate {
        let phase = |workload, start_ms, working_set_bytes, locality, depends_on| Phase {
            workload, generator_version: workload.definition().generator_version, depends_on, start_ms, duration_ms: 100, max_units: 4096,
            workers: 1, working_set_bytes, locality, arrival: Arrival::FixedWork };
        Candidate { upper_ms: 10, scenario: Scenario { version: SCENARIO_VERSION,
            family: ScenarioFamily::Component, seed, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![phase(Workload::CpuInteger, 0, 0, Locality::None, vec![]),
                phase(Workload::MemoryAccess, 100, 1 << 16, Locality::Sequential, vec![0])],
            envelope: Envelope { max_elapsed_ms: 1000, max_workers: 1,
                max_working_set_bytes: 1 << 20, max_work_units: 1 << 16 } } }
    }

    fn phases(median: f64) -> Vec<PhaseMeasurement> {
        [Metric::CorrectWorkPerSecond, Metric::BytesPerSecond].into_iter().enumerate()
            .map(|(phase_index, metric)| PhaseMeasurement { phase_index, metric, correct_units: 4096,
                repetitions: 5, first_pass_ns: Some(1),
                rate: Some(RateSummary { median, minimum: median * 0.99, spread: median * 0.02 }) })
            .collect()
    }

    /// A session of at most `runs` attempts with invented outcomes.
    pub(crate) fn session(candidates: &[Candidate], earlier: &[Earlier], runs: u32, end: End,
        mut outcome: impl FnMut(&NextRun) -> Outcome) -> SessionReport {
        let authorization = Authorization::new(Duration::from_secs(60), runs, 1, 1).unwrap();
        let mut attempts = vec![];
        while let Ok(run) = plan_next(candidates, earlier, &attempts,
            authorization.remaining(Duration::ZERO, attempts.len()), 0) {
            let outcome = outcome(&run);
            attempts.push(Attempt { run, outcome, used: Duration::from_millis(7) });
        }
        SessionReport { attempts, end }
    }

    /// Feed a finished session to the store as a running one would.
    pub(crate) fn record(store: &mut ExperimentStore, report: &SessionReport) -> Result<u32, StoreError> {
        let mut recording = store.recording(None);
        for (number, attempt) in (1..).zip(&report.attempts) {
            recording.observe(Progress::Started { number, run: &attempt.run })?;
            let cancelled = attempt.outcome == Outcome::Stopped(StopReason::Cancelled);
            recording.observe(Progress::Ended { attempt, stop: cancelled.then_some(report.end) })?;
        }
        Ok(recording.latest.unwrap().0)
    }

    pub(crate) const DONE: End = End::Planner(NothingToRun::RunsUsed);

    fn quiet(runs: u32, earlier: &[Earlier]) -> SessionReport {
        session(&[candidate(0)], earlier, runs, DONE, |_| Outcome::Complete(phases(100.0)))
    }

    #[test]
    fn every_attempt_keeps_the_class_of_its_computer() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let class = Class { isa: "x86_64".into(), cores: 8, threads: 16, memory_gib: 32 };
        let report = quiet(2, &[]);
        for class in [Some(class.clone()), None] {
            let mut recording = store.recording(class);
            for (number, attempt) in (1..).zip(&report.attempts) {
                recording.observe(Progress::Started { number, run: &attempt.run }).unwrap();
                recording.observe(Progress::Ended { attempt, stop: None }).unwrap();
            }
        }
        let classes: Vec<_> = store.attempts().unwrap().into_iter().map(|attempt| attempt.class).collect();
        assert_eq!(classes, [Some(class.clone()), Some(class.clone()), None, None]);
        let matching = store.earlier_for(Some(&class)).unwrap();
        assert_eq!(examined(&candidate(0), &matching), Examined::Partly);
        assert!(matching[2..].iter().all(|a| a.engine.is_empty()));
        let other = Class { threads: 32, ..class };
        for current in [None, Some(&other)] {
            let history = store.earlier_for(current).unwrap();
            assert!(history.iter().all(|a| a.engine.is_empty()));
            assert_eq!(examined(&candidate(0), &history), Examined::NotYet);
            let fresh = quiet(1, &history);
            assert_eq!(fresh.attempts[0].run.scenario.manifest().replicate, 2);
            assert_eq!(fresh.attempts[0].run.reason, Reason::NeverMeasured);
        }
        let first = attempt_json(store.attempts().unwrap().remove(0));
        assert_eq!(first["computer"], json!({ "isa": "x86_64", "cores": 8, "threads": 16, "memory_gib": 32 }));
    }

    #[test]
    fn totals_count_every_outcome() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        assert_eq!(store.totals().unwrap(), Totals::default());
        let mut outcomes = [Outcome::Complete(phases(100.0)), Outcome::Complete(phases(100.0)),
            Outcome::Unmeasured(vec![]), Outcome::Failed(ExecError::Repetitions),
            Outcome::Stopped(StopReason::Cancelled)].into_iter();
        record(&mut store, &session(&[candidate(0), candidate(1)], &[], 5, DONE, |_| outcomes.next().unwrap())).unwrap();
        let totals = Totals { complete: 2, unmeasured: 1, failed: 1, stopped: 1, interrupted: 0 };
        assert_eq!(store.totals().unwrap(), totals);
        store.conn.execute("UPDATE attempt SET outcome='interrupted',cause=NULL,used_ms=NULL WHERE number=5", []).unwrap();
        assert_eq!(store.totals().unwrap(), Totals { stopped: 0, interrupted: 1, ..totals });
    }

    #[test]
    fn every_kind_of_attempt_round_trips_after_reopening() {
        let dir = Dir::new();
        let mut cases = vec![
            (Outcome::Complete(phases(100.0)), DONE, "complete", None),
            (Outcome::Unmeasured(phases(1.0).into_iter().map(|p| PhaseMeasurement { rate: None, ..p }).collect()),
                DONE, "unmeasured", None),
            (Outcome::Failed(ExecError::Repetitions), DONE, "failed", Some("repetitions")),
            (Outcome::Failed(ExecError::Unsupported { phase: 0 }), DONE, "failed", Some("unsupported")),
            (Outcome::Failed(ExecError::OverCeiling { phase: 0 }), DONE, "failed", Some("over-ceiling")),
            (Outcome::Failed(ExecError::Overlap { phase: 0 }), DONE, "failed", Some("overlap")),
            (Outcome::Failed(ExecError::Allocation { phase: 0 }), DONE, "failed", Some("allocation")),
            (Outcome::Failed(ExecError::Plan(PlanError::Index)), DONE, "failed", Some("plan")),
            (Outcome::Failed(ExecError::IncorrectOutput { phase: 0, ordinal: 0 }), DONE,
                "failed", Some("incorrect-output")),
            (Outcome::Stopped(StopReason::Deadline), DONE, "stopped", Some("deadline")),
            (Outcome::Stopped(StopReason::ProtocolFault), DONE, "stopped", Some("protocol-fault")),
            (Outcome::Stopped(StopReason::ControllerLost), DONE, "stopped", Some("controller-lost")),
            (Outcome::Stopped(StopReason::Cancelled), DONE, "stopped", Some("cancelled")),
            (Outcome::Stopped(StopReason::Cancelled), End::StoppedByPerson, "stopped", Some("person")),
            (Outcome::Stopped(StopReason::Cancelled), End::StoppedByGuard(GuardStop::NoReading),
                "stopped", Some("no-reading")),
        ];
        cases.extend([
            (SafetyRefusal::InvalidPolicy, "invalid-policy"),
            (SafetyRefusal::StaleOrFuture, "stale-or-future-reading"),
            (SafetyRefusal::MissingRam, "missing-memory"),
            (SafetyRefusal::InvalidRam, "invalid-memory"),
            (SafetyRefusal::RamReserve, "memory-reserve"),
            (SafetyRefusal::MissingCpuTemperature, "missing-cpu-temperature"),
            (SafetyRefusal::InvalidCpuTemperature, "invalid-cpu-temperature"),
            (SafetyRefusal::CpuTemperature, "cpu-temperature"),
            (SafetyRefusal::MissingPressure, "missing-pressure"),
            (SafetyRefusal::InvalidPressure, "invalid-pressure"),
            (SafetyRefusal::MemoryPressure, "memory-pressure"),
            (SafetyRefusal::IoPressure, "io-pressure"),
            (SafetyRefusal::MissingSwap, "missing-swap"),
            (SafetyRefusal::SwapCounterRegression, "swap-counter-regression"),
            (SafetyRefusal::SwapActivity, "swap-activity"),
            (SafetyRefusal::AcceleratorUnverified, "accelerator-unverified"),
        ].map(|(refusal, key)| (Outcome::Stopped(StopReason::Cancelled),
            End::StoppedByGuard(GuardStop::Refused(refusal)), "stopped", Some(key))));
        let mut expected = vec![];
        for (number, (outcome, end, key, cause)) in (1..).zip(cases) {
            let report = session(&[candidate(0)], &[], 1, end, |_| outcome.clone());
            assert_eq!(record(&mut open(&dir.file()), &report), Ok(number));
            expected.push((report, key, cause));
        }
        let stored = open(&dir.file()).attempts().unwrap();
        assert_eq!(stored.len(), expected.len());
        for ((session, stored), (report, key, cause)) in (1..).zip(&stored).zip(&expected) {
            let run = &report.attempts[0].run;
            assert_eq!((stored.session, stored.number, stored.replicate, stored.used_ms), (session, 1, 0, Some(7)));
            assert!(stored.readable);
            assert_eq!((stored.outcome.as_str(), stored.cause.as_deref()), (*key, *cause));
            assert_eq!((stored.reason.as_str(), stored.reason_value), ("never-measured", None));
            assert_eq!((&stored.question, &stored.engine), (&run.question, &engine_version()));
            assert_eq!(Some(&stored.scenario), identity::scenario_content_reference(&run.scenario).as_ref());
            assert_eq!(stored.day.len(), 10);
            assert_eq!(stored.phases.iter().map(|p| p.workload.as_str()).collect::<Vec<_>>(),
                ["cpu-integer", "memory-access"]);
            let measured = matches!(*key, "complete" | "unmeasured");
            assert_eq!(stored.phases[1].metric.as_deref(), measured.then_some("byte-rate"));
            assert_eq!(stored.phases[0].repetitions, measured.then_some(5));
            assert_eq!(stored.phases[0].rate, (*key == "complete").then_some(
                RateSummary { median: 100.0, minimum: 99.0, spread: 2.0 }));
        }
    }

    #[test]
    fn a_result_that_cannot_be_kept_is_an_error_and_leaves_the_attempt_interrupted() {
        let mut short = phases(100.0);
        short[1].repetitions = 1;
        let mut extra = phases(100.0);
        extra[1].correct_units += 1;
        let mut wrong_metric = phases(100.0);
        wrong_metric[1].metric = Metric::AccessLatencyNs;
        for bad in [short, extra, wrong_metric, phases(f64::INFINITY), phases(-1.0), vec![], phases(100.0)[..1].to_vec()] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            let mut report = quiet(3, &[]);
            report.attempts[1].outcome = Outcome::Complete(bad);
            assert!(record(&mut store, &report).is_err());
            let stored = store.attempts().unwrap();
            assert_eq!(stored.iter().map(|a| (a.number, a.outcome.as_str())).collect::<Vec<_>>(),
                [(1, "complete"), (2, "interrupted")]);
            assert!(stored[1].phases.iter().all(|p| p.metric.is_none() && p.rate.is_none()));
        }
    }

    #[test]
    fn a_locked_database_refuses_the_attempt_before_it_runs() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        store.conn.busy_timeout(Duration::ZERO).unwrap();
        let other = Connection::open(dir.file()).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let report = quiet(1, &[]);
        let started = Progress::Started { number: 1, run: &report.attempts[0].run };
        let mut recording = store.recording(None);
        assert_eq!(recording.observe(started), Err(StoreError::Unavailable));
        other.execute_batch("ROLLBACK").unwrap();
        assert_eq!(recording.observe(started), Ok(()));
        assert_eq!(recording.latest, Some((1, 1)));
    }

    #[test]
    fn a_step_whose_commit_fails_is_not_kept_and_can_be_repeated() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        store.conn.busy_timeout(Duration::ZERO).unwrap();
        // A reader lets the write begin and refuses its commit.
        let reader = Connection::open(dir.file()).unwrap();
        reader.execute_batch("BEGIN").unwrap();
        reader.query_row("SELECT count(*) FROM attempt", [], |r| r.get::<_, i64>(0)).unwrap();
        let report = quiet(1, &[]);
        let started = Progress::Started { number: 1, run: &report.attempts[0].run };
        let mut recording = store.recording(None);
        assert_eq!(recording.observe(started), Err(StoreError::Unavailable));
        assert_eq!(recording.latest, None);
        reader.execute_batch("ROLLBACK").unwrap();
        assert_eq!(recording.observe(started), Ok(()));
        assert_eq!(recording.latest, Some((1, 1)));

        let ended = Progress::Ended { attempt: &report.attempts[0], stop: None };
        reader.execute_batch("BEGIN").unwrap();
        reader.query_row("SELECT count(*) FROM attempt", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(recording.observe(ended), Err(StoreError::Unavailable));
        reader.execute_batch("ROLLBACK").unwrap();
        assert_eq!(recording.observe(ended), Ok(()));
        assert_eq!(store.totals().unwrap().complete, 1);
    }

    #[test]
    fn deleting_the_running_attempt_makes_its_end_an_error() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(1, &[]);
        let attempt = &report.attempts[0];
        let mut recording = store.recording(None);
        recording.observe(Progress::Started { number: 1, run: &attempt.run }).unwrap();
        assert_eq!(open(&dir.file()).delete(Deletion::Everything), Ok(1));
        assert_eq!(recording.observe(Progress::Ended { attempt, stop: None }), Err(StoreError::InvalidRecord));
        assert_eq!(store.attempts(), Ok(vec![]));
    }

    #[test]
    fn an_attempt_that_never_ended_stays_interrupted_and_counts_as_a_failure() {
        let dir = Dir::new();
        let report = quiet(1, &[]);
        open(&dir.file()).recording(None)
            .observe(Progress::Started { number: 1, run: &report.attempts[0].run }).unwrap();

        let mut store = open(&dir.file());
        let stored = store.newest(None, 9).unwrap();
        assert_eq!((stored.len(), stored[0].outcome.as_str(), stored[0].readable), (1, "interrupted", true));
        assert_eq!((stored[0].cause.as_deref(), stored[0].used_ms), (None, None));
        assert_eq!(stored[0].phases.iter().map(|p| p.workload.as_str()).collect::<Vec<_>>(),
            ["cpu-integer", "memory-access"]);
        let earlier = store.earlier().unwrap();
        assert_eq!(earlier[0].result, EarlierResult::Unsuccessful);
        // The next session tries it once more, with another replicate.
        let next = session(&[candidate(0)], &earlier, 9, DONE, |_| Outcome::Failed(ExecError::Repetitions));
        assert_eq!(next.attempts.len(), 1);
        assert_eq!(next.attempts[0].run.scenario.manifest().replicate, 1);
        assert_eq!(record(&mut store, &next), Ok(2));
    }

    #[test]
    fn measurement_deadline_and_guard_are_rechecked_before_writing_rates() {
        for (used, stop, cause) in [
            (10, None, "deadline"),
            (7, Some(End::StoppedByGuard(GuardStop::NoReading)), "no-reading"),
            (10, Some(End::StoppedByGuard(GuardStop::NoReading)), "no-reading"),
        ] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            let mut attempt = quiet(1, &[]).attempts.remove(0);
            attempt.used = Duration::from_millis(used);
            let mut recording = store.recording(None);
            recording.observe(Progress::Started { number: 1, run: &attempt.run }).unwrap();
            recording.observe(Progress::Ended { attempt: &attempt, stop }).unwrap();
            let saved = store.attempts().unwrap().remove(0);
            assert_eq!(saved.cause.as_deref(), Some(cause));
            assert!(saved.readable && saved.phases.iter().all(|p| p.rate.is_none() && p.metric.is_none()));
        }
    }

    #[test]
    fn measurement_deadline_prevents_reuse_without_erasing_history() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let entry = reviewed::candidates(reviewed::KINDS[0]).remove(0);
        let limit = entry.upper_ms;
        let report = session(&[entry], &[], 1, DONE, |run| {
            let mut measured = phases(100.0).remove(0);
            measured.correct_units = run.scenario.manifest().phases[0].max_units;
            Outcome::Complete(vec![measured])
        });
        let mut changed = report.attempts[0].run.clone();
        changed.upper_ms -= 1;
        assert_eq!(store.recording(None).observe(Progress::Started { number: 1, run: &changed }),
            Err(StoreError::InvalidRecord));
        record(&mut store, &report).unwrap();
        assert!(crate::contribution::preview(&store.attempts().unwrap()[0]).is_ok());
        store.conn.execute("UPDATE attempt SET used_ms=?1", [u32::try_from(limit).unwrap()]).unwrap();
        let past = store.earlier().unwrap();
        assert_eq!(past[0].result, EarlierResult::Unsuccessful);
        let preview = crate::contribution::preview(&store.attempts().unwrap()[0]).unwrap();
        let content: Value = serde_json::from_str(preview.text()).unwrap();
        assert_eq!(content["outcome"], "over-time");
        assert_eq!(content["phases"], json!([]));
        let document: Value = serde_json::from_str(&store.export().unwrap()).unwrap();
        assert_eq!(document["attempts"][0]["used_ms"], limit);
        assert_eq!(document["attempts"][0]["phases"][0]["median"], 100.0);
        assert_eq!(store.delete(Deletion::Everything), Ok(1));
    }

    #[test]
    fn impossible_rates_leave_the_started_record_intact() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let mut report = quiet(1, &[]);
        let Outcome::Complete(measured) = &mut report.attempts[0].outcome else { panic!() };
        measured[0].rate.as_mut().unwrap().minimum = 1.0;
        assert_eq!(record(&mut store, &report), Err(StoreError::InvalidRecord));
        let attempts = store.attempts().unwrap();
        assert_eq!(attempts[0].outcome, "interrupted");
        assert!(attempts[0].phases.iter().all(|p| p.rate.is_none()));
    }

    #[test]
    fn only_the_started_run_can_end_even_for_the_same_question() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(2, &[]);
        let (first, next) = (&report.attempts[0], &report.attempts[1]);
        assert_eq!(first.run.question, next.run.question);
        assert_ne!(first.run.scenario, next.run.scenario);
        let mut recording = store.recording(None);
        recording.observe(Progress::Started { number: 1, run: &first.run }).unwrap();
        let mut wrong = next.clone();
        wrong.outcome = Outcome::Failed(ExecError::Repetitions);
        for attempt in [next, &wrong] {
            assert_eq!(recording.observe(Progress::Ended { attempt, stop: None }), Err(StoreError::InvalidRecord));
        }
        assert_eq!(recording.store.totals().unwrap().interrupted, 1);
        recording.observe(Progress::Ended { attempt: first, stop: None }).unwrap();
        recording.observe(Progress::Started { number: 2, run: &next.run }).unwrap();
        recording.observe(Progress::Ended { attempt: next, stop: None }).unwrap();
        assert_eq!(open(&dir.file()).totals().unwrap().complete, 2);
    }

    #[test]
    fn pending_recording_requires_a_first_attempt_before_a_second() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(1, &[]);
        let run = &report.attempts[0].run;
        let mut recording = store.recording(None);
        assert_eq!(recording.observe(Progress::Started { number: 2, run }), Err(StoreError::InvalidRecord));
        recording.observe(Progress::Started { number: 1, run }).unwrap();
        assert_eq!(recording.latest(), Some((1, 1)));
    }

    #[test]
    fn pending_recording_refuses_changes_to_the_attempt_or_its_phases() {
        let report = quiet(1, &[]);
        let attempt = &report.attempts[0];
        for change in [
            "UPDATE attempt SET engine='another'",
            "DELETE FROM attempt_phase WHERE phase=0",
            "UPDATE attempt_phase SET phase=9 WHERE phase=1",
            "UPDATE attempt SET replicate=replicate+1",
        ] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            let mut recording = store.recording(None);
            recording.observe(Progress::Started { number: 1, run: &attempt.run }).unwrap();
            let mut other = open(&dir.file());
            other.conn.execute_batch(change).unwrap();
            let before = other.export().unwrap();
            let ended = Progress::Ended { attempt, stop: None };
            assert_eq!(recording.observe(ended), Err(StoreError::InvalidRecord), "{change}");
            assert_eq!(recording.observe(ended), Err(StoreError::InvalidRecord));
            assert_eq!(other.export().unwrap(), before);
            assert_eq!(other.totals().unwrap().interrupted, 1);
            assert_eq!(other.delete(Deletion::Everything), Ok(1));
        }
    }

    #[test]
    fn pending_recording_allows_the_deletion_of_a_different_attempt() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(1, &[]);
        record(&mut store, &report).unwrap();
        let attempt = &report.attempts[0];
        let mut recording = store.recording(None);
        recording.observe(Progress::Started { number: 1, run: &attempt.run }).unwrap();
        assert_eq!(open(&dir.file()).delete(Deletion::Session(1)), Ok(1));
        recording.observe(Progress::Ended { attempt, stop: None }).unwrap();
        assert_eq!(store.totals().unwrap().complete, 1);
    }

    #[test]
    fn starting_another_run_cannot_displace_a_pending_attempt() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(2, &[]);
        let mut recording = store.recording(None);
        let first = &report.attempts[0];
        recording.observe(Progress::Started { number: 1, run: &first.run }).unwrap();
        let next = Progress::Started { number: 2, run: &report.attempts[1].run };
        assert_eq!(recording.observe(next), Err(StoreError::InvalidRecord));
        recording.observe(Progress::Ended { attempt: first, stop: None }).unwrap();
        assert_eq!(recording.observe(next), Ok(()));
    }

    #[test]
    fn one_session_cannot_be_recorded_twice() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(1, &[]);
        let attempt = &report.attempts[0];
        let started = Progress::Started { number: 1, run: &attempt.run };
        let ended = Progress::Ended { attempt, stop: None };
        let mut recording = store.recording(None);
        assert_eq!(recording.observe(ended), Err(StoreError::InvalidRecord));
        assert_eq!(recording.observe(started), Ok(()));
        assert!(recording.observe(started).is_err());
        assert_eq!(recording.observe(ended), Ok(()));
        assert_eq!(recording.observe(ended), Err(StoreError::InvalidRecord));
        assert!(recording.observe(started).is_err());
        assert_eq!(store.attempts().unwrap().len(), 1);
    }

    #[test]
    fn a_deleted_first_attempt_does_not_open_its_recording_to_a_second_session() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let report = quiet(1, &[]);
        let started = Progress::Started { number: 1, run: &report.attempts[0].run };
        let mut recording = store.recording(None);
        assert_eq!(recording.observe(started), Ok(()));
        recording.store.delete(Deletion::Everything).unwrap();
        assert_eq!(recording.observe(started), Err(StoreError::InvalidRecord));
    }

    #[test]
    fn the_listing_is_newest_first_and_continues_from_a_cursor() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        for _ in 0..2 { record(&mut store, &quiet(3, &[])).unwrap(); }
        let page = |before, limit| store.newest(before, limit).unwrap().iter()
            .map(|a| (a.session, a.number)).collect::<Vec<_>>();
        assert_eq!(page(None, 2), [(2, 3), (2, 2)]);
        assert_eq!(page(Some((2, 2)), 2), [(2, 1), (1, 3)]);
        assert_eq!(page(Some((1, 3)), 9), [(1, 2), (1, 1)]);
        assert_eq!(page(Some((1, 1)), 9), []);
        assert_eq!(page(None, 0), []);
        assert_eq!(store.newest(None, 1).unwrap()[0].phases.len(), 2);
    }

    #[test]
    fn a_database_that_cannot_be_written_is_refused_at_once() {
        let dir = Dir::new();
        drop(open(&dir.file()));
        let conn = Connection::open_with_flags(dir.file(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(ExperimentStore::open(conn).err(), Some(StoreError::Unavailable));

        let older = dir.0.join("measurements");
        drop(MeasurementStore::open(Connection::open(&older).unwrap()).unwrap());
        let conn = Connection::open_with_flags(older, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(MeasurementStore::open(conn).err(), Some(StoreError::Unavailable));
    }

    #[test]
    fn a_next_session_continues_until_the_question_is_examined_enough() {
        let dir = Dir::new();
        let judge = |store: &ExperimentStore| examined(&candidate(0), &store.earlier().unwrap());
        let mut store = open(&dir.file());
        assert_eq!(judge(&store), Examined::NotYet);
        record(&mut store, &quiet(2, &[])).unwrap();
        assert_eq!(judge(&store), Examined::Partly);
        drop(store);

        let mut store = open(&dir.file());
        let second = quiet(9, &store.earlier().unwrap());
        record(&mut store, &second).unwrap();
        let stored = store.attempts().unwrap();
        assert_eq!(stored.iter().map(|a| (a.session, a.replicate, a.reason_value)).collect::<Vec<_>>(),
            [(1, 0, None), (1, 1, Some(1.0)), (2, 2, Some(2.0))]);
        assert_eq!(judge(&store), Examined::Enough);
        assert!(quiet(9, &store.earlier().unwrap()).attempts.is_empty());

        store.conn.execute("UPDATE attempt SET engine='0.0.0'", []).unwrap();
        assert_eq!(judge(&store), Examined::Partly);
        assert_eq!(store.attempts().unwrap().len(), 3);
        assert_eq!(quiet(9, &store.earlier().unwrap()).attempts.len(), 3);
    }

    #[test]
    fn an_unreadable_attempt_is_listed_blocks_only_the_planner_and_can_be_deleted() {
        for change in ["reason='other'", "outcome='other'", "cause='other'", "cause='overlap'"] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            record(&mut store, &quiet(1, &[])).unwrap();
            record(&mut store, &session(&[candidate(0)], &[], 1, End::StoppedByPerson,
                |_| Outcome::Stopped(StopReason::Cancelled))).unwrap();
            store.conn.execute_batch(&format!(
                "PRAGMA ignore_check_constraints=ON; UPDATE attempt SET {change} WHERE session=2;")).unwrap();
            assert_eq!(store.newest(None, 9).unwrap().iter().map(|a| (a.session, a.readable)).collect::<Vec<_>>(),
                [(2, false), (1, true)], "{change}");
            assert_eq!(store.earlier(), Err(StoreError::InvalidRecord), "{change}");
            assert_eq!(store.earlier_for(None), Err(StoreError::InvalidRecord), "{change}");
            let document: serde_json::Value = serde_json::from_str(&store.export().unwrap()).unwrap();
            assert_eq!(document["attempts"][1]["readable"], false);
            assert_eq!(store.delete(Deletion::Attempt { session: 2, number: 1 }), Ok(1));
            assert_eq!(store.earlier().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_varying_result_is_repeated_in_the_next_session_with_that_reason() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let mut varying = phases(100.0);
        varying[0].rate = Some(RateSummary { median: 100.0, minimum: 80.0, spread: 50.0 });
        record(&mut store, &session(&[candidate(0)], &[], 1, DONE, |_| Outcome::Complete(varying.clone()))).unwrap();
        let second = quiet(2, &store.earlier().unwrap());
        record(&mut store, &second).unwrap();
        assert_eq!(store.attempts().unwrap().iter().map(|a| (a.reason.as_str(), a.reason_value)).collect::<Vec<_>>(),
            [("never-measured", None), ("high-spread", Some(0.5)), ("replication", Some(2.0))]);
    }

    #[test]
    fn a_write_ahead_log_that_cannot_be_ended_is_refused() {
        let dir = Dir::new();
        drop(open(&dir.file()));
        let other = Connection::open(dir.file()).unwrap();
        other.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
        other.query_row("SELECT count(*) FROM attempt", [], |_| Ok(())).unwrap();
        let conn = Connection::open(dir.file()).unwrap();
        conn.busy_timeout(Duration::ZERO).unwrap();
        assert_eq!(ExperimentStore::open(conn).err(), Some(StoreError::Unavailable));
    }

    #[test]
    fn failures_and_stops_are_loaded_as_what_they_were() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        for (outcome, end) in [
            (Outcome::Stopped(StopReason::Cancelled), End::StoppedByPerson),
            (Outcome::Stopped(StopReason::Cancelled),
                End::StoppedByGuard(GuardStop::Refused(SafetyRefusal::CpuTemperature))),
            (Outcome::Stopped(StopReason::Deadline), DONE),
            (Outcome::Failed(ExecError::Repetitions), DONE),
            (Outcome::Unmeasured(vec![]), DONE),
        ] {
            record(&mut store, &session(&[candidate(0)], &[], 1, end, |_| outcome.clone())).unwrap();
        }
        assert_eq!(store.earlier().unwrap().into_iter().map(|e| e.result).collect::<Vec<_>>(),
            [EarlierResult::Cancelled, EarlierResult::Cancelled, EarlierResult::Unsuccessful,
                EarlierResult::Unsuccessful, EarlierResult::Unsuccessful]);
    }

    #[test]
    fn untagged_measurements_reserve_ordinals_but_cannot_settle_a_new_build() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        record(&mut store, &quiet(2, &[])).unwrap();
        let second = quiet(1, &store.earlier().unwrap());
        record(&mut store, &second).unwrap();
        let version = engine_version();
        let (legacy, _) = version.split_once("+opt-").unwrap();
        store.conn.execute("UPDATE attempt SET engine=?1", [legacy]).unwrap();
        let history = store.earlier().unwrap();
        assert_eq!(examined(&candidate(0), &history), Examined::Partly);
        let fresh = quiet(1, &history);
        assert_eq!(fresh.attempts[0].run.reason, Reason::NeverMeasured);
        assert_eq!(fresh.attempts[0].run.scenario.manifest().replicate, 3);
        store.conn.execute("UPDATE attempt_phase SET repetitions=1", []).unwrap();
        assert_eq!(store.earlier(), Err(StoreError::InvalidRecord));
    }

    #[test]
    fn older_engines_keep_their_own_repetition_protocol() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        record(&mut store, &quiet(1, &[])).unwrap();
        store.conn.execute_batch("UPDATE attempt SET engine='earlier'; UPDATE attempt_phase SET repetitions=3").unwrap();
        assert_eq!(store.unreadable().unwrap(), None);
        assert_eq!(store.earlier().unwrap()[0].engine, "earlier");
        assert!(store.export().unwrap().contains("\"repetitions\": 3"));
    }

    #[test]
    fn unmeasured_requires_missing_rates_and_the_original_phase_plan() {
        let partial = || { let mut p = phases(100.0); p[1].rate = None; p };
        let report = |measured: Vec<PhaseMeasurement>| session(&[candidate(0)], &[], 1, DONE,
            |_| Outcome::Unmeasured(measured.clone()));
        let mut wrong = partial();
        wrong[0].correct_units -= 1;
        for invalid in [phases(100.0), partial().split_off(1), wrong] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            assert_eq!(record(&mut store, &report(invalid)), Err(StoreError::InvalidRecord));
            assert_eq!(store.totals().unwrap().interrupted, 1);
            assert_eq!(store.unreadable().unwrap(), None);
        }
        for damage in [
            "UPDATE attempt SET outcome='failed',cause='repetitions'",
            "UPDATE attempt SET outcome='interrupted',used_ms=NULL",
            "UPDATE attempt SET outcome='stopped',cause='deadline'",
            "UPDATE attempt_phase SET median=1,minimum=1,spread=0 WHERE phase=1",
            "UPDATE attempt_phase SET repetitions=1 WHERE phase=1",
            "UPDATE attempt_phase SET metric=NULL,repetitions=NULL WHERE phase=1",
            "UPDATE attempt_phase SET spread=0 WHERE phase=0",
        ] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            record(&mut store, &report(partial())).unwrap();
            assert_eq!(store.earlier().unwrap()[0].result, EarlierResult::Unsuccessful);
            store.conn.execute(damage, []).unwrap();
            assert_eq!(store.earlier(), Err(StoreError::InvalidRecord), "{damage}");
            let document: Value = serde_json::from_str(&store.export().unwrap()).unwrap();
            assert_eq!(document["attempts"][0]["readable"], false);
            assert_eq!(store.delete(Deletion::Attempt { session: 1, number: 1 }), Ok(1));
        }
    }

    #[test]
    fn negative_attempts_must_match_the_reviewed_plan_before_reuse_or_preview() {
        for damage in [
            "UPDATE attempt SET replicate=replicate+1",
            "UPDATE attempt_phase SET workload='other'",
            "UPDATE attempt_phase SET metric='byte-rate',repetitions=5",
            "DELETE FROM attempt_phase",
        ] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            let entry = reviewed::candidates(reviewed::KINDS[0]).remove(0);
            record(&mut store, &session(&[entry], &[], 1, DONE, |_|
                Outcome::Failed(ExecError::Repetitions))).unwrap();
            assert!(crate::contribution::preview(&store.attempts().unwrap()[0]).is_ok());
            store.conn.execute(damage, []).unwrap();
            assert_eq!(store.earlier(), Err(StoreError::InvalidRecord), "{damage}");
            assert!(matches!(crate::contribution::preview(&store.attempts().unwrap()[0]),
                Err(crate::contribution::Refusal::Unreadable)));
            assert_eq!(store.delete(Deletion::Attempt { session: 1, number: 1 }), Ok(1));
        }
    }

    fn beside_memory(run: &NextRun, rates: [f64; 4]) -> Outcome {
        Outcome::Complete(rates.into_iter().enumerate().map(|(phase_index, rate)| PhaseMeasurement {
            phase_index, correct_units: run.scenario.manifest().phases[phase_index].max_units,
            ..phases(rate).swap_remove(usize::from(phase_index == 2))
        }).collect())
    }

    #[test]
    fn damaged_phase_records_block_reuse_but_remain_deletable() {
        for damage in [
            "UPDATE attempt_phase SET repetitions=1 WHERE phase=2",
            "UPDATE attempt_phase SET minimum=1,spread=0 WHERE phase=1",
            "UPDATE attempt_phase SET minimum=1e308,median=1e308,spread=1e308 WHERE phase=1",
            "DELETE FROM attempt_phase WHERE phase=2",
            "UPDATE attempt_phase SET phase=7 WHERE phase=3",
            "UPDATE attempt_phase SET workload='other' WHERE phase=1",
            "UPDATE attempt_phase SET metric='byte-rate' WHERE phase=1",
            "UPDATE attempt_phase SET median=NULL,minimum=NULL,spread=NULL WHERE phase=2",
            "UPDATE attempt SET replicate=replicate+1",
        ] {
            let dir = Dir::new();
            let mut store = open(&dir.file());
            let entry = reviewed::candidates(reviewed::Kind::BesideMemory).remove(0);
            record(&mut store, &session(&[entry], &[], 1, DONE,
                |run| beside_memory(run, [100.0; 4]))).unwrap();
            assert_eq!(store.unreadable().unwrap(), None);
            store.conn.execute(damage, []).unwrap();
            assert_eq!(store.unreadable().unwrap(), Some((1, 1)), "{damage}");
            assert_eq!(store.earlier(), Err(StoreError::InvalidRecord));
            let document: serde_json::Value = serde_json::from_str(&store.export().unwrap()).unwrap();
            assert_eq!(document["attempts"][0]["readable"], false);
            assert!(document["attempts"][0]["change"].is_null());
            assert_eq!(store.delete(Deletion::Attempt { session: 1, number: 1 }), Ok(1));
        }
    }

    #[test]
    fn work_beside_something_else_shows_its_change() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let entry = reviewed::candidates(reviewed::Kind::BesideMemory).swap_remove(0);
        record(&mut store, &session(&[entry], &[], 1, DONE,
            |run| beside_memory(run, [100.0, 50.0, 9e9, 100.0]))).unwrap();
        let shown = attempt_json(store.attempts().unwrap().remove(0));
        assert_eq!((&shown["kind"], &shown["change"]["middle"]), (&json!("everyday-beside-memory"), &json!(0.5)));
        assert!(shown["change"]["low"].as_f64() < Some(0.5) && shown["change"]["high"].as_f64() > Some(0.5));
    }

    #[test]
    fn the_export_is_complete_versioned_and_repeatable() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        record(&mut store, &quiet(1, &[])).unwrap();
        record(&mut store, &session(&[candidate(1)], &[], 1,
            End::StoppedByGuard(GuardStop::Refused(SafetyRefusal::MemoryPressure)),
            |_| Outcome::Stopped(StopReason::Cancelled))).unwrap();
        let text = store.export().unwrap();
        assert_eq!(open(&dir.file()).export().unwrap(), text);
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        let stored = store.attempts().unwrap();
        let (first, second) = (&stored[0], &stored[1]);
        assert_eq!(document, json!({ "format": "autoference-experiment-record-v1", "attempts": [
            { "session": 1, "number": 1, "day": first.day, "engine": engine_version(),
              "question": first.question, "scenario": first.scenario, "replicate": 0,
              "reason": "never-measured", "reason_value": null, "outcome": "complete", "cause": null,
              "used_ms": 7, "readable": true, "kind": null, "change": null, "computer": null, "phases": [
                { "workload": "cpu-integer", "metric": "correct-work-rate", "repetitions": 5,
                  "median": 100.0, "minimum": 99.0, "spread": 2.0 },
                { "workload": "memory-access", "metric": "byte-rate", "repetitions": 5,
                  "median": 100.0, "minimum": 99.0, "spread": 2.0 }] },
            { "session": 2, "number": 1, "day": second.day, "engine": engine_version(),
              "question": second.question, "scenario": second.scenario, "replicate": 0,
              "reason": "never-measured", "reason_value": null, "outcome": "stopped",
              "cause": "memory-pressure",
              "used_ms": 7, "readable": true, "kind": null, "change": null, "computer": null, "phases": [
                { "workload": "cpu-integer", "metric": null, "repetitions": null,
                  "median": null, "minimum": null, "spread": null },
                { "workload": "memory-access", "metric": null, "repetitions": null,
                  "median": null, "minimum": null, "spread": null }] },
        ] }));
    }

    #[test]
    fn deleting_removes_only_what_was_named_and_never_reuses_a_session_number() {
        let dir = Dir::new();
        let mut store = open(&dir.file());
        let left = |store: &ExperimentStore| store.attempts().unwrap().iter()
            .map(|a| (a.session, a.number)).collect::<Vec<_>>();
        for _ in 0..3 { record(&mut store, &quiet(2, &[])).unwrap(); }
        assert_eq!(store.delete(Deletion::Attempt { session: 1, number: 2 }), Ok(1));
        assert_eq!(store.delete(Deletion::Attempt { session: 1, number: 2 }), Ok(0));
        assert_eq!(left(&store), [(1, 1), (2, 1), (2, 2), (3, 1), (3, 2)]);
        assert_eq!(store.delete(Deletion::Session(3)), Ok(2));
        assert_eq!(left(&store), [(1, 1), (2, 1), (2, 2)]);
        assert!(store.attempts().unwrap().iter().all(|a| a.phases.len() == 2));
        assert_eq!(record(&mut store, &quiet(1, &[])), Ok(4));
        assert_eq!(store.delete(Deletion::Everything), Ok(4));
        assert_eq!(left(&store), []);
        let phases: i64 = store.conn.query_row("SELECT count(*) FROM attempt_phase", [], |r| r.get(0)).unwrap();
        assert_eq!(phases, 0);
        drop(store);
        assert_eq!(record(&mut open(&dir.file()), &quiet(1, &[])), Ok(5));
    }

    #[test]
    fn deleted_values_are_no_longer_in_any_file() {
        let dir = Dir::new();
        // An earlier user of the file may have left it in write-ahead mode.
        let conn = Connection::open(dir.file()).unwrap();
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
        let mut store = ExperimentStore::open(conn).unwrap();
        // Enough rows to split and merge pages, each with its own values.
        let median = |session: u32, number: u32| 1000.0 + f64::from(session) + f64::from(number) / 64.0;
        for number in 1..=40 {
            let candidates: Vec<_> = (0..8).map(|n| candidate(u64::from(number) * 100 + n)).collect();
            let mut position = 0;
            record(&mut store, &session(&candidates, &[], 8, DONE, |_| {
                position += 1;
                Outcome::Complete(phases(median(number, position)))
            })).unwrap();
        }
        let traces = |attempts: &[RecordedAttempt]| {
            let bytes: Vec<u8> = std::fs::read_dir(&dir.0).unwrap()
                .flat_map(|file| std::fs::read(file.unwrap().path()).unwrap()).collect();
            attempts.iter().filter(|a| {
                let number = median(a.session, a.number).to_be_bytes();
                bytes.windows(8).any(|w| w == number)
                    || bytes.windows(64).any(|w| w == a.scenario.as_bytes())
            }).count()
        };
        let all = store.attempts().unwrap();
        assert_eq!(traces(&all), 320);
        let (one, rest) = all.split_first().unwrap();
        store.delete(Deletion::Attempt { session: 1, number: 1 }).unwrap();
        assert_eq!((traces(std::slice::from_ref(one)), traces(rest)), (0, 319));
        for number in (2..=40).step_by(2) { store.delete(Deletion::Session(number)).unwrap(); }
        let (even, odd): (Vec<_>, Vec<_>) = rest.iter().cloned().partition(|a| a.session % 2 == 0);
        assert_eq!((traces(&even), traces(&odd)), (0, 159));
        store.delete(Deletion::Everything).unwrap();
        assert_eq!(traces(&all), 0);
    }

    #[test]
    fn another_database_is_refused() {
        let dir = Dir::new();
        drop(MeasurementStore::open(Connection::open(dir.file()).unwrap()).unwrap());
        assert_eq!(ExperimentStore::open(Connection::open(dir.file()).unwrap()).err(), Some(StoreError::WrongSchema));
        let changed = dir.0.join("changed.sqlite3");
        open(&changed).conn.execute_batch("CREATE TABLE extra(x)").unwrap();
        assert_eq!(ExperimentStore::open(Connection::open(&changed).unwrap()).err(), Some(StoreError::WrongSchema));
    }
}
