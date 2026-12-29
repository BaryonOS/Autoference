//! CPU exploration in a caller-authorized, dedicated v1 engine database.
//! The application supplies its trusted home directory and verified artifacts.
//! Neither completion nor recovery authorizes launching or activating a profile.
use super::*;
use autoference_core::v6_workload::{required_requests, Phase};
use std::cell::Cell;
use crate::Lock;
use autoference_core::{historical_learning::compatible::CpuArtifacts,
    research_selection::{inference::{AttemptHistory, ScreenCandidate}, Budget, Cost, ObjectiveScope}};
use std::{path::Path, sync::Arc};

#[cfg(target_os = "linux")]
pub mod linux;
mod campaign;
mod comparison;
mod continuation;
pub use comparison::Comparison;
#[cfg(test)]
mod tests;

/// Only starting or recovering a session needs the global owner lock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionError {
    Busy,
    Cancelled,
    Deadline,
    Store(StoreError),
}

impl From<StoreError> for SessionError {
    fn from(error: StoreError) -> Self { Self::Store(error) }
}

impl From<rusqlite::Error> for SessionError {
    fn from(error: rusqlite::Error) -> Self { Self::Store(error.into()) }
}

fn exclusive(home: &Path) -> Result<Lock, SessionError> {
    if !home.is_absolute() { return Err(StoreError::InvalidRecord.into()); }
    Lock::take(&home.join(".cache/universal-inference-autotuner/run.lock"))
        .map_err(|_| StoreError::Unavailable)?.ok_or(SessionError::Busy)
}

/// Local ledger totals between attempts. Counts include stopped attempts and
/// say nothing about qualification, persistence or the remaining search space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub screens: usize,
    pub finals: usize,
    pub negatives: usize,
    pub last: Option<Outcome>,
    /// Elapsed time at the end of the last attempt.
    pub elapsed_ms: u64,
}

/// A single supervised run including warm-up. Cleanup status and original
/// runtime evidence are separate from successful token measurements.
pub struct PhaseRun {
    pub samples: Result<Vec<ColdSample>, RequestFailure>,
    pub cleanup_confirmed: bool,
    pub report: Option<Value>,
}

/// The reviewed artifacts and the configuration and CPUs reserved by a placed phase.
#[cfg(target_os = "linux")]
pub struct CpuCell<'a> {
    pub expected: &'a CpuArtifacts<'a>,
    pub config: &'a Value,
    pub selected: &'a [u32],
}

#[cfg(target_os = "linux")]
pub(crate) fn matches_cpu_cell(expected: &CpuArtifacts<'_>, config: &Value,
    observed: &autoference_core::runtime::RuntimeObservation) -> bool
{
    use autoference_core::runtime::KvPrecision;
    let actual = observed.config;
    let precision = match actual.precision { KvPrecision::Q8_0 => "q8_0", KvPrecision::F16 => "f16" };
    !actual.on_card() && config["gpu_layers"] == 0 && config["kv_offload"] == false
        && observed.binary_sha256 == expected.binary_sha256
        && observed.model.identity.model_sha256 == expected.model_sha256
        && u64::from(actual.context) == expected.context_capacity && precision == expected.kv_precision
        && config["threads"] == actual.threads && config["threads_batch"] == actual.threads_batch
        && config["batch"] == actual.batch && config["ubatch"] == actual.ubatch
}

#[cfg(target_os = "linux")]
use {autoference_core::{runtime::RuntimeObservation, supervision::linux_limits::Placement},
    crate::runtime_journal::{CpuRunError, JobError}};

/// Cold samples and the seven verdicts from the same owned final.
#[cfg(target_os = "linux")]
pub struct CheckedSamples {
    pub(crate) samples: Vec<ColdSample>,
    pub(crate) quality: Vec<Value>,
}

#[cfg(target_os = "linux")]
impl CheckedSamples {
    pub fn quality(&self) -> &[Value] { &self.quality }
}

/// Raw outcome of ControlledJob::run_linux_cpu_cell, including teardown.
#[cfg(target_os = "linux")]
pub type LinuxRun<T = Vec<ColdSample>> = (Result<(RuntimeObservation, Placement, T), CpuRunError>,
    Result<(), JobError>);

