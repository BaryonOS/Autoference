//! Timed resource observations and arithmetic. Linux source adapters are
//! separate from the portable projection. No observation authorizes admission.

use std::time::{Duration, Instant};

pub mod linux_text;
#[cfg(target_os = "linux")]
pub mod linux_memory;
#[cfg(target_os = "linux")]
pub(crate) mod linux_cpu;

/// Monotonic, process-local observation time. No persistent timestamp or
/// identifying host/device information. Future or expired values are unknown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Timed<T> {
    pub observed_at: Instant,
    pub value: T,
}

impl<T> Timed<T> {
    pub fn fresh(&self, now: Instant, max_age: Duration) -> Option<&T> {
        (now.checked_duration_since(self.observed_at)? < max_age).then_some(&self.value)
    }
}

/// One reported capacity pool. Units are bytes; zero available is valid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ByteCapacity {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

/// A future reviewed adapter must establish this association for the
/// selected execution target. PCI IDs, VRAM/GTT labels and discovery
/// hints cannot classify the physical memory relationship.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AcceleratorMemory {
    Dedicated(ByteCapacity),
    UnifiedWithHost,
    Unverified,
}

/// Hundredths of a percent, not a fraction or instantaneous utilization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BasisPoints(u16);

impl BasisPoints {
    pub fn new(value: u16) -> Option<Self> {
        (value <= 10_000).then_some(Self(value))
    }
    pub fn get(self) -> u16 { self.0 }
}

/// Pressure fields are independent reported values for a future, explicitly
/// defined sampling interval. Missing fields are not zero pressure.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PressureObservation {
    pub memory_some: Option<BasisPoints>,
    pub memory_full: Option<BasisPoints>,
    pub io_full: Option<BasisPoints>,
}

/// Cumulative reported swap traffic in bytes, not a delta or activity judgment.
/// Counter regression and workload-stage policy belong to the supervisor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SwapTraffic {
    pub input_bytes: u64,
    pub output_bytes: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ThermalObservation {
    pub cpu_millidegrees_celsius: Option<i32>,
    pub accelerator_millidegrees_celsius: Option<i32>,
    pub storage_millidegrees_celsius: Option<i32>,
}

/// Host and accelerator power may describe overlapping measurement scopes;
/// these values must not be added without an established measurement boundary.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PowerObservation {
    pub host_milliwatts: Option<u64>,
    pub accelerator_milliwatts: Option<u64>,
}

/// Each observation expires independently. No raw device/path/process IDs,
/// and no implication that all values were sampled atomically. Live collection
/// and verified target association are deliberately outside this fixture slice.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ResourceSnapshot {
    pub host_memory: Option<Timed<ByteCapacity>>,
    pub selected_accelerator_memory: Option<Timed<AcceleratorMemory>>,
    /// Capacity of the specifically approved output/model storage scope.
    pub disk: Option<Timed<ByteCapacity>>,
    /// Allowed logical threads, not the machine's installed CPU count.
    pub eligible_logical_threads: Option<Timed<u32>>,
    pub pressure: Option<Timed<PressureObservation>>,
    pub swap_traffic: Option<Timed<SwapTraffic>>,
    pub thermal: Option<Timed<ThermalObservation>>,
    pub power: Option<Timed<PowerObservation>>,
}

fn fresh<T>(sample: &Option<Timed<T>>, now: Instant, max_age: Duration) -> Option<&T> {
    sample.as_ref()?.fresh(now, max_age)
}

/// Explicit inputs from a future reviewed policy. No default thresholds or
/// changes to the existing independent Python/native guard. For unified
/// memory host_bytes must cover the entire shared-pool reserve; the dedicated
/// reserve is meaningful only for a separately established dedicated pool.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceReserves {
    pub host_bytes: u64,
    pub dedicated_accelerator_bytes: u64,
    pub disk_bytes: u64,
    pub logical_threads: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReservedCapacity {
    Unknown,
    BelowReserve,
    Available(u64),
}

fn subtract_reserve(available: Option<u64>, reserve: u64) -> ReservedCapacity {
    match available {
        None => ReservedCapacity::Unknown,
        Some(value) => match value.checked_sub(reserve) {
            Some(remaining) => ReservedCapacity::Available(remaining),
            None => ReservedCapacity::BelowReserve,
        },
    }
}

