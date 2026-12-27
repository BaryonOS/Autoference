//! W04 the reviewed list of generated work that a local research session may
//! run: only what `executor` runs today. A changed entry is a new question.

use super::executor::held_bytes;
use super::session::Candidate;
use super::{identity, productivity, Arrival, DeclaredEnvironment, Envelope, Locality, Phase, Scenario,
    ScenarioFamily, Workload, READS_PER_UNIT, SCENARIO_VERSION};

/// Enough for at least one entry of every kind but `WholeMemory`.
pub const MEMORY_BYTES: u64 = 256 << 20;
const UPPER_MS: u64 = 3000;
const TOGETHER_MS: u64 = 6000;
/// All threads of `WholeMemory` together. With two groups of cores that each have
/// 96 MiB of cache, each group reads four times what its cache holds.
const WHOLE_MEMORY_BYTES: u64 = 768 << 20;

/// What a person allows apart from the rest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Alone(Workload),
    /// Everyday work beside a thread that reads the main memory.
    BesideMemory,
    /// Calculation on more and more threads at the same time.
    ManyThreads,
    /// Reading a large block of memory with more and more threads. The
    /// fastest rate seen indicates what limits work that reads all of such a block
    /// again and again.
    WholeMemory,
}

const EVERYDAY: [Workload; 4] = [Workload::OfficeLayout, Workload::BrowserLayout,
    Workload::BrowserImageDecode, Workload::DevelopmentCompileLink];

pub const KINDS: [Kind; 10] = [Kind::Alone(Workload::CpuInteger), Kind::Alone(Workload::CacheAccess),
    Kind::Alone(Workload::MemoryAccess), Kind::Alone(Workload::OfficeLayout), Kind::Alone(Workload::BrowserLayout),
    Kind::Alone(Workload::BrowserImageDecode), Kind::Alone(Workload::DevelopmentCompileLink), Kind::BesideMemory,
    Kind::ManyThreads, Kind::WholeMemory];

impl Kind {
    pub fn id(self) -> Option<&'static str> {
        match self {
            Self::Alone(workload) => identity::workload_id(workload),
            Self::BesideMemory => Some("everyday-beside-memory"),
            Self::ManyThreads => Some("many-threads"),
            Self::WholeMemory => Some("whole-memory"),
        }
    }
}

/// The scenarios of one kind that fit this many available processors and this
/// much memory. With fewer processors than its threads, a result says mostly who
/// got the processor.
pub fn fitting(kind: Kind, processors: usize, memory_bytes: u64) -> Vec<Candidate> {
    candidates(kind).into_iter().filter(|entry| usize::from(entry.scenario.envelope.max_workers) <= processors
        && needed_bytes(entry) <= memory_bytes).collect()
}

/// The memory limit below which the executor refuses this entry.
pub fn needed_bytes(entry: &Candidate) -> u64 {
    entry.scenario.phases.iter().map(held_bytes).sum()
}

/// The scenarios of one kind.
pub fn candidates(kind: Kind) -> Vec<Candidate> {
    match kind {
        Kind::ManyThreads => [2, 4, 8, 16, 32].map(on_threads).to_vec(),
        Kind::WholeMemory => [1, 2, 4, 8, 16, 32].map(whole_memory).to_vec(),
        Kind::Alone(workload) => alone(workload),
        Kind::BesideMemory => EVERYDAY.map(beside_memory).to_vec(),
    }
}

