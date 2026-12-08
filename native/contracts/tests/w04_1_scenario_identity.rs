//! Prospective W04.1 content-reference vectors, not an experiment schema.
use autoference_contracts::digest;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn existing_canonical_digest_matches_workload_reference_vectors() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/w04_1_scenario_identity.json")).unwrap();
    assert_eq!(fixture["kind"], "prospective-software-fixture-only");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 13);
    let allowed = BTreeSet::from([
        "schema", "domain", "scenario_version", "seed", "replicate",
        "environment", "phases", "metric",
    ]);
    let mut keys = BTreeMap::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let identity = case["identity"].as_object().unwrap();
        assert_eq!(identity.keys().map(String::as_str).collect::<BTreeSet<_>>(), allowed);
        assert_eq!(case["identity"]["schema"], "w04.1-scenario-reference-fixture-v1");
        let expected = case["sha256"].as_str().unwrap();
        let computed = digest(&case["identity"]).expect("bounded integer-only fixture");
        assert_eq!(computed, expected, "{name}");
        assert!(keys.insert(name, computed).is_none());
    }
    assert_eq!(keys["cpu_reference"], keys["equivalent_object_order"]);
    // The remaining cases change content; the hash must not hide those changes.
    assert_eq!(keys.values().collect::<BTreeSet<_>>().len(), cases.len() - 1);
    // No production schema, hardware observation, model identity or result is asserted.
    let inference = cases.iter().find(|c| c["name"] == "inference_descriptor_only").unwrap();
    assert_eq!(inference["identity"]["domain"], "ai-inference");
    assert!(inference["identity"].get("model").is_none());
}
