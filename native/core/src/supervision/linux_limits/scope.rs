//! R02.2: bounded read-only cgroup-v2 observation from an existing scope fd.
//! The caller must be the trusted independent native scope owner. This module
//! cannot create a cgroup, prove exclusive membership, admit or start work,
//! set limits, signal a process, or grant any OS policy authority.
/// Prepare and remove only a newly created empty delegated leaf.
pub mod prepare;

use super::{CgroupBudget, CgroupReadback, Field, HardLimitReadback, LimitRefusal, Stage, MAX_FIELD_BYTES};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

// Linux UAPI include/uapi/linux/magic.h, CGROUP2_SUPER_MAGIC.
const CGROUP2_MAGIC: u32 = 0x6367_7270;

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
    check(deadline, cancel)?;
    let (field, name) = FIELDS[index];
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

struct Snapshot {
    values: [String; FIELDS.len()],
}

impl Snapshot {
    fn readback(&self) -> CgroupReadback<'_> {
        let v = &self.values;
        CgroupReadback {
            cpu_max: Some(&v[2]),
            cpu_max_burst: Some(&v[3]),
            cpuset_effective: Some(&v[4]),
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
        &self, scope: &File, stamp: Stamp, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<(), ScopeReadError> {
        // Re-read configured limits, scope state and cumulative fault
        // counters around the dynamic current values. A difference abstains.
        // This is NOT an atomic kernel snapshot or proof against ABA changes.
        for (index, &(field, _)) in FIELDS[..10].iter().enumerate() {
            if read_field(scope, stamp, index, deadline, cancel)? != self.values[index] {
                return Err(ScopeReadError::Changed(field));
            }
        }
        stamp.verify(scope)?;
        check(deadline, cancel)
    }
}

fn read_snapshot(
    scope: &File,
    stamp: Stamp,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Snapshot, ScopeReadError> {
    stamp.verify(scope)?;
    let mut values: [String; FIELDS.len()] = std::array::from_fn(|_| String::new());
    for (index, value) in values.iter_mut().enumerate() {
        *value = read_field(scope, stamp, index, deadline, cancel)?;
    }
    // Initial reference supports domain cgroups only, never threaded or
    // invalid-domain scopes.
    if values[0].trim_ascii() != "domain" {
        return Err(ScopeReadError::UnsupportedScopeType);
    }
    let snapshot = Snapshot { values };
    snapshot.verify_stable(scope, stamp, deadline, cancel)?;
    Ok(snapshot)
}

/// A read-only adapter for an already acquired cgroup-v2 directory handle.
/// The caller must establish that it is the exact newly owned delegated scope,
/// not a root, shared, foreign or user-selected group. The adapter verifies
/// filesystem kind and retained identity, not exclusive ownership, delegation,
/// ancestry, workload membership, controller enforcement or actual cleanup.
pub struct CgroupReader {
    scope: File,
    stamp: Stamp,
}

impl CgroupReader {
    pub fn from_trusted_scope(scope: File) -> Result<Self, ScopeReadError> {
        let stamp = Stamp::capture(&scope)?;
        require_cgroup2(&scope)?;
        Ok(Self { scope, stamp })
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
        let snapshot = read_snapshot(&self.scope, self.stamp, deadline, cancel)?;
        let result = budget.compare(&snapshot.readback(), stage).map_err(ScopeReadError::Limit)?;
        self.stamp.verify(&self.scope)?;
        require_cgroup2(&self.scope)?;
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
        let snapshot = read_snapshot(&file, stamp, deadline(), &AtomicBool::new(false)).unwrap();
        let result = budget().compare(&snapshot.readback(), Stage::Running).unwrap();
        assert_eq!(result.memory_current_bytes, 400_000);
        assert_eq!(result.tasks_current, 2);
        // Never consider regular fixture files real kernel evidence.
        assert_eq!(require_cgroup2(&file), Err(ScopeReadError::NotCgroupV2));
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
        let snapshot = read_snapshot(&file, stamp, deadline(), &AtomicBool::new(false)).unwrap();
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
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CpuMax))));
        symlink(FIELDS[3].1, &path).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::Unavailable(Field::CpuMax))));
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::InvalidFile(Field::CpuMax))));
        fs::remove_dir(&path).unwrap();
        fixture.write(2, vec![b'1'; MAX_FIELD_BYTES + 1]);
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::Oversized(Field::CpuMax))));
        fixture.write(2, b"1000\0");
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::InvalidText(Field::CpuMax))));
    }

    #[test]
    fn unstable_limits_fault_counters_and_scope_types_refuse() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        let cancel = AtomicBool::new(false);
        let snapshot = read_snapshot(&file, stamp, deadline(), &cancel).unwrap();
        fixture.write(5, "2000000\n");
        assert_eq!(snapshot.verify_stable(&file, stamp, deadline(), &cancel), Err(ScopeReadError::Changed(Field::MemoryMax)));
        fixture.write(5, CONTENTS[5]);
        fixture.write(8, "max 1\noom 0\noom_kill 0\n");
        assert_eq!(snapshot.verify_stable(&file, stamp, deadline(), &cancel), Err(ScopeReadError::Changed(Field::MemoryEvents)));
        for kind in ["threaded", "domain threaded", "domain invalid"] {
            fixture.write(0, kind);
            assert!(matches!(read_snapshot(&file, stamp, deadline(), &cancel), Err(ScopeReadError::UnsupportedScopeType)));
        }
    }

    #[test]
    fn cancelled_expired_or_removed_scope_refuses() {
        let fixture = Fixture::new();
        let file = fixture.open();
        let stamp = Stamp::capture(&file).unwrap();
        assert!(matches!(read_snapshot(&file, stamp, deadline(), &AtomicBool::new(true)), Err(ScopeReadError::Cancelled)));
        assert!(matches!(read_snapshot(&file, stamp, Instant::now(), &AtomicBool::new(false)), Err(ScopeReadError::Deadline)));
        fs::remove_dir_all(&fixture.0).unwrap();
        assert!(read_snapshot(&file, stamp, deadline(), &AtomicBool::new(false)).is_err());
    }
}
