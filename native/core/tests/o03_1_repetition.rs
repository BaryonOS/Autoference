//! O03.1 repeated prefix workload against an in-process scripted fake runtime:
//! Python-generated SSE bodies are served through the production guarded
//! stream loop and codec. Synthetic bytes only; no model, process or network.
use autoference_contracts::qualification::{
    v6_repetition::{Fault, Observation, Plan},
    v6_workload::Cache,
};
use autoference_core::{
    inference_measurement::{run_guarded_stream, ColdMeasurement, MeasurementError, PrefixRun},
    inference_repetition::{run_repetitions, Reason, Refused},
    runtime::stream::StreamError,
    supervision::{GuardBudget, StopToken},
};
use serde_json::Value;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const VECTORS: &str = include_str!("../../contracts/tests/fixtures/o03_1_repetition_vectors.json");

/// A runtime failure the fake injects at one (repetition, step).
#[derive(Clone, Copy, PartialEq)]
enum Inject {
    Timeout,
    Cancel,
    ResourceLost,
}

fn vectors() -> Value {
    serde_json::from_str(VECTORS).unwrap()
}

fn tokenized() -> Vec<i64> {
    (0..2100).collect()
}

fn body(v: &Value, repetition: u32, index: usize) -> &str {
    v["steps"][repetition as usize * 3 + index]["body"].as_str().unwrap()
}

/// One step through `run_guarded_stream` with `finish_observed`.
fn serve(run: &PrefixRun, index: usize, text: &str, inject: Option<Inject>) -> Result<Observation, Reason> {
    let guard = GuardBudget::new(5_000, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(5))
        .unwrap().begin(Instant::now()).unwrap();
    let cancel = AtomicBool::new(false);
    let mut wire = text.as_bytes();
    let mut tick = Instant::now();
    run_guarded_stream(
        &mut wire,
        &guard,
        &cancel,
        (|deadline, c: &AtomicBool| run.measure(index, Instant::now(), deadline, c),
            ColdMeasurement::finish_observed),
        || {
            tick += Duration::from_millis(1);
            // Past the guard's own deadline: the guard stops the stream.
            let late = inject == Some(Inject::Timeout);
            (if late { tick + Duration::from_secs(60) } else { tick }, None)
        },
        |_| match inject {
            Some(Inject::ResourceLost) => Err("resource readback lost"),
            Some(Inject::Cancel) => { cancel.store(true, Ordering::Release); Ok(()) }
            _ => Ok(()),
        },
        |_| Ok(()),
    )
    .map_err(Reason::from)
}

/// Runs `plan` serving the Python bodies, with `fault` applied at one step.
fn drive(plan: Plan, fault: Option<(u32, usize, Inject)>) -> Result<Value, Refused> {
    let v = vectors();
    run_repetitions(plan, &tokenized(), |run, repetition, index| {
        let inject = fault.filter(|(r, i, _)| (*r, *i) == (repetition, index)).map(|f| f.2);
        serve(run, index, body(&v, repetition, index), inject)
    })
}

