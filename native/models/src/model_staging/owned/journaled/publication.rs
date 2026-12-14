//! Explicit native publication steps. No renderer path or provider filename
//! enters the filesystem. Only fresh observation plus a recorded intent
//! can establish current installation, never permission to load the model.
use super::*;
use journal::publication::{self as intent, Location, Recovery};
use rustix::fs::{renameat_with, Dir, RenameFlags};

const PUBLICATION: &str = "model-publication.sqlite3";
const HELPERS: [&str; 3] = [
    "model-publication.sqlite3-journal",
    "model-publication.sqlite3-wal",
    "model-publication.sqlite3-shm",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublicationStep {
    Prepare,
    Rename,
    Record,
    Inspect,
}

struct Member {
    old: String,
    name: String,
    staged: bool,
    before: Stamp,
}

pub(super) fn names(plan: &str) -> (String, String) {
    (format!(".pending-{plan}"), format!("installed-{plan}"))
}

pub(super) fn part_name(index: usize, count: usize) -> String {
    if count == 1 {
        "model.gguf".into()
    } else {
        format!("model-{:05}-of-{count:05}.gguf", index + 1)
    }
}

pub(super) fn present(root: &File, name: &str) -> Result<bool, BindingError> {
    match statat(root, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(true),
        Err(Errno::NOENT) => Ok(false),
        Err(_) => Err(OwnershipError::Io.into()),
    }
}

fn check_inspection_budget(bytes: u64, storage: StorageBudget) -> Result<(), StageError> {
    let free = storage.free_bytes.ok_or(StageError::StorageUnknown)?;
    // The existing set still counts against its storage allowance. Only
    // the independent free-space floor is needed for a read-only inspection.
    if storage.authorized_additional_bytes < bytes || free < storage.reserve_bytes {
        return Err(StageError::InsufficientStorage);
    }
    Ok(())
}

#[cfg(test)]
mod inspection_budget_tests {
    use super::*;

    #[test]
    fn existing_set_does_not_require_room_for_another_model() {
        let bytes = 4096;
        let storage = StorageBudget { free_bytes: Some(1024), reserve_bytes: 1024, authorized_additional_bytes: bytes };
        assert_eq!(check_inspection_budget(bytes, storage), Ok(()));
        assert_eq!(check_inspection_budget(bytes, StorageBudget { free_bytes: Some(1023), ..storage }), Err(StageError::InsufficientStorage));
        assert_eq!(check_inspection_budget(bytes, StorageBudget { authorized_additional_bytes: bytes - 1, ..storage }), Err(StageError::InsufficientStorage));
        assert_eq!(check_inspection_budget(bytes, StorageBudget { free_bytes: None, ..storage }), Err(StageError::StorageUnknown));
    }
}

fn sync(dir: &File) -> Result<(), OwnershipError> {
    fsync(dir).map_err(|_| OwnershipError::Io)
}

pub(super) fn open_child(root: &File, name: &str) -> Result<PrivateQuarantine, OwnershipError> {
    let fd = openat(
        root,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(|_| OwnershipError::UnsafeDirectory)?;
    let dir = PrivateQuarantine::from_directory(File::from(fd))?;
    if private_directory(&dir.directory)?.st_dev != private_directory(root)?.st_dev {
        return Err(OwnershipError::UnsafeDirectory);
    }
    Ok(dir)
}

fn verify_child(root: &File, name: &str, dir: &PrivateQuarantine) -> Result<(), OwnershipError> {
    let current = open_child(root, name)?;
    if !same_inode(
        &private_directory(&current.directory)?,
        &private_directory(&dir.directory)?,
    ) {
        return Err(OwnershipError::UnsafeDirectory);
    }
    Ok(())
}

// The caller checks all expected names against retained descriptors.
// Count the other direction too, without accepting extra or non-UTF8 names.
fn exact_count(directory: &File, expected: usize) -> Result<(), OwnershipError> {
    let mut entries = Dir::read_from(directory).map_err(|_| OwnershipError::Io)?;
    let mut left = expected;
    while let Some(entry) = entries.read() {
        let entry = entry.map_err(|_| OwnershipError::Io)?;
        if !matches!(entry.file_name().to_bytes(), b"." | b"..") {
            left = left.checked_sub(1).ok_or(OwnershipError::UnsafeArtifact)?;
        }
    }
    if left != 0 {
        return Err(OwnershipError::UnsafeArtifact);
    }
    Ok(())
}

fn move_unique(from: &File, old: &str, to: &File, new: &str) -> Result<(), OwnershipError> {
    renameat_with(from, old, to, new, RenameFlags::NOREPLACE).map_err(|_| OwnershipError::Io)?;
    sync(to)?;
    sync(from)
}

impl JournaledQuarantine {
    fn namespace(&self, operation: FlockOperation) -> Result<File, BindingError> {
        // A separate open file description prevents a shared owner from
        // converting or dropping an outstanding lock on another thread.
        let directory = open_child(&self.root.directory, ".")?.directory;
        flock(&directory, operation).map_err(|_| OwnershipError::LockUnavailable)?;
        Ok(directory)
    }

    pub(super) fn guard_fresh(&self, plan: &str) -> Result<File, BindingError> {
        let lock = self.namespace(FlockOperation::NonBlockingLockShared)?;
        let (source, target) = names(plan);
        if present(&lock, &source)? || present(&lock, &target)? {
            return Err(BindingError::RecoveryRequired);
        }
        Ok(lock)
    }

    fn publication_db(&self, create: bool) -> Result<(PathBuf, Stat), BindingError> {
        let (path, exists) = self.checked_database(PUBLICATION, HELPERS, create)?;
        if !exists {
            return Err(BindingError::RecoveryRequired);
        }
        let stat = statat(&self.root.directory, PUBLICATION, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| BindingError::UnsafeJournal)?;
        if !private_artifact(&stat, &private_directory(&self.root.directory)?, u64::MAX) {
            return Err(BindingError::UnsafeJournal);
        }
        Ok((path, stat))
    }

    /// Verify a previously installed set without reserving space for a
    /// second copy. This private path can only inspect: it never returns a
    /// transfer ticket, prepares a publication or authorizes another write.
    pub(super) fn inspect_installed(
        &self,
        manifest: PinnedModelManifest,
        storage: StorageBudget,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), VerifiedSetError> {
        check(deadline, cancel)?;
        check_inspection_budget(manifest.total_bytes(), storage)?;
        let transfer = AuthorizedModelTransfer { manifest, reserve_bytes: storage.reserve_bytes };
        let state = self.publication_step(transfer, PublicationStep::Inspect, true, deadline, cancel)?;
        if state != Recovery::RecordedAndObserved {
            return Err(BindingError::RecoveryRequired.into());
        }
        Ok(())
    }

    /// One affirmative step at a time. Reopen every part, including after
    /// interruption. Never infer installation from a folder or journal alone.
    pub fn publication_step(
        &self,
        transfer: AuthorizedModelTransfer,
        step: PublicationStep,
        affirmative: bool,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Recovery, VerifiedSetError> {
        use PublicationStep::*;
        if !affirmative {
            return Err(StageError::NotAuthorized.into());
        }
        check(deadline, cancel)?;
        let root = self.namespace(FlockOperation::NonBlockingLockExclusive)?;
        let plan = transfer.manifest.plan_sha256();
        let (pending, target) = names(&plan);
        let gathering = present(&root, &pending)?;
        let installed = present(&root, &target)?;
        if (gathering && installed)
            || (step == Prepare && (gathering || installed))
            || (step == Rename && installed)
            || (step == Record && !installed)
        {
            return Err(BindingError::RecoveryRequired.into());
        }
        let folder = if installed { &target } else { &pending };
        let child = if installed || gathering {
            Some(open_child(&root, folder)?)
        } else {
            None
        };
        let count = transfer.manifest.parts().len();
        let mut parts = Vec::with_capacity(count);
        let reserve = transfer.reserve_bytes;
        let observed = self.collect_at(transfer, true, None, deadline, cancel, |ticket, _| {
            let old = leaf(&ticket);
            let name = part_name(parts.len(), count);
            let staged = present(&root, &old)?;
            let found = match &child {
                Some(dir) => present(&dir.directory, &name)?,
                None => false,
            };
            if staged == found || (installed && staged) {
                return Err(VerifiedSetError::from(BindingError::RecoveryRequired));
            }
            let (directory, entry) = if staged {
                (&self.root, old.clone())
            } else {
                (
                    child.as_ref().ok_or(BindingError::RecoveryRequired)?,
                    name.clone(),
                )
            };
            let locked = directory.lock_named(ticket, entry, StagingMode::Fresh, false)?;
            parts.push(Member {
                old,
                name,
                staged,
                before: stamp(&locked.file)?,
            });
            Ok((directory, locked.name, locked.file))
        })?;
        let validate = || -> Result<(), VerifiedSetError> {
            check(deadline, cancel)?;
            if gathering != present(&root, &pending)? || installed != present(&root, &target)? {
                return Err(StageError::Changed.into());
            }
            if let Some(dir) = &child {
                verify_child(&root, folder, dir)?;
                exact_count(&dir.directory, parts.iter().filter(|p| !p.staged).count())?;
            }
            for (part, file) in parts.iter().zip(observed.files()) {
                check(deadline, cancel)?;
                if stamp(file)? != part.before || present(&root, &part.old)? != part.staged {
                    return Err(StageError::Changed.into());
                }
                if part.staged {
                    self.root.validate(&part.old, file, part.before.bytes)?;
                } else {
                    child.as_ref().ok_or(BindingError::RecoveryRequired)?.validate(
                        &part.name,
                        file,
                        part.before.bytes,
                    )?;
                }
            }
            Ok(())
        };
        validate()?;
        let (path, db) = self.publication_db(step == Prepare)?;
        if self.uninitialized(&db, HELPERS)? && step != Prepare {
            return Err(BindingError::RecoveryRequired.into());
        }
        let current = || -> Result<(), VerifiedSetError> {
            if !same_inode(&db, &self.publication_db(false)?.1) {
                return Err(BindingError::UnsafeJournal.into());
            }
            quota::check_capacity(&root, 0, reserve)?;
            check(deadline, cancel)?;
            Ok(())
        };
        let key = observed.key();
        current()?;
        let entry = if step == Prepare {
            let entry = intent::prepare(&path, key, true)?;
            sync(&root)?;
            entry
        } else {
            intent::load_for_recovery(&path, key, true)?.ok_or(BindingError::RecoveryRequired)?
        };
        current()?;
        validate()?;
        let exact = Location::Exact(key);
        let state = if installed {
            intent::reconcile(&entry, Location::Absent, exact)
        } else {
            intent::reconcile(&entry, exact, Location::Absent)
        };
        match (step, state) {
            (Inspect, _) | (Prepare, Recovery::ReadyToReauthorizeRename) => Ok(state),
            (Rename, Recovery::ReadyToReauthorizeRename) => {
                let dir = match child {
                    Some(dir) => dir,
                    None => {
                        mkdirat(&root, pending.as_str(), Mode::from_raw_mode(0o700))
                            .map_err(|_| OwnershipError::Io)?;
                        sync(&root)?;
                        open_child(&root, &pending)?
                    }
                };
                for (part, file) in parts.iter().zip(observed.files()) {
                    current()?;
                    verify_child(&root, &pending, &dir)?;
                    if stamp(file)? != part.before {
                        return Err(StageError::Changed.into());
                    }
                    if part.staged {
                        self.root.validate(&part.old, file, part.before.bytes)?;
                        move_unique(&root, &part.old, &dir.directory, &part.name)?;
                    }
                    dir.validate(&part.name, file, part.before.bytes)?;
                }
                exact_count(&dir.directory, count)?;
                sync(&dir.directory)?;
                current()?;
                verify_child(&root, &pending, &dir)?;
                move_unique(&root, &pending, &root, &target)?;
                verify_child(&root, &target, &dir)?;
                current()?;
                Ok(Recovery::ReadyToReauthorizeRecord)
            }
            (Record, Recovery::ReadyToReauthorizeRecord) => {
                let dir = child.as_ref().ok_or(BindingError::RecoveryRequired)?;
                sync(&dir.directory)?;
                sync(&root)?;
                validate()?;
                current()?;
                let row = intent::record(&path, &entry, Location::Absent, Location::Exact(key), true)?;
                sync(&root)?;
                current()?;
                validate()?;
                Ok(intent::reconcile(&row, Location::Absent, Location::Exact(key)))
            }
            _ => Err(BindingError::RecoveryRequired.into()),
        }
    }
}
