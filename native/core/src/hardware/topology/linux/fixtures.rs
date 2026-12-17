//! Hybrid-core and multi-package NUMA sysfs fixtures, plus identifier exclusion.
use super::*;
use std::cell::RefCell;

type Fixture = BTreeMap<String, String>;

fn set(f: &mut Fixture, cpu: u32, entries: &[(&str, &str)]) {
    for (key, value) in entries {
        f.insert(format!("cpu/cpu{cpu}/{key}"), (*value).into());
    }
}

fn cache(f: &mut Fixture, cpu: u32, index: u8, level: &str, kind: &str, size: &str, shared: &str) {
    let prefix = format!("cache/index{index}/");
    for (key, value) in [
        ("level", level),
        ("type", kind),
        ("size", size),
        ("shared_cpu_list", shared),
    ] {
        f.insert(format!("cpu/cpu{cpu}/{prefix}{key}"), value.into());
    }
}

fn class(level: u8, kind: CacheKind, kib: u64, threads: usize, instances: usize) -> CacheClass {
    CacheClass {
        level,
        kind,
        bytes_per_instance: kib * 1024,
        online_threads_per_instance: threads,
        instances,
    }
}

#[test]
fn hybrid_core_shapes_are_reported_without_inferring_capacity_or_names() {
    // Two SMT cores with private L2, four single-thread cores sharing one L2.
    let mut f = Fixture::from([
        ("cpu/online".into(), "0-7".into()),
        ("node/online".into(), "0".into()),
        ("node/node0/cpulist".into(), "0-7".into()),
    ]);
    for cpu in 0..8 {
        let core = match cpu {
            0 | 1 => "0-1",
            2 | 3 => "2-3",
            _ => ["4", "5", "6", "7"][cpu as usize - 4],
        };
        set(
            &mut f,
            cpu,
            &[
                ("topology/physical_package_id", "0"),
                ("topology/core_cpus_list", core),
                ("topology/package_cpus_list", "0-7"),
                ("topology/die_id", "0"),
                ("topology/die_cpus_list", "0-7"),
            ],
        );
        cache(&mut f, cpu, 0, "1", "Data", "48K", core);
        let (l2, l2_shared) = if cpu < 4 {
            ("1280K", core)
        } else {
            ("2048K", "4-7")
        };
        cache(&mut f, cpu, 1, "2", "Unified", l2, l2_shared);
        cache(&mut f, cpu, 2, "3", "Unified", "12M", "0-7");
    }
    let t = probe(|path| f.get(path).cloned());
    assert_eq!(t.source, TopologySource::LinuxSysfsReported);
    assert_eq!(t.online_logical_cpus, Some(8));
    assert_eq!(t.core_thread_counts, Some(vec![1, 1, 1, 1, 2, 2]));
    assert_eq!(t.package_thread_counts, Some(vec![8]));
    assert_eq!(t.numa_thread_counts, Some(vec![8]));
    // Shape differences never become a capacity class or a named core type.
    assert_eq!(t.capacity_classes, None);
    assert_eq!(
        t.caches,
        Some(vec![
            class(1, CacheKind::Data, 48, 1, 4),
            class(1, CacheKind::Data, 48, 2, 2),
            class(2, CacheKind::Unified, 1280, 2, 2),
            class(2, CacheKind::Unified, 2048, 4, 1),
            class(3, CacheKind::Unified, 12 * 1024, 8, 1),
        ])
    );
    assert_eq!((t.memory_channels, t.memory_controllers), (None, None));
}

#[test]
fn multi_package_numa_reads_only_topology_files_and_returns_no_identifiers() {
    // Distinctive local CPU, package, die and node IDs are sentinels for leakage.
    const NODES: [(&str, &str, &str, &str); 2] = [
        ("7771-7774", "5113", "6113", "4093"),
        ("7781-7784", "5119", "6119", "4099"),
    ];
    let mut f = Fixture::from([
        ("cpu/online".into(), "7771-7774,7781-7784".into()),
        ("node/online".into(), "4093,4099".into()),
    ]);
    for (index, (cpus, package, die, node)) in NODES.into_iter().enumerate() {
        f.insert(format!("node/node{node}/cpulist"), cpus.into());
        f.insert(
            format!("node/node{node}/meminfo"),
            format!("Node {node} MemTotal: 1048576 kB"),
        );
        let first = 7771 + 10 * index as u32;
        for cpu in first..first + 4 {
            let core = if cpu < first + 2 {
                format!("{first}-{}", first + 1)
            } else {
                format!("{}-{}", first + 2, first + 3)
            };
            set(
                &mut f,
                cpu,
                &[
                    ("topology/physical_package_id", package),
                    ("topology/core_cpus_list", &core),
                    ("topology/package_cpus_list", cpus),
                    ("topology/die_id", die),
                    ("topology/die_cpus_list", cpus),
                    ("cpu_capacity", "1024"),
                    // Identifier-bearing files that must never be opened.
                    ("topology/ppin", "SENTINEL-PPIN"),
                    ("serial_number", "SENTINEL-SERIAL"),
                ],
            );
            cache(&mut f, cpu, 0, "3", "Unified", "8192K", cpus);
        }
    }
    f.insert("node/node4093/serial".into(), "SENTINEL-SERIAL".into());

    let read_paths = RefCell::new(Vec::new());
    let t = probe(|path| {
        read_paths.borrow_mut().push(path.to_owned());
        f.get(path).cloned()
    });
    const ALLOWED: [&str; 15] = [
        "online",
        "physical_package_id",
        "die_id",
        "core_cpus_list",
        "thread_siblings_list",
        "package_cpus_list",
        "core_siblings_list",
        "die_cpus_list",
        "cpu_capacity",
        "cpulist",
        "meminfo",
        "level",
        "type",
        "size",
        "shared_cpu_list",
    ];
    for path in read_paths.borrow().iter() {
        let leaf = path.rsplit('/').next().unwrap_or_default();
        assert!(ALLOWED.contains(&leaf), "unexpected read {path}");
    }

    assert_eq!(t.online_logical_cpus, Some(8));
    assert_eq!(t.core_thread_counts, Some(vec![2, 2, 2, 2]));
    assert_eq!(t.package_thread_counts, Some(vec![4, 4]));
    assert_eq!(t.die_thread_counts, Some(vec![4, 4]));
    assert_eq!(t.numa_thread_counts, Some(vec![4, 4]));
    let node = NumaNodeClass {
        online_threads: 4,
        reported_total_bytes: Some(1 << 30),
    };
    assert_eq!(t.numa_nodes, Some(vec![node.clone(), node]));
    assert_eq!(
        t.caches,
        Some(vec![class(3, CacheKind::Unified, 8192, 4, 2)])
    );

    let projected = format!("{t:?}");
    for sentinel in [
        "SENTINEL", "777", "778", "5113", "5119", "6113", "6119", "4093", "4099",
    ] {
        assert!(
            !projected.contains(sentinel),
            "{sentinel} leaked into {projected}"
        );
    }
}
