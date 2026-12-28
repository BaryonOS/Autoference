//! Conservative v6 reservations and guarded screen orchestration.
//! No independent deadline enforcement, quality qualification,
//! durable experiment record, profile activation or OS control.
use super::{inference::{self, AttemptHistory, ScreenCandidate}, Budget, Cost, ObjectiveScope,
    SelectionKind, MAX_CANDIDATES};
use autoference_contracts::{
    historical_learning::compatible::{verify_current_cpu, CpuArtifacts},
    qualification::{v6_measurement::summarize, v6_workload::{required_requests, Phase, Request}},
};
pub use autoference_contracts::{measurement_identity, qualification::{
    final_validation_pass, guard_valid, observed_rate_range, ObservedRateRange,
    quality_complete, valid_screen_observation, v6_measurement::{ColdSample, Timing},
}};
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Scope,
    Budget,
    Duplicate,
    ScreenRequired,
    Busy,
    StaleReservation,
    Clock,
    Halted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    StructurallyEligibleScreen,
    FinalUnqualified,
    Negative,
    Aborted,
    Invalid,
    DeadlineExceeded,
    CleanupUnconfirmed,
}

/// Terminal failures a guarded request can report without a sample.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestFailure { Negative, Aborted, Deadline, Invalid }

/// In-process planning correlation only. No constructor, serialization,
/// process ownership or safety admission capability.
#[derive(Clone, Debug)]
pub struct Reservation {
    marker: Arc<()>,
    phase: Phase,
    key: String,
    upper_ms: u64,
    not_after_ms: u64,
    requests: Vec<Request>,
}

impl Reservation {
    pub fn phase(&self) -> Phase { self.phase }
    pub fn local_key(&self) -> &str { &self.key }
    pub fn not_after_ms(&self) -> u64 { self.not_after_ms }
    pub fn requests(&self) -> &[Request] { &self.requests }
}