fn bytes_after_reserve(sample: Option<&ByteCapacity>, reserve: u64) -> ReservedCapacity {
    let available = sample.filter(|s| s.total_bytes > 0 && s.available_bytes <= s.total_bytes)
        .map(|s| s.available_bytes);
    subtract_reserve(available, reserve)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryPath {
    CpuOnly,
    SelectedAccelerator,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AcceleratorBudget {
    NotRequested,
    Unknown,
    Dedicated(ReservedCapacity),
    SharedHost,
}

/// Only arithmetic capacity after explicitly supplied reserves; never an
/// admission or verified advisor evidence object. Pressure, thermal and power
/// are not evaluated here and are still mandatory where required by the guard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapacityProjection {
    pub host: ReservedCapacity,
    pub accelerator: AcceleratorBudget,
    pub disk: ReservedCapacity,
    /// Available value is a count of allowed logical threads, not bytes.
    pub logical_threads: ReservedCapacity,
}

impl ResourceSnapshot {
    pub fn project_capacity(
        &self, now: Instant, max_age: Duration, reserves: ResourceReserves, path: MemoryPath,
    ) -> CapacityProjection {
        let host = bytes_after_reserve(fresh(&self.host_memory, now, max_age), reserves.host_bytes);
        let accelerator = match path {
            MemoryPath::CpuOnly => AcceleratorBudget::NotRequested,
            MemoryPath::SelectedAccelerator => {
                match fresh(&self.selected_accelerator_memory, now, max_age) {
                    Some(AcceleratorMemory::Dedicated(sample)) =>
                        AcceleratorBudget::Dedicated(bytes_after_reserve(Some(sample), reserves.dedicated_accelerator_bytes)),
                    Some(AcceleratorMemory::UnifiedWithHost) => AcceleratorBudget::SharedHost,
                    _ => AcceleratorBudget::Unknown,
                }
            }
        };
        CapacityProjection {
            host, accelerator,
            disk: bytes_after_reserve(fresh(&self.disk, now, max_age), reserves.disk_bytes),
            logical_threads: subtract_reserve(
                fresh(&self.eligible_logical_threads, now, max_age).map(|&v| u64::from(v)),
                u64::from(reserves.logical_threads),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapacityComparison {
    Unknown,
    Insufficient,
    WithinReportedCapacity,
}

impl ReservedCapacity {
    pub fn compare(self, required: u64) -> CapacityComparison {
        match self {
            Self::Unknown => CapacityComparison::Unknown,
            Self::BelowReserve => CapacityComparison::Insufficient,
            Self::Available(value) if required <= value => CapacityComparison::WithinReportedCapacity,
            Self::Available(_) => CapacityComparison::Insufficient,
        }
    }
}

impl CapacityProjection {
    /// Compare only memory capacity. Unified memory consumes one shared host
    /// budget, never two additive pools. An accelerator request cannot become
    /// a CPU-only fallback silently. CPU, disk, quality, pressure, thermal,
    /// power, locality and independent safety remain separate decisions.
    pub fn compare_memory(&self, host_bytes: u64, accelerator_bytes: u64) -> CapacityComparison {
        use CapacityComparison::*;
        match self.accelerator {
            AcceleratorBudget::NotRequested => {
                if accelerator_bytes != 0 { Insufficient }
                else { self.host.compare(host_bytes) }
            }
            AcceleratorBudget::Unknown => {
                if self.host.compare(host_bytes) == Insufficient { Insufficient }
                else { Unknown }
            }
            AcceleratorBudget::SharedHost => {
                match host_bytes.checked_add(accelerator_bytes) {
                    Some(total) => self.host.compare(total),
                    None => Insufficient,
                }
            }
            AcceleratorBudget::Dedicated(device) => {
                match (self.host.compare(host_bytes), device.compare(accelerator_bytes)) {
                    (Insufficient, _) | (_, Insufficient) => Insufficient,
                    (WithinReportedCapacity, WithinReportedCapacity) => WithinReportedCapacity,
                    _ => Unknown,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AGE: Duration = Duration::from_secs(2);
    fn timed<T>(now: Instant, value: T) -> Option<Timed<T>> {
        Some(Timed { observed_at: now, value })
    }
    fn capacity(total_bytes: u64, available_bytes: u64) -> ByteCapacity {
        ByteCapacity { total_bytes, available_bytes }
    }
    fn reserves() -> ResourceReserves {
        ResourceReserves { host_bytes: 20, dedicated_accelerator_bytes: 10,
            disk_bytes: 5, logical_threads: 2 }
    }
    fn snapshot(now: Instant) -> ResourceSnapshot {
        ResourceSnapshot {
            host_memory: timed(now, capacity(100, 80)),
            disk: timed(now, capacity(1000, 100)),
            eligible_logical_threads: timed(now, 8),
            ..Default::default()
        }
    }

    #[test]
    fn exact_reserve_zero_remaining_and_invalid_samples_are_distinct() {
        assert_eq!(bytes_after_reserve(Some(&capacity(100, 20)), 20), ReservedCapacity::Available(0));
        assert_eq!(bytes_after_reserve(Some(&capacity(100, 19)), 20), ReservedCapacity::BelowReserve);
        assert_eq!(bytes_after_reserve(Some(&capacity(100, 0)), 0), ReservedCapacity::Available(0));
        assert_eq!(bytes_after_reserve(Some(&capacity(100, 101)), 0), ReservedCapacity::Unknown);
        assert_eq!(bytes_after_reserve(Some(&capacity(0, 0)), 0), ReservedCapacity::Unknown);
        assert_eq!(bytes_after_reserve(None, 0), ReservedCapacity::Unknown);
    }

    #[test]
    fn missing_future_expired_and_zero_age_are_not_current_observations() {
        let now = Instant::now();
        let mut s = snapshot(now);
        s.host_memory = timed(now + AGE, capacity(100, 100));
        s.thermal = timed(now, ThermalObservation { cpu_millidegrees_celsius: Some(50_000),
            ..Default::default() });
        let p = s.project_capacity(now, AGE, reserves(), MemoryPath::CpuOnly);
        assert_eq!(p.host, ReservedCapacity::Unknown);
        assert_eq!(p.disk, ReservedCapacity::Available(95));
        assert_eq!(p.logical_threads, ReservedCapacity::Available(6));
        let p = s.project_capacity(now + AGE, AGE, reserves(), MemoryPath::CpuOnly);
        assert_eq!(p.disk, ReservedCapacity::Unknown);
        assert_eq!(p.logical_threads, ReservedCapacity::Unknown);
        assert_eq!(fresh(&s.thermal, now + AGE, AGE), None);
        assert_eq!(fresh(&s.thermal, now, Duration::ZERO), None);
        assert_eq!(fresh(&s.power, now, AGE), None);
        assert_eq!(fresh(&s.swap_traffic, now, AGE), None);
        assert_eq!(fresh(&s.pressure, now, AGE), None);
    }

    #[test]
    fn explicit_cpu_only_path_does_not_require_gpu_but_cannot_silently_fallback() {
        let now = Instant::now();
        let p = snapshot(now).project_capacity(now, AGE, reserves(), MemoryPath::CpuOnly);
        assert_eq!(p.accelerator, AcceleratorBudget::NotRequested);
        assert_eq!(p.compare_memory(60, 0), CapacityComparison::WithinReportedCapacity);
        assert_eq!(p.compare_memory(61, 0), CapacityComparison::Insufficient);
        assert_eq!(p.compare_memory(1, 1), CapacityComparison::Insufficient);
    }

    #[test]
    fn dedicated_memory_is_one_selected_separate_pool() {
        let now = Instant::now();
        let mut s = snapshot(now);
        s.selected_accelerator_memory = timed(now, AcceleratorMemory::Dedicated(capacity(40, 30)));
        let p = s.project_capacity(now, AGE, reserves(), MemoryPath::SelectedAccelerator);
        assert_eq!(p.accelerator, AcceleratorBudget::Dedicated(ReservedCapacity::Available(20)));
        assert_eq!(p.compare_memory(60, 20), CapacityComparison::WithinReportedCapacity);
        assert_eq!(p.compare_memory(10, 21), CapacityComparison::Insufficient);
        s.selected_accelerator_memory = None;
        assert_eq!(s.project_capacity(now, AGE, reserves(), MemoryPath::SelectedAccelerator)
            .compare_memory(10, 1), CapacityComparison::Unknown);
    }

    #[test]
    fn unified_memory_is_not_double_counted_and_overflow_cannot_fit() {
        let now = Instant::now();
        let mut s = snapshot(now);
        s.selected_accelerator_memory = timed(now, AcceleratorMemory::UnifiedWithHost);
        let p = s.project_capacity(now, AGE, reserves(), MemoryPath::SelectedAccelerator);
        assert_eq!(p.accelerator, AcceleratorBudget::SharedHost);
        assert_eq!(p.compare_memory(35, 25), CapacityComparison::WithinReportedCapacity);
        assert_eq!(p.compare_memory(35, 26), CapacityComparison::Insufficient);
        assert_eq!(p.compare_memory(u64::MAX, 1), CapacityComparison::Insufficient);
    }

    #[test]
    fn unverified_or_stale_mapping_never_establishes_accelerator_capacity() {
        let now = Instant::now();
        let mut s = snapshot(now);
        s.selected_accelerator_memory = timed(now, AcceleratorMemory::Unverified);
        let fresh_unverified = s.project_capacity(now, AGE, reserves(), MemoryPath::SelectedAccelerator);
        assert_eq!(fresh_unverified.accelerator, AcceleratorBudget::Unknown);
        assert_eq!(fresh_unverified.compare_memory(0, 0), CapacityComparison::Unknown);
        for value in [AcceleratorMemory::Unverified, AcceleratorMemory::UnifiedWithHost] {
            s.selected_accelerator_memory = timed(now, value);
            let p = s.project_capacity(now + AGE, AGE, reserves(), MemoryPath::SelectedAccelerator);
            assert_eq!(p.accelerator, AcceleratorBudget::Unknown);
            assert_eq!(p.compare_memory(0, 0), CapacityComparison::Unknown);
        }
        assert_eq!(BasisPoints::new(0).unwrap().get(), 0);
        assert_eq!(BasisPoints::new(10_000).unwrap().get(), 10_000);
        assert_eq!(BasisPoints::new(10_001), None);
    }
}
