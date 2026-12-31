//! Native journal adapter. The artifact lock covers prefix readback,
//! generation acquisition, every durable checkpoint and the final commit.
use super::*;
use autoference_storage::model_journal::{self as journal, Checkpoint, JournalError, JournalKey, Session, State};
#[cfg(unix)]
use rustix::{fs::{open,mkdirat}, io::Errno};
use std::path::{Path, PathBuf};
pub mod publication;
pub mod local_copy;

#[cfg(windows)]
const ROOT: &str = autoference_windows_fs::QUARANTINE_DIRECTORY;
#[cfg(unix)]
const ROOT: &str = "model-quarantine-v1";
const DB: &str = "model-stage.sqlite3";
const SIDECARS: [&str;3] = ["model-stage.sqlite3-journal", "model-stage.sqlite3-wal", "model-stage.sqlite3-shm"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingError {
    Ownership(OwnershipError),
    Journal(JournalError),
    UnsafeJournal,
    RecoveryRequired,
}
impl From<OwnershipError> for BindingError {
    fn from(error: OwnershipError) -> Self { Self::Ownership(error) }
}
impl From<StageError> for BindingError {
    fn from(error: StageError) -> Self { OwnershipError::from(error).into() }
}
impl From<JournalError> for BindingError {
    fn from(error: JournalError) -> Self { Self::Journal(error) }
}

/// The ordered GGUF observation runs only on complete sets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerifiedSetError {
    Binding(BindingError),
    Observation(complete_set::ObserveSetError),
}

impl<T: Into<BindingError>> From<T> for VerifiedSetError {
    fn from(error: T) -> Self { Self::Binding(error.into()) }
}

/// The directory must have been selected by trusted native application
/// code, not by a renderer or a model provider. A canonical path is needed
/// by SQLite; descriptor checks preserve the app-owned directory boundary.
/// This does not sandbox a malicious same-UID process or filesystem.
pub struct JournaledQuarantine {
    root: PrivateQuarantine,
    path: PathBuf,
}

#[cfg(unix)]
fn open_directory(path: &Path) -> Result<File, BindingError> {
    Ok(File::from(open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW
        | OFlags::CLOEXEC, Mode::empty()).map_err(|_|BindingError::UnsafeJournal)?))
}
/// The folder while parts are gathered, and the finished one.
fn names(plan: &str) -> (String, String) {
    (format!(".pending-{plan}"), format!("installed-{plan}"))
}
fn key(ticket: &ArtifactTicket) -> Result<JournalKey, JournalError> {
    JournalKey::new(ticket.plan_sha256().into(), ticket.spec().expected_sha256.clone(), ticket.spec().bytes)
}
fn mode(ticket: &ArtifactTicket, cp: &Checkpoint) -> Result<StagingMode, BindingError> {
    match (cp.offset, &cp.prefix_sha256) {
        (0,None) => Ok(StagingMode::Fresh),
        (offset,Some(digest)) if offset>0 && offset<ticket.spec().bytes => Ok(StagingMode::Resume(ResumeCheckpoint {
            plan_sha256:ticket.plan_sha256().into(), repository:ticket.repository().into(),
            revision:ticket.revision().into(), spec:ticket.spec().clone(), offset, prefix_sha256:digest.clone(),
        })),
        _ => Err(BindingError::RecoveryRequired),
    }
}

impl JournaledQuarantine {
    #[cfg(windows)]
    pub fn provision(parent: &Path) -> Result<Self, BindingError> {
        let root = PrivateQuarantine::provision(parent)?;
        let path = root.path().to_owned();
        let owner = Self { root, path };
        owner.journal_path(false)?;
        Ok(owner)
    }

    /// Provision one fixed child below a trusted, already private native app
    /// data directory. No renderer path and no chmod/repair of existing
    /// directories; reject symlinks, mismatched ownership or device boundaries.
    #[cfg(unix)]
    pub fn provision(parent: &Path) -> Result<Self, BindingError> {
        if !parent.is_absolute() { return Err(BindingError::UnsafeJournal); }
        let parent_fd=open_directory(parent)?;
        let parent_stat=private_directory(&parent_fd)?;
        let canonical=std::fs::canonicalize(parent).map_err(|_|BindingError::UnsafeJournal)?;
        let canonical_stat=private_directory(&open_directory(&canonical)?)?;
        if !same_inode(&parent_stat,&canonical_stat) { return Err(BindingError::UnsafeJournal); }
        match mkdirat(&parent_fd,ROOT,Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(Errno::EXIST) => {},
            Err(_) => return Err(BindingError::UnsafeJournal),
        }
        let fd=openat(&parent_fd,ROOT,OFlags::RDONLY|OFlags::DIRECTORY|
            OFlags::NOFOLLOW|OFlags::CLOEXEC,Mode::empty()).map_err(|_|BindingError::UnsafeJournal)?;
        let file=File::from(fd);
        let stat=private_directory(&file)?;
        if stat.st_dev!=parent_stat.st_dev { return Err(BindingError::UnsafeJournal); }
        fsync(&file).map_err(|_|BindingError::UnsafeJournal)?;
        fsync(&parent_fd).map_err(|_|BindingError::UnsafeJournal)?;
        let owner=Self {root:PrivateQuarantine::from_directory(file)?,path:canonical.join(ROOT)};
        owner.journal_path(false)?;
        Ok(owner)
    }

    /// The tests name the private folder itself, as on Unix.
    #[cfg(all(test, windows))]
    fn from_trusted_directory(path: &Path) -> Result<Self, BindingError> {
        Self::provision(path.parent().ok_or(BindingError::UnsafeJournal)?)
    }

    #[cfg(unix)]
    pub fn from_trusted_directory(path: &Path) -> Result<Self, BindingError> {
        if !path.is_absolute() { return Err(BindingError::UnsafeJournal); }
        let root = PrivateQuarantine::from_directory(open_directory(path)?)?;
        let path = std::fs::canonicalize(path).map_err(|_|BindingError::UnsafeJournal)?;
        let owner = Self { root, path };
        owner.journal_path(false)?;
        Ok(owner)
    }

    fn entry(&self, name: &str) -> Result<Option<Identity>, BindingError> {
        self.root.entry(name).map_err(|_| BindingError::UnsafeJournal)
    }

    // Interruption can leave a synced private file before SQLite commits
    // its first schema. Never infer that a nonempty file is disposable.
    fn uninitialized(&self, db: &Identity, sidecars: [&str; 3]) -> Result<bool, BindingError> {
        if size(db) != 0 {
            return Ok(false);
        }
        for sidecar in sidecars {
            if self.entry(sidecar)?.is_some() {
                return Err(BindingError::UnsafeJournal);
            }
        }
        Ok(true)
    }

