//! R02.2: shared timed host observations and conservative CPU preflight.
//! Reuses H's resource arithmetic and R's existing safety thresholds.
//! No telemetry acquisition, resource mutation, actual admission or execution.

use super::{
    CgroupBudget, CpuReferenceSafety, HostSafetyReadback, HostSafetySample,
    SafetyRefusal, Stage, SwapCounters, WorkloadDevice, GIB,
};
use crate::hardware::resources::{
    CapacityComparison, CapacityProjection, MemoryPath, ResourceReserves,
    ResourceSnapshot, SwapTraffic, Timed,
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
    ClockRegression,
    MonitoringGap,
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
    swap_baseline: Timed<SwapTraffic>,
    disk_reserve: u64,
    reserved_threads: u32,
    allowed_threads: u64,
}

/// One CPU-only monitoring sequence. Its first refusal remains terminal for
/// this attempt. The independent supervisor still owns timing and cleanup.
pub struct CpuResourceMonitor {
    policy: CpuReferenceSafety,
    preflight: CpuPreflightReadback,
    last_now: Instant,
    last_swap: Timed<SwapTraffic>,
    valid_until: Instant,
    refusal: Option<HostResourceError>,
}

impl CpuResourceMonitor {
    pub(crate) fn current_valid_until(&self) -> Instant {
        // A refused monitor publishes no window: the last accepted sample time
        // is already past, so every caller's window check fails closed.
        if self.refusal.is_some() {
            return self.last_now;
        }
        self.valid_until
    }

    pub fn observe(
        &mut self,
        snapshot: &ResourceSnapshot,
        now: Instant,
    ) -> Result<SnapshotReadback, HostResourceError> {
        if let Some(refusal) = self.refusal {
            return Err(refusal);
        }
        match self.check_sample(snapshot, now) {
            Ok((readback, swap, valid_until)) => {
                self.last_now = now;
                self.last_swap = swap;
                self.valid_until = valid_until;
                Ok(readback)
            }
            Err(refusal) => {
                self.refusal = Some(refusal);
                Err(refusal)
            }
        }
    }

