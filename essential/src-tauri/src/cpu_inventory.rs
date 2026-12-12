//! Aggregate observations for this process and the OS-visible online CPU set.
use autoference_core::hardware::topology::{
    self, CacheKind, CpuMemoryTopology, IsaExtension, TopologySource,
};
use serde_json::{json, Value};

pub(crate) fn inspect() -> Value {
    project(topology::inspect_processor())
}

fn name(extension: IsaExtension) -> &'static str {
    use IsaExtension::*;
    match extension {
        Sse2 => "SSE2",
        Ssse3 => "SSSE3",
        Sse41 => "SSE4.1",
        Sse42 => "SSE4.2",
        Avx => "AVX",
        Avx2 => "AVX2",
        Fma => "FMA",
        Avx512f => "AVX-512F",
        Neon => "NEON",
        Dotprod => "DotProd",
        Fp16 => "FP16",
        Sve => "SVE",
        Sve2 => "SVE2",
    }
}

fn project(t: CpuMemoryTopology) -> Value {
    let features = t
        .process_isa
        .map(|isa| isa.detected.into_iter().map(name).collect::<Vec<_>>());
    let groups = (t.source == TopologySource::LinuxSysfsReported).then(|| {
        let l3 = t.caches.as_ref().and_then(|caches| {
            caches
                .iter()
                .filter(|c| c.level == 3 && c.kind == CacheKind::Unified)
                .try_fold(0usize, |n, c| n.checked_add(c.instances))
                .filter(|&n| n > 0)
        });
        json!({
            "packages": t.package_thread_counts.as_ref().map(Vec::len),
            "numa_nodes": t.numa_thread_counts.as_ref().map(Vec::len),
            "unified_l3": l3,
        })
    });
    json!({"process_features":features, "linux_groups":groups})
}

#[cfg(test)]
mod tests {
    use super::*;
    use topology::{CacheClass, ProcessIsaObservation};

    #[test]
    fn only_positive_checks_and_group_counts_cross_ipc() {
        let mut cpu = CpuMemoryTopology {
            source: TopologySource::LinuxSysfsReported,
            process_isa: Some(ProcessIsaObservation {
                detected: vec![IsaExtension::Avx2],
                not_detected: vec![IsaExtension::Avx512f],
            }),
            package_thread_counts: Some(vec![16]),
            numa_thread_counts: Some(vec![0, 16]),
            ..Default::default()
        };
        let cache = CacheClass {
            level: 3,
            kind: CacheKind::Unified,
            bytes_per_instance: 8388608,
            online_threads_per_instance: 8,
            instances: 2,
        };
        cpu.caches = Some(vec![
            CacheClass {
                level: 2,
                ..cache.clone()
            },
            cache,
        ]);
        assert_eq!(
            project(cpu.clone()),
            json!({"process_features":["AVX2"],
            "linux_groups":{"packages":1,"numa_nodes":2,"unified_l3":2}})
        );
        cpu.caches = None;
        assert!(project(cpu.clone())["linux_groups"]["unified_l3"].is_null());
        cpu.source = TopologySource::Unavailable;
        assert_eq!(
            project(cpu),
            json!({"process_features":["AVX2"],"linux_groups":null})
        );
        assert_eq!(
            project(CpuMemoryTopology::default()),
            json!({"process_features":null,"linux_groups":null})
        );
    }
}
