//! R02.2: bounded Linux cgroup-v2 readback and CPU-reference safety policy.
//! This is a pure verifier of observations, NOT cgroup ownership, actual
//! enforcement or admission. A future independent native supervisor must
//! obtain the observations from a stable, newly owned delegated cgroup and
//! verified H-owned resource envelope. No filesystem, process or OS writes.

/// Read-only, descriptor-bound Linux cgroup-v2 acquisition.
#[cfg(target_os = "linux")]
pub mod scope;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

const MAX_FIELD_BYTES: usize = 64 * 1024;
const MAX_CPUS: usize = 4096;
const MAX_CPU_ID: u32 = 1_048_575;
const MAX_COUNTERS: usize = 64;
const MAX_TASKS: u32 = 512;
const GIB: u64 = 1024 * 1024 * 1024;
const SWAP_ACTIVITY_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    CpuMax,
    CpuBurst,
    EffectiveCpus,
    MemoryMax,
    MemoryCurrent,
    MemorySwapMax,
    MemorySwapCurrent,
    MemoryEvents,
    PidsMax,
    PidsCurrent,
    PidsEvents,
    CgroupEvents,
    CgroupType,
    CgroupProcesses,
    CgroupStat,
    CgroupDescendantsMax,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LimitRefusal {
    InvalidBudget,
    Missing(Field),
    Malformed(Field),
    Mismatch(Field),
    ScopeState,
    MemoryFault,
    MemoryNearLimit,
    TaskFault,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    BeforeLaunch,
    Running,
}

/// These are the kernel-normalized expected readbacks, not renderer-selected
/// values. The H/R planner must first establish actual allowed/reserved
/// topology, page rounding, user authorization and a safe resource envelope.
#[derive(Clone, PartialEq, Eq)]
pub struct CgroupBudget {
    memory_max_bytes: u64,
    cpu_quota_us: u64,
    cpu_period_us: u64,
    tasks_max: u32,
    allowed: BTreeSet<u32>,
    reserved: BTreeSet<u32>,
}

fn cpu_set(ids: &[u32]) -> Result<BTreeSet<u32>, LimitRefusal> {
    if ids.is_empty() || ids.len() > MAX_CPUS || ids.iter().any(|&id| id > MAX_CPU_ID) {
        return Err(LimitRefusal::InvalidBudget);
    }
    let set: BTreeSet<_> = ids.iter().copied().collect();
    if set.len() != ids.len() {
        return Err(LimitRefusal::InvalidBudget);
    }
    Ok(set)
}

impl CgroupBudget {
    pub fn new(
        memory_max_bytes: u64,
        cpu_quota_us: u64,
        cpu_period_us: u64,
        tasks_max: u32,
        allowed_cpus: &[u32],
        reserved_cpus: &[u32],
    ) -> Result<Self, LimitRefusal> {
        let allowed = cpu_set(allowed_cpus)?;
        let reserved = cpu_set(reserved_cpus)?;
        if memory_max_bytes == 0 || cpu_quota_us == 0 || cpu_period_us == 0
            || tasks_max == 0 || tasks_max > MAX_TASKS
            || !allowed.is_disjoint(&reserved)
            || u128::from(cpu_quota_us) > u128::from(cpu_period_us) * allowed.len() as u128
        {
            return Err(LimitRefusal::InvalidBudget);
        }
        Ok(Self {
            memory_max_bytes, cpu_quota_us, cpu_period_us, tasks_max,
            allowed, reserved,
        })
    }

