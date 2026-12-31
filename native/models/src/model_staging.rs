//! Explicitly approved pinned model-file plans and bounded private staging.
//! No public network, filesystem path acquisition, installation, activation,
//! execution, qualified evidence or research transmission.
use crate::catalogue::valid_public_id;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime};

const MAX_PARTS: usize = 128;
const CHUNK: usize = 256 * 1024;
const PROGRESS_INTERVAL: u64 = 4 * 1024 * 1024;
const CHECKPOINT_INTERVAL: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArtifactSpec {
    pub filename: String,
    pub bytes: u64,
    pub expected_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedModelManifest {
    repository: String,
    revision: String,
    parts: Vec<ArtifactSpec>,
    total_bytes: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StageError {
    InvalidManifest,
    NotAuthorized,
    StorageUnknown,
    InsufficientStorage,
    InvalidStagingFile,
    ResumeMismatch,
    CheckpointRejected,
    SourceTooShort,
    SourceTooLong,
    HashMismatch,
    Changed,
    Cancelled,
    Deadline,
    Io,
}

pub(crate) fn lower_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn safe_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".gguf") else { return false; };
    if stem.is_empty() || name.len() > 200 || !stem.as_bytes()[0].is_ascii_alphanumeric()
        || !stem.as_bytes()[stem.len()-1].is_ascii_alphanumeric()
        || stem.contains("..")
        || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return false;
    }
    // Windows reserved device names are invalid on every target, even with
    // extensions. Restrict to portable single-component GGUF file names.
    let first = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    !matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL" |
        "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" |
        "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9")
}

fn shard_suffix(name: &str) -> Option<(&str, usize, usize)> {
    let stem = name.strip_suffix(".gguf")?;
    let (left, count) = stem.rsplit_once("-of-")?;
    let (prefix, index) = left.rsplit_once('-')?;
    if prefix.is_empty() || index.len() != 5 || count.len() != 5
        || !index.bytes().all(|b| b.is_ascii_digit())
        || !count.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((prefix, index.parse().ok()?, count.parse().ok()?))
}

impl PinnedModelManifest {
    /// Metadata is an expected artifact identity supplied by a reviewed
    /// acquisition adapter; it is not authenticity, license or quality proof.
    /// No arbitrary URLs, nested paths or executable files are accepted.
    pub fn new(repository: String, revision: String, mut parts: Vec<ArtifactSpec>) -> Result<Self, StageError> {
        if !valid_public_id(&repository) || !lower_hex(&revision, 40)
            || parts.is_empty() || parts.len() > MAX_PARTS
        {
            return Err(StageError::InvalidManifest);
        }
        let mut names = BTreeSet::new();
        let mut digests = BTreeSet::new();
        let mut total_bytes = 0u64;
        for part in &parts {
            if !safe_filename(&part.filename) || part.bytes == 0
                || !lower_hex(&part.expected_sha256, 64)
                || !names.insert(part.filename.to_ascii_lowercase())
                || !digests.insert(part.expected_sha256.clone())
            {
                return Err(StageError::InvalidManifest);
            }
            total_bytes = total_bytes.checked_add(part.bytes).ok_or(StageError::InvalidManifest)?;
        }
        parts.sort_by(|a,b| a.filename.cmp(&b.filename));
        let count = parts.len();
        if count > 1 || parts[0].filename.contains("-of-") {
            let (prefix, _, _) = shard_suffix(&parts[0].filename).ok_or(StageError::InvalidManifest)?;
            for (position, part) in parts.iter().enumerate() {
                let (stem, index, declared_count) = shard_suffix(&part.filename).ok_or(StageError::InvalidManifest)?;
                if stem != prefix || index != position + 1 || declared_count != count {
                    return Err(StageError::InvalidManifest);
                }
            }
        }
        Ok(Self { repository, revision, parts, total_bytes })
    }

