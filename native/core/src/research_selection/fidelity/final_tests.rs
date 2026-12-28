use super::{tests::{config, cost, ledger, row}, ColdSample, FidelityBudget, Refusal, Observation,
    Outcome, Request, RequestFailure, Reservation, SelectionKind, Timing};
use autoference_contracts::qualification::{final_validation_pass, v6_workload::Counters};
use serde_json::{json, Value};
use std::{sync::atomic::AtomicBool, time::Instant};

fn reserved() -> (FidelityBudget, Reservation) {
    let mut budget = ledger();
    let config = config(64);
    let screen = budget.reserve_screen(&config, SelectionKind::ProtectedExploration, &cost(30), 0).unwrap();
    assert_eq!(budget.finish(&screen, 0, Observation::ScreenRow(&row(&config)), true),
        Ok(Outcome::StructurallyEligibleScreen));
    let reservation = budget.reserve_final(&config, &cost(70), 0).unwrap();
    (budget, reservation)
}

fn sample(request: Request) -> ColdSample {
    let generated = u64::from(request.generated_tokens());
    let counts = Counters { evaluated_prompt: Some(request.prompt_tokens().into()), cached_prompt: Some(0),
        generated: Some(generated), streamed: Some(generated), truncated: Some(false), ..Counters::default() };
    let ids: Vec<_> = (0..request.generated_tokens()).collect();
    let timing = Timing { native_prompt_ms: 1000.0, native_generation_ms: 2000.0,
        first_chunk_seconds: 0.5, wall_seconds: 3.0 };
    ColdSample::from_observation(request, counts, &ids, timing).unwrap()
}

fn receipt(summary: &Value) -> Value {
    let mut result = row(&config(64));
    result["id"] = json!(2);
    result["phase"] = json!("final");
    result["category"] = json!("final_validation");
    let data = &mut result["data"];
    data.as_object_mut().unwrap().extend(summary.as_object().unwrap().clone());
    data["source"] = json!("autoference");
    data["synthetic"] = json!(false);
    data["quality"] = Value::Array(["arithmetic", "instruction", "rust", "logic", "refactor", "recall", "tool_use"]
        .into_iter().map(|name| json!({"name":name, "status":"pass"})).collect());
    assert!(final_validation_pass(&result, &result));
    result
}

#[test]
fn the_final_requires_its_own_complete_receipt_and_does_not_qualify_a_profile() {
    for case in ["complete", "missing", "changed", "reused", "quality", "guard", "evidence"] {
        let (mut budget, reservation) = reserved();
        let mut measured = Vec::new();
        let result = budget.run_final(&reservation, Instant::now(), &AtomicBool::new(false),
            |request, _| {
                measured.push(request);
                (Ok(sample(request)), true)
            }, |summary| {
                let mut record = receipt(summary);
                match case {
                    "complete" => (),
                    "missing" => return None,
                    "changed" => {
                        // Still structurally valid but not the measured summary.
                        record["data"]["long"][0]["token_ids_sha256"] = json!("a".repeat(64));
                        assert!(final_validation_pass(&record, &record));
                    }
                    "reused" => record["id"] = json!(1),
                    "quality" => record["data"]["quality"] = Value::Null,
                    "guard" => record["data"]["guard"] = Value::Null,
                    "evidence" => record["data"]["evidence"] = Value::Null,
                    _ => unreachable!(),
                }
                Some(record)
            });
        assert_eq!(measured.as_slice(), reservation.requests());
        let expected = if case == "complete" { Outcome::FinalUnqualified } else { Outcome::Invalid };
        assert_eq!(result, Ok(expected), "{case}");
        assert_eq!(budget.attempts()[1].outcome, expected);
    }
}

#[test]
fn an_aborted_final_stops_after_one_request_and_unconfirmed_cleanup_halts_planning() {
    for cleaned in [true, false] {
        let (mut budget, reservation) = reserved();
        let mut calls = 0;
        let result = budget.run_final(&reservation, Instant::now(), &AtomicBool::new(false),
            |_, _| { calls += 1; (Err(RequestFailure::Aborted), cleaned) },
            |_| panic!("incomplete final"));
        assert_eq!(calls, 1);
        assert_eq!(result, Ok(if cleaned { Outcome::Aborted } else { Outcome::CleanupUnconfirmed }));
        assert_eq!(budget.halted(), !cleaned);
    }
}

#[test]
fn engine_final_rechecks_artifacts_and_projection_before_spending() {
    let mut budget = ledger();
    let config = config(64);
    let screen = budget.reserve_screen(&config, SelectionKind::ProtectedExploration, &cost(30), 0).unwrap();
    assert!(budget.screen_metadata(&screen, &config).is_ok());
    assert_eq!(budget.final_metadata(&screen, &config), Err(Refusal::Scope));
    budget.finish(&screen, 0, Observation::ScreenRow(&row(&config)), true).unwrap();
    let observed = super::CpuArtifacts {
        model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
        context_capacity: 524288, kv_precision: "q8_0",
    };
    let mut alias = config.clone();
    alias["cpu_moe"] = json!(false);
    for changed in [super::CpuArtifacts { model_sha256: observed.binary_sha256, ..observed },
        super::CpuArtifacts { binary_sha256: observed.model_sha256, ..observed }] {
        assert_eq!(budget.reserve_current_final(&changed, &config, &cost(70), 0).unwrap_err(), Refusal::Scope);
    }
    assert_eq!(budget.reserve_current_final(&observed, &alias, &cost(70), 0).unwrap_err(), Refusal::Scope);
    let full = budget.reserve_current_final(&observed, &config, &cost(70), 0).unwrap();
    assert!(budget.final_metadata(&full, &config).is_ok());
    assert_eq!(budget.final_metadata(&full, &alias), Err(Refusal::Scope));
    assert_eq!(budget.screen_metadata(&full, &config), Err(Refusal::Scope));
}

#[test]
fn direct_final_completion_is_not_a_comparison_receipt() {
    let mut budget = ledger();
    let baseline = config(64);
    let candidate = config(128);
    budget.meta["baseline"] = baseline.clone();
    let observed = super::CpuArtifacts {
        model_sha256: &"b".repeat(64), binary_sha256: &"a".repeat(64),
        context_capacity: 524288, kv_precision: "q8_0",
    };
    for (id, config) in [(1, &baseline), (2, &candidate)] {
        let screen = budget.reserve_screen(config, SelectionKind::ProtectedExploration, &cost(15), 0).unwrap();
        let mut record = row(config);
        record["id"] = json!(id);
        assert_eq!(budget.finish(&screen, 0, Observation::ScreenRow(&record), true),
            Ok(Outcome::StructurallyEligibleScreen));
        let full = budget.reserve_current_final(&observed, config, &cost(35), 0).unwrap();
        assert_eq!(budget.finish(&full, 0, Observation::FinalFinished, true), Ok(Outcome::FinalUnqualified));
    }
    assert_eq!(budget.comparison_keys(&observed, &candidate), Err(Refusal::Scope));
}
