//! W04 the reviewed list of generated work that a local research session may
//! run: only what `executor` runs today. A changed entry is a new question.

use super::session::Candidate;
use super::{identity, productivity, Arrival, DeclaredEnvironment, Envelope, Locality, Phase, Scenario,
    ScenarioFamily, Workload, SCENARIO_VERSION};

/// Enough for the working set and the inputs of every entry.
pub const MEMORY_BYTES: u64 = 256 << 20;
const UPPER_MS: u64 = 3000;
const TOGETHER_MS: u64 = 6000;

/// What a person allows apart from the rest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Alone(Workload),
    /// Everyday work beside a thread that reads the main memory.
    BesideMemory,
}

const EVERYDAY: [Workload; 4] = [Workload::OfficeLayout, Workload::BrowserLayout,
    Workload::BrowserImageDecode, Workload::DevelopmentCompileLink];

pub const KINDS: [Kind; 8] = [Kind::Alone(Workload::CpuInteger), Kind::Alone(Workload::CacheAccess),
    Kind::Alone(Workload::MemoryAccess), Kind::Alone(Workload::OfficeLayout), Kind::Alone(Workload::BrowserLayout),
    Kind::Alone(Workload::BrowserImageDecode), Kind::Alone(Workload::DevelopmentCompileLink), Kind::BesideMemory];

impl Kind {
    pub fn id(self) -> Option<&'static str> {
        match self {
            Self::Alone(workload) => identity::workload_id(workload),
            Self::BesideMemory => Some("everyday-beside-memory"),
        }
    }

    /// With fewer available processors a result says little about the work.
    pub fn processors(self) -> usize {
        match self {
            Self::Alone(_) => 1,
            Self::BesideMemory => 2,
        }
    }
}

/// The scenarios of one kind.
pub fn candidates(kind: Kind) -> Vec<Candidate> {
    match kind {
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
    let phase = |kind, step, depends_on| Phase { depends_on, start_ms: step * TOGETHER_MS / 3, duration_ms: TOGETHER_MS / 3,
        ..alone(kind).swap_remove(0).scenario.phases.swap_remove(0) };
    entry(ScenarioFamily::Mixed, TOGETHER_MS, 2, vec![phase(kind, 0, vec![]), phase(kind, 1, vec![0]),
        phase(Workload::MemoryAccess, 1, vec![0]), phase(kind, 2, vec![1, 2])])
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
        [phase] => Kind::Alone(phase.workload),
        _ => Kind::BesideMemory,
    }
}

/// What all attempts at an entry share: its content reference as replicate zero.
pub fn question(entry: &Candidate) -> Option<String> {
    let scenario = Scenario { replicate: 0, ..entry.scenario.clone() };
    identity::scenario_content_reference(&scenario.validate().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::READS_PER_UNIT;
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
        let limits = Limits { memory_ceiling_bytes: MEMORY_BYTES, repetitions: MIN_REPETITIONS, repetition_ms: 0 };
        let mut questions = BTreeSet::new();
        for kind in KINDS {
            let list = candidates(kind);
            assert!(!list.is_empty(), "{kind:?}");
            for candidate in list {
                assert!(questions.insert(question(&candidate).unwrap()), "{kind:?} asks a question twice");
                let mut again = candidate.clone();
                again.scenario.replicate = 1;
                assert_eq!(question(&again), question(&candidate));
                let plan = candidate.scenario.validate().unwrap();
                assert_eq!(super::kind(plan.manifest()), kind);
                let phases: Vec<_> = plan.manifest().phases.iter().map(|p| (p.workload, p.start_ms)).collect();
                let work = phases[0].0;
                match kind {
                    Kind::Alone(workload) => assert_eq!(phases, [(workload, 0)]),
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
