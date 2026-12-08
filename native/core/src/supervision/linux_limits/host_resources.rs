//! R02.2: shared timed host observations and conservative CPU preflight.
//! Reuses H's resource arithmetic and R's existing safety thresholds.
//! No telemetry acquisition, resource mutation, actual admission or execution.

use super::{
    CgroupBudget, CpuReferenceSafety, HostSafetyReadback, HostSafetySample,
    SafetyRefusal, Stage, SwapCounters, WorkloadDevice, GIB,
};
use crate::hardware::resources::{
    CapacityComparison, CapacityProjection, MemoryPath, ResourceReserves,
    ResourceSnapshot, Timed,
};
use std::time::{Duration, Instant};

const MIN_DISK_RESERVE: u64 = 2 * GIB;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostField {
    Memory,
    Pressure,
    Thermal,
    Swap,
    Disk,
    Threads,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostResourceError {
    Missing(HostField),
    StaleOrFuture(HostField),
    Safety(SafetyRefusal),
    Capacity(HostField, CapacityComparison),
    SwapNotAdvanced,
}

/// Additional scratch bytes expected before launch, not already-used bytes.
/// The minimum free-storage reserve cannot be lower than the existing
/// Python reference's 2 GiB. Values must come from the trusted planner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiskBudget {
    pub minimum_reserve_bytes: u64,
    pub additional_scratch_bytes: u64,
}

/// Observational comparison only, not a grant to launch or mutate a workload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotReadback {
    pub monitoring: HostSafetyReadback,
    pub capacity: CapacityProjection,
}

/// Retains the exact preflight swap baseline and capacity bounds for a later
/// CPU monitoring comparison. Not an admission token, ownership proof or
/// persistent recovery record. Only the trusted native supervisor may supply
/// actual, independently acquired observations and select the scope.
pub struct CpuPreflightReadback {
    pub observed: SnapshotReadback,
    swap_baseline: Timed<SwapCounters>,
    disk_reserve: u64,
    reserved_threads: u32,
    allowed_threads: u64,
}

fn fresh<'a, T>(
    sample: Option<&'a Timed<T>>,
    now: Instant,
    maximum_age: Duration,
    field: HostField,
) -> Result<&'a Timed<T>, HostResourceError> {
    let sample = sample.ok_or(HostResourceError::Missing(field))?;
    sample.fresh(now, maximum_age).ok_or(HostResourceError::StaleOrFuture(field))?;
    Ok(sample)
}

fn within(comparison: CapacityComparison, field: HostField) -> Result<(), HostResourceError> {
    match comparison {
        CapacityComparison::WithinReportedCapacity => Ok(()),
        _ => Err(HostResourceError::Capacity(field, comparison)),
    }
}

impl CpuReferenceSafety {
    /// Bridge independent H observation timestamps, without collapsing
    /// missing fields into zero or refreshing an old sample's timestamp.
    /// Swap remains a separately timed existing R observation until H's
    /// proposed swap_traffic field is actually integrated.
    fn monitor_snapshot(
        &self,
        snapshot: &ResourceSnapshot,
        swap: Option<&Timed<SwapCounters>>,
        now: Instant,
        stage: Stage,
        device: WorkloadDevice,
        preflight_swap: Option<SwapCounters>,
    ) -> Result<HostSafetyReadback, HostResourceError> {
        if device != WorkloadDevice::CpuOnly {
            return Err(HostResourceError::Safety(SafetyRefusal::AcceleratorUnverified));
        }
        let ram = fresh(snapshot.host_memory.as_ref(), now, self.maximum_age, HostField::Memory)?;
        let pressure = fresh(snapshot.pressure.as_ref(), now, self.maximum_age, HostField::Pressure)?;
        let thermal = fresh(snapshot.thermal.as_ref(), now, self.maximum_age, HostField::Thermal)?;
        let swap = fresh(swap, now, self.maximum_age, HostField::Swap)?;
        let oldest = ram.observed_at.min(pressure.observed_at)
            .min(thermal.observed_at).min(swap.observed_at);
        let sample = HostSafetySample {
            observed_at: oldest,
            ram_total_bytes: Some(ram.value.total_bytes),
            ram_available_bytes: Some(ram.value.available_bytes),
            cpu_max_millidegrees_c: thermal.value.cpu_millidegrees_celsius,
            memory_some_hundredths: pressure.value.memory_some.map(|p| p.get()),
            memory_full_hundredths: pressure.value.memory_full.map(|p| p.get()),
            io_full_hundredths: pressure.value.io_full.map(|p| p.get()),
            swap: Some(swap.value),
        };
        self.check(&sample, now, stage, device, preflight_swap)
            .map_err(HostResourceError::Safety)
    }

