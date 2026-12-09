//! R02.2: explicitly delegated, non-root, empty-leaf preparation.
//! No caller-supplied path, PID, arbitrary control file or global setting.
//! The trusted independent supervisor must supply a dedicated parent whose
//! exclusive write authority has already been established. Unix ownership
//! and sampled readbacks alone cannot exclude another same-UID writer.
//! There is no production call site or process attachment/termination here.
use super::{
    check, read_fixed_field, read_leaf_membership, require_cgroup2, CgroupReader,
    ScopeReadError, Stamp,
};
use super::super::{counter, counters, single, CgroupBudget, Field, HardLimitReadback};
use rustix::fs::{mkdirat, openat2, unlinkat, AtFlags, Mode, OFlags, ResolveFlags};
use rustix::process::{geteuid, getuid};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

const MAX_WRITE_BYTES: usize = 4096;
static NEXT_SCOPE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeOwnerError {
    Read(ScopeReadError),
    InvalidDelegation,
    UnexpectedParent,
    ScopeBusy,
    NameExhausted,
    CreationFailed,
    IdentityUnverified,
    LimitWrite(Field),
    RecoveryRequired,
    NotPrepared,
    CleanupUnverified,
}

impl From<ScopeReadError> for ScopeOwnerError {
    fn from(error: ScopeReadError) -> Self {
        Self::Read(error)
    }
}

fn current_nonroot_uid() -> Result<u32, ScopeOwnerError> {
    let uid = geteuid().as_raw();
    if uid == 0 || getuid().as_raw() != uid {
        return Err(ScopeOwnerError::InvalidDelegation);
    }
    Ok(uid)
}

fn verify_directory(file: &File, stamp: Stamp, uid: u32) -> Result<(), ScopeOwnerError> {
    require_cgroup2(file)?;
    stamp.verify(file)?;
    let meta = file.metadata().map_err(|_| ScopeOwnerError::IdentityUnverified)?;
    // Reject root, changed credentials, and group/other-writable delegation.
    // The external supervisor must still establish exclusive write authority.
    if current_nonroot_uid()? != uid || meta.uid() != uid
        || meta.mode() & 0o022 != 0 || meta.mode() & 0o200 == 0
    {
        return Err(ScopeOwnerError::InvalidDelegation);
    }
    Ok(())
}

fn required_controllers(value: &str) -> bool {
    let mut names = BTreeSet::new();
    for name in value.split_ascii_whitespace() {
        if names.len() >= 64 || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            || !names.insert(name)
        {
            return false;
        }
    }
    ["cpu", "cpuset", "memory", "pids"].into_iter().all(|name| names.contains(name))
}

fn descendant_counts(value: &str, expected: u64) -> Result<(), ScopeOwnerError> {
    let values = counters(Some(value), Field::CgroupStat).map_err(ScopeReadError::Limit)?;
    if counter(&values, "nr_descendants", Field::CgroupStat).map_err(ScopeReadError::Limit)? != expected
        || counter(&values, "nr_dying_descendants", Field::CgroupStat).map_err(ScopeReadError::Limit)? != 0
    {
        return Err(ScopeOwnerError::UnexpectedParent);
    }
    Ok(())
}

fn verify_parent(
    parent: &File,
    stamp: Stamp,
    uid: u32,
    expected_descendants: u64,
    require_controllers: bool,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), ScopeOwnerError> {
    check(deadline, cancel)?;
    verify_directory(parent, stamp, uid)?;
    let kind = read_fixed_field(parent, stamp, Field::CgroupType, "cgroup.type", deadline, cancel)?;
    if kind.trim_ascii() != "domain" {
        return Err(ScopeOwnerError::InvalidDelegation);
    }
    let stats = read_fixed_field(parent, stamp, Field::CgroupStat, "cgroup.stat", deadline, cancel)?;
    descendant_counts(&stats, expected_descendants)?;
    let procs = read_fixed_field(parent, stamp, Field::CgroupProcesses, "cgroup.procs", deadline, cancel)?;
    if procs.split_ascii_whitespace().next().is_some() {
        return Err(ScopeOwnerError::UnexpectedParent);
    }
    if require_controllers {
        let control = read_fixed_field(parent, stamp, Field::SubtreeControl, "cgroup.subtree_control", deadline, cancel)?;
        if !required_controllers(&control) {
            return Err(ScopeOwnerError::InvalidDelegation);
        }
    }
    let after = read_fixed_field(parent, stamp, Field::CgroupStat, "cgroup.stat", deadline, cancel)?;
    descendant_counts(&after, expected_descendants)?;
    verify_directory(parent, stamp, uid)?;
    check(deadline, cancel)?;
    Ok(())
}

