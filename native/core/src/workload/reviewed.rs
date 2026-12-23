//! W04 the reviewed list of generated work that a local research session may
//! run: only what `executor` runs today. A changed entry is a new question.

use super::session::Candidate;
use super::{identity, productivity, Arrival, DeclaredEnvironment, Envelope, Locality, Phase, Scenario,
    ScenarioFamily, Workload, SCENARIO_VERSION};

/// Enough for the working set and the inputs of every entry.
pub const MEMORY_BYTES: u64 = 256 << 20;
const UPPER_MS: u64 = 3000;
const TOGETHER_MS: u64 = 6000;

pub const KINDS: [Workload; 7] = [Workload::CpuInteger, Workload::CacheAccess, Workload::MemoryAccess,
    Workload::OfficeLayout, Workload::BrowserLayout, Workload::BrowserImageDecode,
    Workload::DevelopmentCompileLink];

/// The scenarios of one kind of work; empty for a kind that is not in `KINDS`.
pub fn candidates(kind: Workload) -> Vec<Candidate> {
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

/// Everyday work alone, then beside a thread that reads the main memory without
/// a pause, then alone again. The two times alone show what changed by itself.
/// Only for work of which the person allowed both kinds.
pub fn together(allowed: &[Workload]) -> Vec<Candidate> {
    let phase = |kind, step, depends_on| Phase { depends_on, start_ms: step * TOGETHER_MS / 3, duration_ms: TOGETHER_MS / 3,
        ..candidates(kind).swap_remove(0).scenario.phases.swap_remove(0) };
    if !allowed.contains(&Workload::MemoryAccess) { return vec![]; }
    allowed.iter().filter(|kind| kind.is_productivity()).map(|&kind| entry(ScenarioFamily::Mixed, TOGETHER_MS, 2,
        vec![phase(kind, 0, vec![]), phase(kind, 1, vec![0]), phase(Workload::MemoryAccess, 1, vec![0]),
            phase(kind, 2, vec![1, 2])])).collect()
}

fn entry(family: ScenarioFamily, upper_ms: u64, max_workers: u16, phases: Vec<Phase>) -> Candidate {
    let envelope = Envelope { max_elapsed_ms: upper_ms, max_workers,
        max_working_set_bytes: phases.iter().map(|phase| phase.working_set_bytes).sum(),
        max_work_units: phases.iter().map(|phase| u64::from(phase.max_units)).sum() };
    Candidate { upper_ms, scenario: Scenario { version: SCENARIO_VERSION, family, seed: 0, replicate: 0,
        environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0, phases, envelope } }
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
        let pairs = together(&KINDS);
        assert_eq!(pairs.len(), 4);
        for pair in pairs {
            assert!(questions.insert(question(&pair).unwrap()), "a question twice");
            let plan = pair.scenario.validate().unwrap();
            let phases = &plan.manifest().phases;
            let kind = phases[0].workload;
            assert_eq!(phases.iter().map(|p| (p.workload, p.start_ms)).collect::<Vec<_>>(),
                [(kind, 0), (kind, 2000), (Workload::MemoryAccess, 2000), (kind, 4000)]);
            execute(&plan, limits, &guard, &AtomicBool::new(false)).unwrap();
        }
    }

    #[test]
    fn two_kinds_at_once_need_permission_for_both() {
        for allowed in [&[][..], &[Workload::OfficeLayout], &[Workload::MemoryAccess],
            &[Workload::MemoryAccess, Workload::CpuInteger, Workload::CacheAccess]] {
            assert!(together(allowed).is_empty(), "{allowed:?}");
        }
        assert_eq!(together(&[Workload::OfficeLayout, Workload::MemoryAccess]).len(), 1);
    }
}