#[cfg(target_os = "linux")]
pub type LinuxObservation<'a> = Result<(&'a RuntimeObservation, Placement), CpuRunError>;

#[cfg(target_os = "linux")]
fn linux_launch<'a>(expected: &'a CpuArtifacts<'a>, cancel: &'a AtomicBool,
    run: impl FnOnce(CpuCell<'_>, Phase, Instant, &AtomicBool) -> LinuxRun + 'a,
    evidence: impl FnOnce(LinuxObservation<'_>) -> Option<Value> + 'a,
) -> impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun + 'a {
    move |config, selected, phase, deadline| {
        let cell = CpuCell { expected, config, selected };
        PhaseRun::from_linux(expected, config, run(cell, phase, deadline, cancel), evidence)
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn request_cancelled(error: CpuRunError) -> bool {
    use crate::runtime_journal::CpuRunError::{Completion, Ready};
    use autoference_core::{inference_measurement::GuardedStreamError::Stopped,
        runtime::{loopback::{HttpError, ReadyError}, owned_session::CompletionError},
        supervision::StopReason};
    matches!(error, CpuRunError::CANCELLED | Ready(ReadyError::Cancelled | ReadyError::Http(HttpError::Cancelled))
        | Completion(CompletionError::Http(HttpError::Cancelled)
            | CompletionError::Stream(Stopped(StopReason::Cancelled))))
}

#[cfg(target_os = "linux")]
impl PhaseRun {
    /// Bind the output of ControlledJob::run_linux_cpu_phase to the selected
    /// CPU cell. The independent evidence reader must still verify placement,
    /// context, cache and runtime settings. No log implies no usable report.
    pub fn from_linux(
        expected: &CpuArtifacts<'_>,
        config: &Value,
        (run, teardown): LinuxRun,
        evidence: impl FnOnce(LinuxObservation<'_>) -> Option<Value>,
    ) -> Self {
        let rejected = Self { samples: Err(RequestFailure::Invalid),
            cleanup_confirmed: teardown.is_ok(), report: None };
        if teardown.is_err() { return rejected; }
        let (observed, placement, samples) = match run {
            Ok(data) => data,
            Err(error) => {
                use crate::runtime_journal::CpuRunError::{Completion, Ready};
                use autoference_core::{inference_measurement::GuardedStreamError::Stopped,
                    runtime::{loopback::{HttpError, ReadyError}, owned_session::CompletionError},
                    supervision::StopReason};
                // The runtime guard can expire before the reservation's cleanup margin.
                let reason = match error {
                    Ready(ReadyError::Deadline | ReadyError::Http(HttpError::Deadline))
                    | Completion(CompletionError::Http(HttpError::Deadline)
                        | CompletionError::Stream(Stopped(StopReason::Deadline))) => RequestFailure::Deadline,
                    Completion(CompletionError::Stream(Stopped(StopReason::ControllerLost))) => RequestFailure::Aborted,
                    _ if request_cancelled(error) => RequestFailure::Aborted,
                    _ => RequestFailure::Invalid,
                };
                return Self { samples: Err(reason), cleanup_confirmed: true, report: evidence(Err(error)) };
            }
        };
        if !matches_cpu_cell(expected, config, &observed) { return rejected; }
        Self { samples: Ok(samples), cleanup_confirmed: true, report: evidence(Ok((&observed, placement))) }
    }
}

// Resolve the label only for the reserved configuration in this manifest.
fn placed_launch<'b>(groups: Value,
    launch: impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun + 'b,
) -> impl FnOnce(&Value, Phase, Instant) -> PhaseRun + 'b {
    move |config, phase, deadline| {
        let selected = config["affinity"].as_str().and_then(|label| groups.get(label))
            .and_then(Value::as_array).filter(|ids| !ids.is_empty())
            .and_then(|ids| ids.iter().map(|id| u32::try_from(id.as_u64()?).ok()).collect::<Option<Vec<_>>>());
        match selected {
            Some(ids) => launch(config, &ids, phase, deadline),
            None => PhaseRun { samples: Err(RequestFailure::Invalid), cleanup_confirmed: true, report: None },
        }
    }
}

// Launch only when the ledger requests the first sample, after the durable
// attempt starts. The recorder still validates each request and the report.
fn one_run<'r>(
    phase: Phase,
    launch: impl FnOnce(&Value, Phase, Instant) -> PhaseRun + 'r,
    report: &'r Cell<Option<Value>>,
) -> impl FnMut(&Value, Request, Instant) -> (Result<ColdSample, RequestFailure>, bool) + 'r {
    let mut launch = Some(launch);
    let mut remaining = Vec::new().into_iter();
    move |config, _, deadline| {
        if let Some(run) = launch.take() {
            let result = run(config, phase, deadline);
            report.set(result.report);
            if !result.cleanup_confirmed { return (Err(RequestFailure::Aborted), false); }
            let samples = match result.samples {
                Ok(samples) => samples,
                Err(reason) => return (Err(reason), true),
            };
            if !samples.iter().map(ColdSample::request).eq(required_requests(phase)) {
                return (Err(RequestFailure::Invalid), true);
            }
            remaining = samples.into_iter();
        }
        (remaining.next().ok_or(RequestFailure::Invalid), true)
    }
}