/// Trusted local adapter observations; a structurally valid row is NOT
/// independently established source qualification or activation authority.
/// FinalFinished is deliberately never a qualified outcome.
pub enum Observation<'a> {
    ScreenRow(&'a Value),
    FinalFinished,
    Deadline,
    Negative,
    Aborted,
    Invalid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attempt {
    pub key: String,
    pub phase: Phase,
    pub estimated_upper_ms: u64,
    pub finished_elapsed_ms: u64,
    pub outcome: Outcome,
}

/// A single fixed elapsed-time planning ledger. All elapsed values refer
/// to the same trusted monotonic session origin. Consume full conservative
/// cost estimates on reservation; no refunds or protected-to-guided transfer.
/// The actual executor/supervisor must enforce independent deadlines, cleanup,
/// resource admission and current-source revalidation.
pub struct FidelityBudget {
    meta: Value,
    objective: String,
    deadline_ms: u64,
    cleanup_ms: u64,
    protected_left: u64,
    ordinary_left: u64,
    max_screens: usize,
    elapsed_ms: u64,
    screens: BTreeMap<String, Option<Outcome>>,
    vetoed: BTreeSet<String>,
    accepted_ids: BTreeSet<i64>,
    // Reservation blocks retries. Only run_final can attach a verified record key.
    finals: BTreeMap<String, Option<String>>,
    active: Option<Reservation>,
    attempts: Vec<Attempt>,
    halted: bool,
}

impl FidelityBudget {
    pub fn new(
        metadata: &str,
        observed: &CpuArtifacts<'_>,
        objective: &str,
        budget: &Budget,
        deadline_ms: u64,
        cleanup_ms: u64,
    ) -> Result<Self, Refusal> {
        verify_current_cpu(metadata, observed).map_err(|_| Refusal::Scope)?;
        let meta: Value = serde_json::from_str(metadata).map_err(|_| Refusal::Scope)?;
        if !inference::supported_space(&meta)
            || !matches!(objective, "gen" | "prefill" | "combined")
            || !meta["session_id"].as_str().is_some_and(|s| !s.is_empty()
                && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
            || !meta["signature"].as_str().is_some_and(|s| s.len() == 64
                && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        { return Err(Refusal::Scope); }
        if budget.unit != "ms" || cleanup_ms == 0 || budget.total == 0
            || budget.protected > budget.total || budget.max_choices == 0
            || budget.max_choices > MAX_CANDIDATES
            || budget.total.checked_add(cleanup_ms).is_none_or(|n| n > deadline_ms)
        { return Err(Refusal::Budget); }
        let ledger = Self {
            meta, objective: objective.into(), deadline_ms, cleanup_ms,
            protected_left: budget.protected, ordinary_left: budget.total - budget.protected,
            max_screens: budget.max_choices, elapsed_ms: 0, screens: BTreeMap::new(),
            vetoed: BTreeSet::new(), accepted_ids: BTreeSet::new(), finals: BTreeMap::new(),
            active: None, attempts: Vec::new(), halted: false,
        };
        // Screening can run without a baseline. A declared reference must
        // already use the same representation as its eventual final receipt.
        if let Some(baseline) = ledger.meta.get("baseline") {
            ledger.projected_key(baseline)?;
        }
        Ok(ledger)
    }

    /// Exclude a prior unsafe configuration before any reservation. Project
    /// into the current scope so a protocol change cannot clear the veto.
    pub fn exclude_unsafe(&mut self, config: &Value) -> Result<(), Refusal> {
        if self.active.is_some() || !self.screens.is_empty() { return Err(Refusal::Busy); }
        // Extra legacy settings cannot authorize a retry. Preserve the veto
        // on the corresponding CPU cell without admitting those settings as
        // candidate input. Missing or invalid CPU dimensions still refuse.
        let mut current = config.clone();
        current.as_object_mut().ok_or(Refusal::Scope)?
            .retain(|field, _| inference::supported(field));
        let key = self.key(&current)?;
        if let Some(baseline) = self.meta.get("baseline") {
            if self.key(baseline)? == key { return Err(Refusal::Scope); }
        }
        if self.vetoed.len() >= super::MAX_ATTEMPTS { return Err(Refusal::Budget); }
        self.vetoed.insert(key);
        Ok(())
    }

    pub fn attempts(&self) -> &[Attempt] { &self.attempts }
    pub fn halted(&self) -> bool { self.halted }

    /// Select and charge one protected CPU screen from the same verified
    /// session. The caller supplies complete prior history and the elapsed
    /// time at entry. Selection time also counts against the wall deadline.
    pub fn reserve_next_protected(&mut self, observed: &CpuArtifacts<'_>, scope: &ObjectiveScope,
        history: AttemptHistory<'_>, candidates: &[ScreenCandidate], seed: u64, elapsed_ms: u64)
        -> Result<Option<(Value, Reservation)>, Refusal>
    {
        let start = Instant::now();
        self.tick(elapsed_ms)?;
        if self.active.is_some() { return Err(Refusal::Busy); }
        if self.screens.len() >= self.max_screens || self.protected_left == 0 {
            return Err(Refusal::Budget);
        }
        let remaining = (self.deadline_ms - self.cleanup_ms).checked_sub(elapsed_ms)
            .filter(|&n| n > 0).ok_or(Refusal::Budget)?;
        let end = start.checked_add(Duration::from_millis(remaining)).ok_or(Refusal::Budget)?;
        if scope.objective != self.objective { return Err(Refusal::Scope); }
        let refusal = |error| if error == inference::Refusal::Deadline {
            Refusal::Budget
        } else { Refusal::Scope };
        let (meta, mut attempted) = inference::admit(&self.meta.to_string(), observed, scope,
            history, candidates.len(), end).map_err(refusal)?;
        attempted.extend(self.screens.keys().cloned());
        attempted.extend(self.vetoed.iter().cloned());
        let available = remaining.min(self.protected_left);
        let budget = Budget { unit: "ms".into(), total: available, protected: available, max_choices: 1 };
        let mut choices = inference::select_admitted(&meta, scope, &attempted, candidates,
            &budget, seed, end).map_err(refusal)?;
        let Some(choice) = choices.pop() else { return Ok(None); };
        if self.key(&choice.configuration)? != choice.local_key { return Err(Refusal::Scope); }
        // Never advance the ledger past a caller sampling whole milliseconds.
        let spent = start.elapsed();
        if spent.checked_add(Duration::from_millis(choice.estimated_upper_cost))
            .is_none_or(|total| total > Duration::from_millis(remaining))
        { return Err(Refusal::Budget); }
        let now = elapsed_ms.checked_add(u64::try_from(spent.as_millis()).map_err(|_| Refusal::Budget)?)
            .ok_or(Refusal::Budget)?;
        let cost = Cost { unit: budget.unit, upper: choice.estimated_upper_cost };
        let reservation = self.reserve_screen(&choice.configuration,
            SelectionKind::ProtectedExploration, &cost, now)?;
        Ok(Some((choice.configuration, reservation)))
    }

    fn key(&self, config: &Value) -> Result<String, Refusal> {
        inference::effective(&self.meta, config, &self.objective)
            .map(|(key, _)| key).map_err(|_| Refusal::Scope)
    }

    fn tick(&mut self, elapsed_ms: u64) -> Result<(), Refusal> {
        if self.halted { return Err(Refusal::Halted); }
        if elapsed_ms < self.elapsed_ms {
            self.halted = true;
            return Err(Refusal::Clock);
        }
        self.elapsed_ms = elapsed_ms;
        Ok(())
    }

    fn reserve(&mut self, phase: Phase, key: String, protected: bool, cost: &Cost)
        -> Result<Reservation, Refusal>
    {
        if self.active.is_some() { return Err(Refusal::Busy); }
        if cost.unit != "ms" || cost.upper == 0 { return Err(Refusal::Budget); }
        let partition = if protected { self.protected_left } else { self.ordinary_left };
        if cost.upper > partition { return Err(Refusal::Budget); }
        let not_after_ms = self.elapsed_ms.checked_add(cost.upper).ok_or(Refusal::Budget)?;
        // Ordinary work must leave room for protected screens. A protected screen
        // can still use the wall time left after idle, up to its partition and the cleanup boundary.
        let protected_reserve = if protected { 0 } else { self.protected_left };
        if not_after_ms.checked_add(self.cleanup_ms)
            .and_then(|n| n.checked_add(protected_reserve))
            .is_none_or(|n| n > self.deadline_ms)
        { return Err(Refusal::Budget); }
        if protected { self.protected_left -= cost.upper; }
        else { self.ordinary_left -= cost.upper; }
        let reservation = Reservation { marker: Arc::new(()), phase, key,
            upper_ms: cost.upper, not_after_ms, requests: required_requests(phase) };
        self.active = Some(reservation.clone());
        Ok(reservation)
    }

    pub fn reserve_screen(&mut self, config: &Value, kind: SelectionKind,
        cost: &Cost, elapsed_ms: u64) -> Result<Reservation, Refusal>
    {
        self.tick(elapsed_ms)?;
        let key = self.key(config)?;
        if self.vetoed.contains(&key) { return Err(Refusal::Scope); }
        if self.screens.contains_key(&key) { return Err(Refusal::Duplicate); }
        if self.screens.len() >= self.max_screens { return Err(Refusal::Budget); }
        // A caller cannot consume the final available candidate slot with
        // guided work while a protected reservation remains unspent.
        // The shared selector still supplies protected choices first.
        if kind == SelectionKind::Guided && self.protected_left > 0
            && self.screens.len().saturating_add(1) >= self.max_screens
        { return Err(Refusal::Budget); }
        let r = self.reserve(Phase::Screen, key.clone(),
            kind == SelectionKind::ProtectedExploration, cost)?;
        self.screens.insert(key, None);
        Ok(r)
    }

    /// Plan a NEW full v6 validation for a structurally eligible screen in
    /// this same ledger and exact current scope. This is not qualification;
    /// the actual session must independently revalidate the reference and
    /// candidate, run all final work and commit original evidence.
    pub fn reserve_final(&mut self, config: &Value, cost: &Cost, elapsed_ms: u64)
        -> Result<Reservation, Refusal>
    {
        self.tick(elapsed_ms)?;
        self.reserve_final_key(self.key(config)?, cost)
    }

    /// Recheck current artifacts and require the exact persisted configuration
    /// before charging an engine final. Planning alone may use neutral aliases.
    pub fn reserve_current_final(&mut self, observed: &CpuArtifacts<'_>, config: &Value,
        cost: &Cost, elapsed_ms: u64) -> Result<Reservation, Refusal>
    {
        self.tick(elapsed_ms)?;
        verify_current_cpu(&self.meta.to_string(), observed).map_err(|_| Refusal::Scope)?;
        self.reserve_final_key(self.projected_key(config)?, cost)
    }

    fn reserve_final_key(&mut self, key: String, cost: &Cost) -> Result<Reservation, Refusal> {
        if self.finals.contains_key(&key) { return Err(Refusal::Duplicate); }
        if self.screens.get(&key) != Some(&Some(Outcome::StructurallyEligibleScreen)) {
            return Err(Refusal::ScreenRequired);
        }
        let r = self.reserve(Phase::Final, key.clone(), false, cost)?;
        self.finals.insert(key, None);
        Ok(r)
    }

    /// Resolve the predeclared reference and candidate to exact journal keys.
    /// The caller still verifies both durable records before comparing rates.
    pub fn comparison_keys(&self, observed: &CpuArtifacts<'_>, candidate: &Value)
        -> Result<(String, String), Refusal>
    {
        if self.active.is_some() { return Err(Refusal::Busy); }
        if self.halted || self.attempts.iter().any(|a| !matches!(a.outcome,
            Outcome::StructurallyEligibleScreen | Outcome::FinalUnqualified | Outcome::Negative))
        { return Err(Refusal::Halted); }
        verify_current_cpu(&self.meta.to_string(), observed).map_err(|_| Refusal::Scope)?;
        let baseline = &self.meta["baseline"];
        let key = |config: &Value| {
            let effective = self.projected_key(config)?;
            let stored = self.finals.get(&effective).and_then(Option::as_ref).ok_or(Refusal::Scope)?;
            if crate::canonical_json(config).as_ref() != Some(stored) { return Err(Refusal::Scope); }
            Ok(stored.clone())
        };
        let pair = (key(baseline)?, key(candidate)?);
        if pair.0 == pair.1 { return Err(Refusal::Duplicate); }
        Ok(pair)
    }

    fn accept_row(&mut self, phase: Phase, key: &str, row: &Value) -> bool {
        let Some(id) = row["id"].as_i64().filter(|&id| id > 0) else { return false; };
        let data = &row["data"];
        let origin = |v: &Value| v.is_object()
            && (matches!(v.get("source"), None | Some(Value::Null))
                || v["source"].as_str() == Some("autoference"));
        let Ok((actual, projected)) = inference::effective(&self.meta, &row["config"], &self.objective)
            else { return false; };
        if actual != key { return false; }
        let valid = match phase {
            Phase::Screen => row["phase"] == "screen"
                && matches!(row["category"].as_str(), Some("exploit" | "interaction" | "novelty" | "random"))
                && data["screen"].as_array().is_some_and(|s| s.len() == 1)
                && valid_screen_observation(row),
            // Check the row's own metrics and smoke tests only. Comparing with an
            // independently measured primary reference is a separate admission step.
            Phase::Final => row["category"] == "final_validation"
                && data["source"] == "autoference" && data["synthetic"] == false
                && projected == row["config"]
                && if row["status"] == "negative" {
                    // Validate the same generated summary and runtime evidence without
                    // admitting a negative receipt as a successful observation.
                    let mut measured = row.clone();
                    measured["status"] = Value::from("ok");
                    measured["phase"] == "final" && valid_screen_observation(&measured)
                        && quality_complete(&measured) && !final_validation_pass(&measured, &measured)
                } else { final_validation_pass(row, row) },
            _ => false,
        };
        valid && row["run_id"] == self.meta["session_id"]
            && row["signature"] == self.meta["signature"]
            && origin(row) && origin(data)
            && [row, data].iter().all(|v| matches!(v.get("synthetic"), None | Some(Value::Null) | Some(Value::Bool(false))))
            && data["physical_execution_started"] == Value::Bool(true)
            // A stored experiment identifies one observation in this session.
            && self.accepted_ids.insert(id)
    }

    /// Bind an engine transaction to this ledger's active CPU configuration.
    pub fn screen_metadata(&self, reservation: &Reservation, config: &Value) -> Result<&Value, Refusal> {
        self.phase_metadata(Phase::Screen, reservation, config)
    }

    /// Bind a final transaction only to the current full validation.
    pub fn final_metadata(&self, reservation: &Reservation, config: &Value) -> Result<&Value, Refusal> {
        self.phase_metadata(Phase::Final, reservation, config)
    }

    fn phase_metadata(&self, phase: Phase, reservation: &Reservation, config: &Value)
        -> Result<&Value, Refusal>
    {
        self.check_active(reservation)?;
        if self.halted { return Err(Refusal::Halted); }
        if reservation.phase != phase || self.projected_key(config)? != reservation.key {
            return Err(Refusal::Scope);
        }
        Ok(&self.meta)
    }

    fn projected_key(&self, config: &Value) -> Result<String, Refusal> {
        // The engine persists only the selector's projected representation.
        // Neutral aliases remain valid for planning, never as new stored keys.
        let (key, projected) = inference::effective(&self.meta, config, &self.objective)
            .map_err(|_| Refusal::Scope)?;
        if &projected != config { return Err(Refusal::Scope); }
        Ok(key)
    }

    /// Drive one reserved screen through a trusted, independently guarded adapter.
    /// Use the session clock that supplied elapsed_ms. The adapter must enforce the
    /// absolute deadline and cancellation during I/O and report cleanup on every
    /// return. The recorder returns the committed row, including independent
    /// runtime evidence. A failed or late acknowledgement never admits a final.
    pub fn run_screen(&mut self, reservation: &Reservation, session_start: Instant,
        cancel: &AtomicBool, measure: impl FnMut(Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        record: impl FnOnce(&Value) -> Option<Value>) -> Result<Outcome, Refusal>
    {
        self.run_phase(Phase::Screen, reservation, session_start, cancel, measure, record)
    }

    /// Drive a fresh full validation under the same deadline and cleanup rules.
    /// The recorder supplies original quality and runtime evidence with all
    /// measured samples. Even a complete receipt confers no activation authority.
    pub fn run_final(&mut self, reservation: &Reservation, session_start: Instant,
        cancel: &AtomicBool, measure: impl FnMut(Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        record: impl FnOnce(&Value) -> Option<Value>) -> Result<Outcome, Refusal>
    {
        self.run_phase(Phase::Final, reservation, session_start, cancel, measure, record)
    }

    fn run_phase(&mut self, phase: Phase, reservation: &Reservation, session_start: Instant,
        cancel: &AtomicBool, mut measure: impl FnMut(Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        record: impl FnOnce(&Value) -> Option<Value>) -> Result<Outcome, Refusal>
    {
        self.check_active(reservation)?;
        if reservation.phase != phase { return Err(Refusal::Scope); }
        if session_start > Instant::now() {
            self.halted = true;
            return Err(Refusal::Clock);
        }
        self.tick(session_start.elapsed().as_millis().try_into().unwrap_or(u64::MAX))?;
        let Some(deadline) = session_start.checked_add(Duration::from_millis(reservation.not_after_ms))
        else {
            return self.finish_at(reservation, session_start.elapsed(), Observation::Aborted, true);
        };
        let stopped = || cancel.load(Ordering::Acquire) || Instant::now() >= deadline;
        let mut samples = Vec::with_capacity(reservation.requests.len());
        for &request in reservation.requests() {
            if stopped() { return self.finish_at(reservation, session_start.elapsed(), Observation::Aborted, true); }
            // A caught adapter panic leaves the ledger unusable until discarded.
            self.halted = true;
            let (sample, cleaned) = measure(request, deadline);
            self.halted = false;
            if !cleaned || stopped() {
                return self.finish_at(reservation, session_start.elapsed(), Observation::Aborted, cleaned);
            }
            match sample {
                Ok(sample) if sample.request() == request => samples.push(sample),
                other => {
                    let failure = match other {
                        Err(RequestFailure::Negative) => Observation::Negative,
                        Err(RequestFailure::Aborted) => Observation::Aborted,
                        Err(RequestFailure::Deadline) => Observation::Deadline,
                        _ => Observation::Invalid,
                    };
                    return self.finish_at(reservation, session_start.elapsed(), failure, true);
                }
            }
        }
        let Ok(summary) = summarize(reservation.phase, &samples) else {
            return self.finish_at(reservation, session_start.elapsed(), Observation::Invalid, true);
        };
        if stopped() { return self.finish_at(reservation, session_start.elapsed(), Observation::Aborted, true); }
        self.halted = true;
        let stored = record(&summary);
        self.halted = false;
        let observation = match stored.as_ref() {
            _ if stopped() => Observation::Aborted,
            Some(row) if summary.as_object().is_some_and(|fields|
                fields.iter().all(|(key, value)| row["data"].get(key) == Some(value)))
                => match phase {
                    Phase::Screen => Observation::ScreenRow(row),
                    Phase::Final if self.accept_row(phase, &reservation.key, row) => {
                        if row["status"] == "negative" { Observation::Negative }
                        else { Observation::FinalFinished }
                    }
                    _ => Observation::Invalid,
                },
            _ => Observation::Invalid,
        };
        let observation = if stopped() { Observation::Aborted } else { observation };
        let outcome = self.finish_at(reservation, session_start.elapsed(), observation, true)?;
        if outcome == Outcome::FinalUnqualified {
            // accept_row has already matched this exact key to the projected configuration.
            let key = stored.as_ref().and_then(|row| row["key"].as_str()).ok_or(Refusal::Scope)?;
            self.finals.insert(reservation.key.clone(), Some(key.to_owned()));
        }
        Ok(outcome)
    }

    fn check_active(&self, reservation: &Reservation) -> Result<(), Refusal> {
        if self.active.as_ref().is_some_and(|a| Arc::ptr_eq(&a.marker, &reservation.marker)) {
            Ok(())
        } else { Err(Refusal::StaleReservation) }
    }

    /// Accept only the exact current reservation's trusted observation. An
    /// overrun or unconfirmed cleanup halts further planning. This does not
    /// itself terminate a process or guarantee the actual runtime deadline.
    pub fn finish(&mut self, reservation: &Reservation, elapsed_ms: u64,
        observation: Observation<'_>, cleanup_confirmed: bool) -> Result<Outcome, Refusal>
    {
        self.finish_at(reservation, Duration::from_millis(elapsed_ms), observation, cleanup_confirmed)
    }

    fn finish_at(&mut self, reservation: &Reservation, elapsed: Duration,
        observation: Observation<'_>, cleanup_confirmed: bool) -> Result<Outcome, Refusal>
    {
        self.check_active(reservation)?;
        let elapsed_ms = elapsed.as_millis().try_into().unwrap_or(u64::MAX);
        self.tick(elapsed_ms)?;
        let active = self.active.take().ok_or(Refusal::StaleReservation)?;
        let outcome = if !cleanup_confirmed {
            self.halted = true;
            Outcome::CleanupUnconfirmed
        } else if matches!(observation, Observation::Deadline) || elapsed > Duration::from_millis(active.not_after_ms) {
            self.halted = true;
            Outcome::DeadlineExceeded
        } else {
            match observation {
                Observation::ScreenRow(row) if active.phase == Phase::Screen
                    && self.accept_row(Phase::Screen, &active.key, row) => Outcome::StructurallyEligibleScreen,
                Observation::FinalFinished if active.phase == Phase::Final => Outcome::FinalUnqualified,
                Observation::Negative => Outcome::Negative,
                Observation::Aborted => Outcome::Aborted,
                _ => Outcome::Invalid,
            }
        };
        if active.phase == Phase::Screen {
            self.screens.insert(active.key.clone(), Some(outcome));
        }
        self.attempts.push(Attempt { key: active.key, phase: active.phase,
            estimated_upper_ms: active.upper_ms, finished_elapsed_ms: elapsed_ms, outcome });
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_contracts::{canonical_json, measurement_identity};
    use serde_json::json;

    pub(super) fn config(batch: i64) -> Value {
        json!({"affinity":"all","threads":2,"threads_batch":2,
            "batch":batch,"ubatch":32,"gpu_layers":0,"kv_offload":false})
    }

    pub(super) fn ledger() -> FidelityBudget { with_space(|_| ()).unwrap() }

    fn with_space(change: impl FnOnce(&mut Value)) -> Result<FidelityBudget, Refusal> {
        let mut meta = json!({
            "version":"0.1.9","signature":"d".repeat(64),"session_id":"local-run",
            "mode":"adaptive","protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
            "kv_cache":"q8_0","context":524288,"server_sha256":"a".repeat(64),
            "server_version":"fixture-engine","model":{"sha256":"b".repeat(64)},
            "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
                "affinity":{"all":[0,1,2]},"cores":[[0],[1],[2]],"l3":[]},
            "platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},
            "initial_telemetry":{"mem_total":68719476736u64,"gpus":[]},
            "safe_gpu":null,"runtime_evidence_logging":{"level":4},
            "search_space":{"affinity":["all"],"threads":[2],"threads_batch":[2],
                "batch":[64,128,256],"ubatch":[32],"gpu_layers":[0],"kv_offload":[false]},
            "numeric_bounds":{}
        });
        change(&mut meta["search_space"]);
        meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
        FidelityBudget::new(&meta.to_string(), &CpuArtifacts {
            model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
            context_capacity: 524288, kv_precision: "q8_0",
        }, "combined", &Budget { unit: "ms".into(), total: 100, protected: 30,
            max_choices: 3 }, 110, 10)
    }

    #[test]
    fn veto_precedes_direct_reservations_without_charging_either_partition() {
        let mut budget = ledger();
        budget.exclude_unsafe(&config(64)).unwrap();
        for kind in [SelectionKind::Guided, SelectionKind::ProtectedExploration] {
            assert_eq!(budget.reserve_screen(&config(64), kind, &cost(1), 0).unwrap_err(), Refusal::Scope);
        }
        assert_eq!((budget.protected_left, budget.ordinary_left), (30, 70));
        budget.reserve_screen(&config(128), SelectionKind::ProtectedExploration, &cost(30), 0).unwrap();
        assert_eq!(budget.exclude_unsafe(&config(128)), Err(Refusal::Busy));
    }

    pub(super) fn cost(upper: u64) -> Cost { Cost { unit: "ms".into(), upper } }

    pub(super) fn row(config: &Value) -> Value {
        json!({"id":1,"run_id":"local-run","signature":"d".repeat(64),"phase":"screen",
            "category":"random","status":"ok","config":config,"key":canonical_json(config).unwrap(),
            "data":{"config":config,"physical_execution_started":true,
                "metrics":{"gen":25,"prefill":100,"ttft":5,"wall":8},
                "screen":[{"gen":25,"prefill":100,"ttft":5,"wall":8,
                    "prompt_tokens":512,"total_prompt_tokens":512,"cached_tokens":0,
                    "generated_tokens":64,"stream_token_count":64,"token_ids_sha256":"c".repeat(64)}],
                "evidence":{"context_verified":true,"gpu_placement_verified":true,
                    "kv_precision_log_evidence":true,"kv_placement_verified":true},
                "guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,
                    "watchdog_returncode":0}}})
    }

    #[test]
    fn direct_reservations_cannot_bypass_the_cpu_screen_domain() {
        let extra = with_space(|space| space["flash"] = json!(["on"]));
        assert!(matches!(extra, Err(Refusal::Scope)));
    }

    #[test]
    fn direct_screen_rejects_empty_batches_without_spending_protected_time() {
        let mut l = with_space(|space| space["ubatch"] = json!([0, 32])).unwrap();
        let mut invalid = config(64);
        invalid["ubatch"] = json!(0);
        let protected = SelectionKind::ProtectedExploration;
        assert!(matches!(l.reserve_screen(&invalid, protected, &cost(30), 0), Err(Refusal::Scope)));
        assert!(matches!(l.reserve_final(&invalid, &cost(1), 0), Err(Refusal::Scope)));
        let mut alias = config(64);
        alias["cpu_moe"] = json!(false);
        let r = l.reserve_screen(&alias, protected, &cost(30), 0).unwrap();
        let evidence = row(&config(64));
        assert_eq!(l.finish(&r, 1, Observation::ScreenRow(&evidence), true),
            Ok(Outcome::StructurallyEligibleScreen));
        assert!(l.reserve_final(&config(64), &cost(1), 1).is_ok());
    }

    #[test]
    fn protected_and_cleanup_reserves_survive_elapsed_time_and_guided_costs() {
        let mut l = ledger();
        assert!(matches!(l.reserve_screen(&config(64), SelectionKind::Guided, &cost(60), 20),
            Err(Refusal::Budget)));
        let r = l.reserve_screen(&config(64), SelectionKind::ProtectedExploration, &cost(30), 20).unwrap();
        assert_eq!(r.not_after_ms(), 50);
        assert_eq!(l.finish(&r, 50, Observation::Negative, true).unwrap(), Outcome::Negative);
        assert!(matches!(l.reserve_final(&config(64), &cost(1), 50), Err(Refusal::ScreenRequired)));
        assert!(matches!(l.reserve_screen(&config(64), SelectionKind::Guided, &cost(1), 50),
            Err(Refusal::Duplicate)));
        let r = l.reserve_screen(&config(128), SelectionKind::Guided, &cost(50), 50).unwrap();
        assert_eq!(r.not_after_ms(), 100);
        assert_eq!(l.finish(&r, 100, Observation::Aborted, true).unwrap(), Outcome::Aborted);
        assert!(matches!(l.reserve_screen(&config(256), SelectionKind::Guided, &cost(1), 100),
            Err(Refusal::Budget)));
        assert_eq!(l.attempts().len(), 2);
    }

    #[test]
    fn protected_work_can_use_the_time_left_after_idle() {
        let mut l = ledger();
        let guided = SelectionKind::Guided;
        let protected = SelectionKind::ProtectedExploration;

        assert_eq!(l.reserve_screen(&config(64), guided, &cost(1), 75).unwrap_err(), Refusal::Budget);
        assert_eq!(l.reserve_screen(&config(64), protected, &cost(26), 75).unwrap_err(), Refusal::Budget);

        let first = l.reserve_screen(&config(64), protected, &cost(20), 75).unwrap();
        assert_eq!(first.not_after_ms(), 95);
        assert_eq!(l.finish(&first, 95, Observation::Negative, true).unwrap(), Outcome::Negative);

        let last = l.reserve_screen(&config(128), protected, &cost(5), 95).unwrap();
        assert_eq!(last.not_after_ms(), 100);
        assert_eq!(l.finish(&last, 100, Observation::Aborted, true).unwrap(), Outcome::Aborted);
        assert_eq!(l.reserve_screen(&config(256), protected, &cost(1), 100).unwrap_err(), Refusal::Budget);
    }

    #[test]
    fn guided_work_cannot_exhaust_the_last_protected_candidate_slot() {
        let mut l = ledger();
        for (i,batch) in [64,128].into_iter().enumerate() {
            let r = l.reserve_screen(&config(batch), SelectionKind::Guided, &cost(1), i as u64).unwrap();
            assert_eq!(l.finish(&r, i as u64+1, Observation::Negative, true).unwrap(), Outcome::Negative);
        }
        assert!(matches!(l.reserve_screen(&config(256), SelectionKind::Guided, &cost(1), 2),
            Err(Refusal::Budget)));
        let r = l.reserve_screen(&config(256), SelectionKind::ProtectedExploration, &cost(1), 2).unwrap();
        assert_eq!(l.finish(&r, 3, Observation::Aborted, true).unwrap(), Outcome::Aborted);
    }

    #[test]
    fn full_validation_requires_exact_current_screen_and_keeps_mandatory_work() {
        let mut l = ledger();
        assert!(matches!(l.reserve_final(&config(64), &cost(20), 0), Err(Refusal::ScreenRequired)));
        let r = l.reserve_screen(&config(64), SelectionKind::ProtectedExploration, &cost(30), 0).unwrap();
        assert_eq!(r.requests(), required_requests(Phase::Screen).as_slice());
        assert_eq!(l.finish(&r, 10, Observation::ScreenRow(&row(&config(64))), true).unwrap(),
            Outcome::StructurallyEligibleScreen);
        assert!(matches!(l.reserve_final(&config(128), &cost(50), 10), Err(Refusal::ScreenRequired)));
        let r = l.reserve_final(&config(64), &cost(50), 10).unwrap();
        assert_eq!(r.requests(), required_requests(Phase::Final).as_slice());
        assert_eq!(r.requests().iter().map(|r| r.prompt_tokens()).collect::<Vec<_>>(),
            vec![64,512,512,2048,8192]);
        assert_eq!(l.finish(&r, 60, Observation::FinalFinished, true).unwrap(), Outcome::FinalUnqualified);
        assert!(matches!(l.reserve_final(&config(64), &cost(1), 60), Err(Refusal::Duplicate)));
    }

    #[test]
    fn one_experiment_cannot_qualify_two_screen_cells_for_final_work() {
        let mut l = ledger();
        for (start, batch, id, expected) in [
            (0, 64, 1, Outcome::StructurallyEligibleScreen),
            (10, 128, 1, Outcome::Invalid),
            (20, 256, 2, Outcome::StructurallyEligibleScreen),
        ] {
            let c = config(batch);
            let r = l.reserve_screen(&c, SelectionKind::ProtectedExploration, &cost(10), start).unwrap();
            let mut observed = row(&c);
            observed["id"] = json!(id);
            assert_eq!(l.finish(&r, start + 10, Observation::ScreenRow(&observed), true), Ok(expected));
        }
        assert_eq!(l.reserve_final(&config(128), &cost(10), 30).unwrap_err(), Refusal::ScreenRequired);
        assert!(l.reserve_final(&config(256), &cost(10), 30).is_ok());
    }

    #[test]
    fn invalid_or_foreign_screen_cannot_trigger_long_validation() {
        for marker in ["synthetic", "foreign", "negative", "wrong-cell", "zero-id", "oversized-id"] {
            let mut l = ledger();
            let r = l.reserve_screen(&config(64), SelectionKind::ProtectedExploration, &cost(20), 0).unwrap();
            let mut observed = row(&config(if marker == "wrong-cell" {128} else {64}));
            match marker {
                "synthetic" => observed["data"]["synthetic"] = json!(true),
                "foreign" => observed["run_id"] = json!("foreign"),
                "negative" => observed["status"] = json!("unsafe"),
                "zero-id" => observed["id"] = json!(0),
                "oversized-id" => observed["id"] = json!(u64::MAX),
                _ => (),
            }
            assert_eq!(l.finish(&r, 10, Observation::ScreenRow(&observed), true).unwrap(), Outcome::Invalid);
            assert!(matches!(l.reserve_final(&config(64), &cost(1), 10), Err(Refusal::ScreenRequired)));
        }
    }

    #[test]
    fn stale_correlations_overrun_and_unconfirmed_cleanup_fail_closed() {
        let mut l = ledger();
        let mut foreign = ledger();
        let r = l.reserve_screen(&config(64), SelectionKind::Guided, &cost(10), 0).unwrap();
        let wrong = foreign.reserve_screen(&config(64), SelectionKind::Guided, &cost(10), 0).unwrap();
        assert_eq!(l.finish(&wrong, 1, Observation::Negative, true), Err(Refusal::StaleReservation));
        assert_eq!(l.finish(&r, 11, Observation::Negative, true).unwrap(), Outcome::DeadlineExceeded);
        assert!(l.halted());
        assert!(matches!(l.reserve_screen(&config(128), SelectionKind::Guided, &cost(1), 11),
            Err(Refusal::Halted)));
        assert_eq!(foreign.finish(&wrong, 5, Observation::Aborted, false).unwrap(), Outcome::CleanupUnconfirmed);
        assert!(foreign.halted());
        let mut backward = ledger();
        let r = backward.reserve_screen(&config(64), SelectionKind::Guided, &cost(10), 5).unwrap();
        assert_eq!(backward.finish(&r, 4, Observation::Negative, true), Err(Refusal::Clock));
        assert!(backward.halted());
    }
}

#[cfg(test)]
mod phase_tests;

#[cfg(test)]
mod final_tests;
