//! R02.2 Linux-only, descriptor-confined observation of a trusted owned scope.
//! No scope discovery/creation, writable handles, PID control, or admission.
//! The caller must independently establish a freshly owned delegated cgroup,
//! its ancestry, membership and authority; cgroupfs type is not ownership.
use super::{CgroupBudget, CgroupReadback, Field, HardLimitReadback, LimitRefusal, Stage, MAX_FIELD_BYTES};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags};
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CGROUP2_MAGIC: u32 = 0x6367_7270;
const MAX_OBSERVATION_AGE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeError {
    NotCgroupV2,
    InvalidScope,
    ScopeChanged,
    Open(Field),
    InvalidFile(Field),
    Read(Field),
    Oversized(Field),
    Encoding(Field),
    Cancelled,
    Deadline,
    Limits(LimitRefusal),
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct DirectoryIdentity {
    device: u64,
    inode: u64,
    filesystem: u32,
}

fn directory_identity(directory: &File) -> Result<DirectoryIdentity, ScopeError> {
    let metadata = directory.metadata().map_err(|_| ScopeError::InvalidScope)?;
    if !metadata.is_dir() || metadata.nlink() == 0 || metadata.ino() == 0 {
        return Err(ScopeError::InvalidScope);
    }
    Ok(DirectoryIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
        filesystem: fstatfs(directory).map_err(|_| ScopeError::InvalidScope)?.f_type as u32,
    })
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), ScopeError> {
    if cancel.load(Ordering::Acquire) {
        return Err(ScopeError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ScopeError::Deadline);
    }
    Ok(())
}

fn file_name(field: Field) -> &'static str {
    match field {
        Field::CpuMax => "cpu.max",
        Field::CpuBurst => "cpu.max.burst",
        Field::EffectiveCpus => "cpuset.cpus.effective",
        Field::MemoryMax => "memory.max",
        Field::MemoryCurrent => "memory.current",
        Field::MemorySwapMax => "memory.swap.max",
        Field::MemorySwapCurrent => "memory.swap.current",
        Field::MemoryEvents => "memory.events",
        Field::PidsMax => "pids.max",
        Field::PidsCurrent => "pids.current",
        Field::PidsEvents => "pids.events",
        Field::CgroupEvents => "cgroup.events",
    }
}

/// Retains the exact directory descriptor supplied by a trusted owner.
/// No public path input, root selection, traversal, or fallback to reopen
/// via a pathname. This does not establish that the directory is an owned
/// delegated scope, as opposed to an ancestor or someone else's cgroup.
pub struct ScopeReader {
    directory: File,
    identity: DirectoryIdentity,
}

impl ScopeReader {
    pub fn from_trusted_owned_directory(directory: File) -> Result<Self, ScopeError> {
        let identity = directory_identity(&directory)?;
        if identity.filesystem != CGROUP2_MAGIC {
            return Err(ScopeError::NotCgroupV2);
        }
        Ok(Self { directory, identity })
    }

    fn recheck_scope(&self) -> Result<(), ScopeError> {
        if directory_identity(&self.directory).map_err(|_| ScopeError::ScopeChanged)? != self.identity {
            return Err(ScopeError::ScopeChanged);
        }
        Ok(())
    }

