//! R02.2: transactional preparation of a fresh empty delegated cgroup leaf.
//! No caller-supplied path, PID, parent controller changes, workload launch,
//! migration, kill, recursive removal or root escalation. The caller must be
//! the trusted independent supervisor with an exclusively managed delegation.
use super::{check, read_leaf_membership, require_cgroup2, CgroupReader, LimitRefusal, ScopeReadError, Stamp};
use super::super::{counters, counter, parse_cpu_list, CgroupBudget, Field, HardLimitReadback, Placement, MAX_FIELD_BYTES};
use super::super::{CpuReferenceSafety, host_resources::{CpuResourceMonitor, DiskBudget, HostResourceError, SnapshotReadback}};
use crate::advisor::preflight::{compare_allocation, CpuAllocationEstimate, PreflightCapacity};
use crate::hardware::resources::{ReservedCapacity, ResourceSnapshot};
use crate::runtime::{CpuReferencePlan, LaunchHold, RuntimeError, RuntimeObservation};
use rustix::fs::{mkdirat, openat2, unlinkat, AtFlags, Mode, OFlags, ResolveFlags};
use rustix::io::Errno;
use rustix::process::{geteuid, Pid};
use rustix::rand::{getrandom, GetRandomFlags};
use rustix::thread::{sched_getaffinity, sched_setaffinity, CpuSet};
use std::collections::BTreeSet;
use std::fmt::Write as FmtWrite;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::process::Child;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    MemoryMax, MemorySwapMax, CpuMax, CpuBurst, CpuPlacement, TasksMax, DescendantsMax,
    /// Owned attachment of the supervisor's own unreaped child, never a limit.
    Processes,
}

