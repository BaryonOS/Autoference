//! The same quarantine on Windows. Exclusive sharing takes the place of the
//! advisory Unix lock: while a stage is held, nobody else can open its content.
use super::{File, OwnershipError};
use crate::model_staging::windows_probe::{open_existing, open_shared, open_to_read, open_directory, ProbeError, WindowsQuarantineProbe, READ_CONTROL};
use autoference_windows_fs::{create_private_file, create_private_folder, private_volume_capacity, program::RemovalTarget};
pub(super) use autoference_windows_fs::PrivateIdentity as Identity;
use crate::model_staging::StageError;
use std::path::Path;

impl From<ProbeError> for OwnershipError {
    fn from(error: ProbeError) -> Self {
        match error {
            ProbeError::UnsafeDirectory | ProbeError::UnsupportedPath => Self::UnsafeDirectory,
            ProbeError::Busy => Self::LockUnavailable,
            ProbeError::Unavailable => Self::Io,
            _ => Self::UnsafeArtifact,
        }
    }
}

const NAMES: &str = "model-names.lock";

pub(super) fn size(identity: &Identity) -> u64 { identity.bytes() }

pub(super) fn same_inode(a: &Identity, b: &Identity) -> bool { a.same_object(b) }

/// The fixed private folder below the app's own data folder. The held handles
/// keep every folder above it from being renamed or removed.
pub struct PrivateQuarantine {
    probe: WindowsQuarantineProbe,
    root: File,
}

impl PrivateQuarantine {
    pub fn provision(trusted_app_data: &Path) -> Result<Self, OwnershipError> {
        let probe = WindowsQuarantineProbe::provision(trusted_app_data)?;
        let root = open_directory(probe.path(), READ_CONTROL)?;
        probe.private_chain(&root)?;
        Ok(Self { probe, root })
    }

    pub(super) fn validate(&self, name: &str, file: &File, maximum: u64) -> Result<(), OwnershipError> {
        self.probe.validate_private_stage(&self.root, file, name, maximum)?;
        Ok(())
    }

    /// Open one checked file that nobody else can open meanwhile.
    pub(super) fn open_locked(&self, name: &str, create: bool, _maximum: u64) -> Result<File, OwnershipError> {
        let chain = self.probe.private_chain(&self.root)?;
        if create {
            create_private_file(&chain, &self.root, name).map_err(|_| OwnershipError::UnsafeArtifact)
        } else {
            Ok(open_existing(&self.probe.path().join(name))?)
        }
    }

    /// Open one checked file only to read it. Others may read it too, such as the
    /// file the person chose, but nobody can open it to write, or move or
    /// remove it. A file that was mapped for writing earlier is not noticed.
    pub(super) fn open_read(&self, name: &str, _maximum: u64) -> Result<File, OwnershipError> {
        self.probe.private_chain(&self.root)?;
        Ok(open_to_read(&self.probe.path().join(name))?)
    }

    /// NTFS logs a new name itself. If it is lost all the same, resuming finds
    /// no file and refuses, so nothing is taken for complete.
    pub(super) fn sync_names(&self) -> Result<(), OwnershipError> { Ok(()) }

    pub(super) fn check_capacity(&self, _file: &File, remaining: u64, reserve: u64) -> Result<(), OwnershipError> {
        let chain = self.probe.private_chain(&self.root)?;
        let capacity = private_volume_capacity(&chain, &self.root).map_err(|_| StageError::StorageUnknown)?;
        if capacity.covers(remaining, reserve) { Ok(()) } else { Err(StageError::InsufficientStorage.into()) }
    }

    pub(super) fn check_space(&self, remaining: u64, reserve: u64) -> Result<(), OwnershipError> {
        self.check_capacity(&self.root, remaining, reserve)
    }

    pub(super) fn path(&self) -> &Path { self.probe.path() }

