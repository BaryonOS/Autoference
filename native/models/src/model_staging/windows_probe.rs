//! Windows quarantine observations and sealed existing-stage acquisition.
//! Native handle evidence and exclusive sharing are required together.
//! Provisioning creates a fixed child beneath a trusted native app-data parent.
use super::{check, digest_prefix, lower_hex, stamp, ArtifactTicket, ResumeCheckpoint, StageError, CHUNK};
use std::fs::{File,Metadata,OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::{MetadataExt,OpenOptionsExt};
use std::path::{Path,PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

// Stable Win32 OpenOptions flags. No new dependency and no unsafe code.
const FILE_READ_ATTRIBUTES:u32=0x80;
pub(super) const READ_CONTROL:u32=0x0002_0000;
const FILE_LIST_DIRECTORY:u32=0x1;
const FILE_ADD_SUBDIRECTORY:u32=0x4;
const FILE_SHARE_READ:u32=0x1;
const FILE_SHARE_WRITE:u32=0x2;
const FILE_FLAG_OPEN_REPARSE_POINT:u32=0x0020_0000;
const FILE_FLAG_BACKUP_SEMANTICS:u32=0x0200_0000;
const FILE_ATTRIBUTE_REPARSE_POINT:u32=0x400;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
const MAX_COMPONENTS:usize=64;
const MAX_PATH_UNITS:usize=4096;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ProbeError {
    UnsupportedPath,
    UnsafeDirectory,
    UnsafeStage,
    UnsafeJournal,
    Missing,
    /// Another program has it open.
    Busy,
    Unavailable,
}

fn safe_component(value:&str)->bool {
    if value.is_empty() || value=="." || value==".." || (value.ends_with('.') || value.ends_with(' '))
        || value.encode_utf16().count()>255
        || value.chars().any(|c|c.is_control()||matches!(c,'/'|'\\'|':'|'<'|'>'|'"'|'|'|'?'|'*')) {
        return false;
    }
    let base=value.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    if matches!(base.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"CONIN$"|"CONOUT$") {return false;}
    if let Some(n)=base.strip_prefix("COM").or_else(||base.strip_prefix("LPT")) {
        if matches!(n,"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³") {return false;}
    }
    true
}

/// Accept only a literal drive-rooted path. Do not canonicalize an
/// unverified path: that would silently traverse a junction or symlink.
/// Normalize only the spelling of the drive prefix to the verbatim form.
/// No UNC, device namespace, relative path, ADS, dot or trailing aliases.
fn path_chain(path:&Path)->Result<Vec<PathBuf>,ProbeError> {
    let raw=path.to_str().ok_or(ProbeError::UnsupportedPath)?;
    if raw.encode_utf16().count()>MAX_PATH_UNITS {return Err(ProbeError::UnsupportedPath);}
    let raw=raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let bytes=raw.as_bytes();
    if bytes.len()<4 || !bytes[0].is_ascii_alphabetic() || bytes[1]!=b':' || bytes[2]!=b'\\' {
        return Err(ProbeError::UnsupportedPath);
    }
    let mut prefix=PathBuf::from(format!(r"\\?\{}:\",char::from(bytes[0].to_ascii_uppercase())));
    let mut chain=vec![prefix.clone()];
    for segment in raw[3..].split('\\') {
        if chain.len()>MAX_COMPONENTS || !safe_component(segment) {
            return Err(ProbeError::UnsupportedPath);
        }
        prefix.push(segment);
        chain.push(prefix.clone());
    }
    if chain.len()<2 {return Err(ProbeError::UnsupportedPath);}
    Ok(chain)
}

fn reparse(meta:&Metadata)->bool {meta.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0}
fn ordinary_directory(file:&File)->bool {
    file.metadata().is_ok_and(|meta|meta.is_dir()&&!reparse(&meta))
}
pub(super) fn open_directory(path:&Path,additional_access:u32)->Result<File,ProbeError> {
    // Metadata-only access does not participate in Windows share-access
    // accounting. Request directory-list read access (without enumerating)
    // so the no-delete share policy actually participates.
    let f=OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES|FILE_LIST_DIRECTORY|additional_access)
        .share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .map_err(|error| match error.raw_os_error() {
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => ProbeError::Unavailable,
            _ => ProbeError::UnsafeDirectory,
        })?;
    if !ordinary_directory(&f) {return Err(ProbeError::UnsafeDirectory);}
    Ok(f)
}

/// A native-only observation for an already selected app directory. The
/// retained handles guard against ordinary concurrent rename/delete and
/// refuse reparse points on all opened path components. The caller must not
/// interpret this as an ACL or filesystem identity proof. Mapped drive,
/// same-user mutation and hostile filesystem cases remain outside this
/// read-only probe; future write admission must fail closed on them.
pub struct WindowsQuarantineProbe {
    path:PathBuf,
    ancestors:Vec<File>,
    provisioned: bool,
}

impl WindowsQuarantineProbe {
    pub fn from_trusted_directory(path:&Path)->Result<Self,ProbeError> {
        let chain=path_chain(path)?;
        let mut ancestors=Vec::with_capacity(chain.len());
        // Hold each opened ancestor before opening its next literal child.
        for component in &chain {ancestors.push(open_directory(component,0)?);}
        let path=chain.last().ok_or(ProbeError::UnsupportedPath)?.clone();
        let probe=Self{path,ancestors,provisioned:false};
        probe.check_directories()?;
        Ok(probe)
    }

    /// Provision the fixed quarantine child and retain the exact native handle.
    /// The caller must obtain the parent from trusted native app-data selection
    /// before calling this method. The probe verifies its filesystem identity
    /// and ownership. On a failed post-check it preserves the directory entry
    /// for revalidation, since its identity or current ownership is uncertain.
    pub fn provision(trusted_app_data: &Path) -> Result<Self, ProbeError> {
        use autoference_windows_fs::{provision_private_quarantine, InspectError, QUARANTINE_DIRECTORY};

        let mut probe = Self::from_trusted_directory(trusted_app_data)?;
        let child_path = probe.path.join(QUARANTINE_DIRECTORY);
        path_chain(&child_path)?;
        let parent = open_directory(&probe.path, READ_CONTROL | FILE_ADD_SUBDIRECTORY)?;
        let chain = probe.private_chain(&parent)?;
        let child = provision_private_quarantine(&chain, &parent).map_err(|error| match error {
            InspectError::Unavailable => ProbeError::Unavailable,
            InspectError::UnsupportedVolume => ProbeError::UnsupportedPath,
            _ => ProbeError::UnsafeDirectory,
        })?;
        probe.path = child_path;
        probe.ancestors.push(child);
        probe.private_chain(probe.ancestors.last().ok_or(ProbeError::UnsafeDirectory)?)?;
        probe.provisioned = true;
        Ok(probe)
    }
    fn check_directories(&self)->Result<(),ProbeError> {
        if self.ancestors.iter().all(ordinary_directory) {Ok(())}
        else {Err(ProbeError::UnsafeDirectory)}
    }

    pub(super) fn path(&self)->&Path {&self.path}

    pub(super) fn private_chain(&self,root:&File)->Result<autoference_windows_fs::DirectoryChainEvidence,ProbeError> {
        use autoference_windows_fs::{inspect_directory_chain,inspect_private,ObjectKind};
        self.check_directories()?;
        // The literal drive-rooted path was validated by path_chain().
        let raw=self.path.to_str().and_then(|path|path.strip_prefix(r"\\?\"))
            .ok_or(ProbeError::UnsupportedPath)?;
        let components=raw.get(3..).ok_or(ProbeError::UnsupportedPath)?.split('\\').collect::<Vec<_>>();
        let chain=inspect_directory_chain(&self.ancestors,&components).map_err(|_|ProbeError::UnsafeDirectory)?;
        let private=inspect_private(root,ObjectKind::Directory).map_err(|_|ProbeError::UnsafeDirectory)?;
        if !chain.matches_private_root(&private) {return Err(ProbeError::UnsafeDirectory);}
        Ok(chain)
    }

    pub(super) fn validate_private_stage(&self,root:&File,file:&File,leaf:&str,maximum:u64)
        ->Result<autoference_windows_fs::PrivateIdentity,ProbeError> {
        use autoference_windows_fs::inspect_private_child;
        let chain=self.private_chain(root)?;
        let before=inspect_private_child(&chain,root,file,leaf).map_err(|_|ProbeError::UnsafeStage)?;
        if before.bytes()>maximum {return Err(ProbeError::UnsafeStage);}
        let current=self.observe_entry(root,leaf).map_err(|_|ProbeError::UnsafeStage)?;
        let after_chain=self.private_chain(root)?;
        let after=inspect_private_child(&after_chain,root,file,leaf).map_err(|_|ProbeError::UnsafeStage)?;
        if !before.same_object(&current)||!before.same_object(&after)||
            before.bytes()!=current.bytes()||before.bytes()!=after.bytes() {
            return Err(ProbeError::UnsafeStage);
        }
        Ok(after)
    }

    /// What the name leads to now. Metadata and READ_CONTROL access do not
    /// conflict with the retained exclusive data-sharing lock. Request no
    /// file data or write access.
    pub(super) fn observe_entry(&self,root:&File,leaf:&str)
        ->Result<autoference_windows_fs::PrivateIdentity,ProbeError> {
        let chain=self.private_chain(root)?;
        let entry=OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES|READ_CONTROL)
            .share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS)
            .open(self.path.join(leaf)).map_err(|e|if e.kind()==ErrorKind::NotFound {ProbeError::Missing} else {ProbeError::UnsafeStage})?;
        autoference_windows_fs::inspect_private_child(&chain,root,&entry,leaf).map_err(|_|ProbeError::UnsafeStage)
    }

    /// Bind exclusive observation to the exact retained chain, private
    /// directory and independently reopened no-follow directory entry.
    /// No bytes are read or changed and no write authority is exposed.
    pub fn probe_private_stage<'a>(&'a self,ticket:&ArtifactTicket)->Result<ExclusiveStageProbe<'a>,ProbeError> {
        let root=open_directory(&self.path,READ_CONTROL)?;
        self.private_chain(&root)?;
        let stage=self.probe_stage(ticket)?;
        let identity=self.validate_private_stage(&root,&stage._file,&stage_leaf(ticket),ticket.spec().bytes)?;
        if identity.bytes()!=stage.observed_bytes {return Err(ProbeError::UnsafeStage);}
        Ok(stage)
    }

    /// Consume a fresh authorized ticket and acquire an existing private
    /// stage for exclusive read/write sharing. Never create or truncate.
    /// The write-capable descriptor is sealed; future journal binding must
    /// verify its exact prefix, generation and storage before any mutation.
    pub fn lock_existing_stage<'a>(&'a self,ticket:ArtifactTicket)->Result<WindowsLockedStage<'a>,ProbeError> {
        let root=open_directory(&self.path,READ_CONTROL)?;
        self.private_chain(&root)?;
        let leaf=stage_leaf(&ticket);
        let file=open_existing(&self.path.join(&leaf))?;
        let identity=self.validate_private_stage(&root,&file,&leaf,ticket.spec().bytes)?;
        Ok(WindowsLockedStage{owner:self,root,file,ticket,identity})
    }

    /// Probe an existing digest-named stage using exclusive Windows sharing.
    /// No bytes are read, no write or truncation permission is requested, and
    /// the held descriptor cannot be extracted or converted to a staging
    /// handle. A successful probe is still unverified ownership evidence.
    pub fn probe_stage<'a>(&'a self,ticket:&ArtifactTicket)->Result<ExclusiveStageProbe<'a>,ProbeError> {
        self.check_directories()?;
        let name=stage_leaf(ticket);
        let f=OpenOptions::new().read(true).share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS)
            .open(self.path.join(name)).map_err(|e|if e.kind()==ErrorKind::NotFound {
                ProbeError::Missing
            } else {ProbeError::Unavailable})?;
        let meta=f.metadata().map_err(|_|ProbeError::Unavailable)?;
        if !meta.is_file() || reparse(&meta) || meta.len()>ticket.spec().bytes {
            return Err(ProbeError::UnsafeStage);
        }
        self.check_directories()?;
        Ok(ExclusiveStageProbe{_root:self,_file:f,observed_bytes:meta.len()})
    }
}