    fn check_sample(
        &self,
        snapshot: &ResourceSnapshot,
        now: Instant,
    ) -> Result<(SnapshotReadback, Timed<SwapTraffic>, Instant), HostResourceError> {
        if now < self.last_now {
            return Err(HostResourceError::ClockRegression);
        }
        if now.duration_since(self.last_now) > self.policy.maximum_age {
            return Err(HostResourceError::MonitoringGap);
        }
        let swap = fresh(snapshot.swap_traffic.as_ref(), now, self.policy.maximum_age, HostField::Swap)?;
        if swap.observed_at <= self.last_swap.observed_at {
            return Err(HostResourceError::SwapNotAdvanced);
        }
        if swap.value.input_bytes < self.last_swap.value.input_bytes
            || swap.value.output_bytes < self.last_swap.value.output_bytes
        {
            return Err(HostResourceError::Safety(SafetyRefusal::SwapCounterRegression));
        }
        let readback = self.policy.check_running_resources(
            snapshot, &self.preflight, WorkloadDevice::CpuOnly, now,
        )?;
        Ok((readback, swap.clone(), self.policy.sample_valid_until(snapshot, now)?))
    }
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

fn swap_counters(value: SwapTraffic) -> SwapCounters {
    SwapCounters { input_bytes: value.input_bytes, output_bytes: value.output_bytes }
}

/// As old as its oldest reading. A missing reading stays missing, never zero.
fn safety_sample(snapshot: &ResourceSnapshot) -> Option<HostSafetySample> {
    let (ram, pressure) = (snapshot.host_memory.as_ref(), snapshot.pressure.as_ref());
    let (thermal, swap) = (snapshot.thermal.as_ref(), snapshot.swap_traffic.as_ref());
    let observed_at = [ram.map(|v| v.observed_at), pressure.map(|v| v.observed_at),
        thermal.map(|v| v.observed_at), swap.map(|v| v.observed_at)].into_iter().flatten().min()?;
    Some(HostSafetySample {
        observed_at,
        ram_total_bytes: ram.map(|v| v.value.total_bytes),
        ram_available_bytes: ram.map(|v| v.value.available_bytes),
        cpu_max_millidegrees_c: thermal.and_then(|v| v.value.cpu_millidegrees_celsius),
        memory_some_hundredths: pressure.and_then(|v| v.value.memory_some).map(|p| p.get()),
        memory_full_hundredths: pressure.and_then(|v| v.value.memory_full).map(|p| p.get()),
        io_full_hundredths: pressure.and_then(|v| v.value.io_full).map(|p| p.get()),
        swap: swap.map(|v| swap_counters(v.value)),
    })
}

/// The host part of the supervisor's reading, for in-process work that has no
/// control group: memory, pressure, swap and CPU temperature. It cannot show
/// disk space, a CPU allowance or an enforced memory limit.
#[cfg(target_os = "linux")]
pub fn observe_host_safety(
    deadline: Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Option<HostSafetySample> {
    use crate::hardware::resources::{linux_cpu, linux_memory};
    let mut snapshot = linux_memory::observe_for_supervisor(deadline, cancel)?;
    snapshot.thermal = linux_cpu::thermal(deadline, cancel);
    safety_sample(&snapshot)
}

impl CpuReferenceSafety {
    // All six required observations have been validated at the same instant.
    // Keep this process-local bound outside the public readback struct.
    fn sample_valid_until(&self, snapshot: &ResourceSnapshot, now: Instant)
        -> Result<Instant, HostResourceError> {
        let oldest = fresh(snapshot.disk.as_ref(), now, self.maximum_age, HostField::Disk)?.observed_at
            .min(fresh(snapshot.eligible_logical_threads.as_ref(), now, self.maximum_age, HostField::Threads)?.observed_at)
            .min(fresh(snapshot.host_memory.as_ref(), now, self.maximum_age, HostField::Memory)?.observed_at)
            .min(fresh(snapshot.pressure.as_ref(), now, self.maximum_age, HostField::Pressure)?.observed_at)
            .min(fresh(snapshot.thermal.as_ref(), now, self.maximum_age, HostField::Thermal)?.observed_at)
            .min(fresh(snapshot.swap_traffic.as_ref(), now, self.maximum_age, HostField::Swap)?.observed_at);
        oldest.checked_add(self.maximum_age).ok_or(HostResourceError::MonitoringGap)
    }

    /// Begin an observational CPU sequence only after the whole preflight
    /// passes. The same policy and original swap ceiling apply to every poll.
    pub fn begin_cpu_monitor(
        self,
        snapshot: &ResourceSnapshot,
        budget: &CgroupBudget,
        disk: DiskBudget,
        now: Instant,
    ) -> Result<CpuResourceMonitor, HostResourceError> {
        let preflight = self.check_preflight_resources(
            snapshot, budget, disk, WorkloadDevice::CpuOnly, now,
        )?;
        let valid_until = self.sample_valid_until(snapshot, now)?;
        Ok(CpuResourceMonitor {
            policy: self,
            last_now: now,
            last_swap: preflight.swap_baseline.clone(),
            valid_until,
            preflight,
            refusal: None,
        })
    }

    /// Bridge independent H observation timestamps, without collapsing
    /// missing fields into zero or refreshing an old sample's timestamp.
    /// H owns the independently timed cumulative swap observation.
    fn monitor_snapshot(
        &self,
        snapshot: &ResourceSnapshot,
        now: Instant,
        stage: Stage,
        device: WorkloadDevice,
        preflight_swap: Option<SwapCounters>,
    ) -> Result<HostSafetyReadback, HostResourceError> {
        if device != WorkloadDevice::CpuOnly {
            return Err(HostResourceError::Safety(SafetyRefusal::AcceleratorUnverified));
        }
        fresh(snapshot.host_memory.as_ref(), now, self.maximum_age, HostField::Memory)?;
        fresh(snapshot.pressure.as_ref(), now, self.maximum_age, HostField::Pressure)?;
        fresh(snapshot.thermal.as_ref(), now, self.maximum_age, HostField::Thermal)?;
        fresh(snapshot.swap_traffic.as_ref(), now, self.maximum_age, HostField::Swap)?;
        let sample = safety_sample(snapshot).ok_or(HostResourceError::Missing(HostField::Memory))?;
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
        budget: &CgroupBudget,
        disk: DiskBudget,
        device: WorkloadDevice,
        now: Instant,
    ) -> Result<CpuPreflightReadback, HostResourceError> {
        let monitoring = self.monitor_snapshot(snapshot, now, Stage::BeforeLaunch, device, None)?;
        let disk_reserve = MIN_DISK_RESERVE.max(disk.minimum_reserve_bytes);
        // Both counts were bounded to MAX_CPUS by CgroupBudget::new.
        let reserved_threads = budget.reserved.len() as u32;
        let allowed_threads = budget.allowed.len() as u64;
        let observed = self.project_snapshot(
            snapshot, now, monitoring, disk_reserve, reserved_threads, allowed_threads,
            budget.memory_max_bytes, disk.additional_scratch_bytes,
        )?;
        let swap_baseline = fresh(snapshot.swap_traffic.as_ref(), now, self.maximum_age, HostField::Swap)?.clone();
        Ok(CpuPreflightReadback { observed, swap_baseline, disk_reserve, reserved_threads, allowed_threads })
    }

    /// Re-evaluate observed reserves while an already owned workload runs.
    /// Do not subtract its entire planned memory/scratch allocation again:
    /// current free capacity already accounts for consumption. This is only
    /// monitoring, not evidence that the actual cgroup enforces its ceiling.
    pub fn check_running_resources(
        &self,
        snapshot: &ResourceSnapshot,
        preflight: &CpuPreflightReadback,
        device: WorkloadDevice,
        now: Instant,
    ) -> Result<SnapshotReadback, HostResourceError> {
        let monitoring = self.monitor_snapshot(
            snapshot, now, Stage::Running, device, Some(swap_counters(preflight.swap_baseline.value)),
        )?;
        let swap = fresh(snapshot.swap_traffic.as_ref(), now, self.maximum_age, HostField::Swap)?;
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
pub(super) mod tests {
    use super::*;
    use crate::hardware::resources::{BasisPoints, ByteCapacity, PressureObservation, ThermalObservation};

    fn timed<T>(now: Instant, value: T) -> Timed<T> {
        Timed { observed_at: now, value }
    }

    fn swap(now: Instant) -> Timed<SwapTraffic> {
        timed(now, SwapTraffic { input_bytes: 100, output_bytes: 200 })
    }

    pub(in crate::supervision::linux_limits) fn snapshot(now: Instant) -> ResourceSnapshot {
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
            swap_traffic: Some(swap(now)),
            ..Default::default()
        }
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
        p: &CpuReferenceSafety, s: &ResourceSnapshot, now: Instant,
    ) -> Result<CpuPreflightReadback, HostResourceError> {
        p.check_preflight_resources(s, &budget(16 * GIB), disk(), WorkloadDevice::CpuOnly, now)
    }

    fn running_sample(now: Instant, input_delta: u64) -> ResourceSnapshot {
        let mut sample = snapshot(now);
        sample.swap_traffic = Some(timed(now, SwapTraffic {
            input_bytes: 100 + input_delta,
            output_bytes: 200,
        }));
        sample
    }

    fn monitor(now: Instant) -> CpuResourceMonitor {
        policy().begin_cpu_monitor(&snapshot(now), &budget(16 * GIB), disk(), now).unwrap()
    }

    #[test]
    fn a_new_sample_cannot_hide_a_lost_monitoring_interval() {
        let start = Instant::now();
        let mut watcher = monitor(start);
        let first = start + Duration::from_secs(2);
        assert!(watcher.observe(&running_sample(first, 1), first).is_ok());
        let late = first + Duration::from_secs(2) + Duration::from_nanos(1);
        assert_eq!(watcher.observe(&running_sample(late, 2), late), Err(HostResourceError::MonitoringGap));
        let next = late + Duration::from_millis(100);
        assert_eq!(watcher.observe(&running_sample(next, 3), next), Err(HostResourceError::MonitoringGap));
    }

    #[test]
    fn publication_expires_with_the_oldest_required_observation() {
        let start = Instant::now();
        let now = start + Duration::from_secs(1);
        let oldest = start + Duration::from_millis(100);
        for field in 0..6 {
            let mut monitor = monitor(start);
            let mut sample = running_sample(now, 1);
            match field {
                0 => sample.host_memory.as_mut().unwrap().observed_at = oldest,
                1 => sample.pressure.as_mut().unwrap().observed_at = oldest,
                2 => sample.thermal.as_mut().unwrap().observed_at = oldest,
                3 => sample.swap_traffic.as_mut().unwrap().observed_at = oldest,
                4 => sample.disk.as_mut().unwrap().observed_at = oldest,
                5 => sample.eligible_logical_threads.as_mut().unwrap().observed_at = oldest,
                _ => unreachable!(),
            }
            let readback = monitor.observe(&sample, now).unwrap();
            assert_eq!(monitor.current_valid_until(), oldest + Duration::from_secs(2));
            // Compile-time check: the readback keeps exactly its original two
            // fields, so existing callers need no change. Adding one fails here.
            let SnapshotReadback { monitoring: _, capacity: _ } = readback;
        }
    }

    #[test]
    fn monitor_refuses_replayed_swap_even_while_the_sample_is_fresh() {
        let start = Instant::now();
        let first = start + Duration::from_secs(1);
        let second = start + Duration::from_secs(2);
        let next = start + Duration::from_secs(3);
        let mut monitor = monitor(start);
        assert!(monitor.observe(&running_sample(first, 8), first).is_ok());
        let running = running_sample(second, 9);
        assert!(monitor.observe(&running, second).is_ok());
        assert_eq!(
            monitor.observe(&running, next),
            Err(HostResourceError::SwapNotAdvanced),
        );
        assert_eq!(
            monitor.observe(&running_sample(next, 10), next),
            Err(HostResourceError::SwapNotAdvanced),
        );
    }

    #[test]
    fn monitor_checks_both_last_counter_and_original_cumulative_bound() {
        let start = Instant::now();
        let first = start + Duration::from_secs(1);
        let next = start + Duration::from_secs(2);
        let mut regression = monitor(start);
        assert!(regression.observe(&running_sample(first, 8), first).is_ok());
        assert_eq!(regression.observe(&running_sample(next, 7), next),
            Err(HostResourceError::Safety(SafetyRefusal::SwapCounterRegression)));
        let mut cumulative = monitor(start);
        let limit = 64 * 1024 * 1024;
        assert!(cumulative.observe(&running_sample(first, limit - 1), first).is_ok());
        assert_eq!(cumulative.observe(&running_sample(next, limit + 1), next),
            Err(HostResourceError::Safety(SafetyRefusal::SwapActivity)));
    }

    #[test]
    fn monitor_latches_missing_telemetry_and_rejects_clock_regression() {
        let start = Instant::now();
        let first = start + Duration::from_secs(1);
        let next = start + Duration::from_secs(2);
        let mut missing = monitor(start);
        assert!(missing.observe(&running_sample(first, 8), first).is_ok());
        let mut sample = running_sample(next, 9);
        sample.thermal = None;
        let refusal = HostResourceError::Missing(HostField::Thermal);
        assert_eq!(missing.observe(&sample, next), Err(refusal));
        assert_eq!(missing.observe(&running_sample(next, 9), next), Err(refusal));
        assert_eq!(missing.current_valid_until(), first);
        let mut clock = monitor(start);
        assert!(clock.observe(&running_sample(first, 8), next).is_ok());
        assert_eq!(clock.observe(&running_sample(first, 9), first), Err(HostResourceError::ClockRegression));
    }

    #[test]
    fn preflight_checks_full_memory_ceiling_and_exact_disk_thread_reserves() {
        let now = Instant::now();
        let p = policy();
        let s = snapshot(now);
        let observed = preflight(&p, &s, now).unwrap();
        assert_eq!(observed.observed.capacity.disk.compare(6 * GIB), CapacityComparison::WithinReportedCapacity);
        assert_eq!(observed.observed.capacity.logical_threads.compare(2), CapacityComparison::WithinReportedCapacity);
        assert!(matches!(p.check_preflight_resources(
            &s, &budget(24 * GIB), disk(), WorkloadDevice::CpuOnly, now,
        ), Err(HostResourceError::Capacity(HostField::Memory, CapacityComparison::Insufficient))));
        assert!(matches!(p.check_preflight_resources(
            &s, &budget(16 * GIB),
            DiskBudget { additional_scratch_bytes: 6 * GIB + 1, ..disk() },
            WorkloadDevice::CpuOnly, now,
        ), Err(HostResourceError::Capacity(HostField::Disk, CapacityComparison::Insufficient))));
        let mut fewer = snapshot(now);
        fewer.eligible_logical_threads = Some(timed(now, 3));
        assert!(matches!(preflight(&p, &fewer, now),
            Err(HostResourceError::Capacity(HostField::Threads, CapacityComparison::Insufficient))));
    }

    #[test]
    fn independent_observation_timestamps_cannot_be_refreshed_by_other_fields() {
        let now = Instant::now();
        let p = policy();
        let mut s = snapshot(now);
        s.pressure.as_mut().unwrap().observed_at = now - Duration::from_secs(2);
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::StaleOrFuture(HostField::Pressure))));
        let mut s = snapshot(now);
        s.thermal.as_mut().unwrap().observed_at = now + Duration::from_secs(1);
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::StaleOrFuture(HostField::Thermal))));
        let mut s = snapshot(now);
        s.disk.as_mut().unwrap().observed_at = now - Duration::from_secs(3);
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::StaleOrFuture(HostField::Disk))));
        let mut s = snapshot(now);
        s.swap_traffic = Some(swap(now - Duration::from_secs(2)));
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::StaleOrFuture(HostField::Swap))));
    }

    #[test]
    fn missing_invalid_and_partial_telemetry_refuses_instead_of_zero_filling() {
        let now = Instant::now();
        let p = policy();
        let mut s = snapshot(now);
        s.swap_traffic = None;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Missing(HostField::Swap))));
        let mut s = snapshot(now);
        s.disk = None;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Missing(HostField::Disk))));
        let mut s = snapshot(now);
        s.eligible_logical_threads = None;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Missing(HostField::Threads))));
        let mut s = snapshot(now);
        s.pressure.as_mut().unwrap().value.memory_full = None;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Safety(SafetyRefusal::MissingPressure))));
        let mut s = snapshot(now);
        s.host_memory.as_mut().unwrap().value.available_bytes = 65 * GIB;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Safety(SafetyRefusal::InvalidRam))));
        let mut s = snapshot(now);
        s.disk.as_mut().unwrap().value.total_bytes = 0;
        assert!(matches!(preflight(&p, &s, now),
            Err(HostResourceError::Capacity(HostField::Disk, CapacityComparison::Unknown))));
    }

    #[test]
    fn running_reserve_does_not_double_count_planned_allocation() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let p = policy();
        let baseline = preflight(&p, &snapshot(now), now).unwrap();
        let mut running = snapshot(later);
        running.host_memory.as_mut().unwrap().value.available_bytes = 12 * GIB;
        running.disk.as_mut().unwrap().value.available_bytes = 3 * GIB;
        running.thermal.as_mut().unwrap().value.cpu_millidegrees_celsius = Some(80_000);
        assert!(p.check_running_resources(&running, &baseline, WorkloadDevice::CpuOnly, later).is_ok());
        running.host_memory.as_mut().unwrap().value.available_bytes = 8 * GIB;
        assert!(matches!(p.check_running_resources(&running, &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::Safety(SafetyRefusal::RamReserve))));
    }

    #[test]
    fn running_requires_new_swap_observation_and_preserves_existing_stop_threshold() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let p = policy();
        let baseline = preflight(&p, &snapshot(now), now).unwrap();
        let mut s = snapshot(later);
        s.swap_traffic = Some(swap(now));
        assert!(matches!(p.check_running_resources(&s, &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::SwapNotAdvanced)));
        s.swap_traffic = Some(timed(later, SwapTraffic { input_bytes: 99, output_bytes: 200 }));
        assert!(matches!(p.check_running_resources(&s, &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::Safety(SafetyRefusal::SwapCounterRegression))));
        let limit = 64 * 1024 * 1024;
        s.swap_traffic = Some(timed(later, SwapTraffic { input_bytes: 100 + limit, output_bytes: 200 }));
        assert!(p.check_running_resources(&s, &baseline, WorkloadDevice::CpuOnly, later).is_ok());
        s.swap_traffic = Some(timed(later, SwapTraffic { input_bytes: 100 + limit, output_bytes: 201 }));
        assert!(matches!(p.check_running_resources(&s, &baseline, WorkloadDevice::CpuOnly, later),
            Err(HostResourceError::Safety(SafetyRefusal::SwapActivity))));
    }

    #[test]
    fn explicit_accelerator_request_never_becomes_cpu_fallback() {
        let now = Instant::now();
        let p = policy();
        assert!(matches!(p.check_preflight_resources(
            &snapshot(now), &budget(16 * GIB), disk(), WorkloadDevice::AcceleratorRequested, now,
        ), Err(HostResourceError::Safety(SafetyRefusal::AcceleratorUnverified))));
    }
}