    /// The private file that a name leads to, if there is one.
    pub(super) fn entry(&self, name: &str) -> Result<Option<Identity>, OwnershipError> {
        match self.probe.observe_entry(&self.root, name) {
            Ok(entry) => Ok(Some(entry)),
            Err(ProbeError::Missing) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Anything with this name, also a folder.
    pub(super) fn present(&self, name: &str) -> Result<bool, OwnershipError> {
        match std::fs::symlink_metadata(self.path().join(name)) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(OwnershipError::Io),
        }
    }

    /// Create an empty private file unless the name exists already.
    pub(super) fn create(&self, name: &str) -> Result<(), OwnershipError> {
        if self.present(name)? { return Ok(()); }
        match self.open_locked(name, true, 0) {
            Ok(file) => file.sync_all().map_err(|_| OwnershipError::Io),
            // Someone else was first; the caller checks what is there now.
            Err(_) if self.present(name)? => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Open a private folder below this one. While it is open nobody can move it.
    pub(super) fn child(&self, name: &str) -> Result<Self, OwnershipError> {
        Self::open(&self.path().join(name))
    }

    /// Open a private folder that exists already and make nothing.
    pub(super) fn open(path: &Path) -> Result<Self, OwnershipError> {
        let probe = WindowsQuarantineProbe::from_trusted_directory(path)?;
        let root = open_directory(probe.path(), READ_CONTROL)?;
        probe.private_chain(&root)?;
        Ok(Self { probe, root })
    }

    pub(super) fn create_child(&self, name: &str) -> Result<Self, OwnershipError> {
        create_private_folder(&self.path().join(name)).map_err(|_| OwnershipError::Io)?;
        self.child(name)
    }

    /// The name still leads to this folder.
    pub(super) fn is_child(&self, name: &str, dir: &Self) -> Result<(), OwnershipError> {
        if dir.is_at(&self.path().join(name)) { Ok(()) } else { Err(OwnershipError::UnsafeDirectory) }
    }

    /// Also counts names that are not text.
    pub(super) fn count(&self) -> Result<usize, OwnershipError> {
        let mut count = 0;
        for entry in std::fs::read_dir(self.path()).map_err(|_| OwnershipError::Io)? {
            entry.map_err(|_| OwnershipError::Io)?;
            count += 1;
        }
        Ok(count)
    }

    /// Visit every name here. A name that is not text is refused.
    pub(super) fn each_name<E: From<OwnershipError>>(&self, mut visit: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
        for entry in std::fs::read_dir(self.path()).map_err(|_| OwnershipError::Io)? {
            let name = entry.map_err(|_| OwnershipError::Io)?.file_name();
            visit(name.to_str().ok_or(OwnershipError::UnsafeArtifact)?)?;
        }
        Ok(())
    }

    pub(super) fn free_bytes(&self) -> Result<u64, OwnershipError> {
        let chain = self.probe.private_chain(&self.root)?;
        Ok(private_volume_capacity(&chain, &self.root).map_err(|_| StageError::StorageUnknown)?.available_bytes())
    }

    /// Move a closed file or folder and never replace anything.
    pub(super) fn move_new(&self, old: &str, to: &Self, new: &str) -> Result<(), OwnershipError> {
        autoference_windows_fs::moves::move_new(&self.path().join(old), &to.path().join(new)).map_err(|_| OwnershipError::Io)
    }

    /// Remove one private file that nobody else has open. A link, a folder or a
    /// file with a second name stays.
    pub(super) fn remove(&self, name: &str) -> Result<(), OwnershipError> {
        let file = self.open_locked(name, false, u64::MAX)?;
        self.validate(name, &file, u64::MAX)?;
        self.discard(name, file)
    }

    /// Remove this folder below the current one, only when it is empty.
    pub(super) fn remove_child(&self, name: &str, dir: Self) -> Result<(), OwnershipError> {
        self.is_child(name, &dir)?;
        let Self { probe, root } = dir;
        drop(probe);
        self.discard(name, root)
    }

    /// The held handle refuses a deletion, so it closes once its identity is kept.
    fn discard(&self, name: &str, held: File) -> Result<(), OwnershipError> {
        let path = self.path().join(name);
        let target = RemovalTarget::capture(&held, &path).map_err(|_| OwnershipError::Io)?;
        drop(held);
        target.discard(&path).map_err(|_| OwnershipError::Io)
    }

    /// The held handles keep the path leading to this folder.
    pub(super) fn is_at(&self, path: &Path) -> bool {
        path == self.path() && self.probe.private_chain(&self.root).is_ok()
    }

    /// Hold every name in the folder, shared or alone. Windows cannot lock a
    /// folder, so an empty private file beside the journal carries the lock.
    pub(super) fn lock_names(&self, alone: bool) -> Result<File, OwnershipError> { self.lock(NAMES, alone) }

    /// Let one program at a time save or check a whole model.
    pub(super) fn lock_store(&self) -> Result<File, OwnershipError> { self.lock("model-copy.lock", true) }

    fn lock(&self, name: &str, alone: bool) -> Result<File, OwnershipError> {
        self.create(name)?;
        let file = open_shared(&self.path().join(name))?;
        self.validate(name, &file, 0)?;
        if alone { file.try_lock() } else { file.try_lock_shared() }.map_err(|_| OwnershipError::LockUnavailable)?;
        Ok(file)
    }

    pub(super) fn observe(&self, name: &str, file: &File) -> Result<Identity, OwnershipError> {
        Ok(self.probe.validate_private_stage(&self.root, file, name, u64::MAX)?)
    }

    /// The name still leads to the observed file.
    pub(super) fn entry_is(&self, name: &str, initial: &Identity, maximum: u64) -> bool {
        self.probe.observe_entry(&self.root, name)
            .is_ok_and(|entry| entry.same_object(initial) && entry.bytes() <= maximum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_staging::windows_probe::tests::{private_fixture_acl, Fixture};
    use crate::model_staging::{digest_hex, ArtifactSpec, ArtifactTicket, PinnedModelManifest, ResumeCheckpoint, StagingMode, StorageBudget};
    use sha2::{Digest, Sha256};
    use std::{fs, io::{Cursor, Read, Write}, sync::atomic::AtomicBool, time::{Duration, Instant}};

    fn sha(bytes: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(bytes);
        digest_hex(hash)
    }

    fn ticket() -> ArtifactTicket {
        PinnedModelManifest::new("example/fixture".into(), "a".repeat(40),
            vec![ArtifactSpec { filename: "fixture.gguf".into(), bytes: 6, expected_sha256: sha(b"abcdef") }])
            .unwrap().authorize(true, StorageBudget {
                free_bytes: Some(100), reserve_bytes: 0, authorized_additional_bytes: 100,
            }).unwrap().into_tickets().pop().unwrap()
    }

    fn resume(bytes: &[u8]) -> StagingMode {
        let ticket = ticket();
        StagingMode::Resume(ResumeCheckpoint { plan_sha256: ticket.plan_sha256().into(), repository: ticket.repository().into(),
            revision: ticket.revision().into(), spec: ticket.spec().clone(), offset: bytes.len() as u64, prefix_sha256: sha(bytes) })
    }

    #[test]
    fn a_stage_is_written_held_resumed_and_verified() {
        let fixture = Fixture::new();
        private_fixture_acl(&fixture.0);
        let root = PrivateQuarantine::provision(&fixture.0).unwrap();
        let path = root.probe.path().join(super::super::leaf(&ticket()));
        let (deadline, cancel) = (Instant::now() + Duration::from_secs(60), AtomicBool::new(false));

        let mut first = root.acquire(ticket(), StagingMode::Fresh).unwrap();
        first.file.write_all(b"abc").unwrap();
        first.file.sync_all().unwrap();
        assert!(matches!(root.acquire(ticket(), resume(b"abc")), Err(OwnershipError::LockUnavailable)));
        assert!(fs::read(&path).is_err() && fs::remove_file(&path).is_err());
        drop(first);

        assert!(root.acquire(ticket(), StagingMode::Fresh).is_err(), "replaced an existing stage");
        let mut wrong = root.acquire(ticket(), resume(b"abd")).unwrap();
        assert!(wrong.observe_prefix(deadline, &cancel).is_err());
        drop(wrong);
        assert_eq!(fs::read(&path).unwrap(), b"abc");

        let mut kept = 0;
        let staged = root.acquire(ticket(), resume(b"abc")).unwrap()
            .stage_with_interval(&mut Cursor::new(b"de").chain(Cursor::new(b"f")), deadline, &cancel, |_, _| {}, |_| { kept += 1; true }, 2).unwrap();
        assert!(kept > 0, "no checkpoint compared the name with the held file");
        assert!(fs::read(&path).is_err());
        drop(staged);
        assert_eq!(fs::read(&path).unwrap(), b"abcdef");
    }

    #[test]
    fn a_whole_stage_is_written_from_nothing_and_wrong_content_is_refused() {
        let fixture = Fixture::new();
        private_fixture_acl(&fixture.0);
        let root = PrivateQuarantine::provision(&fixture.0).unwrap();
        let path = root.probe.path().join(super::super::leaf(&ticket()));
        let (deadline, cancel) = (Instant::now() + Duration::from_secs(60), AtomicBool::new(false));
        for (content, right) in [(b"abcdeX", false), (b"abcdef", true)] {
            let staged = root.acquire(ticket(), StagingMode::Fresh).unwrap()
                .stage_with_checkpoints(&mut Cursor::new(content), deadline, &cancel, |_, _| {}, |_| true);
            assert_eq!(staged.is_ok(), right);
            drop(staged);
            fs::remove_file(&path).unwrap();
        }
        assert!(matches!(root.acquire(ticket(), resume(b"abc")), Err(OwnershipError::UnsafeArtifact)));
    }

    #[test]
    fn a_second_name_or_an_open_file_from_outside_is_refused() {
        let fixture = Fixture::new();
        private_fixture_acl(&fixture.0);
        let root = PrivateQuarantine::provision(&fixture.0).unwrap();
        let path = root.probe.path().join(super::super::leaf(&ticket()));
        let mut first = root.acquire(ticket(), StagingMode::Fresh).unwrap();
        first.file.write_all(b"abc").unwrap();
        drop(first);
        let reader = File::open(&path).unwrap();
        assert!(matches!(root.acquire(ticket(), resume(b"abc")), Err(OwnershipError::LockUnavailable)));
        drop(reader);
        drop(root.acquire(ticket(), resume(b"abc")).unwrap());
        // Only the second name differs from the stage that was just accepted.
        let outside = fixture.0.join("outside");
        fs::hard_link(&path, &outside).unwrap();
        assert!(matches!(root.acquire(ticket(), resume(b"abc")), Err(OwnershipError::UnsafeArtifact)));
        assert_eq!(fs::read(&outside).unwrap(), b"abc");
    }
}
