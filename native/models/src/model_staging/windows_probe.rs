//! Windows read-only quarantine path and sharing probe. This is deliberately
//! not a staging handle: owner, DACL, volume and single-link file identity
//! are not established by stable std metadata. No file is created or written.
use super::ArtifactTicket;
use std::fs::{File,Metadata,OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::{MetadataExt,OpenOptionsExt};
use std::path::{Path,PathBuf};

// Stable Win32 OpenOptions flags. No new dependency and no unsafe code.
const FILE_READ_ATTRIBUTES:u32=0x80;
const READ_CONTROL:u32=0x0002_0000;
const FILE_LIST_DIRECTORY:u32=0x1;
const FILE_SHARE_READ:u32=0x1;
const FILE_SHARE_WRITE:u32=0x2;
const FILE_FLAG_OPEN_REPARSE_POINT:u32=0x0020_0000;
const FILE_FLAG_BACKUP_SEMANTICS:u32=0x0200_0000;
const FILE_ATTRIBUTE_REPARSE_POINT:u32=0x400;
const MAX_COMPONENTS:usize=64;
const MAX_PATH_UNITS:usize=4096;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ProbeError {
    UnsupportedPath,
    UnsafeDirectory,
    UnsafeStage,
    Missing,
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
fn open_directory(path:&Path,read_control:bool)->Result<File,ProbeError> {
    // Metadata-only access does not participate in Windows share-access
    // accounting. Request directory-list read access (without enumerating)
    // so the no-delete share policy actually participates. No write/delete
    // access or creation is requested.
    let f=OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES|FILE_LIST_DIRECTORY|if read_control {READ_CONTROL} else {0})
        .share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS)
        .open(path).map_err(|_|ProbeError::UnsafeDirectory)?;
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
}

impl WindowsQuarantineProbe {
    pub fn from_trusted_directory(path:&Path)->Result<Self,ProbeError> {
        let chain=path_chain(path)?;
        let mut ancestors=Vec::with_capacity(chain.len());
        // Hold each opened ancestor before opening its next literal child.
        for component in &chain {ancestors.push(open_directory(component,false)?);}
        let path=chain.last().ok_or(ProbeError::UnsupportedPath)?.clone();
        let probe=Self{path,ancestors};
        probe.check_directories()?;
        Ok(probe)
    }
    fn check_directories(&self)->Result<(),ProbeError> {
        if self.ancestors.iter().all(ordinary_directory) {Ok(())}
        else {Err(ProbeError::UnsafeDirectory)}
    }

    /// Bind the existing exclusive read-only probe to the private root and
    /// stage identities. This remains observation only; no write authority.
    pub fn probe_private_stage<'a>(&'a self,ticket:&ArtifactTicket)->Result<ExclusiveStageProbe<'a>,ProbeError> {
        use autoference_windows_fs::{inspect_private,ObjectKind};
        self.check_directories()?;
        // Request READ_CONTROL only for this optional private observation.
        // Existing callers and unrelated ancestors retain the old access mask.
        let root=open_directory(&self.path,true)?;
        let before=inspect_private(&root,ObjectKind::Directory).map_err(|_|ProbeError::UnsafeDirectory)?;
        let stage=self.probe_stage(ticket)?;
        let identity=inspect_private(&stage._file,ObjectKind::StageFile).map_err(|_|ProbeError::UnsafeStage)?;
        let after=inspect_private(&root,ObjectKind::Directory).map_err(|_|ProbeError::UnsafeDirectory)?;
        if !before.same_object(&after) || !after.same_volume(&identity) ||
            identity.bytes()!=stage.observed_bytes {
            return Err(ProbeError::UnsafeStage);
        }
        self.check_directories()?;
        Ok(stage)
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
mod tests {
    use super::*;
    use crate::model_staging::{ArtifactSpec,PinnedModelManifest,StorageBudget};
    use std::{fs,os::windows::fs::{symlink_dir,symlink_file},time::{SystemTime,UNIX_EPOCH}};
    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self {
            let path=std::env::temp_dir().join(format!("autoference-win-probe-{}-{}",
                std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
            fs::create_dir(&path).unwrap();
            // The test runner's temporary base is trusted. Canonicalize it
            // only here, before intentionally constructing attack fixtures.
            Self(fs::canonicalize(path).unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {let _=fs::remove_dir_all(&self.0);}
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
    fn private_fixture_acl(path:&Path) {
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