    fn project_snapshot(
        &self,
        snapshot: &ResourceSnapshot,
        now: Instant,
        monitoring: HostSafetyReadback,
        disk_reserve: u64,
        reserved_threads: u32,
        allowed_threads: u64,
        additional_memory: u64,
        additional_disk: u64,
    ) -> Result<SnapshotReadback, HostResourceError> {
        // Explicit missing/stale checks; the H projection handles invalid
        // capacities and checked subtraction without duplicating arithmetic.
        fresh(snapshot.disk.as_ref(), now, self.maximum_age, HostField::Disk)?;
        fresh(snapshot.eligible_logical_threads.as_ref(), now, self.maximum_age, HostField::Threads)?;
        let capacity = snapshot.project_capacity(
            now,
            self.maximum_age,
            ResourceReserves {
                host_bytes: monitoring.required_ram_reserve_bytes,
                dedicated_accelerator_bytes: 0,
                disk_bytes: disk_reserve,
                logical_threads: reserved_threads,
            },
            MemoryPath::CpuOnly,
        );
        within(capacity.compare_memory(additional_memory, 0), HostField::Memory)?;
        within(capacity.disk.compare(additional_disk), HostField::Disk)?;
        within(capacity.logical_threads.compare(allowed_threads), HostField::Threads)?;
        Ok(SnapshotReadback { monitoring, capacity })
    }

    /// Check that the *entire* planned cgroup memory ceiling fits after the
    /// existing host reserve, before an owned workload starts. CPU capacity
    /// is only a count comparison: H must separately establish the allowed
    /// CPU identities, complete physical-core reserve and scope membership.
    pub fn check_preflight_resources(
        &self,
        snapshot: &ResourceSnapshot,
        swap: Option<&Timed<SwapCounters>>,
        budget: &CgroupBudget,
        disk: DiskBudget,
        device: WorkloadDevice,
        now: Instant,
    ) -> Result<CpuPreflightReadback, HostResourceError> {
        let monitoring = self.monitor_snapshot(snapshot, swap, now, Stage::BeforeLaunch, device, None)?;
        let disk_reserve = MIN_DISK_RESERVE.max(disk.minimum_reserve_bytes);
        // Both counts were bounded to MAX_CPUS by CgroupBudget::new.
        let reserved_threads = budget.reserved_cpu_count as u32;
        let allowed_threads = budget.allowed.len() as u64;
        let observed = self.project_snapshot(
            snapshot, now, monitoring, disk_reserve, reserved_threads, allowed_threads,
            budget.memory_max_bytes, disk.additional_scratch_bytes,
        )?;
        let swap_baseline = fresh(swap, now, self.maximum_age, HostField::Swap)?.clone();
        Ok(CpuPreflightReadback { observed, swap_baseline, disk_reserve, reserved_threads, allowed_threads })
    }

