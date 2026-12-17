//! Bounded, read-only local evidence of OS-reported CPU/memory topology.
//! Every fact is labelled `reported` (kernel/OS-visible) or `unknown`; nothing is inferred.
//! The output is a local hardware inventory: keep it private, never commit or publish it.
use autoference_core::hardware::topology::inspect;

fn main() {
    let t = inspect();
    let show = |value: &dyn std::fmt::Debug| format!("{value:?}");
    let facts = [
        (
            "online_logical_cpus",
            t.online_logical_cpus.as_ref().map(|v| show(v)),
        ),
        (
            "core_thread_counts",
            t.core_thread_counts.as_ref().map(|v| show(v)),
        ),
        (
            "package_thread_counts",
            t.package_thread_counts.as_ref().map(|v| show(v)),
        ),
        (
            "die_thread_counts",
            t.die_thread_counts.as_ref().map(|v| show(v)),
        ),
        (
            "capacity_classes",
            t.capacity_classes.as_ref().map(|v| show(v)),
        ),
        ("numa_nodes", t.numa_nodes.as_ref().map(|v| show(v))),
        ("caches", t.caches.as_ref().map(|v| show(v))),
        ("edac_memory", t.edac_memory.as_ref().map(|v| show(v))),
        (
            "memory_channels",
            t.memory_channels.as_ref().map(|v| show(v)),
        ),
        (
            "memory_controllers",
            t.memory_controllers.as_ref().map(|v| show(v)),
        ),
    ];
    println!(
        "source: {:?} (OS-reported, not a physical attestation)",
        t.source
    );
    println!("build target architecture: {}", t.target_architecture);
    println!("process feature checks: {:?}", t.process_isa);
    for (name, value) in facts {
        match value {
            Some(value) => println!("reported {name}: {value}"),
            None => println!("unknown {name}"),
        }
    }
    println!("not inferred: core type names, vendor die/CCD identity, physical channel count");
}
