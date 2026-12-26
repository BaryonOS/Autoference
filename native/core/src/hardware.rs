//! Native aggregate hardware inventory. No processes, user activity or admission authority.

pub mod topology;
pub mod characterization;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HardwareInventory {
    pub source: &'static str,
    pub cpu_models: Vec<String>,
    pub logical_cpus: Option<usize>,
    pub physical_cores: Option<usize>,
    pub ram_total_bytes: Option<u64>,
    pub ram_available_bytes: Option<u64>,
    pub gpu_state: &'static str,
    pub gpus: Vec<GpuHint>,
}

/// The kind of computer, coarse on purpose: each number is rounded up to a power
/// of two, and the last step holds everything above it, because few computers are
/// that large. Which processor it is, and so how fast, is not in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Class {
    pub isa: String,
    pub cores: u32,
    pub threads: u32,
    pub memory_gib: u32,
}

impl Class {
    fn of(cores: usize, threads: usize, memory_bytes: u64) -> Option<Self> {
        let up = |count: u64, most: u32| (count > 0).then(|| count.min(most.into()).next_power_of_two() as u32);
        Some(Self { isa: std::env::consts::ARCH.into(), cores: up(cores as u64, 32)?, threads: up(threads as u64, 64)?,
            memory_gib: up(memory_bytes.div_ceil(1 << 30), 128)? })
    }

    /// Of this computer; `None` when the system does not tell.
    pub fn read() -> Option<Self> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
            let system = System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing())
                .with_memory(MemoryRefreshKind::nothing().with_ram())).ok()?;
            let (logical, physical) = processor_counts(&system);
            Self::of(physical?, logical?, system.total_memory())
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuHint {
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub dedicated_memory_bytes: Option<u64>,
    pub used_dedicated_memory_bytes: Option<u64>,
}

pub mod qwen4exp_geometry;
pub mod accelerator;
pub mod allocation_evidence;
pub mod component_io;
pub mod resources;
pub mod allocation;

pub mod weight_workspace;
pub mod cpu_reserve;
pub mod graphics_card;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn label(text: &str) -> Option<String> {
    let value: String = text.trim().chars().filter(|c| !c.is_control()).take(160).collect();
    (!value.is_empty()).then_some(value)
}

fn memory(total: u64, available: u64) -> (Option<u64>, Option<u64>) {
    if total == 0 { return (None, None); }
    (Some(total), (available <= total).then_some(available))
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn processor_counts(system: &sysinfo::System) -> (Option<usize>, Option<usize>) {
    let logical = system.cpus().len();
    let physical = sysinfo::System::physical_core_count().ok().filter(|n| *n > 0);
    #[cfg(all(windows, target_pointer_width = "64"))]
    if logical == 0 || physical.is_none_or(|cores| cores > logical) {
        if let Some(t) = topology::windows_processor() {
            // Both counts must describe the same system snapshot.
            return (t.online_logical_cpus, t.core_thread_counts.map(|cores| cores.len()));
        }
        if logical > 0 { return (Some(logical), None); }
    }
    ((logical > 0).then_some(logical), physical)
}

pub fn inspect() -> HardwareInventory {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    {
        use sysinfo::{CpuRefreshKind, Gpus, MemoryRefreshKind, RefreshKind, System};
        let mut inventory = HardwareInventory {
            source: "desktop_native_partial",
            gpu_state: "unavailable",
            ..Default::default()
        };
        // Do not call new_all, refresh_all, or any process/user/network API.
        if let Ok(system) = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        ) {
            (inventory.logical_cpus, inventory.physical_cores) = processor_counts(&system);
            inventory.cpu_models = system.cpus().iter().filter_map(|cpu| label(cpu.brand())).collect();
            inventory.cpu_models.sort();
            inventory.cpu_models.dedup();
            inventory.cpu_models.truncate(16);
            (inventory.ram_total_bytes, inventory.ram_available_bytes) =
                memory(system.total_memory(), system.available_memory());
        }
        // GPU API is used for aggregate device inventory only. On unified-memory
        // or unsupported drivers, missing dedicated VRAM must stay unknown.
        if let Ok(gpus) = Gpus::new_with_refreshed_list() {
            inventory.gpu_state = "partial";
            for gpu in gpus.iter().take(32) {
                let total = gpu.total_memory().filter(|n| *n > 0);
                let used = gpu.used_memory().filter(|n| total.is_some_and(|t| *n <= t));
                inventory.gpus.push(GpuHint {
                    vendor: gpu.vendor().and_then(label),
                    model: gpu.model().and_then(label),
                    dedicated_memory_bytes: total,
                    used_dedicated_memory_bytes: used,
                });
            }
        }
        inventory
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        HardwareInventory { source: "unsupported", gpu_state: "unsupported", ..Default::default() }
    }
}

pub mod qwen4exp_workspace;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_class_holds_only_rounded_numbers() {
        let of = |cores, threads, bytes| Class::of(cores, threads, bytes)
            .map(|class| (class.cores, class.threads, class.memory_gib));
        assert_eq!(of(6, 12, (15 << 30) + 1), Some((8, 16, 16)));
        assert_eq!(of(16, 32, 64 << 30), Some((16, 32, 64)));
        assert_eq!(of(1, 1, 1), Some((1, 1, 1)));
        assert!(of(0, 1, 1).is_none() && of(1, 0, 1).is_none() && of(1, 1, 0).is_none());
        assert_eq!(of(96, 192, u64::MAX), Some((32, 64, 128)));
        assert!(Class::read().is_none_or(|class| class.cores <= class.threads));
    }

    #[test]
    fn memory_preserves_unknown_and_zero_available() {
        assert_eq!(memory(0, 0), (None, None));
        assert_eq!(memory(1024, 0), (Some(1024), Some(0)));
        assert_eq!(memory(1024, 1025), (Some(1024), None));
        assert_eq!(memory(1024, 512), (Some(1024), Some(512)));
    }
}