pub struct Session<'a> {
    db: &'a mut Connection,
    _owner: Lock,
    start: Instant,
    #[cfg(target_os = "linux")]
    deadline: Instant,
    meta: Value,
    scope: ObjectiveScope,
    previous: Vec<Value>,
    budget: Option<FidelityBudget>,
    version: i64,
}

// Read under the same writer transaction as the session version and campaign.
// Prior vetoes apply across signatures. Never import them as measured results.
fn apply_vetoes(tx: &rusqlite::Transaction<'_>, budget: &mut FidelityBudget,
    check: impl Fn() -> Result<(), SessionError>) -> Result<(), SessionError> {
    use autoference_core::historical_learning::{parse_record, MAX_BYTES, MAX_ROWS};
    let mut stmt = tx.prepare("SELECT config_key, config FROM main.experiments
        WHERE status='unsafe' LIMIT ?1")?;
    let mut rows = stmt.query([MAX_ROWS as i64 + 1])?;
    let mut bytes = 0;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        check()?;
        count += 1;
        if count > MAX_ROWS { return Err(StoreError::InvalidRecord.into()); }
        let field = |i| row.get_ref(i)?.as_str().map_err(|_| StoreError::InvalidRecord);
        let key = field(0)?;
        let text = field(1)?;
        if key.len() > MAX_FIELD || text.len() > MAX_FIELD { return Err(StoreError::InvalidRecord.into()); }
        bytes += key.len() + text.len();
        if bytes > MAX_BYTES { return Err(StoreError::InvalidRecord.into()); }
        let config = parse_record(text).ok_or(StoreError::InvalidRecord)?;
        if canonical_json(&config).as_deref() != Some(key) { return Err(StoreError::InvalidRecord.into()); }
        // Match analyze_direct_cpu_run: a positive layer count belongs
        // to the separate hybrid domain. Missing or invalid counts refuse.
        if config["gpu_layers"].as_u64().is_some_and(|n| n > 0) { continue; }
        budget.exclude_unsafe(&config).map_err(|_| StoreError::InvalidRecord)?;
    }
    Ok(())
}