fn close(a: &Value, b: &Value) -> bool {
    let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

#[test]
fn repeated_prefix_matches_python_payloads_identity_and_statistics() {
    let v = vectors();
    let plan = Plan::new(3, "q8_0").unwrap();
    // Payload parity: every step sends the identical 2048 prompt IDs with
    // Python's cache flag, output count, seed and top-k.
    let tokens = tokenized();
    let run = PrefixRun::new(&tokens).unwrap();
    let now = Instant::now();
    for (i, step) in v["steps"].as_array().unwrap().iter().enumerate() {
        let m = run.measure(i % 3, now, now + Duration::from_secs(5), &AtomicBool::new(false)).unwrap();
        let wire: Value = serde_json::from_slice(m.request_body()).unwrap();
        for key in ["cache_prompt", "n_predict", "seed", "top_k"] {
            assert_eq!(wire[key], step["payload"][key], "step {i} {key}");
        }
        assert_eq!(wire["prompt"], serde_json::json!(tokens[..2048]));
    }

    let manifest = drive(plan, None).unwrap();
    assert_eq!(manifest["protocol"], v["identities"][0]["protocol"]);
    assert_eq!(manifest["protocol_id"], v["identities"][0]["protocol_id"]);
    for phase in ["cold", "warm"] {
        let results = &manifest["results"][phase];
        assert_eq!(results["samples"], 3);
        for key in ["gen", "prefill"] {
            let (ours, python) = (&results["metrics"][key], &v["results"][phase][key]);
            assert_eq!(ours["id"], v["identities"][0]["metric_ids"][phase][key]);
            assert!(close(&ours["median"], &python["median"]), "{phase} {key} median");
            for i in 0..2 {
                assert!(close(&ours["spread"][i], &python["spread"][i]), "{phase} {key} spread");
            }
        }
        // Clock-derived metrics are present and positive, not Python-comparable.
        for key in ["ttft", "wall"] {
            assert!(results["metrics"][key]["median"].as_f64().unwrap() > 0.0);
        }
    }
    let phases: Vec<_> = manifest["phases"].as_array().unwrap().iter()
        .map(|p| (p["name"].as_str().unwrap(), p["measured"].as_bool().unwrap())).collect();
    assert_eq!(phases, [("cold", true), ("populate", false), ("warm", true)]);
}

#[test]
fn python_refused_bodies_refuse_the_whole_run_with_a_named_reason() {
    let v = vectors();
    let plan = Plan::new(3, "q8_0").unwrap();
    let expected = |case: &str| match case {
        // The codec refuses a cached cold step as token-accounting mismatch.
        "cold_cached" | "occupancy" => Reason::Fault(Fault::Occupancy),
        "warm_not_cached" => Reason::Fault(Fault::WarmNotCached),
        "missing_prompt_count" => Reason::Measurement(MeasurementError::Codec(StreamError::InvalidEvent)),
        "negative_timing" => Reason::Fault(Fault::Timing),
        other => panic!("unexpected case {other}"),
    };
    let refused = v["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 5);
    for case in refused {
        let repetition = case["repetition"].as_u64().unwrap() as u32;
        let phase = match case["phase"].as_str().unwrap() { "cold" => Cache::Cold, _ => Cache::Warm };
        let index = if phase == Cache::Cold { 0 } else { 2 };
        let text = case["body"].as_str().unwrap();
        let result = run_repetitions(plan, &tokenized(), |run, r, i| {
            let served = if (r, i) == (repetition, index) { text } else { body(&v, r, i) };
            serve(run, i, served, None)
        });
        assert_eq!(result, Err(Refused { repetition, phase,
            reason: expected(case["case"].as_str().unwrap()) }), "{}", case["case"]);
    }
    // Divergence from Python: a cold step without its cache count is refused.
    let divergent = v["divergent_cold_without_cache_count"].as_str().unwrap();
    let result = run_repetitions(plan, &tokenized(), |run, r, i| {
        serve(run, i, if (r, i) == (2, 0) { divergent } else { body(&v, r, i) }, None)
    });
    assert_eq!(result, Err(Refused { repetition: 2, phase: Cache::Cold,
        reason: Reason::Fault(Fault::MissingCounter) }));
}

#[test]
fn timeout_cancel_resource_and_invalid_observations_refuse_without_a_manifest() {
    let plan = Plan::new(2, "q8_0").unwrap();
    let cases = [
        (1, 2, Inject::Timeout, Reason::Timeout),
        (0, 1, Inject::Cancel, Reason::Cancelled),
        (1, 0, Inject::ResourceLost, Reason::Resource),
    ];
    for (repetition, index, inject, reason) in cases {
        let phase = [Cache::Cold, Cache::Populate, Cache::Warm][index];
        assert_eq!(drive(plan, Some((repetition, index, inject))),
            Err(Refused { repetition, phase, reason }));
    }
    // An observation of the wrong step (always the cold request) is refused.
    let v = vectors();
    let result = run_repetitions(plan, &tokenized(), |run, r, _| {
        serve(run, 0, body(&v, r, 0), None)
    });
    assert_eq!(result, Err(Refused { repetition: 0, phase: Cache::Populate,
        reason: Reason::Fault(Fault::Plan) }));
    // Too few actual prompt tokens: nothing is measured.
    let result = run_repetitions(plan, &tokenized()[..2047], |_, _, _| unreachable!());
    assert_eq!(result, Err(Refused { repetition: 0, phase: Cache::Cold,
        reason: Reason::Measurement(MeasurementError::UnsupportedRequest) }));
}
