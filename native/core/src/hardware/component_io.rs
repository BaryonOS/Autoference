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

    pub(in crate::hardware) fn sensor_interfaces(device: &Path) -> Option<SensorInterfaces> {
        let root = device.join("hwmon");
        let mut result = SensorInterfaces::default();
        let mut seen = BTreeSet::new();
        for entry in entries(&root)? {
            if !entry.file_name().to_str().is_some_and(|s| s.strip_prefix("hwmon")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                    && n.parse::<u16>().is_ok())) { continue; }
            let path = fs::canonicalize(entry.path()).ok()?;
            if !path.starts_with(device) || !seen.insert(path.clone()) || seen.len() > 16 { return None; }
            let names: Vec<_> = entries(&path)?.into_iter().map(|entry| entry.file_name()).collect();
            let counts = sensor_counts(names.iter().filter_map(|s| s.to_str()));
            result.temperature += counts.temperature;
            result.power += counts.power;
            result.energy += counts.energy;
        }
        (!seen.is_empty()).then_some(result)
    }

    fn block_paths() -> Option<Vec<PathBuf>> {
        let mut paths = BTreeSet::new();
        for entry in entries(Path::new("/sys/block"))? {
            let path = fs::canonicalize(entry.path()).ok()?;
            if !path.starts_with("/sys/devices") || !paths.insert(path) || paths.len() > 128 {
                return None;
            }
        }
        Some(paths.into_iter().collect())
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

    pub(super) fn block_devices() -> Option<Vec<BlockDeviceObservation>> {
        let paths = block_paths()?;
        let mut result = Vec::new();
        for path in &paths {
            let kind = if path.starts_with("/sys/devices/virtual") {
                BlockObjectKind::VirtualKernelObject
            } else { BlockObjectKind::DeviceKernelObject };
            result.push(block_observation(kind, bus(path), |name| attribute(path, name)));
        }
        if block_paths()? != paths { return None; }
        result.sort();
        Some(result)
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