    /// Check exact finite configured limits and current readbacks. cpu.max is
    /// bandwidth, not proof of physical-core isolation; cpuset membership is
    /// not proof of a reserved physical core. No readback establishes that
    /// this is the owned cgroup or that a process cannot escape it.
    pub fn compare(&self, input: &CgroupReadback<'_>, stage: Stage) -> Result<HardLimitReadback, LimitRefusal> {
        self.compare_placed(input, stage, Placement::Cpuset)
    }
    /// ADR-007: affinity placement has no cpuset files to read back. The
    /// placement is classified once from the delegated parent, never inferred
    /// from a missing read; it travels with the result.
    pub(crate) fn compare_placed(&self, input: &CgroupReadback<'_>, stage: Stage, placement: Placement)
        -> Result<HardLimitReadback, LimitRefusal>
    {
        let cpu = required(input.cpu_max, Field::CpuMax)?;
        let mut words = cpu.split_ascii_whitespace();
        let quota = decimal(words.next().unwrap_or(""), Field::CpuMax)?;
        let period = decimal(words.next().unwrap_or(""), Field::CpuMax)?;
        if words.next().is_some() || quota == 0 || period == 0 {
            return Err(LimitRefusal::Malformed(Field::CpuMax));
        }
        if quota != self.cpu_quota_us || period != self.cpu_period_us {
            return Err(LimitRefusal::Mismatch(Field::CpuMax));
        }
        exact(input.cpu_max_burst, 0, Field::CpuBurst)?;
        if placement == Placement::Cpuset
            && parse_cpu_list(required(input.cpuset_effective, Field::EffectiveCpus)?)? != self.allowed
        {
            return Err(LimitRefusal::Mismatch(Field::EffectiveCpus));
        }
        exact(input.memory_max, self.memory_max_bytes, Field::MemoryMax)?;
        exact(input.memory_swap_max, 0, Field::MemorySwapMax)?;
        exact(input.memory_swap_current, 0, Field::MemorySwapCurrent)?;
        exact(input.pids_max, u64::from(self.tasks_max), Field::PidsMax)?;

        let memory_current = single(input.memory_current, Field::MemoryCurrent)?;
        // Same conservative 96% stop threshold as the existing Python guard;
        // integer arithmetic avoids rounding or multiplication overflow.
        if u128::from(memory_current) * 100 > u128::from(self.memory_max_bytes) * 96 {
            return Err(LimitRefusal::MemoryNearLimit);
        }
        let memory = counters(input.memory_events, Field::MemoryEvents)?;
        for key in ["max", "oom", "oom_kill"] {
            if counter(&memory, key, Field::MemoryEvents)? != 0 {
                return Err(LimitRefusal::MemoryFault);
            }
        }
        if memory.get("oom_group_kill").is_some_and(|&n| n != 0) {
            return Err(LimitRefusal::MemoryFault);
        }

        let tasks = single(input.pids_current, Field::PidsCurrent)?;
        let pids = counters(input.pids_events, Field::PidsEvents)?;
        if tasks > u64::from(self.tasks_max) || counter(&pids, "max", Field::PidsEvents)? != 0 {
            return Err(LimitRefusal::TaskFault);
        }
        let scope = counters(input.cgroup_events, Field::CgroupEvents)?;
        let populated = counter(&scope, "populated", Field::CgroupEvents)?;
        let frozen = counter(&scope, "frozen", Field::CgroupEvents)?;
        if frozen != 0 || match stage {
            Stage::BeforeLaunch => populated != 0 || tasks != 0,
            Stage::Running => populated != 1 || tasks == 0,
        } {
            return Err(LimitRefusal::ScopeState);
        }
        Ok(HardLimitReadback {
            memory_max_bytes: self.memory_max_bytes,
            memory_current_bytes: memory_current,
            cpu_quota_us: quota,
            cpu_period_us: period,
            effective_cpu_count: self.allowed.len(),
            placement,
            tasks_max: self.tasks_max,
            tasks_current: tasks as u32,
        })
    }
}

/// Missing reads remain None; never substitute zero for a missing controller
/// or a failed read. Inputs are bounded snapshots from one owned scope.
/// This type does not open a path, accept a PID or establish ownership.
#[derive(Clone, Copy, Default)]
pub struct CgroupReadback<'a> {
    pub cpu_max: Option<&'a str>,
    pub cpu_max_burst: Option<&'a str>,
    pub cpuset_effective: Option<&'a str>,
    pub memory_max: Option<&'a str>,
    pub memory_current: Option<&'a str>,
    pub memory_swap_max: Option<&'a str>,
    pub memory_swap_current: Option<&'a str>,
    pub memory_events: Option<&'a str>,
    pub pids_max: Option<&'a str>,
    pub pids_current: Option<&'a str>,
    pub pids_events: Option<&'a str>,
    pub cgroup_events: Option<&'a str>,
}