    pub fn repository(&self) -> &str { &self.repository }
    pub fn revision(&self) -> &str { &self.revision }
    pub fn parts(&self) -> &[ArtifactSpec] { &self.parts }
    pub fn total_bytes(&self) -> u64 { self.total_bytes }

    /// Local transfer-plan identity, not scientific model-content identity.
    /// Bind the complete validated canonical manifest, not just one shard.
    /// V1: domain and NUL (`autoference:local-copy:v1` for an empty
    /// repository, else `autoference:model-transfer-plan:v1`), so a local copy
    /// never shares a plan identity with a hub transfer. Then length-prefixed
    /// ASCII repository/revision, part
    /// count, then each sorted filename, u64 size, length-prefixed SHA-256.
    /// All integer fields and lengths are unsigned 64-bit big-endian.
    pub fn plan_sha256(&self) -> String {
        fn field(hash: &mut Sha256, value: &str) {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        }
        let mut hash = Sha256::new();
        if self.repository.is_empty() {
            hash.update(b"autoference:local-copy:v1\0");
        } else {
            hash.update(b"autoference:model-transfer-plan:v1\0");
        }
        field(&mut hash, &self.repository);
        field(&mut hash, &self.revision);
        hash.update((self.parts.len() as u64).to_be_bytes());
        for part in &self.parts {
            field(&mut hash, &part.filename);
            hash.update(part.bytes.to_be_bytes());
            field(&mut hash, &part.expected_sha256);
        }
        digest_hex(hash)
    }

    /// The caller previews exactly this manifest and storage requirement,
    /// obtains fresh approval, verifies destination ownership and independently
    /// measures free storage. Unknown storage fails closed. For now require the
    /// whole model budget even when some bytes are already staged.
    pub fn authorize(self, affirmative: bool, storage: StorageBudget) -> Result<AuthorizedModelTransfer, StageError> {
        if !affirmative { return Err(StageError::NotAuthorized); }
        let free = storage.free_bytes.ok_or(StageError::StorageUnknown)?;
        if storage.authorized_additional_bytes < self.total_bytes
            || free.checked_sub(storage.reserve_bytes).is_none_or(|available| available < self.total_bytes)
        {
            return Err(StageError::InsufficientStorage);
        }
        Ok(AuthorizedModelTransfer { manifest: self, reserve_bytes: storage.reserve_bytes })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StorageBudget {
    pub free_bytes: Option<u64>,
    pub reserve_bytes: u64,
    pub authorized_additional_bytes: u64,
}

pub struct AuthorizedModelTransfer { manifest: PinnedModelManifest, reserve_bytes: u64 }

/// A single-use ticket for one artifact of the explicitly approved revision.
pub struct ArtifactTicket {
    plan_sha256: String,
    repository: String,
    revision: String,
    spec: ArtifactSpec,
    reserve_bytes: u64,
}
impl AuthorizedModelTransfer {
    pub fn into_tickets(self) -> Vec<ArtifactTicket> {
        let plan_sha256 = self.manifest.plan_sha256();
        let PinnedModelManifest { repository, revision, parts, .. } = self.manifest;
        parts.into_iter().map(|spec| ArtifactTicket {
            plan_sha256: plan_sha256.clone(), repository: repository.clone(), revision: revision.clone(), spec,
            reserve_bytes: self.reserve_bytes,
        }).collect()
    }
}
impl ArtifactTicket {
    pub fn plan_sha256(&self) -> &str { &self.plan_sha256 }
    pub fn repository(&self) -> &str { &self.repository }
    pub fn revision(&self) -> &str { &self.revision }
    pub fn spec(&self) -> &ArtifactSpec { &self.spec }
    /// The separately approved free-space floor persists with this ticket.
    /// This is a policy input, never a current capacity observation.
    pub fn reserve_bytes(&self) -> u64 { self.reserve_bytes }
}

/// A resume checkpoint is an expected local staging record, not a remote
/// ETag or trust proof. The caller must separately authenticate its local
/// journal, verify the pinned exact response range, and obtain fresh approval.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResumeCheckpoint {
    pub plan_sha256: String,
    pub repository: String,
    pub revision: String,
    pub spec: ArtifactSpec,
    pub offset: u64,
    pub prefix_sha256: String,
}

pub enum StagingMode {
    Fresh,
    Resume(ResumeCheckpoint),
}

/// Bytes matched the expected per-file digest on read-back. The open handle
/// remains local; this is not immutable provenance, model content identity,
/// structural/quality validation, a published installation or permission
/// to load the model. The trusted caller still owns quarantine and lifecycle.
pub struct StagedArtifact {
    file: File,
    spec: ArtifactSpec,
    // Preserve the full authorized transfer-plan binding across readback.
    plan_sha256: String,
}
impl StagedArtifact {
    pub fn spec(&self) -> &ArtifactSpec { &self.spec }
    pub fn into_file(self) -> File { self.file }
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), StageError> {
    if cancel.load(Ordering::Acquire) { return Err(StageError::Cancelled); }
    if Instant::now() >= deadline { return Err(StageError::Deadline); }
    Ok(())
}

#[derive(Eq, PartialEq)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
    #[cfg(unix)]
    change: (i64,i64),
}
fn stamp(file: &File) -> Result<Stamp, StageError> {
    let meta = file.metadata().map_err(|_| StageError::Io)?;
    if !meta.is_file() { return Err(StageError::InvalidStagingFile); }
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Stamp { bytes: meta.len(), modified: meta.modified().map_err(|_| StageError::Io)?,
        #[cfg(unix)]
        change: (meta.ctime(), meta.ctime_nsec()),
    })
}