    /// Keep others from putting a finished model in place meanwhile, and
    /// refuse when that already happened or started for this plan.
    fn guard_fresh(&self, plan: &str) -> Result<File, BindingError> {
        let lock = self.root.lock_names(false)?;
        let (pending, installed) = names(plan);
        if self.root.present(&pending)? || self.root.present(&installed)? {
            return Err(BindingError::RecoveryRequired);
        }
        Ok(lock)
    }

    fn journal_path(&self, create: bool) -> Result<(PathBuf,bool), BindingError> {
        self.checked_database(DB,SIDECARS,create)
    }

    fn checked_database(&self, name:&str, sidecars:[&str;3], create:bool) -> Result<(PathBuf,bool), BindingError> {
        if !self.root.is_at(&self.path) { return Err(BindingError::UnsafeJournal); }
        let mut exists=self.entry(name)?.is_some();
        for sidecar in sidecars {
            if self.entry(sidecar)?.is_some() && !exists {
                return Err(BindingError::UnsafeJournal);
            }
        }
        if create && !exists {
            self.root.create(name).map_err(|_|BindingError::UnsafeJournal)?;
            exists=self.entry(name)?.is_some();
            if !exists { return Err(BindingError::UnsafeJournal); }
        }
        Ok((self.path.join(name),exists))
    }

    fn database_identity(&self) -> Result<Identity, BindingError> {
        if !self.journal_path(false)?.1 { return Err(BindingError::UnsafeJournal); }
        self.entry(DB)?.ok_or(BindingError::UnsafeJournal)
    }

    fn verify_database(&self, expected: &Identity) -> Result<(), BindingError> {
        if !same_inode(expected,&self.database_identity()?) {
            return Err(BindingError::UnsafeJournal);
        }
        Ok(())
    }

    /// Requires a new explicitly approved artifact ticket. Fresh never
    /// opens or replaces an existing stage; failure leaves the owned bytes.
    pub fn begin(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<JournaledStage<'_>,BindingError> {
        check(deadline,cancel)?;
        self.journal_path(false)?;
        self.root.check_space(ticket.spec().bytes,ticket.reserve_bytes())?;
        let _namespace=self.guard_fresh(ticket.plan_sha256())?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire(ticket,StagingMode::Fresh)?;
        stage.observe_prefix(deadline,cancel)?;
        let (path,_)=self.journal_path(true)?;
        check(deadline,cancel)?;
        let database=self.database_identity()?;
        let session=journal::begin(&path,key,true)?;
        self.verify_database(&database)?;
        Ok(JournaledStage { owner:self,stage,session,offset:0,database })
    }

    /// Resume is separately authorized by a new ticket. Acquire the actual
    /// file lock before consulting the journal. Empty pending prefixes are
    /// resumable; missing records, orphan bytes and changed prefixes are not.
    pub fn resume(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<JournaledStage<'_>,BindingError> {
        check(deadline,cancel)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire_impl(ticket,StagingMode::Fresh,false)?;
        let (path,exists)=self.journal_path(false)?;
        if !exists { return Err(BindingError::RecoveryRequired); }
        let database=self.database_identity()?;
        let entry=journal::load_for_recovery(&path,&key,true)?.ok_or(BindingError::RecoveryRequired)?;
        self.verify_database(&database)?;
        if entry.state!=State::Pending { return Err(BindingError::RecoveryRequired); }
        stage.mode=mode(&stage.ticket,&entry.checkpoint)?;
        stage.observe_prefix(deadline,cancel)?;
        check(deadline,cancel)?;
        self.verify_database(&database)?;
        let session=journal::resume_entry(&path,key,&entry,true)?;
        self.verify_database(&database)?;
        Ok(JournaledStage { owner:self,stage,session,offset:entry.checkpoint.offset,database })
    }

    /// Recover an empty, already owned orphan left before the initial journal
    /// transaction. The new ticket is explicit authorization. A pre-existing
    /// journal record (including discarded/verified) is never overwritten.
    pub fn recover_empty_orphan(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<JournaledStage<'_>,BindingError> {
        check(deadline,cancel)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire_impl(ticket,StagingMode::Fresh,false)?;
        stage.observe_prefix(deadline,cancel)?;
        stage.file.sync_all().map_err(|_|StageError::Io)?;
        self.root.sync_names()?;
        let (path,_)=self.journal_path(true)?;
        let database=self.database_identity()?;
        check(deadline,cancel)?;
        let session=journal::begin(&path,key,true)?;
        self.verify_database(&database)?;
        Ok(JournaledStage {owner:self,stage,session,offset:0,database})
    }

    /// Acquire a bounded, exact recovery preview under the physical lock.
    /// No tail bytes are discarded until the separately affirmative confirm
    /// step. The non-cloneable preview owns the same locked file; dropping it
    /// releases the lock and makes no truncation.
    pub fn prepare_pending_tail(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<PendingTailRecovery<'_>,BindingError> {
        check(deadline,cancel)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire_impl(ticket,StagingMode::Fresh,false)?;
        let (path,exists)=self.journal_path(false)?;
        if !exists { return Err(BindingError::RecoveryRequired); }
        let database=self.database_identity()?;
        let entry=journal::load_for_recovery(&path,&key,true)?.ok_or(BindingError::RecoveryRequired)?;
        self.verify_database(&database)?;
        if entry.state!=State::Pending { return Err(BindingError::RecoveryRequired); }
        let before=stamp(&stage.file)?;
        if before.bytes<=entry.checkpoint.offset || before.bytes>=stage.ticket.spec().bytes {
            return Err(BindingError::RecoveryRequired);
        }
        verify_prefix_for_tail(&mut stage,&entry.checkpoint,&before,deadline,cancel)?;
        Ok(PendingTailRecovery { owner:self,stage,key,entry,database,before,restart:false })
    }