/// Matching configured hard-limit readbacks, with zero configured/current
/// swap. No VRAM value is present: accelerator estimates are not hard limits.
/// This is evidence, not an admission capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HardLimitReadback {
    pub memory_max_bytes: u64,
    pub memory_current_bytes: u64,
    pub cpu_quota_us: u64,
    pub cpu_period_us: u64,
    /// Requested, not measured, under `Placement::Affinity`.
    pub effective_cpu_count: usize,
    pub placement: Placement,
    pub tasks_max: u32,
    pub tasks_current: u32,
}

/// ADR-007 CPU placement of a prepared leaf. `Cpuset` is strict kernel
/// membership. `Affinity` is the weaker fallback when the delegation has no
/// cpuset controller: every thread's mask is set and read back, but the
/// runtime can widen its own mask and memory nodes are not bound. CPU quota,
/// memory and pids limits stay hard in both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[must_use = "the isolation level must travel with measurement evidence (ADR-007)"]
pub enum Placement { Cpuset, Affinity }

fn required(input: Option<&str>, field: Field) -> Result<&str, LimitRefusal> {
    let value = input.ok_or(LimitRefusal::Missing(field))?;
    if value.len() > MAX_FIELD_BYTES || !value.is_ascii() || value.contains('\0') {
        return Err(LimitRefusal::Malformed(field));
    }
    let value = value.trim_matches(|c: char| c.is_ascii_whitespace());
    if value.is_empty() {
        return Err(LimitRefusal::Malformed(field));
    }
    Ok(value)
}

fn decimal(value: &str, field: Field) -> Result<u64, LimitRefusal> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(LimitRefusal::Malformed(field));
    }
    value.parse().map_err(|_| LimitRefusal::Malformed(field))
}

fn single(input: Option<&str>, field: Field) -> Result<u64, LimitRefusal> {
    decimal(required(input, field)?, field)
}

fn exact(input: Option<&str>, expected: u64, field: Field) -> Result<(), LimitRefusal> {
    if single(input, field)? != expected {
        return Err(LimitRefusal::Mismatch(field));
    }
    Ok(())
}

fn parse_cpu_list(value: &str) -> Result<BTreeSet<u32>, LimitRefusal> {
    let field = Field::EffectiveCpus;
    let mut cpus = BTreeSet::new();
    for part in value.split(',') {
        let mut range = part.split('-');
        let start = decimal(range.next().unwrap_or(""), field)?;
        let end = match range.next() {
            Some(end) => decimal(end, field)?,
            None => start,
        };
        if range.next().is_some() || start > end || end > u64::from(MAX_CPU_ID)
            || end - start + 1 > (MAX_CPUS - cpus.len()) as u64
        {
            return Err(LimitRefusal::Malformed(field));
        }
        for cpu in start..=end {
            if !cpus.insert(cpu as u32) {
                return Err(LimitRefusal::Malformed(field));
            }
        }
    }
    if cpus.is_empty() {
        return Err(LimitRefusal::Malformed(field));
    }
    Ok(cpus)
}

fn counters<'a>(input: Option<&'a str>, field: Field) -> Result<BTreeMap<&'a str, u64>, LimitRefusal> {
    let mut result = BTreeMap::new();
    for line in required(input, field)?.lines() {
        let mut words = line.split_ascii_whitespace();
        let key = words.next().ok_or(LimitRefusal::Malformed(field))?;
        let value = decimal(words.next().unwrap_or(""), field)?;
        if words.next().is_some() || result.len() >= MAX_COUNTERS
            || !key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || result.insert(key, value).is_some()
        {
            return Err(LimitRefusal::Malformed(field));
        }
    }
    Ok(result)
}

fn counter(values: &BTreeMap<&str, u64>, key: &str, field: Field) -> Result<u64, LimitRefusal> {
    values.get(key).copied().ok_or(LimitRefusal::Malformed(field))
}

