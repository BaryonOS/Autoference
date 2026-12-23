//! Run one bounded, seeded transition between two workload domains on this
//! computer: development work, memory work, development work again. For each
//! phase it prints the first pass after the change next to the steady pass.
//! Generated work only; no device, process, file, network or setting is touched.
//! The output is a software fixture observation, not publishable evidence.
//!
//! `cargo run --release --example workload_transition -- [seed]`
use autoference_core::supervision::{GuardBudget, StopToken};
use autoference_core::workload::executor::{execute, Limits};
use autoference_core::workload::{identity, productivity, Arrival, DeclaredEnvironment, Envelope, Locality, Metric,
    Phase, Scenario, ScenarioFamily, Workload, READS_PER_UNIT, SCENARIO_VERSION};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const MAX_ELAPSED_MS: u64 = 30_000;
const LIMITS: Limits = Limits { memory_ceiling_bytes: 96 << 20, repetitions: 5, repetition_ms: 0 };

fn scenario(seed: u64) -> Scenario {
    let phase = |workload, start_ms, max_units, working_set_bytes, locality, depends_on| Phase {
        workload, generator_version: workload.definition().generator_version, depends_on, start_ms, duration_ms: 10_000,
        max_units, workers: 1, working_set_bytes, locality, arrival: Arrival::FixedWork,
    };
    let development = |start_ms, depends_on|
        phase(Workload::DevelopmentCompileLink, start_ms, 4096,
            productivity::DECLARED_SCRATCH_PER_WORKER, Locality::None, depends_on);
    Scenario {
        version: SCENARIO_VERSION, family: ScenarioFamily::Mixed, seed, replicate: 0,
        environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
        phases: vec![
            development(0, vec![]),
            phase(Workload::MemoryAccess, 10_000, 8192, 64 << 20, Locality::Scattered, vec![0]),
            development(20_000, vec![1]),
        ],
        envelope: Envelope { max_elapsed_ms: MAX_ELAPSED_MS, max_workers: 1,
            max_working_set_bytes: 80 << 20, max_work_units: 1 << 19 },
    }
}

fn run(seed: u64) -> Result<serde_json::Value, String> {
    let plan = scenario(seed).validate().map_err(|error| format!("{error:?}"))?;
    let guard = GuardBudget::new(MAX_ELAPSED_MS, StopToken::from_bytes([1; 32])
        .map_err(|error| format!("{error:?}"))?, Duration::from_millis(MAX_ELAPSED_MS))
        .and_then(|budget| budget.begin(Instant::now()))
        .map_err(|error| format!("{error:?}"))?;
    let measured = execute(&plan, LIMITS, &guard, &AtomicBool::new(false))
        .map_err(|error| format!("{error:?}"))?;
    let phases: Vec<_> = measured.iter().map(|m| {
        let unit = if m.metric == Metric::BytesPerSecond { 8.0 * f64::from(READS_PER_UNIT) } else { 1.0 };
        let steady = m.rate.map(|r| f64::from(m.correct_units) * unit / r.median * 1e9);
        serde_json::json!({
            "workload": format!("{:?}", plan.manifest().phases[m.phase_index].workload),
            "first_pass_ns": m.first_pass_ns,
            "steady_pass_ns": steady.map(|ns| ns as u64),
            "rate_median": m.rate.map(|r| r.median), "rate_spread": m.rate.map(|r| r.spread),
            "metric": format!("{:?}", m.metric),
            "correct_units": m.correct_units, "repetitions": m.repetitions,
        })
    }).collect();
    Ok(serde_json::json!({
        "label": "software fixture, not for publication",
        "scenario": identity::scenario_content(&plan),
        "scenario_reference": identity::scenario_content_reference(&plan),
        "limits": { "memory_ceiling_bytes": LIMITS.memory_ceiling_bytes,
            "repetitions": LIMITS.repetitions, "max_elapsed_ms": MAX_ELAPSED_MS },
        "crate_version": env!("CARGO_PKG_VERSION"),
        "optimized_build": !cfg!(debug_assertions),
        "phases": phases,
    }))
}

fn main() -> std::process::ExitCode {
    let seed = match std::env::args().nth(1).map(|value| value.parse()) {
        None => 0,
        Some(Ok(seed)) => seed,
        Some(Err(_)) => {
            eprintln!("usage: workload_transition [seed]");
            return std::process::ExitCode::from(2);
        }
    };
    match run(seed) {
        Ok(report) => {
            println!("{report:#}");
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("refused or stopped: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
