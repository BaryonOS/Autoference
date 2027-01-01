//! Bounded metadata preview. No folder name or stored record alone establishes validity.
use super::*;
use std::sync::Arc;

pub struct SavedCopy {
    app: PathBuf,
    root: Arc<PrivateQuarantine>,
    installed: PrivateQuarantine,
    stamps: Vec<Stamp>,
    plan: String,
    paths: Vec<PathBuf>,
    bytes: u64,
}

const PAGE_SIZE: usize = 128;

#[derive(Default)]
pub struct SavedCopyPage {
    pub copies: Vec<SavedCopy>,
    pub next_after: Option<String>,
    /// A folder on this page could not be read as a saved copy and is left out.
    pub unreadable: bool,
}

/// A saved part as the picker saw it. This only refuses early: `verify` reads
/// and hashes every part again.
struct Stamp {
    entry: Identity,
    changed: (i64, i64),
}

#[cfg(unix)]
fn changed(info: &Stat, _file: &std::fs::Metadata) -> (i64, i64) {
    (info.st_ctime as i64, info.st_ctime_nsec as i64)
}

/// Windows reports no change time here, so this is the time of the last write.
#[cfg(windows)]
fn changed(_info: &Identity, file: &std::fs::Metadata) -> (i64, i64) {
    (std::os::windows::fs::MetadataExt::last_write_time(file) as i64, 0)
}

#[cfg(unix)]
fn library(app: &Path) -> Result<(PrivateQuarantine, PrivateQuarantine), BindingError> {
    let path = app.join("local-models-v1").join(ROOT);
    if !path.is_absolute() || std::fs::canonicalize(&path).ok().as_deref() != Some(&path) {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    let parent = open_directory(app)?;
    let owner = fstat(&parent).map_err(|_| OwnershipError::Io)?;
    if owner.st_uid != geteuid().as_raw() || owner.st_mode & 0o022 != 0 {
        return Err(OwnershipError::UnsafeDirectory.into());
    }
    let store = open_child(&parent, "local-models-v1")?;
    let root = store.child(ROOT)?;
    Ok((store, root))
}

/// Both folders are held, with every folder above them, so none can be moved.
#[cfg(windows)]
fn library(app: &Path) -> Result<(PrivateQuarantine, PrivateQuarantine), BindingError> {
    let store = PrivateQuarantine::open(&app.join("local-models-v1"))?;
    let root = store.child(ROOT)?;
    Ok((store, root))
}

#[cfg(unix)]
fn place(app: &Path, _root: &PrivateQuarantine) -> PathBuf { app.join("local-models-v1").join(ROOT) }

#[cfg(windows)]
fn place(_app: &Path, root: &PrivateQuarantine) -> PathBuf { root.path().to_owned() }

/// A trusted native caller supplies the dedicated app directory after the
/// user requests the picker. Never create a directory during discovery.
pub fn saved_copies(
    app: &Path,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    after: Option<&str>,
) -> Result<SavedCopyPage, BindingError> {
    scan_copies(app, affirmative, deadline, cancel, after, false).map(|(page, _)| page)
}

/// Also report pending removal names. If a malformed installed name blocks
/// listing, expose only the recovery option and the unreadable warning.
pub fn saved_copies_with_pending(
    app: &Path,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    after: Option<&str>,
) -> Result<(SavedCopyPage, bool), BindingError> {
    scan_copies(app, affirmative, deadline, cancel, after, true)
}

fn scan_copies(
    app: &Path,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    after: Option<&str>,
    allow_recovery: bool,
) -> Result<(SavedCopyPage, bool), BindingError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    check(deadline, cancel)?;
    if after.is_some_and(|cursor| !lower_hex(cursor, 64)) {
        return Err(StageError::InvalidManifest.into());
    }
    // A first save that was refused for lack of budget leaves the library without this folder.
    let store = app.join("local-models-v1");
    if std::fs::symlink_metadata(&store).is_ok_and(|found| found.is_dir())
        && std::fs::symlink_metadata(store.join(ROOT)).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        return Ok((SavedCopyPage::default(), false));
    }
    let (_, root) = library(app)?;
    let path = place(app, &root);
    let root = Arc::new(root);
    let mut pending_removals = false;
    let mut malformed = false;
    let mut candidates = Vec::new();
    let mut remaining = 16384usize;
    root.each_name::<BindingError>(|name| {
        check(deadline, cancel)?;
        remaining = remaining.checked_sub(1).ok_or(StageError::StorageUnknown)?;
        pending_removals |= removal_plan(name).is_some();
        let Some(plan) = name.strip_prefix("installed-") else {
            return Ok(());
        };
        if !lower_hex(plan, 64) {
            if !allow_recovery { return Err(OwnershipError::UnsafeArtifact.into()); }
            malformed = true;
            return Ok(());
        }
        if after.is_none_or(|cursor| plan > cursor) {
            candidates.push(plan.to_owned());
        }
        Ok(())
    })?;
    if malformed {
        check(deadline, cancel)?;
        if !pending_removals { return Err(OwnershipError::UnsafeArtifact.into()); }
        return Ok((SavedCopyPage { unreadable: true, ..SavedCopyPage::default() }, true));
    }
    // Sort only bounded names. Retain at most one page of directory handles.
    candidates.sort_unstable();
    let next_after = (candidates.len() > PAGE_SIZE).then(|| candidates[PAGE_SIZE - 1].clone());
    candidates.truncate(PAGE_SIZE);
    let mut copies = Vec::with_capacity(candidates.len());
    let read = |plan: String| -> Result<Option<SavedCopy>, BindingError> {
        check(deadline, cancel)?;
        let name = format!("installed-{plan}");
        let child = root.child(&name)?;
        let mut count = 0;
        child.each_name::<BindingError>(|_| {
            check(deadline, cancel)?;
            count += 1;
            if count > MAX_PARTS {
                return Err(OwnershipError::UnsafeArtifact.into());
            }
            Ok(())
        })?;
        // An empty folder holds no copy to offer; skip it so it cannot hide the
        // other saved sets on this page. Nothing in it is trusted or reused.
        if count == 0 {
            return Ok(None);
        }
        let mut bytes = 0u64;
        let mut stamps = Vec::with_capacity(count);
        let mut paths = Vec::with_capacity(count);
        for i in 0..count {
            check(deadline, cancel)?;
            let part = part_name(i, count);
            let entry = child.entry(&part)?.ok_or(OwnershipError::UnsafeArtifact)?;
            if size(&entry) == 0 {
                return Err(OwnershipError::UnsafeArtifact.into());
            }
            bytes = bytes.checked_add(size(&entry)).ok_or(StageError::InvalidManifest)?;
            let place = path.join(&name).join(part);
            let file = std::fs::symlink_metadata(&place).map_err(|_| OwnershipError::Io)?;
            stamps.push(Stamp { changed: changed(&entry, &file), entry });
            paths.push(place);
        }
        Ok(Some(SavedCopy {
            app: app.to_owned(),
            root: root.clone(),
            installed: child,
            stamps,
            plan,
            paths,
            bytes,
        }))
    };
    let mut unreadable = false;
    for plan in candidates {
        match read(plan) {
            Ok(copy) => copies.extend(copy),
            Err(error @ BindingError::Ownership(OwnershipError::Staging(StageError::Cancelled | StageError::Deadline))) => return Err(error),
            // One odd folder must not hide the good copies. Nothing in it is offered.
            Err(_) => unreadable = true,
        }
    }
    check(deadline, cancel)?;
    Ok((SavedCopyPage { copies, next_after, unreadable }, pending_removals))
}

