//! R02.2: bounded read-only cgroup-v2 observation from an existing scope fd.
//! The caller must be the trusted independent native scope owner. This module
//! cannot create a cgroup, prove exclusive membership, admit or start work,
//! set limits, signal a process, or grant any OS policy authority.
pub mod prepare;

use super::{CgroupBudget, CgroupReadback, Field, HardLimitReadback, LimitRefusal, Placement, Stage, MAX_FIELD_BYTES};
use crate::hardware::resources::{linux_cpu, ResourceSnapshot, Timed};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags};
use rustix::thread::{sched_getaffinity, CpuSet};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

// Linux UAPI include/uapi/linux/magic.h, CGROUP2_SUPER_MAGIC.
const CGROUP2_MAGIC: u32 = 0x6367_7270;
const DESCENDANTS_MAX_FILE: &str = "cgroup.max.descendants";

const FIELDS: [(Field, &str); 13] = [
    (Field::CgroupType, "cgroup.type"),
    (Field::CgroupEvents, "cgroup.events"),
    (Field::CpuMax, "cpu.max"),
    (Field::CpuBurst, "cpu.max.burst"),
    (Field::EffectiveCpus, "cpuset.cpus.effective"),
    (Field::MemoryMax, "memory.max"),
    (Field::MemorySwapMax, "memory.swap.max"),
    (Field::PidsMax, "pids.max"),
    (Field::MemoryEvents, "memory.events"),
    (Field::PidsEvents, "pids.events"),
    (Field::MemoryCurrent, "memory.current"),
    (Field::MemorySwapCurrent, "memory.swap.current"),
    (Field::PidsCurrent, "pids.current"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeReadError {
    UnavailableScope,
    NotDirectory,
    NotCgroupV2,
    ScopeChanged,
    Unavailable(Field),
    InvalidFile(Field),
    InvalidText(Field),
    Oversized(Field),
    Changed(Field),
    UnsupportedScopeType,
    UnexpectedMembership,
    DescendantsPresent,
    ChildExited,
    ChildUnavailable,
    Cancelled,
    Deadline,
    Limit(LimitRefusal),
}

/// Process-local descriptor identity; never serialized or returned to UI.
/// Kernel inode/device metadata is not authorization or proof of ownership.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    dev: u64,
    ino: u64,
}

impl Stamp {
    fn capture(scope: &File) -> Result<Self, ScopeReadError> {
        let metadata = scope.metadata().map_err(|_| ScopeReadError::UnavailableScope)?;
        if !metadata.is_dir() {
            return Err(ScopeReadError::NotDirectory);
        }
        if metadata.nlink() == 0 {
            return Err(ScopeReadError::ScopeChanged);
        }
        Ok(Self { dev: metadata.dev(), ino: metadata.ino() })
    }

    fn verify(self, scope: &File) -> Result<(), ScopeReadError> {
        if Self::capture(scope)? != self {
            return Err(ScopeReadError::ScopeChanged);
        }
        Ok(())
    }
}

fn require_cgroup2(scope: &File) -> Result<(), ScopeReadError> {
    let fs = fstatfs(scope).map_err(|_| ScopeReadError::UnavailableScope)?;
    if fs.f_type as u32 != CGROUP2_MAGIC {
        return Err(ScopeReadError::NotCgroupV2);
    }
    Ok(())
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), ScopeReadError> {
    if cancel.load(Ordering::Acquire) {
        return Err(ScopeReadError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ScopeReadError::Deadline);
    }
    Ok(())
}

impl CgroupBudget {
    fn eligible_count(&self, before: CpuSet, after: CpuSet) -> Option<u32> {
        if before != after || !self.allowed.iter().chain(&self.reserved).all(|&id| {
            let id = id as usize;
            id < CpuSet::MAX_CPU && before.is_set(id)
        }) {
            return None;
        }
        // The budget sets are disjoint. The host projection subtracts the
        // reserve once, leaving only CPUs available to the owned workload.
        u32::try_from(self.allowed.len().checked_add(self.reserved.len())?).ok()
    }

    /// Only the trusted supervisor may supply the approved scratch directory
    /// and the host's independently timed memory, pressure and swap samples.
    /// Calling-thread affinity is an additional constraint, never evidence of
    /// child membership, physical-core isolation or an effective CPU quota.
    pub fn observe_cpu_scope(
        &self, mut host: ResourceSnapshot, scratch: &File, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<ResourceSnapshot, ScopeReadError> {
        check(deadline, cancel)?;
        let observed_at = Instant::now();
        let before = sched_getaffinity(None).ok();
        host.disk = linux_cpu::disk(scratch, deadline, cancel);
        host.thermal = linux_cpu::thermal(deadline, cancel);
        check(deadline, cancel)?;
        host.eligible_logical_threads = before.and_then(|before| {
            let value = self.eligible_count(before, sched_getaffinity(None).ok()?)?;
            Some(Timed { observed_at, value })
        });
        check(deadline, cancel)?;
        Ok(host)
    }
}

/// Read a fixed kernel field relative to the retained descriptor. No path
/// supplied by UI, provider, procfs text or workload is accepted. No fallback
/// to an ordinary path open on kernels without openat2.
fn read_field(
    scope: &File,
    stamp: Stamp,
    index: usize,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<String, ScopeReadError> {
    let (field, name) = FIELDS[index];
    read_fixed_field(scope, stamp, field, name, deadline, cancel)
}

fn read_fixed_field(
    scope: &File,
    stamp: Stamp,
    field: Field,
    name: &'static str,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<String, ScopeReadError> {
    check(deadline, cancel)?;
    let fd = openat2(
        scope,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS |
            ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
    ).map_err(|_| ScopeReadError::Unavailable(field))?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| ScopeReadError::Unavailable(field))?;
    if !meta.is_file() || meta.dev() != stamp.dev {
        return Err(ScopeReadError::InvalidFile(field));
    }
    // A cgroup virtual file commonly reports size zero; cap actual bytes
    // instead of trusting st_size. Never collect arbitrary diagnostic text.
    let mut bytes = Vec::new();
    file.take(MAX_FIELD_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|_| ScopeReadError::Unavailable(field))?;
    check(deadline, cancel)?;
    if bytes.len() > MAX_FIELD_BYTES {
        return Err(ScopeReadError::Oversized(field));
    }
    if !bytes.is_ascii() || bytes.contains(&0) {
        return Err(ScopeReadError::InvalidText(field));
    }
    String::from_utf8(bytes).map_err(|_| ScopeReadError::InvalidText(field))
}

// Initial reference admits observations for a single owned process (which
// may have threads), never an arbitrary process tree or a shared scope.
// cgroup.procs contains process IDs, not individual thread IDs. Do not retain
// or report these transient identifiers, including when a foreign PID appears.
fn check_leaf_membership(
    processes: &str,
    stats: &str,
    expected: Option<u32>,
) -> Result<(), ScopeReadError> {
    let stats = super::counters(Some(stats), Field::CgroupStat)
        .map_err(ScopeReadError::Limit)?;
    for key in ["nr_descendants", "nr_dying_descendants"] {
        if super::counter(&stats, key, Field::CgroupStat)
            .map_err(ScopeReadError::Limit)? != 0
        {
            return Err(ScopeReadError::DescendantsPresent);
        }
    }

    let mut ids = processes.split_ascii_whitespace();
    match (expected, ids.next()) {
        (None, None) => Ok(()),
        (Some(pid), Some(value)) if pid != 0 => {
            // Exact one positive decimal PID. Duplicate rows, multiple members,
            // PID namespaces that hide a member and malformed rows abstain.
            let observed = super::decimal(value, Field::CgroupProcesses)
                .map_err(ScopeReadError::Limit)?;
            if observed != u64::from(pid) || ids.next().is_some() {
                return Err(ScopeReadError::UnexpectedMembership);
            }
            Ok(())
        }
        _ => Err(ScopeReadError::UnexpectedMembership),
    }
}

fn read_leaf_membership(
    scope: &File,
    stamp: Stamp,
    expected: Option<u32>,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), ScopeReadError> {
    stamp.verify(scope)?;
    let stats = read_fixed_field(
        scope, stamp, Field::CgroupStat, "cgroup.stat", deadline, cancel,
    )?;
    let processes = read_fixed_field(
        scope, stamp, Field::CgroupProcesses, "cgroup.procs", deadline, cancel,
    )?;
    check_leaf_membership(&processes, &stats, expected)?;
    // Bracket process membership with descendant counts too.
    let after = read_fixed_field(
        scope, stamp, Field::CgroupStat, "cgroup.stat", deadline, cancel,
    )?;
    check_leaf_membership(&processes, &after, expected)?;
    stamp.verify(scope)?;
    check(deadline, cancel)
}

fn live_child_pid(child: &mut Child) -> Result<u32, ScopeReadError> {
    match child.try_wait() {
        Ok(None) => Ok(child.id()),
        Ok(Some(_)) => Err(ScopeReadError::ChildExited),
        Err(_) => Err(ScopeReadError::ChildUnavailable),
    }
}

struct Snapshot {
    values: [String; FIELDS.len()],
}

impl Snapshot {
    fn readback(&self, placement: Placement) -> CgroupReadback<'_> {
        let v = &self.values;
        CgroupReadback {
            cpu_max: Some(&v[2]),
            cpu_max_burst: Some(&v[3]),
            cpuset_effective: (placement == Placement::Cpuset).then_some(&*v[4]),
            memory_max: Some(&v[5]),
            memory_current: Some(&v[10]),
            memory_swap_max: Some(&v[6]),
            memory_swap_current: Some(&v[11]),
            memory_events: Some(&v[8]),
            pids_max: Some(&v[7]),
            pids_current: Some(&v[12]),
            pids_events: Some(&v[9]),
            cgroup_events: Some(&v[1]),
        }
    }

    fn verify_stable(
        &self, scope: &File, stamp: Stamp, placement: Placement, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<(), ScopeReadError> {
        // Re-read configured limits, scope state and cumulative fault
        // counters around the dynamic current values. A difference abstains.
        // This is NOT an atomic kernel snapshot or proof against ABA changes.
        for (index, &(field, _)) in FIELDS[..10].iter().enumerate() {
            if !reads(placement, index) { continue; }
            if read_field(scope, stamp, index, deadline, cancel)? != self.values[index] {
                return Err(ScopeReadError::Changed(field));
            }
        }
        stamp.verify(scope)?;
        check(deadline, cancel)
    }
}

// Without a delegated cpuset controller the leaf has no cpuset files.
fn reads(placement: Placement, index: usize) -> bool {
    placement == Placement::Cpuset || FIELDS[index].0 != Field::EffectiveCpus
}

fn read_snapshot(
    scope: &File,
    stamp: Stamp,
    placement: Placement,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Snapshot, ScopeReadError> {
    stamp.verify(scope)?;
    let mut values: [String; FIELDS.len()] = std::array::from_fn(|_| String::new());
    for (index, value) in values.iter_mut().enumerate() {
        if !reads(placement, index) { continue; }
        *value = read_field(scope, stamp, index, deadline, cancel)?;
    }
    // Initial reference supports domain cgroups only, never threaded or
    // invalid-domain scopes.
    if values[0].trim_ascii() != "domain" {
        return Err(ScopeReadError::UnsupportedScopeType);
    }
    let snapshot = Snapshot { values };
    snapshot.verify_stable(scope, stamp, placement, deadline, cancel)?;
    Ok(snapshot)
}

fn verify_leaf_ceiling(
    scope: &File,
    stamp: Stamp,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), ScopeReadError> {
    let field = Field::CgroupDescendantsMax;
    let value = read_fixed_field(scope, stamp, field, DESCENDANTS_MAX_FILE, deadline, cancel)?;
    if value.trim_ascii() == "max" {
        return Err(ScopeReadError::Limit(LimitRefusal::Mismatch(field)));
    }
    super::exact(Some(&value), 0, field).map_err(ScopeReadError::Limit)
}

// Shared by the real adapter and ordinary-directory fixtures. Only the public
// CgroupReader entry points verify that the directory is on cgroup v2.
fn read_leaf_limits(
    scope: &File,
    stamp: Stamp,
    budget: &CgroupBudget,
    placement: Placement,
    expected: Option<u32>,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<HardLimitReadback, ScopeReadError> {
    let stage = if expected.is_some() { Stage::Running } else { Stage::BeforeLaunch };
    read_leaf_membership(scope, stamp, expected, deadline, cancel)?;
    verify_leaf_ceiling(scope, stamp, deadline, cancel)?;
    let snapshot = read_snapshot(scope, stamp, placement, deadline, cancel)?;
    let result = budget.compare_placed(&snapshot.readback(placement), stage, placement)
        .map_err(ScopeReadError::Limit)?;
    read_leaf_membership(scope, stamp, expected, deadline, cancel)?;
    verify_leaf_ceiling(scope, stamp, deadline, cancel)?;
    Ok(result)
}

/// A read-only adapter for an already acquired cgroup-v2 directory handle.
/// The caller must establish that it is the exact newly owned delegated scope,
/// not a root, shared, foreign or user-selected group. The adapter verifies
/// filesystem kind and retained identity, not exclusive ownership, delegation,
/// ancestry, workload membership, controller enforcement or actual cleanup.
pub struct CgroupReader {
    scope: File,
    stamp: Stamp,
    // Strict unless R02.2 preparation classified the parent's controllers.
    placement: Placement,
}

impl CgroupReader {
    pub fn from_trusted_scope(scope: File) -> Result<Self, ScopeReadError> {
        let stamp = Stamp::capture(&scope)?;
        require_cgroup2(&scope)?;
        Ok(Self { scope, stamp, placement: Placement::Cpuset })
    }

    /// The caller supplies the existing independent monotonic deadline. The
    /// result is observed hard-limit readback only, not an admission token.
    /// Deadline/cancel are checked between reads and after comparison; these
    /// checks do not interrupt a blocking kernel call. A future independent
    /// supervisor must enforce the hard external deadline and cleanup.
    pub fn observe(
        &self,
        budget: &CgroupBudget,
        stage: Stage,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<HardLimitReadback, ScopeReadError> {
        check(deadline, cancel)?;
        require_cgroup2(&self.scope)?;
        let snapshot = read_snapshot(&self.scope, self.stamp, self.placement, deadline, cancel)?;
        let result = budget.compare_placed(&snapshot.readback(self.placement), stage, self.placement)
            .map_err(ScopeReadError::Limit)?;
        self.stamp.verify(&self.scope)?;
        require_cgroup2(&self.scope)?;
        check(deadline, cancel)?;
        Ok(result)
    }

    /// Check exact empty membership and a zero-descendant ceiling around the limit readback.
    /// This does not establish delegation or exclusive ownership.
    pub fn observe_empty_leaf(
        &self,
        budget: &CgroupBudget,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<HardLimitReadback, ScopeReadError> {
        check(deadline, cancel)?;
        require_cgroup2(&self.scope)?;
        let result = read_leaf_limits(
            &self.scope, self.stamp, budget, self.placement, None, deadline, cancel,
        )?;
        require_cgroup2(&self.scope)?;
        self.stamp.verify(&self.scope)?;
        check(deadline, cancel)?;
        Ok(result)
    }

    /// Check the zero-descendant ceiling and the membership of a retained,
    /// directly spawned owned child. The independent owner must be its sole
    /// waiter, in the same PID namespace as the cgroup view. Observations
    /// are non-atomic; they cannot prevent migration, prove ownership of the
    /// scope, or establish that a process cannot escape between reads.
    /// No signaling or cleanup authority is derived from these observations.
    pub fn observe_owned_leaf(
        &self,
        budget: &CgroupBudget,
        child: &mut Child,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<HardLimitReadback, ScopeReadError> {
        check(deadline, cancel)?;
        require_cgroup2(&self.scope)?;
        let pid = live_child_pid(child)?;
        let result = read_leaf_limits(
            &self.scope, self.stamp, budget, self.placement, Some(pid), deadline, cancel,
        )?;
        if live_child_pid(child)? != pid {
            return Err(ScopeReadError::ChildUnavailable);
        }
        require_cgroup2(&self.scope)?;
        self.stamp.verify(&self.scope)?;
        check(deadline, cancel)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf, sync::atomic::AtomicU64, time::{Duration, SystemTime, UNIX_EPOCH}};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    const CONTENTS: [&str; FIELDS.len()] = [
        "domain\n", "populated 1\nfrozen 0\n", "200000 100000\n", "0\n",
        "0-1\n", "1000000\n", "0\n", "512\n", "max 0\noom 0\noom_kill 0\n",
        "max 0\n", "400000\n", "0\n", "2\n",
    ];

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "autoference-cgroup-fixture-{}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&path).unwrap();
            let fixture = Self(path);
            for (index, &content) in CONTENTS.iter().enumerate() {
                fixture.write(index, content);
            }
            fixture
        }

        fn write(&self, index: usize, content: impl AsRef<[u8]>) {
            fs::write(self.0.join(FIELDS[index].1), content).unwrap();
        }

        fn open(&self) -> File {
            File::open(&self.0).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    fn budget() -> CgroupBudget {
        CgroupBudget::new(1_000_000, 200_000, 100_000, 512, &[0, 1], &[2, 3]).unwrap()
    }

    #[test]
    fn requires_stable_affinity_covering_allowed_and_reserved_ids() {
        let mut original = CpuSet::new();
        for id in 0..5 { original.set(id); }
        assert_eq!(budget().eligible_count(original, original), Some(4));
        for id in [0, 3, 4] {
            let mut changed = original;
            changed.unset(id);
            changed.set(5);
            assert_eq!(budget().eligible_count(original, changed), None);
            if id < 4 { assert_eq!(budget().eligible_count(changed, changed), None); }
        }
        let oversized = CgroupBudget::new(1, 1, 1, 1, &[0], &[CpuSet::MAX_CPU as u32]).unwrap();
        assert_eq!(oversized.eligible_count(original, original), None);
    }

    #[test]
    fn excess_affinity_never_increases_the_workload_capacity() {
        let sparse = CgroupBudget::new(1, 1, 1, 1, &[1, 7], &[4]).unwrap();
        let mut mask = CpuSet::new();
        for id in [1, 4, 7] { mask.set(id); }
        assert_eq!(sparse.eligible_count(mask, mask), Some(3));
        for id in [0, 3, 5, 9] {
            mask.set(id);
            assert_eq!(sparse.eligible_count(mask, mask), Some(3));
        }
        mask.unset(4);
        assert_eq!(sparse.eligible_count(mask, mask), None);
    }

    #[test]
    fn cancelled_or_expired_host_observation_returns_no_partial_snapshot() {
        let scratch = Fixture::new();
        for (until, cancelled, error) in [
            (Instant::now(), false, ScopeReadError::Deadline),
            (deadline(), true, ScopeReadError::Cancelled),
        ] {
            assert_eq!(budget().observe_cpu_scope(ResourceSnapshot::default(), &scratch.open(),
                until, &AtomicBool::new(cancelled)), Err(error));
        }
    }

    #[test]
    fn public_adapter_rejects_non_cgroup_and_nondirectory_handles() {
        let fixture = Fixture::new();
        assert!(matches!(CgroupReader::from_trusted_scope(fixture.open()), Err(ScopeReadError::NotCgroupV2)));
        let file = File::open(fixture.0.join(FIELDS[0].1)).unwrap();
        assert!(matches!(CgroupReader::from_trusted_scope(file), Err(ScopeReadError::NotDirectory)));
    }

    #[test]
    fn fixed_descriptor_reads_feed_existing_limit_verifier() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let snapshot = read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &AtomicBool::new(false)).unwrap();
        let result = budget().compare(&snapshot.readback(Placement::Cpuset), Stage::Running).unwrap();
        assert_eq!(result.memory_current_bytes, 400_000);
        assert_eq!(result.tasks_current, 2);
        // Never consider regular fixture files real kernel evidence.
        assert_eq!(require_cgroup2(&file), Err(ScopeReadError::NotCgroupV2));
    }

    #[test]
    fn affinity_placement_reads_no_cpuset_and_strict_placement_never_falls_back() {
        let fixture = Fixture::new();
        fs::remove_file(fixture.0.join("cpuset.cpus.effective")).unwrap();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel).err(),
            Some(ScopeReadError::Unavailable(Field::EffectiveCpus)));
        let snapshot = read_snapshot(&file, stamp, Placement::Affinity, deadline(), &cancel).unwrap();
        let input = snapshot.readback(Placement::Affinity);
        assert_eq!(input.cpuset_effective, None);
        assert_eq!(budget().compare(&input, Stage::Running), Err(LimitRefusal::Missing(Field::EffectiveCpus)));
        let result = budget().compare_placed(&input, Stage::Running, Placement::Affinity).unwrap();
        assert_eq!(result.placement, Placement::Affinity);
    }

    #[test]
    fn replacing_directory_name_does_not_redirect_retained_scope() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let moved = Fixture(fixture.0.with_extension("moved"));
        fs::rename(&fixture.0, &moved.0).unwrap();
        fs::create_dir(&fixture.0).unwrap();
        fixture.write(0, "threaded\n");
        let snapshot = read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &AtomicBool::new(false)).unwrap();
        assert_eq!(snapshot.values[0], "domain\n");
        assert!(matches!(stamp.verify(&fixture.open()), Err(ScopeReadError::ScopeChanged)));
    }

    #[test]
    fn links_missing_special_or_oversized_fields_refuse() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let cancel = AtomicBool::new(false);
        let path = fixture.0.join(FIELDS[2].1);
        fs::remove_file(&path).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CpuMax))));
        symlink(FIELDS[3].1, &path).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CpuMax))));
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::InvalidFile(Field::CpuMax))));
        fs::remove_dir(&path).unwrap();
        fixture.write(2, vec![b'1'; MAX_FIELD_BYTES + 1]);
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::Oversized(Field::CpuMax))));
        fixture.write(2, b"1000\0");
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::InvalidText(Field::CpuMax))));
    }

    #[test]
    fn unstable_limits_fault_counters_and_scope_types_refuse() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let cancel = AtomicBool::new(false);
        let snapshot = read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel).unwrap();
        fixture.write(5, "2000000\n");
        assert_eq!(snapshot.verify_stable(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::Changed(Field::MemoryMax)));
        fixture.write(5, CONTENTS[5]);
        fixture.write(8, "max 1\noom 0\noom_kill 0\n");
        assert_eq!(snapshot.verify_stable(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::Changed(Field::MemoryEvents)));
        for kind in ["threaded", "domain threaded", "domain invalid"] {
            fixture.write(0, kind);
            assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &cancel), Err(ScopeReadError::UnsupportedScopeType)));
        }
    }

    const LEAF_STATS: &str = "nr_descendants 0\nnr_dying_descendants 0\n";

    #[test]
    fn leaf_membership_rejects_foreign_duplicate_or_malformed_processes() {
        assert_eq!(check_leaf_membership("", LEAF_STATS, None), Ok(()));
        assert_eq!(check_leaf_membership("123\n", LEAF_STATS, Some(123)), Ok(()));
        for processes in ["", "0\n", "124\n", "123\n124\n", "123\n123\n", "-123\n", "x", "4294967296"] {
            assert!(check_leaf_membership(processes, LEAF_STATS, Some(123)).is_err());
        }
        assert_eq!(check_leaf_membership("123\n", LEAF_STATS, None), Err(ScopeReadError::UnexpectedMembership));
        assert!(check_leaf_membership("0\n", LEAF_STATS, Some(0)).is_err());
    }

    #[test]
    fn descendant_and_dying_scope_evidence_fails_closed() {
        for stats in [
            "nr_descendants 1\nnr_dying_descendants 0\n",
            "nr_descendants 0\nnr_dying_descendants 1\n",
            "nr_descendants 0\n",
            "nr_dying_descendants 0\n",
            "nr_descendants 0\nnr_descendants 0\nnr_dying_descendants 0\n",
            "nr_descendants -1\nnr_dying_descendants 0\n",
        ] {
            assert!(check_leaf_membership("123\n", stats, Some(123)).is_err());
        }
    }

    #[test]
    fn descriptor_leaf_bracket_preserves_limit_and_membership_checks() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let cancel = AtomicBool::new(false);
        let procs = fixture.0.join("cgroup.procs");
        let stats = fixture.0.join("cgroup.stat");
        fs::write(&procs, "123\n").unwrap();
        fs::write(&stats, LEAF_STATS).unwrap();
        fs::write(fixture.0.join(DESCENDANTS_MAX_FILE), "0\n").unwrap();
        assert_eq!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, Some(123), deadline(), &cancel).unwrap().tasks_current, 2);
        fs::write(&procs, "124\n").unwrap();
        assert_eq!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, Some(123), deadline(), &cancel), Err(ScopeReadError::UnexpectedMembership));
        fs::write(&procs, "").unwrap();
        fixture.write(1, "populated 0\nfrozen 0\n");
        fixture.write(12, "0\n");
        assert!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, None, deadline(), &cancel).is_ok());
        fixture.write(5, "max\n");
        assert!(matches!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, None, deadline(), &cancel), Err(ScopeReadError::Limit(_))));
        fixture.write(5, CONTENTS[5]);
        fs::remove_file(&procs).unwrap();
        assert_eq!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, None, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CgroupProcesses)));
        symlink("cgroup.stat", &procs).unwrap();
        assert_eq!(read_leaf_limits(&file, stamp, &budget(), Placement::Cpuset, None, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CgroupProcesses)));
        assert!(matches!(CgroupReader::from_trusted_scope(file), Err(ScopeReadError::NotCgroupV2)));
    }

    #[test]
    fn empty_and_running_leaf_observations_require_the_zero_descendant_ceiling() {
        let fixture = Fixture::new();
        let scope = fixture.open();
        let stamp = Stamp::capture(&scope).unwrap();
        let cancel = AtomicBool::new(false);
        let ceiling = fixture.0.join(DESCENDANTS_MAX_FILE);
        fs::write(fixture.0.join("cgroup.stat"), LEAF_STATS).unwrap();

        for expected in [Some(123), None] {
            if expected.is_none() {
                fixture.write(1, "populated 0\nfrozen 0\n");
                fixture.write(12, "0\n");
            }
            let members = if expected.is_some() { "123\n" } else { "" };
            fs::write(fixture.0.join("cgroup.procs"), members).unwrap();
            let observe = || read_leaf_limits(&scope, stamp, &budget(), Placement::Cpuset, expected, deadline(), &cancel);
            let field = Field::CgroupDescendantsMax;
            assert_eq!(observe(), Err(ScopeReadError::Unavailable(field)));
            fs::write(&ceiling, "0\n").unwrap();
            assert!(observe().is_ok());
            for value in ["1\n", "max\n"] {
                fs::write(&ceiling, value).unwrap();
                assert_eq!(observe(), Err(ScopeReadError::Limit(LimitRefusal::Mismatch(field))));
            }
            fs::write(&ceiling, "0 1\n").unwrap();
            assert_eq!(observe(), Err(ScopeReadError::Limit(LimitRefusal::Malformed(field))));
            fs::remove_file(&ceiling).unwrap();
        }
    }

    #[test]
    fn exited_direct_child_does_not_provide_membership_identity() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn().unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(live_child_pid(&mut child), Err(ScopeReadError::ChildExited));
    }

    #[test]
    fn cancelled_expired_or_removed_scope_refuses() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &AtomicBool::new(true)), Err(ScopeReadError::Cancelled)));
        assert!(matches!(read_snapshot(&file, stamp, Placement::Cpuset, Instant::now(), &AtomicBool::new(false)), Err(ScopeReadError::Deadline)));
        fs::remove_dir_all(&fixture.0).unwrap();
        assert!(read_snapshot(&file, stamp, Placement::Cpuset, deadline(), &AtomicBool::new(false)).is_err());
    }
}
