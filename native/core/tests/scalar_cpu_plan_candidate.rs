use autoference_contracts::digest;
use autoference_core::workload::{
    experiment_fixture::{
        scheduled::{Input, InputSchedule},
        Purpose, RepeatPlan,
    },
    identity::{phase_metric, scenario_content, scenario_content_reference},
    Arrival, DeclaredEnvironment, Envelope, Locality, Metric, Phase, Scenario, ScenarioFamily,
    Workload, SCENARIO_VERSION,
};
use serde_json::{json, Value};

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
    let artifact: Value = serde_json::from_str(include_str!(
        "../../../research/protocols/scalar-cpu-plan-candidate-v1.json"
    ))
    .unwrap();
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
