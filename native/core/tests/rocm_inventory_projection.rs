#[path = "../../../essential/src-tauri/src/runtime_inventory.rs"]
mod runtime_inventory;

use autoference_core::discovery::compute::{ComputeFile, ComputeFiles};
use autoference_core::discovery::{
    rocm::{Presence, RocmInventory, ToolHint},
    RuntimeInventory,
};

#[test]
fn found_files_are_projected_without_gpu_execution_authority() {
    let inventory = RuntimeInventory {
        scope: "desktop_path_only",
        truncated: false,
        hints: vec![],
    };
    let compute = ComputeFiles {
        platform: "linux",
        truncated: false,
        rows: vec![
            ComputeFile {
                backend: "cuda",
                runtime: Presence::Found,
                ggml: Some(Presence::NotObserved),
            },
            ComputeFile {
                backend: "tpu_xla",
                runtime: Presence::Found,
                ggml: None,
            },
        ],
    };
    let rocm = RocmInventory {
        platform: "linux",
        scope: "bounded_desktop_locations",
        truncated: true,
        hip_runtime: Presence::Found,
        llama_hip_backend: Presence::Found,
        tools: ["rocminfo", "hipconfig", "amd_smi"]
            .into_iter()
            .map(|tool| ToolHint {
                tool,
                presence: Presence::Unknown,
            })
            .collect(),
    };
    let json = runtime_inventory::with_files(inventory, rocm, compute);
    assert_eq!(json["schema"], "essential-runtime-inventory-v1");
    assert_eq!(json["rocm"]["backend"], "rocm_hip");
    assert_eq!(json["rocm"]["hip_runtime"], "found");
    assert_eq!(json["rocm"]["llama_hip_backend"], "found");
    assert_eq!(json["rocm"]["tools"][0]["presence"], "unknown");
    assert_eq!(json["rocm"]["compatibility_verified"], false);
    assert_eq!(json["rocm"]["execution_enabled"], false);
    assert!(json["rocm"].get("path").is_none());
    assert!(json["rocm"].get("device_id").is_none());
    let compute = &json["compute"];
    assert_eq!(compute["rows"][0]["ggml"], "not_observed");
    assert_eq!(compute["rows"][1]["runtime"], "found");
    assert_eq!(compute["rows"][1]["ggml"], serde_json::Value::Null);
    for key in [
        "compatibility_verified",
        "execution_verified",
        "execution_enabled",
    ] {
        assert_eq!(compute[key], false);
    }
}

#[test]
fn unavailable_inventory_is_not_an_absent_runtime() {
    let json = runtime_inventory::with_files(
        RuntimeInventory {
            scope: "unavailable",
            truncated: false,
            hints: vec![],
        },
        RocmInventory::unavailable(),
        ComputeFiles::unavailable(),
    );
    assert_eq!(json["rocm"]["scope"], "unavailable");
    assert_eq!(json["rocm"]["hip_runtime"], "unknown");
    assert_eq!(json["rocm"]["tools"].as_array().unwrap().len(), 3);
}

#[test]
fn original_path_inventory_on_unsupported_target_cannot_acquire_desktop_files() {
    let report = runtime_inventory::project(RuntimeInventory {
        scope: "unsupported",
        truncated: false,
        hints: vec![],
    });
    assert_eq!(report["scope"], "unsupported");
    assert_eq!(report["rocm"]["scope"], "unavailable");
    assert_eq!(report["compute"]["rows"], serde_json::json!([]));
}
