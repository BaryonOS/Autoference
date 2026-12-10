use autoference_contracts::digest;
use autoference_core::supervision::{
    linux_limits::{CpuReferenceSafety, HostSafetySample, SwapCounters},
    ControllerEvent, GuardBudget, StopReason, StopToken,
};
use autoference_core::workload::{
    execution_fixture::{FixtureReport, FixtureTrace, Observation, Outcome},
    experiment_fixture::{
        scheduled::{Input, InputSchedule},
        Purpose, RepeatPlan,
    },
    identity::{phase_metric, scenario_content, scenario_content_reference},
    Arrival, DeclaredEnvironment, Envelope, Locality, Metric, Phase, Scenario, ScenarioFamily,
    Workload, SCENARIO_VERSION,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const SCALAR_PLAN: &str =
    include_str!("../../../research/protocols/scalar-cpu-plan-candidate-v1.json");
const SCALAR_PROTOCOL: &str =
    include_str!("../../../research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json");

fn scalar_scenario() -> Scenario {
    Scenario {
        version: SCENARIO_VERSION,
        family: ScenarioFamily::Component,
        seed: 0,
        replicate: 0,
        environment: DeclaredEnvironment::SoftwareFixture,
        warmup_ms: 0,
        cooldown_ms: 0,
        phases: vec![Phase {
            workload: Workload::CpuInteger,
            generator_version: 1,
            depends_on: vec![],
            start_ms: 0,
            duration_ms: 100,
            max_units: 2,
            workers: 1,
            working_set_bytes: 0,
            locality: Locality::None,
            arrival: Arrival::FixedWork,
        }],
        envelope: Envelope {
            max_elapsed_ms: 100,
            max_workers: 1,
            max_working_set_bytes: 0,
            max_work_units: 2,
        },
    }
}

#[test]
fn scalar_candidate_matches_the_registered_scenario_and_metric() {
    let artifact: Value = serde_json::from_str(SCALAR_PLAN).unwrap();
    let validated = scalar_scenario().validate().unwrap();
    let scenario = scenario_content(&validated).unwrap();
    let scenario_sha256 = scenario_content_reference(&validated).unwrap();
    let metric = phase_metric(&validated, 0, Metric::CorrectWorkPerSecond).unwrap();
    let plan = json!({
        "schema": "w-scalar-cpu-plan-candidate-v1",
        "domain": "cpu-compute",
        "direction": "maximize",
        "metric": {
            "schema": metric.schema,
            "phase_index": metric.phase_index,
            "workload": metric.workload,
            "generator_version": metric.generator_version,
            "metric": metric.metric,
            "unit": metric.unit,
        },
        "effective_parameter_domain": {"workers": [1]},
        "entries": [{
            "purpose": "exploration",
            "ordinal": 0,
            "scenario_sha256": scenario_sha256,
        }],
    });
    assert_eq!(
        artifact,
        json!({
            "review_state": "candidate",
            "plan_sha256": digest(&plan).unwrap(),
            "fixture_measurement_protocol": {
                "scope": "software-fixture-only",
                "path": "research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json",
                "source_commit": "92d4c7b13d72c4df2d8e950faf4ca74ced1fa492",
                "schema": "w-scalar-cpu-measurement-protocol-candidate-v1",
                "sha256": "54cc9387e0c97278bef32cf9552a3424c2badc4ed888e16575bb105bfb837d78",
            },
            "plan": plan,
            "scenario": scenario,
        }),
    );
}

#[test]
fn scalar_candidate_member_is_bound_to_exact_input_and_coordinates() {
    let scenario = scalar_scenario();
    let validated = scenario.clone().validate().unwrap();
    let schedule = InputSchedule::new(
        validated.clone(),
        RepeatPlan {
            reference: 0,
            confirmatory: 0,
            drift: 0,
        },
        &[Input {
            purpose: Purpose::Exploration,
            ordinal: 0,
            seed: 0,
            replicate: 0,
        }],
    )
    .unwrap();
    assert!(schedule.contains(&validated, Purpose::Exploration, 0));
    assert!(!schedule.contains(&validated, Purpose::Exploration, 1));
    assert!(!schedule.contains(&validated, Purpose::Reference, 1));

    let changed = Scenario {
        seed: 1,
        ..scenario
    }
    .validate()
    .unwrap();
    assert!(!schedule.contains(&changed, Purpose::Exploration, 0));
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutionConformance {
    schema: String,
    kind: String,
    plan_sha256: String,
    protocol_sha256: String,
    member: Value,
    work: [WorkUnit; 2],
    cases: Vec<ReplayCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkUnit {
    ordinal: u32,
    operand: String,
    output: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayCase {
    name: String,
    guard_ms: u64,
    second_ms: u64,
    stimulus: Stimulus,
    outcome: String,
    correct_units: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Stimulus {
    Valid,
    Cancel,
    Disconnect,
    NoSafety,
    Contaminated,
    Duplicate,
    Corrupt,
}

fn fixture_safety(now: Instant) -> HostSafetySample {
    HostSafetySample {
        observed_at: now,
        ram_total_bytes: Some(32 << 30),
        ram_available_bytes: Some(16 << 30),
        cpu_max_millidegrees_c: Some(50_000),
        memory_some_hundredths: Some(0),
        memory_full_hundredths: Some(0),
        io_full_hundredths: Some(0),
        swap: Some(SwapCounters {
            input_bytes: 0,
            output_bytes: 0,
        }),
    }
}

fn replay(case: &ReplayCase, work: &[WorkUnit; 2]) -> FixtureReport {
    let now = Instant::now();
    let token = StopToken::from_bytes([7; 32]).unwrap();
    let stop = ControllerEvent::Stop(token.stop_frame());
    let scenario = scalar_scenario();
    let phase_cap = Duration::from_millis(scenario.phases[0].duration_ms);
    let guard = GuardBudget::new(case.guard_ms, token, phase_cap)
        .unwrap()
        .begin(now)
        .unwrap();
    let policy = CpuReferenceSafety::new(0, Duration::from_millis(20)).unwrap();
    let mut trace = FixtureTrace::begin(
        scenario.validate().unwrap(),
        guard,
        policy,
        Some(&fixture_safety(now)),
        now,
    )
    .unwrap();

    let [first, second] = work;
    assert_eq!(
        trace.next_input(),
        Some((first.ordinal, first.operand.parse().unwrap()))
    );
    let first_at = now + Duration::from_millis(1);
    assert_eq!(
        trace.record(Observation {
            now: first_at,
            controller_event: None,
            safety: Some(&fixture_safety(first_at)),
            contaminated: Some(false),
            ordinal: first.ordinal,
            observed_output: first.output.parse().unwrap(),
        }),
        Outcome::Pending
    );
    assert_eq!(
        trace.next_input(),
        Some((second.ordinal, second.operand.parse().unwrap()))
    );

    let second_at = now + Duration::from_millis(case.second_ms);
    let sample = fixture_safety(second_at);
    let good = || Observation {
        now: second_at,
        controller_event: None,
        safety: Some(&sample),
        contaminated: Some(false),
        ordinal: second.ordinal,
        observed_output: second.output.parse().unwrap(),
    };
    let outcome = match case.stimulus {
        Stimulus::Valid => trace.record(good()),
        Stimulus::Cancel => trace.observe_guard(second_at, Some(stop)),
        Stimulus::Disconnect => {
            trace.observe_guard(second_at, Some(ControllerEvent::ControllerLost))
        }
        Stimulus::NoSafety => trace.record(Observation {
            safety: None,
            ..good()
        }),
        Stimulus::Contaminated => trace.record(Observation {
            contaminated: Some(true),
            ..good()
        }),
        Stimulus::Duplicate => trace.record(Observation {
            ordinal: first.ordinal,
            observed_output: first.output.parse().unwrap(),
            ..good()
        }),
        Stimulus::Corrupt => trace.record(Observation {
            observed_output: good().observed_output ^ 1,
            ..good()
        }),
    };
    assert_eq!(trace.next_input(), None, "{}", case.name);
    let late = first_at.max(second_at) + Duration::from_millis(1);
    assert_eq!(
        trace.record(Observation {
            now: late,
            safety: Some(&fixture_safety(late)),
            ..good()
        }),
        outcome,
        "{}",
        case.name
    );
    trace.close()
}

#[test]
fn published_scalar_definition_replays_reproducibly_through_the_guard() {
    let vector: ExecutionConformance =
        serde_json::from_str(include_str!("fixtures/w04_1_scalar_cpu_execution.json")).unwrap();
    let plan: Value = serde_json::from_str(SCALAR_PLAN).unwrap();
    let protocol: Value = serde_json::from_str(SCALAR_PROTOCOL).unwrap();
    assert_eq!(vector.kind, "software-fixture");
    assert_eq!(vector.schema, "w-scalar-cpu-execution-conformance-v1");
    assert_eq!(vector.plan_sha256, digest(&plan["plan"]).unwrap());
    assert_eq!(
        vector.protocol_sha256,
        digest(&protocol["protocol"]).unwrap()
    );
    assert_eq!(
        plan["fixture_measurement_protocol"]["sha256"],
        vector.protocol_sha256
    );
    assert_eq!(plan["plan"]["entries"], json!([vector.member]));
    assert_eq!(protocol["protocol"]["plan"]["member"], vector.member);
    assert_eq!(
        vector.member["scenario_sha256"],
        scenario_content_reference(&scalar_scenario().validate().unwrap()).unwrap()
    );
    assert_eq!(
        protocol["protocol"]["verified_work"]["required_ordinals_in_order"],
        json!(vector.work.each_ref().map(|unit| unit.ordinal))
    );

    let finish = vector
        .cases
        .iter()
        .find(|case| case.name == "finish")
        .unwrap();
    let completed = FixtureReport {
        outcome: Outcome::Complete,
        correct_units: 2,
    };
    assert_eq!(replay(finish, &vector.work), completed);
    for case in &vector.cases {
        let report = replay(case, &vector.work);
        let disposition = match report.outcome {
            Outcome::Complete => "complete",
            Outcome::GuardStopped(StopReason::Cancelled) => "cancelled",
            Outcome::GuardStopped(StopReason::ControllerLost) => "controller-lost",
            Outcome::GuardStopped(StopReason::Deadline) => "deadline",
            Outcome::ClockRegression => "clock-regression",
            Outcome::MissingSafety => "missing-safety",
            Outcome::Contaminated => "contaminated",
            Outcome::UnexpectedOrdinal => "unexpected-ordinal",
            Outcome::IncorrectOutput => "incorrect-output",
            other => panic!("{}: unexpected terminal outcome {other:?}", case.name),
        };
        assert_eq!(disposition, case.outcome, "{}", case.name);
        assert_eq!(report.correct_units, case.correct_units, "{}", case.name);
    }
    assert_eq!(replay(finish, &vector.work), completed);
}