/// Open for reading and writing while nobody else has the content open.
pub(super) fn open_existing(path:&Path)->Result<File,ProbeError> {open_with(path,0,true)}

/// Open for reading and writing beside others that do the same.
pub(super) fn open_shared(path:&Path)->Result<File,ProbeError> {open_with(path,FILE_SHARE_READ|FILE_SHARE_WRITE,true)}

/// Open only for reading, beside others that only read. A writer refuses this.
pub(super) fn open_to_read(path:&Path)->Result<File,ProbeError> {open_with(path,FILE_SHARE_READ,false)}

fn open_with(path:&Path,share:u32,write:bool)->Result<File,ProbeError> {
    OpenOptions::new().read(true).write(write).share_mode(share)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS)
        .open(path).map_err(|e|match e.raw_os_error() {
            _ if e.kind()==ErrorKind::NotFound => ProbeError::Missing,
            Some(ERROR_SHARING_VIOLATION|ERROR_LOCK_VIOLATION) => ProbeError::Busy,
            _ => ProbeError::Unavailable,
        })
}

/// Native exclusive existing-stage acquisition, not a byte writer or a
/// journal lease. Drop releases the retained Windows data-sharing lock.
pub struct WindowsLockedStage<'a> {
    owner:&'a WindowsQuarantineProbe,
    root:File,
    file:File,
    ticket:ArtifactTicket,
    identity:autoference_windows_fs::PrivateIdentity,
}
impl<'a> WindowsLockedStage<'a> {
    pub fn ticket(&self)->&ArtifactTicket {&self.ticket}
    pub fn observed_bytes(&self)->u64 {self.identity.bytes()}
    pub fn revalidate(&self)->Result<(),ProbeError> {
        let current=self.owner.validate_private_stage(&self.root,&self.file,
            &stage_leaf(&self.ticket),self.ticket.spec().bytes)?;
        if !current.same_object(&self.identity)||current.bytes()!=self.identity.bytes() {
            return Err(ProbeError::UnsafeStage);
        }
        Ok(())
    }

