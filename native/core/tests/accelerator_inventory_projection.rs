#[path = "../../../essential/src-tauri/src/accelerator_inventory.rs"]
mod accelerator_inventory;

use accelerator_inventory::project;
use autoference_core::hardware::{
    accelerator::*,
    component_io::{GraphicsIpVersion, NumericVersion, SensorInterfaces},
};
use serde_json::json;

fn example() -> AcceleratorObservation {
    AcceleratorObservation {
        capabilities: AcceleratorCapabilities {
            graphics_interface: true,
            compute_interface: true,
            pci_product: Some(0x1234),
            graphics_ip_versions: Some(vec![GraphicsIpVersion {
                major: 12,
                minor: 0,
                revision: 1,
            }]),
            max_link_transfers_per_second_million: Some(32000),
            max_link_lanes: Some(16),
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
            current_link_transfers_per_second_million: Some(2500),
            current_link_lanes: Some(8),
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
fn count_only_complete_pair_sets_and_bounded_sensor_interfaces() {
    let mut inventory = partial(vec![example(); 3]);
    let devices = inventory.devices.as_mut().unwrap();
    devices[0].capabilities.sensor_interfaces = Some(SensorInterfaces {
        temperature: 2,
        power: 1,
        energy: 0,
    });
    devices[1].capabilities.sensor_interfaces = Some(SensorInterfaces {
        temperature: 4096,
        power: 1,
        energy: 0,
    });
    let pair = |i, j, same| ReportedPlacementRelation {
        first_index: i,
        second_index: j,
        same_reported_numa_node: same,
        same_reported_pci_root: Some(false),
        same_reported_iommu_group: None,
    };
    inventory.reported_placement = Some(vec![
        pair(0, 1, Some(true)),
        pair(0, 2, None),
        pair(1, 2, Some(false)),
    ]);
    let view = project(inventory.clone());
    assert_eq!(
        view["pairs"],
        json!({"numa":[1,1,1], "pci":[0,3,0], "iommu":[0,0,3]})
    );
    assert_eq!(view["rows"][0]["sensor_inputs"], json!([2, 1, 0]));
    assert!(view["rows"][1]["sensor_inputs"].is_null());
    assert!(view["rows"][2]["sensor_inputs"].is_null());
    for bad in [
        vec![pair(0, 1, Some(true))],
        vec![pair(0, 1, None), pair(0, 1, None), pair(1, 2, None)],
        vec![pair(0, 1, None), pair(0, 2, None), pair(2, 1, None)],
        vec![pair(0, 1, None), pair(0, 2, None), pair(1, 3, None)],
    ] {
        inventory.reported_placement = Some(bad);
        let report = project(inventory.clone());
        assert!(report["pairs"].is_null());
        assert_eq!(report["rows"], view["rows"]);
    }
    let mut full = partial(vec![example(); 64]);
    full.reported_placement = Some(
        (0..64)
            .flat_map(|i| (i + 1..64).map(move |j| pair(i, j, None)))
            .collect(),
    );
    assert_eq!(project(full)["pairs"]["numa"], json!([0, 0, 2016]));
}

#[test]
fn separate_kernel_interfaces_exclude_identifiers_and_cannot_grant_admission() {
    let mut other = example();
    other.capabilities.graphics_interface = false;
    other.capabilities.kernel_driver = Some("private_device_name".into());
    other.capabilities.reported_vram_pool_bytes = None;
    other.capabilities.max_link_lanes = None;
    other.resources.current_link_transfers_per_second_million = Some(64000);
    assert_eq!(
        project(partial(vec![example(), other])),
        json!({
            "source": "linux_class_partial",
            "rows": [
                {"interface":"drm_accel", "driver":"amdgpu", "module_version":"6.0.1",
                 "graphics_ip_versions":[[12,0,1]], "max_link":[32000,16],
                 "reported_vram_bytes":1024, "snapshot":{"used_vram_bytes":0, "current_link":[2500,8]}},
                {"interface":"accel", "driver":null, "module_version":null,
                 "graphics_ip_versions":null, "max_link":null,
                 "reported_vram_bytes":null, "snapshot":{"used_vram_bytes":null, "current_link":null}}
            ]
        })
    );
}

#[cfg(target_os = "linux")]
#[test]
fn permission_summary_has_no_association_or_launch_fields() {
    use node_access::{NodePermissions, Permission};
    let sample = || NodePermissions {
        kfd: Some(Permission::Denied),
        render: Some(Permission::Mixed),
        accel: None,
    };
    let report = accelerator_inventory::with_permissions(partial(vec![example()]), sample());
    assert_eq!(
        report["node_permissions"],
        json!({
            "kfd":"denied","render":"mixed","accel":"not_observed"
        })
    );
    assert_eq!(report["rows"], project(partial(vec![example()]))["rows"]);
    assert!(
        accelerator_inventory::with_permissions(AcceleratorInventory::default(), sample())
            .is_null()
    );
}

#[test]
fn malformed_versions_and_conflicting_width_do_not_replace_valid_capabilities() {
    let mut device = example();
    let ips = device.capabilities.graphics_ip_versions.as_mut().unwrap();
    ips.push(ips[0]);
    device.resources.current_link_lanes = Some(32);
    let output = project(partial(vec![device]));
    let row = &output["rows"][0];
    assert!(row["graphics_ip_versions"].is_null());
    assert!(row["snapshot"]["current_link"].is_null());
    assert_eq!(row["max_link"], json!([32000, 16]));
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
