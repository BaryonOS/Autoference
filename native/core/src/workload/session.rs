//! W04 closed research loop for generated in-process work: choose the next
//! run, execute it, record the outcome, choose again, stop. One session spends
//! one authorization. A separate guard checks supplied host readings and can
//! only stop the session. The caller may pass the attempts of earlier sessions.
//! No storage, network, setting or admission authority; the report holds local
//! observations only.

use super::change::{checked_answering, measured_answer, session_shape};
use super::executor::{execute, ExecError, Limits, PhaseMeasurement, RateSummary};
use super::{identity, Scenario, ValidatedScenario};
use crate::research_selection as selection;
use crate::supervision::linux_limits::{
    CpuReferenceSafety, HostSafetySample, SafetyRefusal, Stage, SwapCounters, WorkloadDevice,
};
use crate::supervision::{GuardBudget, GuardSession, ProtocolError, StopReason, StopToken};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};

pub const MAX_TOTAL_TIME: Duration = Duration::from_secs(60 * 60);
pub const MAX_RUNS: u32 = 1000;
pub const MAX_MEMORY_CEILING_BYTES: u64 = 16 << 30;
pub const MAX_RAM_RESERVE_BYTES: u64 = 1 << 40;
/// Measured passes in every run, so that spreads are comparable.
pub const REPETITIONS: u32 = 5;
/// Long enough for the clock of a core to settle, short enough for many tests.
const REPETITION_MS: u32 = 20;
/// Largest range divided by median of a steady result. A complete result above
/// it is repeated first and does not count towards `Examined::Enough`.
pub const STEADY_SPREAD: f64 = 0.12;
/// Steady results wanted among the latest `ENOUGH_WINDOW` of every question.
pub const REPLICATION_TARGET: u32 = 3;
/// Sessions that must each have one of those steady results.
pub const ENOUGH_SESSIONS: usize = 2;
/// Only this many of the latest complete results are judged, so that an old
/// deviating result does not block a question for good.
pub const ENOUGH_WINDOW: usize = 5;
/// Complete results after which one session no longer repeats a question, and
/// attempts of any kind after which variation no longer gives it priority.
pub const NOISY_TARGET: u32 = 5;
/// Attempts without a complete result after which a candidate is no longer
/// chosen on this history. A stop by the person or the guard says nothing
/// about the candidate and does not count. Failures of earlier sessions leave
/// one more try in every session, so that no question is excluded for good.
pub const MAX_UNSUCCESSFUL: u32 = 2;

/// What one person allows for one session. It cannot be changed or copied, and
/// a session consumes it.
#[derive(Debug)]
pub struct Authorization {
    total_time: Duration,
    max_runs: u32,
    memory_ceiling_bytes: u64,
    ram_reserve_bytes: u64,
}

impl Authorization {
    /// `None` for a zero or excessive value. The guard policy may keep more
    /// memory free than `ram_reserve_bytes`, never less.
    pub fn new(
        total_time: Duration,
        max_runs: u32,
        memory_ceiling_bytes: u64,
        ram_reserve_bytes: u64,
    ) -> Option<Self> {
        (total_time.as_millis() > 0 && total_time <= MAX_TOTAL_TIME
            && (1..=MAX_RUNS).contains(&max_runs)
            && (1..=MAX_MEMORY_CEILING_BYTES).contains(&memory_ceiling_bytes)
            && (1..=MAX_RAM_RESERVE_BYTES).contains(&ram_reserve_bytes))
            .then_some(Self { total_time, max_runs, memory_ceiling_bytes, ram_reserve_bytes })
    }

    pub fn remaining(&self, elapsed: Duration, runs: usize) -> Remaining {
        Remaining {
            time_ms: self.total_time.saturating_sub(elapsed).as_millis() as u64,
            runs: self.max_runs.saturating_sub(u32::try_from(runs).unwrap_or(u32::MAX)),
        }
    }
}