fn read_chunk<R: Read>(source: &mut R, out: &mut [u8], deadline: Instant, cancel: &AtomicBool) -> Result<usize, StageError> {
    loop {
        check(deadline, cancel)?;
        match source.read(out) {
            Ok(n) if n <= out.len() => return Ok(n),
            Ok(_) => return Err(StageError::Io),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(StageError::Io),
        }
    }
}

fn readback_range(file: &mut File, start: u64, bytes: u64, buffer: &mut [u8], hash: &mut Sha256,
                  deadline: Instant, cancel: &AtomicBool) -> Result<(), StageError> {
    if file.seek(SeekFrom::Start(start)).map_err(|_| StageError::Io)? != start { return Err(StageError::Io); }
    let mut remaining = bytes;
    while remaining > 0 {
        let want = remaining.min(buffer.len() as u64) as usize;
        let n = read_chunk(file, &mut buffer[..want], deadline, cancel)?;
        if n == 0 { return Err(StageError::Changed); }
        hash.update(&buffer[..n]);
        remaining -= n as u64;
    }
    check(deadline, cancel)?;
    Ok(())
}

fn digest_hex(hash: Sha256) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for b in hash.finalize() { write!(&mut hex, "{b:02x}").expect("String formatting is infallible"); }
    hex
}

fn digest_prefix(file: &mut File, bytes: u64, buffer: &mut [u8], deadline: Instant, cancel: &AtomicBool) -> Result<String, StageError> {
    let mut hash = Sha256::new();
    readback_range(file,0,bytes,buffer,&mut hash,deadline,cancel)?;
    Ok(digest_hex(hash))
}

/// Stage a bounded stream into an already exclusively acquired private
/// quarantine file (fresh file must be create-new; resume must be owned and
/// journal-verified). The trusted caller must NOT pass user assets, provider
/// caches, arbitrary renderer paths or shared handles. This function never
/// opens/reopens, removes, renames, truncates or publishes filesystem paths.
/// The caller must independently verify current storage reserves throughout
/// transfer and exact pinned source/range semantics. Failure leaves bytes in
/// quarantine for explicit cleanup or verified resume; never marks installed.
/// Deadlines/cancellation are cooperative between blocking I/O operations.
pub fn stage_artifact<R: Read, P: FnMut(u64,u64)>(
    ticket: ArtifactTicket,
    file: File,
    source: &mut R,
    mode: StagingMode,
    deadline: Instant,
    cancel: &AtomicBool,
    mut progress: P,
) -> Result<StagedArtifact, StageError> {
    stage_internal(ticket,file,source,mode,deadline,cancel,&mut progress,None,CHECKPOINT_INTERVAL)
}

