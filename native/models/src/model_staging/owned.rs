//! Quarantine acquisition relative to a held private directory. No renderer path, network
//! or installation authority; only removing a saved copy deletes. A trusted native caller must supply a
//! dedicated app-owned directory and bind every write to the model journal.
use super::*;
#[cfg(unix)]
use rustix::fs::{flock, fstat, fsync, openat, statat, AtFlags, FileType, FlockOperation, Mode, OFlags, Stat};
#[cfg(unix)]
use rustix::process::geteuid;
#[cfg(unix)]
mod quota;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::PrivateQuarantine;
#[cfg(windows)]
use windows::{same_inode, size, Identity};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnershipError {
    UnsafeDirectory,
    UnsafeArtifact,
    LockUnavailable,
    Io,
    Staging(StageError),
}

impl From<StageError> for OwnershipError {
    fn from(error: StageError) -> Self { Self::Staging(error) }
}

#[cfg(unix)]
/// The directory must be a dedicated, native-app-owned quarantine, not a
/// user-selected model root or provider cache. Ownership/mode checks do not
/// authenticate the app's choice of directory or sandbox a malicious same-UID
/// process. Opening it creates, chmods or removes no directory.
pub struct PrivateQuarantine {
    directory: File,
}

#[cfg(unix)]
fn private_directory(file: &File) -> Result<Stat, OwnershipError> {
    let stat = fstat(file).map_err(|_| OwnershipError::Io)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != geteuid().as_raw()
        || stat.st_mode & 0o7777 != 0o700
    {
        return Err(OwnershipError::UnsafeDirectory);
    }
    Ok(stat)
}

#[cfg(unix)]
fn private_artifact(stat: &Stat, directory: &Stat, maximum: u64) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && stat.st_uid == geteuid().as_raw()
        && stat.st_mode & 0o7777 == 0o600
        && stat.st_nlink == 1
        && stat.st_dev == directory.st_dev
        && u64::try_from(stat.st_size).is_ok_and(|bytes| bytes <= maximum)
}