/// Separate aggregate monitoring evidence from the configured hard limits.
/// CPU-only is the sole initial reference. A GPU/accelerator request must
/// abstain until an independently verified device mapping, resource envelope
/// and separate monitoring policy exist. No device metadata can grant this.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkloadDevice {
    CpuOnly,
    AcceleratorRequested,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SwapCounters {
    pub input_bytes: u64,
    pub output_bytes: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SafetyRefusal {
    InvalidPolicy,
    StaleOrFuture,
    MissingRam,
    InvalidRam,
    RamReserve,
    MissingCpuTemperature,
    InvalidCpuTemperature,
    CpuTemperature,
    MissingPressure,
    InvalidPressure,
    MemoryPressure,
    IoPressure,
    MissingSwap,
    SwapCounterRegression,
    SwapActivity,
    AcceleratorUnverified,
}

/// H owns acquisition, freshness/source mapping and verified topology.
/// These optional aggregate fields are a provisional narrow adapter boundary,
/// not a second hardware inventory, sensor reader or persistent record.
/// PSI values are hundredths of one percent (500 = 5.00%).
pub struct HostSafetySample {
    pub observed_at: Instant,
    pub ram_total_bytes: Option<u64>,
    pub ram_available_bytes: Option<u64>,
    pub cpu_max_millidegrees_c: Option<i32>,
    pub memory_some_hundredths: Option<u16>,
    pub memory_full_hundredths: Option<u16>,
    pub io_full_hundredths: Option<u16>,
    pub swap: Option<SwapCounters>,
}

/// Observed CPU-reference monitoring evidence only. A matching readback and
/// this sample still require separate ownership, admission and enforcement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostSafetyReadback {
    pub required_ram_reserve_bytes: u64,
    pub swap: SwapCounters,
}

pub struct CpuReferenceSafety {
    minimum_ram_reserve_bytes: u64,
    maximum_age: Duration,
}

impl CpuReferenceSafety {
    pub(crate) const MAXIMUM_AGE: Duration = Duration::from_secs(5);

    /// Initial strict freshness ceiling is at most five seconds. The caller
    /// may choose a shorter bound; no renderer/provider may extend it.
    pub fn new(minimum_ram_reserve_bytes: u64, maximum_age: Duration) -> Result<Self, SafetyRefusal> {
        if maximum_age.is_zero() || maximum_age > Self::MAXIMUM_AGE {
            return Err(SafetyRefusal::InvalidPolicy);
        }
        Ok(Self { minimum_ram_reserve_bytes, maximum_age })
    }

    fn ram_reserve(&self, total: u64) -> u64 {
        crate::hardware::weight_workspace::reference_ram_reserve(total, self.minimum_ram_reserve_bytes)
    }

    /// A negative result leaves weights, workspace, cgroup and all other
    /// admission checks open. The cache alone must leave room for them.
    pub fn cache_shortfall(
        &self,
        memory: &crate::hardware::resources::Timed<crate::hardware::resources::ByteCapacity>,
        cache_bytes: u64,
        now: Instant,
    ) -> Option<bool> {
        if cache_bytes == 0 { return None; }
        Some(self.remaining_ram(memory, now)? <= cache_bytes)
    }

    /// Use the planning fraction of the largest possible cap after reserves.
    /// The actual delegated ceiling can be lower and still needs verification.
    pub fn peak_shortfall(
        &self,
        memory: &crate::hardware::resources::Timed<crate::hardware::resources::ByteCapacity>,
        host_bytes: u64,
        now: Instant,
    ) -> Option<bool> {
        if host_bytes == 0 { return None; }
        let cap = self.remaining_ram(memory, now)?;
        Some(crate::hardware::weight_workspace::reference_host_limit(cap) < host_bytes)
    }

    fn remaining_ram(
        &self,
        memory: &crate::hardware::resources::Timed<crate::hardware::resources::ByteCapacity>,
        now: Instant,
    ) -> Option<u64> {
        let ram = memory.fresh(now, self.maximum_age)?;
        if ram.total_bytes == 0 || ram.available_bytes > ram.total_bytes {
            return None;
        }
        Some(ram.available_bytes.saturating_sub(self.ram_reserve(ram.total_bytes)))
    }

