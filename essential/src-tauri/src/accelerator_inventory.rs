//! Local presentation only. Never join these rows to sysinfo or a runtime by position.
use autoference_core::hardware::accelerator::{
    AcceleratorInventory, AcceleratorSource, ReportedPlacementRelation,
};
use serde_json::{json, Value};

#[cfg(target_os = "linux")]
pub(crate) fn with_permissions(
    inventory: AcceleratorInventory,
    permissions: autoference_core::hardware::accelerator::node_access::NodePermissions,
) -> Value {
    use autoference_core::hardware::accelerator::node_access::Permission;
    let status = |value| match value {
        Some(Permission::ReadWrite) => "read_write",
        Some(Permission::Denied) => "denied",
        Some(Permission::Missing) => "missing",
        Some(Permission::Unknown) => "unknown",
        Some(Permission::Mixed) => "mixed",
        None => "not_observed",
    };
    let mut report = project(inventory);
    if report.is_object() {
        report["node_permissions"] = json!({
            "kfd":status(permissions.kfd), "render":status(permissions.render),
            "accel":status(permissions.accel)
        });
    }
    report
}

fn link(rate: Option<u32>, lanes: Option<u8>) -> Option<(u32, u8)> {
    rate.zip(lanes)
        .filter(|&(r, n)| (1..=256_000).contains(&r) && (1..=64).contains(&n))
}

// Only counts leave the native worker. Never expose a group ID or row index.
fn pair_counts(n: usize, relations: &[ReportedPlacementRelation]) -> Option<Value> {
    if !(2..=64).contains(&n) || relations.len() != n * (n - 1) / 2 {
        return None;
    }
    let order = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j)));
    let mut totals = [[0usize; 3]; 3];
    for (expected, pair) in order.zip(relations) {
        if expected != (pair.first_index, pair.second_index) {
            return None;
        }
        let facts = [
            pair.same_reported_numa_node,
            pair.same_reported_pci_root,
            pair.same_reported_iommu_group,
        ];
        for (counts, fact) in totals.iter_mut().zip(facts) {
            counts[match fact {
                Some(true) => 0,
                Some(false) => 1,
                None => 2,
            }] += 1;
        }
    }
    Some(json!({"numa":totals[0], "pci":totals[1], "iommu":totals[2]}))
}

pub(crate) fn project(inventory: AcceleratorInventory) -> Value {
    let (AcceleratorSource::LinuxClassPartial, Some(devices)) =
        (inventory.source, inventory.devices)
    else {
        return Value::Null;
    };
    if devices.len() > 64 {
        return Value::Null;
    }
    let mut rows = Vec::with_capacity(devices.len());
    for device in devices {
        let cap = device.capabilities;
        let interface = match (cap.graphics_interface, cap.compute_interface) {
            (true, true) => "drm_accel",
            (true, false) => "drm",
            (false, true) => "accel",
            _ => return Value::Null,
        };
        let driver = cap.kernel_driver.as_deref().filter(|name| {
            matches!(
                *name,
                "amdgpu"
                    | "radeon"
                    | "nvidia"
                    | "nouveau"
                    | "i915"
                    | "xe"
                    | "intel_vpu"
                    | "ivpu"
                    | "amdxdna"
                    | "qaic"
                    | "panfrost"
                    | "panthor"
                    | "msm"
                    | "virtio_gpu"
                    | "asahi"
            )
        });
        let version = driver.and(cap.kernel_module_version).map(|v| {
            let mut label = v.major.to_string();
            if let Some(minor) = v.minor {
                label.push_str(&format!(".{minor}"));
                if let Some(patch) = v.patch {
                    label.push_str(&format!(".{patch}"));
                }
            }
            label
        });
        let gc = cap
            .graphics_ip_versions
            .filter(|ips| {
                driver == Some("amdgpu")
                    && (1..=8).contains(&ips.len())
                    && ips.iter().all(|ip| ip.major > 0)
                    && ips.windows(2).all(|pair| pair[0] < pair[1])
            })
            .map(|ips| {
                ips.into_iter()
                    .map(|v| [v.major, v.minor, v.revision])
                    .collect::<Vec<_>>()
            });
        let maximum = link(
            cap.max_link_transfers_per_second_million,
            cap.max_link_lanes,
        );
        let current = link(
            device.resources.current_link_transfers_per_second_million,
            device.resources.current_link_lanes,
        )
        .filter(|&(r, n)| {
            cap.max_link_transfers_per_second_million
                .is_none_or(|m| r <= m)
                && cap.max_link_lanes.is_none_or(|m| n <= m)
        });
        let total = cap
            .reported_vram_pool_bytes
            .filter(|&n| n > 0 && n < 1 << 53);
        let used = device
            .resources
            .reported_vram_used_bytes
            .filter(|&n| total.is_some_and(|t| n <= t));
        let mut row = json!({
            "interface": interface,
            "driver": driver,
            "module_version": version,
            "graphics_ip_versions": gc,
            "max_link": maximum,
            "reported_vram_bytes": total,
            "snapshot": {"used_vram_bytes": used, "current_link": current}
        });
        if let Some(inputs) = cap.sensor_interfaces {
            // The collector reads at most 16 hwmon directories of 256 entries each.
            if inputs
                .temperature
                .saturating_add(inputs.power)
                .saturating_add(inputs.energy)
                <= 4096
            {
                row["sensor_inputs"] = json!([inputs.temperature, inputs.power, inputs.energy]);
            }
        }
        rows.push(row);
    }
    let mut report = json!({"source": "linux_class_partial", "rows": rows});
    if let Some(counts) = inventory
        .reported_placement
        .as_deref()
        .and_then(|pairs| pair_counts(rows.len(), pairs))
    {
        report["pairs"] = counts;
    }
    report
}