    fn read_field(&self, field: Field, deadline: Instant, cancel: &AtomicBool) -> Result<String, ScopeError> {
        check(deadline, cancel)?;
        self.recheck_scope()?;
        // A fixed single component, relative to the retained descriptor.
        // NONBLOCK avoids an unexpected FIFO blocking before type inspection.
        // No symlink, magic-link, mount traversal or path fallback.
        let fd = openat2(
            &self.directory, file_name(field),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS |
                ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
        ).map_err(|_| ScopeError::Open(field))?;
        let mut file = File::from(fd);
        let metadata = file.metadata().map_err(|_| ScopeError::InvalidFile(field))?;
        let filesystem = fstatfs(&file).map_err(|_| ScopeError::InvalidFile(field))?.f_type as u32;
        if !metadata.is_file() || metadata.dev() != self.identity.device
            || metadata.nlink() == 0 || filesystem != self.identity.filesystem
        {
            return Err(ScopeError::InvalidFile(field));
        }

        // cgroupfs pseudo-files can report a zero metadata length. Read
        // actual bytes to EOF with a strict cap; never trust st_size.
        let mut result = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            check(deadline, cancel)?;
            let remaining = (MAX_FIELD_BYTES + 1 - result.len()).min(chunk.len());
            match file.read(&mut chunk[..remaining]) {
                Ok(0) => break,
                Ok(n) => {
                    result.extend_from_slice(&chunk[..n]);
                    if result.len() > MAX_FIELD_BYTES {
                        return Err(ScopeError::Oversized(field));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(ScopeError::Read(field)),
            }
        }
        check(deadline, cancel)?;
        self.recheck_scope()?;
        String::from_utf8(result).map_err(|_| ScopeError::Encoding(field))
    }

    /// Check all required fixed fields using the existing pure comparator.
    /// The scope-state read is bracketed to detect observed changes, not
    /// atomicity or all races. Reads are cooperative with cancellation and
    /// deadline; a blocking kernel call can overrun them. An independent
    /// supervisor/containment deadline remains mandatory.
    pub fn verify(
        &self, budget: &CgroupBudget, stage: Stage, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<ObservedLimits, ScopeError> {
        let started_at = Instant::now();
        let ceiling = started_at.checked_add(MAX_OBSERVATION_AGE).ok_or(ScopeError::Deadline)?;
        let deadline = deadline.min(ceiling);
        self.recheck_scope()?;
        let scope_before = self.read_field(Field::CgroupEvents, deadline, cancel)?;
        let cpu_max = self.read_field(Field::CpuMax, deadline, cancel)?;
        let cpu_burst = self.read_field(Field::CpuBurst, deadline, cancel)?;
        let cpus = self.read_field(Field::EffectiveCpus, deadline, cancel)?;
        let memory_max = self.read_field(Field::MemoryMax, deadline, cancel)?;
        let memory_current = self.read_field(Field::MemoryCurrent, deadline, cancel)?;
        let swap_max = self.read_field(Field::MemorySwapMax, deadline, cancel)?;
        let swap_current = self.read_field(Field::MemorySwapCurrent, deadline, cancel)?;
        let pids_max = self.read_field(Field::PidsMax, deadline, cancel)?;
        let pids_current = self.read_field(Field::PidsCurrent, deadline, cancel)?;
        let memory_events = self.read_field(Field::MemoryEvents, deadline, cancel)?;
        let pids_events = self.read_field(Field::PidsEvents, deadline, cancel)?;
        let scope_after = self.read_field(Field::CgroupEvents, deadline, cancel)?;
        if scope_before != scope_after {
            return Err(ScopeError::ScopeChanged);
        }
        let input = CgroupReadback {
            cpu_max: Some(&cpu_max),
            cpu_max_burst: Some(&cpu_burst),
            cpuset_effective: Some(&cpus),
            memory_max: Some(&memory_max),
            memory_current: Some(&memory_current),
            memory_swap_max: Some(&swap_max),
            memory_swap_current: Some(&swap_current),
            memory_events: Some(&memory_events),
            pids_max: Some(&pids_max),
            pids_current: Some(&pids_current),
            pids_events: Some(&pids_events),
            cgroup_events: Some(&scope_after),
        };
        let readback = budget.compare(&input, stage).map_err(ScopeError::Limits)?;
        self.recheck_scope()?;
        check(deadline, cancel)?;
        Ok(ObservedLimits { started_at, completed_at: Instant::now(), readback })
    }
}

/// Transient readback evidence, never authority to launch or mutate. The
/// oldest field is no newer than the start of the observation. No raw fields,
/// paths, cgroup identifiers or process identifiers are exposed.
pub struct ObservedLimits {
    started_at: Instant,
    completed_at: Instant,
    readback: HardLimitReadback,
}

impl ObservedLimits {
    pub fn fresh(&self, now: Instant, max_age: Duration) -> Option<HardLimitReadback> {
        if max_age.is_zero() || max_age > MAX_OBSERVATION_AGE || now < self.completed_at {
            return None;
        }
        (now.checked_duration_since(self.started_at)? < max_age).then_some(self.readback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::{symlink, DirBuilderExt}, path::{Path, PathBuf},
        sync::atomic::AtomicU64, time::{SystemTime, UNIX_EPOCH}};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("autoference-cgroup-fixture-{}-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    fn populate(scope: &Path) {
        fs::DirBuilder::new().mode(0o700).create(scope).unwrap();
        for (field, bytes) in [
            (Field::CpuMax, "200000 100000\n"),
            (Field::CpuBurst, "0\n"),
            (Field::EffectiveCpus, "0-1\n"),
            (Field::MemoryMax, "1000000\n"),
            (Field::MemoryCurrent, "400000\n"),
            (Field::MemorySwapMax, "0\n"),
            (Field::MemorySwapCurrent, "0\n"),
            (Field::MemoryEvents, "low 0\nhigh 0\nmax 0\noom 0\noom_kill 0\n"),
            (Field::PidsMax, "512\n"),
            (Field::PidsCurrent, "2\n"),
            (Field::PidsEvents, "max 0\n"),
            (Field::CgroupEvents, "populated 1\nfrozen 0\n"),
        ] {
            fs::write(scope.join(file_name(field)), bytes).unwrap();
        }
    }

    // The test module alone can substitute a regular temporary filesystem.
    // The public production constructor always requires cgroup-v2 magic.
    fn fixture_reader(scope: &Path) -> ScopeReader {
        let directory = File::open(scope).unwrap();
        let identity = directory_identity(&directory).unwrap();
        ScopeReader { directory, identity }
    }

    fn budget() -> CgroupBudget {
        CgroupBudget::new(1_000_000, 200_000, 100_000, 512, &[0, 1], &[2, 3]).unwrap()
    }

    fn verify(reader: &ScopeReader) -> Result<ObservedLimits, ScopeError> {
        reader.verify(&budget(), Stage::Running, Instant::now() + Duration::from_secs(2), &AtomicBool::new(false))
    }

    #[test]
    fn public_constructor_refuses_non_cgroup_fixture_and_non_directory() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        assert!(matches!(ScopeReader::from_trusted_owned_directory(File::open(&scope).unwrap()),
            Err(ScopeError::NotCgroupV2)));
        assert!(matches!(ScopeReader::from_trusted_owned_directory(File::open(scope.join("memory.max")).unwrap()),
            Err(ScopeError::InvalidScope)));
    }

    #[test]
    fn exact_descriptor_readback_is_fresh_and_not_persistent() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        let reader = fixture_reader(&scope);
        let observed = verify(&reader).unwrap();
        let now = observed.completed_at;
        let result = observed.fresh(now, Duration::from_secs(2)).unwrap();
        assert_eq!(result.memory_max_bytes, 1_000_000);
        assert_eq!(result.memory_current_bytes, 400_000);
        assert_eq!(result.tasks_current, 2);
        assert_eq!(observed.fresh(observed.started_at + Duration::from_secs(2), Duration::from_secs(2)), None);
        assert_eq!(observed.fresh(now, Duration::ZERO), None);
        assert_eq!(observed.fresh(now, Duration::from_secs(6)), None);
    }

    #[test]
    fn renamed_scope_uses_retained_descriptor_not_replacement_path() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        let reader = fixture_reader(&scope);
        fs::rename(&scope, tmp.0.join("moved")).unwrap();
        populate(&scope);
        fs::write(scope.join("memory.max"), "max\n").unwrap();
        assert!(verify(&reader).is_ok());
        assert!(matches!(verify(&fixture_reader(&scope)), Err(ScopeError::Limits(_))));
    }

