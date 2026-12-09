//! Bounded local Linux component observations. No device I/O, settings, or admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct NumericVersion {
    pub major: u16,
    pub minor: Option<u16>,
    pub patch: Option<u16>,
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn version(value: &str) -> Option<NumericVersion> {
    let value = value.trim();
    if value.len() > 32 { return None; }
    let parts: Vec<_> = value.split('.').collect();
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|part|
        part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let parts: Vec<u16> = parts.iter().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    Some(NumericVersion { major: parts[0], minor: parts.get(1).copied(), patch: parts.get(2).copied() })
}

/// A reported graphics/compute IP revision, not a marketing architecture or verified runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct GraphicsIpVersion {
    pub major: u8,
    pub minor: u8,
    pub revision: u8,
}

/// Sensor interface names only. Counts are not measurements, sensor accuracy,
/// permissions, availability under load, or authority to change power settings.
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct SensorInterfaces {
    pub temperature: usize,
    pub power: usize,
    pub energy: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum BlockObjectKind {
    VirtualKernelObject,
    DeviceKernelObject,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ReportedBus {
    Nvme,
    Scsi,
    Mmc,
    Virtio,
    Usb,
    Ata,
    Xen,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct BlockDeviceObservation {
    pub kind: BlockObjectKind,
    pub reported_bus: Option<ReportedBus>,
    pub capacity_bytes: Option<u64>,
    pub logical_block_bytes: Option<u64>,
    pub physical_block_bytes: Option<u64>,
    pub max_hardware_transfer_bytes: Option<u64>,
    pub rotational_reported: Option<bool>,
    pub firmware_version_class: Option<NumericVersion>,
}

/// Top-level OS-visible block objects, including virtual/stacked objects.
/// Never sum their capacity as physical storage or infer free filesystem space.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BlockInventory {
    pub devices: Option<Vec<BlockDeviceObservation>>,
}

/// Reported immediate backing relations, only within the returned snapshot.
/// Indices refer to top-level rows, not stable identities or physical disks.
/// A partition or other target not in this inventory remains unresolved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlockBackingObservation {
    pub backing_indices: Vec<usize>,
    pub unresolved_targets: usize,
}

/// Local observation, not filesystem scope, verified storage placement,
/// physical capacity, scientific identity or an approved export projection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BlockTopology {
    pub devices: Option<Vec<BlockDeviceObservation>>,
    /// Aligned with devices. None for an unavailable per-device relation;
    /// Some(empty indices, zero unresolved) for an observed empty slave set.
    pub backing: Option<Vec<Option<BlockBackingObservation>>>,
}

pub fn inspect_block_topology() -> BlockTopology {
    #[cfg(target_os = "linux")]
    { linux::block_topology().unwrap_or_default() }
    #[cfg(not(target_os = "linux"))]
    { BlockTopology::default() }
}

pub fn inspect_block_devices() -> BlockInventory {
    #[cfg(target_os = "linux")]
    { BlockInventory { devices: linux::block_devices() } }
    #[cfg(not(target_os = "linux"))]
    { BlockInventory::default() }
}

#[cfg(any(target_os = "linux", test))]
fn sensor_counts<'a>(names: impl IntoIterator<Item = &'a str>) -> SensorInterfaces {
    use std::collections::BTreeSet;
    fn index(name: &str, prefix: &str, suffix: &str) -> Option<u16> {
        let n = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) { return None; }
        let n = n.parse::<u16>().ok()?;
        (n > 0).then_some(n)
    }
    let (mut temperature, mut power, mut energy) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for name in names {
        if let Some(n) = index(name, "temp", "_input") { temperature.insert(n); }
        if let Some(n) = index(name, "power", "_input").or_else(|| index(name, "power", "_average")) { power.insert(n); }
        if let Some(n) = index(name, "energy", "_input") { energy.insert(n); }
    }
    SensorInterfaces { temperature: temperature.len(), power: power.len(), energy: energy.len() }
}

