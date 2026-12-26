//! W04 bounded in-process executor for generated CPU-integer, productivity
//! proxy and memory readback phases. It computes each output locally, times it
//! with the monotonic clock and checks it against the generated expectation. A
//! mismatch fails the run and is never counted. No process, device, policy,
//! admission or transmission authority; results are local observations only.

use super::{productivity, Arrival, GeneratedItem, Locality, Metric, Phase, PlanError, ValidatedScenario, Workload,
    READS_PER_UNIT};
use crate::supervision::{GuardSession, StopReason};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const MIN_REPETITIONS: u32 = 3;
pub const MAX_REPETITIONS: u32 = 15;
/// Bounds the untimed pre-generated input list, not a performance setting.
pub const MAX_EXECUTOR_UNITS: u32 = 1 << 18;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Explicit ceiling for everything held at once: the working sets and the
    /// pre-generated inputs of all phases together.
    pub memory_ceiling_bytes: u64,
    /// Measured repetitions after the first pass, which is reported apart.
    pub repetitions: u32,
    /// A repetition goes through the units again until it has this much measured
    /// time. In less than a millisecond, how fast a core wakes up can weigh more
    /// than the work. Zero is one pass.
    pub repetition_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecError {
    Repetitions,
    Unsupported { phase: usize },
    OverCeiling { phase: usize },
    /// Declared phases overlap in part. Only phases with the same start and
    /// duration run together.
    Overlap { phase: usize },
    /// The system refused memory, or a thread for a phase that runs together.
    Allocation { phase: usize },
    Plan(PlanError),
    IncorrectOutput { phase: usize, ordinal: u32 },
    Stopped(StopReason),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateSummary {
    pub median: f64,
    pub minimum: f64,
    /// Range (maximum minus minimum) across measured repetitions.
    pub spread: f64,
}

impl RateSummary {
    /// Check the range in the same direction as the executor computes it.
    pub fn is_valid(self) -> bool {
        self.minimum > 0.0 && self.minimum <= self.median && self.median.is_finite()
            && self.median - self.minimum <= self.spread && self.has_finite_bounds()
    }

    /// Adding a rounded range back to the minimum can undershoot the median.
    pub(super) fn upper_bound(self) -> f64 {
        (self.minimum + self.spread).max(self.median)
    }

    pub(super) fn has_finite_bounds(self) -> bool {
        (self.minimum + self.spread).is_finite() && (self.spread / self.median).is_finite()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseMeasurement {
    pub phase_index: usize,
    /// `BytesPerSecond` (eight bytes per verified word read) for memory phases,
    /// otherwise `CorrectWorkPerSecond`, as their registry declares.
    /// It is what one thread reads, not the bandwidth of the memory, and which
    /// memory answers depends on the working set and the caches of the computer.
    pub metric: Metric,
    /// Verified units in every measured repetition.
    pub correct_units: u32,
    pub repetitions: u32,
    /// `None` is unavailable, not a zero rate: no measurable elapsed time, or a
    /// pass that may have run without the phases it belongs together with.
    pub rate: Option<RateSummary>,
    /// Time of the first verified pass after entering this phase, which `rate`
    /// excludes, without the output checks. The first phase follows preparation,
    /// not another workload, and buffers are already filled. It is a change of workload, not the settling time of a policy
    /// change (`transition-settling-min-v1`). Inputs differ per phase: compare it with this phase's own rate.
    /// `None` is unavailable (no measurable elapsed time).
    pub first_pass_ns: Option<u64>,
}

/// The memory that one phase holds from before the first phase until the last one ends.
pub fn held_bytes(phase: &Phase) -> u64 {
    phase.working_set_bytes.saturating_add(u64::from(phase.max_units) * size_of::<GeneratedItem>() as u64)
}

/// Run every phase in index order: one first pass, reported separately, then
/// the measured repetitions. Declared start offsets, warmup and cooldown are not
/// replayed; phases run back to back as fixed work and are listed in start order.
/// Every phase runs on a new thread, also one that runs alone, so that alone and
/// together differ in nothing else. Phases with the same start and duration run at the same time.
/// Measuring starts when all have had their first pass, and one that has its
/// repetitions goes on, unmeasured, until the last one has them too. So a phase
/// only pauses when the system pauses it, and that time counts: a rate is all
/// work of a repetition over all its time. With fewer free processors than
/// phases it is mostly the share of a processor. A repetition in which another
/// phase finished no batch at all leaves the phase without a rate. Checking the
/// output between two batches is no load of the declared kind. The system places
/// the threads: nothing says whether they share a core. A partial overlap is
/// refused. The whole scope is checked first, and all seeds,
/// expected outputs and filled buffers exist before the first phase starts, so
/// preparing them does not sit between two phases. A productivity proxy still
/// builds its input from the seed inside the timed unit.
/// Only `guard` bounds the elapsed time; the envelope's time is a declaration.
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
    evaluate: impl Fn(Workload, Option<&[u64]>, &GeneratedItem) -> Option<u64> + Sync,
) -> Result<Vec<PhaseMeasurement>, ExecError> {
    if !(MIN_REPETITIONS..=MAX_REPETITIONS).contains(&limits.repetitions) {
        return Err(ExecError::Repetitions);
    }
    let same_window = |a: &Phase, b: &Phase| (a.start_ms, a.duration_ms) == (b.start_ms, b.duration_ms);
    let (mut held, mut working_sets, mut previous_end) = (0_u64, 0_u64, 0_u64);
    let phases = &plan.manifest().phases;
    for (phase_index, phase) in phases.iter().enumerate() {
        let supported = matches!(phase.workload,
            Workload::CpuInteger | Workload::MemoryAccess | Workload::CacheAccess
            | Workload::OfficeLayout | Workload::BrowserLayout
            | Workload::BrowserImageDecode | Workload::DevelopmentCompileLink);
        if !supported || phase.arrival != Arrival::FixedWork || phase.workers != 1
            || phase.max_units > MAX_EXECUTOR_UNITS
        {
            return Err(ExecError::Unsupported { phase: phase_index });
        }
        if phase.start_ms < previous_end && !same_window(&phases[phase_index - 1], phase) {
            return Err(ExecError::Overlap { phase: phase_index });
        }
        previous_end = phase.start_ms.saturating_add(phase.duration_ms);
        held = held.saturating_add(held_bytes(phase));
        // Validation lets phases reuse memory; here every buffer exists at once.
        working_sets = working_sets.saturating_add(phase.working_set_bytes);
        if held > limits.memory_ceiling_bytes
            || working_sets > plan.manifest().envelope.max_working_set_bytes
        {
            return Err(ExecError::OverCeiling { phase: phase_index });
        }
    }
    let prepared = (0..phases.len()).map(|index| prepare(plan, index, guard, cancel))
        .collect::<Result<Vec<_>, _>>()?;
    let mut measured = Vec::with_capacity(phases.len());
    for group in phases.chunk_by(same_window) {
        let indices = measured.len()..measured.len() + group.len();
        let first = indices.start;
        let together = Together { batches: group.iter().map(|_| AtomicUsize::new(0)).collect(), ..Together::default() };
        let run = |index: usize| run_phase(plan, index, &prepared[index], limits, guard, cancel, &evaluate,
            (&together, index - first));
        let run = &run;
        measured.extend(std::thread::scope(|scope| {
            let threads: Vec<_> = indices.map(|index| std::thread::Builder::new().spawn_scoped(scope, move || run(index))
                .map_err(|_| together.fail(ExecError::Allocation { phase: index }))).collect();
            threads.into_iter().map(|thread| thread?.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
                .collect::<Result<Vec<_>, _>>()
        })?);
    }
    Ok(measured)
}

/// Phases that run at the same time.
#[derive(Default)]
struct Together {
    /// Finished batches of each phase.
    batches: Vec<AtomicUsize>,
    /// Phases that had their first pass, and phases that have their repetitions.
    begun: AtomicUsize,
    measured: AtomicUsize,
    /// The first error, which ends every phase of the group.
    failure: OnceLock<ExecError>,
}

impl Together {
    fn fail(&self, error: ExecError) -> ExecError { *self.failure.get_or_init(|| error) }

    fn all(&self, reached: &AtomicUsize) -> bool { reached.load(Ordering::Acquire) >= self.batches.len() }

    fn finished(&self) -> Vec<usize> { self.batches.iter().map(|batches| batches.load(Ordering::Acquire)).collect() }
}

struct Prepared { items: Vec<GeneratedItem>, memory: Option<Vec<u64>> }

fn prepare(
    plan: &ValidatedScenario,
    phase_index: usize,
    guard: &GuardSession,
    cancel: &AtomicBool,
) -> Result<Prepared, ExecError> {
    let phase = &plan.manifest().phases[phase_index];
    let mut items = Vec::new();
    items.try_reserve_exact(phase.max_units as usize)
        .map_err(|_| ExecError::Allocation { phase: phase_index })?;
    for ordinal in 0..phase.max_units {
        if ordinal % TIMED_BATCH as u32 == 0 {
            stop_check(guard, cancel, Instant::now())?;
        }
        items.push(plan.item(phase_index, ordinal).map_err(ExecError::Plan)?);
    }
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
    Ok(Prepared { items, memory })
}

#[allow(clippy::too_many_arguments)]
fn run_phase(
    plan: &ValidatedScenario,
    phase_index: usize,
    input: &Prepared,
    Limits { repetitions, repetition_ms, .. }: Limits,
    guard: &GuardSession,
    cancel: &AtomicBool,
    evaluate: &impl Fn(Workload, Option<&[u64]>, &GeneratedItem) -> Option<u64>,
    (together, member): (&Together, usize),
) -> Result<PhaseMeasurement, ExecError> {
    let phase = &plan.manifest().phases[phase_index];
    let Prepared { items, memory } = input;
    let (metric, bytes_per_unit) = if memory.is_some() {
        (Metric::BytesPerSecond, 8.0 * f64::from(READS_PER_UNIT))
    } else {
        (Metric::CorrectWorkPerSecond, 1.0)
    };
    let mut rates = Vec::with_capacity(repetitions as usize);
    let mut first_pass_ns = None;
    let pass = |enough: &dyn Fn() -> bool| {
        timed_pass(phase_index, phase.workload, items, memory.as_deref(), guard, cancel, evaluate, &|| {
            together.batches[member].fetch_add(1, Ordering::AcqRel);
            together.failure.get().map_or(Ok(enough()), |error| Err(*error))
        }).map_err(|error| together.fail(error))
    };
    let go_on_until_all = |reached: &AtomicUsize| {
        reached.fetch_add(1, Ordering::AcqRel);
        while !together.all(reached) { pass(&|| together.all(reached))?; }
        Ok(())
    };
    let elapsed = pass(&|| false)?;
    if !elapsed.is_zero() { first_pass_ns = u64::try_from(elapsed.as_nanos()).ok(); }
    go_on_until_all(&together.begun)?;
    let least = Duration::from_millis(repetition_ms.into());
    for _ in 0..repetitions {
        let before = together.finished();
        let (mut measured_for, mut passes) = (Duration::ZERO, 0_u32);
        loop {
            let elapsed = pass(&|| false)?;
            measured_for += elapsed;
            passes += 1;
            if elapsed.is_zero() || measured_for >= least { break; }
        }
        let all_got_on = before.iter().zip(together.finished()).all(|(before, after)| after > *before);
        if all_got_on && !measured_for.is_zero() && measured_for >= least {
            rates.push(f64::from(phase.max_units) * f64::from(passes) * bytes_per_unit / measured_for.as_secs_f64());
        }
    }
    go_on_until_all(&together.measured)?;
    let rate = (rates.len() == repetitions as usize && rates.iter().all(|r| r.is_finite() && *r > 0.0))
        .then(|| {
            rates.sort_by(f64::total_cmp);
            let middle = rates.len() / 2;
            let median = if rates.len().is_multiple_of(2) {
                (rates[middle - 1] + rates[middle]) / 2.0
            } else {
                rates[middle]
            };
            RateSummary { median, minimum: rates[0], spread: rates[rates.len() - 1] - rates[0] }
        });
    Ok(PhaseMeasurement { phase_index, metric, correct_units: phase.max_units, repetitions, rate,
        first_pass_ns })
}

#[allow(clippy::too_many_arguments)]
fn timed_pass(
    phase_index: usize,
    workload: Workload,
    items: &[GeneratedItem],
    memory: Option<&[u64]>,
    guard: &GuardSession,
    cancel: &AtomicBool,
    evaluate: &impl Fn(Workload, Option<&[u64]>, &GeneratedItem) -> Option<u64>,
    enough: &dyn Fn() -> Result<bool, ExecError>,
) -> Result<Duration, ExecError> {
    stop_check(guard, cancel, Instant::now())?;
    let mut elapsed = Duration::ZERO;
    let mut outputs = [None; TIMED_BATCH];
    for (batch, chunk) in (0_u32..).zip(items.chunks(TIMED_BATCH)) {
        // Time a whole batch: a clock read per unit would dominate the measurement.
        let start = Instant::now();
        for (slot, item) in outputs.iter_mut().zip(chunk) {
            *slot = black_box(evaluate(workload, black_box(memory), black_box(item)));
        }
        let end = Instant::now();
        elapsed += end.saturating_duration_since(start);
        for (offset, (output, item)) in (0_u32..).zip(outputs.iter().zip(chunk)) {
            if !output.is_some_and(|value| item.matches_output(value)) {
                let ordinal = batch * TIMED_BATCH as u32 + offset;
                return Err(ExecError::IncorrectOutput { phase: phase_index, ordinal });
            }
        }
        if enough()? { break; }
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

/// The actual unit of work: a run of memory reads, an integer transform or a
/// productivity proxy.
fn evaluate(workload: Workload, memory: Option<&[u64]>, item: &GeneratedItem) -> Option<u64> {
    match (memory, item.reads) {
        (Some(words), Some((locality, first))) => read(words, locality, first, item.operand),
        (None, None) if workload == Workload::CpuInteger => Some(integer_transform(item.operand)),
        (None, None) => productivity::proxy_output(workload, item.operand),
        _ => None,
    }
}

/// The sum of the words that one unit reads. Finds the words of an order in its
/// own way, so that a fault in the planner's is not shared. For scattered reads
/// only the generator is its own.
fn read(words: &[u64], locality: Locality, first: u64, operand: u64) -> Option<u64> {
    let len = words.len() as u64;
    let stride = match locality {
        Locality::Sequential => 1,
        Locality::Strided { words } => u64::from(words),
        Locality::Scattered => return (0..u64::from(READS_PER_UNIT)).try_fold(0_u64, |sum, offset| {
            let place = u128::from(integer_transform(operand.wrapping_add(offset))) * u128::from(len);
            Some(sum.wrapping_add(*words.get((place >> 64) as usize)?))
        }),
        Locality::None => return None,
    };
    let mut at = (u128::from(first) * u128::from(stride)).checked_rem(len.into())? as usize;
    if let (1, Some(run)) = (stride, words.get(at..at + READS_PER_UNIT as usize)) {
        return Some(run.iter().fold(0, |sum, word| sum.wrapping_add(*word)));
    }
    let step = (stride % len) as usize;
    (0..READS_PER_UNIT).try_fold(0_u64, |sum, _| {
        let word = *words.get(at)?;
        at += step;
        if at >= words.len() { at -= words.len(); }
        Some(sum.wrapping_add(word))
    })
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

    const LIMITS: Limits = Limits { memory_ceiling_bytes: 1 << 20, repetitions: 3, repetition_ms: 0 };

    fn plan() -> ValidatedScenario {
        let phase = |workload: Workload, start_ms, working_set_bytes, locality, depends_on| Phase {
            workload, generator_version: workload.definition().generator_version,
            depends_on, start_ms, duration_ms: 100,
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
            assert!(rate.is_valid());
            assert!(rate.median.is_finite() && rate.median > 0.0);
            assert!(rate.spread.is_finite() && rate.spread >= 0.0);
        }
    }

    #[test]
    fn the_minimum_is_the_rate_of_the_slowest_measured_pass() {
        let calls = std::sync::atomic::AtomicU32::new(0);
        let slow = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if calls.fetch_add(1, Ordering::Relaxed) == 2 * 4096 {
                std::thread::sleep(Duration::from_millis(300));
            }
            evaluate(workload, memory, item)
        };
        let measured = execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), slow).unwrap();
        assert!(4096.0 / measured[0].rate.unwrap().minimum >= 0.3);
    }

    #[test]
    fn a_transition_reports_each_first_pass_apart_from_the_rate() {
        let mut scenario = plan().manifest().clone();
        scenario.family = ScenarioFamily::Mixed;
        scenario.phases[0].workload = Workload::DevelopmentCompileLink;
        scenario.phases[0].working_set_bytes = productivity::DECLARED_SCRATCH_PER_WORKER;
        let mut back = scenario.phases[0].clone();
        (back.start_ms, back.depends_on) = (200, vec![1]);
        scenario.phases.push(back);
        // Slow only the first pass of the last phase: the rate must not see it.
        let calls = std::sync::atomic::AtomicU32::new(0);
        let slow = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if calls.fetch_add(1, Ordering::Relaxed) == 2 * 4 * 4096 {
                std::thread::sleep(Duration::from_millis(300));
            }
            evaluate(workload, memory, item)
        };
        let measured = execute_with(&scenario.validate().unwrap(), LIMITS, &guard(30_000),
            &AtomicBool::new(false), slow).unwrap();
        assert_eq!(measured.len(), 3);
        assert!(measured.iter().all(|m| m.first_pass_ns.is_some() && m.rate.is_some()));
        assert!(measured[2].first_pass_ns.unwrap() >= 300_000_000);
        assert!(4096.0 / measured[2].rate.unwrap().median < 0.3);
    }

    #[test]
    fn every_supported_workload_executes_its_own_computation() {
        for workload in [Workload::CpuInteger, Workload::OfficeLayout, Workload::BrowserLayout,
            Workload::BrowserImageDecode, Workload::DevelopmentCompileLink] {
            let mut scenario = plan().manifest().clone();
            scenario.family = ScenarioFamily::Mixed;
            (scenario.phases[0].workload, scenario.phases[0].max_units) = (workload, 64);
            if workload.is_productivity() {
                scenario.phases[0].working_set_bytes = productivity::DECLARED_SCRATCH_PER_WORKER;
            }
            let measured = execute(&scenario.validate().unwrap(), LIMITS, &guard(30_000),
                &AtomicBool::new(false)).unwrap();
            assert_eq!((measured[0].metric, measured[0].correct_units),
                (Metric::CorrectWorkPerSecond, 64), "{workload:?}");
        }
    }

    #[test]
    fn every_order_of_memory_reads_finds_the_planned_words() {
        // With 1021 words, units go past the end and strides go around more than once.
        for (words, locality) in [1021, 4096].into_iter().flat_map(|words| [Locality::Sequential,
            Locality::Strided { words: 1 }, Locality::Strided { words: 3 }, Locality::Strided { words: 5000 },
            Locality::Scattered].map(|locality| (words, locality))) {
            let mut scenario = plan().manifest().clone();
            (scenario.phases[1].working_set_bytes, scenario.phases[1].locality) = (8 * words, locality);
            let measured = execute(&scenario.validate().unwrap(), LIMITS, &guard(30_000), &AtomicBool::new(false));
            assert_eq!(measured.map(|m| m[1].correct_units), Ok(4096), "{words} {locality:?}");
        }
    }

    #[test]
    fn work_alone_and_work_together_both_run_on_a_new_thread() {
        let threads = std::sync::Mutex::new(std::collections::HashSet::new());
        let seen = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            threads.lock().unwrap().insert(std::thread::current().id());
            evaluate(workload, memory, item)
        };
        for plan in [plan(), together()] {
            threads.lock().unwrap().clear();
            execute_with(&plan, LIMITS, &guard(30_000), &AtomicBool::new(false), seen).unwrap();
            let threads = threads.lock().unwrap();
            assert_eq!(threads.len(), plan.manifest().phases.len());
            assert!(!threads.contains(&std::thread::current().id()));
        }
    }

    #[test]
    fn a_memory_rate_counts_every_byte_that_a_unit_reads() {
        const PAUSE: Duration = Duration::from_millis(200);
        let calls = AtomicUsize::new(0);
        // A pass is one pause and hardly anything else, so its length is known.
        let paused = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if memory.is_none() { return evaluate(workload, memory, item); }
            if calls.fetch_add(1, Ordering::Relaxed).is_multiple_of(4096) { std::thread::sleep(PAUSE); }
            Some(item.expected_output)
        };
        let measured = execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), paused).unwrap();
        let (rate, most) = (measured[1].rate.unwrap().median, 4096.0 * 4096.0 / PAUSE.as_secs_f64());
        assert!(rate <= most && rate > 0.6 * most, "{rate} {most}");
    }

    #[test]
    fn a_wrong_computation_is_a_validation_failure_not_counted() {
        let wrong = |workload, memory: Option<&[u64]>, item: &GeneratedItem| evaluate(workload, memory, item).map(|v| v ^ 1);
        assert_eq!(execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), wrong),
            Err(ExecError::IncorrectOutput { phase: 0, ordinal: 0 }));
        // One wrong bit in the memory is found, so the memory is really read.
        let changed = OnceLock::new();
        let wrong_word = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            let memory = memory.map(|words| {
                let copy: &Vec<u64> = changed.get_or_init(|| { let mut copy = words.to_vec(); copy[7] ^= 1; copy });
                &copy[..]
            });
            evaluate(workload, memory, item)
        };
        let found = execute_with(&plan(), LIMITS, &guard(30_000), &AtomicBool::new(false), wrong_word);
        assert!(matches!(found, Err(ExecError::IncorrectOutput { phase: 1, .. })), "{found:?}");
    }

    #[test]
    fn scope_ceiling_and_repetitions_are_refused_before_work() {
        let cancel = AtomicBool::new(false);
        // The ceiling covers both phases' inputs and the memory phase's buffer.
        let held = 2 * 4096 * size_of::<GeneratedItem>() as u64 + (1 << 16);
        let ceiling = |memory_ceiling_bytes| Limits { memory_ceiling_bytes, ..LIMITS };
        assert!(execute(&plan(), ceiling(held), &guard(30_000), &cancel).is_ok());
        assert_eq!(execute(&plan(), ceiling(held - 1), &guard(30_000), &cancel),
            Err(ExecError::OverCeiling { phase: 1 }));
        let mut declared = plan().manifest().clone();
        declared.phases[0] = Phase { start_ms: 0, depends_on: vec![], ..declared.phases[1].clone() };
        declared.envelope.max_working_set_bytes = 1 << 16;
        assert_eq!(execute(&declared.validate().unwrap(), LIMITS, &guard(30_000), &cancel),
            Err(ExecError::OverCeiling { phase: 1 }));
        let mut overlapping = plan().manifest().clone();
        overlapping.phases[1].start_ms = 50;
        overlapping.phases[1].depends_on.clear();
        overlapping.envelope.max_workers = 2;
        assert_eq!(execute(&overlapping.validate().unwrap(), LIMITS, &guard(30_000), &cancel),
            Err(ExecError::Overlap { phase: 1 }));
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

    /// The two phases of `plan` in one window.
    fn together() -> ValidatedScenario {
        let mut scenario = plan().manifest().clone();
        scenario.phases[1].start_ms = 0;
        scenario.phases[1].depends_on.clear();
        scenario.envelope.max_workers = 2;
        scenario.validate().unwrap()
    }

    /// Counts the units of both phases and lets a phase wait for the other.
    #[derive(Default)]
    struct Units([AtomicUsize; 2]);

    impl Units {
        fn next(&self, own: usize) -> usize { self.0[own].fetch_add(1, Ordering::AcqRel) }
        fn of(&self, phase: usize) -> usize { self.0[phase].load(Ordering::Acquire) }
        /// `None`, which is a wrong output, when the other does not get there.
        fn wait(&self, phase: usize, units: usize) -> Option<()> {
            let limit = Instant::now() + Duration::from_secs(20);
            while self.of(phase) < units {
                if Instant::now() > limit { return None; }
                std::thread::yield_now();
            }
            Some(())
        }
    }

    const PASS: usize = 4096;

    #[test]
    fn measuring_waits_for_the_first_pass_of_the_other_and_then_runs_with_it() {
        let units = Units::default();
        let meet = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            let unit = units.next(usize::from(memory.is_some()));
            match memory {
                // The memory phase begins after more work than all passes of the other.
                Some(_) if unit == 0 => units.wait(0, 5 * PASS)?,
                // From then on a whole batch of it falls in every batch here.
                None if unit % TIMED_BATCH == 0 && units.of(1) > 1 => units.wait(1, units.of(1) + 2 * TIMED_BATCH + 1)?,
                _ => {}
            }
            evaluate(workload, memory, item)
        };
        let measured = execute_with(&together(), LIMITS, &guard(60_000), &AtomicBool::new(false), meet).unwrap();
        assert_eq!(measured.iter().map(|m| (m.phase_index, m.metric, m.correct_units, m.repetitions)).collect::<Vec<_>>(),
            [(0, Metric::CorrectWorkPerSecond, 4096, 3), (1, Metric::BytesPerSecond, 4096, 3)]);
        assert!(measured[0].rate.is_some());
        let mut shorter = together().manifest().clone();
        shorter.phases[1].duration_ms = 99;
        assert_eq!(execute(&shorter.validate().unwrap(), LIMITS, &guard(30_000), &AtomicBool::new(false)),
            Err(ExecError::Overlap { phase: 1 }));
    }

    #[test]
    fn a_phase_goes_on_for_the_other_and_has_no_rate_when_the_other_stood_still() {
        let units = Units::default();
        // After its first pass the memory phase stands still until the other
        // has done more than it has to do for itself.
        let standing = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if units.next(usize::from(memory.is_some())) == PASS && memory.is_some() {
                units.wait(0, units.of(0) + TIMED_BATCH + 4 * PASS + 1)?;
            }
            evaluate(workload, memory, item)
        };
        let measured = execute_with(&together(), LIMITS, &guard(60_000), &AtomicBool::new(false), standing).unwrap();
        assert_eq!(measured[0].rate, None);
    }

    /// Selecting the passes in which the other got on would leave the slow ones,
    /// because the other gets on while this phase is paused.
    #[test]
    fn a_rate_holds_all_passes_and_all_time_of_a_repetition() {
        const PAUSE: Duration = Duration::from_millis(20);
        let (units, paused) = (Units::default(), AtomicBool::new(false));
        let briefly = |ready: &dyn Fn() -> bool| {
            let limit = Instant::now() + 10 * PAUSE;
            while !ready() && Instant::now() < limit { std::thread::yield_now(); }
        };
        // One pass in 32 pauses, and only then does the memory phase get on. So many
        // that a busy computer cannot make the rate as low as that of a paused pass.
        let shared = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            let unit = units.next(usize::from(memory.is_some()));
            if memory.is_some() {
                if unit >= PASS && unit % TIMED_BATCH == 0 { briefly(&|| paused.load(Ordering::Acquire)); }
                return Some(item.expected_output); // Only its progress matters here.
            } else if unit % (32 * PASS) == 31 * PASS {
                let enough = units.of(1) + 2 * TIMED_BATCH + 1;
                paused.store(true, Ordering::Release);
                std::thread::sleep(PAUSE);
                briefly(&|| units.of(1) >= enough);
                paused.store(false, Ordering::Release);
            }
            evaluate(workload, memory, item)
        };
        // On a busy computer a repetition can end before a pause, and then has no rate.
        let median = (0..5).find_map(|_| execute_with(&together(), Limits { repetition_ms: 40, ..LIMITS },
            &guard(60_000), &AtomicBool::new(false), &shared).unwrap()[0].rate).unwrap().median;
        // Two pauses end a repetition, with 31 to 93 other passes around them.
        let per_pause = PASS as f64 / PAUSE.as_secs_f64();
        assert!(median > per_pause && median <= 48.0 * per_pause, "{median} {per_pause}");
    }

    #[test]
    fn a_repetition_goes_through_the_units_until_it_is_long_enough() {
        let units = AtomicUsize::new(0);
        let counted = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if workload == Workload::CpuInteger { units.fetch_add(1, Ordering::Relaxed); }
            evaluate(workload, memory, item)
        };
        let start = Instant::now();
        let measured = execute_with(&plan(), Limits { repetition_ms: 5, ..LIMITS }, &guard(30_000),
            &AtomicBool::new(false), counted).unwrap();
        let elapsed = start.elapsed();
        assert!(elapsed >= Duration::from_millis(3 * 5), "{elapsed:?}");
        // All passes of a repetition count, not only the last one.
        let least = units.load(Ordering::Relaxed) as f64 / elapsed.as_secs_f64();
        assert_eq!(measured[0].metric, Metric::CorrectWorkPerSecond);
        assert!(measured[0].rate.as_ref().unwrap().median * 3.0 > least, "{measured:?} {least}");
    }

    #[test]
    fn an_error_or_cancel_ends_every_phase_that_runs_together() {
        let start = Instant::now();
        let wrong = |workload, memory: Option<&[u64]>, item: &GeneratedItem|
            evaluate(workload, memory, item).filter(|_| memory.is_none());
        assert_eq!(execute_with(&together(), LIMITS, &guard(30_000), &AtomicBool::new(false), wrong),
            Err(ExecError::IncorrectOutput { phase: 1, ordinal: 0 }));
        let cancel = AtomicBool::new(false);
        let cancelled = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if memory.is_some() { cancel.store(true, Ordering::Relaxed); }
            evaluate(workload, memory, item)
        };
        assert_eq!(execute_with(&together(), LIMITS, &guard(30_000), &cancel, cancelled),
            Err(ExecError::Stopped(StopReason::Cancelled)));
        assert!(start.elapsed() < Duration::from_secs(25), "not the time limit");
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
        let cancel_mid_run = |workload, memory: Option<&[u64]>, item: &GeneratedItem| {
            if calls.fetch_add(1, Ordering::Relaxed) == 100 {
                cancel.store(true, Ordering::Relaxed);
            }
            evaluate(workload, memory, item)
        };
        assert_eq!(execute_with(&plan(), LIMITS, &guard(30_000), &cancel, cancel_mid_run),
            Err(ExecError::Stopped(StopReason::Cancelled)));
        // Cancel is observed at the end of the timed batch, never later.
        assert_eq!(calls.load(Ordering::Relaxed), TIMED_BATCH as u32);
    }
}
