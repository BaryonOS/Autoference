#[path = "../../../essential/src-tauri/src/runtime_inventory.rs"]
mod runtime_inventory;

use autoference_core::discovery::{RuntimeInventory, rocm::{Presence, RocmInventory, ToolHint}};

#[test]
fn found_files_are_projected_without_gpu_execution_authority() {
    let inventory = RuntimeInventory {
        scope: "desktop_path_only", truncated: false, hints: vec![],
        rocm: RocmInventory {
            platform: "linux", scope: "bounded_desktop_locations", truncated: true,
            hip_runtime: Presence::Found, llama_hip_backend: Presence::Found,
            tools: ["rocminfo", "hipconfig", "amd_smi"].into_iter()
                .map(|tool| ToolHint {tool, presence: Presence::Unknown}).collect(),
        },
    };
    let json = runtime_inventory::project(inventory);
    assert_eq!(json["schema"], "essential-runtime-inventory-v1");
    assert_eq!(json["rocm"]["backend"], "rocm_hip");
    assert_eq!(json["rocm"]["hip_runtime"], "found");
    assert_eq!(json["rocm"]["llama_hip_backend"], "found");
    assert_eq!(json["rocm"]["tools"][0]["presence"], "unknown");
    assert_eq!(json["rocm"]["compatibility_verified"], false);
    assert_eq!(json["rocm"]["execution_enabled"], false);
    assert!(json["rocm"].get("path").is_none());
    assert!(json["rocm"].get("device_id").is_none());
}

#[test]
fn unavailable_inventory_is_not_an_absent_runtime() {
    let json = runtime_inventory::project(RuntimeInventory {
        scope: "unavailable", truncated: false, hints: vec![], rocm: RocmInventory::unavailable(),
    });
    assert_eq!(json["rocm"]["scope"], "unavailable");
    assert_eq!(json["rocm"]["hip_runtime"], "unknown");
    assert_eq!(json["rocm"]["tools"].as_array().unwrap().len(), 3);
}