/// The part of an authorization that the planner may still spend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Remaining {
    time_ms: u64,
    runs: u32,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    /// Its replicate number is ignored; the planner assigns one per attempt.
    pub scenario: Scenario,
    /// Upper estimate for a whole run. The run is stopped when it takes longer.
    pub upper_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    NeverMeasured,
    /// The latest complete result varied more than `STEADY_SPREAD`.
    HighSpread { relative: f64 },
    /// Fewest attempts so far. `complete` is zero after only failures and stops.
    Replication { complete: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct NextRun {
    pub scenario: ValidatedScenario,
    /// Content reference of the same scenario as replicate zero. Every attempt
    /// at one question shares it, while the scenarios themselves differ.
    pub question: String,
    pub upper_ms: u64,
    pub reason: Reason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NothingToRun {
    /// Every candidate reached its target or a bound of this session.
    Finished,
    RunsUsed,
    /// Something is still wanted, but its estimate exceeds the remaining time.
    TimeUsed,
    /// An empty, oversized, duplicate, invalid or cost-free candidate list.
    InvalidCandidates,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Complete(Vec<PhaseMeasurement>),
    /// All output was correct, but a phase has no measurable rate.
    Unmeasured(Vec<PhaseMeasurement>),
    Failed(ExecError),
    /// `Deadline`: longer than its own estimate. `Cancelled`: by the guard or
    /// the person; the end of the session says which.
    Stopped(StopReason),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub run: NextRun,
    pub outcome: Outcome,
    pub used: Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardStop {
    /// No reading arrived in time.
    NoReading,
    Refused(SafetyRefusal),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    RefusedBeforeFirstRun(GuardStop),
    StoppedByGuard(GuardStop),
    StoppedByPerson,
    Planner(NothingToRun),
}

impl Attempt {
    /// Recheck a returned measurement before it can guide another run or
    /// enter history. A safety stop says nothing about the workload itself.
    pub fn measurement_stop(&self, stop: Option<End>) -> Option<StopReason> {
        if !matches!(self.outcome, Outcome::Complete(_) | Outcome::Unmeasured(_)) { return None; }
        if matches!(stop, Some(End::StoppedByGuard(_) | End::RefusedBeforeFirstRun(_))) {
            return Some(StopReason::Cancelled);
        }
        (self.used >= Duration::from_millis(self.run.upper_ms)).then_some(StopReason::Deadline)
    }
}

/// What a session tells its observer.
#[derive(Clone, Copy, Debug)]
pub enum Progress<'a> {
    /// Before a run. Attempts are numbered from one.
    Started { number: u32, run: &'a NextRun },
    /// After it. `stop` is the end of the session when the guard or the person
    /// ended it, which also says who stopped a `Cancelled` attempt.
    Ended { attempt: &'a Attempt, stop: Option<End> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionReport {
    /// Every attempt in order, negative ones included.
    pub attempts: Vec<Attempt>,
    pub end: End,
}

fn measurement_protocol() -> String {
    format!("{}+{}+{REPETITIONS}x{REPETITION_MS}ms+own-thread", env!("CARGO_PKG_VERSION"), identity::SCENARIO_CONTENT_SCHEMA)
}

/// Untagged records still require the same number of passes even though their build is unknown.
pub fn uses_current_protocol(engine: &str) -> bool {
    engine.split_once("+opt-").map_or(engine, |(protocol, _)| protocol) == measurement_protocol()
}

/// Compare only like builds of the in-process generators. This is not a release attestation.
pub fn engine_version() -> String {
    let assertions = if cfg!(debug_assertions) { "on" } else { "off" };
    format!("{}+opt-{}+assert-{assertions}", measurement_protocol(), env!("AUTOFERENCE_CORE_OPT_LEVEL"))
}

/// An attempt of an earlier session, reduced to what later choices need.
#[derive(Clone, Debug, PartialEq)]
pub struct Earlier {
    pub session: u32,
    /// `engine_version` at the time. A result of another version is not
    /// comparable, so it counts for nothing but its replicate number.
    /// Empty when no engine result applies to the current computer class.
    pub engine: String,
    pub question: String,
    pub replicate: u32,
    pub result: EarlierResult,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EarlierResult {
    /// The rate of every phase, in phase order.
    Complete(Vec<RateSummary>),
    Unsuccessful,
    /// Stopped by the person or the guard.
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Examined {
    /// No complete result of any engine version.
    NotYet,
    Partly,
    Enough,
}

/// How well one question has been examined. The latest `ENOUGH_WINDOW` complete
/// results of the current engine version decide, and all of them must agree,
/// also one that varies too much to count. `earlier` must be in order.
pub fn examined(entry: &Candidate, earlier: &[Earlier]) -> Examined {
    let Some(question) = super::reviewed::question(entry) else { return Examined::NotYet };
    if !super::reviewed::accepts_deadline(&question, entry.upper_ms) { return Examined::NotYet; }
    let engine = engine_version();
    let (mut complete, mut current) = (false, vec![]);
    for past in earlier.iter().filter(|e| e.question == question && !e.engine.is_empty()) {
        if let EarlierResult::Complete(rates) = &past.result {
            complete = true;
            if past.engine == engine {
                let Some(answer) = checked_answering(&entry.scenario.phases, rates) else { return Examined::Partly };
                current.push(Complete { session: Some(past.session), replicate: past.replicate, rates: answer });
            }
        }
    }
    match judge(&current) {
        _ if !complete => Examined::NotYet,
        Judgement { enough: true, .. } => Examined::Enough,
        _ => Examined::Partly,
    }
}

struct Complete {
    /// None for the running session.
    session: Option<u32>,
    replicate: u32,
    /// Only rates that answer the question, excluding unrelated background work.
    rates: Vec<RateSummary>,
}

struct Judgement {
    steady: usize,
    enough: bool,
}

fn judge(complete: &[Complete]) -> Judgement {
    let latest = &complete[complete.len().saturating_sub(ENOUGH_WINDOW)..];
    // A copied ordinal cannot establish independence. Check the full comparable
    // history for each recent result, but keep both copies in the agreement test.
    let steady: Vec<_> = latest.iter().filter(|result| {
        relative_spread(&result.rates) <= STEADY_SPREAD
            && complete.iter().filter(|other| other.replicate == result.replicate).nth(1).is_none()
    }).map(|result| result.session).collect();
    let sessions = steady.iter().collect::<BTreeSet<_>>().len();
    let phases = latest.iter().map(|result| result.rates.len()).max().unwrap_or(0);
    let agree = (0..phases).all(|phase| {
        let rates = || latest.iter().map(|result| result.rates.get(phase));
        let highest_minimum = rates().flatten().map(|r| r.minimum).fold(0.0, f64::max);
        rates().all(|r| r.is_some_and(|r| r.upper_bound() >= highest_minimum))
    });
    Judgement { steady: steady.len(), enough: agree && sessions >= ENOUGH_SESSIONS
        && steady.len() >= REPLICATION_TARGET as usize }
}

/// Largest range relative to its median over the phases of one result.
fn relative_spread(rates: &[RateSummary]) -> f64 {
    rates.iter().map(|r| r.spread / r.median).fold(0.0, f64::max)
}

struct History<'a> {
    candidate: &'a Candidate,
    question: String,
    /// Results of the current engine version, in order.
    complete: Vec<Complete>,
    complete_now: u32,
    unsuccessful: u32,
    /// Attempts of any kind with the current engine version.
    tries: u32,
    next_replicate: u32,
}

impl<'a> History<'a> {
    fn new(candidate: &'a Candidate, earlier: &[Earlier], attempts: &[Attempt]) -> Option<Self> {
        let question = super::reviewed::question(candidate)?;
        if !super::reviewed::accepts_deadline(&question, candidate.upper_ms) { return None; }
        let mut history = Self { candidate, question: question.clone(), complete: vec![], complete_now: 0,
            unsuccessful: 0, tries: 0, next_replicate: 0 };
        let engine = engine_version();
        for past in earlier.iter().filter(|e| e.question == question) {
            history.next_replicate = history.next_replicate.max(past.replicate.checked_add(1)?);
            if past.engine != engine { continue; }
            history.tries += 1;
            match &past.result {
                EarlierResult::Complete(rates) => {
                    history.complete.push(Complete { session: Some(past.session), replicate: past.replicate,
                        rates: checked_answering(&candidate.scenario.phases, rates)? });
                }
                EarlierResult::Unsuccessful => history.unsuccessful = MAX_UNSUCCESSFUL - 1,
                EarlierResult::Cancelled => {}
            }
        }
        for attempt in attempts.iter().filter(|a| a.run.question == question) {
            if attempt.run.upper_ms != candidate.upper_ms || attempt.measurement_stop(None).is_some() { return None; }
            let used = attempt.run.scenario.manifest().replicate;
            history.next_replicate = history.next_replicate.max(used.checked_add(1)?);
            history.tries += 1;
            if let Outcome::Complete(phases) = &attempt.outcome {
                history.complete_now += 1;
                history.complete.push(Complete { session: None, replicate: used,
                    rates: measured_answer(&candidate.scenario.phases, phases)? });
            } else if attempt.outcome != Outcome::Stopped(StopReason::Cancelled) {
                history.unsuccessful += 1;
            }
        }
        Some(history)
    }

    fn complete(&self) -> u32 { self.complete.len() as u32 }

    /// The spread of the latest result, when it is a reason to repeat it first.
    fn noise(&self) -> Option<f64> {
        let spread = relative_spread(&self.complete.last()?.rates);
        (spread > STEADY_SPREAD && self.tries < NOISY_TARGET).then_some(spread)
    }

    /// Steady results are still missing, or a new session can add the one that
    /// may settle a question that is not yet `Examined::Enough`.
    fn wanted(&self) -> bool {
        let judgement = judge(&self.complete);
        self.unsuccessful < MAX_UNSUCCESSFUL && self.complete_now < NOISY_TARGET && !judgement.enough
            && (judgement.steady < REPLICATION_TARGET as usize || self.complete_now == 0)
    }
}

fn replicate(candidate: &Candidate, number: u32) -> Option<ValidatedScenario> {
    Scenario { replicate: number, ..candidate.scenario.clone() }.validate().ok()
}

/// Choose the next run, or say why there is none. Pure, and deterministic for
/// a seed. Order: never attempted; then the largest spread above the threshold,
/// for a question with fewer than `NOISY_TARGET` attempts of any kind; then the
/// fewest attempts, so that every question gets its turn. Pass every earlier
/// attempt, failed and stopped ones included; attempts at other questions are ignored. `earlier`
/// holds other sessions in order, `attempts` the current one.
pub fn plan_next(
    candidates: &[Candidate],
    earlier: &[Earlier],
    attempts: &[Attempt],
    remaining: Remaining,
    seed: u64,
) -> Result<NextRun, NothingToRun> {
    let mut histories = candidates.iter().map(|c| History::new(c, earlier, attempts))
        .collect::<Option<Vec<_>>>().ok_or(NothingToRun::InvalidCandidates)?;
    // Ties must not depend on the order in which candidates were supplied.
    histories.sort_by(|a, b| a.question.cmp(&b.question));
    if histories.windows(2).any(|pair| pair[0].question == pair[1].question) {
        return Err(NothingToRun::InvalidCandidates);
    }
    let new = never_attempted(&histories, remaining, seed).ok_or(NothingToRun::InvalidCandidates)?;
    if remaining.runs == 0 {
        return Err(NothingToRun::RunsUsed);
    }
    let open = || histories.iter()
        .filter(|h| h.tries > 0 && h.wanted() && h.candidate.upper_ms <= remaining.time_ms);
    let noisy = || open().filter_map(|h| Some((h, h.noise()?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, relative)| (h, Reason::HighSpread { relative }));
    let least = || open().min_by_key(|h| h.tries)
        .map(|h| (h, Reason::Replication { complete: h.complete() }));
    let Some((history, reason)) = new.map(|h| (h, Reason::NeverMeasured)).or_else(noisy).or_else(least)
    else {
        return Err(if histories.iter().any(History::wanted) { NothingToRun::TimeUsed }
            else { NothingToRun::Finished });
    };
    Ok(NextRun {
        scenario: replicate(history.candidate, history.next_replicate)
            .ok_or(NothingToRun::InvalidCandidates)?,
        question: history.question.clone(),
        upper_ms: history.candidate.upper_ms,
        reason,
    })
}

/// The shared selection over questions. Outer `None`: it refused the input.
fn never_attempted<'h, 'c>(
    histories: &'h [History<'c>],
    remaining: Remaining,
    seed: u64,
) -> Option<Option<&'h History<'c>>> {
    let settings = |h: &History| selection::Settings::from([
        ("question".into(), selection::Setting::Choice(h.question.clone()))]);
    let domain = selection::Domain::new(vec![selection::Parameter {
        name: "question".into(), when: vec![],
        bounds: selection::Bounds::Choices(histories.iter().map(|h| h.question.clone()).collect()),
    }])?;
    let scope = selection::ObjectiveScope {
        domain: "workload".into(), workload: "synthetic".into(), protocol: "w04-session".into(),
        objective: "coverage".into(), metrics: vec![selection::Metric { name: "rate".into(),
            unit: "per-second".into(), direction: selection::Direction::Maximize, limit: None }],
    };
    let pool: Vec<_> = histories.iter().map(|h| selection::Candidate { settings: settings(h),
        cost: Some(selection::Cost { unit: "ms".into(), upper: h.candidate.upper_ms }),
        prediction: None }).collect();
    let attempted: Vec<_> = histories.iter().filter(|h| h.tries > 0).map(settings).collect();
    // No predictions exist, so the whole budget is unguided exploration.
    let budget = selection::Budget { unit: "ms".into(), total: remaining.time_ms,
        protected: remaining.time_ms, max_choices: 1 };
    let chosen = selection::select(&domain, &scope, &pool, &attempted, &budget, seed)?;
    Some(chosen.first().and_then(|c| histories.iter().find(|h| settings(h) == c.settings)))
}

struct Timing {
    interval: Duration,
    maximum_age: Duration,
}

const TIMING: Timing =
    Timing { interval: Duration::from_millis(250), maximum_age: Duration::from_secs(2) };

/// Run one session. `read` supplies one fresh host reading, or `None` when it
/// cannot. It is called before the first run and then at a fixed interval on
/// its own thread. A missing, late, stale or refused reading ends the session.
/// Setting `cancel` ends it for the person, also in the middle of a run. The
/// guard sets it too, so use a new flag for every session, and do not let
/// `read` give up on it: that would report a stop by the person as `NoReading`.
/// Returns only after `read` has returned. `earlier` guides the choices; the
/// limits of the authorization count only the runs of this session.
///
/// `observe` hears of every attempt on the calling thread, before and after the
/// run; its time counts towards the session, not towards the run. It cannot
/// change a run. Its first error ends
/// the session and is returned instead of the report, so that an attempt that
/// could not be kept costs no more time.
pub fn run_session<E>(
    authorization: Authorization,
    candidates: &[Candidate],
    earlier: &[Earlier],
    seed: u64,
    cancel: &AtomicBool,
    observe: impl FnMut(Progress<'_>) -> Result<(), E>,
    read: impl FnMut() -> Option<HostSafetySample> + Send,
) -> Result<SessionReport, E> {
    run_session_with(authorization, candidates, earlier, seed, cancel, observe, read, execute)
}

/// `run_session` with another executor, so that a caller can test its own part
/// of a session without the load and the timing of real work.
#[allow(clippy::too_many_arguments)]
pub fn run_session_with<E>(
    authorization: Authorization,
    candidates: &[Candidate],
    earlier: &[Earlier],
    seed: u64,
    cancel: &AtomicBool,
    observe: impl FnMut(Progress<'_>) -> Result<(), E>,
    read: impl FnMut() -> Option<HostSafetySample> + Send,
    execute: impl Fn(&ValidatedScenario, Limits, &GuardSession, &AtomicBool)
        -> Result<Vec<PhaseMeasurement>, ExecError>,
) -> Result<SessionReport, E> {
    run_with(authorization, candidates, earlier, seed, cancel, TIMING, observe, read, execute)
}

#[allow(clippy::too_many_arguments)]
fn run_with<E>(
    authorization: Authorization,
    candidates: &[Candidate],
    earlier: &[Earlier],
    seed: u64,
    cancel: &AtomicBool,
    timing: Timing,
    mut observe: impl FnMut(Progress<'_>) -> Result<(), E>,
    mut read: impl FnMut() -> Option<HostSafetySample> + Send,
    execute: impl Fn(&ValidatedScenario, Limits, &GuardSession, &AtomicBool)
        -> Result<Vec<PhaseMeasurement>, ExecError>,
) -> Result<SessionReport, E> {
    let start = Instant::now();
    let limits = Limits { memory_ceiling_bytes: authorization.memory_ceiling_bytes,
        repetitions: REPETITIONS, repetition_ms: REPETITION_MS };
    let admitted = CpuReferenceSafety::new(authorization.ram_reserve_bytes, timing.maximum_age)
        .map_err(GuardStop::Refused)
        .and_then(|safety| {
            let swap = before_first_run(&safety, read(), limits.memory_ceiling_bytes)?;
            Ok((safety, swap))
        });
    let (safety, swap) = match admitted {
        Ok(admitted) => admitted,
        Err(stop) => return Ok(SessionReport { attempts: vec![], end: End::RefusedBeforeFirstRun(stop) }),
    };
    // The executor sees only `cancel`. The session obeys `latch`, which keeps
    // the first reason and is out of reach of the planner and the executor.
    let (latch, ended) = (OnceLock::new(), AtomicBool::new(false));
    std::thread::scope(|scope| {
        // Owned by this closure, so a return or panic here ends both threads.
        let (session_open, session_ended) = mpsc::channel::<()>();
        let (send, samples) = mpsc::channel();
        // Reading has its own thread: a read that hangs must not hang the guard.
        let reader = scope.spawn(move || {
            while session_ended.recv_timeout(timing.interval) == Err(mpsc::RecvTimeoutError::Timeout)
                && send.send(read()).is_ok() {}
        });
        let (latch, ended) = (&latch, &ended);
        scope.spawn(move || {
            let stop = watch(&safety, swap, &samples, timing.maximum_age);
            // After the last run a closed channel is no reason to stop.
            if !ended.load(Ordering::Acquire) {
                let _ = latch.set(stop);
                cancel.store(true, Ordering::Release);
            }
        });
        let stopped = || {
            // Pairs with the store above, so a seen cancel implies a seen reason.
            let cancelled = cancel.load(Ordering::Acquire);
            latch.get().map(|&stop| End::StoppedByGuard(stop)).or(cancelled.then_some(End::StoppedByPerson))
        };
        let mut attempts = Vec::new();
        let mut stop = None;
        let end = loop {
            if let Some(end) = stop.or_else(stopped) {
                break Ok(end);
            }
            let now = Instant::now();
            let left = authorization.remaining(now.duration_since(start), attempts.len());
            let run = match plan_next(candidates, earlier, &attempts, left, seed) {
                Ok(run) => run,
                Err(nothing) => break Ok(End::Planner(nothing)),
            };
            if let Err(error) = observe(Progress::Started { number: attempts.len() as u32 + 1, run: &run }) {
                break Err(error);
            }
            // Keeping the attempt may have waited: the run still gets its whole
            // own time, or does not start.
            let begun = Instant::now();
            let fits = authorization.remaining(begun.duration_since(start), attempts.len()).time_ms >= run.upper_ms;
            let result = if fits && stopped().is_none() {
                own_deadline(run.upper_ms, begun)
                    .map_err(|_| ExecError::Stopped(StopReason::ProtocolFault))
                    .and_then(|guard| execute(&run.scenario, limits, &guard, cancel))
            } else { Err(ExecError::Stopped(StopReason::Cancelled)) };
            let used = begun.elapsed();
            let outcome = match result {
                Ok(phases) if !session_shape(&run.scenario.manifest().phases, &phases) =>
                    Outcome::Stopped(StopReason::ProtocolFault),
                Ok(phases) if phases.iter().all(|p| p.rate.is_some()) => Outcome::Complete(phases),
                Ok(phases) => Outcome::Unmeasured(phases),
                Err(ExecError::Stopped(reason)) => Outcome::Stopped(reason),
                Err(error) => Outcome::Failed(error),
            };
            let mut attempt = Attempt { run, outcome, used };
            stop = stopped().or((!fits).then_some(End::Planner(NothingToRun::TimeUsed)));
            if let Some(reason) = attempt.measurement_stop(stop) {
                attempt.outcome = Outcome::Stopped(reason);
            }
            if let Err(error) = observe(Progress::Ended { attempt: &attempt, stop }) {
                break Err(error);
            }
            attempts.push(attempt);
        };
        ended.store(true, Ordering::Release);
        drop(session_open);
        // A panic in `read` already stopped the session; keep the report.
        let _ = reader.join();
        end.map(|end| SessionReport { attempts, end })
    })
}

fn own_deadline(upper_ms: u64, now: Instant) -> Result<GuardSession, ProtocolError> {
    // No controller channel exists here, so the token is never compared.
    GuardBudget::new(upper_ms, StopToken::from_bytes([1; 32])?, MAX_TOTAL_TIME)?.begin(now)
}

fn before_first_run(
    safety: &CpuReferenceSafety,
    sample: Option<HostSafetySample>,
    memory_ceiling_bytes: u64,
) -> Result<SwapCounters, GuardStop> {
    let sample = sample.ok_or(GuardStop::NoReading)?;
    let readback = safety.check(&sample, Instant::now(), Stage::BeforeLaunch, WorkloadDevice::CpuOnly, None)
        .map_err(GuardStop::Refused)?;
    // The reserve must survive a run that uses the whole ceiling.
    let spare = sample.ram_available_bytes.unwrap_or(0)
        .saturating_sub(readback.required_ram_reserve_bytes);
    if spare < memory_ceiling_bytes {
        return Err(GuardStop::Refused(SafetyRefusal::RamReserve));
    }
    Ok(readback.swap)
}

/// Returns the first reason to stop, also when the reader is gone.
fn watch(
    safety: &CpuReferenceSafety,
    swap: SwapCounters,
    samples: &mpsc::Receiver<Option<HostSafetySample>>,
    maximum_age: Duration,
) -> GuardStop {
    let mut expires = Instant::now() + maximum_age;
    loop {
        let wait = expires.saturating_duration_since(Instant::now());
        let Ok(Some(sample)) = samples.recv_timeout(wait) else {
            return GuardStop::NoReading;
        };
        if let Err(refusal) = safety.check(&sample, Instant::now(), Stage::Running,
            WorkloadDevice::CpuOnly, Some(swap)) {
            return GuardStop::Refused(refusal);
        }
        expires = sample.observed_at + maximum_age;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::convert::Infallible;
    use crate::workload::{Arrival, DeclaredEnvironment, Envelope, Locality, Metric, Phase,
        ScenarioFamily, Workload, SCENARIO_VERSION};

    const GIB: u64 = 1 << 30;
    /// Long enough that a busy test machine cannot make a reading late.
    const TEST_TIMING: Timing =
        Timing { interval: Duration::from_millis(1), maximum_age: Duration::from_secs(5) };

    fn candidate(seed: u64, upper_ms: u64) -> Candidate {
        Candidate { upper_ms, scenario: Scenario { version: SCENARIO_VERSION,
            family: ScenarioFamily::Component, seed, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![Phase { workload: Workload::CpuInteger, generator_version: 1,
                depends_on: vec![], start_ms: 0, duration_ms: 100, max_units: 4096, workers: 1,
                working_set_bytes: 0, locality: Locality::None, arrival: Arrival::FixedWork }],
            envelope: Envelope { max_elapsed_ms: 100, max_workers: 1, max_working_set_bytes: 0,
                max_work_units: 4096 } } }
    }

    fn authorization(total_ms: u64, runs: u32) -> Authorization {
        Authorization::new(Duration::from_millis(total_ms), runs, 1 << 20, GIB).unwrap()
    }

    fn left(time_ms: u64, runs: u32) -> Remaining { authorization(time_ms, runs).remaining(Duration::ZERO, 0) }

    fn sample() -> HostSafetySample {
        HostSafetySample { observed_at: Instant::now(), ram_total_bytes: Some(32 * GIB),
            ram_available_bytes: Some(16 * GIB), cpu_max_millidegrees_c: Some(50_000),
            memory_some_hundredths: Some(0), memory_full_hundredths: Some(0),
            io_full_hundredths: Some(0), swap: Some(SwapCounters { input_bytes: 0, output_bytes: 0 }) }
    }

    fn measured(relative: f64) -> Vec<PhaseMeasurement> {
        vec![PhaseMeasurement { phase_index: 0, metric: Metric::CorrectWorkPerSecond,
            correct_units: 4096, repetitions: REPETITIONS, first_pass_ns: Some(1),
            rate: Some(RateSummary { median: 100.0, minimum: 100.0, spread: 100.0 * relative }) }]
    }

    /// A session that nobody observes.
    #[allow(clippy::too_many_arguments)]
    fn run_with(authorization: Authorization, candidates: &[Candidate], earlier: &[Earlier], seed: u64,
        cancel: &AtomicBool, timing: Timing, read: impl FnMut() -> Option<HostSafetySample> + Send,
        execute: impl Fn(&ValidatedScenario, Limits, &GuardSession, &AtomicBool)
            -> Result<Vec<PhaseMeasurement>, ExecError>) -> SessionReport {
        let Ok(report) = super::run_with(authorization, candidates, earlier, seed, cancel, timing,
            |_| Ok::<_, Infallible>(()), read, execute);
        report
    }

    /// An endless run: it ends only through the guard or its own deadline.
    fn until_stopped(_: &ValidatedScenario, _: Limits, guard: &GuardSession, cancel: &AtomicBool)
        -> Result<Vec<PhaseMeasurement>, ExecError> {
        loop {
            if cancel.load(Ordering::Relaxed) { return Err(ExecError::Stopped(StopReason::Cancelled)); }
            if let Some(reason) = guard.stop_reason(Instant::now(), None) {
                return Err(ExecError::Stopped(reason));
            }
            std::thread::yield_now();
        }
    }

    /// Follow the planner with invented outcomes until it stops.
    fn follow(candidates: &[Candidate], seed: u64, outcome: impl FnMut(&NextRun) -> Outcome)
        -> (Vec<Attempt>, NothingToRun) {
        follow_after(candidates, &[], seed, outcome)
    }

    fn follow_after(candidates: &[Candidate], earlier: &[Earlier], seed: u64,
        mut outcome: impl FnMut(&NextRun) -> Outcome) -> (Vec<Attempt>, NothingToRun) {
        let mut attempts = Vec::new();
        loop {
            match plan_next(candidates, earlier, &attempts, left(1000, 100), seed) {
                Ok(run) => {
                    let outcome = outcome(&run);
                    attempts.push(Attempt { run, outcome, used: Duration::ZERO });
                }
                Err(nothing) => return (attempts, nothing),
            }
            assert!(attempts.len() < 100, "the planner never finishes");
        }
    }

    fn seed_of(attempt: &Attempt) -> u64 { attempt.run.scenario.manifest().seed }

    #[test]
    fn zero_or_excessive_authorizations_are_refused_and_the_rest_only_shrinks() {
        let time = Duration::from_secs(1);
        assert!(Authorization::new(time, 1, 1, 1).is_some());
        assert!(Authorization::new(MAX_TOTAL_TIME, MAX_RUNS, MAX_MEMORY_CEILING_BYTES, MAX_RAM_RESERVE_BYTES).is_some());
        for (time, runs, ceiling, reserve) in [
            (Duration::ZERO, 1, 1, 1), (time, 0, 1, 1), (time, 1, 0, 1), (time, 1, 1, 0),
            (MAX_TOTAL_TIME + Duration::from_nanos(1), 1, 1, 1), (time, MAX_RUNS + 1, 1, 1),
            (time, 1, MAX_MEMORY_CEILING_BYTES + 1, 1), (time, 1, 1, MAX_RAM_RESERVE_BYTES + 1),
        ] {
            assert!(Authorization::new(time, runs, ceiling, reserve).is_none());
        }
        let authorization = authorization(1000, 3);
        assert_eq!(authorization.remaining(Duration::from_millis(400), 1), Remaining { time_ms: 600, runs: 2 });
        assert_eq!(authorization.remaining(Duration::from_secs(9), 9), Remaining { time_ms: 0, runs: 0 });
    }

    #[test]
    fn new_questions_come_first_then_the_noisiest_then_the_least_repeated() {
        let candidates: Vec<_> = (0..3).map(|seed| candidate(seed, 10)).collect();
        let (attempts, nothing) = follow(&candidates, 7, |run| Outcome::Complete(measured(
            match (run.scenario.manifest().seed, run.scenario.manifest().replicate) {
                (1, 0) => 0.3,
                (2, 0) => 0.5,
                _ => 0.01,
            })));
        assert_eq!(nothing, NothingToRun::Finished);
        // The two varying results do not count, so both questions get one more.
        assert_eq!(attempts.len(), 3 * REPLICATION_TARGET as usize + 2);
        assert!(attempts[..3].iter().all(|a| a.run.reason == Reason::NeverMeasured));
        assert_eq!((seed_of(&attempts[3]), attempts[3].run.reason), (2, Reason::HighSpread { relative: 0.5 }));
        assert_eq!((seed_of(&attempts[4]), attempts[4].run.reason), (1, Reason::HighSpread { relative: 0.3 }));
        assert_eq!((seed_of(&attempts[5]), attempts[5].run.reason), (0, Reason::Replication { complete: 1 }));
        assert!(attempts[6..9].iter().all(|a| a.run.reason == Reason::Replication { complete: 2 }));
        assert!(attempts[9..].iter().all(|a| a.run.reason == Reason::Replication { complete: 3 }));
    }

    fn question(candidate: &Candidate) -> String {
        identity::scenario_content_reference(&replicate(candidate, 0).unwrap()).unwrap()
    }

    fn earlier(candidate: &Candidate, session: u32, replicate: u32, result: EarlierResult) -> Earlier {
        Earlier { session, engine: engine_version(), question: question(candidate), replicate, result }
    }

    /// A complete result with one phase, from `minimum` to `minimum + spread`.
    fn complete(minimum: f64, spread: f64) -> EarlierResult {
        EarlierResult::Complete(vec![RateSummary { median: minimum, minimum, spread }])
    }

    #[test]
    fn earlier_sessions_guide_the_choice_and_their_replicates_are_not_repeated() {
        let candidates = [candidate(0, 10), candidate(1, 10), candidate(2, 10)];
        let past = [
            earlier(&candidates[0], 1, 0, complete(100.0, 0.0)),
            earlier(&candidates[0], 1, 4, EarlierResult::Cancelled),
            earlier(&candidates[1], 1, 0, complete(100.0, 0.0)),
            earlier(&candidates[1], 2, 1, complete(100.0, 30.0)),
        ];
        let next = |candidates: &[Candidate], past: &[Earlier]| {
            let run = plan_next(candidates, past, &[], left(1000, 9), 0).unwrap();
            (run.scenario.manifest().seed, run.scenario.manifest().replicate, run.reason)
        };
        assert_eq!(next(&candidates, &past), (2, 0, Reason::NeverMeasured));
        assert_eq!(next(&candidates[..2], &past), (1, 2, Reason::HighSpread { relative: 0.3 }));
        assert_eq!(next(&candidates[..1], &past), (0, 5, Reason::Replication { complete: 1 }));
    }

    /// Play one session of at most `runs` attempts after `past` and add it there.
    /// A cancelled attempt ends the session, as it does for a real one.
    fn play(candidates: &[Candidate], past: &mut Vec<Earlier>, runs: u32, seed: u64,
        mut outcome: impl FnMut(&NextRun) -> Outcome) -> Vec<Attempt> {
        let session = past.last().map_or(1, |e| e.session + 1);
        let mut attempts = vec![];
        while let Ok(run) = plan_next(candidates, past, &attempts,
            authorization(1000, runs).remaining(Duration::ZERO, attempts.len()), seed) {
            assert!(attempts.len() < 100, "the planner never finishes");
            let outcome = outcome(&run);
            attempts.push(Attempt { run, outcome, used: Duration::ZERO });
            if attempts.last().unwrap().outcome == Outcome::Stopped(StopReason::Cancelled) { break; }
        }
        past.extend(attempts.iter().map(|a| Earlier { session, engine: engine_version(),
            question: a.run.question.clone(), replicate: a.run.scenario.manifest().replicate,
            result: match &a.outcome {
                Outcome::Complete(phases) => EarlierResult::Complete(phases.iter().filter_map(|p| p.rate).collect()),
                Outcome::Stopped(StopReason::Cancelled) => EarlierResult::Cancelled,
                _ => EarlierResult::Unsuccessful,
            } }));
        attempts
    }

    /// Runs and verdict of each session on one question. The result depends on
    /// the session and the position in it, both from one.
    fn sessions<const N: usize>(mut result: impl FnMut(usize, usize) -> Vec<PhaseMeasurement>)
        -> [(usize, Examined); N] {
        let this = [candidate(0, 10)];
        let mut past = vec![];
        std::array::from_fn(|index| {
            let mut number = 0;
            let attempts = play(&this, &mut past, 100, 0, |_| {
                number += 1;
                Outcome::Complete(result(index + 1, number))
            });
            (attempts.len(), examined(&this[0], &past))
        })
    }

    #[test]
    fn a_second_session_adds_what_one_session_cannot_and_a_third_has_nothing_left() {
        use Examined::{Enough, Partly};
        assert_eq!(sessions(|_, _| measured(0.01)), [(3, Partly), (1, Enough), (0, Enough)]);
        // The limit itself is steady for the planner and for the verdict.
        assert_eq!(sessions(|_, _| measured(STEADY_SPREAD)), [(3, Partly), (1, Enough), (0, Enough)]);
        // A varying result is not the one that was missing.
        assert_eq!(sessions(|session, _| measured(if session == 2 { 0.2 } else { 0.01 })),
            [(3, Partly), (1, Partly), (1, Enough), (0, Enough)]);
    }

    #[test]
    fn varying_results_are_repeated_in_every_session_but_never_without_end() {
        use Examined::{Enough, Partly};
        let bound = NOISY_TARGET as usize;
        assert_eq!(sessions(|_, _| measured(0.121)), [(bound, Partly); 3]);
        assert_eq!(sessions(|session, _| measured(if session == 1 { 0.3 } else { 0.01 })),
            [(bound, Partly), (3, Partly), (1, Enough), (0, Enough)]);
    }

    #[test]
    fn a_disagreement_is_tested_once_per_session_until_the_old_results_leave_the_window() {
        use Examined::{Enough, Partly};
        let changed = || {
            let mut phases = measured(0.01);
            phases[0].rate = Some(RateSummary { median: 150.0, minimum: 150.0, spread: 1.0 });
            phases
        };
        assert_eq!(sessions(|session, _| if session == 1 { measured(0.01) } else { changed() }),
            [(3, Partly), (1, Partly), (1, Partly), (1, Partly), (1, Partly), (1, Enough), (0, Enough)]);
        // One deviating result blocks for as long as it is among the latest five.
        assert_eq!(sessions(|session, _| if session == 2 { changed() } else { measured(0.01) }),
            [(3, Partly), (1, Partly), (1, Partly), (1, Partly), (1, Partly), (1, Partly), (1, Enough)]);
    }

    #[test]
    fn a_question_that_always_varies_does_not_starve_the_others() {
        for (varying, seed) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let candidates = [candidate(0, 10), candidate(1, 10)];
            let steady = question(&candidates[1 - varying as usize]);
            let mut past = vec![];
            for _ in 0..4 {
                play(&candidates, &mut past, 4, seed, |run| Outcome::Complete(measured(
                    if run.scenario.manifest().seed == varying { 0.5 } else { 0.01 })));
            }
            assert_eq!(examined(&candidates[1 - varying as usize], &past), Examined::Enough);
            assert!(past.iter().any(|e| e.session == 4 && e.question != steady), "it still gets its turn");
        }
    }

    #[test]
    fn a_question_that_the_guard_stops_does_not_end_every_session_first() {
        for (stopped, seed) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let candidates = [candidate(0, 10), candidate(1, 10)];
            let other = question(&candidates[1 - stopped as usize]);
            let mut past = vec![];
            for _ in 0..8 {
                play(&candidates, &mut past, 4, seed, |run| if run.scenario.manifest().seed == stopped {
                    Outcome::Stopped(StopReason::Cancelled)
                } else { Outcome::Complete(measured(0.01)) });
            }
            assert_eq!(examined(&candidates[1 - stopped as usize], &past), Examined::Enough);
            assert!(past.iter().filter(|e| e.question != other).count() >= 3, "it is not given up");
        }
    }

    #[test]
    fn a_varying_question_that_the_guard_then_stops_does_not_end_every_session_first() {
        let candidates = [candidate(0, 10), candidate(1, 10)];
        let varying = question(&candidates[0]);
        let mut past = vec![earlier(&candidates[0], 1, 0, complete(100.0, 50.0)),
            earlier(&candidates[1], 1, 0, complete(100.0, 100.0))];
        for _ in 0..12 {
            play(&candidates, &mut past, 4, 0, |run| if run.question == varying {
                Outcome::Stopped(StopReason::Cancelled)
            } else { Outcome::Complete(measured(0.01)) });
        }
        assert_eq!(examined(&candidates[1], &past), Examined::Enough);
    }

    #[test]
    fn results_of_another_engine_version_only_reserve_their_replicate() {
        let candidates = [candidate(0, 10)];
        for result in [complete(100.0, 90.0), EarlierResult::Unsuccessful] {
            let past: Vec<_> = (0..5).map(|replicate| Earlier { engine: "0.0.0".into(),
                ..earlier(&candidates[0], 1, replicate, result.clone()) }).collect();
            let run = plan_next(&candidates, &past, &[], left(1000, 9), 0).unwrap();
            assert_eq!((run.reason, run.scenario.manifest().replicate), (Reason::NeverMeasured, 5));
        }
    }

    #[test]
    fn earlier_failures_leave_one_try_in_every_session() {
        let candidates = [candidate(0, 6000)];
        let past: Vec<_> = (0..4).map(|n| earlier(&candidates[0], 1, n, EarlierResult::Unsuccessful)).collect();
        let report = run_with(authorization(60_000, 9), &candidates, &past, 0, &AtomicBool::new(false),
            TEST_TIMING, || Some(sample()), |_, _, _, _| Err(ExecError::Repetitions));
        assert_eq!((report.attempts.len(), report.end), (1, End::Planner(NothingToRun::Finished)));
    }

    #[test]
    fn runs_of_earlier_sessions_do_not_spend_this_authorization() {
        let candidates = [candidate(0, 6000), candidate(1, 6000)];
        let past: Vec<_> = (0..2).map(|n| earlier(&candidates[0], 1, n, complete(100.0, 0.0))).collect();
        let report = run_with(authorization(60_000, 2), &candidates, &past, 0, &AtomicBool::new(false),
            TEST_TIMING, || Some(sample()), |_, _, _, _| Ok(measured(0.0)));
        assert_eq!((report.attempts.len(), report.end), (2, End::Planner(NothingToRun::RunsUsed)));
        assert!(report.attempts.iter().all(|a| seed_of(a) == 1), "the other question has two results already");
    }

    #[test]
    fn a_comparison_is_judged_by_the_compared_work() {
        use super::super::reviewed::{self, Kind};
        let rate = |minimum: f64, spread: f64| RateSummary { median: minimum, minimum, spread };
        let (steady, varying) = (rate(99.0, 2.0), rate(50.0, 90.0));
        let judge = |kind, results: [Vec<RateSummary>; 2]| {
            let entry = reviewed::candidates(kind).swap_remove(0);
            let past: Vec<_> = (0..4).map(|n| earlier(&entry, n, n,
                EarlierResult::Complete(results[n as usize % 2].clone()))).collect();
            examined(&entry, &past)
        };
        let beside = |work, reader| vec![steady, work, reader, steady];
        assert_eq!(judge(Kind::BesideMemory, [beside(steady, varying), beside(steady, rate(10.0, 5.0))]),
            Examined::Enough, "the memory reader may vary");
        assert_eq!(judge(Kind::BesideMemory, [beside(varying, steady), beside(varying, steady)]), Examined::Partly);
        // Two threads that swap a fast and a slow core do the same work together.
        let (fast, slow) = (rate(120.0, 2.0), rate(80.0, 2.0));
        assert_eq!(judge(Kind::ManyThreads, [vec![steady, fast, slow, steady], vec![steady, slow, fast, steady]]),
            Examined::Enough);
    }

    #[test]
    fn impossible_rates_cannot_settle_a_question() {
        let entry = super::super::reviewed::candidates(super::super::reviewed::Kind::ManyThreads).remove(0);
        for rate in [
            RateSummary { median: 100.0, minimum: 1.0, spread: 0.0 },
            RateSummary { median: 0.5, minimum: 0.5, spread: f64::MAX },
            RateSummary { median: f64::MAX, minimum: f64::MAX, spread: 0.0 },
        ] {
            let past: Vec<_> = (0..4).map(|n| earlier(&entry, n, n,
                EarlierResult::Complete(vec![rate; entry.scenario.phases.len()]))).collect();
            assert_eq!(examined(&entry, &past), Examined::Partly);
            assert!(History::new(&entry, &past, &[]).is_none());
        }
    }

    #[test]
    fn damaged_phase_counts_cannot_settle_a_question() {
        let entry = super::super::reviewed::candidates(super::super::reviewed::Kind::BesideMemory).remove(0);
        let steady = RateSummary { median: 100.0, minimum: 99.0, spread: 2.0 };
        for count in [0, 3, 5] {
            let past: Vec<_> = (0..4).map(|n| earlier(&entry, n, n,
                EarlierResult::Complete(vec![steady; count]))).collect();
            assert_eq!(examined(&entry, &past), Examined::Partly);
            assert!(History::new(&entry, &past, &[]).is_none());
        }
    }

    #[test]
    fn mismatched_phase_evidence_cannot_complete_a_session_measurement() {
        let entry = candidate(0, 1000);
        let with_count = |count| {
            let mut phases = measured(0.0);
            phases[0].repetitions = count;
            phases
        };
        let mut partial = measured(0.0);
        partial[0].correct_units -= 1;
        let mut bytes = measured(0.0);
        bytes[0].metric = Metric::BytesPerSecond;
        let mut elapsed = measured(0.0);
        elapsed[0].metric = Metric::ElapsedNs;
        for phases in [with_count(REPETITIONS - 1), with_count(REPETITIONS + 1), vec![], bytes, partial, elapsed] {
            let report = run_with(authorization(60_000, 1), std::slice::from_ref(&entry), &[], 0,
                &AtomicBool::new(false), TEST_TIMING, || Some(sample()), |_, _, _, _| Ok(phases.clone()));
            assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::ProtocolFault));
            let (attempts, _) = follow(std::slice::from_ref(&entry), 0, |_| Outcome::Complete(phases.clone()));
            assert!(History::new(&entry, &[], &attempts).is_none());
        }
    }

    #[test]
    fn damaged_phase_order_in_a_live_attempt_stops_planning() {
        let entry = candidate(0, 10);
        let (attempts, _) = follow(std::slice::from_ref(&entry), 0, |_| {
            let mut phases = measured(0.0);
            phases[0].phase_index = 1;
            Outcome::Complete(phases)
        });
        assert_eq!(attempts.len(), 1);
        assert!(History::new(&entry, &[], &attempts).is_none());
    }

    #[test]
    fn copied_replicates_cannot_supply_a_second_session_or_a_third_result() {
        let entry = candidate(0, 10);
        let result = |session, n| earlier(&entry, session, n, complete(100.0, 0.0));
        let next = |past: &[Earlier]| plan_next(std::slice::from_ref(&entry), past, &[], left(1000, 5), 0);
        let mut past = vec![result(1, 0), result(1, 1), result(2, 1)];
        assert_eq!(examined(&entry, &past), Examined::Partly);
        let fresh = next(&past).unwrap();
        assert_eq!(fresh.scenario.manifest().replicate, 2);
        // Neither copy can count as a third independent measurement.
        past.push(result(2, 2));
        assert_eq!(examined(&entry, &past), Examined::Partly);
        past.push(result(2, 3));
        assert_eq!(examined(&entry, &past), Examined::Enough);
        assert_eq!(next(&past), Err(NothingToRun::Finished));
        if let EarlierResult::Complete(rates) = &mut past[1].result {
            rates[0] = RateSummary { median: 150.0, minimum: 150.0, spread: 0.0 };
        }
        assert_eq!(examined(&entry, &past), Examined::Partly, "conflicting copies still count against agreement");
        assert_eq!(next(&past).unwrap().scenario.manifest().replicate, 4);
    }

    #[test]
    fn copies_outside_the_window_do_not_lend_a_session_to_recent_evidence() {
        let entry = candidate(0, 10);
        let mut past: Vec<_> = [0, 1, 2, 3, 4, 0].into_iter().enumerate()
            .map(|(i, n)| earlier(&entry, if i == 5 { 2 } else { 1 }, n, complete(100.0, 0.0))).collect();
        assert_eq!(examined(&entry, &past), Examined::Partly);
        past[0].engine = "old".into();
        assert_eq!(examined(&entry, &past), Examined::Enough);
        past[0].engine.clear();
        assert_eq!(examined(&entry, &past), Examined::Enough);
    }

    #[test]
    fn enough_needs_steady_agreeing_results_of_this_version_from_two_sessions() {
        let (this, other) = (candidate(0, 10), candidate(1, 10));
        let judge = |results: &[(u32, EarlierResult)]| {
            let past: Vec<_> = (0..).zip(results).map(|(n, (session, result))|
                earlier(&this, *session, n, result.clone())).collect();
            examined(&this, &past)
        };
        let steady = || complete(100.0, 12.0);
        assert_eq!(judge(&[(1, steady()), (1, steady()), (2, steady())]), Examined::Enough);
        // Ranges that only touch still overlap.
        assert_eq!(judge(&[(1, steady()), (1, steady()), (2, complete(112.0, 1.0))]), Examined::Enough);
        // A varying result that agrees does not count and does not harm.
        assert_eq!(judge(&[(1, steady()), (1, steady()), (2, steady()), (2, complete(90.0, 50.0))]), Examined::Enough);
        for partly in [
            vec![(1, steady())],
            vec![(1, steady()), (2, steady())],
            vec![(1, steady()), (1, steady()), (1, steady())],
            vec![(1, steady()), (1, steady()), (2, complete(100.0, 12.1))],
            vec![(1, steady()), (1, steady()), (2, complete(112.1, 1.0))],
            vec![(1, steady()), (1, steady()), (2, steady()), (2, complete(50.0, 49.0))],
        ] {
            assert_eq!(judge(&partly), Examined::Partly, "{partly:?}");
        }
        assert_eq!(judge(&[]), Examined::NotYet);
        assert_eq!(judge(&[(1, EarlierResult::Unsuccessful), (2, EarlierResult::Cancelled)]), Examined::NotYet);

        let mut past: Vec<_> = [1, 1, 2].iter().zip(0..).map(|(&session, n)|
            earlier(&this, session, n, steady())).collect();
        assert_eq!(examined(&this, &past), Examined::Enough);
        assert_eq!(examined(&other, &past), Examined::NotYet);
        past.iter_mut().for_each(|e| e.engine = "0.0.0".into());
        assert_eq!(examined(&this, &past), Examined::Partly);
    }

    #[test]
    fn every_compared_rate_must_be_steady_and_agree() {
        let this = super::super::reviewed::candidates(super::super::reviewed::Kind::BesideMemory).swap_remove(0);
        let judge = |second: [RateSummary; 3]| {
            let first = RateSummary { median: 100.0, minimum: 100.0, spread: 1.0 };
            let past: Vec<_> = [1, 1, 2].iter().zip(0..).zip(second).map(|((&session, n), second)|
                earlier(&this, session, n, EarlierResult::Complete(vec![first, second, first, first]))).collect();
            examined(&this, &past)
        };
        let rate = |minimum, spread| RateSummary { median: minimum, minimum, spread };
        assert_eq!(judge([rate(10.0, 1.0); 3]), Examined::Enough);
        assert_eq!(judge([rate(10.0, 1.0), rate(10.0, 1.0), rate(10.0, 1.3)]), Examined::Partly);
        assert_eq!(judge([rate(10.0, 1.0), rate(10.0, 1.0), rate(12.0, 1.0)]), Examined::Partly);
    }

    #[test]
    fn replicates_differ_but_share_their_question() {
        let (attempts, _) = follow(&[candidate(4, 10)], 0, |_| Outcome::Complete(measured(0.0)));
        let reference = |a: &Attempt| identity::scenario_content_reference(&a.run.scenario).unwrap();
        assert_eq!(attempts[0].run.question, reference(&attempts[0]));
        for (number, attempt) in (0..).zip(&attempts) {
            assert_eq!(attempt.run.question, attempts[0].run.question);
            assert_eq!(attempt.run.scenario.manifest().replicate, number);
            assert_eq!(seed_of(attempt), 4);
        }
        assert_ne!(reference(&attempts[0]), reference(&attempts[1]));
        assert_ne!(attempts[0].run.scenario.item(0, 0), attempts[1].run.scenario.item(0, 0));
    }

    #[test]
    fn a_candidate_that_stays_noisy_or_keeps_failing_is_not_repeated_without_end() {
        let (noisy, nothing) = follow(&[candidate(0, 10)], 0, |_| Outcome::Complete(measured(0.9)));
        assert_eq!((noisy.len() as u32, nothing), (NOISY_TARGET, NothingToRun::Finished));
        for outcome in [
            Outcome::Failed(ExecError::IncorrectOutput { phase: 0, ordinal: 0 }),
            Outcome::Stopped(StopReason::Deadline),
            Outcome::Unmeasured(vec![]),
        ] {
            let candidates = [candidate(0, 10), candidate(1, 10)];
            let (attempts, nothing) = follow(&candidates, 0, |run|
                if run.scenario.manifest().seed == 0 { outcome.clone() } else { Outcome::Complete(measured(0.0)) });
            assert_eq!(nothing, NothingToRun::Finished);
            let count = |seed| attempts.iter().filter(|a| seed_of(a) == seed).count() as u32;
            assert_eq!((count(0), count(1)), (MAX_UNSUCCESSFUL, REPLICATION_TARGET));
        }
    }

    #[test]
    fn stops_by_the_person_or_the_guard_do_not_close_a_candidate() {
        let mut calls = 0;
        let (attempts, nothing) = follow(&[candidate(0, 10)], 0, |_| {
            calls += 1;
            if calls <= 4 { Outcome::Stopped(StopReason::Cancelled) } else { Outcome::Complete(measured(0.0)) }
        });
        assert_eq!((attempts.len() as u32, nothing), (4 + REPLICATION_TARGET, NothingToRun::Finished));
        for (number, attempt) in (0..).zip(&attempts) {
            assert_eq!(attempt.run.scenario.manifest().replicate, number);
        }
    }

    #[test]
    fn a_seed_fixes_the_order_and_the_supplied_order_does_not_matter() {
        let candidates: Vec<_> = (0..6).map(|seed| candidate(seed, 10)).collect();
        let reversed: Vec<_> = candidates.iter().rev().cloned().collect();
        let order = |candidates: &[Candidate], seed| follow(candidates, seed,
            |_| Outcome::Complete(measured(0.2))).0;
        assert_eq!(order(&candidates, 1), order(&candidates, 1));
        assert_eq!(order(&candidates, 1), order(&reversed, 1));
        assert!((2..10).any(|seed| order(&candidates, seed) != order(&candidates, 1)));
    }

    #[test]
    fn the_planner_stays_within_what_remains_and_refuses_bad_lists() {
        let plan = |candidates: &[Candidate], remaining| plan_next(candidates, &[], &[], remaining, 0);
        let pair = [candidate(0, 11), candidate(1, 10)];
        assert_eq!(plan(&pair, left(10, 1)).unwrap().upper_ms, 10);
        assert_eq!(plan(&pair, left(9, 1)), Err(NothingToRun::TimeUsed));
        assert_eq!(plan(&pair, Remaining { time_ms: 10, runs: 0 }), Err(NothingToRun::RunsUsed));
        // Repetition obeys the same time limit as a first run.
        let run = plan(&pair[1..], left(10, 1)).unwrap();
        let earlier = [Attempt { run, outcome: Outcome::Complete(measured(0.5)), used: Duration::ZERO }];
        assert_eq!(plan_next(&pair[1..], &[], &earlier, left(9, 1), 0), Err(NothingToRun::TimeUsed));
        let mut other_replicate = candidate(0, 11);
        other_replicate.scenario.replicate = 3;
        let mut invalid = candidate(5, 10);
        invalid.scenario.phases.clear();
        for bad in [vec![], vec![candidate(0, 0)], vec![invalid], vec![candidate(0, 11), other_replicate]] {
            assert_eq!(plan(&bad, left(100, 1)), Err(NothingToRun::InvalidCandidates));
        }
    }

    #[test]
    fn a_missing_or_refused_reading_refuses_before_the_first_run() {
        let missing_temperature = HostSafetySample { cpu_max_millidegrees_c: None, ..sample() };
        // Enough for the reserve, but not for the reserve and the ceiling.
        let no_room = HostSafetySample { ram_available_bytes: Some(8 * GIB + 1), ..sample() };
        for (first, stop) in [
            (None, GuardStop::NoReading),
            (Some(missing_temperature), GuardStop::Refused(SafetyRefusal::MissingCpuTemperature)),
            (Some(no_room), GuardStop::Refused(SafetyRefusal::RamReserve)),
        ] {
            let mut first = Some(first);
            let report = run_with(authorization(60_000, 9), &[candidate(0, 10_000)], &[], 0, &AtomicBool::new(false), TEST_TIMING,
                move || first.take().unwrap_or_else(|| Some(sample())), |_, _, _, _| panic!("ran"));
            assert_eq!(report, SessionReport { attempts: vec![], end: End::RefusedBeforeFirstRun(stop) });
        }
    }

    #[test]
    fn a_bad_reading_stops_the_run_and_the_stopped_attempt_is_kept() {
        type Later = fn() -> Option<HostSafetySample>;
        let cases: [(Later, GuardStop); 5] = [
            (|| Some(HostSafetySample { cpu_max_millidegrees_c: Some(85_001), ..sample() }),
                GuardStop::Refused(SafetyRefusal::CpuTemperature)),
            (|| Some(HostSafetySample { cpu_max_millidegrees_c: None, ..sample() }),
                GuardStop::Refused(SafetyRefusal::MissingCpuTemperature)),
            (|| Some(HostSafetySample { observed_at: Instant::now().checked_sub(Duration::from_secs(6)).unwrap(),
                ..sample() }), GuardStop::Refused(SafetyRefusal::StaleOrFuture)),
            (|| None, GuardStop::NoReading),
            (|| panic!("reader fault"), GuardStop::NoReading),
        ];
        for (later, stop) in cases {
            // The reading turns bad only once the run has started, however slow the machine is.
            let started = AtomicBool::new(false);
            let report = run_with(authorization(60_000, 9), &[candidate(0, 30_000)], &[], 0, &AtomicBool::new(false), TEST_TIMING, || {
                if started.load(Ordering::Acquire) { later() } else { Some(sample()) }
            }, |scenario, limits, guard, cancel| {
                started.store(true, Ordering::Release);
                until_stopped(scenario, limits, guard, cancel)
            });
            assert_eq!(report.end, End::StoppedByGuard(stop));
            assert_eq!(report.attempts.len(), 1);
            assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
            assert_eq!(report.attempts[0].run.reason, Reason::NeverMeasured);
        }
    }

    #[test]
    fn a_person_can_stop_before_and_during_a_run() {
        let report = run_with(authorization(60_000, 9), &[candidate(0, 30_000)], &[], 0,
            &AtomicBool::new(true), TEST_TIMING, || Some(sample()), until_stopped);
        assert_eq!((report.attempts.len(), report.end), (0, End::StoppedByPerson));

        let cancel = AtomicBool::new(false);
        let report = run_with(authorization(60_000, 9), &[candidate(0, 30_000)], &[], 0, &cancel,
            TEST_TIMING, || Some(sample()), |scenario, limits, guard, cancel| {
                cancel.store(true, Ordering::Release);
                until_stopped(scenario, limits, guard, cancel)
            });
        assert_eq!(report.end, End::StoppedByPerson);
        assert_eq!(report.attempts.len(), 1);
        assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
    }

    #[test]
    fn a_reading_that_hangs_stops_the_run() {
        let (release, released) = mpsc::channel::<()>();
        let mut first = true;
        let timing = Timing { interval: Duration::from_millis(1), maximum_age: Duration::from_secs(3) };
        let report = run_with(authorization(60_000, 9), &[candidate(0, 30_000)], &[], 0, &AtomicBool::new(false), timing, move || {
            if !std::mem::take(&mut first) { let _ = released.recv(); }
            Some(sample())
        }, |plan, limits, guard, cancel| {
            let result = until_stopped(plan, limits, guard, cancel);
            release.send(()).unwrap();
            result
        });
        assert_eq!(report.end, End::StoppedByGuard(GuardStop::NoReading));
        assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
    }

    #[test]
    fn the_observer_sees_every_attempt_before_and_after_it_and_who_stopped_it() {
        let seen = RefCell::new(vec![]);
        let candidates = [candidate(0, 6000), candidate(1, 6000)];
        for (runs, by_guard) in [(2, false), (9, true)] {
            let started = AtomicBool::new(false);
            let cancel = AtomicBool::new(false);
            let calls = Cell::new(0);
            let report = super::run_with(authorization(60_000, runs), &candidates, &[], 0, &cancel, TEST_TIMING,
                |progress| Ok::<_, Infallible>(seen.borrow_mut().push(match progress {
                    Progress::Started { number, run } => (number, run.question.clone(), None, calls.get()),
                    Progress::Ended { attempt, stop } => (0, attempt.run.question.clone(), stop, calls.get()),
                })),
                || if started.load(Ordering::Acquire) { None } else { Some(sample()) },
                |plan, limits, guard, cancel| {
                    calls.set(calls.get() + 1);
                    if calls.get() == 1 { return Ok(measured(0.0)); }
                    if by_guard { started.store(true, Ordering::Release) } else { cancel.store(true, Ordering::Release) }
                    until_stopped(plan, limits, guard, cancel)
                }).unwrap();
            let stop = if by_guard { End::StoppedByGuard(GuardStop::NoReading) } else { End::StoppedByPerson };
            assert_eq!(report.end, stop);
            let question = |index: usize| report.attempts[index].run.question.clone();
            assert_eq!(seen.take(), [(1, question(0), None, 0), (0, question(0), None, 1),
                (2, question(1), None, 1), (0, question(1), Some(stop), 2)]);
        }
    }

    #[test]
    fn an_observer_error_reaches_the_caller_and_ends_the_session() {
        // The first call is before the first run, the second one after it.
        for (failing_call, expected_runs) in [(1, 0), (2, 1), (3, 1)] {
            let (calls, runs) = (Cell::new(0), Cell::new(0));
            let result = super::run_with(authorization(60_000, 9), &[candidate(0, 6000)], &[], 0,
                &AtomicBool::new(false), TEST_TIMING, |_| {
                    calls.set(calls.get() + 1);
                    if calls.get() == failing_call { Err("not kept") } else { Ok(()) }
                }, || Some(sample()), |_, _, _, _| { runs.set(runs.get() + 1); Ok(measured(0.0)) });
            assert_eq!((result, calls.get(), runs.get()), (Err("not kept"), failing_call, expected_runs));
        }
    }

    #[test]
    fn a_slow_observer_takes_no_time_from_the_run_but_does_from_the_session() {
        // Total time, estimate and wait in ms; the last case has too little left.
        for (total, upper, wait, fits) in [(60_000, 6000, 50, true), (6000, 5000, 1100, false)] {
            let waited = Cell::new(None);
            let runs = Cell::new(0);
            let report = super::run_with(authorization(total, 1), &[candidate(0, upper)], &[], 0,
                &AtomicBool::new(false), TEST_TIMING, |progress| {
                    if matches!(progress, Progress::Started { .. }) {
                        std::thread::sleep(Duration::from_millis(wait));
                        waited.set(Some(Instant::now()));
                    }
                    Ok::<_, Infallible>(())
                }, || Some(sample()), |_, _, guard, _| {
                    runs.set(runs.get() + 1);
                    let now = Instant::now();
                    assert!(now + guard.remaining(now) >= waited.get().unwrap() + Duration::from_millis(upper));
                    Ok(measured(0.0))
                }).unwrap();
            assert_eq!((runs.get(), report.attempts.len()), (fits as u32, 1));
            if !fits {
                // Says nothing about the question, so it is no failure of it.
                assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
                assert_eq!(report.end, End::Planner(NothingToRun::TimeUsed));
            }
        }
    }

    #[test]
    fn measurement_deadline_does_not_authorize_execution_after_a_stop_during_recording() {
        let cancel = AtomicBool::new(false);
        let report = super::run_with(authorization(60_000, 1), &[candidate(0, 1000)], &[], 0, &cancel,
            TEST_TIMING, |progress| {
                if matches!(progress, Progress::Started { .. }) { cancel.store(true, Ordering::Release); }
                Ok::<_, Infallible>(())
            }, || Some(sample()), |_, _, _, _| panic!("started after cancellation")).unwrap();
        assert_eq!(report.end, End::StoppedByPerson);
        assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
    }

    #[test]
    fn measurement_deadline_excludes_late_results_before_reporting_or_reuse() {
        for complete in [true, false] {
            let seen = RefCell::new(None);
            let report = super::run_with(authorization(60_000, 1), &[candidate(0, 3)], &[], 0,
                &AtomicBool::new(false), TEST_TIMING, |progress| {
                    if let Progress::Ended { attempt, .. } = progress { seen.replace(Some(attempt.outcome.clone())); }
                    Ok::<_, Infallible>(())
                }, || Some(sample()), |plan, limits, guard, cancel| {
                    assert_eq!(until_stopped(plan, limits, guard, cancel), Err(ExecError::Stopped(StopReason::Deadline)));
                    let mut phases = measured(0.0);
                    if !complete { phases[0].rate = None; }
                    Ok(phases)
                }).unwrap();
            assert_eq!(seen.take(), Some(Outcome::Stopped(StopReason::Deadline)));
            assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Deadline));
            let mut late = report.attempts;
            late[0].outcome = Outcome::Complete(measured(0.0));
            assert_eq!(plan_next(&[candidate(0, 3)], &[], &late, left(100, 1), 0), Err(NothingToRun::InvalidCandidates));
        }
    }

    #[test]
    fn measurement_deadline_cannot_be_substituted_for_reviewed_work() {
        use crate::workload::reviewed;
        let mut entry = reviewed::candidates(reviewed::KINDS[0]).remove(0);
        let limit = entry.upper_ms;
        for changed in [limit - 1, limit + 1] {
            entry.upper_ms = changed;
            assert_eq!(plan_next(&[entry.clone()], &[], &[], left(60_000, 1), 0), Err(NothingToRun::InvalidCandidates));
        }
    }

    #[test]
    fn an_executor_that_clears_the_flag_cannot_continue_the_session() {
        let started = AtomicBool::new(false);
        let report = run_with(authorization(60_000, 9), &[candidate(0, 6000)], &[], 0, &AtomicBool::new(false), TEST_TIMING, || {
            if started.load(Ordering::Acquire) { None } else { Some(sample()) }
        }, |plan, limits, guard, cancel| {
            started.store(true, Ordering::Release);
            let _ = until_stopped(plan, limits, guard, cancel);
            cancel.store(false, Ordering::Release);
            Ok(measured(0.0))
        });
        assert_eq!((report.attempts.len(), report.end), (1, End::StoppedByGuard(GuardStop::NoReading)));
        assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Cancelled));
    }

    /// Would hang, not fail, if a guard thread outlived the panic.
    #[test]
    fn a_panic_in_a_run_ends_the_guard() {
        let result = std::panic::catch_unwind(|| run_with(authorization(60_000, 9),
            &[candidate(0, 6000)], &[], 0, &AtomicBool::new(false), TEST_TIMING, || Some(sample()), |_, _, _, _| panic!("run fault")));
        assert!(result.is_err());
    }

    #[test]
    fn the_run_count_and_the_total_time_hold() {
        let candidates: Vec<_> = (0..5).map(|seed| candidate(seed, 6000)).collect();
        let cancel = AtomicBool::new(false);
        let report = run_with(authorization(60_000, 2), &candidates, &[], 0, &cancel, TEST_TIMING, || Some(sample()),
            |_, _, _, _| Ok(measured(0.0)));
        assert!(!cancel.load(Ordering::Acquire), "a session that ends by itself must not look stopped");
        assert_eq!((report.attempts.len(), report.end), (2, End::Planner(NothingToRun::RunsUsed)));
        // An endless run ends at its own estimate; the rest is too short for another.
        let candidates: Vec<_> = (0..5).map(|seed| candidate(seed, 3000)).collect();
        let report = run_with(authorization(5000, 9), &candidates, &[], 0, &AtomicBool::new(false), TEST_TIMING, || Some(sample()),
            |plan, limits, guard, cancel| {
                assert!(guard.remaining(Instant::now()) <= Duration::from_millis(3000));
                until_stopped(plan, limits, guard, cancel)
            });
        assert_eq!((report.attempts.len(), report.end), (1, End::Planner(NothingToRun::TimeUsed)));
        assert_eq!(report.attempts[0].outcome, Outcome::Stopped(StopReason::Deadline));
    }

    #[test]
    fn the_real_executor_closes_the_loop_and_a_failure_stays_in_the_report() {
        let mut too_large = candidate(1, 60_000);
        too_large.scenario.phases[0].working_set_bytes = 8 << 20;
        too_large.scenario.envelope.max_working_set_bytes = 8 << 20;
        let report = run_with(authorization(600_000, 100), &[candidate(0, 60_000), too_large], &[], 0,
            &AtomicBool::new(false), TEST_TIMING, || Some(sample()), execute);
        assert_eq!(report.end, End::Planner(NothingToRun::Finished));
        let outcomes = |seed| report.attempts.iter().filter(|a| seed_of(a) == seed)
            .map(|a| a.outcome.clone()).collect::<Vec<_>>();
        assert_eq!(outcomes(1), vec![Outcome::Failed(ExecError::OverCeiling { phase: 0 }); 2]);
        assert!((REPLICATION_TARGET..=NOISY_TARGET).contains(&(outcomes(0).len() as u32)));
        assert!(outcomes(0).iter().all(|o| matches!(o, Outcome::Complete(_))));
    }
}