    /// Re-evaluate observed reserves while an already owned workload runs.
    /// Do not subtract its entire planned memory/scratch allocation again:
    /// current free capacity already accounts for consumption. This is only
    /// monitoring, not evidence that the actual cgroup enforces its ceiling.
    pub fn check_running_resources(
        &self,
        snapshot: &ResourceSnapshot,
        swap: Option<&Timed<SwapCounters>>,
        preflight: &CpuPreflightReadback,
        device: WorkloadDevice,
        now: Instant,
    ) -> Result<SnapshotReadback, HostResourceError> {
        let monitoring = self.monitor_snapshot(
            snapshot, swap, now, Stage::Running, device, Some(preflight.swap_baseline.value),
        )?;
        let swap = fresh(swap, now, self.maximum_age, HostField::Swap)?;
        if swap.observed_at <= preflight.swap_baseline.observed_at {
            return Err(HostResourceError::SwapNotAdvanced);
        }
        self.project_snapshot(
            snapshot, now, monitoring, preflight.disk_reserve, preflight.reserved_threads,
            preflight.allowed_threads, 0, 0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::resources::{BasisPoints, ByteCapacity, PressureObservation, ThermalObservation};

    fn timed<T>(now: Instant, value: T) -> Timed<T> {
        Timed { observed_at: now, value }
    }

    fn snapshot(now: Instant) -> ResourceSnapshot {
        ResourceSnapshot {
            host_memory: Some(timed(now, ByteCapacity { total_bytes: 64 * GIB, available_bytes: 32 * GIB })),
            disk: Some(timed(now, ByteCapacity { total_bytes: 32 * GIB, available_bytes: 8 * GIB })),
            eligible_logical_threads: Some(timed(now, 4)),
            pressure: Some(timed(now, PressureObservation {
                memory_some: BasisPoints::new(100),
                memory_full: BasisPoints::new(10),
                io_full: BasisPoints::new(20),
            })),
            thermal: Some(timed(now, ThermalObservation {
                cpu_millidegrees_celsius: Some(70_000),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    fn swap(now: Instant) -> Timed<SwapCounters> {
        timed(now, SwapCounters { input_bytes: 100, output_bytes: 200 })
    }

    fn policy() -> CpuReferenceSafety {
        CpuReferenceSafety::new(0, Duration::from_secs(2)).unwrap()
    }

    fn budget(bytes: u64) -> CgroupBudget {
        CgroupBudget::new(bytes, 200_000, 100_000, 32, &[0, 1], &[2, 3]).unwrap()
    }

    fn disk() -> DiskBudget {
        DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 6 * GIB }
    }

    fn preflight(
        p: &CpuReferenceSafety, s: &ResourceSnapshot, swap: Option<&Timed<SwapCounters>>,
        now: Instant,
    ) -> Result<CpuPreflightReadback, HostResourceError> {
        p.check_preflight_resources(s, swap, &budget(16 * GIB), disk(), WorkloadDevice::CpuOnly, now)
    }

    #[test]
    fn preflight_checks_full_memory_ceiling_and_exact_disk_thread_reserves() {
        let now = Instant::now();
        let p = policy();
        let s = snapshot(now);
        let sw = swap(now);
        let observed = preflight(&p, &s, Some(&sw), now).unwrap();
        assert_eq!(observed.observed.capacity.disk.compare(6 * GIB), CapacityComparison::WithinReportedCapacity);
        assert_eq!(observed.observed.capacity.logical_threads.compare(2), CapacityComparison::WithinReportedCapacity);
        assert!(matches!(p.check_preflight_resources(
            &s, Some(&sw), &budget(24 * GIB), disk(), WorkloadDevice::CpuOnly, now,
        ), Err(HostResourceError::Capacity(HostField::Memory, CapacityComparison::Insufficient))));
        assert!(matches!(p.check_preflight_resources(
            &s, Some(&sw), &budget(16 * GIB),
            DiskBudget { additional_scratch_bytes: 6 * GIB + 1, ..disk() },
            WorkloadDevice::CpuOnly, now,
        ), Err(HostResourceError::Capacity(HostField::Disk, CapacityComparison::Insufficient))));
        let mut fewer = snapshot(now);
        fewer.eligible_logical_threads = Some(timed(now, 3));
        assert!(matches!(preflight(&p, &fewer, Some(&sw), now),
            Err(HostResourceError::Capacity(HostField::Threads, CapacityComparison::Insufficient))));
    }

    #[test]
    fn independent_observation_timestamps_cannot_be_refreshed_by_other_fields() {
        let now = Instant::now();
        let p = policy();
        let sw = swap(now);
        let mut s = snapshot(now);
        s.pressure.as_mut().unwrap().observed_at = now - Duration::from_secs(2);
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::StaleOrFuture(HostField::Pressure))));
        let mut s = snapshot(now);
        s.thermal.as_mut().unwrap().observed_at = now + Duration::from_secs(1);
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::StaleOrFuture(HostField::Thermal))));
        let mut s = snapshot(now);
        s.disk.as_mut().unwrap().observed_at = now - Duration::from_secs(3);
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::StaleOrFuture(HostField::Disk))));
        let old_swap = swap(now - Duration::from_secs(2));
        assert!(matches!(preflight(&p, &snapshot(now), Some(&old_swap), now),
            Err(HostResourceError::StaleOrFuture(HostField::Swap))));
    }

    #[test]
    fn missing_invalid_and_partial_telemetry_refuses_instead_of_zero_filling() {
        let now = Instant::now();
        let p = policy();
        let sw = swap(now);
        assert!(matches!(preflight(&p, &snapshot(now), None, now),
            Err(HostResourceError::Missing(HostField::Swap))));
        let mut s = snapshot(now);
        s.disk = None;
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::Missing(HostField::Disk))));
        let mut s = snapshot(now);
        s.eligible_logical_threads = None;
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::Missing(HostField::Threads))));
        let mut s = snapshot(now);
        s.pressure.as_mut().unwrap().value.memory_full = None;
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::Safety(SafetyRefusal::MissingPressure))));
        let mut s = snapshot(now);
        s.host_memory.as_mut().unwrap().value.available_bytes = 65 * GIB;
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::Safety(SafetyRefusal::InvalidRam))));
        let mut s = snapshot(now);
        s.disk.as_mut().unwrap().value.total_bytes = 0;
        assert!(matches!(preflight(&p, &s, Some(&sw), now),
            Err(HostResourceError::Capacity(HostField::Disk, CapacityComparison::Unknown))));
    }

    #[test]
    fn running_reserve_does_not_double_count_planned_allocation() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let p = policy();
        let baseline = preflight(&p, &snapshot(now), Some(&swap(now)), now).unwrap();
        let mut running = snapshot(later);
        running.host_memory.as_mut().unwrap().value.available_bytes = 12 * GIB;
        running.disk.as_mut().unwrap().value.available_bytes = 3 * GIB;
        running.thermal.as_mut().unwrap().value.cpu_millidegrees_celsius = Some(80_000);
        assert!(p.check_running_resources(
            &running, Some(&swap(later)), &baseline, WorkloadDevice::CpuOnly, later,
        ).is_ok());
        running.host_memory.as_mut().unwrap().value.available_bytes = 8 * GIB;
        assert!(matches!(p.check_running_resources(
            &running, Some(&swap(later)), &baseline, WorkloadDevice::CpuOnly, later,
        ), Err(HostResourceError::Safety(SafetyRefusal::RamReserve))));
    }

    #[test]
    fn running_requires_new_swap_observation_and_preserves_existing_stop_threshold() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let p = policy();
        let sw = swap(now);
        let baseline = preflight(&p, &snapshot(now), Some(&sw), now).unwrap();
        let s = snapshot(later);
        assert!(matches!(p.check_running_resources(&s, Some(&sw), &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::SwapNotAdvanced)));
        let reset = timed(later, SwapCounters { input_bytes: 99, output_bytes: 200 });
        assert!(matches!(p.check_running_resources(&s, Some(&reset), &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::Safety(SafetyRefusal::SwapCounterRegression))));
        let limit = 64 * 1024 * 1024;
        let at_limit = timed(later, SwapCounters { input_bytes: 100 + limit, output_bytes: 200 });
        assert!(p.check_running_resources(&s, Some(&at_limit), &baseline, WorkloadDevice::CpuOnly, later).is_ok());
        let excessive = timed(later, SwapCounters { input_bytes: 100 + limit, output_bytes: 201 });
        assert!(matches!(p.check_running_resources(&s, Some(&excessive), &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::Safety(SafetyRefusal::SwapActivity))));
    }

    #[test]
    fn explicit_accelerator_request_never_becomes_cpu_fallback() {
        let now = Instant::now();
        let p = policy();
        assert!(matches!(p.check_preflight_resources(
            &snapshot(now), Some(&swap(now)), &budget(16 * GIB), disk(),
            WorkloadDevice::AcceleratorRequested, now,
        ), Err(HostResourceError::Safety(SafetyRefusal::AcceleratorUnverified))));
    }
}