    /// One local comparison. Missing or inconsistent PSI never establishes headroom.
    pub fn pressure_exceeded(
        &self,
        pressure: &crate::hardware::resources::Timed<crate::hardware::resources::PressureObservation>,
        now: Instant,
    ) -> Option<bool> {
        let p = pressure.fresh(now, self.maximum_age)?;
        match Self::check_pressure(p.memory_some?.get(), p.memory_full?.get(), p.io_full?.get()) {
            Ok(()) => Some(false),
            Err(SafetyRefusal::MemoryPressure | SafetyRefusal::IoPressure) => Some(true),
            Err(_) => None,
        }
    }

    fn check_pressure(some: u16, full: u16, io: u16) -> Result<(), SafetyRefusal> {
        if some > 10_000 || full > some || io > 10_000 {
            return Err(SafetyRefusal::InvalidPressure);
        }
        if some > 500 || full > 50 {
            return Err(SafetyRefusal::MemoryPressure);
        }
        if io > 1500 {
            return Err(SafetyRefusal::IoPressure);
        }
        Ok(())
    }

    /// Apply the existing CPU reference's RAM/temperature/PSI/swap bounds.
    /// No temperature or pressure is a hard kernel limit. These are
    /// conservative fixture thresholds, not universal hardware guarantees.
    pub fn check(
        &self,
        sample: &HostSafetySample,
        now: Instant,
        stage: Stage,
        device: WorkloadDevice,
        preflight_swap: Option<SwapCounters>,
    ) -> Result<HostSafetyReadback, SafetyRefusal> {
        if device != WorkloadDevice::CpuOnly {
            return Err(SafetyRefusal::AcceleratorUnverified);
        }
        let age = now.checked_duration_since(sample.observed_at).ok_or(SafetyRefusal::StaleOrFuture)?;
        if age > self.maximum_age {
            return Err(SafetyRefusal::StaleOrFuture);
        }
        let total = sample.ram_total_bytes.ok_or(SafetyRefusal::MissingRam)?;
        let available = sample.ram_available_bytes.ok_or(SafetyRefusal::MissingRam)?;
        if total == 0 || available > total {
            return Err(SafetyRefusal::InvalidRam);
        }
        let reserve = self.ram_reserve(total);
        if available < reserve {
            return Err(SafetyRefusal::RamReserve);
        }
        let temp = sample.cpu_max_millidegrees_c.ok_or(SafetyRefusal::MissingCpuTemperature)?;
        if !(0..=150_000).contains(&temp) {
            return Err(SafetyRefusal::InvalidCpuTemperature);
        }
        if temp > match stage { Stage::BeforeLaunch => 75_000, Stage::Running => 85_000 } {
            return Err(SafetyRefusal::CpuTemperature);
        }
        let some = sample.memory_some_hundredths.ok_or(SafetyRefusal::MissingPressure)?;
        let full = sample.memory_full_hundredths.ok_or(SafetyRefusal::MissingPressure)?;
        let io = sample.io_full_hundredths.ok_or(SafetyRefusal::MissingPressure)?;
        Self::check_pressure(some, full, io)?;
        let swap = sample.swap.ok_or(SafetyRefusal::MissingSwap)?;
        if stage == Stage::Running {
            let base = preflight_swap.ok_or(SafetyRefusal::MissingSwap)?;
            let input = swap.input_bytes.checked_sub(base.input_bytes).ok_or(SafetyRefusal::SwapCounterRegression)?;
            let output = swap.output_bytes.checked_sub(base.output_bytes).ok_or(SafetyRefusal::SwapCounterRegression)?;
            if input.checked_add(output).is_none_or(|n| n > SWAP_ACTIVITY_LIMIT) {
                return Err(SafetyRefusal::SwapActivity);
            }
        }
        Ok(HostSafetyReadback { required_ram_reserve_bytes: reserve, swap })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> CgroupBudget {
        CgroupBudget::new(1_000_000, 200_000, 100_000, 512, &[0, 1], &[2, 3]).unwrap()
    }

    fn running() -> CgroupReadback<'static> {
        CgroupReadback {
            cpu_max: Some("200000 100000\n"),
            cpu_max_burst: Some("0\n"),
            cpuset_effective: Some("0-1\n"),
            memory_max: Some("1000000\n"),
            memory_current: Some("400000\n"),
            memory_swap_max: Some("0\n"),
            memory_swap_current: Some("0\n"),
            memory_events: Some("low 0\nhigh 0\nmax 0\noom 0\noom_kill 0\n"),
            pids_max: Some("512\n"),
            pids_current: Some("2\n"),
            pids_events: Some("max 0\n"),
            cgroup_events: Some("populated 1\nfrozen 0\n"),
        }
    }