/// Empty for work that is not in `KINDS`.
fn alone(kind: Workload) -> Vec<Candidate> {
    const PROXY: &[(u64, Locality, u32)] = &[(productivity::DECLARED_SCRATCH_PER_WORKER, Locality::None, 4096)];
    let (family, work): (_, &[(u64, Locality, u32)]) = match kind {
        Workload::CpuInteger => (ScenarioFamily::Component, &[(0, Locality::None, 1 << 18)]),
        Workload::CacheAccess => (ScenarioFamily::Component,
            &[(256 << 10, Locality::Sequential, 4096), (256 << 10, Locality::Scattered, 4096)]),
        // Well above the 96 MiB of cache that one core can use on desktop
        // processors with stacked cache. A pass in order reads all of it once; a scattered pass
        // makes four million reads, spread over all of it.
        Workload::MemoryAccess => (ScenarioFamily::Component,
            &[(240 << 20, Locality::Sequential, 61_440), (240 << 20, Locality::Scattered, 8192)]),
        Workload::OfficeLayout => (ScenarioFamily::Office, PROXY),
        Workload::BrowserLayout | Workload::BrowserImageDecode => (ScenarioFamily::Browser, PROXY),
        Workload::DevelopmentCompileLink => (ScenarioFamily::Development, PROXY),
        _ => return vec![],
    };
    work.iter().map(|&(working_set_bytes, locality, max_units)| entry(family, UPPER_MS, 1, vec![Phase {
        workload: kind, generator_version: kind.definition().generator_version, depends_on: vec![], start_ms: 0,
        duration_ms: UPPER_MS, max_units, workers: 1, working_set_bytes, locality,
        arrival: Arrival::FixedWork }])).collect()
}

/// Work alone, then beside a thread that reads the main memory without a pause,
/// then alone again. The two times alone show what changed by itself.
fn beside_memory(kind: Workload) -> Candidate {
    entry(ScenarioFamily::Mixed, TOGETHER_MS, 2, vec![step(kind, 0, vec![]), step(kind, 1, vec![0]),
        step(Workload::MemoryAccess, 1, vec![0]), step(kind, 2, vec![1, 2])])
}

/// Calculation on one thread, then the same on so many at once, then on one again.
/// The list of units of one thread, 48 bytes each, is 96 KiB, so that also the
/// lists of two threads on one core fit in a cache of 256 KiB of that core:
/// threads that share a cache would otherwise slow each other down there.
fn on_threads(threads: u16) -> Candidate {
    let calculate = |at, depends_on| Phase { max_units: 2048, ..step(Workload::CpuInteger, at, depends_on) };
    let mut phases = vec![calculate(0, vec![])];
    phases.extend((0..threads).map(|_| calculate(1, vec![0])));
    phases.push(calculate(2, (1..=usize::from(threads)).collect()));
    entry(ScenarioFamily::Component, TOGETHER_MS, threads, phases)
}

/// Every thread reads its own equal part in order, so that one pass of all
/// threads reads the whole block once, whatever their number. One thread fills
/// all parts first: on a computer with several processor sockets they may all lie
/// near one of them.
fn whole_memory(threads: u16) -> Candidate {
    let part = WHOLE_MEMORY_BYTES / u64::from(threads);
    let read = Phase { working_set_bytes: part, max_units: (part / (u64::from(READS_PER_UNIT) * 8)) as u32,
        ..step(Workload::MemoryAccess, 0, vec![]) };
    entry(ScenarioFamily::Component, TOGETHER_MS, threads, vec![read; threads.into()])
}

fn step(kind: Workload, step: u64, depends_on: Vec<usize>) -> Phase {
    Phase { depends_on, start_ms: step * TOGETHER_MS / 3, duration_ms: TOGETHER_MS / 3,
        ..alone(kind).swap_remove(0).scenario.phases.swap_remove(0) }
}

fn entry(family: ScenarioFamily, upper_ms: u64, max_workers: u16, phases: Vec<Phase>) -> Candidate {
    let envelope = Envelope { max_elapsed_ms: upper_ms, max_workers,
        max_working_set_bytes: phases.iter().map(|phase| phase.working_set_bytes).sum(),
        max_work_units: phases.iter().map(|phase| u64::from(phase.max_units)).sum() };
    Candidate { upper_ms, scenario: Scenario { version: SCENARIO_VERSION, family, seed: 0, replicate: 0,
        environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0, phases, envelope } }
}

/// The kind of a scenario from this list.
pub fn kind(scenario: &Scenario) -> Kind {
    match &scenario.phases[..] {
        phases if phases.iter().map(|phase| phase.working_set_bytes).sum::<u64>() == WHOLE_MEMORY_BYTES => Kind::WholeMemory,
        [phase] => Kind::Alone(phase.workload),
        phases if phases.iter().all(|phase| phase.workload == Workload::CpuInteger) => Kind::ManyThreads,
        _ => Kind::BesideMemory,
    }
}