    /// Seal the fixed, existing journal members to this exclusive stage.
    /// This acquires filesystem identity evidence without opening SQLite
    /// or treating the supplied checkpoint as an authenticated journal row.
    pub fn bind_existing_journal(self) -> Result<WindowsJournalBoundStage<'a>, ProbeError> {
        if !self.owner.provisioned {
            return Err(ProbeError::UnsafeDirectory);
        }
        self.revalidate()?;
        let chain = self.owner.private_chain(&self.root)?;
        let journal = autoference_windows_fs::PrivateJournalFiles::capture(&chain, &self.root)
            .map_err(journal_error)?;
        self.revalidate()?;
        Ok(WindowsJournalBoundStage { stage: self, journal })
    }

    /// Verify the entire expected partial prefix under the retained Windows lock.
    /// The caller must authenticate the journal and acquire its CAS generation.
    pub fn verify_resume_prefix(
        &mut self,
        checkpoint: &ResumeCheckpoint,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), StageError> {
        check(deadline, cancel)?;
        if checkpoint.plan_sha256 != self.ticket.plan_sha256()
            || checkpoint.repository != self.ticket.repository()
            || checkpoint.revision != self.ticket.revision()
            || &checkpoint.spec != self.ticket.spec()
            || checkpoint.offset == 0
            || checkpoint.offset >= self.ticket.spec().bytes
            || checkpoint.offset != self.observed_bytes()
            || !lower_hex(&checkpoint.prefix_sha256, 64)
        {
            return Err(StageError::ResumeMismatch);
        }

        self.revalidate().map_err(|_| StageError::InvalidStagingFile)?;
        let before = stamp(&self.file)?;
        if before.bytes != checkpoint.offset {
            return Err(StageError::Changed);
        }
        let mut buffer = vec![0; CHUNK];
        let digest = digest_prefix(&mut self.file, checkpoint.offset, &mut buffer, deadline, cancel)?;
        if digest != checkpoint.prefix_sha256 {
            return Err(StageError::ResumeMismatch);
        }
        self.revalidate().map_err(|_| StageError::Changed)?;
        if stamp(&self.file)? != before {
            return Err(StageError::Changed);
        }
        check(deadline, cancel)
    }
}