impl Setting {
    fn name(self) -> &'static str {
        match self {
            Self::MemoryMax => "memory.max",
            Self::MemorySwapMax => "memory.swap.max",
            Self::CpuMax => "cpu.max",
            Self::CpuBurst => "cpu.max.burst",
            Self::CpuPlacement => "cpuset.cpus",
            Self::TasksMax => "pids.max",
            Self::DescendantsMax => super::DESCENDANTS_MAX_FILE,
            Self::Processes => "cgroup.procs",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetupError {
    NotAuthorized, RootRefused, RandomUnavailable, InvalidDeadline, InvalidDelegation,
    ParentNotReady, ChildNotEmpty, ChildChanged, NameCollision, CreateFailed,
    OpenFailed, ReadFailed, DescendantCeilingUnavailable, WriteFailed(Setting), CleanupFailed,
    Readback(ScopeReadError),
    /// ADR-007 affinity placement could not be set or read back on every thread.
    Affinity,
}

impl From<ScopeReadError> for SetupError {
    fn from(error: ScopeReadError) -> Self { Self::Readback(error) }
}

/// Never claim cleanup if the created entry could not be identified/removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CleanupState { NotCreated, Removed, RecoveryRequired }

pub struct SetupFailure {
    pub error: SetupError,
    pub cleanup: CleanupState,
    // Boxed: the rare retained scope keeps every refusal small.
    recovery: Option<Box<RecoveryScope>>,
}

impl SetupFailure {
    /// Retained only when the freshly created leaf's identity was established.
    pub fn into_retained_scope(self) -> Option<RecoveryScope> { self.recovery.map(|scope| *scope) }
}

/// Failed setup exposes cleanup only, never the successful observation API.
pub struct RecoveryScope(PreparedScope);
impl RecoveryScope {
    pub fn remove_empty(&mut self, deadline: Instant) -> Result<(), SetupError> {
        self.0.remove_empty(deadline)
    }
}

fn refusal(error: SetupError) -> SetupFailure {
    SetupFailure { error, cleanup: CleanupState::NotCreated, recovery: None }
}

// Do not accept a caller-selected scope name or random identifier. Obtain a
// full 256-bit value from the kernel CSPRNG; an unavailable/unseeded source
// or short read fails closed without predictable fallback or retry.
fn name_from_entropy(fill: impl FnOnce(&mut [u8]) -> Result<usize, Errno>) -> Result<String, SetupError> {
    let mut bytes = [0u8; 32];
    let count = fill(&mut bytes).map_err(|_| SetupError::RandomUnavailable)?;
    if count != bytes.len() || bytes.iter().all(|&b| b == 0) {
        return Err(SetupError::RandomUnavailable);
    }
    let mut name = String::from("autoference-");
    for byte in bytes {
        write!(&mut name, "{byte:02x}").expect("writing to String is infallible");
    }
    Ok(name)
}

fn fresh_leaf_name() -> Result<String, SetupError> {
    name_from_entropy(|bytes| getrandom(bytes, GetRandomFlags::NONBLOCK))
}

fn confinement() -> ResolveFlags {
    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS |
        ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV
}

fn open_leaf(parent: &File, name: &str) -> Result<File, Errno> {
    openat2(parent, name, OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(), confinement()).map(File::from)
}

fn check_owner(directory: &File) -> Result<(), SetupError> {
    let owner = geteuid();
    if owner.is_root() { return Err(SetupError::RootRefused); }
    let metadata = directory.metadata().map_err(|_| SetupError::InvalidDelegation)?;
    if !metadata.is_dir() || metadata.uid() != owner.as_raw() || metadata.mode() & 0o022 != 0 {
        return Err(SetupError::InvalidDelegation);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum MetaFile { Type, Events, SubtreeControl, PidsCurrent, ConfiguredCpus, EffectiveMems }
impl MetaFile {
    fn name(self) -> &'static str {
        match self {
            Self::Type => "cgroup.type",
            Self::Events => "cgroup.events",
            Self::SubtreeControl => "cgroup.subtree_control",
            Self::PidsCurrent => "pids.current",
            Self::ConfiguredCpus => Setting::CpuPlacement.name(),
            Self::EffectiveMems => "cpuset.mems.effective",
        }
    }
}

fn read_meta(
    directory: &File, stamp: Stamp, field: MetaFile, deadline: Instant, cancel: &AtomicBool,
) -> Result<String, SetupError> {
    check(deadline, cancel)?;
    stamp.verify(directory)?;
    let fd = openat2(directory, field.name(),
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(), confinement()).map_err(|_| SetupError::ReadFailed)?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| SetupError::ReadFailed)?;
    if !meta.is_file() || meta.dev() != stamp.dev { return Err(SetupError::ReadFailed); }
    let mut bytes = Vec::new();
    file.take(MAX_FIELD_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|_| SetupError::ReadFailed)?;
    if bytes.len() > MAX_FIELD_BYTES || !bytes.is_ascii() || bytes.contains(&0) {
        return Err(SetupError::ReadFailed);
    }
    stamp.verify(directory)?;
    check(deadline, cancel)?;
    String::from_utf8(bytes).map_err(|_| SetupError::ReadFailed)
}

fn empty_events(text: &str) -> bool {
    counters(Some(text), Field::CgroupEvents).ok().is_some_and(|values| {
        counter(&values, "populated", Field::CgroupEvents) == Ok(0)
            && counter(&values, "frozen", Field::CgroupEvents) == Ok(0)
    })
}

// ADR-007: downgrade to affinity only when cpuset is absent from the delegation.
fn controller_mode(text: &str) -> Option<Placement> {
    let mut seen = BTreeSet::new();
    for word in text.split_ascii_whitespace() {
        if seen.len() >= 64 || !word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') || !seen.insert(word) {
            return None;
        }
    }
    if !["cpu", "memory", "pids"].iter().all(|name| seen.contains(name)) {
        return None;
    }
    Some(if seen.contains("cpuset") { Placement::Cpuset } else { Placement::Affinity })
}

/// Only already enabled controllers; never write the parent settings.
fn validate_parent(parent: &File, stamp: Stamp, deadline: Instant, cancel: &AtomicBool) -> Result<Placement, SetupError> {
    check_owner(parent)?;
    require_cgroup2(parent)?;
    read_leaf_membership(parent, stamp, None, deadline, cancel)?;
    if read_meta(parent, stamp, MetaFile::Type, deadline, cancel)?.trim_ascii() != "domain"
        || !empty_events(&read_meta(parent, stamp, MetaFile::Events, deadline, cancel)?)
    {
        return Err(SetupError::ParentNotReady);
    }
    controller_mode(&read_meta(parent, stamp, MetaFile::SubtreeControl, deadline, cancel)?)
        .ok_or(SetupError::ParentNotReady)
}

fn ensure_empty(directory: &File, stamp: Stamp, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError> {
    read_leaf_membership(directory, stamp, None, deadline, cancel)?;
    if read_meta(directory, stamp, MetaFile::Type, deadline, cancel)?.trim_ascii() != "domain"
        || !empty_events(&read_meta(directory, stamp, MetaFile::Events, deadline, cancel)?)
        || !read_meta(directory, stamp, MetaFile::SubtreeControl, deadline, cancel)?.trim_ascii().is_empty()
        || read_meta(directory, stamp, MetaFile::PidsCurrent, deadline, cancel)?.trim_ascii() != "0"
    {
        return Err(SetupError::ChildNotEmpty);
    }
    Ok(())
}

fn write_setting(
    directory: &File, stamp: Stamp, setting: Setting, value: &str,
    deadline: Instant, cancel: &AtomicBool,
) -> Result<(), SetupError> {
    check(deadline, cancel)?;
    stamp.verify(directory)?;
    let fd = openat2(directory, setting.name(),
        OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(), confinement()).map_err(|error| {
            if setting == Setting::DescendantsMax && error == Errno::NOENT {
                SetupError::DescendantCeilingUnavailable
            } else {
                SetupError::WriteFailed(setting)
            }
        })?;
    let mut file = File::from(fd);
    let meta = file.metadata().map_err(|_| SetupError::WriteFailed(setting))?;
    if !meta.is_file() || meta.dev() != stamp.dev { return Err(SetupError::WriteFailed(setting)); }
    // One kernel command; a partial write is failure, never blindly retried.
    if file.write(value.as_bytes()).map_err(|_| SetupError::WriteFailed(setting))? != value.len() {
        return Err(SetupError::WriteFailed(setting));
    }
    stamp.verify(directory)?;
    check(deadline, cancel)?;
    Ok(())
}

fn plan(budget: &CgroupBudget, placement: Placement) -> Vec<(Setting, String)> {
    let cpus = budget.allowed.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let mut plan = vec![
        (Setting::DescendantsMax, String::from("0")),
        (Setting::MemorySwapMax, String::from("0")),
        (Setting::MemoryMax, budget.memory_max_bytes.to_string()),
        (Setting::CpuBurst, String::from("0")),
        (Setting::CpuMax, format!("{} {}", budget.cpu_quota_us, budget.cpu_period_us)),
        (Setting::CpuPlacement, cpus),
        (Setting::TasksMax, budget.tasks_max.to_string()),
    ];
    // No cpuset controller: the CPU set is applied to threads after attachment.
    plan.retain(|(setting, _)| placement == Placement::Cpuset || *setting != Setting::CpuPlacement);
    plan
}

const MAX_THREADS: usize = 4096;

// The retained, unreaped child's pid cannot name a reused process.
fn thread_ids(pid: u32) -> Result<BTreeSet<i32>, SetupError> {
    // A /proc from another pid namespace would name foreign threads.
    if std::fs::read_link("/proc/self").ok().and_then(|own| own.to_str().map(str::to_owned))
        != Some(std::process::id().to_string())
    {
        return Err(SetupError::Affinity);
    }
    let mut ids = BTreeSet::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/task")).map_err(|_| SetupError::Affinity)? {
        let name = entry.map_err(|_| SetupError::Affinity)?.file_name();
        let id = name.to_str().and_then(|text| text.parse::<i32>().ok()).filter(|&id| id > 0)
            .ok_or(SetupError::Affinity)?;
        if ids.len() >= MAX_THREADS || !ids.insert(id) { return Err(SetupError::Affinity); }
    }
    if ids.is_empty() { return Err(SetupError::Affinity); }
    Ok(ids)
}

/// Exactly the leader: the only tid that is the retained child's own pid.
fn sole_thread(pid: u32, threads: &BTreeSet<i32>) -> bool {
    i32::try_from(pid).is_ok_and(|pid| threads.len() == 1 && threads.contains(&pid))
}

fn thread(tid: i32) -> Result<Option<Pid>, SetupError> {
    // None would name the calling thread; refuse it explicitly.
    Pid::from_raw(tid).map(Some).ok_or(SetupError::Affinity)
}

// Exact at launch; while running, threads may narrow but never leave the set.
fn thread_masks_within(pid: u32, allowed: &BTreeSet<u32>, exact: bool) -> Result<(), SetupError> {
    for tid in thread_ids(pid)? {
        let mask = match sched_getaffinity(thread(tid)?) {
            Ok(mask) => mask,
            // A runtime thread that exited since the listing; the caller rechecks the child.
            Err(Errno::SRCH) if !exact => continue,
            Err(_) => return Err(SetupError::Affinity),
        };
        let outside = (0..CpuSet::MAX_CPU).any(|cpu| mask.is_set(cpu) && !allowed.contains(&(cpu as u32)));
        if outside || (exact && mask.count() as usize != allowed.len()) {
            return Err(SetupError::Affinity);
        }
    }
    Ok(())
}

/// ADR-007 affinity placement of a still-gated child. The kernel silently
/// intersects a request with what the cgroup allows, so every thread is read
/// back; a thread started between the passes refuses.
/// Pins exactly `threads`, a listing the caller already took and checked.
fn pin_threads(pid: u32, allowed: &BTreeSet<u32>, threads: &BTreeSet<i32>) -> Result<(), SetupError> {
    let mut mask = CpuSet::new();
    for &cpu in allowed {
        let cpu = usize::try_from(cpu).ok().filter(|&cpu| cpu < CpuSet::MAX_CPU).ok_or(SetupError::Affinity)?;
        mask.set(cpu);
    }
    for &tid in threads {
        sched_setaffinity(thread(tid)?, &mask).map_err(|_| SetupError::Affinity)?;
    }
    if thread_ids(pid)? != *threads { return Err(SetupError::Affinity); }
    thread_masks_within(pid, allowed, true)
}

fn check_named_child(parent: &File, parent_stamp: Stamp, name: &str, child_stamp: Stamp) -> Result<(), SetupError> {
    parent_stamp.verify(parent)?;
    let opened = open_leaf(parent, name).map_err(|_| SetupError::ChildChanged)?;
    if Stamp::capture(&opened)? != child_stamp { return Err(SetupError::ChildChanged); }
    Ok(())
}

/// A successful descriptor-relative rmdir must leave the original name absent.
/// The caller has already checked kernel emptiness and holds the exclusive
/// delegation. This helper never recurses, follows links or removes a file.
fn remove_verified_leaf(
    parent: &File, parent_stamp: Stamp, name: &str, child_stamp: Stamp,
) -> Result<(), SetupError> {
    check_named_child(parent, parent_stamp, name, child_stamp)?;
    unlinkat(parent, name, AtFlags::REMOVEDIR).map_err(|_| SetupError::CleanupFailed)?;
    match open_leaf(parent, name) {
        Err(Errno::NOENT) => Ok(()),
        _ => Err(SetupError::CleanupFailed),
    }
}

/// Both exact descriptors are retained. No public path, process attachment or
/// execution capability. Dropping this handle does NOT confirm cleanup.
pub struct PreparedScope {
    parent: File,
    parent_stamp: Stamp,
    name: String,
    reader: CgroupReader,
    budget: CgroupBudget,
    removed: bool,
    /// Held across an attach's empty check, write and readback.
    attaching: std::sync::Mutex<()>,
}

// Effective memory nodes can change even when our configured CPU list does not.
fn with_stable_placement(
    scope: &File, stamp: Stamp, budget: &CgroupBudget, placement: Placement, deadline: Instant, cancel: &AtomicBool,
    observe: impl FnOnce() -> Result<HardLimitReadback, ScopeReadError>,
) -> Result<HardLimitReadback, SetupError> {
    let nodes = || {
        if !read_meta(scope, stamp, MetaFile::SubtreeControl, deadline, cancel)?.trim_ascii().is_empty() {
            return Err(SetupError::ChildChanged);
        }
        if placement == Placement::Affinity { return Ok(BTreeSet::new()); }
        // A wider request can match the effective mask while a CPU is offline.
        let configured = read_meta(scope, stamp, MetaFile::ConfiguredCpus, deadline, cancel)?;
        if parse_cpu_list(configured.trim_ascii()).map_err(|_| SetupError::ReadFailed)? != budget.allowed {
            return Err(SetupError::ChildChanged);
        }
        let value = read_meta(scope, stamp, MetaFile::EffectiveMems, deadline, cancel)?;
        parse_cpu_list(value.trim_ascii()).map_err(|_| SetupError::ReadFailed)
    };
    let before = nodes()?;
    let result = observe()?;
    if nodes()? != before { return Err(SetupError::ChildChanged); }
    check(deadline, cancel)?;
    Ok(result)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuWatchError {
    Scope(SetupError),
    Host(HostResourceError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuPlanWatchError {
    Runtime(RuntimeError),
    Allocation(PreflightCapacity),
    Watch(CpuWatchError),
}

impl CgroupBudget {
    pub(crate) fn observe_cpu_plan(&self, plan: CpuReferencePlan, estimate: &CpuAllocationEstimate,
        deadline: Instant, cancel: &AtomicBool) -> Result<(RuntimeObservation, LaunchHold), CpuPlanWatchError>
    {
        let (observed, geometry, hold) = plan.observe_with_memory(deadline, cancel)
            .map_err(CpuPlanWatchError::Runtime)?;
        // A host with spare RAM or CPUs cannot raise a narrower leaf ceiling.
        // The task count is only an upper bound. Runtime helpers also use it.
        let threads = (self.allowed.len() as u64).min(u64::from(self.tasks_max));
        let capacity = compare_allocation(&observed, Some(estimate), geometry,
            ReservedCapacity::Available(self.memory_max_bytes), ReservedCapacity::Available(threads));
        if capacity != PreflightCapacity::WithinReportedCapacity {
            return Err(CpuPlanWatchError::Allocation(capacity));
        }
        Ok((observed, hold))
    }
}

/// One monitoring sequence. The independent supervisor retains cleanup authority.
pub struct CpuWatch<'a> {
    scope: &'a PreparedScope,
    host: CpuResourceMonitor,
    deadline: Instant,
    cancel: &'a AtomicBool,
    refusal: Option<CpuWatchError>,
}

/// One preflight and its running polls share the approved scratch descriptor.
/// Only the independent scope owner may construct this watch.
pub struct LinuxCpuWatch<'a> {
    watch: CpuWatch<'a>,
    scratch: &'a File,
    baseline_start: Instant,
    maximum_age: std::time::Duration,
}

impl<'a> LinuxCpuWatch<'a> {
    /// Charge all sampling and lock waits, without charging model hashing
    /// that precedes the baseline. Subsequent polls start their own window.
    pub fn publication_window(&self) -> (Instant, std::time::Duration) {
        ((self.baseline_start + self.maximum_age).min(self.watch.host.current_valid_until()), self.maximum_age)
    }

    /// No sample, PID or path is accepted from a workload or renderer.
    pub fn for_child(self, child: &'a mut Child)
        -> impl FnMut() -> Result<(HardLimitReadback, SnapshotReadback), CpuWatchError> + 'a
    {
        let mut timed = self.for_child_timed(child);
        move || timed().map(|(limits, readback, _)| (limits, readback))
    }

    /// The deadline belongs to the exact successful readback of this poll.
    pub fn for_child_timed(mut self, child: &'a mut Child)
        -> impl FnMut() -> Result<(HardLimitReadback, SnapshotReadback, Instant), CpuWatchError> + 'a
    {
        let scope = self.watch.scope;
        move || {
            let (limits, readback) = self.watch.poll_sampled(
                |end, token| scope.observe_owned_child(child, end, token),
                |end, token| scope.sample_cpu(self.scratch, end, token),
            )?;
            Ok((limits, readback, self.watch.host.current_valid_until()))
        }
    }
}

impl<'a> CpuWatch<'a> {
    /// Keep the same direct child exclusively borrowed through all running polls.
    /// Drop the observer before the owner stops and reaps its child.
    pub fn for_child(mut self, child: &'a mut Child)
        -> impl FnMut(&ResourceSnapshot) -> Result<(HardLimitReadback, SnapshotReadback), CpuWatchError> + 'a
    {
        let scope = self.scope;
        move |snapshot| self.poll(snapshot, |deadline, cancel| scope.observe_owned_child(child, deadline, cancel))
    }

    fn active(&self) -> Result<(), CpuWatchError> {
        check(self.deadline, self.cancel).map_err(|e| CpuWatchError::Scope(e.into()))
    }

    fn poll_sampled(&mut self,
        mut limits: impl FnMut(Instant, &AtomicBool) -> Result<HardLimitReadback, SetupError>,
        sample: impl FnOnce(Instant, &AtomicBool) -> Result<ResourceSnapshot, CpuWatchError>)
        -> Result<(HardLimitReadback, SnapshotReadback), CpuWatchError>
    {
        if let Some(error) = self.refusal { return Err(error); }
        let result = (|| {
            self.active()?;
            // Bracket host acquisition with readbacks of the same owned child.
            limits(self.deadline, self.cancel).map_err(CpuWatchError::Scope)?;
            self.active()?;
            let snapshot = sample(self.deadline, self.cancel)?;
            self.poll(&snapshot, limits)
        })();
        self.refusal = result.err();
        result
    }

    fn poll(&mut self, snapshot: &ResourceSnapshot,
        read: impl FnOnce(Instant, &AtomicBool) -> Result<HardLimitReadback, SetupError>)
        -> Result<(HardLimitReadback, SnapshotReadback), CpuWatchError>
    {
        if let Some(error) = self.refusal { return Err(error); }
        let result = (|| {
            self.active()?;
            let limits = read(self.deadline, self.cancel).map_err(CpuWatchError::Scope)?;
            let observed = self.host.observe(snapshot, Instant::now()).map_err(CpuWatchError::Host)?;
            self.active()?;
            Ok((limits, observed))
        })();
        self.refusal = result.err();
        result
    }
}

impl PreparedScope {
    /// Compare a selected CPU group with the retained budget. This does not
    /// replace live cgroup or per-thread readback during the guarded run.
    pub fn check_cpu_set(&self, selected: &[u32]) -> Result<(), SetupError> {
        let set = super::super::cpu_set(selected).map_err(ScopeReadError::Limit)?;
        if set != self.budget.allowed {
            return Err(ScopeReadError::Limit(LimitRefusal::Mismatch(Field::EffectiveCpus)).into());
        }
        Ok(())
    }

    /// Observe the exact reviewed plan before acquiring the fresh host
    /// baseline. File observations are consumed here and cannot launch a child.
    pub fn watch_linux_cpu_plan<'a>(&'a self, plan: CpuReferencePlan, estimate: &CpuAllocationEstimate,
        policy: CpuReferenceSafety, scratch: &'a File, disk: DiskBudget, deadline: Instant,
        cancel: &'a AtomicBool) -> Result<(RuntimeObservation, LaunchHold, LinuxCpuWatch<'a>), CpuPlanWatchError>
    {
        let (observed, hold) = self.budget.observe_cpu_plan(plan, estimate, deadline, cancel)?;
        let watch = self.watch_linux_cpu(policy, scratch, disk, deadline, cancel)
            .map_err(CpuPlanWatchError::Watch)?;
        Ok((observed, hold, watch))
    }

    fn sample_cpu(&self, scratch: &File, deadline: Instant, cancel: &AtomicBool)
        -> Result<ResourceSnapshot, CpuWatchError>
    {
        let host = crate::hardware::resources::linux_memory::observe_for_supervisor(deadline, cancel);
        check(deadline, cancel).map_err(|e| CpuWatchError::Scope(e.into()))?;
        let host = host.ok_or(CpuWatchError::Host(HostResourceError::Missing(
            super::super::host_resources::HostField::Memory)))?;
        self.budget.observe_cpu_scope(host, scratch, deadline, cancel)
            .map_err(|e| CpuWatchError::Scope(e.into()))
    }

    /// Acquire host data only for an explicitly authorized empty scope.
    /// The caller still owns independent scheduling, interruption and cleanup.
    pub fn watch_linux_cpu<'a>(&'a self, policy: CpuReferenceSafety, scratch: &'a File,
        disk: DiskBudget, deadline: Instant, cancel: &'a AtomicBool) -> Result<LinuxCpuWatch<'a>, CpuWatchError>
    {
        let baseline_start = Instant::now();
        let maximum_age = policy.maximum_age;
        self.observe_empty(&self.budget, deadline, cancel).map_err(CpuWatchError::Scope)?;
        let host = self.sample_cpu(scratch, deadline, cancel)?;
        let watch = self.watch_cpu(policy, &host, disk, deadline, cancel)?;
        Ok(LinuxCpuWatch { watch, scratch, baseline_start, maximum_age })
    }

    /// Couple preflight to the empty leaf's original budget. No launch or placement authority.
    pub fn watch_cpu<'a>(&'a self, policy: CpuReferenceSafety, snapshot: &ResourceSnapshot,
        disk: DiskBudget, deadline: Instant, cancel: &'a AtomicBool) -> Result<CpuWatch<'a>, CpuWatchError>
    {
        self.observe_empty(&self.budget, deadline, cancel).map_err(CpuWatchError::Scope)?;
        let host = policy.begin_cpu_monitor(snapshot, &self.budget, disk, Instant::now())
            .map_err(CpuWatchError::Host)?;
        check(deadline, cancel).map_err(|e| CpuWatchError::Scope(e.into()))?;
        Ok(CpuWatch { scope: self, host, deadline, cancel, refusal: None })
    }

    fn identity(&self) -> Result<(), SetupError> {
        if self.removed { return Err(SetupError::ChildChanged); }
        check_owner(&self.parent)?;
        check_owner(&self.reader.scope)?;
        require_cgroup2(&self.parent)?;
        require_cgroup2(&self.reader.scope)?;
        self.reader.stamp.verify(&self.reader.scope)?;
        check_named_child(&self.parent, self.parent_stamp, &self.name, self.reader.stamp)
    }

    /// ADR-007: evidence from an affinity leaf must be reported as the weaker guarantee.
    pub fn placement(&self) -> Placement { self.reader.placement }

    /// Matching configured readback remains evidence, not launch authority.
    pub fn observe_empty(&self, budget: &CgroupBudget, deadline: Instant, cancel: &AtomicBool)
        -> Result<HardLimitReadback, SetupError>
    {
        check(deadline, cancel)?;
        if budget != &self.budget {
            return Err(SetupError::Readback(ScopeReadError::Limit(LimitRefusal::InvalidBudget)));
        }
        self.identity()?;
        ensure_empty(&self.reader.scope, self.reader.stamp, deadline, cancel)?;
        let result = with_stable_placement(&self.reader.scope, self.reader.stamp, &self.budget, self.reader.placement, deadline, cancel,
            || self.reader.observe_empty_leaf(&self.budget, deadline, cancel))?;
        ensure_empty(&self.reader.scope, self.reader.stamp, deadline, cancel)?;
        self.identity()?;
        check(deadline, cancel)?;
        Ok(result)
    }

    /// R02.2 owned attachment. The independent supervisor moves its own direct,
    /// unreaped child into this exact empty leaf, then reads membership back.
    /// The child must still be gated: it may start work only after this returns
    /// Ok. Being its sole waiter, the supervisor's PID cannot name a reused
    /// process. Precondition: nothing else in the process reaps children
    /// (no ignored SIGCHLD, no waitpid(-1)). An Err after the write may leave
    /// the child attached. No caller-supplied PID, path, signal or limit change.
    // Shared borrow: any holder of `&PreparedScope` may attempt an attach. `attaching`
    // serializes the empty check, the write and the readback, so a concurrent second attach
    // refuses at the empty check before writing; the readback requires exactly this one PID.
    // No deterministic unprivileged test: the fixture leaf refuses at the delegation check
    // before the empty check, and the interleaving needs a real delegated cgroup v2 leaf.
    pub fn attach_owned_child(&self, child: &mut Child, deadline: Instant, cancel: &AtomicBool)
        -> Result<HardLimitReadback, SetupError>
    {
        // The lock guards no data, so a panic elsewhere cannot leave it inconsistent.
        let _attaching = self.attaching.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        check(deadline, cancel)?;
        let pid = super::live_child_pid(child)?;
        self.observe_empty(&self.budget, deadline, cancel)?;
        if super::live_child_pid(child)? != pid {
            return Err(ScopeReadError::ChildUnavailable.into());
        }
        write_setting(&self.reader.scope, self.reader.stamp, Setting::Processes, &format!("{pid}\n"),
            deadline, cancel)?;
        if self.reader.placement == Placement::Affinity {
            let pid = super::live_child_pid(child)?;
            // ADR-008 launcher role: the gated launcher is single-threaded, so
            // the only tid pinned is the retained child's own pid; no
            // non-leader tid can exit and be reused before it is pinned.
            let threads = thread_ids(pid)?;
            if !sole_thread(pid, &threads) {
                return Err(SetupError::Affinity);
            }
            pin_threads(pid, &self.budget.allowed, &threads)?;
        }
        self.observe_owned_child(child, deadline, cancel)
    }

    /// The independent supervisor must own the child and be its sole waiter.
    /// This verifies a running observation only. It never attaches or signals a process.
    pub fn observe_owned_child(&self, child: &mut Child, deadline: Instant, cancel: &AtomicBool)
        -> Result<HardLimitReadback, SetupError>
    {
        check(deadline, cancel)?;
        self.identity()?;
        let result = with_stable_placement(&self.reader.scope, self.reader.stamp, &self.budget, self.reader.placement, deadline, cancel,
            || self.reader.observe_owned_leaf(&self.budget, child, deadline, cancel))?;
        if self.reader.placement == Placement::Affinity {
            thread_masks_within(super::live_child_pid(child)?, &self.budget.allowed, false)?;
        }
        self.identity()?;
        super::live_child_pid(child)?;
        check(deadline, cancel)?;
        Ok(result)
    }

    /// Remove only the exact empty leaf, never recursively or by guessed name.
    /// A separately reserved cleanup deadline is independent of cancellation.
    pub fn remove_empty(&mut self, deadline: Instant) -> Result<(), SetupError> {
        if self.removed { return Ok(()); }
        let never_cancel = AtomicBool::new(false);
        check(deadline, &never_cancel)?;
        self.identity()?;
        ensure_empty(&self.reader.scope, self.reader.stamp, deadline, &never_cancel)?;
        self.identity()?;
        check(deadline, &never_cancel)?;
        remove_verified_leaf(&self.parent, self.parent_stamp, &self.name, self.reader.stamp)?;
        self.removed = true;
        Ok(())
    }
}

trait EmptyTarget {
    fn check_empty(&self, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError>;
    fn configure(&mut self, setting: Setting, value: &str, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError>;
    fn final_readback(&self, budget: &CgroupBudget, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError>;
    fn cleanup(&mut self, deadline: Instant) -> Result<(), SetupError>;
}
impl EmptyTarget for PreparedScope {
    fn check_empty(&self, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError> {
        check(deadline, cancel)?;
        self.identity()?;
        ensure_empty(&self.reader.scope, self.reader.stamp, deadline, cancel)
    }
    fn configure(&mut self, setting: Setting, value: &str, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError> {
        write_setting(&self.reader.scope, self.reader.stamp, setting, value, deadline, cancel)
    }
    fn final_readback(&self, budget: &CgroupBudget, deadline: Instant, cancel: &AtomicBool) -> Result<(), SetupError> {
        self.observe_empty(budget, deadline, cancel).map(|_| ())
    }
    fn cleanup(&mut self, deadline: Instant) -> Result<(), SetupError> {
        self.remove_empty(deadline)
    }
}

struct TransactionFailure<T> {
    error: SetupError,
    cleanup: CleanupState,
    retained: Option<T>,
}

// Real target and fault fixtures use the same transaction, including cleanup.
fn configure_new<T: EmptyTarget>(mut target: T, budget: &CgroupBudget, placement: Placement, deadline: Instant,
    cleanup_deadline: Instant, cancel: &AtomicBool) -> Result<T, TransactionFailure<T>>
{
    let result = (|| {
        for (setting, value) in plan(budget, placement) {
            check(deadline, cancel)?;
            target.check_empty(deadline, cancel)?;
            target.configure(setting, &value, deadline, cancel)?;
        }
        check(deadline, cancel)?;
        target.final_readback(budget, deadline, cancel)?;
        check(deadline, cancel)?;
        Ok::<(), SetupError>(())
    })();
    match result {
        Ok(()) => Ok(target),
        Err(error) => {
            if target.cleanup(cleanup_deadline).is_ok() {
                Err(TransactionFailure { error, cleanup: CleanupState::Removed, retained: None })
            } else {
                Err(TransactionFailure { error, cleanup: CleanupState::RecoveryRequired, retained: Some(target) })
            }
        }
    }
}

enum CreateFailure { BeforeCreate(SetupError), UnverifiedCreated }
fn create_leaf(parent: &File, name: &str) -> Result<File, CreateFailure> {
    match mkdirat(parent, name, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
        Ok(()) => {}
        Err(Errno::EXIST) => return Err(CreateFailure::BeforeCreate(SetupError::NameCollision)),
        Err(_) => return Err(CreateFailure::BeforeCreate(SetupError::CreateFailed)),
    }
    // Without an identified new entry, never guess ownership and delete it.
    open_leaf(parent, name).map_err(|_| CreateFailure::UnverifiedCreated)
}

/// Inactive integration boundary for the trusted independent native owner.
/// Parent must be a narrowly acquired, exclusively managed cgroup-v2
/// delegation, not a root, shared or renderer-selected directory. It must
/// have no workloads/descendants and already enabled domain controllers.
/// Affirmative is the trusted local decision, not a remote/UI capability.
/// A fresh scope name is generated internally using the kernel CSPRNG.
/// The caller must exclude other writers, including same-UID mutation:
/// mkdirat does not atomically return the new directory descriptor.
/// Deadlines come from the independent supervisor. Checks around syscalls
/// cannot interrupt blocking kernel I/O. This is not actual admission.
pub fn prepare_empty_scope(
    parent: File, affirmative: bool, budget: &CgroupBudget,
    deadline: Instant, cleanup_deadline: Instant, cancel: &AtomicBool,
) -> Result<PreparedScope, SetupFailure> {
    if !affirmative { return Err(refusal(SetupError::NotAuthorized)); }
    if cleanup_deadline <= deadline { return Err(refusal(SetupError::InvalidDeadline)); }
    check(deadline, cancel).map_err(|e| refusal(e.into()))?;
    let parent_stamp = Stamp::capture(&parent).map_err(|e| refusal(e.into()))?;
    let placement = validate_parent(&parent, parent_stamp, deadline, cancel).map_err(refusal)?;
    parent_stamp.verify(&parent).map_err(|e| refusal(e.into()))?;
    check(deadline, cancel).map_err(|e| refusal(e.into()))?;
    let name = fresh_leaf_name().map_err(refusal)?;
    check(deadline, cancel).map_err(|e| refusal(e.into()))?;
    let child = match create_leaf(&parent, &name) {
        Ok(child) => child,
        Err(CreateFailure::BeforeCreate(error)) => return Err(refusal(error)),
        Err(CreateFailure::UnverifiedCreated) => return Err(SetupFailure {
            error: SetupError::OpenFailed, cleanup: CleanupState::RecoveryRequired, recovery: None,
        }),
    };
    let reader = match CgroupReader::from_trusted_scope(child) {
        Ok(reader) => CgroupReader { placement, ..reader },
        Err(error) => return Err(SetupFailure {
            error: error.into(), cleanup: CleanupState::RecoveryRequired, recovery: None,
        }),
    };
    let target = PreparedScope { parent, parent_stamp, name, reader, budget: budget.clone(), removed: false,
        attaching: std::sync::Mutex::new(()) };
    configure_new(target, budget, placement, deadline, cleanup_deadline, cancel).map_err(|failure| SetupFailure {
        error: failure.error, cleanup: failure.cleanup, recovery: failure.retained.map(|scope| Box::new(RecoveryScope(scope))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}, time::{Duration, SystemTime, UNIX_EPOCH}};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "autoference-empty-leaf-{}-{}-{}", std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn open(&self) -> File { File::open(&self.0).unwrap() }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn budget() -> CgroupBudget {
        CgroupBudget::new(4096, 100_000, 100_000, 32, &[3, 1], &[0, 2]).unwrap()
    }
    fn deadlines() -> (Instant, Instant) {
        let now = Instant::now();
        (now + Duration::from_secs(5), now + Duration::from_secs(10))
    }

    #[test]
    fn cpu_watch_preserves_both_observations_and_stops_at_the_first_refusal() {
        use crate::supervision::linux_limits::host_resources::{tests::snapshot, HostField};
        let fixture = Fixture::new();
        let parent = fixture.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let scope = PreparedScope {
            parent, parent_stamp: stamp, name: "fixture".into(),
            reader: CgroupReader { scope: fixture.open(), stamp, placement: Placement::Cpuset }, budget: budget(), removed: false,
            attaching: std::sync::Mutex::new(()),
        };
        let cancel = AtomicBool::new(false);
        let (deadline, _) = deadlines();
        let policy = || CpuReferenceSafety::new(0, Duration::from_secs(2)).unwrap();
        let disk = DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 0 };
        // A regular directory must never enable the public monitor constructor.
        assert!(scope.watch_cpu(policy(), &snapshot(Instant::now()), disk, deadline, &cancel).is_err());
        let scratch = fixture.open();
        assert!(scope.watch_linux_cpu(policy(), &scratch, disk, deadline, &cancel).is_err());
        let simulated = || {
            let start = Instant::now() - Duration::from_millis(1);
            let host = policy().begin_cpu_monitor(&snapshot(start), &scope.budget, disk, start).unwrap();
            CpuWatch { scope: &scope, host, deadline, cancel: &cancel, refusal: None }
        };
        let limits = HardLimitReadback {
            memory_max_bytes: 4096, memory_current_bytes: 512, cpu_quota_us: 100_000,
            cpu_period_us: 100_000, effective_cpu_count: 2, placement: Placement::Cpuset, tasks_max: 32, tasks_current: 1,
        };
        let mut watch = simulated();
        let sample = snapshot(Instant::now());
        let (hard, host) = watch.poll(&sample, |end, token| {
            assert_eq!(end, deadline);
            assert!(std::ptr::eq(token, &cancel));
            Ok(limits)
        }).unwrap();
        assert_eq!(hard, limits);
        assert!(host.monitoring.required_ram_reserve_bytes > hard.memory_max_bytes);
        let lost = CpuWatchError::Scope(SetupError::ChildChanged);
        assert_eq!(watch.poll(&sample, |_, _| Err(SetupError::ChildChanged)), Err(lost));
        assert_eq!(watch.poll(&sample, |_, _| unreachable!()), Err(lost));

        let mut watch = simulated();
        let mut missing = snapshot(Instant::now());
        missing.thermal = None;
        let unsafe_host = CpuWatchError::Host(HostResourceError::Missing(HostField::Thermal));
        assert_eq!(watch.poll(&missing, |_, _| Ok(limits)), Err(unsafe_host));
        assert_eq!(watch.poll(&sample, |_, _| unreachable!()), Err(unsafe_host));

        let mut watch = simulated();
        watch.deadline = Instant::now();
        assert_eq!(watch.poll(&sample, |_, _| unreachable!()),
            Err(CpuWatchError::Scope(SetupError::Readback(ScopeReadError::Deadline))));
        let mut watch = simulated();
        let stopped = CpuWatchError::Scope(SetupError::Readback(ScopeReadError::Cancelled));
        assert_eq!(watch.poll(&snapshot(Instant::now()), |_, token| {
            token.store(true, Ordering::Release);
            Ok(limits)
        }), Err(stopped));
        cancel.store(false, Ordering::Release);
        assert_eq!(watch.poll(&sample, |_, _| unreachable!()), Err(stopped));

        let mut watch = simulated();
        let phase = std::cell::Cell::new(0);
        let (hard, _) = watch.poll_sampled(|end, token| {
            assert_eq!(end, deadline);
            assert!(std::ptr::eq(token, &cancel));
            assert!(matches!(phase.get(), 0 | 2));
            phase.set(phase.get() + 1);
            Ok(limits)
        }, |end, token| {
            assert_eq!(end, deadline);
            assert!(std::ptr::eq(token, &cancel));
            assert_eq!(phase.replace(2), 1);
            Ok(snapshot(Instant::now()))
        }).unwrap();
        assert_eq!((phase.get(), hard), (3, limits));
        assert_eq!(watch.poll_sampled(|_, _| Err(SetupError::ChildChanged),
            |_, _| unreachable!()), Err(lost));
        assert_eq!(watch.poll_sampled(|_, _| unreachable!(), |_, _| unreachable!()), Err(lost));

        let mut watch = simulated();
        let mut first_read = true;
        assert_eq!(watch.poll_sampled(|_, _| {
            if !first_read { return Err(SetupError::ChildChanged); }
            first_read = false;
            Ok(limits)
        }, |_, _| Ok(snapshot(Instant::now()))), Err(lost));
        assert_eq!(watch.poll_sampled(|_, _| unreachable!(), |_, _| unreachable!()), Err(lost));

        let mut watch = simulated();
        let mut reads = 0;
        assert_eq!(watch.poll_sampled(|_, _| { reads += 1; Ok(limits) },
            |_, _| Err(unsafe_host)), Err(unsafe_host));
        assert_eq!(reads, 1);
        assert_eq!(watch.poll_sampled(|_, _| unreachable!(), |_, _| unreachable!()), Err(unsafe_host));

        let mut watch = simulated();
        assert_eq!(watch.poll_sampled(|_, token| {
            token.store(true, Ordering::Release);
            Ok(limits)
        }, |_, _| unreachable!()), Err(stopped));
        cancel.store(false, Ordering::Release);
        assert_eq!(watch.poll_sampled(|_, _| unreachable!(), |_, _| unreachable!()), Err(stopped));

        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();
        let (first, retry) = {
            let mut observe = simulated().for_child(&mut child);
            (observe(&snapshot(Instant::now())), observe(&snapshot(Instant::now())))
        };
        let (live, again) = {
            let baseline_start = Instant::now();
            let maximum_age = Duration::from_millis(20);
            let monitor = LinuxCpuWatch { watch: simulated(), scratch: &scratch, baseline_start, maximum_age };
            assert_eq!(monitor.publication_window(), (baseline_start + maximum_age, maximum_age));
            let mut observe = monitor.for_child(&mut child);
            (observe(), observe())
        };
        assert!(child.wait().unwrap().success());
        assert!(matches!(live, Err(CpuWatchError::Scope(_))));
        assert_eq!(again, live);
        assert!(matches!(first, Err(CpuWatchError::Scope(_))));
        assert_eq!(retry, first);
    }

    #[test]
    fn affinity_leaf_reads_no_cpuset_files_and_strict_leaf_still_requires_them() {
        let fixture = Fixture::new();
        let dir = fixture.open();
        let stamp = Stamp::capture(&dir).unwrap();
        let (deadline, _) = deadlines();
        let cancel = AtomicBool::new(false);
        let observed = HardLimitReadback {
            memory_max_bytes: 4096, memory_current_bytes: 512, cpu_quota_us: 100_000,
            cpu_period_us: 100_000, effective_cpu_count: 2, placement: Placement::Affinity, tasks_max: 32, tasks_current: 1,
        };
        fs::write(fixture.0.join("cgroup.subtree_control"), "").unwrap();
        assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Affinity, deadline, &cancel, || Ok(observed)),
            Ok(observed));
        assert!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || Ok(observed)).is_err());
        fs::write(fixture.0.join("cgroup.subtree_control"), "pids").unwrap();
        assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Affinity, deadline, &cancel, || unreachable!()),
            Err(SetupError::ChildChanged));
    }

    /// Re-executed as a child with several threads for the affinity test.
    #[test]
    fn affinity_thread_fixture() {
        if std::env::var_os("AUTOFERENCE_TEST_AFFINITY_THREADS").is_some() {
            for _ in 0..3 { std::thread::spawn(|| std::thread::sleep(Duration::from_secs(60))); }
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    #[test]
    fn affinity_pins_and_reads_back_every_thread_of_a_child() {
        struct Owned(Child);
        impl Drop for Owned {
            fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
        }
        let mut child = Owned(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "supervision::linux_limits::scope::prepare::tests::affinity_thread_fixture", "--nocapture"])
            .env("AUTOFERENCE_TEST_AFFINITY_THREADS", "1")
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
            .spawn().unwrap());
        let pid = child.0.id();
        let end = Instant::now() + Duration::from_secs(15);
        while thread_ids(pid).map_or(0, |ids| ids.len()) < 4 {
            assert!(Instant::now() < end, "fixture threads did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        // Owned attachment would refuse this child before pinning (ADR-008).
        assert!(!sole_thread(pid, &thread_ids(pid).unwrap()));
        let ours = sched_getaffinity(None).unwrap();
        let usable: Vec<u32> = (0..CpuSet::MAX_CPU).filter(|&cpu| ours.is_set(cpu)).map(|cpu| cpu as u32).collect();
        // A real narrowing derived from this host's own mask, never fixed CPU ids.
        assert!(usable.len() >= 2, "a single usable CPU cannot show a narrowing or a refusal");
        let one: BTreeSet<u32> = usable[..1].iter().copied().collect();
        pin_threads(pid, &one, &thread_ids(pid).unwrap()).unwrap();
        thread_masks_within(pid, &one, true).unwrap();
        thread_masks_within(pid, &usable.iter().copied().collect(), false).unwrap();
        assert_eq!(thread_masks_within(pid, &BTreeSet::from([usable[1]]), false), Err(SetupError::Affinity));
        // Outside the settable range refuses before any syscall.
        assert_eq!(pin_threads(pid, &BTreeSet::from([CpuSet::MAX_CPU as u32]), &thread_ids(pid).unwrap()), Err(SetupError::Affinity));
        assert!(live_child_pid_is(&mut child.0, pid));
    }

    #[test]
    fn only_a_single_threaded_child_is_its_sole_thread() {
        assert!(sole_thread(7, &BTreeSet::from([7])));
        assert!(!sole_thread(7, &BTreeSet::from([7, 8])));
        assert!(!sole_thread(7, &BTreeSet::from([8])));
        assert!(!sole_thread(7, &BTreeSet::new()));
        assert!(!sole_thread(u32::MAX, &BTreeSet::from([-1])));
        let mut child = std::process::Command::new("sleep").arg("60")
            .stdin(std::process::Stdio::null()).spawn().unwrap();
        let sole = thread_ids(child.id()).map(|ids| sole_thread(child.id(), &ids));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(sole, Ok(true));
    }

    fn live_child_pid_is(child: &mut Child, pid: u32) -> bool {
        super::super::live_child_pid(child) == Ok(pid)
    }

    #[test]
    fn limits_require_configured_cpus_stable_nodes_and_no_child_controllers() {
        let fixture = Fixture::new();
        let dir = fixture.open();
        let stamp = Stamp::capture(&dir).unwrap();
        let (deadline, _) = deadlines();
        let cancel = AtomicBool::new(false);
        let nodes = fixture.0.join("cpuset.mems.effective");
        let controllers = fixture.0.join("cgroup.subtree_control");
        let cpus = fixture.0.join("cpuset.cpus");
        let observed = HardLimitReadback {
            memory_max_bytes: 4096, memory_current_bytes: 512, cpu_quota_us: 100_000,
            cpu_period_us: 100_000, effective_cpu_count: 2, placement: Placement::Cpuset, tasks_max: 32, tasks_current: 1,
        };
        fs::write(&controllers, "").unwrap();
        fs::write(&nodes, "0-1\n").unwrap();
        for invalid in ["", "0-3", "0,2", "1,1,3", "1", "unknown"] {
            fs::write(&cpus, invalid).unwrap();
            assert!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || Ok(observed)).is_err());
        }
        fs::write(&cpus, "1,3\n").unwrap();
        for invalid in ["", "0,0", "2-1", "unknown"] {
            fs::write(&nodes, invalid).unwrap();
            assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || unreachable!()),
                Err(SetupError::ReadFailed));
        }
        fs::write(&nodes, "0-1\n").unwrap();
        assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || Ok(observed)), Ok(observed));
        assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel,
            || Err(ScopeReadError::UnexpectedMembership)),
            Err(SetupError::Readback(ScopeReadError::UnexpectedMembership)));
        for (file, replacement) in [(&nodes, "0,2"), (&cpus, "1-3"), (&controllers, "cpu")] {
            fs::write(&nodes, "0-1\n").unwrap();
            fs::write(&cpus, "1,3\n").unwrap();
            assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || {
                fs::write(file, replacement).unwrap();
                Ok(observed)
            }), Err(SetupError::ChildChanged));
        }
        fs::write(&controllers, "").unwrap();
        assert_eq!(with_stable_placement(&dir, stamp, &budget(), Placement::Cpuset, deadline, &cancel, || {
            cancel.store(true, Ordering::Release);
            Ok(observed)
        }), Err(SetupError::Readback(ScopeReadError::Cancelled)));
    }

    #[test]
    fn prepared_scope_rejects_replaced_budget_and_removed_leaf_before_child_use() {
        let fixture = Fixture::new();
        let parent = fixture.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let mut prepared = PreparedScope {
            parent, parent_stamp: stamp, name: "fixture".into(),
            reader: CgroupReader { scope: fixture.open(), stamp, placement: Placement::Cpuset }, budget: budget(), removed: false,
            attaching: std::sync::Mutex::new(()),
        };
        let (deadline, _) = deadlines();
        let cancel = AtomicBool::new(false);
        let mut changed = budget();
        changed.memory_max_bytes *= 2;
        let different_reserve = CgroupBudget::new(4096, 100_000, 100_000, 32, &[3, 1], &[0, 4]).unwrap();
        for replacement in [changed, different_reserve] {
            assert_eq!(prepared.observe_empty(&replacement, deadline, &cancel),
                Err(SetupError::Readback(ScopeReadError::Limit(LimitRefusal::InvalidBudget))));
        }
        prepared.removed = true;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();
        let result = prepared.observe_owned_child(&mut child, deadline, &cancel);
        assert!(child.wait().unwrap().success());
        assert_eq!(result, Err(SetupError::ChildChanged));
    }

    #[test]
    fn owned_attachment_refuses_before_any_write_unless_leaf_and_child_are_current() {
        let fixture = Fixture::new();
        let parent = fixture.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let prepared = PreparedScope {
            parent, parent_stamp: stamp, name: "fixture".into(),
            reader: CgroupReader { scope: fixture.open(), stamp, placement: Placement::Cpuset }, budget: budget(), removed: false,
            attaching: std::sync::Mutex::new(()),
        };
        let procs = fixture.0.join("cgroup.procs");
        fs::write(&procs, "").unwrap();
        let (deadline, _) = deadlines();
        let spawn = || std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();

        // A reaped child has no live identity to attach.
        let mut exited = spawn();
        assert!(exited.wait().unwrap().success());
        assert_eq!(prepared.attach_owned_child(&mut exited, deadline, &AtomicBool::new(false)),
            Err(SetupError::Readback(ScopeReadError::ChildExited)));

        // Stays alive until killed, so every refusal below is the one named.
        let mut child = std::process::Command::new("sleep").arg("60")
            .stdin(std::process::Stdio::null()).spawn().unwrap();
        // Cancellation and an expired deadline stop before the leaf is touched.
        let cancelled = prepared.attach_owned_child(&mut child, deadline, &AtomicBool::new(true));
        let expired = prepared.attach_owned_child(&mut child, Instant::now(), &AtomicBool::new(false));
        // A leaf without a verified cgroup v2 delegation never receives a PID.
        let unverified = prepared.attach_owned_child(&mut child, deadline, &AtomicBool::new(false));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(cancelled, Err(SetupError::Readback(ScopeReadError::Cancelled)));
        assert_eq!(expired, Err(SetupError::Readback(ScopeReadError::Deadline)));
        // A group-writable fixture dir (umask 002) fails the owner check; under umask 022
        // the cgroup v2 filesystem check refuses instead; as root the owner check refuses
        // first. All precede any write.
        assert!(matches!(unverified, Err(SetupError::InvalidDelegation | SetupError::RootRefused
            | SetupError::Readback(ScopeReadError::NotCgroupV2))), "{unverified:?}");
        assert_eq!(fs::read_to_string(&procs).unwrap(), "");
        assert_eq!(Setting::Processes.name(), "cgroup.procs");
    }

    #[test]
    fn exact_finite_plan_and_kernel_generated_leaf_name() {
        assert_eq!(plan(&budget(), Placement::Cpuset), [
            (Setting::DescendantsMax, "0".to_owned()),
            (Setting::MemorySwapMax, "0".to_owned()), (Setting::MemoryMax, "4096".to_owned()),
            (Setting::CpuBurst, "0".to_owned()), (Setting::CpuMax, "100000 100000".to_owned()),
            (Setting::CpuPlacement, "1,3".to_owned()), (Setting::TasksMax, "32".to_owned()),
        ]);
        assert_eq!(name_from_entropy(|_| Err(Errno::AGAIN)), Err(SetupError::RandomUnavailable));
        assert_eq!(name_from_entropy(|_| Ok(0)), Err(SetupError::RandomUnavailable));
        assert_eq!(name_from_entropy(|buf| Ok(buf.len())), Err(SetupError::RandomUnavailable));
        let name = fresh_leaf_name().unwrap();
        let suffix = name.strip_prefix("autoference-").unwrap();
        assert_eq!(suffix.len(), 64);
        assert!(suffix.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_ne!(name, fresh_leaf_name().unwrap());
    }
    #[test]
    fn missing_controller_or_unknown_empty_state_refuses() {
        assert_eq!(controller_mode("cpu cpuset memory pids io\n"), Some(Placement::Cpuset));
        assert_eq!(controller_mode("cpu memory pids\n"), Some(Placement::Affinity));
        // Extra controllers without cpuset neither widen nor weaken placement.
        assert_eq!(controller_mode("cpu io memory pids hugetlb\n"), Some(Placement::Affinity));
        for bad in ["cpu memory", "cpu cpuset memory", "cpu cpuset memory pids pids", "cpu cpuset memory +pids", ""] {
            assert_eq!(controller_mode(bad), None);
        }
        let affinity = plan(&budget(), Placement::Affinity);
        assert!(affinity.iter().all(|(setting, _)| *setting != Setting::CpuPlacement));
        assert_eq!(affinity.len() + 1, plan(&budget(), Placement::Cpuset).len());
        assert!(empty_events("populated 0\nfrozen 0\n"));
        for bad in ["populated 1\nfrozen 0", "populated 0", "populated 0\nfrozen 1", "populated 0\npopulated 0\nfrozen 0"] {
            assert!(!empty_events(bad));
        }
        // Descendant/PID checks now use the shared #172 membership reader.
        let fixture = Fixture::new();
        let directory = fixture.open();
        let stamp = Stamp::capture(&directory).unwrap();
        let (deadline, _) = deadlines();
        let cancel = AtomicBool::new(false);
        for (file, value) in [
            ("cgroup.type", "domain\n"),
            ("cgroup.events", "populated 0\nfrozen 0\n"),
            ("cgroup.subtree_control", ""),
            ("pids.current", "0\n"),
            ("cgroup.stat", "nr_descendants 0\nnr_dying_descendants 0\n"),
            ("cgroup.procs", ""),
        ] {
            fs::write(fixture.0.join(file), value).unwrap();
        }
        assert!(ensure_empty(&directory, stamp, deadline, &cancel).is_ok());
        fs::write(fixture.0.join("cgroup.procs"), "123\n").unwrap();
        assert_eq!(ensure_empty(&directory, stamp, deadline, &cancel),
            Err(SetupError::Readback(ScopeReadError::UnexpectedMembership)));
        fs::write(fixture.0.join("cgroup.procs"), "").unwrap();
        fs::write(fixture.0.join("cgroup.stat"),
            "nr_descendants 0\nnr_dying_descendants 1\n").unwrap();
        assert_eq!(ensure_empty(&directory, stamp, deadline, &cancel),
            Err(SetupError::Readback(ScopeReadError::DescendantsPresent)));
    }
    #[test]
    fn descriptor_creation_never_reuses_existing_name_or_follows_substitution() {
        let fixture = Fixture::new();
        let parent = fixture.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let name = fresh_leaf_name().unwrap();
        let child = match create_leaf(&parent, &name) { Ok(c) => c, Err(_) => panic!("fixture mkdir failed") };
        let child_stamp = Stamp::capture(&child).unwrap();
        assert!(matches!(create_leaf(&parent, &name), Err(CreateFailure::BeforeCreate(SetupError::NameCollision))));
        assert!(check_named_child(&parent, stamp, &name, child_stamp).is_ok());
        let original = fixture.0.join(&name);
        let moved = fixture.0.join("moved");
        fs::rename(&original, &moved).unwrap();
        fs::create_dir(&original).unwrap();
        assert_eq!(check_named_child(&parent, stamp, &name, child_stamp), Err(SetupError::ChildChanged));
        fs::remove_dir(&original).unwrap();
        std::os::unix::fs::symlink(&moved, &original).unwrap();
        assert_eq!(check_named_child(&parent, stamp, &name, child_stamp), Err(SetupError::ChildChanged));
        assert!(moved.is_dir());
    }
    #[test]
    fn exact_descriptor_removal_never_deletes_replacement_or_nonempty_directory() {
        let fixture = Fixture::new();
        let parent = fixture.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let name = fresh_leaf_name().unwrap();
        let child = match create_leaf(&parent, &name) { Ok(c) => c, Err(_) => panic!("fixture mkdir failed") };
        let child_stamp = Stamp::capture(&child).unwrap();
        let path = fixture.0.join(&name);
        let descendant = path.join("descendant");
        fs::create_dir(&descendant).unwrap();
        assert_eq!(remove_verified_leaf(&parent, stamp, &name, child_stamp), Err(SetupError::CleanupFailed));
        assert!(descendant.is_dir());
        fs::remove_dir(&descendant).unwrap();
        fs::write(path.join("sentinel"), b"owned fixture").unwrap();
        assert_eq!(remove_verified_leaf(&parent, stamp, &name, child_stamp), Err(SetupError::CleanupFailed));
        assert_eq!(fs::read(path.join("sentinel")).unwrap(), b"owned fixture");
        fs::remove_file(path.join("sentinel")).unwrap();
        remove_verified_leaf(&parent, stamp, &name, child_stamp).unwrap();
        assert!(!path.exists());
        fs::create_dir(&path).unwrap();
        assert_eq!(remove_verified_leaf(&parent, stamp, &name, child_stamp), Err(SetupError::ChildChanged));
        assert!(path.is_dir());
    }

    #[test]
    fn public_setup_refuses_ordinary_directory_and_unapproved_requests_without_mutation() {
        let fixture = Fixture::new();
        let (deadline, cleanup) = deadlines();
        for affirmative in [false, true] {
            let result = prepare_empty_scope(fixture.open(), affirmative, &budget(), deadline, cleanup, &AtomicBool::new(false));
            assert!(matches!(result, Err(SetupFailure { cleanup: CleanupState::NotCreated, .. })));
            assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
        }
    }

    #[test]
    fn missing_descendant_ceiling_has_a_distinct_setup_error() {
        let fixture = Fixture::new();
        let scope = fixture.open();
        let stamp = Stamp::capture(&scope).unwrap();
        let (deadline, _) = deadlines();
        assert_eq!(
            write_setting(&scope, stamp, Setting::DescendantsMax, "0", deadline, &AtomicBool::new(false)),
            Err(SetupError::DescendantCeilingUnavailable),
        );
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
    }

    #[derive(Default)]
    struct Fake {
        written: Vec<Setting>, fail_at: Option<Setting>, refuse_readback: bool,
        refuse_empty: bool, fail_cleanup: bool, cleanup_calls: usize,
    }
    impl EmptyTarget for Fake {
        fn check_empty(&self, _: Instant, _: &AtomicBool) -> Result<(), SetupError> {
            if self.refuse_empty { Err(SetupError::ChildNotEmpty) } else { Ok(()) }
        }
        fn configure(&mut self, setting: Setting, _: &str, _: Instant, _: &AtomicBool) -> Result<(), SetupError> {
            self.written.push(setting);
            if self.fail_at == Some(setting) { Err(SetupError::WriteFailed(setting)) } else { Ok(()) }
        }
        fn final_readback(&self, _: &CgroupBudget, _: Instant, _: &AtomicBool) -> Result<(), SetupError> {
            if self.refuse_readback { Err(SetupError::ReadFailed) } else { Ok(()) }
        }
        fn cleanup(&mut self, _: Instant) -> Result<(), SetupError> {
            self.cleanup_calls += 1;
            if self.fail_cleanup { Err(SetupError::CleanupFailed) } else { Ok(()) }
        }
    }
    #[test]
    fn every_partial_write_failure_stops_and_attempts_only_one_cleanup() {
        let (deadline, cleanup) = deadlines();
        for (index, (setting, _)) in plan(&budget(), Placement::Cpuset).into_iter().enumerate() {
            for fail_cleanup in [false, true] {
                let target = Fake { fail_at: Some(setting), fail_cleanup, ..Default::default() };
                let result = configure_new(target, &budget(), Placement::Cpuset, deadline, cleanup, &AtomicBool::new(false));
                let failure = match result { Err(f) => f, Ok(_) => panic!("partial setup accepted") };
                assert_eq!(failure.error, SetupError::WriteFailed(setting));
                if fail_cleanup {
                    assert_eq!(failure.cleanup, CleanupState::RecoveryRequired);
                    let retained = failure.retained.unwrap();
                    assert_eq!(retained.cleanup_calls, 1);
                    assert_eq!(retained.written.len(), index + 1);
                } else {
                    assert_eq!(failure.cleanup, CleanupState::Removed);
                    assert!(failure.retained.is_none());
                }
            }
        }
    }
    #[test]
    fn cancellation_expiry_nonempty_and_readback_failure_never_admit() {
        let (deadline, cleanup) = deadlines();
        for (target, work_deadline, cancelled) in [
            (Fake { fail_cleanup: true, ..Default::default() }, deadline, true),
            (Fake { fail_cleanup: true, ..Default::default() }, Instant::now(), false),
            (Fake { refuse_empty: true, fail_cleanup: true, ..Default::default() }, deadline, false),
            (Fake { refuse_readback: true, fail_cleanup: true, ..Default::default() }, deadline, false),
        ] {
            let result = configure_new(target, &budget(), Placement::Cpuset, work_deadline, cleanup, &AtomicBool::new(cancelled));
            let failure = match result { Err(f) => f, Ok(_) => panic!("unsafe setup accepted") };
            assert_eq!(failure.cleanup, CleanupState::RecoveryRequired);
            let retained = failure.retained.unwrap();
            assert_eq!(retained.cleanup_calls, 1);
            if retained.refuse_readback { assert_eq!(retained.written.len(), plan(&budget(), Placement::Cpuset).len()); }
            else { assert!(retained.written.is_empty()); }
        }
        let result = configure_new(Fake::default(), &budget(), Placement::Cpuset, deadline, cleanup, &AtomicBool::new(false));
        let success = match result { Ok(t) => t, Err(_) => panic!("valid fixture refused") };
        assert_eq!(success.written.len(), plan(&budget(), Placement::Cpuset).len());
        assert_eq!(success.cleanup_calls, 0);
    }
}