fn listed(asked: &str) -> Option<&'static Candidate> {
    // Only the fixed catalog is cached, never identifiers from a local history.
    use std::{collections::BTreeMap, sync::LazyLock};
    static ENTRIES: LazyLock<BTreeMap<String, Candidate>> = LazyLock::new(|| {
        KINDS.into_iter().flat_map(candidates)
            .filter_map(|entry| Some((question(&entry)?, entry))).collect()
    });
    ENTRIES.get(asked)
}

/// The entry of this list that a recorded attempt answers.
pub fn find(asked: &str) -> Option<Candidate> {
    listed(asked).cloned()
}

/// The guard must use the fixed time published for this question. Custom
/// scenarios have no catalogue deadline.
pub fn deadline_ms(asked: &str) -> Option<u64> {
    listed(asked).map(|entry| entry.upper_ms)
}

pub fn accepts_deadline(asked: &str, upper_ms: u64) -> bool {
    upper_ms > 0 && deadline_ms(asked).is_none_or(|fixed| fixed == upper_ms)
}

/// What all attempts at an entry share: its content reference as replicate zero.
pub fn question(entry: &Candidate) -> Option<String> {
    let scenario = Scenario { replicate: 0, ..entry.scenario.clone() };
    identity::scenario_content_reference(&scenario.validate().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervision::{GuardBudget, StopToken};
    use crate::workload::executor::{execute, Limits, MIN_REPETITIONS};
    use std::collections::BTreeSet;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    #[test]
    fn the_executor_runs_every_entry_within_the_declared_memory() {
        let hour = Duration::from_secs(3600);
        let guard = GuardBudget::new(hour.as_millis() as u64, StopToken::from_bytes([1; 32]).unwrap(), hour)
            .unwrap().begin(Instant::now()).unwrap();
        let mut questions = BTreeSet::new();
        for kind in KINDS {
            let list = candidates(kind);
            assert!(!list.is_empty(), "{kind:?}");
            for candidate in list {
                assert!(questions.insert(question(&candidate).unwrap()), "{kind:?} asks a question twice");
                let mut again = candidate.clone();
                again.scenario.replicate = 1;
                assert_eq!(question(&again), question(&candidate));
                assert!(kind == Kind::WholeMemory || needed_bytes(&candidate) <= MEMORY_BYTES, "{kind:?}");
                let limits = Limits { memory_ceiling_bytes: needed_bytes(&candidate), repetitions: MIN_REPETITIONS, repetition_ms: 0 };
                let plan = candidate.scenario.validate().unwrap();
                assert_eq!(super::kind(plan.manifest()), kind);
                let phases: Vec<_> = plan.manifest().phases.iter().map(|p| (p.workload, p.start_ms)).collect();
                let work = phases[0].0;
                match kind {
                    Kind::Alone(workload) => assert_eq!(phases, [(workload, 0)]),
                    Kind::ManyThreads => assert_eq!((phases[0].1, phases.len(), work),
                        (0, usize::from(plan.manifest().envelope.max_workers) + 2, Workload::CpuInteger)),
                    Kind::WholeMemory => {
                        assert_eq!(phases, vec![(Workload::MemoryAccess, 0); plan.manifest().envelope.max_workers.into()]);
                        assert_eq!(plan.manifest().envelope.max_work_units * u64::from(READS_PER_UNIT) * 8, 768 << 20);
                    }
                    Kind::BesideMemory => assert_eq!(phases,
                        [(work, 0), (work, 2000), (Workload::MemoryAccess, 2000), (work, 4000)]),
                }
                execute(&plan, limits, &guard, &AtomicBool::new(false)).unwrap();
            }
        }
        assert!(alone(Workload::InferenceV6).is_empty());
        assert_eq!(KINDS.iter().filter_map(|kind| kind.id()).collect::<BTreeSet<_>>().len(), KINDS.len());
        let memory: Vec<_> = alone(Workload::MemoryAccess).into_iter().flat_map(|entry| entry.scenario.phases).collect();
        assert!(memory.iter().all(|phase| phase.generator_version == 2 && phase.working_set_bytes == 240 << 20));
        assert_eq!((memory[0].locality, u64::from(memory[0].max_units) * u64::from(READS_PER_UNIT) * 8),
            (Locality::Sequential, 240 << 20), "a pass in order reads all of it once");
    }
}
