//! Explicit native publication steps. No renderer path or provider filename
//! enters the filesystem. Only fresh observation plus a recorded intent
//! can establish current installation, never permission to load the model.
use super::*;
use journal::publication::{self as intent, Location, Recovery};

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

pub(super) fn part_name(index: usize, count: usize) -> String {
    if count == 1 {
        "model.gguf".into()
    } else {
        format!("model-{:05}-of-{count:05}.gguf", index + 1)
    }
}

pub(super) fn check_inspection_budget(bytes: u64, storage: StorageBudget) -> Result<(), StageError> {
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

pub(super) fn exact_count(directory: &PrivateQuarantine, expected: usize) -> Result<(), OwnershipError> {
    if directory.count()? != expected {
        return Err(OwnershipError::UnsafeArtifact);
    }
    Ok(())
}

impl JournaledQuarantine {
    fn publication_db(&self, create: bool) -> Result<(PathBuf, Identity), BindingError> {
        let (path, exists) = self.checked_database(PUBLICATION, HELPERS, create)?;
        if !exists {
            return Err(BindingError::RecoveryRequired);
        }
        Ok((path, self.entry(PUBLICATION)?.ok_or(BindingError::UnsafeJournal)?))
    }

    /// Forget every record of one plan, or only check that both journals allow
    /// it. They are two databases, so a stop can leave one of them done; the
    /// caller repeats this until both are.
    pub(super) fn records(&self, plan: &str, forget: bool) -> Result<(), BindingError> {
        type Check = fn(&Path) -> Result<(), JournalError>;
        type Forget = fn(&Path, &str, bool) -> Result<(), JournalError>;
        let journals: [(&str, [&str; 3], Check, Forget); 2] = [
            (DB, SIDECARS, journal::check, journal::forget_plan),
            (PUBLICATION, HELPERS, intent::check, intent::forget_plan),
        ];
        for (name, sidecars, check, forget_plan) in journals {
            let (path, _) = self.checked_database(name, sidecars, false)?;
            let Some(db) = self.entry(name)? else { continue };
            if self.uninitialized(&db, sidecars)? {
                continue;
            }
            if forget { forget_plan(&path, plan, true)? } else { check(&path)? }
        }
        Ok(())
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
        let _names = self.root.lock_names(true)?;
        let root = &self.root;
        let plan = transfer.manifest.plan_sha256();
        let (pending, target) = names(&plan);
        let gathering = root.present(&pending)?;
        let installed = root.present(&target)?;
        if (gathering && installed)
            || (step == Prepare && (gathering || installed))
            || (step == Rename && installed)
            || (step == Record && !installed)
        {
            return Err(BindingError::RecoveryRequired.into());
        }
        let folder = if installed { &target } else { &pending };
        let child = if installed || gathering {
            Some(root.child(folder)?)
        } else {
            None
        };
        let count = transfer.manifest.parts().len();
        let mut parts = Vec::with_capacity(count);
        let reserve = transfer.reserve_bytes;
        let observed = self.collect_at(transfer, true, None, deadline, cancel, |ticket, _| {
            let old = leaf(&ticket);
            let name = part_name(parts.len(), count);
            let staged = root.present(&old)?;
            let found = match &child {
                Some(dir) => dir.present(&name)?,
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
            // These steps only read the parts, which the person may have chosen
            // from this very folder and so still have open.
            let only_read = matches!(step, Inspect | Record);
            let locked = directory.lock_named(ticket, entry, StagingMode::Fresh, false, only_read)?;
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
            if gathering != root.present(&pending)? || installed != root.present(&target)? {
                return Err(StageError::Changed.into());
            }
            if let Some(dir) = &child {
                root.is_child(folder, dir)?;
                exact_count(dir, parts.iter().filter(|p| !p.staged).count())?;
            }
            for (part, file) in parts.iter().zip(observed.files()) {
                check(deadline, cancel)?;
                if stamp(file)? != part.before || root.present(&part.old)? != part.staged {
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
            root.check_space(0, reserve)?;
            check(deadline, cancel)?;
            Ok(())
        };
        let key = observed.key();
        current()?;
        let entry = if step == Prepare {
            let entry = intent::prepare(&path, key, true)?;
            root.sync_names()?;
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
                    None => root.create_child(&pending)?,
                };
                #[cfg(unix)]
                {
                    for (part, file) in parts.iter().zip(observed.files()) {
                        current()?;
                        root.is_child(&pending, &dir)?;
                        if stamp(file)? != part.before {
                            return Err(StageError::Changed.into());
                        }
                        if part.staged {
                            self.root.validate(&part.old, file, part.before.bytes)?;
                            root.move_new(&part.old, &dir, &part.name)?;
                        }
                        dir.validate(&part.name, file, part.before.bytes)?;
                    }
                    exact_count(&dir, count)?;
                    dir.sync_names()?;
                    current()?;
                    root.is_child(&pending, &dir)?;
                    root.move_new(&pending, root, &target)?;
                    root.is_child(&target, &dir)?;
                    current()?;
                }
                // Windows moves no open file, and no folder with an open file in it.
                // Release every part, move it and compare what arrived. Recording
                // is a later step and hashes every part again.
                #[cfg(windows)]
                {
                    let mut seen = Vec::with_capacity(count);
                    for (part, file) in parts.iter().zip(observed.files()) {
                        let (place, name) = if part.staged { (root, &part.old) } else { (&dir, &part.name) };
                        seen.push(place.observe(name, file)?);
                    }
                    drop(observed);
                    let arrived = |dir: &PrivateQuarantine, name: &str, before: &Identity| -> Result<(), VerifiedSetError> {
                        match dir.entry(name)? {
                            Some(now) if same_inode(&now, before) && size(&now) == size(before) => Ok(()),
                            _ => Err(StageError::Changed.into()),
                        }
                    };
                    for (part, before) in parts.iter().zip(&seen) {
                        current()?;
                        root.is_child(&pending, &dir)?;
                        if part.staged {
                            arrived(root, &part.old, before)?;
                            root.move_new(&part.old, &dir, &part.name)?;
                        }
                        arrived(&dir, &part.name, before)?;
                    }
                    exact_count(&dir, count)?;
                    current()?;
                    root.is_child(&pending, &dir)?;
                    drop(dir);
                    root.move_new(&pending, root, &target)?;
                    let dir = root.child(&target)?;
                    for (part, before) in parts.iter().zip(&seen) {
                        arrived(&dir, &part.name, before)?;
                    }
                    exact_count(&dir, count)?;
                    current()?;
                }
                Ok(Recovery::ReadyToReauthorizeRecord)
            }
            (Record, Recovery::ReadyToReauthorizeRecord) => {
                let dir = child.as_ref().ok_or(BindingError::RecoveryRequired)?;
                dir.sync_names()?;
                root.sync_names()?;
                validate()?;
                current()?;
                let row = intent::record(&path, &entry, Location::Absent, Location::Exact(key), true)?;
                root.sync_names()?;
                current()?;
                validate()?;
                Ok(intent::reconcile(&row, Location::Absent, Location::Exact(key)))
            }
            _ => Err(BindingError::RecoveryRequired.into()),
        }
    }
}