/// Retry previously approved deletions only. No installed copy is renamed.
pub fn resume_removals(app: &Path, affirmative: bool, deadline: Instant, cancel: &AtomicBool) -> Result<(), BindingError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    check(deadline, cancel)?;
    let (store, root) = library(app)?;
    #[cfg(unix)]
    let _lock = store.lock_names(true)?;
    #[cfg(windows)]
    let _lock = root.lock_store()?;
    store.is_child(ROOT, &root)?;
    let owner = JournaledQuarantine { path: place(app, &root), root };
    owner.finish_selected(None, deadline, cancel)
}

impl SavedCopy {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    /// Native selection only. Never send these paths to the renderer.
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Reject changes since the dialog before reading any selected content.
    pub fn check_selection(
        &self,
        files: &[File],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), BindingError> {
        check(deadline, cancel)?;
        let (store, root) = library(&self.app)?;
        let name = names(&self.plan).1;
        if files.len() != self.stamps.len() {
            return Err(StageError::Changed.into());
        }
        store.is_child(ROOT, &self.root).map_err(|_| StageError::Changed)?;
        root.is_child(&name, &self.installed).map_err(|_| StageError::Changed)?;
        for (i, (file, prior)) in files.iter().zip(&self.stamps).enumerate() {
            check(deadline, cancel)?;
            let part = part_name(i, files.len());
            let now = self.installed.observe(&part, file)?;
            let info = file.metadata().map_err(|_| OwnershipError::Io)?;
            if !same_inode(&prior.entry, &now)
                || size(&prior.entry) != size(&now)
                || prior.changed != changed(&now, &info)
            {
                return Err(StageError::Changed.into());
            }
            self.installed.validate(&part, file, size(&prior.entry))?;
        }
        check(deadline, cancel)?;
        Ok(())
    }

