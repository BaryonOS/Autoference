//! Native Unix journal adapter. The artifact lock covers prefix readback,
//! generation acquisition, every durable checkpoint and the final commit.
use super::*;
use autoference_storage::model_journal::{self as journal, Checkpoint, JournalError, JournalKey, Session, State};
use rustix::{fs::open, io::Errno};
use std::path::{Path, PathBuf};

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

/// The directory must have been selected by trusted native application
/// code, not by a renderer or a model provider. A canonical path is needed
/// by SQLite; descriptor checks preserve the app-owned directory boundary.
/// This does not sandbox a malicious same-UID process or filesystem.
pub struct JournaledQuarantine {
    root: PrivateQuarantine,
    path: PathBuf,
}

fn open_directory(path: &Path) -> Result<File, BindingError> {
    Ok(File::from(open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW
        | OFlags::CLOEXEC, Mode::empty()).map_err(|_|BindingError::UnsafeJournal)?))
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
    pub fn from_trusted_directory(path: &Path) -> Result<Self, BindingError> {
        if !path.is_absolute() { return Err(BindingError::UnsafeJournal); }
        let root = PrivateQuarantine::from_directory(open_directory(path)?)?;
        let path = std::fs::canonicalize(path).map_err(|_|BindingError::UnsafeJournal)?;
        let owner = Self { root, path };
        owner.journal_path(false)?;
        Ok(owner)
    }

    fn checked_leaf(&self, name: &str, directory: &Stat) -> Result<bool, BindingError> {
        match statat(&self.root.directory,name,AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if private_artifact(&stat,directory,u64::MAX) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            _ => Err(BindingError::UnsafeJournal),
        }
    }

    fn journal_path(&self, create: bool) -> Result<(PathBuf,bool), BindingError> {
        let directory=private_directory(&self.root.directory)?;
        let current=private_directory(&open_directory(&self.path)?)?;
        if !same_inode(&directory,&current) { return Err(BindingError::UnsafeJournal); }
        let mut exists=self.checked_leaf(DB,&directory)?;
        for sidecar in SIDECARS {
            if self.checked_leaf(sidecar,&directory)? && !exists {
                return Err(BindingError::UnsafeJournal);
            }
        }
        if create && !exists {
            match openat(&self.root.directory,DB,OFlags::RDWR | OFlags::CREATE |
                OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,Mode::from_raw_mode(0o600)) {
                Ok(fd) => {
                    let file=File::from(fd);
                    self.root.validate(DB,&file,u64::MAX)?;
                    file.sync_all().map_err(|_|BindingError::UnsafeJournal)?;
                    fsync(&self.root.directory).map_err(|_|BindingError::UnsafeJournal)?;
                }
                Err(Errno::EXIST) => {},
                Err(_) => return Err(BindingError::UnsafeJournal),
            }
            exists=self.checked_leaf(DB,&directory)?;
            if !exists { return Err(BindingError::UnsafeJournal); }
        }
        Ok((self.path.join(DB),exists))
    }

    /// Requires a new explicitly approved artifact ticket. Fresh never
    /// opens or replaces an existing stage; failure leaves the owned bytes.
    pub fn begin(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<JournaledStage<'_>,BindingError> {
        self.journal_path(false)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire(ticket,StagingMode::Fresh)?;
        stage.observe_prefix(deadline,cancel)?;
        let (path,_)=self.journal_path(true)?;
        check(deadline,cancel)?;
        let session=journal::begin(&path,key,true)?;
        Ok(JournaledStage { owner:self,stage,session,offset:0 })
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
        let entry=journal::load(&path,&key)?.ok_or(BindingError::RecoveryRequired)?;
        if entry.state!=State::Pending { return Err(BindingError::RecoveryRequired); }
        stage.mode=mode(&stage.ticket,&entry.checkpoint)?;
        stage.observe_prefix(deadline,cancel)?;
        check(deadline,cancel)?;
        self.journal_path(false)?;
        let session=journal::resume(&path,key,&entry.checkpoint,true)?;
        Ok(JournaledStage { owner:self,stage,session,offset:entry.checkpoint.offset })
    }

    /// Recover a complete, still-pending artifact after interruption before
    /// the final journal commit. Require both the old prefix and exact full
    /// digest, sync and read back under the exclusive lock. No truncation,
    /// network, publication, deletion, or recovery of an incomplete tail.
    pub fn recover_complete(&self,ticket: ArtifactTicket,deadline: Instant,cancel: &AtomicBool)
        -> Result<StagedArtifact,BindingError> {
        check(deadline,cancel)?;
        let key=key(&ticket)?;
        let mut stage=self.root.acquire_impl(ticket,StagingMode::Fresh,false)?;
        let (path,exists)=self.journal_path(false)?;
        if !exists { return Err(BindingError::RecoveryRequired); }
        let entry=journal::load(&path,&key)?.ok_or(BindingError::RecoveryRequired)?;
        if entry.state!=State::Pending { return Err(BindingError::RecoveryRequired); }
        let spec=stage.ticket.spec().clone();
        stage.file.sync_all().map_err(|_|StageError::Io)?;
        let before=stamp(&stage.file)?;
        if before.bytes!=spec.bytes { return Err(BindingError::RecoveryRequired); }
        let mut buffer=vec![0;CHUNK];
        if let Some(prefix)=entry.checkpoint.prefix_sha256.as_deref() {
            if digest_prefix(&mut stage.file,entry.checkpoint.offset,&mut buffer,deadline,cancel)?!=prefix {
                return Err(StageError::ResumeMismatch.into());
            }
        }
        if digest_prefix(&mut stage.file,spec.bytes,&mut buffer,deadline,cancel)?!=spec.expected_sha256
            || stamp(&stage.file)?!=before {
            return Err(StageError::HashMismatch.into());
        }
        stage.root.validate(&stage.name,&stage.file,spec.bytes)?;
        stage.file.seek(SeekFrom::Start(0)).map_err(|_|StageError::Io)?;
        check(deadline,cancel)?;
        self.journal_path(false)?;
        let session=journal::resume(&path,key,&entry.checkpoint,true)?;
        session.mark_verified(spec.bytes,&spec.expected_sha256)?;
        Ok(StagedArtifact { file:stage.file,spec })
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
}
impl JournaledStage<'_> {
    pub fn ticket(&self) -> &ArtifactTicket { &self.stage.ticket }
    pub fn offset(&self) -> u64 { self.offset }

    pub fn stage<R:Read,P:FnMut(u64,u64)>(self,source:&mut R,deadline:Instant,cancel:&AtomicBool,progress:P)
        -> Result<StagedArtifact,BindingError> {
        self.stage_with_interval(source,deadline,cancel,progress,CHECKPOINT_INTERVAL)
    }

    fn stage_with_interval<R:Read,P:FnMut(u64,u64)>(self,source:&mut R,deadline:Instant,cancel:&AtomicBool,progress:P,interval:u64)
        -> Result<StagedArtifact,BindingError> {
        let Self { owner,stage,mut session,.. }=self;
        let mut rejected=None;
        let result=stage.stage_with_interval(source,deadline,cancel,progress,|cp| {
            let committed=owner.journal_path(false).and_then(|(_,exists)|{
                if !exists { return Err(BindingError::UnsafeJournal); }
                session.checkpoint(Checkpoint { offset:cp.offset,prefix_sha256:Some(cp.prefix_sha256.clone()) })?;
                Ok(())
            });
            match committed { Ok(())=>true, Err(error)=>{ rejected=Some(error); false } }
        },interval);
        if let Some(error)=rejected { return Err(error); }
        let verified=result?;
        let (_,exists)=owner.journal_path(false)?;
        if !exists { return Err(BindingError::UnsafeJournal); }
        session.mark_verified(verified.spec().bytes,&verified.spec().expected_sha256)?;
        Ok(verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::{Fixture,ticket,deadline,sha};
    use std::{fs,io::Cursor,os::unix::fs::{symlink,PermissionsExt}};
    fn entry(owner:&JournaledQuarantine) -> journal::Entry {
        journal::load(&owner.path.join(DB),&key(&ticket()).unwrap()).unwrap().unwrap()
    }
    #[test]
    fn exact_checkpoint_resumes_and_commits_under_same_lock() {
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
    fn stale_generation_never_records_verified_bytes() {
        let f=Fixture::new();
        let q=JournaledQuarantine::from_trusted_directory(&f.root).unwrap();
        let c=AtomicBool::new(false);
        let s=q.begin(ticket(),deadline(),&c).unwrap();
        // Exercise the underlying CAS independently of cooperative locking.
        drop(journal::resume(&q.path.join(DB),key(&ticket()).unwrap(),&Checkpoint::empty(),true).unwrap());
        assert!(matches!(s.stage(&mut Cursor::new(b"abcdef"),deadline(),&c,|_,_|{}),
            Err(BindingError::Journal(JournalError::Conflict))));
        assert_eq!(entry(&q).state,State::Pending);
        assert!(q.recover_complete(ticket(),deadline(),&c).is_ok());
    }
    #[test]
    fn journal_and_sidecar_links_never_touch_external_bytes() {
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
}