/// Like stage_artifact, but emit durable, plan-bound prefix evidence at most
/// once per 64 MiB of new data (plus at most one chunk of overshoot).
/// The trusted callback must persist the exact checkpoint transactionally,
/// returning true only after success. A rejected checkpoint stops writes;
/// unjournaled bytes remain quarantined. No automatic cleanup or resume.
/// Progress alone is NOT durable evidence. The final complete-file digest
/// is still independently re-read; the caller records completion separately.
pub fn stage_artifact_with_checkpoints<R: Read, P: FnMut(u64,u64), C: FnMut(&ResumeCheckpoint)->bool>(
    ticket: ArtifactTicket,
    file: File,
    source: &mut R,
    mode: StagingMode,
    deadline: Instant,
    cancel: &AtomicBool,
    mut progress: P,
    mut checkpoint: C,
) -> Result<StagedArtifact, StageError> {
    stage_internal(ticket,file,source,mode,deadline,cancel,&mut progress,Some(&mut checkpoint),CHECKPOINT_INTERVAL)
}

fn stage_internal<R: Read, P: FnMut(u64,u64)>(
    ticket: ArtifactTicket,
    file: File,
    source: &mut R,
    mode: StagingMode,
    deadline: Instant,
    cancel: &AtomicBool,
    progress: &mut P,
    persist_checkpoint: Option<&mut dyn FnMut(&ResumeCheckpoint)->bool>,
    checkpoint_interval: u64,
) -> Result<StagedArtifact, StageError> {
    stage_internal_with_writer(ticket,file,source,mode,deadline,cancel,progress,
        persist_checkpoint,checkpoint_interval,&mut |file,bytes| file.write_all(bytes))
}