impl<'a> Session<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn start(db: &'a mut Connection, home: &Path, meta: Value,
        observed: &CpuArtifacts<'_>, scope: ObjectiveScope, funds: &Budget,
        deadline_ms: u64, cleanup_ms: u64) -> Result<Self, SessionError>
    {
        Self::begin(db, home, meta, observed, scope, funds, deadline_ms, cleanup_ms, None)
    }

    /// Continue a selected completed native CPU run with fresh artifacts.
    /// The dedicated engine connection reserves its SQLite progress handler
    /// for the admission transaction. Prior attempts grant neither a final reservation nor qualification.
    #[allow(clippy::too_many_arguments)]
    pub fn resume(db: &'a mut Connection, home: &Path, meta: Value,
        observed: &CpuArtifacts<'_>, scope: ObjectiveScope, funds: &Budget,
        deadline_ms: u64, cleanup_ms: u64, previous: &str, cancel: &Arc<AtomicBool>) -> Result<Self, SessionError>
    {
        Self::begin(db, home, meta, observed, scope, funds, deadline_ms, cleanup_ms, Some((previous, cancel)))
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(db: &'a mut Connection, home: &Path, mut meta: Value,
        observed: &CpuArtifacts<'_>, scope: ObjectiveScope, funds: &Budget,
        deadline_ms: u64, cleanup_ms: u64, source: Option<(&str, &Arc<AtomicBool>)>) -> Result<Self, SessionError>
    {
        let start = Instant::now();
        let id = meta["session_id"].as_str().ok_or(StoreError::InvalidRecord)?;
        if meta["mode"] != "adaptive" || scope.domain != "inference"
            || scope.workload != "v6-cold-screen-512-64" || meta["protocol"] != scope.protocol
            || ["campaign_id", "campaign_storage_signature", "campaign_source_kind",
                "resume_sources", "same_protocol_resume_enabled", "native_screen_version"]
                .iter().any(|k| meta.get(*k).is_some())
        { return Err(StoreError::InvalidRecord.into()); }
        meta["campaign_id"] = json!(format!("campaign-{id}"));
        meta["campaign_storage_signature"] = meta["measurement_identity"]["signature"].clone();
        meta["campaign_source_kind"] = json!("fresh");
        meta["native_screen_version"] = json!(1);
        meta["same_protocol_resume_enabled"] = json!(false);
        meta["resume_sources"] = json!([]);
        meta["objective"] = json!(scope.objective);
        let time = deadline_ms.checked_sub(cleanup_ms).ok_or(StoreError::InvalidRecord)?;
        let deadline = start.checked_add(Duration::from_millis(time)).ok_or(StoreError::InvalidRecord)?;
        if source.is_some_and(|(run, _)| run.len() > 128) { return Err(StoreError::InvalidRecord.into()); }
        let check = || {
            if let Some((_, cancel)) = source {
                if cancel.load(Ordering::Acquire) { return Err(SessionError::Cancelled); }
                if Instant::now() >= deadline { return Err(SessionError::Deadline); }
            }
            Ok(())
        };
        check()?;
        let owner = exclusive(home)?;
        db.busy_timeout(Duration::from_millis(250))?;
        let result = continuation::admit(db, source.map(|(_, cancel)| cancel), deadline, |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            check_schema(&tx)?;
            let stale: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM main.runs WHERE status='running')
                OR EXISTS(SELECT 1 FROM main.experiments WHERE run_id=? OR status='running')",
                [meta["session_id"].as_str()], |r| r.get(0))?;
            if stale { return Err(StoreError::InvalidRecord.into()); }
            let version = data_version(&tx)?;
            let previous = if let Some((run, cancel)) = source {
                check()?;
                continuation::load(&tx, run, &mut meta, observed, deadline, cancel)?
            } else { Vec::new() };
            let text = meta.to_string();
            if text.len() > MAX_FIELD { return Err(StoreError::InvalidRecord.into()); }
            let mut budget = FidelityBudget::new(&text, observed, &scope.objective, funds, deadline_ms, cleanup_ms)
                .map_err(|_| StoreError::InvalidRecord)?;
            check()?;
            apply_vetoes(&tx, &mut budget, check)?;
            check()?;
            campaign::insert(&tx, &meta, now()?)?;
            check()?;
            tx.commit()?;
            Ok((previous, budget, version))
        });
        // A successful commit wins a late cancellation. An interrupted query
        // must report why it stopped, even when the reader mapped its error.
        if result.is_err() { check()?; }
        let (previous, budget, version) = result?;
        Ok(Self { db, _owner: owner, start, meta, scope,
            #[cfg(target_os = "linux")]
            deadline, previous, budget: Some(budget), version })
    }

    /// The caller enforces independent supervision and cancellation through cleanup.
    /// Prior unsafe cells are excluded without importing scores. The ledger excludes every attempted cell.
    /// A returned outcome is local until the next reservation or finish. Recovery
    /// retains an unconfirmed receipt but excludes it from later search.
    pub fn next(&mut self, observed: &CpuArtifacts<'_>, candidates: &[ScreenCandidate],
        seed: u64, cancel: &AtomicBool,
        measure: impl FnMut(&Value, Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        proof: impl FnOnce() -> Option<Value>) -> Result<Option<Outcome>, StoreError>
    {
        self.check_active()?;
        let budget = self.budget.as_mut().ok_or(StoreError::InvalidRecord)?;
        let elapsed = self.start.elapsed().as_millis().try_into().unwrap_or(u64::MAX);
        let Some((config, reservation)) = budget.reserve_next_protected(observed, &self.scope,
            AttemptHistory::Complete(&self.previous), candidates, seed, elapsed)
            .map_err(|_| StoreError::InvalidRecord)? else { return Ok(None); };
        self.execute(&config, &reservation, "random", cancel, measure, proof).map(Some)
    }

    /// The adapter supplies original quality results and the terminal guard report.
    /// A complete final still needs independent reference comparison before use.
    /// As with next, finish the session to persist the last verdict for reuse.
    pub fn run_final(&mut self, observed: &CpuArtifacts<'_>, config: &Value, cost: &Cost,
        cancel: &AtomicBool,
        measure: impl FnMut(&Value, Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        proof: impl FnOnce() -> Option<Value>) -> Result<Outcome, StoreError>
    {
        self.check_active()?;
        let budget = self.budget.as_mut().ok_or(StoreError::InvalidRecord)?;
        let elapsed = self.start.elapsed().as_millis().try_into().unwrap_or(u64::MAX);
        let reservation = budget.reserve_current_final(observed, config, cost, elapsed)
            .map_err(|_| StoreError::InvalidRecord)?;
        self.execute(config, &reservation, "final_validation", cancel, measure, proof)
    }

    /// Hand the prepared job the reserved screen only after its durable start.
    /// Check its return against the very same artifacts and configuration.
    #[cfg(target_os = "linux")]
    pub fn next_linux_phase(&mut self, observed: &CpuArtifacts<'_>, candidates: &[ScreenCandidate],
        seed: u64, cancel: &AtomicBool,
        run: impl FnOnce(CpuCell<'_>, Phase, Instant, &AtomicBool) -> LinuxRun,
        evidence: impl FnOnce(LinuxObservation<'_>) -> Option<Value>,
    ) -> Result<Option<Outcome>, StoreError> {
        self.next_placed_phase(observed, candidates, seed, cancel, linux_launch(observed, cancel, run, evidence))
    }

    /// The final needs a new controlled launch and its own terminal and quality evidence.
    #[cfg(target_os = "linux")]
    pub fn final_linux_phase(&mut self, observed: &CpuArtifacts<'_>, config: &Value, cost: &Cost,
        cancel: &AtomicBool,
        run: impl FnOnce(CpuCell<'_>, Phase, Instant, &AtomicBool) -> LinuxRun,
        evidence: impl FnOnce(LinuxObservation<'_>) -> Option<Value>,
    ) -> Result<Outcome, StoreError> {
        self.final_placed_phase(observed, config, cost, cancel, linux_launch(observed, cancel, run, evidence))
    }

    /// Bind the seven original verdicts to this final. The independent
    /// terminal report cannot supply or override the measured verdicts.
    #[cfg(target_os = "linux")]
    pub fn final_linux_checked(&mut self, observed: &CpuArtifacts<'_>, config: &Value, cost: &Cost,
        cancel: &AtomicBool,
        run: impl FnOnce(CpuCell<'_>, Instant, &AtomicBool) -> LinuxRun<CheckedSamples>,
        evidence: impl FnOnce(LinuxObservation<'_>) -> Option<Value>,
    ) -> Result<Outcome, StoreError> {
        self.final_placed_phase(observed, config, cost, cancel, |chosen, selected, _, end| {
            let (result, cleanup) = run(CpuCell { expected: observed, config: chosen, selected }, end, cancel);
            let mut quality = None;
            let measured = result.map(|(actual, placement, checked)| {
                quality = Some(checked.quality);
                (actual, placement, checked.samples)
            });
            PhaseRun::from_linux(observed, chosen, (measured, cleanup), |execution| {
                let mut report = evidence(execution)?;
                report.as_object_mut()?.insert("quality".into(), Value::Array(quality.unwrap_or_default()));
                Some(report)
            })
        })
    }

    /// Pass the selected logical CPUs to run_linux_cpu_cell. The adapter
    /// must still supply independent terminal and original quality evidence.
    pub fn next_placed_phase(&mut self, observed: &CpuArtifacts<'_>, candidates: &[ScreenCandidate],
        seed: u64, cancel: &AtomicBool, launch: impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun)
        -> Result<Option<Outcome>, StoreError>
    {
        self.next_phase(observed, candidates, seed, cancel,
            placed_launch(self.meta["hardware"]["affinity"].clone(), launch))
    }

    /// Resolve the final independently using the same session manifest.
    pub fn final_placed_phase(&mut self, observed: &CpuArtifacts<'_>, config: &Value, cost: &Cost,
        cancel: &AtomicBool, launch: impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun)
        -> Result<Outcome, StoreError>
    {
        self.final_phase(observed, config, cost, cancel,
            placed_launch(self.meta["hardware"]["affinity"].clone(), launch))
    }

    /// One owned runtime for the selected screen. An exhausted search never launches.
    pub fn next_phase(&mut self, observed: &CpuArtifacts<'_>, candidates: &[ScreenCandidate],
        seed: u64, cancel: &AtomicBool, launch: impl FnOnce(&Value, Phase, Instant) -> PhaseRun)
        -> Result<Option<Outcome>, StoreError>
    {
        let report = Cell::new(None);
        self.next(observed, candidates, seed, cancel, one_run(Phase::Screen, launch, &report), || report.take())
    }

    /// The final needs a fresh launch, original quality evidence and its own cleanup.
    pub fn final_phase(&mut self, observed: &CpuArtifacts<'_>, config: &Value, cost: &Cost,
        cancel: &AtomicBool, launch: impl FnOnce(&Value, Phase, Instant) -> PhaseRun)
        -> Result<Outcome, StoreError>
    {
        let report = Cell::new(None);
        self.run_final(observed, config, cost, cancel, one_run(Phase::Final, launch, &report), || report.take())
    }

    /// Does not expose configurations, local keys or individual samples.
    pub fn progress(&self) -> Result<Progress, StoreError> {
        let attempts = self.current_budget()?.attempts();
        Ok(Progress {
            screens: attempts.iter().filter(|a| a.phase == Phase::Screen).count(),
            finals: attempts.iter().filter(|a| a.phase == Phase::Final).count(),
            negatives: attempts.iter().filter(|a| a.outcome == Outcome::Negative).count(),
            last: attempts.last().map(|a| a.outcome),
            elapsed_ms: attempts.last().map_or(0, |a| a.finished_elapsed_ms),
        })
    }

    fn current_budget(&self) -> Result<&FidelityBudget, StoreError> {
        if data_version(self.db)? != self.version { return Err(StoreError::InvalidRecord); }
        self.budget.as_ref().ok_or(StoreError::InvalidRecord)
    }

    fn check_active(&self) -> Result<(), StoreError> {
        let budget = self.current_budget()?;
        // A measured, unpromoted final still allows the next independent configuration.
        if budget.attempts().last().is_some_and(|a|
            !matches!(a.outcome, Outcome::Negative | Outcome::StructurallyEligibleScreen | Outcome::FinalUnqualified))
        { return Err(StoreError::InvalidRecord); }
        Ok(())
    }

    fn execute(&mut self, config: &Value, reservation: &super::Reservation, category: &str,
        cancel: &AtomicBool,
        mut measure: impl FnMut(&Value, Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        proof: impl FnOnce() -> Option<Value>) -> Result<Outcome, StoreError>
    {
        // A panic or missing receipt leaves only explicit recovery available.
        let ledger = self.budget.take().ok_or(StoreError::InvalidRecord)?;
        let screen = Screen { reservation, config, category,
            session_start: self.start, cancel };
        let (outcome, ledger) = screen.run_at(self.db, Some(self.version), ledger,
            |request, deadline| measure(config, request, deadline), proof)?;
        self.budget = Some(ledger);
        Ok(outcome)
    }

    /// Close the journal without promoting any result.
    pub fn finish(self) -> Result<(), StoreError> {
        let ledger = self.budget.ok_or(StoreError::InvalidRecord)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_run(&tx, &self.meta)?;
        campaign::check(&tx, &self.meta)?;
        let id = self.meta["session_id"].as_str().ok_or(StoreError::InvalidRecord)?;
        if data_version(&tx)? != self.version { return Err(StoreError::InvalidRecord); }
        confirm_previous(&tx, &self.meta)?;
        let count: i64 = tx.query_row("SELECT count(*) FROM main.experiments
            WHERE run_id=? AND ended IS NOT NULL AND status!='running'", [id], |r| r.get(0))?;
        if count != ledger.attempts().len() as i64 { return Err(StoreError::InvalidRecord); }
        let Some(last) = ledger.attempts().last() else { return end(tx, id, "not_run"); };
        let status = match last.outcome {
            Outcome::StructurallyEligibleScreen | Outcome::FinalUnqualified | Outcome::Negative => "completed",
            Outcome::Aborted => "interrupted",
            _ => "safety_stop",
        };
        end(tx, id, status)
    }
}

fn end(tx: rusqlite::Transaction<'_>, id: &str, status: &str) -> Result<(), StoreError> {
    if tx.execute("UPDATE main.runs SET ended=?,status=? WHERE id=? AND status='running'",
        params![now()?, status, id])? != 1 { return Err(StoreError::InvalidRecord); }
    Ok(tx.commit()?)
}

/// Reconcile one interrupted native journal after independent process cleanup.
/// A released lock alone does not establish that the workload has stopped.
pub fn recover(db: &mut Connection, home: &Path, id: &str) -> Result<(), SessionError> {
    let _owner = exclusive(home)?;
    db.busy_timeout(Duration::from_millis(250))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_schema(&tx)?;
    recover_transaction(tx, id)
}

fn recover_transaction(tx: rusqlite::Transaction<'_>, id: &str) -> Result<(), SessionError> {
    // A previous v1 recovery can close the parent without recognizing new receipt states.
    let (text, signature, closed): (String, String, bool) = tx.query_row(
        "SELECT metadata,signature,status='abandoned'
        FROM main.runs WHERE id=? AND length(CAST(metadata AS BLOB))<=? AND length(CAST(signature AS BLOB))<=?2
        AND ((status='running' AND ended IS NULL) OR (status='abandoned' AND ended IS NOT NULL))",
        params![id, MAX_FIELD as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let meta = autoference_core::historical_learning::parse_record(&text).ok_or(StoreError::InvalidRecord)?;
    if meta["session_id"] != id || meta["native_screen_version"] != 1 || meta["signature"] != signature {
        return Err(StoreError::InvalidRecord.into());
    }
    campaign::check(&tx, &meta)?;
    // Older v1 journals have no recovery marker. Never infer one from status alone.
    tx.execute("CREATE TABLE IF NOT EXISTS main.interrupted_experiments(experiment_id INTEGER PRIMARY KEY
        REFERENCES experiments(id) ON DELETE CASCADE)", [])?;
    check_table(&tx, "interrupted_experiments", "CREATE TABLE interrupted_experiments(experiment_id INTEGER PRIMARY KEY
        REFERENCES experiments(id) ON DELETE CASCADE)")?;
    let uncertain = if closed {
        "phase IN ('screen','final') AND status IN ('provisional','pending_ok','pending_negative')"
    } else {
        "status='running' OR (phase IN ('screen','final') AND
        (status IN ('provisional','pending_ok','pending_negative') OR (ended IS NULL AND status IN ('ok','negative'))))"
    };
    tx.execute(&format!("INSERT INTO main.interrupted_experiments SELECT id FROM main.experiments
        WHERE run_id=? AND ({uncertain})"), [id])?;
    let repaired = tx.execute(&format!("UPDATE main.experiments SET status='abandoned',ended=COALESCE(ended,?),
        data=CASE WHEN status='running' AND (data='{{}}' OR data IS NULL) THEN ? ELSE data END
        WHERE run_id=? AND ({uncertain})"),
        params![now()?, json!({"reason":"interrupted_session"}).to_string(), id])?;
    if closed {
        // A retry must not even add the marker table to an old, settled journal.
        if repaired == 0 { return Ok(tx.rollback()?); }
        return Ok(tx.commit()?);
    }
    Ok(end(tx, id, "abandoned")?)
}
