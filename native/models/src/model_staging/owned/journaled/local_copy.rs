//! Copy explicitly selected immutable expectations from retained read-only
//! handles. Never write the source, persist its path or construct a Hub URL.
use super::*;
use journal::publication::Recovery;
use publication::{part_name, PublicationStep};
pub mod saved;

const RESERVE: u64 = 2 * 1024 * 1024 * 1024;
/// A saved copy that the person chose to delete, until all of it is gone.
const REMOVING: &str = ".removing-";

fn removal_plan(name: &str) -> Option<&str> {
    name.strip_prefix(REMOVING).filter(|plan| lower_hex(plan, 64))
}

/// A name that `part_name` gives for some part of some copy.
fn is_part(name: &str) -> bool {
    name == part_name(0, 1) || name.strip_prefix("model-").and_then(|rest| rest.strip_suffix(".gguf"))
        .and_then(|rest| rest.split_once("-of-"))
        .and_then(|(part, count)| Some((part.parse::<usize>().ok()?, count.parse::<usize>().ok()?)))
        .is_some_and(|(part, count)| (1..=count).contains(&part) && (2..=MAX_PARTS).contains(&count)
            && name == part_name(part - 1, count))
}

// Tests stop a removal at its n-th step, as a crash would.
#[cfg(test)]
thread_local! { pub(super) static STOP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn step() -> Result<(), BindingError> {
    #[cfg(test)]
    if STOP.replace(STOP.get().saturating_sub(1)) == 1 {
        return Err(BindingError::RecoveryRequired);
    }
    Ok(())
}

/// Create only the app directory and its dedicated private store below a
/// native local data directory. Refuse links above it. The caller must give a
/// parent that other users cannot change; that is not checked here.
#[cfg(windows)]
pub fn prepare_local_store(app: &Path, affirmative: bool) -> Result<PathBuf, BindingError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    let make = |path: &Path| autoference_windows_fs::private_folder(path).map_err(|_| OwnershipError::UnsafeDirectory);
    // Holds every folder above the library and refuses links among them.
    let _above = crate::model_staging::windows_probe::WindowsQuarantineProbe::from_trusted_directory(
        app.parent().ok_or(OwnershipError::UnsafeDirectory)?).map_err(OwnershipError::from)?;
    let (_held, volume) = make(app)?;
    make(&volume.join("local-models-v1"))?;
    // The quarantine takes the path with a drive letter and checks it again.
    Ok(app.join("local-models-v1"))
}

/// The same on Unix, where a parent that others can write is refused too.
#[cfg(unix)]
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
    dir: &PrivateQuarantine,
    active: Option<(&str, &PinnedModelManifest)>,
    left: &mut u64,
    entries: &mut usize,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), BindingError> {
    dir.each_name(|name| {
        check(deadline, cancel)?;
        *entries = entries.checked_sub(1).ok_or(StageError::StorageUnknown)?;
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
                return Ok(());
            }
            if name.starts_with("installed-") || name.starts_with(".pending-") || name.starts_with(REMOVING) {
                return charge(&dir.child(name)?, None, left, entries, deadline, cancel);
            }
        }
        let file = dir.entry(name)?.ok_or(OwnershipError::UnsafeArtifact)?;
        if active.is_none() || name.ends_with(".stage") {
            *left = left.checked_sub(size(&file)).ok_or(StageError::InsufficientStorage)?;
        }
        Ok(())
    })
}

fn storage_budget(
    root: &PrivateQuarantine,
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
    Ok(StorageBudget {
        free_bytes: Some(root.free_bytes()?),
        reserve_bytes: RESERVE,
        authorized_additional_bytes: left,
    })
}