fn next_name() -> Result<String, ScopeOwnerError> {
    let n = NEXT_SCOPE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .map_err(|_| ScopeOwnerError::NameExhausted)?;
    Ok(format!("autoference-owned-{}-{n}", std::process::id()))
}

fn open_child(parent: &File, name: &str) -> Result<File, ScopeOwnerError> {
    openat2(
        parent, name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
    ).map(File::from).map_err(|_| ScopeOwnerError::IdentityUnverified)
}

fn verify_empty_scope(
    reader: &CgroupReader, deadline: Instant, cancel: &AtomicBool,
) -> Result<(), ScopeOwnerError> {
    let scope = &reader.scope;
    let stamp = reader.stamp;
    let kind = read_fixed_field(scope, stamp, Field::CgroupType, "cgroup.type", deadline, cancel)?;
    if kind.trim_ascii() != "domain" {
        return Err(ScopeOwnerError::Read(ScopeReadError::UnsupportedScopeType));
    }
    read_leaf_membership(scope, stamp, None, deadline, cancel)?;
    let events = read_fixed_field(scope, stamp, Field::CgroupEvents, "cgroup.events", deadline, cancel)?;
    let values = counters(Some(&events), Field::CgroupEvents).map_err(ScopeReadError::Limit)?;
    let tasks = read_fixed_field(scope, stamp, Field::PidsCurrent, "pids.current", deadline, cancel)?;
    if counter(&values, "populated", Field::CgroupEvents).map_err(ScopeReadError::Limit)? != 0
        || counter(&values, "frozen", Field::CgroupEvents).map_err(ScopeReadError::Limit)? != 0
        || single(Some(&tasks), Field::PidsCurrent).map_err(ScopeReadError::Limit)? != 0
    {
        return Err(ScopeOwnerError::UnexpectedParent);
    }
    read_leaf_membership(scope, stamp, None, deadline, cancel)?;
    Ok(())
}

struct ControlWrite {
    field: Field,
    name: &'static str,
    value: String,
}

fn limit_plan(budget: &CgroupBudget) -> Result<[ControlWrite; 6], ScopeOwnerError> {
    let cpus = budget.allowed.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let writes = [
        ControlWrite { field: Field::ConfiguredCpus, name: "cpuset.cpus", value: format!("{cpus}\n") },
        ControlWrite { field: Field::CpuMax, name: "cpu.max", value: format!("{} {}\n", budget.cpu_quota_us, budget.cpu_period_us) },
        ControlWrite { field: Field::CpuBurst, name: "cpu.max.burst", value: "0\n".into() },
        ControlWrite { field: Field::MemoryMax, name: "memory.max", value: format!("{}\n", budget.memory_max_bytes) },
        ControlWrite { field: Field::MemorySwapMax, name: "memory.swap.max", value: "0\n".into() },
        ControlWrite { field: Field::PidsMax, name: "pids.max", value: format!("{}\n", budget.tasks_max) },
    ];
    for write in &writes {
        if write.value.len() > MAX_WRITE_BYTES {
            return Err(ScopeOwnerError::LimitWrite(write.field));
        }
    }
    Ok(writes)
}

fn write_control(scope: &File, stamp: Stamp, write: &ControlWrite, deadline: Instant, cancel: &AtomicBool) -> Result<(), ScopeOwnerError> {
    check(deadline, cancel)?;
    stamp.verify(scope)?;
    let error = ScopeOwnerError::LimitWrite(write.field);
    if write.value.is_empty() || write.value.len() > MAX_WRITE_BYTES {
        return Err(error);
    }
    let fd = openat2(
        scope, write.name,
        OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
    ).map_err(|_| error)?;
    let mut file = File::from(fd);
    let meta = file.metadata().map_err(|_| error)?;
    if !meta.is_file() || meta.dev() != stamp.dev {
        return Err(error);
    }
    // A cgroup write must be one complete finite value. Never retry a suffix
    // of a short write or create/truncate arbitrary filesystem objects.
    if file.write(write.value.as_bytes()).map_err(|_| error)? != write.value.len() {
        return Err(error);
    }
    stamp.verify(scope)?;
    check(deadline, cancel)?;
    Ok(())
}

struct OwnedLeaf {
    name: String,
    reader: CgroupReader,
    budget: CgroupBudget,
    prepared: bool,
}

enum State {
    Idle,
    Uncertain,
    Owned(OwnedLeaf),
    Removed,
}

/// One dedicated delegated parent, with at most one known child scope.
/// This is a trusted-native interface, not admission or local authorization.
/// No automatic cleanup on Drop: unverified ownership must not cause writes
/// or deletion. The independent supervisor must preserve recovery state.
pub struct DelegatedScope {
    parent: File,
    stamp: Stamp,
    uid: u32,
    state: State,
}