#[cfg(unix)]
type Identity = Stat;
#[cfg(unix)]
fn size(identity: &Identity) -> u64 { u64::try_from(identity.st_size).unwrap_or(u64::MAX) }
#[cfg(unix)]
fn same_inode(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

#[cfg(unix)]
fn open_child(root: &File, name: &str) -> Result<PrivateQuarantine, OwnershipError> {
    let fd = openat(root, name, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty()).map_err(|_| OwnershipError::UnsafeDirectory)?;
    let dir = PrivateQuarantine::from_directory(File::from(fd))?;
    if private_directory(&dir.directory)?.st_dev != private_directory(root)?.st_dev {
        return Err(OwnershipError::UnsafeDirectory);
    }
    Ok(dir)
}

/// Only the complete manifest digest and expected artifact digest determine
/// the local leaf name. Provider filenames never become filesystem paths.
fn leaf(ticket: &ArtifactTicket) -> String {
    format!("{}.{}.stage", ticket.plan_sha256(), ticket.spec().expected_sha256)
}

#[cfg(unix)]
impl PrivateQuarantine {
    pub fn from_directory(directory: File) -> Result<Self, OwnershipError> {
        private_directory(&directory)?;
        Ok(Self { directory })
    }

    fn validate(&self, name: &str, file: &File, maximum: u64) -> Result<(), OwnershipError> {
        let directory = private_directory(&self.directory)?;
        let handle = fstat(file).map_err(|_| OwnershipError::Io)?;
        let entry = statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| OwnershipError::UnsafeArtifact)?;
        if !private_artifact(&handle, &directory, maximum)
            || !private_artifact(&entry, &directory, maximum)
            || !same_inode(&handle, &entry)
        {
            return Err(OwnershipError::UnsafeArtifact);
        }
        Ok(())
    }

    /// Open one checked file under a nonblocking exclusive lock.
    fn open_locked(&self, name: &str, create: bool, maximum: u64) -> Result<File, OwnershipError> {
        let directory = private_directory(&self.directory)?;
        let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if !create {
            // Reject special files before opening; verify the opened inode
            // again after the lock. The private root is the trust boundary.
            let entry = statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|_| OwnershipError::UnsafeArtifact)?;
            if !private_artifact(&entry, &directory, maximum) {
                return Err(OwnershipError::UnsafeArtifact);
            }
        }
        let fd = if create {
            openat(&self.directory, name, flags | OFlags::CREATE | OFlags::EXCL,
                Mode::from_raw_mode(0o600))
        } else {
            openat(&self.directory, name, flags, Mode::empty())
        }.map_err(|_| OwnershipError::UnsafeArtifact)?;
        let file = File::from(fd);
        flock(&file, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| OwnershipError::LockUnavailable)?;
        Ok(file)
    }

    /// Reading takes the same lock here. The chosen file holds none.
    fn open_read(&self, name: &str, maximum: u64) -> Result<File, OwnershipError> {
        self.open_locked(name, false, maximum)
    }

    fn sync_names(&self) -> Result<(), OwnershipError> {
        fsync(&self.directory).map_err(|_| OwnershipError::Io)
    }

    fn check_capacity(&self, file: &File, remaining: u64, reserve: u64) -> Result<(), OwnershipError> {
        Ok(quota::check_capacity(file, remaining, reserve)?)
    }

    fn check_space(&self, remaining: u64, reserve: u64) -> Result<(), OwnershipError> {
        self.check_capacity(&self.directory, remaining, reserve)
    }

    /// The private file that a name leads to, if there is one.
    fn entry(&self, name: &str) -> Result<Option<Identity>, OwnershipError> {
        match statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if private_artifact(&stat, &private_directory(&self.directory)?, u64::MAX) => Ok(Some(stat)),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            _ => Err(OwnershipError::UnsafeArtifact),
        }
    }

    /// Anything with this name, also a folder.
    fn present(&self, name: &str) -> Result<bool, OwnershipError> {
        match statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(_) => Err(OwnershipError::Io),
        }
    }

    /// Create an empty private file unless the name exists already.
    fn create(&self, name: &str) -> Result<(), OwnershipError> {
        match openat(&self.directory, name, OFlags::RDWR | OFlags::CREATE | OFlags::EXCL
            | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::from_raw_mode(0o600)) {
            Ok(fd) => {
                let file = File::from(fd);
                self.validate(name, &file, u64::MAX)?;
                file.sync_all().map_err(|_| OwnershipError::Io)?;
                self.sync_names()
            }
            Err(rustix::io::Errno::EXIST) => Ok(()),
            Err(_) => Err(OwnershipError::Io),
        }
    }

    /// Open a private folder below this one, on the same volume.
    fn child(&self, name: &str) -> Result<Self, OwnershipError> { open_child(&self.directory, name) }

    fn create_child(&self, name: &str) -> Result<Self, OwnershipError> {
        rustix::fs::mkdirat(&self.directory, name, Mode::from_raw_mode(0o700)).map_err(|_| OwnershipError::Io)?;
        self.sync_names()?;
        self.child(name)
    }

    /// The name still leads to this folder.
    fn is_child(&self, name: &str, dir: &Self) -> Result<(), OwnershipError> {
        let current = self.child(name)?;
        if !same_inode(&private_directory(&current.directory)?, &private_directory(&dir.directory)?) {
            return Err(OwnershipError::UnsafeDirectory);
        }
        Ok(())
    }

    /// Also counts names that are not text.
    fn count(&self) -> Result<usize, OwnershipError> {
        let mut entries = rustix::fs::Dir::read_from(&self.directory).map_err(|_| OwnershipError::Io)?;
        let mut count = 0;
        while let Some(entry) = entries.read() {
            let entry = entry.map_err(|_| OwnershipError::Io)?;
            count += usize::from(!matches!(entry.file_name().to_bytes(), b"." | b".."));
        }
        Ok(count)
    }

    /// Visit every name here. A name that is not text is refused.
    fn each_name<E: From<OwnershipError>>(&self, mut visit: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
        let mut entries = rustix::fs::Dir::read_from(&self.directory).map_err(|_| OwnershipError::Io)?;
        while let Some(entry) = entries.read() {
            let entry = entry.map_err(|_| OwnershipError::Io)?;
            let name = entry.file_name().to_str().map_err(|_| OwnershipError::UnsafeArtifact)?;
            if !matches!(name, "." | "..") { visit(name)?; }
        }
        Ok(())
    }

    fn free_bytes(&self) -> Result<u64, OwnershipError> {
        let space = rustix::fs::fstatvfs(&self.directory).map_err(|_| StageError::StorageUnknown)?;
        Ok(space.f_bavail.checked_mul(space.f_frsize).ok_or(StageError::StorageUnknown)?)
    }

    /// Move a file or folder and never replace anything.
    fn move_new(&self, old: &str, to: &Self, new: &str) -> Result<(), OwnershipError> {
        rustix::fs::renameat_with(&self.directory, old, &to.directory, new, rustix::fs::RenameFlags::NOREPLACE)
            .map_err(|_| OwnershipError::Io)?;
        to.sync_names()?;
        self.sync_names()
    }

    /// Remove one private file. A link, a folder or a file with a second name stays.
    fn remove(&self, name: &str) -> Result<(), OwnershipError> {
        self.entry(name)?.ok_or(OwnershipError::UnsafeArtifact)?;
        rustix::fs::unlinkat(&self.directory, name, AtFlags::empty()).map_err(|_| OwnershipError::Io)
    }

    /// Remove this folder below the current one, only when it is empty.
    fn remove_child(&self, name: &str, dir: Self) -> Result<(), OwnershipError> {
        self.is_child(name, &dir)?;
        rustix::fs::unlinkat(&self.directory, name, AtFlags::REMOVEDIR).map_err(|_| OwnershipError::Io)?;
        self.sync_names()
    }

    /// The path still leads to the held folder.
    fn is_at(&self, path: &std::path::Path) -> bool {
        let Ok(current) = rustix::fs::open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW
            | OFlags::CLOEXEC, Mode::empty()) else { return false; };
        matches!((private_directory(&self.directory), private_directory(&File::from(current))),
            (Ok(held), Ok(current)) if same_inode(&held, &current))
    }

    /// Hold every name in the folder, shared or alone. A separate open file
    /// keeps a shared owner from converting or dropping another thread's lock.
    fn lock_names(&self, alone: bool) -> Result<File, OwnershipError> {
        let fd = openat(&self.directory, ".", OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC
            | OFlags::NOFOLLOW, Mode::empty()).map_err(|_| OwnershipError::UnsafeDirectory)?;
        let directory = Self::from_directory(File::from(fd))?.directory;
        flock(&directory, if alone { FlockOperation::NonBlockingLockExclusive } else { FlockOperation::NonBlockingLockShared })
            .map_err(|_| OwnershipError::LockUnavailable)?;
        Ok(directory)
    }

    fn observe(&self, _name: &str, file: &File) -> Result<Stat, OwnershipError> {
        fstat(file).map_err(|_| OwnershipError::Io)
    }

    /// The name still leads to the observed file.
    fn entry_is(&self, name: &str, initial: &Stat, maximum: u64) -> bool {
        let Ok(directory) = private_directory(&self.directory) else { return false; };
        let Ok(entry) = statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW) else { return false; };
        private_artifact(&entry, &directory, maximum) && same_inode(&entry, initial)
    }
}