    #[test]
    fn exact_finite_readbacks_and_empty_prelaunch_scope() {
        let budget = budget();
        let mut input = running();
        let result = budget.compare(&input, Stage::Running).unwrap();
        assert_eq!(result.effective_cpu_count, 2);
        assert_eq!(result.memory_max_bytes, 1_000_000);
        assert_eq!(result.tasks_current, 2);
        assert_eq!(budget.compare(&input, Stage::BeforeLaunch), Err(LimitRefusal::ScopeState));
        input.pids_current = Some("0");
        input.cgroup_events = Some("populated 0\nfrozen 0\n");
        assert!(budget.compare(&input, Stage::BeforeLaunch).is_ok());
        assert_eq!(budget.compare(&input, Stage::Running), Err(LimitRefusal::ScopeState));
    }

    #[test]
    fn rejects_invalid_budget_unlimited_changed_or_missing_limits() {
        for (allowed, reserved) in [(&[0, 1][..], &[1, 2][..]), (&[0, 0][..], &[2][..]), (&[0][..], &[][..])] {
            assert!(matches!(CgroupBudget::new(1, 100_000, 100_000, 1, allowed, reserved), Err(LimitRefusal::InvalidBudget)));
        }
        assert!(CgroupBudget::new(1, 200_001, 100_000, 1, &[0, 1], &[2]).is_err());
        assert!(CgroupBudget::new(1, 100_000, 100_000, 513, &[0], &[1]).is_err());
        let budget = budget();
        for input in [
            CgroupReadback { cpu_max: Some("max 100000"), ..running() },
            CgroupReadback { cpu_max: Some("200000 100001"), ..running() },
            CgroupReadback { cpu_max_burst: Some("1"), ..running() },
            CgroupReadback { cpu_max_burst: None, ..running() },
            CgroupReadback { memory_max: Some("max"), ..running() },
            CgroupReadback { memory_max: Some("1000001"), ..running() },
            CgroupReadback { memory_swap_max: Some("max"), ..running() },
            CgroupReadback { memory_swap_current: Some("1"), ..running() },
            CgroupReadback { memory_current: None, ..running() },
            CgroupReadback { pids_max: None, ..running() },
            CgroupReadback { pids_max: Some("max"), ..running() },
        ] {
            assert!(budget.compare(&input, Stage::Running).is_err());
        }
    }

    #[test]
    fn malformed_or_reserved_cpu_placement_refuses_without_large_expansion() {
        let budget = budget();
        for value in ["", "0-2", "0,0,1", "1-0", "0-999999999", "0-4096", "0--1", "0,1,", "+0,1"] {
            let input = CgroupReadback { cpuset_effective: Some(value), ..running() };
            assert!(budget.compare(&input, Stage::Running).is_err());
        }
        let input = CgroupReadback { cpuset_effective: Some("0,1"), ..running() };
        assert!(budget.compare(&input, Stage::Running).is_ok());
    }

