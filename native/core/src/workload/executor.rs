//! W04 bounded in-process executor for generated CPU-integer and memory
//! readback phases. It computes each output locally, times it with the
//! monotonic clock and checks it against the generated expectation. A
//! mismatch fails the run and is never counted. No process, device, policy,
//! admission or transmission authority; results are local observations only.

use super::{Arrival, GeneratedItem, Metric, PlanError, ValidatedScenario, Workload};
use crate::supervision::{GuardSession, StopReason};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const MIN_REPETITIONS: u32 = 3;
pub const MAX_REPETITIONS: u32 = 15;
/// Bounds the untimed pre-generated input list, not a performance setting.
pub const MAX_EXECUTOR_UNITS: u32 = 1 << 18;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Explicit ceiling for one phase's allocated working set.
    pub memory_ceiling_bytes: u64,
    /// Measured repetitions after one unrecorded warm-up pass.
    pub repetitions: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecError {
    Repetitions,
    Unsupported { phase: usize },
    OverCeiling { phase: usize },
    Allocation { phase: usize },
    Plan(PlanError),
    IncorrectOutput { phase: usize, ordinal: u32 },
    Stopped(StopReason),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateSummary {
    pub median: f64,
    /// Range (maximum minus minimum) across measured repetitions.
    pub spread: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseMeasurement {
    pub phase_index: usize,
    /// `CorrectWorkPerSecond` for CPU integer; `BytesPerSecond` (eight bytes
    /// per verified word read) for memory phases, as their registry declares.
    pub metric: Metric,
    /// Verified units in every measured repetition.
    pub correct_units: u32,
    pub repetitions: u32,
    /// `None` is unavailable (no measurable elapsed time), not a zero rate.
    pub rate: Option<RateSummary>,
}

/// Run every phase in index order: one warm-up pass, then the measured
/// repetitions. Declared start offsets, warmup and cooldown are not replayed;
/// phases run back to back as fixed work. The whole scope is checked first.
pub fn execute(
    plan: &ValidatedScenario,
    limits: Limits,
    guard: &GuardSession,
    cancel: &AtomicBool,
) -> Result<Vec<PhaseMeasurement>, ExecError> {
    execute_with(plan, limits, guard, cancel, evaluate)
}

fn execute_with(
    plan: &ValidatedScenario,
    limits: Limits,
    guard: &GuardSession,
    cancel: &AtomicBool,
    evaluate: impl Fn(Option<&[u64]>, &GeneratedItem) -> Option<u64> + Copy,
) -> Result<Vec<PhaseMeasurement>, ExecError> {
    if !(MIN_REPETITIONS..=MAX_REPETITIONS).contains(&limits.repetitions) {
        return Err(ExecError::Repetitions);
    }
    for (phase_index, phase) in plan.manifest().phases.iter().enumerate() {
        let supported = matches!(phase.workload,
            Workload::CpuInteger | Workload::MemoryAccess | Workload::CacheAccess);
        if !supported || phase.arrival != Arrival::FixedWork || phase.workers != 1
            || phase.max_units > MAX_EXECUTOR_UNITS
        {
            return Err(ExecError::Unsupported { phase: phase_index });
        }
        if phase.working_set_bytes > limits.memory_ceiling_bytes {
            return Err(ExecError::OverCeiling { phase: phase_index });
        }
    }
    (0..plan.manifest().phases.len())
        .map(|index| run_phase(plan, index, limits.repetitions, guard, cancel, evaluate))
        .collect()
}

fn run_phase(
    plan: &ValidatedScenario,
    phase_index: usize,
    repetitions: u32,
    guard: &GuardSession,
    cancel: &AtomicBool,
    evaluate: impl Fn(Option<&[u64]>, &GeneratedItem) -> Option<u64>,
) -> Result<PhaseMeasurement, ExecError> {
    let phase = &plan.manifest().phases[phase_index];
    let items = (0..phase.max_units)
        .map(|ordinal| plan.item(phase_index, ordinal))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ExecError::Plan)?;
    let memory = if phase.workload.is_memory() {
        let words = phase.working_set_bytes / 8;
        let mut buffer = Vec::new();
        buffer.try_reserve_exact(usize::try_from(words)
            .map_err(|_| ExecError::OverCeiling { phase: phase_index })?)
            .map_err(|_| ExecError::Allocation { phase: phase_index })?;
        for word in 0..words {
            if word % 65_536 == 0 {
                stop_check(guard, cancel, Instant::now())?;
            }
            buffer.push(plan.initial_word(phase_index, word).map_err(ExecError::Plan)?);
        }
        Some(buffer)
    } else {
        None
    };
    let (metric, bytes_per_unit) = if memory.is_some() {
        (Metric::BytesPerSecond, 8.0)
    } else {
        (Metric::CorrectWorkPerSecond, 1.0)
    };
    let mut rates = Vec::with_capacity(repetitions as usize);
    for pass in 0..=repetitions {
        let elapsed = timed_pass(phase_index, &items, memory.as_deref(), guard, cancel, &evaluate)?;
        // Pass zero is the unrecorded warm-up.
        if pass > 0 && !elapsed.is_zero() {
            rates.push(f64::from(phase.max_units) * bytes_per_unit / elapsed.as_secs_f64());
        }
    }
    let rate = (rates.len() == repetitions as usize && rates.iter().all(|r| r.is_finite() && *r > 0.0))
        .then(|| {
            rates.sort_by(f64::total_cmp);
            let middle = rates.len() / 2;
            let median = if rates.len().is_multiple_of(2) {
                (rates[middle - 1] + rates[middle]) / 2.0
            } else {
                rates[middle]
            };
            RateSummary { median, spread: rates[rates.len() - 1] - rates[0] }
        });
    Ok(PhaseMeasurement { phase_index, metric, correct_units: phase.max_units, repetitions, rate })
}

fn timed_pass(
    phase_index: usize,
    items: &[GeneratedItem],
    memory: Option<&[u64]>,
    guard: &GuardSession,
    cancel: &AtomicBool,
    evaluate: &impl Fn(Option<&[u64]>, &GeneratedItem) -> Option<u64>,
) -> Result<Duration, ExecError> {
    stop_check(guard, cancel, Instant::now())?;
    let mut elapsed = Duration::ZERO;
    let mut outputs = [None; TIMED_BATCH];
    for (batch, chunk) in (0_u32..).zip(items.chunks(TIMED_BATCH)) {
        // Time a whole batch: a clock read per unit would dominate the measurement.
        let start = Instant::now();
        for (slot, item) in outputs.iter_mut().zip(chunk) {
            *slot = black_box(evaluate(black_box(memory), black_box(item)));
        }
        let end = Instant::now();
        elapsed += end.saturating_duration_since(start);
        for (offset, (output, item)) in (0_u32..).zip(outputs.iter().zip(chunk)) {
            if !output.is_some_and(|value| item.matches_output(value)) {
                let ordinal = batch * TIMED_BATCH as u32 + offset;
                return Err(ExecError::IncorrectOutput { phase: phase_index, ordinal });
            }
        }
        stop_check(guard, cancel, end)?;
    }
    Ok(elapsed)
}

const TIMED_BATCH: usize = 1024;

fn stop_check(guard: &GuardSession, cancel: &AtomicBool, now: Instant) -> Result<(), ExecError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ExecError::Stopped(StopReason::Cancelled));
    }
    match guard.stop_reason(now, None) {
        Some(reason) => Err(ExecError::Stopped(reason)),
        None => Ok(()),
    }
}

