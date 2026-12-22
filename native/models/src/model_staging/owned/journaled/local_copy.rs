//! Copy explicitly selected immutable expectations from retained read-only
//! handles. Never write the source, persist its path or construct a Hub URL.
use super::*;
use journal::publication::Recovery;
use publication::{names, open_child, part_name, present, PublicationStep};
use rustix::fs::{fstatvfs, Dir};
pub mod saved;

const RESERVE: u64 = 2 * 1024 * 1024 * 1024;

/// Create only the app directory and its dedicated private store below a
/// native local data directory. Refuse aliases and writable shared parents.
pub fn prepare_local_store(app: &Path, affirmative: bool) -> Result<PathBuf, BindingError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    let parent = app.parent().ok_or(OwnershipError::UnsafeDirectory)?;
    let name = app.file_name().ok_or(OwnershipError::UnsafeDirectory)?;
    if !app.is_absolute() || std::fs::canonicalize(parent).ok().as_deref() != Some(parent) {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    let mut directory = open_directory(parent)?;
    for leaf in [name, std::ffi::OsStr::new("local-models-v1")] {
        let stat = fstat(&directory).map_err(|_| OwnershipError::Io)?;
        if stat.st_uid != geteuid().as_raw() || stat.st_mode & 0o022 != 0 {
            return Err(OwnershipError::UnsafeDirectory.into());
        }
        match mkdirat(&directory, leaf, Mode::from_raw_mode(0o700)) {
            Ok(()) => fsync(&directory).map_err(|_| OwnershipError::Io)?,
            Err(Errno::EXIST) => {}
            Err(_) => return Err(OwnershipError::Io.into()),
        }
        directory = File::from(
            openat(
                &directory,
                leaf,
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::DIRECTORY,
                Mode::empty(),
            )
            .map_err(|_| OwnershipError::UnsafeDirectory)?,
        );
        if fstat(&directory).map_err(|_| OwnershipError::Io)?.st_dev != stat.st_dev {
            return Err(OwnershipError::UnsafeDirectory.into());
        }
    }
    let store = app.join("local-models-v1");
    if !same_inode(
        &private_directory(&directory)?,
        &private_directory(&open_directory(&store)?)?,
    ) {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    Ok(store)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CopyOutcome {
    Saved,
    Reused,
}

pub(super) fn manifest(files: &[File], digests: &[String]) -> Result<PinnedModelManifest, StageError> {
    if files.is_empty() || files.len() > MAX_PARTS || files.len() != digests.len() {
        return Err(StageError::InvalidManifest);
    }
    let mut total_bytes = 0u64;
    let mut parts = Vec::with_capacity(files.len());
    let mut seen = BTreeSet::new();
    for (index, (file, digest)) in files.iter().zip(digests).enumerate() {
        let bytes = stamp(file)?.bytes;
        if bytes == 0 || !lower_hex(digest, 64) || !seen.insert(digest) {
            return Err(StageError::InvalidManifest);
        }
        total_bytes = total_bytes
            .checked_add(bytes)
            .ok_or(StageError::InvalidManifest)?;
        parts.push(ArtifactSpec {
            filename: part_name(index, files.len()),
            bytes,
            expected_sha256: digest.clone(),
        });
    }
    // Private local plans have no provider or revision. The transfer policy
    // rejects them and their identity uses a separate hash domain.
    Ok(PinnedModelManifest {
        repository: String::new(),
        revision: String::new(),
        parts,
        total_bytes,
    })
}

// Reserve this whole plan once, including partial files. Charge every other
// model in the dedicated store and fail closed on unknown directory layouts.
fn charge(
    dir: &File,
    active: Option<(&str, &PinnedModelManifest)>,
    left: &mut u64,
    entries: &mut usize,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), BindingError> {
    let mut scan = Dir::read_from(dir).map_err(|_| OwnershipError::Io)?;
    while let Some(entry) = scan.read() {
        check(deadline, cancel)?;
        let entry = entry.map_err(|_| OwnershipError::Io)?;
        let name = entry
            .file_name()
            .to_str()
            .map_err(|_| OwnershipError::UnsafeArtifact)?;
        if matches!(name, "." | "..") {
            continue;
        }
        *entries = entries.checked_sub(1).ok_or(StageError::StorageUnknown)?;
        let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| OwnershipError::Io)?;
        if let Some((plan, manifest)) = active {
            let (pending, installed) = names(plan);
            if name == pending
                || name == installed
                || name
                    .strip_prefix(plan)
                    .and_then(|s| s.strip_prefix('.'))
                    .and_then(|s| s.strip_suffix(".stage"))
                    .is_some_and(|digest| {
                        manifest.parts().iter().any(|part| part.expected_sha256 == digest)
                    })
            {
                continue;
            }
            if name.starts_with("installed-") || name.starts_with(".pending-") {
                charge(
                    &open_child(dir, name)?.directory,
                    None,
                    left,
                    entries,
                    deadline,
                    cancel,
                )?;
                continue;
            }
        }
        if !private_artifact(&stat, &private_directory(dir)?, u64::MAX) {
            return Err(OwnershipError::UnsafeArtifact.into());
        }
        if active.is_none() || name.ends_with(".stage") {
            *left = left
                .checked_sub(stat.st_size as u64)
                .ok_or(StageError::InsufficientStorage)?;
        }
    }
    Ok(())
}

fn storage_budget(
    root: &File,
    manifest: &PinnedModelManifest,
    budget: u64,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<StorageBudget, BindingError> {
    let mut left = budget;
    let mut remaining = 16384;
    charge(
        root,
        Some((&manifest.plan_sha256(), manifest)),
        &mut left,
        &mut remaining,
        deadline,
        cancel,
    )?;
    let space = fstatvfs(root).map_err(|_| StageError::StorageUnknown)?;
    Ok(StorageBudget {
        free_bytes: space.f_bavail.checked_mul(space.f_frsize),
        reserve_bytes: RESERVE,
        authorized_additional_bytes: left,
    })
}

impl JournaledQuarantine {
    // Interruption can leave a synced private file before SQLite commits
    // its first schema. Never infer that a nonempty file is disposable.
    pub(super) fn uninitialized(&self, db: &Stat, sidecars: [&str; 3]) -> Result<bool, BindingError> {
        if db.st_size != 0 {
            return Ok(false);
        }
        let directory = private_directory(&self.root.directory)?;
        for sidecar in sidecars {
            if self.checked_leaf(sidecar, &directory)? {
                return Err(BindingError::UnsafeJournal);
            }
        }
        Ok(true)
    }

    fn copy_part(
        &self,
        ticket: ArtifactTicket,
        mut source: File,
        deadline: Instant,
        cancel: &AtomicBool,
        repair: impl FnOnce(&File, u64, u64) -> Result<bool, BindingError>,
    ) -> Result<(), BindingError> {
        check(deadline, cancel)?;
        let (path, exists) = self.journal_path(false)?;
        let entry = if exists && !self.uninitialized(&self.database_identity()?, SIDECARS)? {
            journal::load_for_recovery(&path, &key(&ticket)?, true)?
        } else {
            None
        };
        let name = leaf(&ticket);
        let stage = match entry.map(|e| (e.state, e.checkpoint.offset)) {
            None if present(&self.root.directory, &name)? => {
                self.recover_empty_orphan(ticket, deadline, cancel)?
            }
            None => self.begin(ticket, deadline, cancel)?,
            Some((State::Discarded, _)) => return Err(BindingError::RecoveryRequired),
            Some((State::VerifiedBytes, _)) => return self.reopen_verified(ticket, deadline, cancel).map(drop),
            Some((State::Pending, offset)) => {
                let stat = statat(&self.root.directory, name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                    .map_err(|_| OwnershipError::UnsafeArtifact)?;
                let bytes = u64::try_from(stat.st_size).map_err(|_| OwnershipError::UnsafeArtifact)?;
                if bytes != ticket.spec().bytes && bytes <= offset {
                    self.resume(ticket, deadline, cancel)?
                } else {
                    // A full-size stage that fails only its full digest gets the
                    // same separately approved tail repair as a partial one.
                    let mut preview = if bytes == ticket.spec().bytes {
                        match self.read_complete(ticket, State::Pending, true, deadline, cancel)? {
                            Ok(_) => return Ok(()),
                            Err(preview) => preview,
                        }
                    } else {
                        self.prepare_pending_tail(ticket, deadline, cancel)?
                    };
                    preview.restart_unless_prefix_of(&mut source, deadline, cancel)?;
                    let keep = preview.resume_offset();
                    let approved = repair(&preview.stage.file, keep, preview.discarded_bytes())?;
                    check(deadline, cancel)?;
                    if !approved {
                        return Err(StageError::NotAuthorized.into());
                    }
                    quota::check_capacity(&preview.stage.file, preview.stage.ticket.spec().bytes - keep,
                        preview.stage.ticket.reserve_bytes())?;
                    preview.confirm(true, deadline, cancel)?
                }
            }
        };
        let offset = stage.offset();
        if source.seek(SeekFrom::Start(offset)).map_err(|_| StageError::Io)? != offset {
            return Err(StageError::Changed.into());
        }
        stage.stage(&mut source, deadline, cancel, |_, _| {}).map(drop)
    }
}

/// A trusted native caller supplies a dedicated private directory, the
/// saved model budget and the digests observed on the approved selection.
/// Approval covers local copy, exact resume, publication and recording.
pub fn copy_local(
    parent: &Path,
    files: Vec<File>,
    digests: &[String],
    budget: u64,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<CopyOutcome, VerifiedSetError> {
    copy_local_with_repair(parent, files, digests, budget, affirmative, deadline, cancel, |_, _, _| false)
}

/// A separate decision for each interrupted part, under its exclusive lock.
/// The callback receives the one-based part, verified offset and tail length.
pub fn copy_local_with_repair(
    parent: &Path,
    files: Vec<File>,
    digests: &[String],
    budget: u64,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    mut approve: impl FnMut(usize, u64, u64) -> bool,
) -> Result<CopyOutcome, VerifiedSetError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    check(deadline, cancel)?;
    let manifest = manifest(&files, digests)?;
    if manifest.total_bytes() > budget {
        return Err(StageError::InsufficientStorage.into());
    }
    let lock = open_directory(parent)?;
    let directory = private_directory(&lock)?;
    flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|_| OwnershipError::LockUnavailable)?;
    let owner = JournaledQuarantine::provision(parent)?;
    if !same_inode(&directory, &private_directory(&open_directory(parent)?)?) {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    let root = &owner.root.directory;
    let plan = manifest.plan_sha256();
    let storage = storage_budget(root, &manifest, budget, deadline, cancel)?;
    let approved = || manifest.clone().authorize(true, storage);
    let transfer = approved()?;
    let (pending, installed) = names(&plan);
    let publishing = present(root, &pending)? || present(root, &installed)?;
    if !publishing {
        let originals = files.iter().map(|file| fstat(file).map_err(|_| OwnershipError::Io))
            .collect::<Result<Vec<_>, _>>()?;
        for (i, (ticket, file)) in transfer.into_tickets().into_iter().zip(files).enumerate() {
            owner.copy_part(ticket, file, deadline, cancel, |stage, keep, tail| {
                let target = fstat(stage).map_err(|_| OwnershipError::Io)?;
                if originals.iter().any(|source| same_inode(source, &target)) {
                    return Err(OwnershipError::UnsafeArtifact.into());
                }
                Ok(approve(i + 1, keep, tail))
            })?;
        }
    }
    use PublicationStep::*;
    let step = |action| owner.publication_step(approved()?, action, true, deadline, cancel);
    let state = match step(Inspect) {
        Err(VerifiedSetError::Binding(BindingError::RecoveryRequired)) if !publishing => step(Prepare)?,
        other => other?,
    };
    let state = match state {
        Recovery::RecordedAndObserved => return Ok(CopyOutcome::Reused),
        Recovery::ReadyToReauthorizeRename => step(Rename)?,
        other => other,
    };
    if state != Recovery::ReadyToReauthorizeRecord || step(Record)? != Recovery::RecordedAndObserved {
        return Err(BindingError::RecoveryRequired.into());
    }
    Ok(CopyOutcome::Saved)
}
