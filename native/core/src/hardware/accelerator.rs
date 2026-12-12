//! Local accelerator observations, separated from transient resource samples.
//! No backend support, physical device identity, admission or peer access is inferred.
use super::component_io::{GraphicsIpVersion, NumericVersion, SensorInterfaces};

#[cfg(target_os = "linux")]
pub mod node_access;
#[cfg(target_os = "linux")]
pub use linux::inspect_with_permissions;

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

/// Pairwise relations among rows of one local inventory snapshot only. These
/// are kernel-reported placement hints, not peer-memory access, isolation,
/// bandwidth, compatible backends, or permission to schedule work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportedPlacementRelation {
    pub first_index: usize,
    pub second_index: usize,
    pub same_reported_numa_node: Option<bool>,
    pub same_reported_pci_root: Option<bool>,
    pub same_reported_iommu_group: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceleratorInventory {
    pub source: AcceleratorSource,
    /// None means unavailable; an empty observed list is not proof of absent hardware.
    pub devices: Option<Vec<AcceleratorObservation>>,
    /// Local snapshot indices, never stable identifiers or scientific identity.
    /// None means unavailable; Some(empty) means fewer than two observed rows.
    pub reported_placement: Option<Vec<ReportedPlacementRelation>>,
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
    use std::{collections::BTreeMap, path::{Path, PathBuf}};

    // Local, temporary kernel object keys and group labels are discarded by
    // projection. Neither the labels nor their hashes are persisted/exported.
    #[derive(Clone, Default)]
    struct PlacementFacts {
        numa: Option<u32>,
        pci_root: Option<(u16, u8)>,
        iommu: Option<u32>,
    }

    struct RawNode {
        key: PathBuf,
        row: AcceleratorObservation,
        placement: PlacementFacts,
    }

    const MAX_NODES: usize = 64;

    // These are temporary kernel paths, used only inside one inspection.
    // They never become a returned device identifier or scientific key.
    #[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
    struct ClassMember {
        entry: PathBuf,
        key: PathBuf,
        graphics: bool,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct ClassMembership {
        graphics_present: bool,
        compute_present: bool,
        members: Vec<ClassMember>,
    }

    impl ClassMembership {
        fn new(graphics_present: bool, compute_present: bool, mut members: Vec<ClassMember>) -> Option<Self> {
            if !graphics_present && !compute_present || members.len() > MAX_NODES {
                return None;
            }
            if members.iter().any(|m| if m.graphics { !graphics_present } else { !compute_present }) {
                return None;
            }
            members.sort_unstable();
            if members.windows(2).any(|p| p[0].entry == p[1].entry) {
                return None;
            }
            Some(Self { graphics_present, compute_present, members })
        }
    }

    // Reject observed class membership changes instead of silently publishing
    // partial rows. This is bounded readback, not an atomic hotplug snapshot:
    // a remove/re-add cycle between observations may remain undetectable.
    fn inspect_consistent(
        mut membership: impl FnMut() -> Option<ClassMembership>,
        mut read: impl FnMut(&ClassMember) -> Option<RawNode>,
    ) -> Option<AcceleratorInventory> {
        let before = membership()?;
        let mut nodes = Vec::with_capacity(before.members.len());
        for member in &before.members {
            let node = read(member)?;
            if node.key.as_path() != member.key.as_path() ||
                node.row.capabilities.graphics_interface != member.graphics ||
                node.row.capabilities.compute_interface == member.graphics {
                return None;
            }
            nodes.push(node);
        }
        if membership()? != before {
            return None;
        }
        normalize(nodes)
    }

    fn same<T: Eq>(left: &Option<T>, right: &Option<T>) -> Option<bool> {
        Some(left.as_ref()? == right.as_ref()?)
    }

    fn group_number(value: &str) -> Option<u32> {
        let v = value.trim();
        if v.is_empty() || v.len() > 10 || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        v.parse::<u32>().ok().filter(|n| *n <= i32::MAX as u32)
    }

    // Only the canonical sysfs root component, not a guessed PCI bus or
    // physical root-complex identity. Unrecognized or ambiguous layouts abstain.
    fn pci_root(key: &Path) -> Option<(u16, u8)> {
        let mut roots = key.strip_prefix("/sys/devices").ok()?.components().filter_map(|c| {
            let name = c.as_os_str().to_str()?.strip_prefix("pci")?;
            let (domain, bus) = name.split_once(':')?;
            if domain.len() != 4 || bus.len() != 2 ||
                !domain.bytes().chain(bus.bytes()).all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some((u16::from_str_radix(domain, 16).ok()?, u8::from_str_radix(bus, 16).ok()?))
        });
        let root = roots.next()?;
        roots.next().is_none().then_some(root)
    }

    fn agree<T: PartialEq>(left: Option<T>, right: Option<T>) -> Option<T> {
        if left == right { left } else { None }
    }

    fn normalize(nodes: Vec<RawNode>) -> Option<AcceleratorInventory> {
        let mut distinct: BTreeMap<PathBuf, (AcceleratorObservation, PlacementFacts)> = BTreeMap::new();
        for RawNode { key, mut row, placement } in nodes {
            let graphics = row.capabilities.graphics_interface;
            let compute = row.capabilities.compute_interface;
            row.capabilities.graphics_interface = false;
            row.capabilities.compute_interface = false;
            if let Some((previous, previous_placement)) = distinct.get_mut(&key) {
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
                previous_placement.numa = agree(previous_placement.numa, placement.numa);
                previous_placement.pci_root = agree(previous_placement.pci_root, placement.pci_root);
                previous_placement.iommu = agree(previous_placement.iommu, placement.iommu);
            } else {
                row.capabilities.graphics_interface = graphics;
                row.capabilities.compute_interface = compute;
                distinct.insert(key, (row, placement));
            }
        }
        let mut rows: Vec<_> = distinct.into_values().collect();
        rows.sort_by(|a, b| a.0.capabilities.cmp(&b.0.capabilities));
        let mut relations = Vec::new();
        // Enumeration is bounded by the existing 64-node sysfs budget.
        // Indices refer to this returned order only; equal capability rows
        // need not have the same ordering on subsequent inspections.
        for (first_index, (_, a)) in rows.iter().enumerate() {
            for (second_index, (_, b)) in rows.iter().enumerate().skip(first_index + 1) {
                relations.push(ReportedPlacementRelation {
                    first_index, second_index,
                    same_reported_numa_node: same(&a.numa, &b.numa),
                    same_reported_pci_root: same(&a.pci_root, &b.pci_root),
                    same_reported_iommu_group: same(&a.iommu, &b.iommu),
                });
            }
        }
        Some(AcceleratorInventory {
            source: AcceleratorSource::LinuxClassPartial,
            devices: Some(rows.into_iter().map(|(row, _)| row).collect()),
            reported_placement: Some(relations),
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
        use super::super::node_access::{self, NodePermissions};
        use std::{fs, io::ErrorKind, path::Path};
        use crate::hardware::component_io::{attribute, graphics_ip, sensor_interfaces, version};

        const MAX_CLASS_ENTRIES: usize = 256;
        fn driver(path: &Path) -> Option<String> {
            let link = fs::read_link(path.join("driver")).ok()?;
            let label = link.file_name()?.to_str()?;
            if label.is_empty() || label.len() > 64 ||
                !label.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
                return None;
            }
            Some(label.to_owned())
        }

        fn iommu_group(key: &Path) -> Option<u32> {
            let group = fs::canonicalize(key.join("iommu_group")).ok()?;
            let relative = group.strip_prefix("/sys/kernel/iommu_groups").ok()?;
            let mut parts = relative.components();
            let label = parts.next()?.as_os_str().to_str()?;
            if parts.next().is_some() { return None; }
            group_number(label)
        }

        fn device_key(path: &Path) -> Option<PathBuf> {
            let key = fs::canonicalize(path.join("device")).ok()?;
            key.starts_with("/sys/devices").then_some(key)
        }

        fn read_node(member: &ClassMember) -> Option<RawNode> {
            // Fixed class paths only; no caller-supplied path, no serial/device UUID access.
            let path = &member.entry;
            let graphics = member.graphics;
            let key = device_key(path)?;
            if key != member.key {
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
            let placement = PlacementFacts {
                numa: pci_attr("numa_node").as_deref().and_then(group_number),
                pci_root: if is_pci { pci_root(&key) } else { None },
                iommu: iommu_group(&key),
            };
            if device_key(path)? != key {
                return None;
            }
            Some(RawNode { key, row: AcceleratorObservation { capabilities, resources }, placement })
        }

        fn class_nodes(path: &str, graphics: bool, members: &mut Vec<ClassMember>) -> Option<bool> {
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
                if members.len() >= MAX_NODES {
                    return None;
                }
                let entry = entry.path();
                let key = device_key(&entry)?;
                members.push(ClassMember { entry, key, graphics });
            }
            Some(true)
        }

        fn membership() -> Option<ClassMembership> {
            let mut members = Vec::new();
            let graphics = class_nodes("/sys/class/drm", true, &mut members)?;
            let compute = class_nodes("/sys/class/accel", false, &mut members)?;
            ClassMembership::new(graphics, compute, members)
        }

        pub(super) fn inspect() -> Option<AcceleratorInventory> {
            inspect_consistent(membership, read_node)
        }

        /// Aggregate permission metadata during the same membership readback.
        pub fn inspect_with_permissions() -> Option<(AcceleratorInventory, NodePermissions)> {
            let mut permissions = NodePermissions::default();
            let inventory = inspect_consistent(membership, |member| {
                let row = read_node(member)?;
                permissions.observe(&member.entry);
                Some(row)
            })?;
            permissions.kfd = node_access::kfd();
            Some((inventory, permissions))
        }
    }

    #[cfg(target_os = "linux")]
    pub use sysfs::inspect_with_permissions;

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
                placement: PlacementFacts::default(),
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

        fn member(entry: &str, key: &str, graphics: bool) -> ClassMember {
            ClassMember { entry: entry.into(), key: key.into(), graphics }
        }

        fn membership_fixture(
            graphics: bool, compute: bool, members: Vec<ClassMember>,
        ) -> ClassMembership {
            ClassMembership::new(graphics, compute, members).unwrap()
        }

        fn inspect_fixture(
            before: ClassMembership, after: ClassMembership,
        ) -> Option<AcceleratorInventory> {
            let mut snapshots = [before, after].into_iter();
            inspect_consistent(
                || snapshots.next(),
                |member| Some(node(member.key.to_str().unwrap(), member.graphics, Some(1))),
            )
        }

        #[test]
        fn coherent_membership_is_order_independent_and_preserves_aliases() {
            let a = member("card0", "gpu", true);
            let b = member("renderD128", "gpu", true);
            let before = membership_fixture(true, false, vec![a.clone(), b.clone()]);
            let after = membership_fixture(true, false, vec![b, a]);
            let report = inspect_fixture(before, after).unwrap();
            assert_eq!(report.devices.unwrap().len(), 1);
        }

        #[test]
        fn observed_add_remove_and_retarget_refuse_entire_inventory() {
            let a = member("card0", "gpu-a", true);
            let b = member("card1", "gpu-b", true);
            let before = membership_fixture(true, false, vec![a.clone()]);
            for after in [
                membership_fixture(true, false, vec![]),
                membership_fixture(true, false, vec![a.clone(), b]),
                membership_fixture(true, false, vec![member("card0", "gpu-b", true)]),
                membership_fixture(true, true, vec![a.clone()]),
            ] {
                assert!(inspect_fixture(before.clone(), after).is_none());
            }
        }

        #[test]
        fn missing_probe_or_wrong_device_refuses_even_unchanged_membership() {
            let membership = membership_fixture(true, false, vec![member("card0", "gpu-a", true)]);
            assert!(inspect_consistent(|| Some(membership.clone()), |_| None).is_none());
            assert!(inspect_consistent(
                || Some(membership.clone()),
                |_| Some(node("gpu-b", true, Some(1))),
            ).is_none());
            assert!(inspect_consistent(
                || Some(membership.clone()),
                |_| Some(node("gpu-a", false, Some(1))),
            ).is_none());
            let mut observations = [Some(membership), None].into_iter();
            assert!(inspect_consistent(
                || observations.next().flatten(),
                |_| Some(node("gpu-a", true, Some(1))),
            ).is_none());
        }

        #[test]
        fn membership_bounds_and_absence_are_explicit() {
            assert!(ClassMembership::new(false, false, vec![]).is_none());
            assert!(ClassMembership::new(false, true, vec![member("card0", "gpu", true)]).is_none());
            let a = member("card0", "gpu", true);
            assert!(ClassMembership::new(true, false, vec![a.clone(), a]).is_none());
            assert!(ClassMembership::new(true, false, (0..=MAX_NODES)
                .map(|n| member(&format!("card{n}"), "gpu", true)).collect()).is_none());
            let empty = membership_fixture(true, false, vec![]);
            let report = inspect_fixture(empty.clone(), empty).unwrap();
            assert_eq!(report.devices, Some(vec![]));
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
        fn placement_relations_are_snapshot_local_and_do_not_expose_group_labels() {
            let mut a = node("local-a", true, Some(1));
            let mut b = node("local-b", true, Some(2));
            let mut c = node("local-c", true, None);
            a.placement = PlacementFacts { numa: Some(12345), pci_root: Some((0, 0)), iommu: Some(98765) };
            b.placement = PlacementFacts { numa: Some(12345), pci_root: Some((0, 1)), iommu: Some(54321) };
            c.placement = PlacementFacts { numa: None, pci_root: Some((0, 1)), iommu: None };
            let report = normalize(vec![a, b, c]).unwrap();
            assert_eq!(report.reported_placement.as_ref().unwrap(), &[
                ReportedPlacementRelation { first_index: 0, second_index: 1,
                    same_reported_numa_node: Some(true), same_reported_pci_root: Some(false),
                    same_reported_iommu_group: Some(false) },
                ReportedPlacementRelation { first_index: 0, second_index: 2,
                    same_reported_numa_node: None, same_reported_pci_root: Some(false),
                    same_reported_iommu_group: None },
                ReportedPlacementRelation { first_index: 1, second_index: 2,
                    same_reported_numa_node: None, same_reported_pci_root: Some(true),
                    same_reported_iommu_group: None },
            ]);
            for label in ["local-a", "local-b", "local-c", "12345", "98765", "54321"] {
                assert!(!format!("{report:?}").contains(label));
            }
        }

        #[test]
        fn conflicting_alias_placement_abstains_without_changing_capabilities() {
            let mut a = node("a", true, Some(1));
            let mut alias = node("a", true, Some(2));
            let mut b = node("b", true, Some(1));
            a.placement = PlacementFacts { numa: Some(1), pci_root: Some((0, 0)), iommu: Some(2) };
            alias.placement = PlacementFacts { numa: Some(2), pci_root: Some((0, 0)), iommu: None };
            b.placement = PlacementFacts { numa: Some(1), pci_root: Some((0, 0)), iommu: Some(2) };
            let baseline = normalize(vec![node("a", true, None), node("b", true, None)]).unwrap();
            let report = normalize(vec![a, alias, b]).unwrap();
            assert_eq!(report.capability_observations(), baseline.capability_observations());
            assert_eq!(report.reported_placement.unwrap(), vec![ReportedPlacementRelation {
                first_index: 0, second_index: 1, same_reported_numa_node: None,
                same_reported_pci_root: Some(true), same_reported_iommu_group: None,
            }]);
            assert_eq!(AcceleratorInventory::default().reported_placement, None);
            assert_eq!(normalize(vec![]).unwrap().reported_placement, Some(vec![]));
        }

        #[test]
        fn placement_parsers_reject_unknown_and_ambiguous_values() {
            assert_eq!(group_number("42\n"), Some(42));
            for invalid in ["-1", "+1", "", "1 2", "2147483648", "42949672960"] {
                assert_eq!(group_number(invalid), None);
            }
            assert_eq!(pci_root(Path::new("/sys/devices/pci0000:ff/0000:ff:01.0")), Some((0, 255)));
            for invalid in ["/other/pci0000:00", "/sys/devices/virtual/card0",
                "/sys/devices/pci0000:gg/device", "/sys/devices/pci0000:00/pci0000:01/device"] {
                assert_eq!(pci_root(Path::new(invalid)), None);
            }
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