/// The actual unit of work: a memory word read or an integer transform.
fn evaluate(memory: Option<&[u64]>, item: &GeneratedItem) -> Option<u64> {
    match (memory, item.word_index) {
        (Some(words), Some(index)) => words.get(usize::try_from(index).ok()?).copied(),
        (None, None) => Some(integer_transform(item.operand)),
        _ => None,
    }
}

/// Independent copy of the AW-P1 integer transform (SplitMix64 finalizer),
/// so a fault in the planner's generator is not shared with the executor.
fn integer_transform(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervision::{GuardBudget, StopToken};
    use crate::workload::{DeclaredEnvironment, Envelope, Locality, Phase, Scenario, ScenarioFamily,
        SCENARIO_VERSION};

    const LIMITS: Limits = Limits { memory_ceiling_bytes: 1 << 20, repetitions: 3 };

    fn plan() -> ValidatedScenario {
        let phase = |workload, start_ms, working_set_bytes, locality, depends_on| Phase {
            workload, generator_version: 1, depends_on, start_ms, duration_ms: 100,
            max_units: 4096, workers: 1, working_set_bytes, locality, arrival: Arrival::FixedWork,
        };
        Scenario {
            version: SCENARIO_VERSION, family: ScenarioFamily::Component, seed: 11, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![
                phase(Workload::CpuInteger, 0, 0, Locality::None, vec![]),
                phase(Workload::MemoryAccess, 100, 1 << 16, Locality::Scattered, vec![0]),
            ],
            envelope: Envelope { max_elapsed_ms: 1_000, max_workers: 1,
                max_working_set_bytes: 1 << 20, max_work_units: 1 << 16 },
        }.validate().unwrap()
    }

    fn guard(millis: u64) -> GuardSession {
        GuardBudget::new(millis, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(60))
            .unwrap().begin(Instant::now()).unwrap()
    }

    #[test]
    fn correct_outputs_produce_positive_finite_rates_per_phase() {
        let measured = execute(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false)).unwrap();
        assert_eq!(measured.iter().map(|m| m.metric).collect::<Vec<_>>(),
            [Metric::CorrectWorkPerSecond, Metric::BytesPerSecond]);
        for (index, phase) in measured.iter().enumerate() {
            assert_eq!((phase.phase_index, phase.correct_units, phase.repetitions), (index, 4096, 3));
            let rate = phase.rate.expect("measurable elapsed time");
            assert!(rate.median.is_finite() && rate.median > 0.0);
            assert!(rate.spread.is_finite() && rate.spread >= 0.0);
        }
    }

    #[test]
    fn a_wrong_computation_is_a_validation_failure_not_counted() {
        let wrong = |memory: Option<&[u64]>, item: &GeneratedItem| evaluate(memory, item).map(|v| v ^ 1);
        assert_eq!(execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), wrong),
            Err(ExecError::IncorrectOutput { phase: 0, ordinal: 0 }));
        // Reading the wrong word is refused. An operand echo would match, because
        // memory items expect their initial word; only the buffer read covers that.
        let wrong_word = |memory: Option<&[u64]>, item: &GeneratedItem| match (memory, item.word_index) {
            (Some(words), Some(index)) => words.get(usize::try_from(index ^ 1).ok()?).copied(),
            _ => evaluate(memory, item),
        };
        assert_eq!(execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), wrong_word),
            Err(ExecError::IncorrectOutput { phase: 1, ordinal: 0 }));
    }

    #[test]
    fn scope_ceiling_and_repetitions_are_refused_before_work() {
        let cancel = AtomicBool::new(false);
        let below = Limits { memory_ceiling_bytes: (1 << 16) - 8, ..LIMITS };
        assert_eq!(execute(&plan(), below, &guard(30_000), &cancel),
            Err(ExecError::OverCeiling { phase: 1 }));
        for repetitions in [2, MAX_REPETITIONS + 1] {
            assert_eq!(execute(&plan(), Limits { repetitions, ..LIMITS }, &guard(30_000), &cancel),
                Err(ExecError::Repetitions));
        }
        let mut scenario = plan().manifest().clone();
        scenario.phases[0].workers = 2;
        scenario.envelope.max_workers = 2;
        assert_eq!(execute(&scenario.validate().unwrap(), LIMITS, &guard(30_000), &cancel),
            Err(ExecError::Unsupported { phase: 0 }));
    }

    #[test]
    fn cancel_and_deadline_stop_the_run() {
        assert_eq!(execute(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(true)),
            Err(ExecError::Stopped(StopReason::Cancelled)));
        let expired = guard(1);
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(execute(&plan(), LIMITS, &expired, &AtomicBool::new(false)),
            Err(ExecError::Stopped(StopReason::Deadline)));
        let cancel = AtomicBool::new(false);
        let calls = std::sync::atomic::AtomicU32::new(0);
        let cancel_mid_run = |memory: Option<&[u64]>, item: &GeneratedItem| {
            if calls.fetch_add(1, Ordering::Relaxed) == 100 {
                cancel.store(true, Ordering::Relaxed);
            }
            evaluate(memory, item)
        };
        assert_eq!(execute_with(&plan(), LIMITS, &guard(30_000), &cancel, cancel_mid_run),
            Err(ExecError::Stopped(StopReason::Cancelled)));
        // Cancel is observed at the end of the timed batch, never later.
        assert_eq!(calls.load(Ordering::Relaxed), TIMED_BATCH as u32);
    }
}