fn verify_binding(parent: &File, stamp: Stamp, uid: u32, leaf: &OwnedLeaf, require_controllers: bool, deadline: Instant, cancel: &AtomicBool) -> Result<(), ScopeOwnerError> {
    verify_parent(parent, stamp, uid, 1, require_controllers, deadline, cancel)?;
    let named = open_child(parent, &leaf.name)?;
    leaf.reader.stamp.verify(&named)?;
    verify_directory(&leaf.reader.scope, leaf.reader.stamp, uid)?;
    check(deadline, cancel)?;
    Ok(())
}

impl DelegatedScope {
    /// The caller is the independent local supervisor, with separately
    /// verified exclusive delegation and explicit local authorization.
    /// No path acquisition, parent controller enablement, or root operation.
    pub fn from_trusted_parent(parent: File, deadline: Instant, cancel: &AtomicBool) -> Result<Self, ScopeOwnerError> {
        require_cgroup2(&parent)?;
        let stamp = Stamp::capture(&parent)?;
        let uid = current_nonroot_uid()?;
        verify_parent(&parent, stamp, uid, 0, true, deadline, cancel)?;
        Ok(Self { parent, stamp, uid, state: State::Idle })
    }

    /// Create a new fixed-name child and configure only its finite limits.
    /// Any uncertain result blocks reuse. If a child descriptor was captured,
    /// it is retained even on a failed write; no process has been attached.
    pub fn prepare(&mut self, budget: CgroupBudget, deadline: Instant, cancel: &AtomicBool) -> Result<HardLimitReadback, ScopeOwnerError> {
        if !matches!(&self.state, State::Idle) {
            return Err(ScopeOwnerError::ScopeBusy);
        }
        let writes = limit_plan(&budget)?;
        verify_parent(&self.parent, self.stamp, self.uid, 0, true, deadline, cancel)?;
        let name = next_name()?;
        // Never reuse a pre-existing directory; failure after mkdir but
        // before retained identity is established requires separate recovery.
        self.state = State::Uncertain;
        mkdirat(&self.parent, name.as_str(), Mode::RUSR | Mode::WUSR | Mode::XUSR)
            .map_err(|_| ScopeOwnerError::CreationFailed)?;
        let file = open_child(&self.parent, &name)?;
        let reader = CgroupReader::from_trusted_scope(file)?;
        verify_directory(&reader.scope, reader.stamp, self.uid)?;
        self.state = State::Owned(OwnedLeaf { name, reader, budget, prepared: false });
        let State::Owned(leaf) = &mut self.state else { return Err(ScopeOwnerError::RecoveryRequired) };
        for write in &writes {
            verify_binding(&self.parent, self.stamp, self.uid, leaf, true, deadline, cancel)?;
            verify_empty_scope(&leaf.reader, deadline, cancel)?;
            write_control(&leaf.reader.scope, leaf.reader.stamp, write, deadline, cancel)?;
        }
        verify_binding(&self.parent, self.stamp, self.uid, leaf, true, deadline, cancel)?;
        let result = leaf.reader.observe_empty_leaf(&leaf.budget, deadline, cancel)?;
        verify_binding(&self.parent, self.stamp, self.uid, leaf, true, deadline, cancel)?;
        leaf.prepared = true;
        Ok(result)
    }

    /// No process is started by this module. A separately implemented
    /// race-free launcher must attach only a verified owned child.
    pub fn observe_running(&self, child: &mut Child, deadline: Instant, cancel: &AtomicBool) -> Result<HardLimitReadback, ScopeOwnerError> {
        let State::Owned(leaf) = &self.state else { return Err(ScopeOwnerError::NotPrepared) };
        if !leaf.prepared {
            return Err(ScopeOwnerError::NotPrepared);
        }
        verify_binding(&self.parent, self.stamp, self.uid, leaf, true, deadline, cancel)?;
        let result = leaf.reader.observe_owned_leaf(&leaf.budget, child, deadline, cancel)?;
        verify_binding(&self.parent, self.stamp, self.uid, leaf, true, deadline, cancel)?;
        Ok(result)
    }