impl PrivateQuarantine {
    /// Consume one freshly authorized artifact ticket and acquire a nonblocking
    /// exclusive OS lock before observing a resume prefix or writing bytes.
    /// Fresh uses create-new; resume never creates, truncates or follows links.
    /// Other app workers must use this same lock protocol.
    pub fn acquire(
        &self, ticket: ArtifactTicket, mode: StagingMode,
    ) -> Result<LockedStage<'_>, OwnershipError> {
        let create = matches!(&mode, StagingMode::Fresh);
        self.acquire_impl(ticket, mode, create)
    }

    fn acquire_impl(
        &self, ticket: ArtifactTicket, mode: StagingMode, create: bool,
    ) -> Result<LockedStage<'_>, OwnershipError> {
        let name = leaf(&ticket);
        self.lock_named(ticket, name, mode, create, false)
    }

    fn lock_named(
        &self, ticket: ArtifactTicket, name: String, mode: StagingMode, create: bool, only_read: bool,
    ) -> Result<LockedStage<'_>, OwnershipError> {
        if let StagingMode::Resume(checkpoint) = &mode {
            if checkpoint.plan_sha256 != ticket.plan_sha256()
                || checkpoint.repository != ticket.repository()
                || checkpoint.revision != ticket.revision()
                || &checkpoint.spec != ticket.spec()
                || checkpoint.offset == 0 || checkpoint.offset >= ticket.spec().bytes
                || !lower_hex(&checkpoint.prefix_sha256, 64)
            {
                return Err(StageError::ResumeMismatch.into());
            }
        }
        let file = if only_read { self.open_read(&name, ticket.spec().bytes)? }
            else { self.open_locked(&name, create, ticket.spec().bytes)? };
        self.validate(&name, &file, ticket.spec().bytes)?;
        if create {
            if file.metadata().map_err(|_| OwnershipError::Io)?.len() != 0 {
                return Err(OwnershipError::UnsafeArtifact);
            }
            file.sync_all().map_err(|_| OwnershipError::Io)?;
            self.sync_names()?;
        }
        Ok(LockedStage { root: self, name, ticket, file, mode })
    }
}

