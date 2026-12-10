//! Review-only exact workload coverage; not a runtime admission or export gate.
use autoference_core::workload::Workload;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn current_registry_has_exact_review_only_boundary_coverage() {
    let inventory: Value = serde_json::from_str(include_str!(
        "../../../docs/architecture/security-workload-review-inventory.json"
    )).unwrap();
    assert_eq!(inventory["schema"], "security-workload-review-inventory-v1");
    assert_eq!(inventory["status"], "review_only_no_authority");
    for flag in ["execution_authorized", "transmission_authorized", "persistent_os_policy_authorized"] {
        assert_eq!(inventory[flag], false);
    }
    let mut groups = BTreeSet::new();
    let mut declared = BTreeMap::new();
    for group in inventory["groups"].as_array().unwrap() {
        assert!(groups.insert(group["id"].as_str().unwrap()));
        for field in ["owned_resources", "technical_signals", "blocked_parameters", "independent_enforcement"] {
            assert!(group[field].as_str().is_some_and(|s| !s.trim().is_empty()), "{field}");
        }
        let workloads = group["workloads"].as_array().unwrap();
        assert!(!workloads.is_empty());
        for entry in workloads {
            let name = entry["workload"].as_str().unwrap().to_owned();
            let metadata = ["domain", "backend", "output_check"].map(|field|
                entry[field].as_str().unwrap().to_owned()
            );
            assert!(declared.insert(name, metadata).is_none());
        }
    }
    // Rust enum Debug labels are local review labels only, not wire names.
    // New/removed/changed definitions require deliberate source review and
    // coordinated inventory updates; never derive approval from the registry.
    let mut observed = BTreeMap::new();
    for workload in Workload::ALL {
        let d = workload.definition();
        assert!(observed.insert(format!("{workload:?}"), [
            format!("{:?}", d.domain), format!("{:?}", d.backend), format!("{:?}", d.output_check)
        ]).is_none());
    }
    assert_eq!(declared, observed,
        "Workload review inventory changed; coordinate source-bound S review without granting authority");
}