    /// Recover a complete, still-pending artifact after interruption before
    /// the final journal commit. Require both the old prefix and exact full
    /// digest, sync and read back under the exclusive lock. No truncation,
    /// network, publication, deletion, or recovery of an incomplete tail.
    pub fn recover_complete(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<StagedArtifact,BindingError> {
        self.read_complete(ticket,State::Pending,false,deadline,cancel)?.map_err(|_|StageError::HashMismatch.into())
    }

    /// Reacquire one verified part with a fresh ticket after losing the
    /// original handle. The journal alone never establishes content identity.
    /// The returned file retains the lock for ordered complete-set checks.
    pub fn reopen_verified(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<StagedArtifact,BindingError> {
        self.read_complete(ticket,State::VerifiedBytes,false,deadline,cancel)?.map_err(|_|StageError::HashMismatch.into())
    }

    /// Recover the entire approved plan in canonical order after restart.
    /// Retain all exclusive locks through a single shared GGUF observation.
    /// This grants no permission to install or execute the model.
    pub fn observe_verified_set(&self,transfer:AuthorizedModelTransfer,affirmative:bool,
        deadline:Instant,cancel:&AtomicBool)->Result<complete_set::ObservedStagedSet,VerifiedSetError> {
        self.collect_set(transfer,affirmative,None,deadline,cancel,|ticket,_| {
            Ok(self.root.acquire_impl(ticket,StagingMode::Fresh,false)?.file)
        })
    }

    // Both recovery and transfer keep the original descriptors through observation.
    pub(crate) fn collect_set<E:From<VerifiedSetError>>(&self,transfer:AuthorizedModelTransfer,
        affirmative:bool,action_count:Option<usize>,deadline:Instant,cancel:&AtomicBool,
        mut acquire:impl FnMut(ArtifactTicket,u64)->Result<File,E>)
        ->Result<complete_set::ObservedStagedSet,E> {
        self.collect_at(transfer,affirmative,action_count,deadline,cancel,|ticket,total| {
            let name=leaf(&ticket);
            Ok((&self.root,name,acquire(ticket,total)?))
        })
    }

    fn collect_at<'a,E:From<VerifiedSetError>>(&'a self,transfer:AuthorizedModelTransfer,
        affirmative:bool,action_count:Option<usize>,deadline:Instant,cancel:&AtomicBool,
        mut acquire:impl FnMut(ArtifactTicket,u64)->Result<(&'a PrivateQuarantine,String,File),E>)
        ->Result<complete_set::ObservedStagedSet,E> {
        let binding:fn(StageError)->VerifiedSetError=VerifiedSetError::from;
        if !affirmative {return Err(binding(StageError::NotAuthorized).into());}
        if action_count.is_some_and(|count|count!=transfer.manifest.parts().len()) {
            return Err(binding(StageError::InvalidManifest).into());
        }
        check(deadline,cancel).map_err(binding)?;
        let reserve=transfer.reserve_bytes;
        self.root.check_space(0,reserve).map_err(VerifiedSetError::from)?;
        let mut database=if action_count.is_none() || self.journal_path(false).map_err(VerifiedSetError::from)?.1 {
            Some(self.database_identity().map_err(VerifiedSetError::from)?)
        } else {None};
        let path=self.path.join(DB);
        let manifest=transfer.manifest.clone();
        let mut files=Vec::with_capacity(manifest.parts().len());
        let mut keys=Vec::with_capacity(manifest.parts().len());
        let mut records=Vec::with_capacity(manifest.parts().len());
        for ticket in transfer.into_tickets() {
            check(deadline,cancel).map_err(binding)?;
            keys.push(key(&ticket).map_err(VerifiedSetError::from)?);
            let bytes=ticket.spec().bytes;
            let (directory,name,file)=acquire(ticket,manifest.total_bytes())?;
            check(deadline,cancel).map_err(binding)?;
            if let Some(expected)=&database {
                self.verify_database(expected).map_err(VerifiedSetError::from)?;
            } else {
                database=Some(self.database_identity().map_err(VerifiedSetError::from)?);
            }
            let before=stamp(&file).map_err(binding)?;
            if before.bytes!=bytes {return Err(VerifiedSetError::from(BindingError::RecoveryRequired).into());}
            records.push((directory,name,before));
            files.push(file);
        }
        let database=database.ok_or(VerifiedSetError::from(BindingError::UnsafeJournal))?;
        let observe=||->Result<_,VerifiedSetError> {
            self.verify_database(&database)?;
            let entries=journal::verified_snapshot(&path,&keys,true)?;
            self.verify_database(&database)?;
            let observed=complete_set::ObservedStagedSet::observe_locked(manifest,files,deadline,cancel)
                .map_err(VerifiedSetError::Observation)?;
            for (file,(directory,name,before)) in observed.files().zip(records) {
                check(deadline,cancel)?;
                directory.validate(&name,file,before.bytes)?;
                if stamp(file)?!=before {return Err(StageError::Changed.into());}
            }
            self.verify_database(&database)?;
            if journal::verified_snapshot(&path,&keys,true)?!=entries {
                return Err(JournalError::Conflict.into());
            }
            self.verify_database(&database)?;
            self.root.check_space(0,reserve)?;
            check(deadline,cancel)?;
            Ok(observed)
        };
        observe().map_err(E::from)
    }

    // With `offer_tail`, a full-size pending stage whose journaled prefix
    // still verifies but whose full digest does not is returned locked as
    // the ordinary tail-repair preview instead of being dropped (issue 336).
    fn read_complete(&self,ticket: ArtifactTicket,expected:State,offer_tail:bool,deadline:Instant,
        cancel:&AtomicBool) -> Result<Result<StagedArtifact,PendingTailRecovery<'_>>,BindingError> {
        check(deadline,cancel)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire_impl(ticket,StagingMode::Fresh,false)?;
        let (path,exists)=self.journal_path(false)?;
        if !exists { return Err(BindingError::RecoveryRequired); }
        let database=self.database_identity()?;
        let entry=journal::load_for_recovery(&path,&key,true)?.ok_or(BindingError::RecoveryRequired)?;
        self.verify_database(&database)?;
        let repair=match (entry.state,expected) {
            (State::Pending,State::Pending)=>true,
            (State::VerifiedBytes,State::VerifiedBytes)=>false,
            _=>return Err(BindingError::RecoveryRequired),
        };
        let spec=stage.ticket.spec().clone();
        check(deadline,cancel)?;
        self.root.check_space(0,stage.ticket.reserve_bytes())?;
        if repair {
            stage.file.sync_all().map_err(|_|StageError::Io)?;
        }
        let before=stamp(&stage.file)?;
        if before.bytes!=spec.bytes { return Err(BindingError::RecoveryRequired); }
        let mut buffer=vec![0;CHUNK];
        // Verified entries have a full-length prefix equal to the pinned
        // digest. Hash them exactly once during this readback.
        if let Some(prefix)=entry.checkpoint.prefix_sha256.as_deref().filter(|_|repair) {
            if digest_prefix(&mut stage.file,entry.checkpoint.offset,&mut buffer,deadline,cancel)?!=prefix {
                return Err(StageError::ResumeMismatch.into());
            }
        }
        let exact=digest_prefix(&mut stage.file,spec.bytes,&mut buffer,deadline,cancel)?==spec.expected_sha256;
        if !exact && offer_tail && repair && entry.checkpoint.offset<spec.bytes && stamp(&stage.file)?==before {
            return Ok(Err(PendingTailRecovery { owner:self,stage,key,entry,database,before,restart:false }));
        }
        if !exact || stamp(&stage.file)?!=before {
            return Err(StageError::HashMismatch.into());
        }
        stage.root.validate(&stage.name,&stage.file,spec.bytes)?;
        stage.file.seek(SeekFrom::Start(0)).map_err(|_|StageError::Io)?;
        check(deadline,cancel)?;
        self.verify_database(&database)?;
        if repair {
            self.root.check_space(0,stage.ticket.reserve_bytes())?;
            let session=journal::resume_entry(&path,key,&entry,true)?;
            self.verify_database(&database)?;
            check(deadline,cancel)?;
            session.mark_verified(spec.bytes,&spec.expected_sha256)?;
        } else {
            if journal::load(&path,&key)?.as_ref()!=Some(&entry) {
                return Err(JournalError::Conflict.into());
            }
        }
        self.verify_database(&database)?;
        self.root.check_space(0,stage.ticket.reserve_bytes())?;
        stage.root.validate(&stage.name,&stage.file,spec.bytes)?;
        if stamp(&stage.file)?!=before {return Err(StageError::Changed.into());}
        check(deadline,cancel)?;
        Ok(Ok(StagedArtifact { file:stage.file,spec,plan_sha256:stage.ticket.plan_sha256 }))
    }
}

fn verify_prefix_for_tail(stage:&mut LockedStage<'_>,cp:&Checkpoint,before:&Stamp,
    deadline:Instant,cancel:&AtomicBool) -> Result<(),BindingError> {
    check(deadline,cancel)?;
    if &stamp(&stage.file)?!=before { return Err(StageError::Changed.into()); }
    if let Some(prefix)=cp.prefix_sha256.as_deref() {
        let mut buffer=vec![0;CHUNK];
        if digest_prefix(&mut stage.file,cp.offset,&mut buffer,deadline,cancel)?!=prefix {
            return Err(StageError::ResumeMismatch.into());
        }
    }
    if &stamp(&stage.file)?!=before { return Err(StageError::Changed.into()); }
    stage.root.validate(&stage.name,&stage.file,stage.ticket.spec().bytes)?;
    Ok(())
}

/// The exact observed tail and checkpoint are held with the exclusive
/// physical lock while the native caller previews the discarded byte count.
/// Confirmation cannot apply to a different generation, inode or file stamp.
pub struct PendingTailRecovery<'a> {
    owner: &'a JournaledQuarantine,
    stage: LockedStage<'a>,
    key: JournalKey,
    entry: journal::Entry,
    database: Identity,
    before: Stamp,
    restart: bool,
}
impl<'a> PendingTailRecovery<'a> {
    pub fn discarded_bytes(&self) -> u64 { self.before.bytes-self.resume_offset() }
    pub fn resume_offset(&self) -> u64 { if self.restart { 0 } else { self.entry.checkpoint.offset } }

