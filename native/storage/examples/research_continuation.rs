//! Run two short research sessions on generated work and keep them in a
//! temporary database, to show that the second one continues from the first.
//! Software fixture only; the output is not publishable evidence and the
//! database is removed at the end. The guard and the platform limits are those
//! of the `research_session` example in the core crate.
//!
//! `cargo run --release -p autoference-storage --example research_continuation`
use autoference_core::workload::session::{examined, run_session, Authorization, Candidate, End};
use autoference_core::workload::{Arrival, DeclaredEnvironment, Envelope, Locality, Phase, Scenario,
    ScenarioFamily, Workload, SCENARIO_VERSION};
use autoference_storage::experiment_record::ExperimentStore;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const UPPER_MS: u64 = 3000;
/// Too few to finish both questions in the first session.
const RUNS_PER_SESSION: u32 = 4;

#[cfg(target_os = "linux")]
fn read() -> Option<autoference_core::supervision::linux_limits::HostSafetySample> {
    autoference_core::supervision::linux_limits::host_resources::observe_host_safety(
        std::time::Instant::now() + Duration::from_secs(1), &AtomicBool::new(false))
}

#[cfg(not(target_os = "linux"))]
fn read() -> Option<autoference_core::supervision::linux_limits::HostSafetySample> {
    None
}

fn candidate(workload: Workload, max_units: u32, working_set_bytes: u64, locality: Locality) -> Candidate {
    Candidate { upper_ms: UPPER_MS, scenario: Scenario { version: SCENARIO_VERSION,
        family: ScenarioFamily::Component, seed: 0, replicate: 0,
        environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
        phases: vec![Phase { workload, generator_version: workload.definition().generator_version,
            depends_on: vec![], start_ms: 0, duration_ms: 1000, max_units, workers: 1, working_set_bytes, locality,
            arrival: Arrival::FixedWork }],
        envelope: Envelope { max_elapsed_ms: UPPER_MS, max_workers: 1,
            max_working_set_bytes: 32 << 20, max_work_units: 1 << 18 } } }
}

fn two_sessions(store: &mut ExperimentStore) -> Result<(), String> {
    let candidates = [candidate(Workload::CpuInteger, 1 << 18, 0, Locality::None),
        candidate(Workload::MemoryAccess, 8192, 32 << 20, Locality::Scattered)];
    println!("software fixture, not for publication");
    for _ in 0..2 {
        let earlier = store.earlier().map_err(|e| format!("{e:?}"))?;
        println!("session starts with {} earlier attempts", earlier.len());
        let authorization = Authorization::new(Duration::from_secs(20), RUNS_PER_SESSION, 64 << 20, 8 << 30)
            .expect("the constants above are within the limits");
        let mut recording = store.recording(None);
        let report = run_session(authorization, &candidates, &earlier, 0, &AtomicBool::new(false),
            |progress| recording.observe(progress), read).map_err(|e| format!("{e:?}"))?;
        if !matches!(report.end, End::Planner(_)) {
            return Err(format!("the session was refused or stopped: {:?}", report.end));
        }
    }
    let earlier = store.earlier().map_err(|e| format!("{e:?}"))?;
    print!("{}", store.export().map_err(|e| format!("{e:?}"))?);
    for question in earlier.iter().map(|e| &e.question).collect::<BTreeSet<_>>() {
        println!("{question}: {:?}", examined(question, &earlier));
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let directory = std::env::temp_dir().join(format!("autoference-continuation-{}", std::process::id()));
    std::fs::create_dir(&directory).expect("a new temporary directory");
    let result = rusqlite::Connection::open(directory.join("record.sqlite3")).map_err(|e| e.to_string())
        .and_then(|conn| ExperimentStore::open(conn).map_err(|e| format!("{e:?}")))
        .and_then(|mut store| two_sessions(&mut store));
    let _ = std::fs::remove_dir_all(&directory);
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
