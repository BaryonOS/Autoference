//! Bounded metadata preview. No folder name or stored record alone establishes validity.
use super::*;
use std::sync::Arc;

pub struct SavedCopy {
    app: PathBuf,
    root: Arc<File>,
    installed: File,
    stamps: Vec<Stat>,
    plan: String,
    paths: Vec<PathBuf>,
    bytes: u64,
}

const PAGE_SIZE: usize = 128;

#[derive(Default)]
pub struct SavedCopyPage {
    pub copies: Vec<SavedCopy>,
    pub next_after: Option<String>,
}

fn library(app: &Path) -> Result<(File, File), BindingError> {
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
    let root = open_child(&store.directory, ROOT)?;
    Ok((store.directory, root.directory))
}

/// A trusted native caller supplies the dedicated app directory after the
/// user requests the picker. Never create a directory during discovery.
pub fn saved_copies(
    app: &Path,
    affirmative: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    after: Option<&str>,
) -> Result<SavedCopyPage, BindingError> {
    if !affirmative {
        return Err(StageError::NotAuthorized.into());
    }
    check(deadline, cancel)?;
    if after.is_some_and(|cursor| !lower_hex(cursor, 64)) {
        return Err(StageError::InvalidManifest.into());
    }
    let (_, root) = library(app)?;
    let path = app.join("local-models-v1").join(ROOT);
    let root = Arc::new(root);
    let mut scan = Dir::read_from(root.as_ref()).map_err(|_| OwnershipError::Io)?;
    let mut candidates = Vec::new();
    let mut remaining = 16384usize;
    while let Some(entry) = scan.read() {
        check(deadline, cancel)?;
        remaining = remaining.checked_sub(1).ok_or(StageError::StorageUnknown)?;
        let entry = entry.map_err(|_| OwnershipError::Io)?;
        let name = entry
            .file_name()
            .to_str()
            .map_err(|_| OwnershipError::UnsafeArtifact)?;
        let Some(plan) = name.strip_prefix("installed-") else {
            continue;
        };
        if !lower_hex(plan, 64) {
            return Err(OwnershipError::UnsafeArtifact.into());
        }
        if after.is_none_or(|cursor| plan > cursor) {
            candidates.push(plan.to_owned());
        }
    }
    // Sort only bounded names. Retain at most one page of directory handles.
    candidates.sort_unstable();
    let next_after = (candidates.len() > PAGE_SIZE).then(|| candidates[PAGE_SIZE - 1].clone());
    candidates.truncate(PAGE_SIZE);
    let mut copies = Vec::with_capacity(candidates.len());
    for plan in candidates {
        check(deadline, cancel)?;
        let name = format!("installed-{plan}");
        let child = open_child(&root, &name)?;
        let directory = private_directory(&child.directory)?;
        let mut members = Dir::read_from(&child.directory).map_err(|_| OwnershipError::Io)?;
        let mut count = 0;
        while let Some(member) = members.read() {
            check(deadline, cancel)?;
            let member = member.map_err(|_| OwnershipError::Io)?;
            if matches!(member.file_name().to_bytes(), b"." | b"..") {
                continue;
            }
            count += 1;
            if count > MAX_PARTS {
                return Err(OwnershipError::UnsafeArtifact.into());
            }
        }
        if count == 0 {
            return Err(OwnershipError::UnsafeArtifact.into());
        }
        let mut bytes = 0u64;
        let mut stamps = Vec::with_capacity(count);
        let mut paths = Vec::with_capacity(count);
        for i in 0..count {
            check(deadline, cancel)?;
            let part = part_name(i, count);
            let info = statat(&child.directory, part.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|_| OwnershipError::UnsafeArtifact)?;
            if !private_artifact(&info, &directory, u64::MAX) || info.st_size <= 0 {
                return Err(OwnershipError::UnsafeArtifact.into());
            }
            bytes = bytes
                .checked_add(info.st_size as u64)
                .ok_or(StageError::InvalidManifest)?;
            stamps.push(info);
            paths.push(path.join(&name).join(part));
        }
        copies.push(SavedCopy {
            app: app.to_owned(),
            root: root.clone(),
            installed: child.directory,
            stamps,
            plan,
            paths,
            bytes,
        });
    }
    check(deadline, cancel)?;
    Ok(SavedCopyPage { copies, next_after })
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
        let (_, root) = library(&self.app)?;
        let child = open_child(&root, &names(&self.plan).1)?;
        if files.len() != self.stamps.len()
            || !same_inode(&private_directory(&root)?, &private_directory(&self.root)?)
            || !same_inode(
                &private_directory(&child.directory)?,
                &private_directory(&self.installed)?,
            )
        {
            return Err(StageError::Changed.into());
        }
        for (i, (file, prior)) in files.iter().zip(&self.stamps).enumerate() {
            check(deadline, cancel)?;
            let info = fstat(file).map_err(|_| OwnershipError::Io)?;
            if !same_inode(prior, &info)
                || prior.st_size != info.st_size
                || prior.st_ctime != info.st_ctime
                || prior.st_ctime_nsec != info.st_ctime_nsec
            {
                return Err(StageError::Changed.into());
            }
            child.validate(&part_name(i, files.len()), file, prior.st_size as u64)?;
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
        flock(&store, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| OwnershipError::LockUnavailable)?;
        self.check_selection(files, deadline, cancel)?;
        if !same_inode(&private_directory(&root)?, &private_directory(&self.root)?) {
            return Err(StageError::Changed.into());
        }
        let storage = storage_budget(&root, &plan, budget, deadline, cancel)?;
        let transfer = plan.authorize(true, storage)?;
        let owner = JournaledQuarantine {
            root: PrivateQuarantine::from_directory(root)?,
            path: self.app.join("local-models-v1").join(ROOT),
        };
        let state =
            owner.publication_step(transfer, PublicationStep::Inspect, true, deadline, cancel)?;
        if state != Recovery::RecordedAndObserved {
            return Err(BindingError::RecoveryRequired.into());
        }
        self.check_selection(files, deadline, cancel)?;
        Ok(())
    }
}
