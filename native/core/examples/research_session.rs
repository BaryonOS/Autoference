//! Run one short research session on this computer: choose a generated
//! workload, run it, record it, choose again, within 20 seconds in total. A
//! guard reads memory, pressure, swap and CPU temperature of this computer and
//! stops the session when a reading is missing or refused. Linux only: other
//! systems have no such readings here, so the example refuses.
//! Generated work only; no device, network or setting is touched and no file
//! is written. The output is not publishable evidence.
//!
//! `cargo run --release --example research_session -- [seed]`
use autoference_core::workload::executor::PhaseMeasurement;
use autoference_core::workload::session::{run_session, Authorization, Candidate, End, Outcome};
use autoference_core::workload::{identity, productivity, Arrival, DeclaredEnvironment, Envelope,
    Locality, Phase, Scenario, ScenarioFamily, Workload, SCENARIO_VERSION};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const TOTAL_TIME: Duration = Duration::from_secs(20);
const MAX_RUNS: u32 = 16;
const MEMORY_CEILING_BYTES: u64 = 64 << 20;
const RAM_RESERVE_BYTES: u64 = 8 << 30;
const UPPER_MS: u64 = 3000;

#[cfg(target_os = "linux")]
fn read() -> Option<autoference_core::supervision::linux_limits::HostSafetySample> {
    autoference_core::supervision::linux_limits::host_resources::observe_host_safety(
        std::time::Instant::now() + Duration::from_secs(1), &AtomicBool::new(false))
}

#[cfg(not(target_os = "linux"))]
fn read() -> Option<autoference_core::supervision::linux_limits::HostSafetySample> {
    None
}

/// One phase per workload, back to back.
fn candidate(family: ScenarioFamily, seed: u64, workloads: &[(Workload, u32)]) -> Candidate {
    let phases = workloads.iter().enumerate().map(|(index, &(workload, max_units))| {
        let (working_set_bytes, locality) = match workload {
            Workload::MemoryAccess => (32 << 20, Locality::Scattered),
            Workload::CpuInteger => (0, Locality::None),
            _ => (productivity::DECLARED_SCRATCH_PER_WORKER, Locality::None),
        };
        Phase { workload, generator_version: workload.definition().generator_version, depends_on: index.checked_sub(1).into_iter().collect(),
            start_ms: 1000 * index as u64, duration_ms: 1000, max_units, workers: 1,
            working_set_bytes, locality, arrival: Arrival::FixedWork }
    }).collect();
    Candidate { upper_ms: UPPER_MS, scenario: Scenario { version: SCENARIO_VERSION, family, seed,
        replicate: 0, environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
        phases, envelope: Envelope { max_elapsed_ms: UPPER_MS, max_workers: 1,
            max_working_set_bytes: 33 << 20, max_work_units: 1 << 19 } } }
}

fn phases_json(phases: &[PhaseMeasurement]) -> Vec<serde_json::Value> {
    phases.iter().map(|m| serde_json::json!({
        "metric": format!("{:?}", m.metric), "first_pass_ns": m.first_pass_ns,
        "rate_median": m.rate.map(|r| r.median), "rate_spread": m.rate.map(|r| r.spread),
        "correct_units": m.correct_units, "repetitions": m.repetitions,
    })).collect()
}

fn main() -> std::process::ExitCode {
    let seed: u64 = match std::env::args().nth(1).map(|value| value.parse()) {
        None => 0,
        Some(Ok(seed)) => seed,
        Some(Err(_)) => {
            eprintln!("usage: research_session [seed as an unsigned integer]");
            return std::process::ExitCode::from(2);
        }
    };
    let candidates = [
        candidate(ScenarioFamily::Component, seed, &[(Workload::CpuInteger, 1 << 18)]),
        candidate(ScenarioFamily::Component, seed, &[(Workload::MemoryAccess, 8192)]),
        candidate(ScenarioFamily::Office, seed, &[(Workload::OfficeLayout, 4096)]),
        candidate(ScenarioFamily::Mixed, seed,
            &[(Workload::DevelopmentCompileLink, 4096), (Workload::MemoryAccess, 8192)]),
    ];
    let authorization = Authorization::new(TOTAL_TIME, MAX_RUNS, MEMORY_CEILING_BYTES, RAM_RESERVE_BYTES)
        .expect("the constants above are within the limits");
    let Ok(report) = run_session(authorization, &candidates, &[], seed, &AtomicBool::new(false),
        |_| Ok::<_, std::convert::Infallible>(()), read);
    if let End::RefusedBeforeFirstRun(stop) = report.end {
        eprintln!("refused before the first run: {stop:?}. This example needs Linux with readable \
            memory, pressure, swap and CPU temperature, enough free memory and a CPU that is not hot \
            already. Nothing was run.");
        return std::process::ExitCode::FAILURE;
    }
    let attempts: Vec<_> = report.attempts.iter().map(|attempt| {
        let scenario = attempt.run.scenario.manifest();
        let (outcome, phases) = match &attempt.outcome {
            Outcome::Complete(phases) => ("Complete".into(), phases_json(phases)),
            Outcome::Unmeasured(phases) => ("Unmeasured".into(), phases_json(phases)),
            other => (format!("{other:?}"), vec![]),
        };
        serde_json::json!({
            "workloads": scenario.phases.iter().map(|p| format!("{:?}", p.workload)).collect::<Vec<_>>(),
            "question": attempt.run.question,
            "scenario_reference": identity::scenario_content_reference(&attempt.run.scenario),
            "replicate": scenario.replicate, "reason": format!("{:?}", attempt.run.reason),
            "outcome": outcome, "used_ms": attempt.used.as_millis() as u64, "phases": phases,
        })
    }).collect();
    println!("{:#}", serde_json::json!({
        "label": "software fixture, not for publication", "seed": seed,
        "crate_version": env!("CARGO_PKG_VERSION"), "optimized_build": !cfg!(debug_assertions),
        "end": format!("{:?}", report.end), "attempts": attempts,
    }));
    match report.end {
        End::Planner(_) => std::process::ExitCode::SUCCESS,
        _ => std::process::ExitCode::FAILURE,
    }
}