    /// Remove only the exact known empty leaf under the retained dedicated
    /// parent. The supervisor must provide an independent bounded cleanup
    /// deadline/token, not reuse an expired or cancelled workload token.
    /// This does not signal processes or remove unknown/foreign children.
    /// The same-UID rename race is excluded by the required external
    /// exclusive-parent authority, not by these non-atomic observations.
    pub fn cleanup_empty(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), ScopeOwnerError> {
        match &self.state {
            State::Uncertain => return Err(ScopeOwnerError::RecoveryRequired),
            State::Owned(leaf) => {
                verify_binding(&self.parent, self.stamp, self.uid, leaf, false, deadline, cancel)?;
                verify_empty_scope(&leaf.reader, deadline, cancel)?;
                // Check the retained identity again just before unlinkat.
                verify_binding(&self.parent, self.stamp, self.uid, leaf, false, deadline, cancel)?;
                unlinkat(&self.parent, leaf.name.as_str(), AtFlags::REMOVEDIR)
                    .map_err(|_| ScopeOwnerError::CleanupUnverified)?;
                // A dying kernel cgroup may remain visible after unlink.
                // Never repeat removal by name; verify only the parent.
                self.state = State::Removed;
            }
            State::Idle | State::Removed => {}
        }
        verify_parent(&self.parent, self.stamp, self.uid, 0, false, deadline, cancel)?;
        self.state = State::Idle;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf, time::Duration};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("autoference-scope-owner-fixture-{}", next_name().unwrap()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn open(&self) -> File { File::open(&self.0).unwrap() }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    fn budget() -> CgroupBudget {
        CgroupBudget::new(1_048_576, 100_000, 100_000, 8, &[0, 2], &[1, 3]).unwrap()
    }
    fn deadline() -> Instant { Instant::now() + Duration::from_secs(5) }

    #[test]
    fn only_fixed_finite_controls_are_planned() {
        let plan = limit_plan(&budget()).unwrap();
        let pairs: Vec<_> = plan.iter().map(|w| (w.name, w.value.as_str())).collect();
        assert_eq!(pairs, [
            ("cpuset.cpus", "0,2\n"),
            ("cpu.max", "100000 100000\n"),
            ("cpu.max.burst", "0\n"),
            ("memory.max", "1048576\n"),
            ("memory.swap.max", "0\n"),
            ("pids.max", "8\n"),
        ]);
        let sparse: Vec<u32> = (0..4096).map(|i| 10_000 + i * 2).collect();
        let large = CgroupBudget::new(4096, 100_000, 100_000, 8, &sparse, &[1]).unwrap();
        assert!(matches!(limit_plan(&large), Err(ScopeOwnerError::LimitWrite(Field::ConfiguredCpus))));
    }

    #[test]
    fn missing_controllers_or_unexpected_descendants_refuse() {
        assert!(required_controllers("cpu cpuset io memory pids\n"));
        assert!(!required_controllers("cpu cpuset memory"));
        assert!(!required_controllers("cpu cpuset memory pids pids"));
        assert!(descendant_counts("nr_descendants 1\nnr_dying_descendants 0\n", 1).is_ok());
        assert!(descendant_counts("nr_descendants 1\nnr_dying_descendants 1\n", 1).is_err());
        assert!(descendant_counts("nr_descendants 0\n", 0).is_err());
    }

    #[test]
    fn ordinary_directory_is_not_delegation_and_fixed_writer_refuses_links() {
        let f = Fixture::new();
        let cancel = AtomicBool::new(false);
        assert!(matches!(DelegatedScope::from_trusted_parent(f.open(), deadline(), &cancel),
            Err(ScopeOwnerError::Read(ScopeReadError::NotCgroupV2))));
        let file = f.open();
        let stamp = Stamp::capture(&file).unwrap();
        let plan = limit_plan(&budget()).unwrap();
        let p = f.0.join("cpu.max");
        fs::write(&p, "000000 000000\n").unwrap();
        write_control(&file, stamp, &plan[1], deadline(), &cancel).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "100000 100000\n");
        fs::remove_file(&p).unwrap();
        fs::write(f.0.join("untouched"), "unchanged").unwrap();
        symlink("untouched", &p).unwrap();
        assert_eq!(write_control(&file, stamp, &plan[1], deadline(), &cancel),
            Err(ScopeOwnerError::LimitWrite(Field::CpuMax)));
        assert_eq!(fs::read_to_string(f.0.join("untouched")).unwrap(), "unchanged");
    }

    #[test]
    fn uncertain_creation_cannot_reuse_or_delete_a_name() {
        let f = Fixture::new();
        let parent = f.open();
        let stamp = Stamp::capture(&parent).unwrap();
        let mut owner = DelegatedScope { parent, stamp, uid: 1000, state: State::Uncertain };
        let cancel = AtomicBool::new(false);
        fs::create_dir(f.0.join("unverified")).unwrap();
        assert_eq!(owner.prepare(budget(), deadline(), &cancel), Err(ScopeOwnerError::ScopeBusy));
        assert_eq!(owner.cleanup_empty(deadline(), &cancel), Err(ScopeOwnerError::RecoveryRequired));
        assert!(f.0.join("unverified").is_dir());
    }
}