/// Non-cloneable staging handle. Drop closes the descriptor and releases its
/// lock. The verified-byte return value retains the same locked descriptor.
/// This is not a journal CAS lease and does not authorize an installation.
pub struct LockedStage<'a> {
    root: &'a PrivateQuarantine,
    name: String,
    ticket: ArtifactTicket,
    file: File,
    mode: StagingMode,
}

impl LockedStage<'_> {
    /// Observe the exact expected prefix while holding the exclusive lock.
    /// The caller must compare this result with its authenticated local journal
    /// and acquire its CAS generation before starting a transfer.
    pub fn observe_prefix(
        &mut self, deadline: Instant, cancel: &AtomicBool,
    ) -> Result<Option<ResumeCheckpoint>, OwnershipError> {
        check(deadline, cancel)?;
        self.root.validate(&self.name, &self.file, self.ticket.spec().bytes)?;
        let before = stamp(&self.file)?;
        match &self.mode {
            StagingMode::Fresh if before.bytes == 0 => Ok(None),
            StagingMode::Fresh => Err(StageError::InvalidStagingFile.into()),
            StagingMode::Resume(checkpoint) => {
                if before.bytes != checkpoint.offset {
                    return Err(StageError::ResumeMismatch.into());
                }
                let mut buffer = vec![0; CHUNK];
                let observed = digest_prefix(&mut self.file, checkpoint.offset, &mut buffer, deadline, cancel)?;
                if observed != checkpoint.prefix_sha256 || stamp(&self.file)? != before {
                    return Err(StageError::ResumeMismatch.into());
                }
                self.root.validate(&self.name, &self.file, self.ticket.spec().bytes)?;
                Ok(Some(checkpoint.clone()))
            }
        }
    }

    /// Only a reviewed native journal adapter may invoke this boundary, after
    /// obtaining its CAS generation under this same physical lock. Existing
    /// staging re-verifies the prefix, enforces byte bounds, and reads back the
    /// final digest. The callback must durably commit checkpoints; this method
    /// does not itself open SQLite or mark verified/installed.
    pub fn stage_with_checkpoints<R: Read, P: FnMut(u64,u64), C: FnMut(&ResumeCheckpoint)->bool>(
        self, source: &mut R, deadline: Instant, cancel: &AtomicBool,
        progress: P, persist: C,
    ) -> Result<StagedArtifact, OwnershipError> {
        self.stage_with_interval(source, deadline, cancel, progress, persist, CHECKPOINT_INTERVAL)
    }

    fn stage_with_interval<R: Read, P: FnMut(u64,u64), C: FnMut(&ResumeCheckpoint)->bool>(
        self, source: &mut R, deadline: Instant, cancel: &AtomicBool,
        progress: P, persist: C, interval: u64,
    ) -> Result<StagedArtifact, OwnershipError> {
        self.stage_with_writer(source,deadline,cancel,progress,persist,interval,
            &mut |file,bytes| file.write_all(bytes))
    }

    fn stage_with_writer<R: Read, P: FnMut(u64,u64), C: FnMut(&ResumeCheckpoint)->bool>(
        mut self, source: &mut R, deadline: Instant, cancel: &AtomicBool,
        mut progress: P, mut persist: C, interval: u64,
        write_chunk: &mut dyn FnMut(&mut File,&[u8])->std::io::Result<()>,
    ) -> Result<StagedArtifact, OwnershipError> {
        self.observe_prefix(deadline, cancel)?;
        let LockedStage { root, name, ticket, file, mode } = self;
        let expected = ticket.spec().bytes;
        let reserve=ticket.reserve_bytes();
        let initial = root.observe(&name, &file)?;
        let initial_bytes = file.metadata().map_err(|_| OwnershipError::Io)?.len();
        root.check_capacity(&file,expected.checked_sub(initial_bytes)
            .ok_or(OwnershipError::UnsafeArtifact)?,reserve)?;
        // The exact opened descriptor is still locked. Check current
        // directory entry and available capacity again before each write.
        // On refusal do not write this chunk; preceding durable checkpoints
        // remain authoritative and recovery can inspect any unfinished tail.
        let mut guarded_failure=None;
        let mut guarded_write=|file:&mut File,bytes:&[u8]| {
            let admitted=(|| {
                root.validate(&name,file,expected)?;
                let written=file.metadata().map_err(|_|OwnershipError::Io)?.len();
                let remaining=expected.checked_sub(written).ok_or(OwnershipError::UnsafeArtifact)?;
                if bytes.len() as u64>remaining {return Err(OwnershipError::UnsafeArtifact);}
                root.check_capacity(file,remaining,reserve)?;
                Ok::<(),OwnershipError>(())
            })();
            if let Err(e)=admitted {
                guarded_failure=Some(e);
                return Err(std::io::Error::other("artifact storage admission refused"));
            }
            write_chunk(file,bytes)
        };
        let mut callback = |checkpoint: &ResumeCheckpoint| {
                root.entry_is(&name, &initial, expected) && persist(checkpoint)
        };
        let result=stage_internal_with_writer(ticket, file, source, mode, deadline, cancel,
            &mut progress, Some(&mut callback), interval, &mut guarded_write);
        if let Some(error)=guarded_failure {return Err(error);}
        let staged=result?;
        root.validate(&name, &staged.file, expected)?;
        root.check_capacity(&staged.file,0,reserve)?;
        Ok(staged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Cursor, path::PathBuf};
    #[cfg(unix)]
    use std::os::unix::fs::{symlink, DirBuilderExt, PermissionsExt};
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    // On Unix, fork-based subprocess startup can temporarily inherit another
    // test's open flock descriptor before exec closes its CLOEXEC handles.
    // Serialize only these lock-bearing fixture lifetimes, not production
    // operations or the parent/child contention exercised by the tests.
    static FIXTURE_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    pub(super) fn serial_fixture() -> std::sync::MutexGuard<'static, ()> {
        FIXTURE_SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) struct Fixture { pub(super) parent: PathBuf, pub(super) root: PathBuf }
    impl Fixture {
        pub(super) fn new() -> Self {
            let parent = std::env::temp_dir().join(format!("autoference-owned-stage-{}-{}-{}",
                std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            #[cfg(windows)]
            let (parent, root) = {
                autoference_windows_fs::create_private_folder(&parent).unwrap();
                let parent = fs::canonicalize(parent).unwrap();
                let root = parent.join(autoference_windows_fs::QUARANTINE_DIRECTORY);
                drop(PrivateQuarantine::provision(&parent).unwrap());
                (parent, root)
            };
            #[cfg(unix)]
            fs::DirBuilder::new().mode(0o700).create(&parent).unwrap();
            #[cfg(unix)]
            let root = parent.join("quarantine");
            #[cfg(unix)]
            fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
            Self { parent, root }
        }
        fn quarantine(&self) -> PrivateQuarantine {
            #[cfg(windows)]
            return PrivateQuarantine::provision(&self.parent).unwrap();
            #[cfg(unix)]
            PrivateQuarantine::from_directory(File::open(&self.root).unwrap()).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.parent); }
    }

    #[cfg(unix)]
    pub(super) fn link(target: &std::path::Path, path: &std::path::Path) { symlink(target, path).unwrap(); }
    #[cfg(unix)]
    pub(super) fn unlink(path: &std::path::Path) { fs::remove_file(path).unwrap(); }
    #[cfg(unix)]
    pub(super) fn folder(path: &std::path::Path) { fs::DirBuilder::new().mode(0o700).create(path).unwrap(); }

    #[cfg(windows)]
    pub(super) fn link(target: &std::path::Path, path: &std::path::Path) {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        if target.is_dir() { symlink_dir(target, path) } else { symlink_file(target, path) }.unwrap();
    }
    #[cfg(windows)]
    pub(super) fn unlink(path: &std::path::Path) { fs::remove_file(path).or_else(|_| fs::remove_dir(path)).unwrap(); }
    #[cfg(windows)]
    pub(super) fn folder(path: &std::path::Path) { autoference_windows_fs::create_private_folder(path).unwrap(); }

    pub(super) fn sha(bytes: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(bytes);
        digest_hex(hash)
    }
    pub(super) fn ticket() -> ArtifactTicket {
        PinnedModelManifest::new("example/fixture".into(), "a".repeat(40),
            vec![ArtifactSpec { filename: "fixture.gguf".into(), bytes: 6, expected_sha256: sha(b"abcdef") }])
            .unwrap().authorize(true, StorageBudget {
                free_bytes: Some(100), reserve_bytes: 0, authorized_additional_bytes: 100,
            }).unwrap().into_tickets().pop().unwrap()
    }
    fn checkpoint(bytes: &[u8]) -> ResumeCheckpoint {
        let t = ticket();
        ResumeCheckpoint {
            plan_sha256: t.plan_sha256().into(), repository: t.repository().into(),
            revision: t.revision().into(), spec: t.spec().clone(),
            offset: bytes.len() as u64, prefix_sha256: sha(bytes),
        }
    }
    pub(super) fn deadline() -> Instant { Instant::now() + Duration::from_secs(60) }

    #[test]
    fn exclusive_lock_precedes_resume_and_remains_with_verified_handle() {
        let _serial = serial_fixture();
        let fixture = Fixture::new();
        let root = fixture.quarantine();
        let mut first = root.acquire(ticket(), StagingMode::Fresh).unwrap();
        first.file.write_all(b"abc").unwrap();
        first.file.sync_all().unwrap();
        let cp = checkpoint(b"abc");
        assert!(matches!(root.acquire(ticket(), StagingMode::Resume(cp.clone())),
            Err(OwnershipError::LockUnavailable)));
        drop(first);
        // Parallel subprocess fixtures can briefly retain an inherited
        // open descriptor until exec closes CLOEXEC handles. Production
        // acquisition must remain nonblocking and fail closed. Only this
        // post-release test retries LockUnavailable, with a hard bound;
        // every other error and persistent lock retention still fail.
        let until = Instant::now() + Duration::from_secs(2);
        let mut next = loop {
            match root.acquire(ticket(), StagingMode::Resume(cp.clone())) {
                Ok(stage) => break stage,
                Err(OwnershipError::LockUnavailable) if Instant::now() < until =>
                    std::thread::sleep(Duration::from_millis(10)),
                Err(error) => panic!("released stage did not reacquire: {error:?}"),
            }
        };
        let cancel = AtomicBool::new(false);
        assert_eq!(next.observe_prefix(deadline(), &cancel).unwrap(), Some(cp.clone()));
        let staged = next.stage_with_checkpoints(&mut Cursor::new(b"def"), deadline(), &cancel,
            |_,_| {}, |_| false).unwrap();
        assert_eq!(staged.spec().expected_sha256, sha(b"abcdef"));
        assert!(matches!(root.acquire(ticket(), StagingMode::Resume(cp)),
            Err(OwnershipError::LockUnavailable)));
        drop(staged);
        assert_eq!(fs::read(fixture.root.join(leaf(&ticket()))).unwrap(), b"abcdef");
    }

    #[test]
    fn a_swapped_or_linked_folder_is_noticed() {
        let _serial = serial_fixture();
        let fixture = Fixture::new();
        let root = fixture.quarantine();
        assert!(root.is_at(&fixture.root) && !root.is_at(&fixture.parent));
        let held = root.create_child("held").unwrap();
        folder(&fixture.root.join("other"));
        root.is_child("held", &held).unwrap();
        assert!(root.is_child("other", &held).is_err());
        link(&fixture.root.join("other"), &fixture.root.join("linked"));
        assert!(root.child("linked").is_err());
        let away = fixture.root.join("away");
        #[cfg(unix)]
        {
            let part = fixture.root.join("part");
            fs::write(&part, b"abc").unwrap();
            fs::set_permissions(&part, fs::Permissions::from_mode(0o600)).unwrap();
            let seen = fstat(&File::open(&part).unwrap()).unwrap();
            assert!(root.entry_is("part", &seen, 3));
            fs::rename(&part, fixture.root.join("old")).unwrap();
            fs::copy(fixture.root.join("old"), &part).unwrap();
            assert!(!root.entry_is("part", &seen, 3));
            fs::rename(fixture.root.join("held"), &away).unwrap();
            folder(&fixture.root.join("held"));
            assert!(root.is_child("held", &held).is_err());
        }
        // Windows does not move a folder that is held.
        #[cfg(windows)]
        assert!(fs::rename(fixture.root.join("held"), &away).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn fresh_does_not_replace_and_resume_does_not_follow_links() {
        let _serial = serial_fixture();
        let fixture = Fixture::new();
        let root = fixture.quarantine();
        let external = fixture.parent.join("external");
        fs::write(&external, b"abc").unwrap();
        fs::set_permissions(&external, fs::Permissions::from_mode(0o600)).unwrap();
        let path = fixture.root.join(leaf(&ticket()));
        symlink(&external, &path).unwrap();
        assert!(root.acquire(ticket(), StagingMode::Fresh).is_err());
        assert!(root.acquire(ticket(), StagingMode::Resume(checkpoint(b"abc"))).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&external, &path).unwrap();
        assert!(root.acquire(ticket(), StagingMode::Resume(checkpoint(b"abc"))).is_err());
        assert_eq!(fs::read(&external).unwrap(), b"abc");
    }

    #[test]
    fn mismatched_or_unjournaled_prefix_is_never_truncated() {
        let _serial = serial_fixture();
        let fixture = Fixture::new();
        let root = fixture.quarantine();
        let mut first = root.acquire(ticket(), StagingMode::Fresh).unwrap();
        first.file.write_all(b"abcx").unwrap();
        first.file.sync_all().unwrap();
        drop(first);
        let cancel = AtomicBool::new(false);
        for cp in [checkpoint(b"abc"), checkpoint(b"abcy")] {
            let mut stage = root.acquire(ticket(), StagingMode::Resume(cp)).unwrap();
            assert_eq!(stage.observe_prefix(deadline(), &cancel),
                Err(OwnershipError::Staging(StageError::ResumeMismatch)));
        }
        assert_eq!(fs::read(fixture.root.join(leaf(&ticket()))).unwrap(), b"abcx");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_nonprivate_directory_and_nonprivate_file() {
        let _serial = serial_fixture();
        let fixture = Fixture::new();
        fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(PrivateQuarantine::from_directory(File::open(&fixture.root).unwrap()),
            Err(OwnershipError::UnsafeDirectory)));
        fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o700)).unwrap();
        let root = fixture.quarantine();
        let path = fixture.root.join(leaf(&ticket()));
        fs::write(&path, b"abc").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(root.acquire(ticket(), StagingMode::Resume(checkpoint(b"abc"))).is_err());
    }
}

pub mod journaled;