#[cfg(any(target_os = "linux", test))]
fn block_observation(
    kind: BlockObjectKind,
    bus: Option<ReportedBus>,
    read: impl Fn(&str) -> Option<String>,
) -> BlockDeviceObservation {
    let number = |name| read(name).and_then(|v| v.trim().parse::<u64>().ok());
    let block_size = |name| number(name).filter(|n| *n >= 512 && n.is_power_of_two());
    let logical = block_size("queue/logical_block_size");
    let physical = block_size("queue/physical_block_size")
        .filter(|n| logical.is_none_or(|l| *n >= l && *n % l == 0));
    let firmware = match bus {
        Some(ReportedBus::Nvme) => read("device/firmware_rev"),
        Some(ReportedBus::Scsi) => read("device/rev"),
        _ => None,
    };
    BlockDeviceObservation {
        kind,
        reported_bus: bus,
        capacity_bytes: number("size").and_then(|v| v.checked_mul(512)),
        logical_block_bytes: logical,
        physical_block_bytes: physical,
        max_hardware_transfer_bytes: number("queue/max_hw_sectors_kb")
            .filter(|n| *n > 0).and_then(|v| v.checked_mul(1024)),
        rotational_reported: read("queue/rotational").and_then(|v| match v.trim() {
            "0" => Some(false), "1" => Some(true), _ => None,
        }),
        firmware_version_class: firmware.as_deref().and_then(version),
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::{attribute, graphics_ip, sensor_interfaces};

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{collections::BTreeSet, fs, io::{ErrorKind, Read}, path::{Path, PathBuf}};
    const MAX_ENTRIES: usize = 256;
    const MAX_ATTRIBUTE: usize = 128;

    pub(in crate::hardware) fn attribute(path: &Path, name: &str) -> Option<String> {
        let mut value = String::new();
        fs::File::open(path.join(name)).ok()?
            .take((MAX_ATTRIBUTE + 1) as u64).read_to_string(&mut value).ok()?;
        (value.len() <= MAX_ATTRIBUTE).then_some(value)
    }

    fn entries(path: &Path) -> Option<Vec<fs::DirEntry>> {
        let entries = fs::read_dir(path).ok()?;
        let mut found = Vec::new();
        for (i, entry) in entries.enumerate() {
            if i >= MAX_ENTRIES { return None; }
            found.push(entry.ok()?);
        }
        Some(found)
    }

    fn numeric_dirs(path: &Path, max: usize) -> Option<Vec<PathBuf>> {
        let mut dirs = Vec::new();
        for entry in entries(path)? {
            if !entry.file_name().to_str().is_some_and(|s| !s.is_empty()
                && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u16>().is_ok()) {
                continue;
            }
            if !entry.file_type().ok()?.is_dir() || dirs.len() >= max { return None; }
            dirs.push(entry.path());
        }
        dirs.sort();
        Some(dirs)
    }

    pub(in crate::hardware) fn graphics_ip(device: &Path) -> Option<Vec<GraphicsIpVersion>> {
        let root = device.join("ip_discovery/die");
        let dies = numeric_dirs(&root, 32)?;
        let mut versions = Vec::new();
        for die in &dies {
            let gc = match fs::canonicalize(die.join("GC")) {
                Ok(path) => path,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            if !gc.starts_with(die) { return None; }
            let instances = numeric_dirs(&gc, 32)?;
            if instances.is_empty() { return None; }
            for instance in &instances {
                let read = |name| attribute(instance, name)?.trim().parse::<u8>().ok();
                let observed = GraphicsIpVersion {
                    major: read("major")?, minor: read("minor")?, revision: read("revision")?,
                };
                if observed.major == 0 { return None; }
                versions.push(observed);
            }
            if numeric_dirs(&gc, 32)? != instances { return None; }
        }
        if numeric_dirs(&root, 32)? != dies || versions.is_empty() { return None; }
        versions.sort();
        versions.dedup();
        Some(versions)
    }

    // Class entry and canonical target are both retained only for this
    // inspection. Comparing the target set alone misses an entry swap.
    type Member = (PathBuf, PathBuf);

    fn members(
        root: &Path, accept: impl Fn(&fs::DirEntry) -> bool, permitted: &Path, max: usize,
    ) -> Option<Vec<Member>> {
        let mut result = Vec::new();
        let mut seen = BTreeSet::new();
        for entry in entries(root)? {
            if !accept(&entry) { continue; }
            let target = fs::canonicalize(entry.path()).ok()?;
            if !target.starts_with(permitted) || !seen.insert(target.clone()) || seen.len() > max {
                return None;
            }
            result.push((entry.path(), target));
        }
        result.sort();
        Some(result)
    }

    fn consistent<T>(
        mut membership: impl FnMut() -> Option<Vec<Member>>,
        mut read: impl FnMut(&Path, &Path) -> Option<T>,
    ) -> Option<Vec<T>> {
        let before = membership()?;
        let mut result = Vec::with_capacity(before.len());
        for (entry, target) in &before {
            result.push(read(entry, target)?);
        }
        if membership()? != before { return None; }
        Some(result)
    }

    fn names(path: &Path) -> Option<Vec<std::ffi::OsString>> {
        let mut names: Vec<_> = entries(path)?.into_iter().map(|entry| entry.file_name()).collect();
        names.sort();
        Some(names)
    }

    pub(in crate::hardware) fn sensor_interfaces(device: &Path) -> Option<SensorInterfaces> {
        let root = device.join("hwmon");
        let membership = || members(&root, |entry| {
            entry.file_name().to_str().is_some_and(|s| s.strip_prefix("hwmon")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                    && n.parse::<u16>().is_ok()))
        }, device, 16);
        let counts = consistent(membership, |entry, target| {
            if fs::canonicalize(entry).ok()?.as_path() != target { return None; }
            let before = names(target)?;
            let counts = sensor_counts(before.iter().filter_map(|s| s.to_str()));
            if names(target)? != before || fs::canonicalize(entry).ok()?.as_path() != target {
                return None;
            }
            Some(counts)
        })?;
        if counts.is_empty() { return None; }
        let mut result = SensorInterfaces::default();
        for count in counts {
            result.temperature += count.temperature;
            result.power += count.power;
            result.energy += count.energy;
        }
        Some(result)
    }

    fn block_members() -> Option<Vec<Member>> {
        members(Path::new("/sys/block"), |_| true, Path::new("/sys/devices"), 128)
    }

    fn bus(path: &Path) -> Option<ReportedBus> {
        use ReportedBus::*;
        let link = fs::read_link(path.join("device/subsystem")).ok()?;
        match link.file_name()?.to_str()? {
            "nvme" => Some(Nvme), "scsi" => Some(Scsi), "mmc" => Some(Mmc),
            "virtio" => Some(Virtio), "usb" => Some(Usb), "ata" => Some(Ata),
            "xen" => Some(Xen), _ => None,
        }
    }

    fn read_block(entry: &Path, path: &Path) -> Option<BlockDeviceObservation> {
        if fs::canonicalize(entry).ok()?.as_path() != path { return None; }
        let kind = if path.starts_with("/sys/devices/virtual") {
            BlockObjectKind::VirtualKernelObject
        } else { BlockObjectKind::DeviceKernelObject };
        let observation = block_observation(kind, bus(path), |name| attribute(path, name));
        if fs::canonicalize(entry).ok()?.as_path() != path { return None; }
        Some(observation)
    }

    pub(super) fn block_devices() -> Option<Vec<BlockDeviceObservation>> {
        let mut result = consistent(block_members, read_block)?;
        result.sort();
        Some(result)
    }

    fn backing_members(path: &Path) -> Option<Vec<Member>> {
        // Fixed kernel relation directory; never open backing block devices.
        members(&path.join("slaves"), |_| true, Path::new("/sys/devices"), 128)
    }

    type BlockRow = (PathBuf, BlockDeviceObservation, Option<Vec<Member>>);

    fn project_backing(mut rows: Vec<BlockRow>) -> Option<BlockTopology> {
        use std::collections::BTreeMap;
        // Match the existing capability ordering; equal rows have only
        // snapshot-local indices. Raw path/entry labels never leave here.
        rows.sort_by(|a, b| a.1.cmp(&b.1));
        let positions: BTreeMap<_, _> = rows.iter().enumerate()
            .map(|(index, (path, _, _))| (path.clone(), index)).collect();
        if positions.len() != rows.len() { return None; }
        let mut devices = Vec::with_capacity(rows.len());
        let mut backing = Vec::with_capacity(rows.len());
        for (index, (_, observation, relations)) in rows.into_iter().enumerate() {
            devices.push(observation);
            let projected = relations.and_then(|members| {
                let mut indices = BTreeSet::new();
                let mut unresolved_targets = 0;
                for (_, target) in members {
                    match positions.get(&target) {
                        Some(&target_index) if target_index == index => return None,
                        Some(&target_index) => {
                            if !indices.insert(target_index) { return None; }
                        }
                        None => unresolved_targets += 1,
                    }
                }
                Some(BlockBackingObservation {
                    backing_indices: indices.into_iter().collect(), unresolved_targets,
                })
            });
            backing.push(projected);
        }
        Some(BlockTopology { devices: Some(devices), backing: Some(backing) })
    }

    pub(super) fn block_topology() -> Option<BlockTopology> {
        let rows = consistent(block_members, |entry, path| {
            let before = backing_members(path);
            let observation = read_block(entry, path)?;
            if backing_members(path) != before { return None; }
            Some((path.to_owned(), observation, before))
        })?;
        // A relation may change while a different block row is being read.
        // Recheck all relation membership and top-level associations before
        // projection. Missing both times stays unavailable, not empty.
        let membership = block_members()?;
        if membership.len() != rows.len() ||
            membership.iter().zip(&rows).any(|((_, target), (path, _, _))| target != path) {
            return None;
        }
        for (path, _, backing) in &rows {
            if backing_members(path).as_ref() != backing.as_ref() { return None; }
        }
        if block_members()? != membership { return None; }
        project_backing(rows)
    }
    #[cfg(test)]
    mod membership_tests {
        use super::*;

        fn pair(entry: &str, target: &str) -> Member {
            (PathBuf::from(entry), PathBuf::from(target))
        }

        #[test]
        fn membership_rejects_retargeting_even_if_target_set_is_unchanged() {
            let before = vec![pair("a", "x"), pair("b", "y")];
            let after = vec![pair("a", "y"), pair("b", "x")];
            let mut snapshots = [before, after].into_iter();
            assert!(consistent(|| snapshots.next(), |_, _| Some(1)).is_none());
        }

        #[test]
        fn membership_refuses_add_remove_probe_loss_and_unavailable_readback() {
            let before = vec![pair("a", "x")];
            for after in [Some(vec![]), Some(vec![pair("a", "x"), pair("b", "y")]), None] {
                let mut snapshots = [Some(before.clone()), after].into_iter();
                assert!(consistent(|| snapshots.next().flatten(), |_, _| Some(1)).is_none());
            }
            assert!(consistent(|| Some(before.clone()), |_, _| None::<u8>).is_none());
            assert_eq!(consistent(|| Some(before.clone()), |_, _| Some(1)), Some(vec![1]));
            assert_eq!(consistent(|| Some(vec![]), |_, _| Some(1)), Some(vec![]));
        }

        fn block(kind: BlockObjectKind, capacity: u64) -> BlockDeviceObservation {
            BlockDeviceObservation {
                kind, reported_bus: None, capacity_bytes: Some(capacity),
                logical_block_bytes: None, physical_block_bytes: None,
                max_hardware_transfer_bytes: None, rotational_reported: None,
                firmware_version_class: None,
            }
        }

        #[test]
        fn backing_projection_retains_top_level_relations_and_unresolved_partitions() {
            let physical = block(BlockObjectKind::DeviceKernelObject, 100);
            let virtual_block = block(BlockObjectKind::VirtualKernelObject, 50);
            let topology = project_backing(vec![
                (PathBuf::from("local-physical"), physical.clone(), Some(vec![])),
                (PathBuf::from("local-virtual"), virtual_block.clone(),
                    Some(vec![pair("local-link", "local-physical"), pair("local-part", "local-partition")])),
            ]).unwrap();
            assert_eq!(topology.devices.as_ref().unwrap(), &vec![virtual_block, physical]);
            assert_eq!(topology.backing.as_ref().unwrap(), &vec![
                Some(BlockBackingObservation { backing_indices: vec![1], unresolved_targets: 1 }),
                Some(BlockBackingObservation { backing_indices: vec![], unresolved_targets: 0 }),
            ]);
            for label in ["local-physical", "local-virtual", "local-partition", "local-link"] {
                assert!(!format!("{topology:?}").contains(label));
            }
        }

        #[test]
        fn backing_projection_distinguishes_unavailable_empty_and_contradiction() {
            let observation = block(BlockObjectKind::VirtualKernelObject, 1);
            let topology = project_backing(vec![
                (PathBuf::from("a"), observation.clone(), None),
                (PathBuf::from("b"), observation.clone(), Some(vec![])),
                (PathBuf::from("c"), observation.clone(), Some(vec![pair("self", "c")])),
                (PathBuf::from("d"), observation, Some(vec![pair("x", "b"), pair("y", "b")])),
            ]).unwrap();
            assert_eq!(topology.backing.unwrap(), vec![None,
                Some(BlockBackingObservation { backing_indices: vec![], unresolved_targets: 0 }),
                None, None]);
            assert_eq!(BlockTopology::default().backing, None);
            assert_eq!(project_backing(vec![]).unwrap().backing, Some(vec![]));
        }

        #[test]
        fn sensor_membership_is_confined_and_rejects_duplicate_targets() {
            use std::{os::unix::fs::symlink, time::{SystemTime, UNIX_EPOCH}};
            struct Temp(PathBuf);
            impl Drop for Temp {
                fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
            }
            let root = std::env::temp_dir().join(format!("autoference-hwmon-members-{}-{}",
                std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
            fs::create_dir(&root).unwrap();
            let _cleanup = Temp(root.clone());
            let root = root.canonicalize().unwrap();
            let device = root.join("device");
            let hwmon = device.join("hwmon");
            let one = hwmon.join("hwmon0");
            fs::create_dir_all(&one).unwrap();
            fs::write(one.join("temp1_input"), b"fixture").unwrap();
            fs::write(one.join("power1_input"), b"fixture").unwrap();
            fs::write(one.join("power1_average"), b"fixture").unwrap();
            assert_eq!(sensor_interfaces(&device), Some(SensorInterfaces {
                temperature: 1, power: 1, energy: 0,
            }));
            let alias = hwmon.join("hwmon1");
            symlink(&one, &alias).unwrap();
            assert!(sensor_interfaces(&device).is_none());
            fs::remove_file(&alias).unwrap();
            let outside = root.join("outside");
            fs::create_dir(&outside).unwrap();
            symlink(&outside, &alias).unwrap();
            assert!(sensor_interfaces(&device).is_none());
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_geometry_is_reported_in_bytes_with_virtual_scope() {
        let result = block_observation(BlockObjectKind::VirtualKernelObject, Some(ReportedBus::Nvme), |name| {
            Some(match name {
                "size" => "1024", "queue/logical_block_size" => "512",
                "queue/physical_block_size" => "4096", "queue/max_hw_sectors_kb" => "128",
                "queue/rotational" => "0", "device/firmware_rev" => "1.2.3",
                _ => panic!("unexpected attribute"),
            }.into())
        });
        assert_eq!(result.kind, BlockObjectKind::VirtualKernelObject);
        assert_eq!(result.capacity_bytes, Some(524_288));
        assert_eq!(result.logical_block_bytes, Some(512));
        assert_eq!(result.physical_block_bytes, Some(4096));
        assert_eq!(result.max_hardware_transfer_bytes, Some(131_072));
        assert_eq!(result.rotational_reported, Some(false));
        assert_eq!(result.firmware_version_class, version("1.2.3"));
    }
    #[test]
    fn missing_overflow_and_inconsistent_block_geometry_abstain() {
        let result = block_observation(BlockObjectKind::DeviceKernelObject, None, |name| {
            Some(match name {
                "size" | "queue/max_hw_sectors_kb" => "18446744073709551615",
                "queue/logical_block_size" => "4096", "queue/physical_block_size" => "512",
                "queue/rotational" => "2", _ => return None,
            }.into())
        });
        assert_eq!(result.capacity_bytes, None);
        assert_eq!(result.physical_block_bytes, None);
        assert_eq!(result.max_hardware_transfer_bytes, None);
        assert_eq!(result.rotational_reported, None);
        assert_eq!(result.firmware_version_class, None);
    }
    #[test]
    fn sensor_interfaces_count_only_supported_names_and_deduplicate_power() {
        assert_eq!(sensor_counts(["temp1_input", "temp2_input", "temp2_label", "temp1_fault",
            "power1_input", "power1_average", "power2_cap", "energy1_input",
            "energy0_input", "power999999_input", "serial"]), SensorInterfaces {
            temperature: 2, power: 1, energy: 1,
        });
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn graphics_ip_fixture_abstains_on_missing_or_escaping_attributes() {
        use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let root = std::env::temp_dir().join(format!("autoference-gc-fixture-{}-{}",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let _cleanup = Temp(root.clone());
        let root = root.canonicalize().unwrap();
        let die = root.join("ip_discovery/die/0");
        let instance = die.join("11/0");
        fs::create_dir_all(&instance).unwrap();
        std::os::unix::fs::symlink("11", die.join("GC")).unwrap();
        for (name, value) in [("major", "11"), ("minor", "0"), ("revision", "3")] {
            fs::write(instance.join(name), value).unwrap();
        }
        assert_eq!(graphics_ip(&root), Some(vec![GraphicsIpVersion { major: 11, minor: 0, revision: 3 }]));
        fs::remove_file(instance.join("minor")).unwrap();
        assert_eq!(graphics_ip(&root), None);
        fs::remove_file(die.join("GC")).unwrap();
        std::os::unix::fs::symlink(&root, die.join("GC")).unwrap();
        assert_eq!(graphics_ip(&root), None);
    }

    #[test]
    fn numeric_versions_exclude_arbitrary_labels_and_overflow() {
        assert_eq!(version("1.02.3\n"), Some(NumericVersion { major: 1, minor: Some(2), patch: Some(3) }));
        for invalid in ["", "v1.2", "1.2.3.4", "1..2", "99999", "1234-serial", "1.2foo"] {
            assert_eq!(version(invalid), None);
        }
    }
}