    /// Rebuild the local manifest from the approved retained handles and
    /// observations, then independently inspect the exact installed set.
    pub fn verify(
        &self,
        files: &[File],
        digests: &[String],
        budget: u64,
        affirmative: bool,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), VerifiedSetError> {
        if !affirmative {
            return Err(StageError::NotAuthorized.into());
        }
        check(deadline, cancel)?;
        let plan = manifest(files, digests)?;
        if plan.total_bytes() != self.bytes || plan.plan_sha256() != self.plan {
            return Err(StageError::Changed.into());
        }
        let (store, root) = library(&self.app)?;
        #[cfg(unix)]
        flock(&store.directory, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| OwnershipError::LockUnavailable)?;
        #[cfg(windows)]
        let _lock = root.lock_store()?;
        // Keeps writers out until the last comparison below.
        #[cfg(windows)]
        let _parts = (0..files.len())
            .map(|i| self.installed.open_read(&part_name(i, files.len()), self.bytes))
            .collect::<Result<Vec<_>, _>>()?;
        self.check_selection(files, deadline, cancel)?;
        store.is_child(ROOT, &self.root).map_err(|_| StageError::Changed)?;
        // Reading takes no space, so only this copy counts; an odd folder beside it does not matter.
        let storage = StorageBudget { free_bytes: Some(root.free_bytes()?), reserve_bytes: RESERVE, authorized_additional_bytes: budget };
        let owner = JournaledQuarantine { path: place(&self.app, &root), root };
        owner.inspect_installed(plan, storage, deadline, cancel)?;
        self.check_selection(files, deadline, cancel)?;
        Ok(())
    }

    /// Delete this saved copy and its records for good. Takes the copy itself,
    /// because Windows moves no folder that is still held. Every error except
    /// `RecoveryRequired` and, on Unix, `Io` means that this copy is unchanged.
    /// `RecoveryRequired` means that a removal of this model began and is not
    /// finished: it is no longer offered, and the next save or removal goes on.
    /// That includes a stop or the deadline once the copy has its removal name.
    pub fn remove(self, affirmative: bool, deadline: Instant, cancel: &AtomicBool) -> Result<(), BindingError> {
        if !affirmative {
            return Err(StageError::NotAuthorized.into());
        }
        check(deadline, cancel)?;
        let (store, root) = library(&self.app)?;
        // The same lock as in `lock_store`.
        #[cfg(unix)]
        let _lock = store.lock_names(true)?;
        #[cfg(windows)]
        let _lock = root.lock_store()?;
        store.is_child(ROOT, &self.root).map_err(|_| StageError::Changed)?;
        let owner = JournaledQuarantine { path: place(&self.app, &root), root };
        owner.finish_removals(&self.plan, deadline, cancel)?;
        let _names = owner.root.lock_names(true)?;
        // A journal that cannot be changed must refuse before the copy is.
        owner.records(&self.plan, false)?;
        let installed = names(&self.plan).1;
        let unchanged = || -> Result<(), BindingError> {
            owner.root.is_child(&installed, &self.installed)?;
            let count = self.stamps.len();
            // Refuses a part that is locked, and on Windows one that is open anywhere.
            let files = (0..count)
                .map(|i| self.installed.open_locked(&part_name(i, count), false, u64::MAX))
                .collect::<Result<Vec<_>, _>>()?;
            publication::exact_count(&self.installed, count)?;
            self.check_selection(&files, deadline, cancel)
        };
        unchanged().map_err(|error| match error {
            BindingError::Ownership(OwnershipError::UnsafeArtifact | OwnershipError::UnsafeDirectory) => StageError::Changed.into(),
            other => other,
        })?;
        let plan = self.plan.clone();
        drop(self);
        let moved = owner.root.move_new(&installed, &owner.root, &format!("{REMOVING}{plan}"));
        // Every part could be opened just now, so something else holds the folder.
        #[cfg(windows)]
        let moved = moved.map_err(|_| OwnershipError::LockUnavailable);
        moved?;
        owner.finish_removal(&plan, deadline, cancel).map_err(|_| BindingError::RecoveryRequired)
    }
}