    #[test]
    fn fault_counters_memory_pressure_and_scope_loss_fail_closed() {
        let budget = budget();
        for input in [
            CgroupReadback { memory_events: None, ..running() },
            CgroupReadback { memory_events: Some("max 0\noom 0\n"), ..running() },
            CgroupReadback { memory_events: Some("max 0\nmax 0\noom 0\noom_kill 0"), ..running() },
            CgroupReadback { memory_events: Some("max 1\noom 0\noom_kill 0"), ..running() },
            CgroupReadback { memory_events: Some("max 0\noom 1\noom_kill 0"), ..running() },
            CgroupReadback { memory_events: Some("max 0\noom 0\noom_kill 1"), ..running() },
            CgroupReadback { memory_events: Some("max 0\noom 0\noom_kill 0\noom_group_kill 1"), ..running() },
            CgroupReadback { memory_current: Some("960001"), ..running() },
            CgroupReadback { pids_current: Some("513"), ..running() },
            CgroupReadback { pids_events: Some("max 1"), ..running() },
            CgroupReadback { cgroup_events: Some("populated 1\nfrozen 1"), ..running() },
            CgroupReadback { cgroup_events: None, ..running() },
        ] {
            assert!(budget.compare(&input, Stage::Running).is_err());
        }
        let input = CgroupReadback { memory_current: Some("960000"), ..running() };
        assert!(budget.compare(&input, Stage::Running).is_ok());
    }

    #[test]
    fn cpu_pressure_screen_requires_fresh_complete_readings_and_respects_limits() {
        use crate::hardware::resources::{BasisPoints, PressureObservation, Timed};
        let now = Instant::now();
        let age = Duration::from_secs(1);
        let policy = CpuReferenceSafety::new(0, age).unwrap();
        let screen = |some, full, io, observed_at| policy.pressure_exceeded(&Timed {
            observed_at,
            value: PressureObservation {
                memory_some: BasisPoints::new(some),
                memory_full: BasisPoints::new(full),
                io_full: BasisPoints::new(io),
            },
        }, now);
        assert_eq!(screen(500, 50, 1500, now), Some(false));
        for (some, full, io) in [(501, 50, 1500), (500, 51, 1500), (500, 50, 1501)] {
            assert_eq!(screen(some, full, io, now), Some(true));
        }
        for (some, full, io) in [(0, 1, 0), (10001, 0, 0), (500, 10001, 0), (501, 50, 10001)] {
            assert_eq!(screen(some, full, io, now), None);
        }
        assert_eq!(screen(0, 0, 0, now + age), None);
        assert_eq!(screen(0, 0, 0, now - age - Duration::from_nanos(1)), None);
    }

    #[test]
    fn cpu_cache_shortfall_keeps_reserve_and_requires_room_beyond_cache() {
        use crate::hardware::resources::{ByteCapacity, Timed};
        let now = Instant::now();
        let age = Duration::from_secs(1);
        let policy = CpuReferenceSafety::new(0, age).unwrap();
        let mut sample = Timed {
            observed_at: now,
            value: ByteCapacity { total_bytes: 16 * GIB, available_bytes: 9 * GIB },
        };
        assert_eq!(policy.cache_shortfall(&sample, GIB, now), Some(true));
        assert_eq!(policy.peak_shortfall(&sample, GIB, now), Some(true));
        assert_eq!(policy.peak_shortfall(&sample, 977_105_059, now), Some(false));
        assert_eq!(policy.peak_shortfall(&sample, 977_105_060, now), Some(true));
        assert_eq!(policy.peak_shortfall(&sample, GIB + 1, now), Some(true));
        assert_eq!(policy.peak_shortfall(&sample, 0, now), None);
        assert_eq!(policy.peak_shortfall(&sample, 1, now + age), None);
        assert_eq!(policy.cache_shortfall(&sample, GIB - 1, now), Some(false));
        assert_eq!(policy.cache_shortfall(&sample, 0, now), None);
        assert_eq!(policy.cache_shortfall(&sample, 1, now + age), None);
        assert_eq!(policy.cache_shortfall(&sample, 1, now - age), None);
        let strict = CpuReferenceSafety::new(10 * GIB, age).unwrap();
        assert_eq!(strict.cache_shortfall(&sample, 1, now), Some(true));
        sample.value.total_bytes = 100 * GIB + 1;
        sample.value.available_bytes = 16 * GIB + 1;
        assert_eq!(policy.cache_shortfall(&sample, GIB, now), Some(true));
        assert_eq!(policy.cache_shortfall(&sample, GIB - 1, now), Some(false));
        sample.value.available_bytes = u64::MAX;
        assert_eq!(policy.cache_shortfall(&sample, 1, now), None);
        sample.value.total_bytes = u64::MAX;
        assert_eq!(policy.cache_shortfall(&sample, u64::MAX, now), Some(true));
        sample.value = ByteCapacity { total_bytes: 0, available_bytes: 0 };
        assert_eq!(policy.cache_shortfall(&sample, 1, now), None);
    }

