//! Local presentation only. Never join these rows to sysinfo or a runtime by position.
use autoference_core::hardware::accelerator::{AcceleratorInventory, AcceleratorSource};
use serde_json::{json, Value};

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
        let total = cap
            .reported_vram_pool_bytes
            .filter(|&n| n > 0 && n < 1 << 53);
        let used = device
            .resources
            .reported_vram_used_bytes
            .filter(|&n| total.is_some_and(|t| n <= t));
        rows.push(json!({
            "interface": interface,
            "driver": driver,
            "module_version": version,
            "reported_vram_bytes": total,
            "snapshot": {"used_vram_bytes": used}
        }));
    }
    json!({"source": "linux_class_partial", "rows": rows})
}