impl JournaledQuarantine {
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
            None if self.root.present(&name)? => {
                self.recover_empty_orphan(ticket, deadline, cancel)?
            }
            None => self.begin(ticket, deadline, cancel)?,
            Some((State::Discarded, _)) => return Err(BindingError::RecoveryRequired),
            Some((State::VerifiedBytes, _)) => return self.reopen_verified(ticket, deadline, cancel).map(drop),
            Some((State::Pending, offset)) => {
                let bytes = size(&self.root.entry(&name)?.ok_or(OwnershipError::UnsafeArtifact)?);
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
                    self.root.check_capacity(&preview.stage.file, preview.stage.ticket.spec().bytes - keep,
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

    /// Finish every removal that was interrupted. The person approved each one
    /// already. Only a failure for the wanted plan is an error: another one
    /// stays for the next time. A stop between two steps is safe.
    pub(super) fn finish_removals(&self, wanted: &str, deadline: Instant, cancel: &AtomicBool) -> Result<(), BindingError> {
        self.finish_selected(Some(wanted), deadline, cancel)
    }

    /// An explicit retry covers every pending plan, including independent
    /// ones after a blocked copy. Never report success with unfinished work.
    fn finish_selected(&self, wanted: Option<&str>, deadline: Instant, cancel: &AtomicBool) -> Result<(), BindingError> {
        let mut plans = Vec::new();
        let mut remaining = 16384usize;
        self.root.each_name::<BindingError>(|name| {
            check(deadline, cancel)?;
            if wanted.is_none() {
                remaining = remaining.checked_sub(1).ok_or(StageError::StorageUnknown)?;
            }
            plans.extend(removal_plan(name).map(str::to_owned));
            Ok(())
        })?;
        if plans.is_empty() {
            return Ok(());
        }
        let _names = self.root.lock_names(true)?;
        let mut result = Ok(());
        for plan in plans {
            check(deadline, cancel)?;
            let done = self.finish_removal(&plan, deadline, cancel);
            if wanted == Some(plan.as_str()) {
                done?;
            } else if wanted.is_none() && done.is_err() {
                result = done;
            }
        }
        result
    }

    /// Delete the parts, the records and then the folder of a copy that has its
    /// removal name. The folder goes last, so a stop anywhere can be repeated.
    /// With anything unknown inside, nothing of it is deleted.
    fn finish_removal(&self, plan: &str, deadline: Instant, cancel: &AtomicBool) -> Result<(), BindingError> {
        let finish = || -> Result<(), BindingError> {
            step()?;
            if self.root.present(&names(plan).1)? {
                return Err(BindingError::RecoveryRequired);
            }
            let name = format!("{REMOVING}{plan}");
            let dir = self.root.child(&name)?;
            let mut parts = Vec::new();
            dir.each_name::<BindingError>(|part| {
                check(deadline, cancel)?;
                if parts.len() >= MAX_PARTS || !is_part(part) || dir.entry(part)?.is_none() {
                    return Err(OwnershipError::UnsafeArtifact.into());
                }
                parts.push(part.to_owned());
                Ok(())
            })?;
            // First the parts: on a full disk no record can be deleted until they are gone.
            for part in parts {
                check(deadline, cancel)?;
                dir.remove(&part)?;
                step()?;
            }
            check(deadline, cancel)?;
            self.records(plan, true)?;
            step()?;
            Ok(self.root.remove_child(&name, dir)?)
        };
        finish().map_err(|_| check(deadline, cancel).err().map_or(BindingError::RecoveryRequired, Into::into))
    }

    /// Write the damaged parts of an installed copy again from the approved
    /// sources, each after its own yes. The folder, the names and the records
    /// stay; the caller inspects the whole set again. False if no part differs.
    fn repair_installed(
        &self,
        folder: &str,
        transfer: AuthorizedModelTransfer,
        sources: &mut [File],
        deadline: Instant,
        cancel: &AtomicBool,
        mut approve: impl FnMut(usize, u64, u64) -> bool,
    ) -> Result<bool, BindingError> {
        let _names = self.root.lock_names(true)?;
        let dir = self.root.child(folder)?;
        // With a missing part or an unknown file the set stays refused, so do not ask or write.
        publication::exact_count(&dir, sources.len())?;
        let mut repaired = false;
        for (i, ticket) in transfer.into_tickets().into_iter().enumerate() {
            let (name, bytes) = (part_name(i, sources.len()), ticket.spec().bytes);
            // A damaged part can also be too long.
            let mut target = dir.open_locked(&name, false, u64::MAX)?;
            dir.validate(&name, &target, u64::MAX)?;
            let before = stamp(&target)?;
            if before.bytes == bytes {
                match digest(&mut target, bytes, deadline, cancel) {
                    Ok(hash) if hash == ticket.spec().expected_sha256 => continue,
                    // A place on the disk that cannot be read is damage too.
                    Ok(_) | Err(StageError::Io) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            // Windows holds the part alone, so no source can be the same file.
            #[cfg(unix)]
            for source in sources.iter() {
                let stat = |file: &File| fstat(file).map_err(|_| OwnershipError::Io);
                if same_inode(&stat(source)?, &stat(&target)?) {
                    return Err(OwnershipError::UnsafeArtifact.into());
                }
            }
            // Never give up the old bytes for a source that changed since its check.
            let source = stamp(&sources[i])?;
            if digest(&mut sources[i], bytes, deadline, cancel)? != ticket.spec().expected_sha256 {
                return Err(StageError::Changed.into());
            }
            let approved = approve(i + 1, 0, bytes);
            check(deadline, cancel)?;
            if !approved {
                return Err(StageError::NotAuthorized.into());
            }
            // The question can stay open for long, so look again at what it was about.
            self.root.is_child(folder, &dir)?;
            publication::exact_count(&dir, sources.len())?;
            dir.validate(&name, &target, u64::MAX)?;
            if stamp(&target)? != before || stamp(&sources[i])? != source {
                return Err(StageError::Changed.into());
            }
            dir.check_capacity(&target, bytes.saturating_sub(before.bytes), ticket.reserve_bytes())?;
            sources[i].rewind().map_err(|_| StageError::Io)?;
            target.set_len(0).and_then(|()| target.rewind()).map_err(|_| StageError::Io)?;
            // This writer looks at the free space before every block.
            LockedStage { root: &dir, name, ticket, file: target, mode: StagingMode::Fresh }
                .stage_with_checkpoints(&mut sources[i], deadline, cancel, |_, _| {}, |_| true)?;
            repaired = true;
        }
        Ok(repaired)
    }
}

fn digest(file: &mut File, bytes: u64, deadline: Instant, cancel: &AtomicBool) -> Result<String, StageError> {
    let mut hash = Sha256::new();
    crate::model_staging::readback_range(file, 0, bytes, &mut vec![0; 1 << 20], &mut hash, deadline, cancel)?;
    Ok(crate::model_staging::digest_hex(hash))
}

/// One program at a time saves or checks a model below this folder.
#[cfg(windows)]
fn lock_store(parent: &Path) -> Result<(File, JournaledQuarantine), BindingError> {
    let owner = JournaledQuarantine::provision(parent)?;
    Ok((owner.root.lock_store()?, owner))
}

#[cfg(unix)]
fn lock_store(parent: &Path) -> Result<(File, JournaledQuarantine), BindingError> {
    let lock = open_directory(parent)?;
    let directory = private_directory(&lock)?;
    flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|_| OwnershipError::LockUnavailable)?;
    let owner = JournaledQuarantine::provision(parent)?;
    if !same_inode(&directory, &private_directory(&open_directory(parent)?)?) {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    Ok((lock, owner))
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

/// A separate decision for each interrupted or damaged part, under its exclusive lock.
/// The callback receives the one-based part, verified offset and tail length.
pub fn copy_local_with_repair(
    parent: &Path,
    mut files: Vec<File>,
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
    let (_lock, owner) = lock_store(parent)?;
    let plan = manifest.plan_sha256();
    owner.finish_removals(&plan, deadline, cancel)?;
    let storage = storage_budget(&owner.root, &manifest, budget, deadline, cancel)?;
    let (pending, installed) = names(&plan);
    let saved = owner.root.present(&installed)?;
    let publishing = saved || owner.root.present(&pending)?;
    let approved = || {
        if !saved {
            return manifest.clone().authorize(true, storage);
        }
        // An installed copy already has its space; a repair asks for what it adds.
        publication::check_inspection_budget(manifest.total_bytes(), storage)?;
        Ok(AuthorizedModelTransfer { manifest: manifest.clone(), reserve_bytes: storage.reserve_bytes })
    };
    let transfer = approved()?;
    if !publishing {
        #[cfg(unix)]
        let originals = files.iter().map(|file| fstat(file).map_err(|_| OwnershipError::Io))
            .collect::<Result<Vec<_>, _>>()?;
        for (i, (ticket, file)) in transfer.into_tickets().into_iter().zip(files.drain(..)).enumerate() {
            owner.copy_part(ticket, file, deadline, cancel, |_stage, keep, tail| {
                // Windows holds the stage alone, so the source of this part is another
                // file. The source of an earlier part is closed and copied already.
                #[cfg(unix)]
                {
                let target = fstat(_stage).map_err(|_| OwnershipError::Io)?;
                if originals.iter().any(|source| same_inode(source, &target)) {
                    return Err(OwnershipError::UnsafeArtifact.into());
                }
                }
                Ok(approve(i + 1, keep, tail))
            })?;
        }
    }
    use PublicationStep::*;
    let step = |action| owner.publication_step(approved()?, action, true, deadline, cancel);
    let mut repaired = false;
    let state = match step(Inspect) {
        Err(VerifiedSetError::Binding(BindingError::RecoveryRequired)) if !publishing => step(Prepare)?,
        // The installed copy may be damaged; the approved files hold the right bytes.
        Err(error) if saved => {
            repaired = owner.repair_installed(&installed, approved()?, &mut files, deadline, cancel, &mut approve)?;
            if !repaired {
                return Err(error);
            }
            step(Inspect)?
        }
        other => other?,
    };
    let state = match state {
        Recovery::RecordedAndObserved if repaired => return Ok(CopyOutcome::Saved),
        Recovery::RecordedAndObserved => return Ok(CopyOutcome::Reused),
        Recovery::ReadyToReauthorizeRename => step(Rename)?,
        other => other,
    };
    if state != Recovery::ReadyToReauthorizeRecord || step(Record)? != Recovery::RecordedAndObserved {
        return Err(BindingError::RecoveryRequired.into());
    }
    Ok(CopyOutcome::Saved)
}