    /// The journaled prefix proves what the stage holds, not that the source
    /// still begins with it. When the approved source does not, keeping the
    /// prefix could never verify: offer to discard the whole stage instead.
    pub fn restart_unless_prefix_of(&mut self,source:&mut File,deadline:Instant,cancel:&AtomicBool)
        -> Result<(),BindingError> {
        let cp=&self.entry.checkpoint;
        if let Some(prefix)=cp.prefix_sha256.as_deref() {
            let mut buffer=vec![0;CHUNK];
            self.restart=match digest_prefix(source,cp.offset,&mut buffer,deadline,cancel) {
                Ok(digest)=>digest!=prefix,
                // A source shorter than the prefix cannot begin with it either.
                Err(StageError::Changed)=>true,
                Err(error)=>return Err(error.into()),
            };
        }
        Ok(())
    }

    pub fn confirm(self,affirmative:bool,deadline:Instant,cancel:&AtomicBool)
        -> Result<JournaledStage<'a>,BindingError> {
        if !affirmative { return Err(JournalError::NotAuthorized.into()); }
        let Self {owner,mut stage,key,entry,database,before,restart}=self;
        let empty=Checkpoint::empty();
        check(deadline,cancel)?;
        owner.verify_database(&database)?;
        let (path,_)=owner.journal_path(false)?;
        let current=journal::load_for_recovery(&path,&key,true)?.ok_or(BindingError::RecoveryRequired)?;
        if current!=entry { return Err(JournalError::Conflict.into()); }
        verify_prefix_for_tail(&mut stage,&entry.checkpoint,&before,deadline,cancel)?;
        owner.verify_database(&database)?;
        let mut session=journal::resume_entry(&path,key,&entry,true)?;
        // Journal first, then truncate; see `Session::rewind`.
        if restart { session.rewind()?; }
        let cp=if restart { &empty } else { &entry.checkpoint };
        session.while_current(|| {
            owner.verify_database(&database)?;
            check(deadline,cancel)?;
            if stamp(&stage.file)?!=before { return Err(StageError::Changed.into()); }
            stage.file.set_len(cp.offset).map_err(|_|BindingError::from(StageError::Io))
        })??;
        stage.file.sync_all().map_err(|_|StageError::Io)?;
        stage.mode=mode(&stage.ticket,cp)?;
        stage.observe_prefix(deadline,cancel)?;
        Ok(JournaledStage {owner,stage,session,offset:cp.offset,database})
    }
}