fn journal_error(error: autoference_windows_fs::InspectError) -> ProbeError {
    match error {
        autoference_windows_fs::InspectError::Unavailable => ProbeError::Unavailable,
        _ => ProbeError::UnsafeJournal,
    }
}

/// Holds the exclusive stage and the retained private journal member set.
/// The binding does not confer journal generation, write or recovery authority.
pub struct WindowsJournalBoundStage<'a> {
    stage: WindowsLockedStage<'a>,
    journal: autoference_windows_fs::PrivateJournalFiles,
}

impl WindowsJournalBoundStage<'_> {
    pub fn revalidate(&self) -> Result<(), ProbeError> {
        self.stage.revalidate()?;
        let chain = self.stage.owner.private_chain(&self.stage.root)?;
        self.journal.revalidate(&chain, &self.stage.root).map_err(journal_error)
    }

    /// Check a supplied prefix against the exclusive stage with the original
    /// private journal member set present at both boundaries.
    pub fn verify_resume_prefix(
        &mut self,
        checkpoint: &ResumeCheckpoint,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), StageError> {
        check(deadline, cancel)?;
        self.revalidate().map_err(|_| StageError::CheckpointRejected)?;
        self.stage.verify_resume_prefix(checkpoint, deadline, cancel)?;
        self.revalidate().map_err(|_| StageError::Changed)?;
        check(deadline, cancel)
    }
}

fn stage_leaf(ticket:&ArtifactTicket)->String {
    format!("{}.{}.stage",ticket.plan_sha256(),ticket.spec().expected_sha256)
}

