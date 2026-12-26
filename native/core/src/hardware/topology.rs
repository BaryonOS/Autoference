//! Local, reported CPU/memory topology. No physical measurement, identity or admission authority.
//! Linux masks are observations of the OS-visible online topology, not a physical attestation.
mod features;
pub use features::{EdacControllerClass, EdacMemoryObservation, IsaExtension, MemoryTechnology,
    NumaNodeClass, ProcessIsaObservation, ReportedDimmClass};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopologySource {
    #[default]
    Unavailable,
    LinuxSysfsReported,
    WindowsReported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CacheKind {
    Data,
    Instruction,
    Unified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheClass {
    pub level: u8,
    pub kind: CacheKind,
    pub bytes_per_instance: u64,
    pub online_threads_per_instance: usize,
    pub instances: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacityClass {
    /// Kernel-reported relative capacity, not a clock speed or a named core type.
    pub relative_capacity: u32,
    pub online_threads: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CpuMemoryTopology {
    pub source: TopologySource,
    /// Build target ISA architecture, not evidence of every CPU's ISA extensions.
    pub target_architecture: &'static str,
    /// A finite process/build-context feature check, never a per-core feature map.
    pub process_isa: Option<ProcessIsaObservation>,
    pub online_logical_cpus: Option<usize>,
    /// Sorted group sizes, restricted to online logical CPUs. No local CPU IDs.
    pub core_thread_counts: Option<Vec<usize>>,
    pub package_thread_counts: Option<Vec<usize>>,
    /// OS-reported die groups; not assumed to be AMD CCDs or any vendor-specific unit.
    pub die_thread_counts: Option<Vec<usize>>,
    pub capacity_classes: Option<Vec<CapacityClass>>,
    /// Includes zero for reported online nodes without online logical CPUs.
    pub numa_thread_counts: Option<Vec<usize>>,
    /// Same reported node groups with capacity when confirmed by readback.
    pub numa_nodes: Option<Vec<NumaNodeClass>>,
    /// Registered EDAC controller/DIMM observations, not physical channel counts.
    pub edac_memory: Option<EdacMemoryObservation>,
    pub caches: Option<Vec<CacheClass>>,
    /// These characteristics must remain unknown until a supported probe exists.
    pub memory_channels: Option<usize>,
    pub memory_controllers: Option<usize>,
}

#[cfg(any(all(windows, target_pointer_width = "64"), test))]
fn windows_groups(cores: &[u64]) -> CpuMemoryTopology {
    // The Windows adapter has verified disjoint coverage of the system group.
    // The returned topology has no masks or process affinity.
    let mut sizes: Vec<_> = cores.iter().map(|mask| mask.count_ones() as usize).collect();
    sizes.sort_unstable();
    CpuMemoryTopology {
        source: TopologySource::WindowsReported,
        target_architecture: std::env::consts::ARCH,
        online_logical_cpus: Some(sizes.iter().sum()),
        core_thread_counts: Some(sizes),
        ..Default::default()
    }
}

#[cfg(all(windows, target_pointer_width = "64"))]
pub(super) fn windows_processor() -> Option<CpuMemoryTopology> {
    let observed = autoference_windows_fs::readings::processors()?;
    Some(windows_groups(&observed.cores))
}

#[test]
fn windows_groups_only_report_counts_for_the_observed_cores() {
    let t = windows_groups(&[0b110, 0b10000, 0b11000000]);
    assert_eq!(t, CpuMemoryTopology {
        source: TopologySource::WindowsReported,
        target_architecture: std::env::consts::ARCH,
        online_logical_cpus: Some(5),
        core_thread_counts: Some(vec![1, 2, 2]),
        ..Default::default()
    });
}

/// Read process features and reported CPU groups without inspecting DIMMs.
pub fn inspect_processor() -> CpuMemoryTopology {
    #[cfg(target_os = "linux")]
    let mut topology = linux::probe(linux::read_attribute);
    #[cfg(not(target_os = "linux"))]
    let mut topology = CpuMemoryTopology {
        target_architecture: std::env::consts::ARCH,
        ..Default::default()
    };
    #[cfg(all(windows, target_pointer_width = "64"))]
    if let Some(reported) = windows_processor() { topology = reported; }
    topology.process_isa = features::process_isa();
    topology
}

/// Include the Linux memory controller observations for an explicit full probe.
pub fn inspect() -> CpuMemoryTopology {
    let topology = inspect_processor();
    #[cfg(target_os = "linux")]
    return CpuMemoryTopology { edac_memory: features::edac_memory(), ..topology };
    #[cfg(not(target_os = "linux"))]
    topology
}

#[cfg(any(target_os = "linux", test))]
pub(super) mod linux {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const MAX_IDS: usize = 1024;
    const MAX_ID: u32 = 8191;
    const MAX_BYTES: usize = 32768;
    const MAX_CACHE_INDEX: usize = 16;

    #[cfg(target_os = "linux")]
    pub(in crate::hardware) fn read_attribute(relative: &str) -> Option<String> {
        use std::io::Read;
        // Only fixed system paths assembled from bounded numeric CPU/node/index values.
        let path = std::path::Path::new("/sys/devices/system").join(relative);
        let mut text = String::new();
        std::fs::File::open(path)
            .ok()?
            .take((MAX_BYTES + 1) as u64)
            .read_to_string(&mut text)
            .ok()?;
        (text.len() <= MAX_BYTES).then_some(text)
    }

    fn id_list(value: &str) -> Option<BTreeSet<u32>> {
        let value = value.trim();
        if value.len() > MAX_BYTES {
            return None;
        }
        let mut ids = BTreeSet::new();
        if value.is_empty() {
            return Some(ids);
        }
        for item in value.split(',') {
            let (start, end) = item.split_once('-').unwrap_or((item, item));
            let (start, end) = (start.parse::<u32>().ok()?, end.parse::<u32>().ok()?);
            if start > end || end > MAX_ID || (end - start) as usize >= MAX_IDS {
                return None;
            }
            for id in start..=end {
                if !ids.insert(id) || ids.len() > MAX_IDS {
                    return None;
                }
            }
        }
        Some(ids)
    }

    fn online_members(value: &str, online: &BTreeSet<u32>) -> Option<BTreeSet<u32>> {
        Some(id_list(value)?.intersection(online).copied().collect())
    }

    pub(in crate::hardware) fn core_groups(
        read: &impl Fn(&str) -> Option<String>,
        online: &BTreeSet<u32>,
    ) -> Option<BTreeSet<BTreeSet<u32>>> {
        topology_groups(read, online, "core_cpus_list", Some("thread_siblings_list"), "physical_package_id")
    }

    fn topology_groups(
        read: &impl Fn(&str) -> Option<String>,
        online: &BTreeSet<u32>,
        attribute: &str,
        fallback: Option<&str>,
        known_id: &str,
    ) -> Option<BTreeSet<BTreeSet<u32>>> {
        let mut groups = BTreeMap::new();
        for cpu in online {
            let prefix = format!("cpu/cpu{cpu}/topology/");
            // Kernel defaults may expose singleton masks on unsupported architectures.
            // A non-negative reported package/die ID is required before using the mask.
            let id = read(&format!("{prefix}{known_id}"))?.trim().parse::<u32>().ok()?;
            let value = read(&format!("{prefix}{attribute}"))
                .or_else(|| fallback.and_then(|name| read(&format!("{prefix}{name}"))))?;
            let group = online_members(&value, online)?;
            if !group.contains(cpu) {
                return None;
            }
            groups.insert(*cpu, (group, id));
        }
        for entry in groups.values() {
            if entry.0.iter().any(|member| groups.get(member) != Some(entry)) {
                return None;
            }
        }
        Some(groups.into_values().map(|(group, _)| group).collect())
    }

    fn group_sizes(unique: BTreeSet<BTreeSet<u32>>) -> Vec<usize> {
        let mut sizes: Vec<_> = unique.iter().map(BTreeSet::len).collect();
        sizes.sort_unstable();
        sizes
    }

    fn capacities(
        read: &impl Fn(&str) -> Option<String>,
        online: &BTreeSet<u32>,
    ) -> Option<Vec<CapacityClass>> {
        let mut classes = BTreeMap::new();
        for cpu in online {
            let capacity = read(&format!("cpu/cpu{cpu}/cpu_capacity"))?
                .trim().parse::<u32>().ok()?;
            if capacity == 0 {
                return None;
            }
            *classes.entry(capacity).or_insert(0) += 1;
        }
        Some(classes.into_iter().map(|(relative_capacity, online_threads)| {
            CapacityClass { relative_capacity, online_threads }
        }).collect())
    }

    fn numa(
        read: &impl Fn(&str) -> Option<String>,
        online: &BTreeSet<u32>,
    ) -> Option<Vec<NumaNodeClass>> {
        let nodes = id_list(&read("node/online")?)?;
        if nodes.is_empty() {
            return None;
        }
        let read_total = |node| read(&format!("node/node{node}/meminfo"))
            .and_then(|value| features::numa_total_bytes(&value, node));
        let mut assigned = BTreeSet::new();
        let mut memberships = Vec::with_capacity(nodes.len());
        for &node in &nodes {
            let path = format!("node/node{node}/cpulist");
            let members = online_members(&read(&path)?, online)?;
            if members.iter().any(|cpu| !assigned.insert(*cpu)) {
                return None;
            }
            memberships.push((node, path, members, read_total(node)));
        }
        if &assigned != online {
            return None;
        }
        // The same node IDs and group sizes can mask a changed assignment.
        let mut sizes = Vec::with_capacity(nodes.len());
        for (node, path, members, total) in memberships {
            if online_members(&read(&path)?, online)? != members {
                return None;
            }
            // Memory can change independently of the online CPU assignment.
            let reported_total_bytes = total.filter(|&bytes| read_total(node) == Some(bytes));
            sizes.push(NumaNodeClass { online_threads: members.len(), reported_total_bytes });
        }
        if id_list(&read("node/online")?)? != nodes {
            return None;
        }
        sizes.sort_unstable();
        Some(sizes)
    }

    fn cache_bytes(value: &str) -> Option<u64> {
        let value = value.trim();
        let (digits, scale) = if let Some(value) = value.strip_suffix('K') {
            (value, 1024)
        } else if let Some(value) = value.strip_suffix('M') {
            (value, 1024 * 1024)
        } else {
            return None;
        };
        let bytes = digits.parse::<u64>().ok()?.checked_mul(scale)?;
        (bytes > 0).then_some(bytes)
    }

    fn caches(
        read: &impl Fn(&str) -> Option<String>,
        online: &BTreeSet<u32>,
    ) -> Option<Vec<CacheClass>> {
        type CacheKey = (u8, CacheKind, BTreeSet<u32>);
        let mut observed: BTreeMap<CacheKey, (u64, BTreeSet<u32>)> = BTreeMap::new();
        for cpu in online {
            let mut gap = false;
            let mut found = false;
            for index in 0..=MAX_CACHE_INDEX {
                let prefix = format!("cpu/cpu{cpu}/cache/index{index}/");
                let Some(level) = read(&format!("{prefix}level")) else {
                    gap = true;
                    continue;
                };
                if gap || index == MAX_CACHE_INDEX {
                    return None;
                }
                found = true;
                let level = level.trim().parse::<u8>().ok()?;
                if !(1..=8).contains(&level) {
                    return None;
                }
                let kind = match read(&format!("{prefix}type"))?.trim() {
                    "Data" => CacheKind::Data,
                    "Instruction" => CacheKind::Instruction,
                    "Unified" => CacheKind::Unified,
                    _ => return None,
                };
                let bytes = cache_bytes(&read(&format!("{prefix}size"))?)?;
                let members = online_members(&read(&format!("{prefix}shared_cpu_list"))?, online)?;
                if !members.contains(cpu) {
                    return None;
                }
                let entry = observed.entry((level, kind, members))
                    .or_insert_with(|| (bytes, BTreeSet::new()));
                if entry.0 != bytes || !entry.1.insert(*cpu) {
                    return None;
                }
            }
            if !found {
                return None;
            }
        }
        let mut classes = BTreeMap::new();
        for ((level, kind, members), (bytes, seen)) in observed {
            if members != seen {
                return None;
            }
            *classes.entry((level, kind, bytes, members.len())).or_insert(0) += 1;
        }
        Some(classes.into_iter().map(|((level, kind, bytes_per_instance,
            online_threads_per_instance), instances)| CacheClass {
                level, kind, bytes_per_instance, online_threads_per_instance, instances,
            }).collect())
    }

    pub(super) fn probe(read: impl Fn(&str) -> Option<String>) -> CpuMemoryTopology {
        let unknown = CpuMemoryTopology {
            target_architecture: std::env::consts::ARCH,
            ..Default::default()
        };
        let Some(online) = read("cpu/online").and_then(|value| id_list(&value)) else {
            return unknown;
        };
        if online.is_empty() {
            return unknown;
        }
        let numa_nodes = numa(&read, &online);
        let result = CpuMemoryTopology {
            source: TopologySource::LinuxSysfsReported,
            online_logical_cpus: Some(online.len()),
            core_thread_counts: core_groups(&read, &online).map(group_sizes),
            package_thread_counts: topology_groups(&read, &online, "package_cpus_list",
                Some("core_siblings_list"), "physical_package_id").map(group_sizes),
            die_thread_counts: topology_groups(&read, &online, "die_cpus_list", None, "die_id").map(group_sizes),
            capacity_classes: capacities(&read, &online),
            numa_thread_counts: numa_nodes.as_ref().map(|nodes| nodes.iter().map(|node| node.online_threads).collect()),
            numa_nodes,
            caches: caches(&read, &online),
            ..unknown.clone()
        };
        // Hotplug during inspection invalidates the snapshot. No claim of atomicity otherwise.
        if read("cpu/online").and_then(|value| id_list(&value)) != Some(online) {
            return unknown;
        }
        result
    }

    #[cfg(test)]
    mod fixtures;

    #[cfg(test)]
    mod tests {
        use super::*;
        type Fixture = BTreeMap<String, String>;

        fn fixture() -> Fixture {
            let mut f = Fixture::from([
                ("cpu/online".into(), "0-3".into()),
                ("node/online".into(), "0".into()),
                ("node/node0/cpulist".into(), "0-3".into()),
            ]);
            for cpu in 0..4 {
                let prefix = format!("cpu/cpu{cpu}/");
                let siblings = if cpu < 2 { "0-1" } else { "2-3" };
                for (key, value) in [
                    ("topology/physical_package_id", "0"),
                    ("topology/core_cpus_list", siblings),
                    ("topology/package_cpus_list", "0-3"),
                    ("topology/die_id", "0"),
                    ("topology/die_cpus_list", "0-3"),
                    ("cpu_capacity", "1024"),
                    ("cache/index0/level", "3"),
                    ("cache/index0/type", "Unified"),
                    ("cache/index0/size", "8192K"),
                    ("cache/index0/shared_cpu_list", "0-3"),
                ] {
                    f.insert(format!("{prefix}{key}"), value.into());
                }
            }
            f
        }

        fn observe(f: &Fixture) -> CpuMemoryTopology {
            probe(|path| {
                assert!(!path.contains("serial") && !path.contains("ppin"));
                f.get(path).cloned()
            })
        }

        #[test]
        fn homogeneous_reports_groups_without_ids() {
            let t = observe(&fixture());
            assert_eq!(t.source, TopologySource::LinuxSysfsReported);
            assert_eq!(t.online_logical_cpus, Some(4));
            assert_eq!(t.core_thread_counts, Some(vec![2, 2]));
            assert_eq!(t.package_thread_counts, Some(vec![4]));
            assert_eq!(t.die_thread_counts, Some(vec![4]));
            assert_eq!(t.numa_thread_counts, Some(vec![4]));
            assert_eq!(t.capacity_classes, Some(vec![CapacityClass {
                relative_capacity: 1024, online_threads: 4
            }]));
            assert_eq!(t.caches, Some(vec![CacheClass {
                level: 3, kind: CacheKind::Unified, bytes_per_instance: 8 * 1024 * 1024,
                online_threads_per_instance: 4, instances: 1
            }]));
            assert_eq!((t.memory_channels, t.memory_controllers), (None, None));
        }

        #[test]
        fn heterogeneous_capacity_and_numa_are_reported_not_named() {
            let mut f = fixture();
            for cpu in 2..4 {
                f.insert(format!("cpu/cpu{cpu}/cpu_capacity"), "512".into());
            }
            f.insert("node/online".into(), "0-2".into());
            f.insert("node/node0/cpulist".into(), "0-1".into());
            f.insert("node/node1/cpulist".into(), "2-3".into());
            f.insert("node/node2/cpulist".into(), "".into());
            f.insert("node/node0/meminfo".into(), "Node 0 MemTotal: 1024 kB".into());
            f.insert("node/node2/meminfo".into(), "Node 2 MemTotal: 2048 kB".into());
            let t = observe(&f);
            assert_eq!(t.numa_thread_counts, Some(vec![0, 2, 2]));
            assert_eq!(t.numa_nodes, Some(vec![
                NumaNodeClass { online_threads: 0, reported_total_bytes: Some(2 * 1024 * 1024) },
                NumaNodeClass { online_threads: 2, reported_total_bytes: None },
                NumaNodeClass { online_threads: 2, reported_total_bytes: Some(1024 * 1024) },
            ]));
            assert_eq!(t.capacity_classes, Some(vec![
                CapacityClass { relative_capacity: 512, online_threads: 2 },
                CapacityClass { relative_capacity: 1024, online_threads: 2 },
            ]));
        }

        #[test]
        fn numa_abstains_when_member_assignments_change_or_disappear() {
            use std::cell::Cell;

            let mut f = fixture();
            f.insert("node/online".into(), "0-1".into());
            f.insert("node/node0/cpulist".into(), "0-1".into());
            f.insert("node/node1/cpulist".into(), "2-3".into());
            assert_eq!(observe(&f).numa_thread_counts, Some(vec![2, 2]));

            for swap in [true, false] {
                let reads = Cell::new(0);
                let t = probe(|path| {
                    if path.ends_with("/cpulist") {
                        reads.set(reads.get() + 1);
                        if reads.get() > 2 {
                            return match (swap, path) {
                                (true, "node/node0/cpulist") => Some("2-3".into()),
                                (true, "node/node1/cpulist") => Some("0-1".into()),
                                _ => None,
                            };
                        }
                    }
                    f.get(path).cloned()
                });
                assert_eq!(t.numa_nodes, None);
                assert_eq!(t.numa_thread_counts, None);
                assert_eq!(t.online_logical_cpus, Some(4));
                assert_eq!(t.package_thread_counts, Some(vec![4]));
            }
        }

        #[test]
        fn numa_keeps_only_confirmed_capacity_when_memberships_are_stable() {
            use std::cell::Cell;

            let mut f = fixture();
            f.insert("node/online".into(), "0-1".into());
            f.insert("node/node0/cpulist".into(), "0-1".into());
            f.insert("node/node1/cpulist".into(), "2-3".into());
            f.insert("node/node0/meminfo".into(),
                "Node 0 MemTotal: 1024 kB\nNode 0 MemFree: 512 kB".into());
            f.insert("node/node1/meminfo".into(), "Node 1 MemTotal: 0 kB".into());

            for (readback, expected) in [
                (Some("Node 0 MemTotal: 1024 kB\nNode 0 MemFree: 256 kB"), Some(1024 * 1024)),
                (Some("Node 0 MemTotal: 2048 kB"), None),
                (Some("Node 0 MemTotal: malformed kB"), None),
                (None, None),
            ] {
                let sampled = Cell::new(false);
                let t = probe(|path| {
                    if path == "node/node0/meminfo" && sampled.replace(true) {
                        return readback.map(str::to_owned);
                    }
                    f.get(path).cloned()
                });
                let mut expected_nodes = vec![
                    NumaNodeClass { online_threads: 2, reported_total_bytes: expected },
                    NumaNodeClass { online_threads: 2, reported_total_bytes: Some(0) },
                ];
                expected_nodes.sort_unstable();
                assert_eq!(t.numa_nodes, Some(expected_nodes), "readback {readback:?}");
                assert_eq!(t.numa_thread_counts, Some(vec![2, 2]));
            }
        }

        #[test]
        fn missing_or_inconsistent_fields_abstain_independently() {
            let mut f = fixture();
            f.insert("cpu/cpu0/topology/core_cpus_list".into(), "0-2".into());
            f.insert("cpu/cpu1/topology/die_id".into(), "-1".into());
            f.insert("cpu/cpu3/cache/index0/size".into(), "4096K".into());
            f.remove("cpu/cpu2/cpu_capacity");
            f.insert("node/node0/cpulist".into(), "0-2".into());
            let t = observe(&f);
            assert_eq!(t.online_logical_cpus, Some(4));
            assert_eq!(t.core_thread_counts, None);
            assert_eq!(t.die_thread_counts, None);
            assert_eq!(t.caches, None);
            assert_eq!(t.capacity_classes, None);
            assert_eq!(t.numa_thread_counts, None);
            assert_eq!(t.package_thread_counts, Some(vec![4]));
        }

        #[test]
        fn bounded_lists_and_sizes_reject_invalid_values() {
            for bad in ["0-999999", "3-1", "1,1", "0-1024", "1-", "1,,2"] {
                assert!(id_list(bad).is_none());
            }
            assert!(cache_bytes("18446744073709551615M").is_none());
            assert!(cache_bytes("0K").is_none());
            assert!(cache_bytes("8192garbage").is_none());
        }

        #[test]
        fn hotplug_and_unavailable_online_list_abstain() {
            use std::cell::Cell;
            let reads = Cell::new(0);
            let f = fixture();
            let t = probe(|path| {
                if path == "cpu/online" {
                    reads.set(reads.get() + 1);
                    if reads.get() > 1 {
                        return Some("0-2".into());
                    }
                }
                f.get(path).cloned()
            });
            assert_eq!(t.source, TopologySource::Unavailable);
            assert_eq!(t.online_logical_cpus, None);
            assert_eq!(probe(|_| None).source, TopologySource::Unavailable);
        }
    }
}