    #[test]
    fn refuses_missing_symlink_directory_and_oversized_fields() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        let reader = fixture_reader(&scope);
        let field = scope.join("memory.max");
        fs::remove_file(&field).unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Open(Field::MemoryMax))));
        fs::write(tmp.0.join("outside"), "1000000\n").unwrap();
        symlink(tmp.0.join("outside"), &field).unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Open(Field::MemoryMax))));
        fs::remove_file(&field).unwrap();
        fs::create_dir(&field).unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Open(Field::MemoryMax) | ScopeError::InvalidFile(Field::MemoryMax))));
        fs::remove_dir(&field).unwrap();
        fs::write(&field, vec![b'1'; MAX_FIELD_BYTES + 1]).unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Oversized(Field::MemoryMax))));
    }

    #[test]
    fn refuses_invalid_encoding_changed_limits_faults_and_removed_scope() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        let reader = fixture_reader(&scope);
        fs::write(scope.join("memory.max"), [0xff]).unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Encoding(Field::MemoryMax))));
        fs::write(scope.join("memory.max"), "1000001\n").unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Limits(LimitRefusal::Mismatch(Field::MemoryMax)))));
        fs::write(scope.join("memory.max"), "1000000\n").unwrap();
        fs::write(scope.join("memory.events"), "max 0\noom 0\noom_kill 1\n").unwrap();
        assert!(matches!(verify(&reader), Err(ScopeError::Limits(LimitRefusal::MemoryFault))));
        fs::remove_dir_all(&scope).unwrap();
        assert!(verify(&reader).is_err());
    }

    #[test]
    fn cancellation_and_expired_deadline_refuse_before_observation() {
        let tmp = Temp::new();
        let scope = tmp.0.join("scope");
        populate(&scope);
        let reader = fixture_reader(&scope);
        assert!(matches!(reader.verify(&budget(), Stage::Running, Instant::now() + Duration::from_secs(1), &AtomicBool::new(true)),
            Err(ScopeError::Cancelled)));
        assert!(matches!(reader.verify(&budget(), Stage::Running, Instant::now(), &AtomicBool::new(false)),
            Err(ScopeError::Deadline)));
    }
}