/// Holds only read access and exclusive sharing for the duration of a
/// bounded native observation. No digest, identity, ownership, journal or
/// verified-byte claim. Drop releases the handle.
pub struct ExclusiveStageProbe<'a> {
    _root:&'a WindowsQuarantineProbe,
    _file:File,
    observed_bytes:u64,
}
impl ExclusiveStageProbe<'_> {
    pub fn observed_bytes(&self)->u64 {self.observed_bytes}
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::model_staging::{ArtifactSpec,PinnedModelManifest,StorageBudget};
    use std::{fs,os::windows::fs::{symlink_dir,symlink_file},time::{SystemTime,UNIX_EPOCH}};
    pub(in crate::model_staging) struct Fixture(pub(in crate::model_staging) PathBuf);
    impl Fixture {
        pub(in crate::model_staging) fn new()->Self {
            Self::at_tick(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())
        }
        fn at_tick(tick:u128)->Self {
            use std::sync::atomic::{AtomicUsize,Ordering};
            static NEXT:AtomicUsize=AtomicUsize::new(0);
            let path=std::env::temp_dir().join(format!("autoference-win-probe-{}-{}-{}",
                std::process::id(),tick,NEXT.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            // The test runner's temporary base is trusted. Canonicalize it
            // only here, before intentionally constructing attack fixtures.
            Self(fs::canonicalize(path).unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {let _=fs::remove_dir_all(&self.0);}
    }
    #[test]
    fn simultaneous_fixtures_do_not_share_a_directory() {
        let tick=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let first=Fixture::at_tick(tick);
        let second=Fixture::at_tick(tick);
        assert_ne!(first.0,second.0);
        drop(first);
        assert!(second.0.is_dir());
    }
    fn ticket()->ArtifactTicket {
        PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
            vec![ArtifactSpec{filename:"fixture.gguf".into(),bytes:8,expected_sha256:"b".repeat(64)}])
            .unwrap().authorize(true,StorageBudget{free_bytes:Some(8),reserve_bytes:0,
                authorized_additional_bytes:8}).unwrap().into_tickets().pop().unwrap()
    }
    #[test]
    fn refuses_ambiguous_names_and_non_drive_paths() {
        for p in [r"C:\",r"C:\.",r"C:\a\..\b",r"C:\a\.\b",r"C:\a\\b",r"C:\a\",
            r"C:\a\b:stream",r"C:\a\CON.txt",r"C:\a\LPT¹",r"C:\a\NUL .x",
            r"C:\a\name.",r"C:\a\name ",r"C:/a/b",r"C:relative",r"\\host\share\a",
            r"\\?\UNC\host\share\a",r"\\.\C:\a",r"\\?\GLOBALROOT\Device\HarddiskVolume1\a",
            r"\rooted",r"C:\a\foo?bar"] {
            assert!(path_chain(Path::new(p)).is_err(),"{p}");
        }
        assert_eq!(path_chain(Path::new(r"c:\Users\fixture")).unwrap().len(),3);
        assert!(path_chain(Path::new(r"\\?\C:\Users\fixture")).is_ok());
    }
    #[test]
    fn missing_stage_never_creates_and_oversize_stage_is_refused() {
        let f=Fixture::new();
        let root=WindowsQuarantineProbe::from_trusted_directory(&f.0).unwrap();
        let t=ticket();
        let p=f.0.join(stage_leaf(&t));
        assert!(matches!(root.probe_stage(&t),Err(ProbeError::Missing)));
        assert!(!p.exists());
        fs::write(&p,b"012345678").unwrap();
        assert!(matches!(root.probe_stage(&t),Err(ProbeError::UnsafeStage)));
        assert_eq!(fs::read(&p).unwrap(),b"012345678");
    }
    #[test]
    fn exclusive_probe_refuses_concurrent_data_open_without_changing_bytes() {
        let f=Fixture::new();
        let root=WindowsQuarantineProbe::from_trusted_directory(&f.0).unwrap();
        let t=ticket();
        let p=f.0.join(stage_leaf(&t));
        fs::write(&p,b"abcd").unwrap();
        let probe=root.probe_stage(&t).unwrap();
        assert_eq!(probe.observed_bytes(),4);
        assert!(root.probe_stage(&t).is_err());
        assert!(OpenOptions::new().write(true).open(&p).is_err());
        drop(probe);
        assert_eq!(fs::read(&p).unwrap(),b"abcd");
    }
    // Test-only ACL setup for freshly created disposable fixtures. Use the
    // documented Windows utilities, not a production ACL mutation interface.
    // Capture their output so account names and SIDs never enter CI logs.
    // No recursion, wildcards in filenames, or access to existing user assets.
    pub(in crate::model_staging) fn private_fixture_acl(path:&Path) {
        use std::process::Command;
        let system=PathBuf::from(std::env::var_os("SystemRoot").expect("Windows system directory"))
            .join("System32");
        let account=Command::new(system.join("whoami.exe")).args(["/user","/fo","csv","/nh"])
            .output().expect("query fixture account");
        assert!(account.status.success(),"fixture account query failed");
        let csv=String::from_utf8_lossy(&account.stdout);
        let sid=csv.trim().rsplit(',').next().unwrap_or("").trim_matches('"');
        assert!(sid.starts_with("S-1-")&&sid.len()<=184&&
            sid[4..].split('-').all(|part|!part.is_empty()&&part.bytes().all(|b|b.is_ascii_digit())),
            "fixture account SID invalid");
        let principal=format!("*{sid}");
        let grant=format!("{principal}:F");
        // icacls accepts literal drive-rooted paths. This is a fresh, short
        // canonical fixture path, not production path normalization.
        let raw=path.to_str().expect("fixture path");
        let literal=raw.strip_prefix(r"\\?\").unwrap_or(raw);
        assert!(literal.len()<260&&!literal.contains(['*','?']),"invalid fixture path");
        for args in [vec!["/setowner",principal.as_str()],vec!["/grant:r",grant.as_str()],
            vec!["/inheritance:r"]] {
            let result=Command::new(system.join("icacls.exe")).arg(literal).args(args)
                .output().expect("configure fixture ACL");
            assert!(result.status.success(),"fixture ACL setup failed");
        }
    }

    #[test]
    fn provision_creates_one_private_child_and_reopens_it_under_contention() {
        use autoference_windows_fs::{inspect_private, ObjectKind, QUARANTINE_DIRECTORY};
        use std::{sync::Barrier, thread};

        let f = Fixture::new();
        private_fixture_acl(&f.0);
        let path = f.0.join(QUARANTINE_DIRECTORY);
        assert!(!path.exists());
        let start = Barrier::new(2);
        let (first, second) = thread::scope(|scope| {
            let provision = || {
                start.wait();
                WindowsQuarantineProbe::provision(&f.0).unwrap()
            };
            let other = scope.spawn(provision);
            (provision(), other.join().unwrap())
        });
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
        assert!(path.is_dir());
        let identity = |probe: &WindowsQuarantineProbe| {
            inspect_private(probe.ancestors.last().unwrap(), ObjectKind::Directory).unwrap()
        };
        assert!(identity(&first).same_object(&identity(&second)));
        assert!(fs::rename(&path, f.0.join("renamed")).is_err());
        let sentinel = path.join("keep");
        fs::write(&sentinel, b"preserve").unwrap();
        let before = identity(&first);
        drop(first);
        drop(second);
        let reopened = WindowsQuarantineProbe::provision(&f.0).unwrap();
        assert!(before.same_object(&identity(&reopened)));
        assert_eq!(fs::read(&sentinel).unwrap(), b"preserve");
    }

    #[test]
    fn provision_refuses_existing_file_and_dangling_directory_link() {
        use autoference_windows_fs::QUARANTINE_DIRECTORY;

        let f = Fixture::new();
        let outside = Fixture::new();
        let path = f.0.join(QUARANTINE_DIRECTORY);
        let absent_target = outside.0.join("absent");
        private_fixture_acl(&f.0);
        fs::write(&path, b"preserve").unwrap();
        assert!(matches!(
            WindowsQuarantineProbe::provision(&f.0),
            Err(ProbeError::UnsafeDirectory)
        ));
        assert_eq!(fs::read(&path).unwrap(), b"preserve");
        fs::remove_file(&path).unwrap();
        symlink_dir(&absent_target, &path).unwrap();
        let link_target = fs::read_link(&path).unwrap();
        assert!(matches!(
            WindowsQuarantineProbe::provision(&f.0),
            Err(ProbeError::UnsafeDirectory)
        ));
        assert_eq!(fs::read_link(&path).unwrap(), link_target);
        assert!(!absent_target.exists());
    }

    #[test]
    fn provision_reports_transient_sharing_refusal_as_unavailable() {
        use autoference_windows_fs::QUARANTINE_DIRECTORY;

        let f = Fixture::new();
        private_fixture_acl(&f.0);
        let path = f.0.join(QUARANTINE_DIRECTORY);
        let lock_directory = |directory: &Path| {
            OpenOptions::new()
                .access_mode(FILE_LIST_DIRECTORY)
                .share_mode(0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
                .open(directory)
                .unwrap()
        };
        let parent_lock = lock_directory(&f.0);
        assert!(matches!(
            WindowsQuarantineProbe::provision(&f.0),
            Err(ProbeError::Unavailable)
        ));
        drop(parent_lock);
        assert!(!path.exists());
        drop(WindowsQuarantineProbe::provision(&f.0).unwrap());

        let child_lock = lock_directory(&path);
        assert!(matches!(
            WindowsQuarantineProbe::provision(&f.0),
            Err(ProbeError::Unavailable)
        ));
        drop(child_lock);
        assert!(WindowsQuarantineProbe::provision(&f.0).is_ok());
    }

    #[test]
    fn private_probe_refuses_hardlinked_stage_without_mutation() {
        let f=Fixture::new();
        let t=ticket();
        let p=f.0.join(stage_leaf(&t));
        let alias=f.0.join("external-alias");
        fs::write(&p,b"keep").unwrap();
        private_fixture_acl(&f.0);
        private_fixture_acl(&p);
        let root=WindowsQuarantineProbe::from_trusted_directory(&f.0).unwrap();
        // Require the real integrated private observation to succeed first;
        // the negative assertion cannot pass on unrelated root ACL refusal.
        let probe=root.probe_private_stage(&t).unwrap();
        assert_eq!(probe.observed_bytes(),4);
        drop(probe);
        fs::hard_link(&p,&alias).unwrap();
        let probe=root.probe_stage(&t).unwrap();
        assert!(matches!(autoference_windows_fs::inspect_private(&probe._file,
            autoference_windows_fs::ObjectKind::StageFile),
            Err(autoference_windows_fs::InspectError::UnsafeObject)));
        drop(probe);
        assert!(matches!(root.probe_private_stage(&t),Err(ProbeError::UnsafeStage)));
        assert_eq!(fs::read(&alias).unwrap(),b"keep");
        assert_eq!(fs::read(&p).unwrap(),b"keep");
    }
    #[test]
    fn exact_private_existing_stage_lock_retains_write_access_without_mutation() {
        let f=Fixture::new();
        private_fixture_acl(&f.0);
        let root=WindowsQuarantineProbe::from_trusted_directory(&f.0).unwrap();
        let p=f.0.join(stage_leaf(&ticket()));
        assert!(matches!(root.lock_existing_stage(ticket()),Err(ProbeError::Missing)));
        assert!(!p.exists());
        fs::write(&p,b"keep").unwrap();
        private_fixture_acl(&p);
        let stage=root.lock_existing_stage(ticket()).unwrap();
        assert_eq!(stage.observed_bytes(),4);
        assert!(stage.revalidate().is_ok());
        assert!(File::open(&p).is_err());
        assert!(OpenOptions::new().write(true).open(&p).is_err());
        assert!(root.lock_existing_stage(ticket()).is_err());
        drop(stage);
        assert_eq!(fs::read(&p).unwrap(),b"keep");
        let alias=f.0.join("alias");
        fs::hard_link(&p,&alias).unwrap();
        assert!(matches!(root.lock_existing_stage(ticket()),Err(ProbeError::UnsafeStage)));
        assert_eq!(fs::read(&alias).unwrap(),b"keep");
    }

    fn kept_prefix(ticket: &ArtifactTicket) -> ResumeCheckpoint {
        ResumeCheckpoint {
            plan_sha256: ticket.plan_sha256().into(),
            repository: ticket.repository().into(),
            revision: ticket.revision().into(),
            spec: ticket.spec().clone(),
            offset: 4,
            prefix_sha256: "6ca7ea2feefc88ecb5ed6356ed963f47dc9137f82526fdd25d618ea626d0803f".into(),
        }
    }

    fn journal_stage_fixture(parent: &Fixture) -> WindowsQuarantineProbe {
        private_fixture_acl(&parent.0);
        let root = WindowsQuarantineProbe::provision(&parent.0).unwrap();
        private_fixture_file(&root.path.join(stage_leaf(&ticket())), b"keep");
        root
    }

    fn private_fixture_file(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
        private_fixture_acl(path);
    }

    #[test]
    fn journal_binding_keeps_stage_and_members_locked_and_refuses_set_change() {
        use std::{sync::atomic::Ordering, time::Duration};

        let parent = Fixture::new();
        let root = journal_stage_fixture(&parent);
        let database = root.path.join("model-stage.sqlite3");
        let rollback = root.path.join("model-stage.sqlite3-journal");
        let wal = root.path.join("model-stage.sqlite3-wal");
        private_fixture_file(&database, b"database fixture");
        private_fixture_file(&rollback, b"rollback fixture");
        let artifact = ticket();
        let checkpoint = kept_prefix(&artifact);
        let mut bound = root
            .lock_existing_stage(artifact)
            .unwrap()
            .bind_existing_journal()
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(30);
        let cancel = AtomicBool::new(true);
        assert_eq!(
            bound.verify_resume_prefix(&checkpoint, deadline, &cancel),
            Err(StageError::Cancelled)
        );
        cancel.store(false, Ordering::Relaxed);
        assert_eq!(
            bound.verify_resume_prefix(&checkpoint, deadline, &cancel),
            Ok(())
        );
        assert!(File::open(root.path.join(stage_leaf(&ticket()))).is_err());
        assert!(OpenOptions::new().write(true).open(&database).is_err());
        assert!(OpenOptions::new().write(true).open(&rollback).is_err());
        assert!(fs::rename(&rollback, root.path.join("renamed")).is_err());
        assert_eq!(fs::read(&database).unwrap(), b"database fixture");

        private_fixture_file(&wal, b"new sidecar");
        assert_eq!(bound.revalidate(), Err(ProbeError::UnsafeJournal));
        assert_eq!(
            bound.verify_resume_prefix(&checkpoint, deadline, &cancel),
            Err(StageError::CheckpointRejected)
        );
        drop(bound);
        assert_eq!(fs::read(&rollback).unwrap(), b"rollback fixture");
        assert_eq!(fs::read(&wal).unwrap(), b"new sidecar");
        assert_eq!(fs::read(root.path.join(stage_leaf(&ticket()))).unwrap(), b"keep");

        drop(root);
        let reopened = WindowsQuarantineProbe::provision(&parent.0).unwrap();
        let mut bound = reopened
            .lock_existing_stage(ticket())
            .unwrap()
            .bind_existing_journal()
            .unwrap();
        assert_eq!(
            bound.verify_resume_prefix(&checkpoint, deadline, &cancel),
            Ok(())
        );
    }

    #[test]
    fn journal_binding_refuses_missing_linked_and_busy_members_without_mutation() {
        let parent = Fixture::new();
        let outside = Fixture::new();
        let root = journal_stage_fixture(&parent);
        let database = root.path.join("model-stage.sqlite3");
        let sidecar = root.path.join("model-stage.sqlite3-shm");
        let bind = || root.lock_existing_stage(ticket()).unwrap().bind_existing_journal();

        assert!(matches!(bind(), Err(ProbeError::UnsafeJournal)));
        assert!(!database.exists());
        private_fixture_file(&sidecar, b"orphan fixture");
        assert!(matches!(bind(), Err(ProbeError::UnsafeJournal)));
        assert_eq!(fs::read(&sidecar).unwrap(), b"orphan fixture");
        fs::remove_file(&sidecar).unwrap();

        private_fixture_file(&database, b"database fixture");
        let writer = OpenOptions::new().write(true).open(&database).unwrap();
        assert!(matches!(bind(), Err(ProbeError::Unavailable)));
        drop(writer);
        assert!(bind().is_ok());

        let absent = outside.0.join("absent");
        symlink_file(&absent, &sidecar).unwrap();
        assert!(matches!(bind(), Err(ProbeError::UnsafeJournal)));
        assert!(fs::symlink_metadata(&sidecar).unwrap().file_type().is_symlink());
        assert!(!absent.exists());
        fs::remove_file(&sidecar).unwrap();

        let external_alias = outside.0.join("hardlink");
        fs::hard_link(&database, &external_alias).unwrap();
        assert!(matches!(bind(), Err(ProbeError::UnsafeJournal)));
        assert_eq!(fs::read(&database).unwrap(), b"database fixture");
        assert_eq!(fs::read(&external_alias).unwrap(), b"database fixture");
    }

    #[test]
    fn journal_binding_requires_provenance_from_the_provisioning_path() {
        let parent = Fixture::new();
        let provisioned = journal_stage_fixture(&parent);
        let database = provisioned.path.join("model-stage.sqlite3");
        private_fixture_file(&database, b"database fixture");

        // A literal read probe can acquire the same local NTFS directory and
        // stage. Only the provisioning path can supply quarantine provenance.
        let literal = WindowsQuarantineProbe::from_trusted_directory(&provisioned.path).unwrap();
        let stage = literal.lock_existing_stage(ticket()).unwrap();
        assert!(matches!(
            stage.bind_existing_journal(),
            Err(ProbeError::UnsafeDirectory)
        ));
        assert_eq!(fs::read(&database).unwrap(), b"database fixture");
        assert!(provisioned
            .lock_existing_stage(ticket())
            .unwrap()
            .bind_existing_journal()
            .is_ok());
    }

    #[test]
    fn locked_resume_prefix_requires_exact_ticket_length_and_content() {
        use std::time::Duration;

        let f = Fixture::new();
        let ticket = ticket();
        let path = f.0.join(stage_leaf(&ticket));
        fs::write(&path, b"keep").unwrap();
        private_fixture_acl(&f.0);
        private_fixture_acl(&path);
        let root = WindowsQuarantineProbe::from_trusted_directory(&f.0).unwrap();
        let checkpoint = kept_prefix(&ticket);
        let mut stage = root.lock_existing_stage(ticket).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let cancel = AtomicBool::new(false);
        assert_eq!(stage.verify_resume_prefix(&checkpoint, deadline, &cancel), Ok(()));

        let mut wrong_ticket = checkpoint.clone();
        wrong_ticket.plan_sha256 = "0".repeat(64);
        let mut wrong_digest = checkpoint.clone();
        wrong_digest.prefix_sha256 = "0".repeat(64);
        let mut shorter_prefix = checkpoint.clone();
        shorter_prefix.offset = 3;
        shorter_prefix.prefix_sha256 =
            "2bce189a88f21ae3c9f4e0b6aed0893dd02a34f384cc7a726494bb56c796358f".into();
        for mismatch in [wrong_ticket, wrong_digest, shorter_prefix] {
            assert_eq!(
                stage.verify_resume_prefix(&mismatch, deadline, &cancel),
                Err(StageError::ResumeMismatch)
            );
        }
        assert_eq!(
            stage.verify_resume_prefix(&checkpoint, deadline, &AtomicBool::new(true)),
            Err(StageError::Cancelled)
        );
        assert_eq!(
            stage.verify_resume_prefix(&checkpoint, Instant::now(), &cancel),
            Err(StageError::Deadline)
        );
        assert!(File::open(&path).is_err());
        drop(stage);
        assert_eq!(fs::read(&path).unwrap(), b"keep");
    }

    #[test]
    fn private_acquisition_refuses_unrelated_retained_directory_chain() {
        let a=Fixture::new();let b=Fixture::new();
        let p=a.0.join(stage_leaf(&ticket()));
        fs::write(&p,b"keep").unwrap();
        private_fixture_acl(&a.0);private_fixture_acl(&p);private_fixture_acl(&b.0);
        let correct=WindowsQuarantineProbe::from_trusted_directory(&a.0).unwrap();
        assert!(correct.probe_private_stage(&ticket()).is_ok());
        drop(correct);
        let unrelated=WindowsQuarantineProbe::from_trusted_directory(&b.0).unwrap();
        let wrong = WindowsQuarantineProbe {
            path: a.0.clone(),
            ..unrelated
        };
        assert!(matches!(wrong.probe_private_stage(&ticket()),Err(ProbeError::UnsafeDirectory)));
        assert!(matches!(wrong.lock_existing_stage(ticket()),Err(ProbeError::UnsafeDirectory)));
        assert_eq!(fs::read(&p).unwrap(),b"keep");
    }
    #[test]
    fn ancestor_handles_refuse_ordinary_rename_while_held() {
        let f=Fixture::new();
        let parent=f.0.join("parent");
        let child=parent.join("quarantine");
        let renamed=f.0.join("renamed");
        fs::create_dir_all(&child).unwrap();
        let root=WindowsQuarantineProbe::from_trusted_directory(&child).unwrap();
        assert!(fs::rename(&parent,&renamed).is_err());
        drop(root);
        fs::rename(&parent,&renamed).unwrap();
    }
    #[test]
    fn refuses_directory_and_stage_reparse_points_without_following_targets() {
        let f=Fixture::new();
        let outside=f.0.join("outside");
        let inside=f.0.join("quarantine");
        fs::create_dir(&outside).unwrap();
        fs::create_dir(&inside).unwrap();
        let link=f.0.join("alias");
        symlink_dir(&outside,&link).unwrap();
        assert!(WindowsQuarantineProbe::from_trusted_directory(&link).is_err());
        let target=outside.join("asset");
        fs::write(&target,b"keep").unwrap();
        let t=ticket();
        let stage=inside.join(stage_leaf(&t));
        symlink_file(&target,&stage).unwrap();
        let root=WindowsQuarantineProbe::from_trusted_directory(&inside).unwrap();
        assert!(root.probe_stage(&t).is_err());
        assert_eq!(fs::read(&target).unwrap(),b"keep");
        fs::remove_file(stage).unwrap();
        fs::remove_dir(link).unwrap();
    }
}
