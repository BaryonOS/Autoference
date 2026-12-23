//! W04 the reviewed list of generated work that a local research session may
//! run: only what `executor` runs today. A changed entry is a new question.

use super::session::Candidate;
use super::{identity, productivity, Arrival, DeclaredEnvironment, Envelope, Locality, Phase, Scenario,
    ScenarioFamily, Workload, SCENARIO_VERSION};

/// Enough for the working set and the inputs of every entry.
pub const MEMORY_BYTES: u64 = 64 << 20;
const UPPER_MS: u64 = 3000;

pub const KINDS: [Workload; 7] = [Workload::CpuInteger, Workload::CacheAccess, Workload::MemoryAccess,
    Workload::OfficeLayout, Workload::BrowserLayout, Workload::BrowserImageDecode,
    Workload::DevelopmentCompileLink];

/// The scenarios of one kind of work; empty for a kind that is not in `KINDS`.
pub fn candidates(kind: Workload) -> Vec<Candidate> {
    const PROXY: &[(u64, Locality)] = &[(productivity::DECLARED_SCRATCH_PER_WORKER, Locality::None)];
    let (family, max_units, working_sets): (_, u32, &[(u64, Locality)]) = match kind {
        Workload::CpuInteger => (ScenarioFamily::Component, 1 << 18, &[(0, Locality::None)]),
        Workload::CacheAccess => (ScenarioFamily::Component, 1 << 18,
            &[(256 << 10, Locality::Sequential), (256 << 10, Locality::Scattered)]),
        Workload::MemoryAccess => (ScenarioFamily::Component, 1 << 18,
            &[(32 << 20, Locality::Sequential), (32 << 20, Locality::Scattered)]),
        Workload::OfficeLayout => (ScenarioFamily::Office, 4096, PROXY),
        Workload::BrowserLayout | Workload::BrowserImageDecode => (ScenarioFamily::Browser, 4096, PROXY),
        Workload::DevelopmentCompileLink => (ScenarioFamily::Development, 4096, PROXY),
        _ => return vec![],
    };
    working_sets.iter().map(|&(working_set_bytes, locality)| Candidate { upper_ms: UPPER_MS,
        scenario: Scenario { version: SCENARIO_VERSION, family, seed: 0, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![Phase { workload: kind, generator_version: 1, depends_on: vec![], start_ms: 0,
                duration_ms: UPPER_MS, max_units, workers: 1, working_set_bytes, locality,
                arrival: Arrival::FixedWork }],
            envelope: Envelope { max_elapsed_ms: UPPER_MS, max_workers: 1,
                max_working_set_bytes: working_set_bytes, max_work_units: max_units.into() } } }).collect()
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
                assert!(plan.manifest().phases.iter().all(|p| p.workload == kind));
                execute(&plan, limits, &guard, &AtomicBool::new(false)).unwrap();
            }
        }
        assert!(candidates(Workload::InferenceV6).is_empty());
    }
}
