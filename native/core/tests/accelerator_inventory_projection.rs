#[path = "../../../essential/src-tauri/src/accelerator_inventory.rs"]
mod accelerator_inventory;

use accelerator_inventory::project;
use autoference_core::hardware::{accelerator::*, component_io::NumericVersion};
use serde_json::json;

fn example() -> AcceleratorObservation {
    AcceleratorObservation {
        capabilities: AcceleratorCapabilities {
            graphics_interface: true,
            compute_interface: true,
            pci_product: Some(0x1234),
            kernel_driver: Some("amdgpu".into()),
            kernel_module_version: Some(NumericVersion {
                major: 6,
                minor: Some(0),
                patch: Some(1),
            }),
            reported_vram_pool_bytes: Some(1024),
            reported_gtt_pool_bytes: Some(8192),
            ..Default::default()
        },
        resources: AcceleratorResources {
            reported_vram_used_bytes: Some(0),
            ..Default::default()
        },
    }
}

fn partial(rows: Vec<AcceleratorObservation>) -> AcceleratorInventory {
    AcceleratorInventory {
        source: AcceleratorSource::LinuxClassPartial,
        devices: Some(rows),
        reported_placement: None,
    }
}

#[test]
fn separate_kernel_interfaces_exclude_identifiers_and_cannot_grant_admission() {
    let mut other = example();
    other.capabilities.graphics_interface = false;
    other.capabilities.kernel_driver = Some("private_device_name".into());
    other.capabilities.reported_vram_pool_bytes = None;
    assert_eq!(
        project(partial(vec![example(), other])),
        json!({
            "source": "linux_class_partial",
            "rows": [
                {"interface":"drm_accel", "driver":"amdgpu", "module_version":"6.0.1",
                 "reported_vram_bytes":1024, "snapshot":{"used_vram_bytes":0}},
                {"interface":"accel", "driver":null, "module_version":null,
                 "reported_vram_bytes":null, "snapshot":{"used_vram_bytes":null}}
            ]
        })
    );
}

#[test]
fn absent_invalid_or_inconsistent_snapshots_do_not_manufacture_capacity() {
    assert!(project(AcceleratorInventory::default()).is_null());
    assert_eq!(project(partial(vec![]))["rows"], json!([]));
    assert!(project(partial(vec![example(); 65])).is_null());
    assert!(project(partial(vec![AcceleratorObservation::default()])).is_null());
    let mut device = example();
    device.capabilities.compute_interface = false;
    device.resources.reported_vram_used_bytes = Some(1025);
    let value = project(partial(vec![device.clone()]));
    assert_eq!(value["rows"][0]["interface"], "drm");
    assert!(value["rows"][0]["snapshot"]["used_vram_bytes"].is_null());
    device.capabilities.reported_vram_pool_bytes = Some(1 << 53);
    assert!(project(partial(vec![device]))["rows"][0]["reported_vram_bytes"].is_null());
}