/// No mutable file or journal lease is exposed to the transport. The
/// returned StagedArtifact retains the same locked descriptor, not an
/// installation or execution authorization.
pub struct JournaledStage<'a> {
    owner: &'a JournaledQuarantine,
    stage: LockedStage<'a>,
    session: Session,
    offset: u64,
    database: Identity,
}
impl JournaledStage<'_> {
    pub fn ticket(&self) -> &ArtifactTicket { &self.stage.ticket }
    pub fn offset(&self) -> u64 { self.offset }

    /// Check the current owned filesystem before starting a native request.
    /// Rechecked again before each write; not a hard reservation against
    /// unrelated disk users. The reserve was bound to the approved ticket.
    pub fn check_storage(&self)->Result<(),BindingError> {
        self.stage.root.validate(&self.stage.name,&self.stage.file,self.stage.ticket.spec().bytes)?;
        self.owner.verify_database(&self.database)?;
        self.session.ensure_current()?;
        let remaining=self.stage.ticket.spec().bytes.checked_sub(self.offset)
            .ok_or(StageError::ResumeMismatch)?;
        self.owner.root.check_capacity(&self.stage.file,remaining,self.stage.ticket.reserve_bytes())?;
        Ok(())
    }

    pub fn stage<R:Read,P:FnMut(u64,u64)>(self,source:&mut R,deadline:Instant,cancel:&AtomicBool,progress:P)
        -> Result<StagedArtifact,BindingError> {
        self.stage_with_interval(source,deadline,cancel,progress,CHECKPOINT_INTERVAL)
    }

    #[cfg(test)]
    pub(crate) fn stage_fixture_prefix(self, prefix:&[u8], deadline:Instant, cancel:&AtomicBool)
        -> Result<StagedArtifact,BindingError> {
        self.stage_with_interval(&mut std::io::Cursor::new(prefix), deadline, cancel, |_,_|{}, prefix.len() as u64)
    }

    fn stage_with_interval<R:Read,P:FnMut(u64,u64)>(self,source:&mut R,deadline:Instant,cancel:&AtomicBool,progress:P,interval:u64)
        -> Result<StagedArtifact,BindingError> {
        self.stage_with_writer(source,deadline,cancel,progress,interval,&mut |file,bytes| file.write_all(bytes))
    }

    fn stage_with_writer<R:Read,P:FnMut(u64,u64)>(self,source:&mut R,deadline:Instant,cancel:&AtomicBool,
        progress:P,interval:u64,write_chunk:&mut dyn FnMut(&mut File,&[u8])->std::io::Result<()>)
        -> Result<StagedArtifact,BindingError> {
        let Self { owner,stage,session,database,.. }=self;
        owner.verify_database(&database)?;
        session.ensure_current()?;
        // The two sequential callbacks share the last durable checkpoint.
        let session=std::cell::RefCell::new(session);
        let mut rejected=None;
        let mut write_refusal=None;
        let result=stage.stage_with_writer(source,deadline,cancel,progress,|cp| {
            let committed=owner.verify_database(&database).and_then(|_|{
                session.borrow_mut().checkpoint(Checkpoint { offset:cp.offset,prefix_sha256:Some(cp.prefix_sha256.clone()) })?;
                owner.verify_database(&database)
            });
            match committed { Ok(())=>true, Err(error)=>{ rejected=Some(error); false } }
        },interval,&mut |file,bytes| {
            let write=session.borrow_mut().while_current(|| {
                owner.verify_database(&database)?;
                check(deadline,cancel)?;
                Ok::<_,BindingError>(write_chunk(file,bytes))
            }).map_err(BindingError::from).and_then(|r|r);
            match write {
                Ok(result)=>result,
                Err(error)=>{
                    write_refusal=Some(error);
                    Err(std::io::Error::other("journal refused artifact write"))
                }
            }
        });
        if let Some(error)=rejected.or(write_refusal) { return Err(error); }
        let verified=result?;
        owner.verify_database(&database)?;
        session.into_inner().mark_verified(verified.spec().bytes,&verified.spec().expected_sha256)?;
        owner.verify_database(&database)?;
        Ok(verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::{Fixture,folder,link,unlink,ticket,deadline,sha,serial_fixture};
    use std::{fs,io::Cursor};
    #[cfg(unix)]
    use std::os::unix::fs::{symlink,PermissionsExt};
    #[cfg(unix)]
    mod process_contention;
    mod publication_steps;
    mod local_copy;
    fn entry(owner:&JournaledQuarantine) -> journal::Entry {
        journal::load(&owner.path.join(DB),&key(&ticket()).unwrap()).unwrap().unwrap()
    }
    #[test]
    fn exact_checkpoint_resumes_and_commits_under_same_lock() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        assert!(matches!(q.resume(ticket(),deadline(),&c),Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
        assert!(s.stage_with_interval(&mut Cursor::new(b"abc"),deadline(),&c,|_,_|{},2).is_err());
        let e=entry(&q);
        assert_eq!(e.checkpoint,Checkpoint {offset:3,prefix_sha256:Some(sha(b"abc"))});
        let s=q.resume(ticket(),deadline(),&c).unwrap();
        assert_eq!(s.offset(),3);
        let verified=s.stage(&mut Cursor::new(b"def"),deadline(),&c,|_,_|{}).unwrap();
        assert_eq!(entry(&q).state,State::VerifiedBytes);
        assert!(matches!(q.resume(ticket(),deadline(),&c),Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
        drop(verified);
    }
    #[test]
    fn empty_pending_resume_and_unjournaled_tail_fail_closed() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        drop(q.begin(ticket(),deadline(),&c).unwrap());
        let s=q.resume(ticket(),deadline(),&c).unwrap();
        assert_eq!(s.offset(),0);
        assert!(s.stage(&mut Cursor::new(b"abc"),deadline(),&c,|_,_|{}).is_err());
        assert_eq!(entry(&q).checkpoint,Checkpoint::empty());
        assert!(q.resume(ticket(),deadline(),&c).is_err());
        assert!(q.recover_complete(ticket(),deadline(),&c).is_err());
        assert_eq!(fs::read(f.root.join(leaf(&ticket()))).unwrap(),b"abc");
    }
    #[test]
    fn complete_pending_bytes_are_reverified_after_interruption() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let mut s=q.begin(ticket(),deadline(),&c).unwrap();
        s.stage.file.write_all(b"abcdef").unwrap();
        s.stage.file.sync_all().unwrap();
        drop(s);
        let v=q.recover_complete(ticket(),deadline(),&c).unwrap();
        assert_eq!(v.spec().expected_sha256,sha(b"abcdef"));
        assert_eq!(entry(&q).state,State::VerifiedBytes);
    }
    #[test]
    fn verified_bytes_survive_restart_with_fresh_authorization_and_lock() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let c=AtomicBool::new(false);
        let original={
            let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
            let s=q.begin(ticket(),deadline(),&c).unwrap();
            drop(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}).unwrap());
            entry(&q)
        };
        let reopened=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        assert!(matches!(reopened.recover_complete(ticket(),deadline(),&c),Err(BindingError::RecoveryRequired)));
        let artifact=reopened.reopen_verified(ticket(),deadline(),&c).unwrap();
        assert_eq!(entry(&reopened),original);
        assert!(matches!(reopened.resume(ticket(),deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
        let mut contents=Vec::new();
        artifact.into_file().read_to_end(&mut contents).unwrap();
        assert_eq!(contents,b"abcdef");
    }

    #[test]
    fn reopened_gguf_retains_the_original_ordered_publication_identity() {
        let _serial=serial_fixture();
        let f=Fixture::new();
        let c=AtomicBool::new(false);
        let bytes=complete_set::synthetic_gguf(None);
        let manifest=PinnedModelManifest::new("example/fixture".into(),"a".repeat(40),
            vec![ArtifactSpec {filename:"sample.gguf".into(),bytes:bytes.len() as u64,
                expected_sha256:sha(&bytes)}]).unwrap();
        let fresh=||manifest.clone().authorize(true,StorageBudget { free_bytes:Some(1024),
            reserve_bytes:0,authorized_additional_bytes:1024 }).unwrap().into_tickets().pop().unwrap();
        let observe=|part|complete_set::verify_complete_set(&manifest,vec![part],deadline(),&c)
            .unwrap().observe_publication(true,deadline(),&c).unwrap();
        let original={
            let owner=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
            let staged=owner.begin(fresh(),deadline(),&c).unwrap()
                .stage(&mut Cursor::new(bytes),deadline(),&c,|_,_|{}).unwrap();
            observe(staged).key().clone()
        };
        let owner=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let recovered=observe(owner.reopen_verified(fresh(),deadline(),&c).unwrap());
        assert_eq!(recovered.key(),&original);
        assert!(matches!(owner.reopen_verified(fresh(),deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
    }

    fn split_fixture()->([Vec<u8>;2],PinnedModelManifest) {
        let bytes=[complete_set::synthetic_gguf(Some(0)),complete_set::synthetic_gguf(Some(1))];
        let manifest=PinnedModelManifest::new("example/fixture".into(),"a".repeat(40),
            bytes.iter().enumerate().rev().map(|(i,b)| ArtifactSpec {
                filename:format!("fixture-{:05}-of-00002.gguf",i+1),
                bytes:b.len() as u64,expected_sha256:sha(b),
            }).collect()).unwrap();
        (bytes,manifest)
    }

    #[test]
    fn set_transfer_preserves_observer_stops_and_integrity_failures() {
        use crate::hub_artifacts::transfer::journaled::{SetTransferError,TransferError};
        use complete_set::ObserveSetError;
        use journal::publication::{ObservationError,PublicationObservationError};
        let observed=|cause|VerifiedSetError::Observation(ObserveSetError::Observe(
            PublicationObservationError::Observe(cause)));
        for (stage,observer,stop) in [
            (StageError::Cancelled,ObservationError::Cancelled,TransferError::Cancelled),
            (StageError::Deadline,ObservationError::Deadline,TransferError::Deadline),
        ] {
            for error in [stage.into(),VerifiedSetError::Observation(ObserveSetError::Staging(stage)),observed(observer)] {
                assert_eq!(SetTransferError::from(error),SetTransferError::Transfer(stop));
            }
        }
        for error in [StageError::HashMismatch.into(),observed(ObservationError::Topology)] {
            assert_eq!(SetTransferError::from(error),SetTransferError::Verification(error));
        }
    }

    #[test]
    fn download_set_checks_every_decision_and_stops_before_the_next_request() {
        use crate::hub_artifacts::transfer::journaled::{download_set_with,PartAction::*,SetTransferError,TransferError};
        let _serial=serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let (bytes,manifest)=split_fixture();
        let plan=||manifest.clone().authorize(true,StorageBudget { free_bytes:Some(1024),
            reserve_bytes:0,authorized_additional_bytes:1024 }).unwrap();
        let refuse=|actions:&[_],approved,until|download_set_with(&q,plan(),actions,approved,until,&c,
            |_,_|panic!("unexpected progress"),|_,_|panic!("unexpected request")).err().unwrap();
        let denied=|cause:StageError|SetTransferError::Verification(cause.into());
        assert_eq!(refuse(&[Fresh,Fresh],false,deadline()),denied(StageError::NotAuthorized));
        assert_eq!(refuse(&[Fresh],true,deadline()),denied(StageError::InvalidManifest));
        assert_eq!(refuse(&[Fresh,Fresh,Fresh],true,deadline()),denied(StageError::InvalidManifest));
        assert_eq!(refuse(&[Fresh,Fresh],true,Instant::now()),SetTransferError::Transfer(TransferError::Deadline));
        refuse(&[Resume,Fresh],true,deadline());
        refuse(&[ReuseVerified,Fresh],true,deadline());
        assert_eq!(fs::read_dir(&f.root).unwrap().count(),0);

        let until=deadline();
        let result=download_set_with(&q,plan(),&[Fresh,Fresh],true,until,&c,|_,_|{},|stage,report|{
            assert_eq!(stage.ticket().spec().expected_sha256,sha(&bytes[0]));
            let part=stage.stage(&mut Cursor::new(&bytes[0]),until,&c,report).map_err(TransferError::Staging)?;
            c.store(true,Ordering::Release);
            Ok(part)
        });
        assert_eq!(result.err(),Some(SetTransferError::Transfer(TransferError::Cancelled)));
        c.store(false,Ordering::Release);
        refuse(&[Fresh,Fresh],true,until);
        let mut tickets=plan().into_tickets();
        assert!(!f.root.join(leaf(&tickets[1])).exists());
        assert!(q.reopen_verified(tickets.remove(0),until,&c).is_ok());
        let observed=download_set_with(&q,plan(),&[ReuseVerified,Fresh],true,until,&c,|_,_|{},|stage,report|{
            stage.stage(&mut Cursor::new(&bytes[1]),until,&c,report).map_err(TransferError::Staging)
        }).unwrap();
        let expected=observed.key().clone();
        drop(observed);
        assert_eq!(q.observe_verified_set(plan(),true,until,&c).unwrap().key(),&expected);
    }

    #[test]
    fn verified_set_reopens_all_shards_or_releases_every_lock() {
        let _serial=serial_fixture();
        let f=Fixture::new();
        let c=AtomicBool::new(false);
        let (bytes,manifest)=split_fixture();
        let fresh=||manifest.clone().authorize(true,StorageBudget { free_bytes:Some(1024),
            reserve_bytes:0,authorized_additional_bytes:1024 }).unwrap();
        let mut tickets=fresh().into_tickets().into_iter();
        let first=tickets.next().unwrap();
        let second=tickets.next().unwrap();
        let last=f.root.join(leaf(&second));
        let original={
            let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
            let part=q.begin(first,deadline(),&c).unwrap()
                .stage(&mut Cursor::new(&bytes[0]),deadline(),&c,|_,_|{}).unwrap();
            drop(part);
            assert!(q.observe_verified_set(fresh(),true,deadline(),&c).is_err());
            assert!(!last.exists());
            let first=q.reopen_verified(fresh().into_tickets().remove(0),deadline(),&c).unwrap();
            let second=q.begin(second,deadline(),&c).unwrap()
                .stage(&mut Cursor::new(&bytes[1]),deadline(),&c,|_,_|{}).unwrap();
            complete_set::verify_complete_set(&manifest,vec![second,first],deadline(),&c).unwrap()
                .observe_publication(true,deadline(),&c).unwrap().key().clone()
        };
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        assert!(q.observe_verified_set(fresh(),false,deadline(),&c).is_err());
        assert!(q.observe_verified_set(fresh(),true,Instant::now(),&c).is_err());
        assert!(q.observe_verified_set(fresh(),true,deadline(),&AtomicBool::new(true)).is_err());
        let blocked=q.reopen_verified(fresh().into_tickets().pop().unwrap(),deadline(),&c).unwrap();
        assert!(matches!(q.observe_verified_set(fresh(),true,deadline(),&c),
            Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::LockUnavailable)))));
        drop(blocked);
        let recovered=q.observe_verified_set(fresh(),true,deadline(),&c).unwrap();
        assert_eq!(recovered.key(),&original);
        for ticket in fresh().into_tickets() {
            assert!(matches!(q.reopen_verified(ticket,deadline(),&c),
                Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
        }
        for (part,expected) in recovered.into_set().into_parts().into_iter().zip(&bytes) {
            let mut actual=Vec::new();
            part.into_file().read_to_end(&mut actual).unwrap();
            assert_eq!(&actual,expected);
        }
        let mut changed=bytes[1].clone();
        *changed.last_mut().unwrap()^=1;
        fs::write(&last,&changed).unwrap();
        assert_eq!(q.observe_verified_set(fresh(),true,deadline(),&c).err(),
            Some(VerifiedSetError::Observation(complete_set::ObserveSetError::Observe(
                journal::publication::PublicationObservationError::ManifestMismatch))));
        assert_eq!(fs::read(last).unwrap(),changed);
    }

    #[test]
    fn verified_reopen_refuses_stale_or_altered_bytes_and_never_resurrects_discard() {
        let _serial=serial_fixture();
        let f=Fixture::new();
        // Exercise a linked temporary-directory ancestor even on Linux.
        #[cfg(unix)]
        let chosen={let alias=f.parent.join("alias"); symlink(&f.parent,&alias).unwrap(); alias.join("quarantine")};
        #[cfg(windows)]
        let chosen=f.root.clone();
        let q=JournaledQuarantine::from_trusted_directory(&chosen).unwrap();
        let c=AtomicBool::new(false);
        let path=f.root.join(leaf(&ticket()));
        assert!(q.reopen_verified(ticket(),deadline(),&c).is_err());
        assert!(!path.exists()&&!f.root.join(DB).exists());
        drop(q.begin(ticket(),deadline(),&c).unwrap());
        fs::write(&path,b"abcdef").unwrap();
        assert!(matches!(q.reopen_verified(ticket(),deadline(),&c),Err(BindingError::RecoveryRequired)));
        let pending=entry(&q);
        let mut constrained=ticket();
        constrained.reserve_bytes=u64::MAX;
        assert!(matches!(q.recover_complete(constrained,deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::Staging(StageError::InsufficientStorage)))));
        assert_eq!(entry(&q),pending);
        assert_eq!(fs::read(&path).unwrap(),b"abcdef");
        drop(q.recover_complete(ticket(),deadline(),&c).unwrap());
        let verified=entry(&q);
        assert!(q.reopen_verified(ticket(),Instant::now(),&c).is_err());
        assert!(q.reopen_verified(ticket(),deadline(),&AtomicBool::new(true)).is_err());
        let mut no_space=ticket();
        no_space.reserve_bytes=u64::MAX;
        assert!(matches!(q.reopen_verified(no_space,deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::Staging(StageError::InsufficientStorage)))));
        fs::write(&path,b"abcdeg").unwrap();
        assert!(matches!(q.reopen_verified(ticket(),deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::Staging(StageError::HashMismatch)))));
        assert_eq!(entry(&q),verified);
        assert_eq!(fs::read(&path).unwrap(),b"abcdeg");
        fs::write(&path,b"abcdef").unwrap();
        let (database,exists)=q.journal_path(false).unwrap();
        assert!(exists);
        journal::discard(&database,&key(&ticket()).unwrap(),verified.generation,true).unwrap();
        assert!(matches!(q.reopen_verified(ticket(),deadline(),&c),Err(BindingError::RecoveryRequired)));
        assert_eq!(entry(&q).state,State::Discarded);
    }

    #[test]
    fn renewal_after_readiness_prevents_the_next_physical_write() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        let mut renewal=None;
        let outcome=s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|done,_| {
            if done==0 {
                renewal=Some(journal::resume(&q.path.join(DB),key(&ticket()).unwrap(),&Checkpoint::empty(),true).unwrap());
            }
        });
        assert!(matches!(outcome,Err(BindingError::Journal(JournalError::Conflict))));
        renewal.unwrap().ensure_current().unwrap();
        assert_eq!(fs::read(f.root.join(leaf(&ticket()))).unwrap(),b"");
    }

    #[test]
    fn stale_generation_never_records_verified_bytes() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        // Exercise the underlying CAS independently of cooperative locking.
        drop(journal::resume(&q.path.join(DB),key(&ticket()).unwrap(),&Checkpoint::empty(),true).unwrap());
        assert!(matches!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}),
            Err(BindingError::Journal(JournalError::Conflict))));
        assert_eq!(entry(&q).state,State::Pending);
        assert_eq!(fs::metadata(f.root.join(leaf(&ticket()))).unwrap().len(),0);
        let s=q.resume(ticket(),deadline(),&c).unwrap();
        assert!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}).is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn journal_and_sidecar_links_never_touch_external_bytes() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let external=f.parent.join("external");
        fs::write(&external,b"external").unwrap();
        fs::set_permissions(&external,fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&external,f.root.join(DB)).unwrap();
        assert!(JournaledQuarantine::from_trusted_directory(&f.root).is_err());
        fs::remove_file(f.root.join(DB)).unwrap();
        fs::hard_link(&external,f.root.join(SIDECARS[0])).unwrap();
        assert!(JournaledQuarantine::from_trusted_directory(&f.root).is_err());
        assert_eq!(fs::read(&external).unwrap(),b"external");
    }

    #[cfg(unix)]
    #[test]
    fn provision_fixed_child_and_reject_symlink_or_existing_nonprivate_root() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::provision(&f.parent).unwrap();
        assert_eq!(q.path,fs::canonicalize(&f.parent).unwrap().join(ROOT));
        assert!(JournaledQuarantine::provision(&f.parent).is_ok());
        let other=Fixture::new();
        symlink(&other.root,other.parent.join(ROOT)).unwrap();
        assert!(JournaledQuarantine::provision(&other.parent).is_err());
        let third=Fixture::new();
        fs::create_dir(third.parent.join(ROOT)).unwrap();
        fs::set_permissions(third.parent.join(ROOT),fs::Permissions::from_mode(0o755)).unwrap();
        assert!(JournaledQuarantine::provision(&third.parent).is_err());
    }

    #[test]
    fn orphan_recovery_requires_empty_owned_file_and_new_ticket() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        drop(q.root.acquire(ticket(),StagingMode::Fresh).unwrap());
        assert!(q.resume(ticket(),deadline(),&c).is_err());
        let s=q.recover_empty_orphan(ticket(),deadline(),&c).unwrap();
        assert_eq!(s.offset(),0);
        drop(s);
        assert!(q.recover_empty_orphan(ticket(),deadline(),&c).is_err());
        let s=q.resume(ticket(),deadline(),&c).unwrap();
        assert!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}).is_ok());
    }

    #[test]
    fn injected_storage_full_preserves_checkpoint_and_requires_explicit_tail_recovery() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        let result=s.stage_with_writer(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{},2,
            &mut |file,bytes| {
                file.write_all(&bytes[..2])?;
                Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
            });
        assert!(matches!(result,Err(BindingError::Ownership(OwnershipError::Staging(StageError::Io)))));
        assert_eq!(entry(&q).checkpoint,Checkpoint::empty());
        assert_eq!(entry(&q).state,State::Pending);
        let path=f.root.join(leaf(&ticket()));
        assert_eq!(fs::read(&path).unwrap(),b"ab");
        assert!(q.resume(ticket(),deadline(),&c).is_err());
        let preview=q.prepare_pending_tail(ticket(),deadline(),&c).unwrap();
        assert_eq!(preview.discarded_bytes(),2);
        assert_eq!(preview.resume_offset(),0);
        assert!(preview.confirm(false,deadline(),&c).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"ab");
        let s=q.prepare_pending_tail(ticket(),deadline(),&c).unwrap().confirm(true,deadline(),&c).unwrap();
        assert_eq!(s.offset(),0);
        assert!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}).is_ok());
        assert_eq!(entry(&q).state,State::VerifiedBytes);
    }

    #[test]
    fn altered_durable_prefix_cannot_be_truncated_or_recovered() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        assert!(s.stage_with_interval(&mut Cursor::new(b"abc"),deadline(),&c,|_,_|{},2).is_err());
        let path=f.root.join(leaf(&ticket()));
        fs::write(&path,b"xxxz").unwrap();
        assert!(q.prepare_pending_tail(ticket(),deadline(),&c).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"xxxz");
        assert_eq!(entry(&q).checkpoint.offset,3);
    }

    #[test]
    fn changed_tail_after_preview_is_not_discarded() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        assert!(s.stage_with_interval(&mut Cursor::new(b"abc"),deadline(),&c,|_,_|{},2).is_err());
        let path=f.root.join(leaf(&ticket()));
        fs::write(&path,b"abcx").unwrap();
        let preview=q.prepare_pending_tail(ticket(),deadline(),&c).unwrap();
        assert_eq!(preview.discarded_bytes(),1);
        assert!(matches!(q.resume(ticket(),deadline(),&c),Err(BindingError::Ownership(OwnershipError::LockUnavailable))));
        // Windows keeps everyone else out while the preview is held.
        #[cfg(windows)]
        {
            assert!(fs::write(&path,b"abcxy").is_err());
            drop(preview);
            assert_eq!(fs::read(&path).unwrap(),b"abcx");
        }
        // Same-UID test mutator deliberately ignores cooperative locking.
        #[cfg(unix)]
        {
        fs::write(&path,b"abcxy").unwrap();
        assert!(preview.confirm(true,deadline(),&c).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"abcxy");
        }
        assert_eq!(entry(&q).checkpoint.offset,3);
    }

    #[test]
    fn changed_database_identity_is_rejected_before_physical_writes() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        // Windows does not move the journal while the session has it open.
        #[cfg(windows)]
        {
            assert!(fs::rename(q.path.join(DB),q.path.join("old.sqlite3")).is_err());
            drop(s);
        }
        #[cfg(unix)]
        {
        fs::rename(q.path.join(DB),q.path.join("old.sqlite3")).unwrap();
        fs::copy(q.path.join("old.sqlite3"),q.path.join(DB)).unwrap();
        assert!(matches!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}),
            Err(BindingError::UnsafeJournal)));
        }
        assert_eq!(fs::metadata(f.root.join(leaf(&ticket()))).unwrap().len(),0);
        assert_eq!(entry(&q).state,State::Pending);
    }

    // Child process only. The parent invokes this exact ignored test with a
    // freshly created, dedicated fixture directory. exit skips Rust drops.
    #[test]
    #[ignore = "subprocess fixture invoked by abrupt_exit_releases_lock_and_preserves_durable_prefix"]
    fn crash_child_fixture() {
        let _serial = serial_fixture();
        let path=std::env::var_os("AUTOFERENCE_TEST_QUARANTINE_CRASH_CHILD").expect("parent fixture");
        let q=JournaledQuarantine::from_trusted_directory(Path::new(&path)).unwrap();
        let c=AtomicBool::new(false);
        let mut s=q.begin(ticket(),deadline(),&c).unwrap();
        s.stage.file.write_all(b"abc").unwrap();
        s.stage.file.sync_all().unwrap();
        s.session.checkpoint(Checkpoint {offset:3,prefix_sha256:Some(sha(b"abc"))}).unwrap();
        s.stage.file.write_all(b"x").unwrap();
        s.stage.file.sync_all().unwrap();
        std::process::exit(73);
    }

    #[test]
    fn abrupt_exit_releases_lock_and_preserves_durable_prefix() {
        let _serial = serial_fixture();
        use std::process::{Command,Stdio};
        use std::time::Duration;
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let mut child=Command::new(std::env::current_exe().unwrap())
            .args(["--exact","model_staging::owned::journaled::tests::crash_child_fixture","--ignored","--nocapture"])
            .env("AUTOFERENCE_TEST_QUARANTINE_CRASH_CHILD",&f.root)
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let until=Instant::now()+Duration::from_secs(15);
        let status=loop {
            if let Some(status)=child.try_wait().unwrap() { break status; }
            if Instant::now()>=until {
                let _=child.kill();
                let _=child.wait();
                panic!("owned crash fixture exceeded deadline");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(status.code(),Some(73));
        let c=AtomicBool::new(false);
        assert_eq!(entry(&q).checkpoint.offset,3);
        assert!(q.resume(ticket(),deadline(),&c).is_err());
        assert_eq!(fs::read(f.root.join(leaf(&ticket()))).unwrap(),b"abcx");
        let preview=q.prepare_pending_tail(ticket(),deadline(),&c).unwrap();
        assert_eq!(preview.discarded_bytes(),1);
        assert_eq!(preview.resume_offset(),3);
        let s=preview.confirm(true,deadline(),&c).unwrap();
        assert_eq!(s.offset(),3);
        assert!(s.stage(&mut Cursor::new(b"def"),deadline(),&c,|_,_|{}).is_ok());
        assert_eq!(entry(&q).state,State::VerifiedBytes);
    }

    #[test]
    fn approved_but_impossible_live_reserve_refuses_before_creating_stage_or_journal() {
        let _serial = serial_fixture();
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        // Synthetic authorization estimate only. No disk exhaustion is
        // performed: real descriptor capacity contradicts this estimate.
        let t=PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
            vec![ArtifactSpec{filename:"fixture.gguf".into(),bytes:6,expected_sha256:sha(b"abcdef")}])
            .unwrap().authorize(true,StorageBudget{free_bytes:Some(u64::MAX),reserve_bytes:u64::MAX-6,
                authorized_additional_bytes:6}).unwrap().into_tickets().pop().unwrap();
        let stage=f.root.join(leaf(&t));
        assert_eq!(t.reserve_bytes(),u64::MAX-6);
        assert!(matches!(q.begin(t,deadline(),&c),
            Err(BindingError::Ownership(OwnershipError::Staging(StageError::InsufficientStorage)))));
        assert!(!stage.exists());
        assert!(!f.root.join(DB).exists());
    }
}