// Private fault-injection seam. Production always supplies File::write_all.
fn stage_internal_with_writer<R: Read, P: FnMut(u64,u64)>(
    ticket: ArtifactTicket,
    mut file: File,
    source: &mut R,
    mode: StagingMode,
    deadline: Instant,
    cancel: &AtomicBool,
    progress: &mut P,
    mut persist_checkpoint: Option<&mut dyn FnMut(&ResumeCheckpoint)->bool>,
    checkpoint_interval: u64,
    write_chunk: &mut dyn FnMut(&mut File,&[u8])->std::io::Result<()>,
) -> Result<StagedArtifact, StageError> {
    check(deadline, cancel)?;
    let initial = stamp(&file)?;
    let mut buffer = vec![0u8; CHUNK];
    let mut readback_hash = Sha256::new();
    let offset = match mode {
        StagingMode::Fresh if initial.bytes == 0 => 0,
        StagingMode::Fresh => return Err(StageError::InvalidStagingFile),
        StagingMode::Resume(checkpoint) => {
            if checkpoint.plan_sha256 != ticket.plan_sha256
                || checkpoint.repository != ticket.repository || checkpoint.revision != ticket.revision
                || checkpoint.spec != ticket.spec || checkpoint.offset == 0
                || checkpoint.offset >= ticket.spec.bytes || checkpoint.offset != initial.bytes
                || !lower_hex(&checkpoint.prefix_sha256, 64)
            {
                return Err(StageError::ResumeMismatch);
            }
            readback_range(&mut file,0,checkpoint.offset,&mut buffer,&mut readback_hash,deadline,cancel)?;
            if digest_hex(readback_hash.clone()) != checkpoint.prefix_sha256
                || stamp(&file)? != initial
            {
                return Err(StageError::ResumeMismatch);
            }
            checkpoint.offset
        }
    };
    if file.seek(SeekFrom::End(0)).map_err(|_| StageError::Io)? != offset {
        return Err(StageError::Changed);
    }
    let total = ticket.spec.bytes;
    let mut done = offset;
    let mut last_reported = offset;
    let mut durable_offset = offset;
    progress(done, total);
    while done < total {
        let want = (total-done).min(CHUNK as u64) as usize;
        let n = read_chunk(source, &mut buffer[..want], deadline, cancel)?;
        if n == 0 { return Err(StageError::SourceTooShort); }
        check(deadline, cancel)?;
        write_chunk(&mut file,&buffer[..n]).map_err(|_| StageError::Io)?;
        done += n as u64;
        if done - last_reported >= PROGRESS_INTERVAL {
            progress(done, total);
            last_reported = done;
        }
        // Independent, incremental readback: each newly checkpointed byte
        // is re-read once. Existing resumed prefix is fully re-read above.
        // Changes to older bytes are caught on resume or final full readback,
        // not an immutable-file guarantee; exclusive ownership is mandatory.
        if done < total && done-durable_offset>=checkpoint_interval {
            if let Some(callback) = persist_checkpoint.as_deref_mut() {
                check(deadline,cancel)?;
                file.sync_all().map_err(|_|StageError::Io)?;
                let before = stamp(&file)?;
                if before.bytes!=done { return Err(StageError::Changed); }
                readback_range(&mut file,durable_offset,done-durable_offset,&mut buffer,&mut readback_hash,deadline,cancel)?;
                if stamp(&file)?!=before || file.seek(SeekFrom::End(0)).map_err(|_|StageError::Io)?!=done {
                    return Err(StageError::Changed);
                }
                check(deadline,cancel)?;
                let evidence = ResumeCheckpoint {
                    plan_sha256:ticket.plan_sha256.clone(), repository:ticket.repository.clone(),
                    revision:ticket.revision.clone(), spec:ticket.spec.clone(), offset:done,
                    prefix_sha256:digest_hex(readback_hash.clone()),
                };
                if !callback(&evidence) { return Err(StageError::CheckpointRejected); }
                durable_offset = done;
                check(deadline,cancel)?;
            }
        }
    }
    if read_chunk(source, &mut buffer[..1], deadline, cancel)? != 0 {
        return Err(StageError::SourceTooLong);
    }
    check(deadline, cancel)?;
    file.sync_all().map_err(|_| StageError::Io)?;
    let before = stamp(&file)?;
    if before.bytes != total { return Err(StageError::Changed); }
    let actual = digest_prefix(&mut file, total, &mut buffer, deadline, cancel)?;
    if stamp(&file)? != before { return Err(StageError::Changed); }
    if actual != ticket.spec.expected_sha256 { return Err(StageError::HashMismatch); }
    check(deadline, cancel)?;
    if file.seek(SeekFrom::Start(0)).map_err(|_| StageError::Io)? != 0 { return Err(StageError::Io); }
    progress(total, total);
    check(deadline, cancel)?;
    Ok(StagedArtifact { file, spec: ticket.spec, plan_sha256: ticket.plan_sha256 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Cursor;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;

    static SEQ: AtomicU64 = AtomicU64::new(0);
    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    const WORLD: &str = "486ea46224d1bb4fb680f34f7c9ad96a8f24ec88be73ea8e5a6c65260e9cb8a7";
    const HE: &str = "372f7e2fd2d01ce2a1d71dc072acbba4c6fd25a1087cd7f153f4ec0ce37e1ede";
    struct Fixture { dir: PathBuf }
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("autoference-stage-{}-{}-{}",std::process::id(),
                SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&dir).unwrap();
            Self { dir }
        }
        fn file(&self, prefix: &[u8]) -> File {
            let mut f = OpenOptions::new().create_new(true).read(true).write(true).open(self.dir.join("private-stage")).unwrap();
            f.write_all(prefix).unwrap();
            f.sync_all().unwrap();
            f
        }
    }
    impl Drop for Fixture { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); } }
    fn spec(filename: &str, digest: &str, bytes: u64) -> ArtifactSpec {
        ArtifactSpec { filename: filename.to_owned(), expected_sha256: digest.to_owned(), bytes }
    }
    fn manifest(parts: Vec<ArtifactSpec>) -> Result<PinnedModelManifest, StageError> {
        PinnedModelManifest::new("fixture/model".to_owned(), "a".repeat(40), parts)
    }
    fn budget() -> StorageBudget {
        StorageBudget { free_bytes: Some(1000), reserve_bytes: 100, authorized_additional_bytes: 100 }
    }
    fn ticket() -> ArtifactTicket {
        manifest(vec![spec("model.gguf", HELLO, 5)]).unwrap().authorize(true,budget()).unwrap().into_tickets().pop().unwrap()
    }
    fn checkpoint() -> ResumeCheckpoint {
        ResumeCheckpoint { plan_sha256: ticket().plan_sha256().to_owned(),
            repository: "fixture/model".to_owned(), revision: "a".repeat(40),
            spec: spec("model.gguf", HELLO,5), offset: 2, prefix_sha256: HE.to_owned() }
    }
    fn stage(file: File, data: &[u8], mode: StagingMode) -> Result<StagedArtifact, StageError> {
        stage_artifact(ticket(), file, &mut Cursor::new(data), mode, Instant::now()+Duration::from_secs(60), &AtomicBool::new(false), |_,_| {})
    }

    #[test]
    fn manifest_pins_revision_canonical_order_and_total() {
        let m = manifest(vec![spec("model-00002-of-00002.gguf",WORLD,5),spec("model-00001-of-00002.gguf",HELLO,5)]).unwrap();
        assert_eq!(m.total_bytes(),10);
        assert_eq!(m.parts()[0].filename,"model-00001-of-00002.gguf");
        assert!(PinnedModelManifest::new("fixture/model".to_owned(),"main".to_owned(),m.parts().to_vec()).is_err());
    }
    #[test]
    fn complete_plan_identity_matches_independent_v1_vector() {
        let a = spec("model-00001-of-00002.gguf",HELLO,5);
        let b = spec("model-00002-of-00002.gguf",WORLD,5);
        let m = manifest(vec![b.clone(),a.clone()]).unwrap();
        let digest = "3ac3e473c3f15ca3a30d77908b5130c67fa15afac178843c364bdbca55dd76ea";
        assert_eq!(m.plan_sha256(),digest);
        assert_eq!(manifest(vec![a.clone(),b.clone()]).unwrap().plan_sha256(),digest);
        let changed = PinnedModelManifest::new("fixture/model".to_owned(),"b".repeat(40),vec![a.clone(),b.clone()]).unwrap();
        assert_ne!(changed.plan_sha256(),digest);
        let renamed = PinnedModelManifest::new("another/model".to_owned(),"a".repeat(40),vec![a.clone(),b.clone()]).unwrap();
        assert_ne!(renamed.plan_sha256(),digest);
        let mut other = b.clone();
        other.bytes += 1;
        assert_ne!(manifest(vec![a.clone(),other]).unwrap().plan_sha256(),digest);
        let mut other = b;
        other.expected_sha256 = "e".repeat(64);
        assert_ne!(manifest(vec![a,other]).unwrap().plan_sha256(),digest);
        assert!(m.authorize(true,budget()).unwrap().into_tickets().iter().all(|t|t.plan_sha256()==digest));
    }
    #[test]
    fn resume_refuses_a_checkpoint_from_another_complete_plan() {
        let f = Fixture::new();
        let mut checkpoint = checkpoint();
        checkpoint.plan_sha256 = "e".repeat(64);
        assert!(matches!(stage(f.file(b"he"),b"llo",StagingMode::Resume(checkpoint)),Err(StageError::ResumeMismatch)));
        assert_eq!(fs::read(f.dir.join("private-stage")).unwrap(),b"he");
    }
    #[test]
    fn refuses_paths_executables_reserved_names_and_invalid_shards() {
        for name in ["../model.gguf","dir/model.gguf","dir\\model.gguf","model.py","CON.gguf","model..gguf",
                     "model-00002-of-00002.gguf","model-00001-of-00002.gguf","model-1-of-2.gguf"] {
            assert_eq!(manifest(vec![spec(name,HELLO,5)]),Err(StageError::InvalidManifest),"{name}");
        }
        assert!(manifest(vec![spec("a-00001-of-00002.gguf",HELLO,5),spec("b-00002-of-00002.gguf",WORLD,5)]).is_err());
        assert!(manifest(vec![spec("a-00001-of-00002.gguf",HELLO,5),spec("a-00002-of-00002.gguf",HELLO,5)]).is_err());
        assert!(manifest(vec![spec("model.gguf","bad",5)]).is_err());
    }
    #[test]
    fn authorization_and_unknown_or_insufficient_storage_fail_closed() {
        let m = manifest(vec![spec("model.gguf",HELLO,5)]).unwrap();
        assert!(matches!(m.clone().authorize(false,budget()),Err(StageError::NotAuthorized)));
        assert!(matches!(m.clone().authorize(true,StorageBudget { free_bytes:None,..budget() }),Err(StageError::StorageUnknown)));
        assert!(matches!(m.clone().authorize(true,StorageBudget { free_bytes:Some(104),..budget() }),Err(StageError::InsufficientStorage)));
        assert!(matches!(m.authorize(true,StorageBudget { authorized_additional_bytes:4,..budget() }),Err(StageError::InsufficientStorage)));
    }
    #[test]
    fn exact_fresh_bytes_are_readback_verified_with_bounded_progress() {
        let f = Fixture::new();
        let mut reports = Vec::new();
        let result = stage_artifact(ticket(),f.file(b""),&mut Cursor::new(b"hello"),StagingMode::Fresh,
            Instant::now()+Duration::from_secs(60),&AtomicBool::new(false),|n,t| reports.push((n,t))).unwrap();
        assert_eq!(reports,vec![(0,5),(5,5)]);
        assert_eq!(result.spec().expected_sha256,HELLO);
        let mut bytes=Vec::new();
        result.into_file().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes,b"hello");
    }
    #[test]
    fn refuses_truncated_excess_and_wrong_hash_without_promotion() {
        for (data,error) in [(&b"hell"[..],StageError::SourceTooShort),(&b"hello!"[..],StageError::SourceTooLong),(&b"world"[..],StageError::HashMismatch)] {
            let f=Fixture::new();
            assert!(matches!(stage(f.file(b""),data,StagingMode::Fresh),Err(e) if e==error));
            assert!(fs::metadata(f.dir.join("private-stage")).unwrap().len()<=5);
        }
    }
    #[test]
    fn resume_checks_pinned_identity_prefix_and_exact_remainder() {
        let f=Fixture::new();
        assert!(stage(f.file(b"he"),b"llo",StagingMode::Resume(checkpoint())).is_ok());
        let f=Fixture::new();
        assert!(matches!(stage(f.file(b"xx"),b"llo",StagingMode::Resume(checkpoint())),Err(StageError::ResumeMismatch)));
        assert_eq!(fs::read(f.dir.join("private-stage")).unwrap(),b"xx");
        let f=Fixture::new();
        let mut wrong=checkpoint(); wrong.revision="b".repeat(40);
        assert!(matches!(stage(f.file(b"he"),b"llo",StagingMode::Resume(wrong)),Err(StageError::ResumeMismatch)));
        let f=Fixture::new();
        assert!(matches!(stage(f.file(b"he"),b"llo",StagingMode::Fresh),Err(StageError::InvalidStagingFile)));
    }
    struct TwoByteReads<'a>(Cursor<&'a [u8]>);
    impl Read for TwoByteReads<'_> {
        fn read(&mut self,out:&mut [u8])->std::io::Result<usize> {
            let count=out.len().min(2);
            self.0.read(&mut out[..count])
        }
    }
    #[test]
    fn durable_checkpoint_rechecks_bytes_and_full_plan_before_callback() {
        let f=Fixture::new();
        let mut saved=Vec::new();
        let plan=ticket().plan_sha256().to_owned();
        let result=stage_internal(ticket(),f.file(b""),&mut TwoByteReads(Cursor::new(&b"hello"[..])),
            StagingMode::Fresh,Instant::now()+Duration::from_secs(60),&AtomicBool::new(false),
            &mut |_,_|{},Some(&mut |cp:&ResumeCheckpoint|{saved.push(cp.clone());true}),2).unwrap();
        assert_eq!(saved.iter().map(|cp|cp.offset).collect::<Vec<_>>(),vec![2,4]);
        assert_eq!(saved[0].prefix_sha256,HE);
        assert!(saved.iter().all(|cp|cp.plan_sha256==plan));
        let mut bytes=Vec::new();
        result.into_file().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes,b"hello");
        // Resume independently verifies the prior prefix and continues the
        // incremental digest over newly durable bytes, not just the suffix.
        let f=Fixture::new();
        let mut resumed=Vec::new();
        stage_internal(ticket(),f.file(b"he"),&mut TwoByteReads(Cursor::new(&b"llo"[..])),
            StagingMode::Resume(saved[0].clone()),Instant::now()+Duration::from_secs(60),&AtomicBool::new(false),
            &mut |_,_|{},Some(&mut |cp:&ResumeCheckpoint|{resumed.push(cp.clone());true}),2).unwrap();
        assert_eq!(resumed,vec![saved[1].clone()]);
    }
    #[test]
    fn rejected_durable_checkpoint_stops_additional_writes_without_cleanup() {
        let f=Fixture::new();
        let result=stage_internal(ticket(),f.file(b""),&mut TwoByteReads(Cursor::new(&b"hello"[..])),
            StagingMode::Fresh,Instant::now()+Duration::from_secs(60),&AtomicBool::new(false),
            &mut |_,_|{},Some(&mut |cp:&ResumeCheckpoint|{assert_eq!(cp.offset,2);false}),2);
        assert!(matches!(result,Err(StageError::CheckpointRejected)));
        assert_eq!(fs::read(f.dir.join("private-stage")).unwrap(),b"he");
    }
    #[test]
    fn cancelled_or_expired_transfer_never_writes() {
        for cancel in [false,true] {
            let f=Fixture::new();
            let result=stage_artifact(ticket(),f.file(b""),&mut Cursor::new(b"hello"),StagingMode::Fresh,
                Instant::now(),&AtomicBool::new(cancel),|_,_|{});
            assert!(matches!(result,Err(e) if e==if cancel {StageError::Cancelled} else {StageError::Deadline}));
            assert_eq!(fs::metadata(f.dir.join("private-stage")).unwrap().len(),0);
        }
    }
    #[test]
    fn cancellation_after_initial_progress_preserves_quarantine() {
        let f=Fixture::new();
        let cancel=AtomicBool::new(false);
        let result=stage_artifact(ticket(),f.file(b""),&mut Cursor::new(b"hello"),StagingMode::Fresh,
            Instant::now()+Duration::from_secs(60),&cancel,|_,_|cancel.store(true,Ordering::Release));
        assert!(matches!(result,Err(StageError::Cancelled)));
        assert_eq!(fs::metadata(f.dir.join("private-stage")).unwrap().len(),0);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod owned;

#[cfg(target_os = "windows")]
pub mod windows_probe;

pub mod complete_set;