    fn sample(now: Instant) -> HostSafetySample {
        HostSafetySample {
            observed_at: now,
            ram_total_bytes: Some(64 * GIB),
            ram_available_bytes: Some(32 * GIB),
            cpu_max_millidegrees_c: Some(70_000),
            memory_some_hundredths: Some(100),
            memory_full_hundredths: Some(10),
            io_full_hundredths: Some(20),
            swap: Some(SwapCounters { input_bytes: 100, output_bytes: 200 }),
        }
    }

    fn policy() -> CpuReferenceSafety {
        CpuReferenceSafety::new(0, Duration::from_secs(2)).unwrap()
    }

    #[test]
    fn reference_monitor_refuses_missing_stale_future_or_exhausted_resources() {
        let now = Instant::now();
        let policy = policy();
        let baseline = policy.check(&sample(now), now, Stage::BeforeLaunch, WorkloadDevice::CpuOnly, None).unwrap();
        assert!(baseline.required_ram_reserve_bytes > 9 * GIB);
        assert!(baseline.required_ram_reserve_bytes < 10 * GIB);
        for bad in [
            HostSafetySample { observed_at: now + Duration::from_secs(1), ..sample(now) },
            HostSafetySample { observed_at: now - Duration::from_secs(3), ..sample(now) },
            HostSafetySample { ram_total_bytes: None, ..sample(now) },
            HostSafetySample { ram_available_bytes: Some(65 * GIB), ..sample(now) },
            HostSafetySample { ram_available_bytes: Some(8 * GIB), ..sample(now) },
            HostSafetySample { cpu_max_millidegrees_c: None, ..sample(now) },
            HostSafetySample { cpu_max_millidegrees_c: Some(75_001), ..sample(now) },
            HostSafetySample { memory_some_hundredths: None, ..sample(now) },
            HostSafetySample { memory_full_hundredths: None, ..sample(now) },
            HostSafetySample { memory_some_hundredths: Some(501), ..sample(now) },
            HostSafetySample { memory_full_hundredths: Some(51), ..sample(now) },
            HostSafetySample { io_full_hundredths: None, ..sample(now) },
            HostSafetySample { io_full_hundredths: Some(1501), ..sample(now) },
            HostSafetySample { swap: None, ..sample(now) },
        ] {
            assert!(policy.check(&bad, now, Stage::BeforeLaunch, WorkloadDevice::CpuOnly, None).is_err());
        }
        let hot = HostSafetySample { cpu_max_millidegrees_c: Some(80_000), ..sample(now) };
        assert!(policy.check(&hot, now, Stage::Running, WorkloadDevice::CpuOnly, Some(baseline.swap)).is_ok());
    }

    #[test]
    fn swap_counter_reset_overflow_and_accelerator_requests_refuse() {
        let now = Instant::now();
        let policy = policy();
        let base = sample(now).swap.unwrap();
        for swap in [
            SwapCounters { input_bytes: 99, output_bytes: 200 },
            SwapCounters { input_bytes: 100 + SWAP_ACTIVITY_LIMIT + 1, output_bytes: 200 },
            SwapCounters { input_bytes: u64::MAX, output_bytes: u64::MAX },
        ] {
            let input = HostSafetySample { swap: Some(swap), ..sample(now) };
            assert!(policy.check(&input, now, Stage::Running, WorkloadDevice::CpuOnly, Some(base)).is_err());
        }
        assert_eq!(policy.check(&sample(now), now, Stage::Running, WorkloadDevice::CpuOnly, None), Err(SafetyRefusal::MissingSwap));
        assert_eq!(policy.check(&sample(now), now, Stage::BeforeLaunch, WorkloadDevice::AcceleratorRequested, None), Err(SafetyRefusal::AcceleratorUnverified));
    }
}

/// Bridge the shared H resource observations to the existing CPU safety policy.
pub mod host_resources;
