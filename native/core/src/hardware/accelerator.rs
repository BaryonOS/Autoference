//! Local accelerator observations, separated from transient resource samples.
//! No backend support, physical device identity, admission or placement is inferred.
use super::component_io::{GraphicsIpVersion, NumericVersion, SensorInterfaces};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AcceleratorSource {
    #[default]
    Unavailable,
    LinuxClassPartial,
}

/// Reported device/interface classes, not unique serial numbers or verified hardware identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct AcceleratorCapabilities {
    pub graphics_interface: bool,
    pub compute_interface: bool,
    pub pci_vendor: Option<u16>,
    pub pci_product: Option<u16>,
    pub pci_class: Option<u32>,
    /// PCI silicon revision code, not firmware version.
    pub pci_revision: Option<u8>,
    pub kernel_driver: Option<String>,
    pub kernel_module_version: Option<NumericVersion>,
    /// Reported AMD GC IP version classes, not active unit count or backend support.
    pub graphics_ip_versions: Option<Vec<GraphicsIpVersion>>,
    pub sensor_interfaces: Option<SensorInterfaces>,
    /// Driver-reported VRAM pool, not evidence that memory is physically dedicated.
    pub reported_vram_pool_bytes: Option<u64>,
    /// Visible VRAM and GTT are reported accounting pools, not additive capacity.
    pub reported_visible_vram_pool_bytes: Option<u64>,
    pub reported_gtt_pool_bytes: Option<u64>,
    pub max_link_transfers_per_second_million: Option<u32>,
    pub max_link_lanes: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceleratorResources {
    pub reported_vram_used_bytes: Option<u64>,
    pub reported_visible_vram_used_bytes: Option<u64>,
    pub reported_gtt_used_bytes: Option<u64>,
    pub current_link_transfers_per_second_million: Option<u32>,
    pub current_link_lanes: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceleratorObservation {
    pub capabilities: AcceleratorCapabilities,
    pub resources: AcceleratorResources,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceleratorInventory {
    pub source: AcceleratorSource,
    /// None means unavailable; an empty observed list is not proof of absent hardware.
    pub devices: Option<Vec<AcceleratorObservation>>,
}

impl AcceleratorInventory {
    /// Local capability observations only. Not a scientific identity or export payload.
    pub fn capability_observations(&self) -> Option<Vec<AcceleratorCapabilities>> {
        let mut rows: Vec<_> = self.devices.as_ref()?.iter()
            .map(|row| row.capabilities.clone()).collect();
        rows.sort();
        Some(rows)
    }
}

/// Explicit read-only inspection; no runtime library loading, device opening or command execution.
pub fn inspect() -> AcceleratorInventory {
    #[cfg(target_os = "linux")]
    {
        linux::inspect().unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        AcceleratorInventory::default()
    }
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    use super::*;
    use std::{collections::BTreeMap, path::PathBuf};

    // Local, temporary kernel object keys are discarded by projection. Never persist them.
    struct RawNode {
        key: PathBuf,
        row: AcceleratorObservation,
    }

    fn agree<T: PartialEq>(left: Option<T>, right: Option<T>) -> Option<T> {
        if left == right { left } else { None }
    }

    fn normalize(nodes: Vec<RawNode>) -> Option<AcceleratorInventory> {
        let mut distinct: BTreeMap<PathBuf, AcceleratorObservation> = BTreeMap::new();
        for RawNode { key, mut row } in nodes {
            let graphics = row.capabilities.graphics_interface;
            let compute = row.capabilities.compute_interface;
            row.capabilities.graphics_interface = false;
            row.capabilities.compute_interface = false;
            if let Some(previous) = distinct.get_mut(&key) {
                let mut static_facts = previous.capabilities.clone();
                static_facts.graphics_interface = false;
                static_facts.compute_interface = false;
                // Conflicting static facts cannot be safely reconciled from node aliases.
                if static_facts != row.capabilities {
                    return None;
                }
                previous.capabilities.graphics_interface |= graphics;
                previous.capabilities.compute_interface |= compute;
                previous.resources.reported_vram_used_bytes = agree(
                    previous.resources.reported_vram_used_bytes, row.resources.reported_vram_used_bytes);
                previous.resources.reported_visible_vram_used_bytes = agree(
                    previous.resources.reported_visible_vram_used_bytes, row.resources.reported_visible_vram_used_bytes);
                previous.resources.reported_gtt_used_bytes = agree(
                    previous.resources.reported_gtt_used_bytes, row.resources.reported_gtt_used_bytes);
                previous.resources.current_link_transfers_per_second_million = agree(
                    previous.resources.current_link_transfers_per_second_million,
                    row.resources.current_link_transfers_per_second_million);
                previous.resources.current_link_lanes = agree(
                    previous.resources.current_link_lanes, row.resources.current_link_lanes);
            } else {
                row.capabilities.graphics_interface = graphics;
                row.capabilities.compute_interface = compute;
                distinct.insert(key, row);
            }
        }
        let mut devices: Vec<_> = distinct.into_values().collect();
        devices.sort_by(|a, b| a.capabilities.cmp(&b.capabilities));
        Some(AcceleratorInventory {
            source: AcceleratorSource::LinuxClassPartial,
            devices: Some(devices),
        })
    }

    fn link_rate(value: &str) -> Option<u32> {
        let value = value.trim();
        let value = value.strip_suffix(" GT/s PCIe").or_else(|| value.strip_suffix(" GT/s"))?;
        let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
        if (value.contains('.') && fraction.is_empty()) || fraction.len() > 3 || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let whole = whole.parse::<u32>().ok()?.checked_mul(1000)?;
        let fraction = if fraction.is_empty() { 0 } else {
            fraction.parse::<u32>().ok()?.checked_mul(10_u32.pow(3 - fraction.len() as u32))?
        };
        let rate = whole.checked_add(fraction)?;
        (rate > 0 && rate <= 256_000).then_some(rate)
    }

    fn link_lanes(value: &str) -> Option<u8> {
        let lanes = value.trim().parse::<u8>().ok()?;
        (lanes > 0 && lanes <= 64).then_some(lanes)
    }

    fn pci_hex(value: &str, max: u32) -> Option<u32> {
        let value = value.trim().strip_prefix("0x")?;
        if value.is_empty() || value.len() > 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let number = u32::from_str_radix(value, 16).ok()?;
        (number <= max).then_some(number)
    }

    fn node_name(name: &str, graphics: bool) -> bool {
        let suffix = if graphics {
            name.strip_prefix("card").or_else(|| name.strip_prefix("renderD"))
        } else {
            name.strip_prefix("accel")
        };
        suffix.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
            && s.parse::<u16>().is_ok())
    }

    #[cfg(target_os = "linux")]
    mod sysfs {
        use super::*;
        use std::{fs, io::ErrorKind, path::Path};
        use crate::hardware::component_io::{attribute, graphics_ip, sensor_interfaces, version};

        const MAX_CLASS_ENTRIES: usize = 256;
        const MAX_NODES: usize = 64;
        fn driver(path: &Path) -> Option<String> {
            let link = fs::read_link(path.join("driver")).ok()?;
            let label = link.file_name()?.to_str()?;
            if label.is_empty() || label.len() > 64 ||
                !label.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
                return None;
            }
            Some(label.to_owned())
        }

        fn read_node(path: &Path, graphics: bool) -> Option<RawNode> {
            // Fixed class paths only; no caller-supplied path, no serial/device UUID access.
            let key = fs::canonicalize(path.join("device")).ok()?;
            if !key.starts_with("/sys/devices") {
                return None;
            }
            let attr = |name| attribute(&key, name);
            let is_pci = fs::read_link(key.join("subsystem")).ok()
                .and_then(|link| link.file_name().map(|name| name == "pci")).unwrap_or(false);
            let pci_attr = |name| if is_pci { attr(name) } else { None };
            let total = attr("mem_info_vram_total").and_then(|v| v.trim().parse::<u64>().ok())
                .filter(|n| *n > 0);
            let used = attr("mem_info_vram_used").and_then(|v| v.trim().parse::<u64>().ok())
                .filter(|n| total.is_some_and(|t| *n <= t));
            let kernel_driver = driver(&key);
            let amdgpu = kernel_driver.as_deref() == Some("amdgpu");
            let amd_number = |name| if amdgpu { attr(name).and_then(|v| v.trim().parse::<u64>().ok()) } else { None };
            let visible = amd_number("mem_info_vis_vram_total").filter(|n| *n > 0 && total.is_some_and(|t| *n <= t));
            let gtt = amd_number("mem_info_gtt_total").filter(|n| *n > 0);
            let capabilities = AcceleratorCapabilities {
                graphics_interface: graphics,
                compute_interface: !graphics,
                pci_vendor: pci_attr("vendor").and_then(|v| pci_hex(&v, 0xffff)).map(|n| n as u16),
                pci_product: pci_attr("device").and_then(|v| pci_hex(&v, 0xffff)).map(|n| n as u16),
                pci_class: pci_attr("class").and_then(|v| pci_hex(&v, 0xffffff)),
                pci_revision: pci_attr("revision").and_then(|v| pci_hex(&v, 0xff)).map(|n| n as u8),
                kernel_module_version: attr("driver/module/version").as_deref().and_then(version),
                graphics_ip_versions: if amdgpu { graphics_ip(&key) } else { None },
                sensor_interfaces: sensor_interfaces(&key),
                kernel_driver,
                reported_vram_pool_bytes: total,
                reported_visible_vram_pool_bytes: visible,
                reported_gtt_pool_bytes: gtt,
                max_link_transfers_per_second_million: pci_attr("max_link_speed").and_then(|v| link_rate(&v)),
                max_link_lanes: pci_attr("max_link_width").and_then(|v| link_lanes(&v)),
            };
            let resources = AcceleratorResources {
                reported_vram_used_bytes: used,
                reported_visible_vram_used_bytes: amd_number("mem_info_vis_vram_used").filter(|n| visible.is_some_and(|t| *n <= t)),
                reported_gtt_used_bytes: amd_number("mem_info_gtt_used").filter(|n| gtt.is_some_and(|t| *n <= t)),
                current_link_transfers_per_second_million: pci_attr("current_link_speed").and_then(|v| link_rate(&v)),
                current_link_lanes: pci_attr("current_link_width").and_then(|v| link_lanes(&v)),
            };
            if fs::canonicalize(path.join("device")).ok()? != key {
                return None;
            }
            Some(RawNode { key, row: AcceleratorObservation { capabilities, resources } })
        }

        fn class_nodes(path: &str, graphics: bool, nodes: &mut Vec<RawNode>) -> Option<bool> {
            let entries = match fs::read_dir(path) {
                Ok(entries) => entries,
                Err(error) if error.kind() == ErrorKind::NotFound => return Some(false),
                Err(_) => return None,
            };
            for (index, entry) in entries.enumerate() {
                if index >= MAX_CLASS_ENTRIES {
                    return None;
                }
                let entry = entry.ok()?;
                if !entry.file_name().to_str().is_some_and(|name| node_name(name, graphics)) {
                    continue;
                }
                if nodes.len() >= MAX_NODES {
                    return None;
                }
                nodes.push(read_node(&entry.path(), graphics)?);
            }
            Some(true)
        }

        pub(super) fn inspect() -> Option<AcceleratorInventory> {
            let mut nodes = Vec::new();
            let graphics = class_nodes("/sys/class/drm", true, &mut nodes)?;
            let compute = class_nodes("/sys/class/accel", false, &mut nodes)?;
            if !graphics && !compute {
                return None;
            }
            normalize(nodes)
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn inspect() -> Option<AcceleratorInventory> {
        sysfs::inspect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn node(key: &str, graphics: bool, used: Option<u64>) -> RawNode {
            RawNode {
                key: key.into(),
                row: AcceleratorObservation {
                    capabilities: AcceleratorCapabilities {
                        graphics_interface: graphics,
                        compute_interface: !graphics,
                        pci_vendor: Some(0x1002),
                        pci_product: Some(0x1234),
                        reported_vram_pool_bytes: Some(16_384),
                        ..Default::default()
                    },
                    resources: AcceleratorResources {
                        reported_vram_used_bytes: used,
                        ..Default::default()
                    },
                },
            }
        }

        #[test]
        fn aliases_deduplicate_but_distinct_equal_devices_do_not() {
            let report = normalize(vec![node("a", true, Some(1)), node("a", false, Some(1)),
                node("b", true, Some(1))]).unwrap();
            let devices = report.devices.unwrap();
            assert_eq!(devices.len(), 2);
            assert!(devices.iter().any(|d| d.capabilities.graphics_interface && d.capabilities.compute_interface));
        }

        #[test]
        fn changing_or_missing_resource_observations_do_not_change_capabilities() {
            let a = normalize(vec![node("a", true, Some(1))]).unwrap();
            let b = normalize(vec![node("a", true, None)]).unwrap();
            assert_eq!(a.capability_observations(), b.capability_observations());
            assert_ne!(a, b);
            let c = normalize(vec![node("a", true, Some(1)), node("a", true, Some(2))]).unwrap();
            assert_eq!(c.devices.unwrap()[0].resources.reported_vram_used_bytes, None);
        }

        #[test]
        fn separate_pool_use_changes_never_change_reported_pool_capabilities() {
            let mut first = node("a", true, Some(1));
            first.row.capabilities.reported_gtt_pool_bytes = Some(4096);
            first.row.capabilities.reported_visible_vram_pool_bytes = Some(1024);
            first.row.resources.reported_gtt_used_bytes = Some(100);
            first.row.resources.reported_visible_vram_used_bytes = Some(10);
            let mut second = node("a", true, Some(1));
            second.row.capabilities = first.row.capabilities.clone();
            second.row.resources.reported_gtt_used_bytes = Some(200);
            let mut third = node("a", true, Some(1));
            third.row.capabilities = first.row.capabilities.clone();
            assert_eq!(normalize(vec![third]).unwrap().capability_observations(),
                normalize(vec![first, second]).unwrap().capability_observations());
        }

        #[test]
        fn missing_memory_is_not_dedicated_or_zero_and_no_backend_is_inferred() {
            let mut item = node("local-only", true, None);
            item.row.capabilities.reported_vram_pool_bytes = None;
            let report = normalize(vec![item]).unwrap();
            let caps = report.capability_observations().unwrap();
            assert_eq!(caps[0].reported_vram_pool_bytes, None);
            assert_eq!(caps[0].kernel_driver, None);
            assert!(!format!("{report:?}").contains("local-only"));
            assert_eq!(AcceleratorInventory::default().capability_observations(), None);
            assert_eq!(normalize(vec![]).unwrap().capability_observations(), Some(vec![]));
        }

        #[test]
        fn contradictory_static_aliases_are_unavailable() {
            let mut second = node("a", true, None);
            second.row.capabilities.pci_product = Some(0x5678);
            assert!(normalize(vec![node("a", true, None), second]).is_none());
        }

        #[test]
        fn fixed_attribute_parsers_are_bounded_and_do_not_guess() {
            assert_eq!(link_rate("2.5 GT/s PCIe"), Some(2500));
            assert_eq!(link_rate("16.0 GT/s"), Some(16_000));
            assert_eq!(link_rate("Unknown"), None);
            assert_eq!(link_rate("1.2345 GT/s"), None);
            assert_eq!(link_rate("1. GT/s"), None);
            assert_eq!(link_rate("999999999 GT/s"), None);
            assert_eq!(link_lanes("16"), Some(16));
            assert_eq!(link_lanes("0"), None);
            assert_eq!(pci_hex("0x1002", 0xffff), Some(0x1002));
            assert_eq!(pci_hex("0x123456", 0xffff), None);
            assert!(node_name("renderD128", true));
            assert!(node_name("accel0", false));
            assert!(!node_name("card0-HDMI-A-1", true));
            assert!(!node_name("card999999", true));
        }
    }
}
