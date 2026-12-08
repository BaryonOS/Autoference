//! M04.3 independent complete-set preflight, not publication authority.
//! Reuse the staged handle and full transfer-plan identity; never reopen a
//! pathname, install a file, claim immutable identity or activate a model.
use super::*;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum CompleteSetError {
    Incomplete,
    WrongPlan,
    UnexpectedPart,
    Staging(StageError),
}
impl From<StageError> for CompleteSetError {
    fn from(error:StageError)->Self {Self::Staging(error)}
}

/// Exact ordered manifest coverage and observed full per-part digests.
/// The same open handles remain owned by this set. This is not a trusted
/// filesystem acquisition, model topology/quality/rights check, scientific
/// content identity, durable installation record or permission to publish.
pub struct CompleteStagedSet {
    plan_sha256:String,
    total_bytes:u64,
    parts:Vec<StagedArtifact>,
}
impl CompleteStagedSet {
    pub fn plan_sha256(&self)->&str {&self.plan_sha256}
    pub fn total_bytes(&self)->u64 {self.total_bytes}
    pub fn parts(&self)->impl ExactSizeIterator<Item=&ArtifactSpec> {
        self.parts.iter().map(StagedArtifact::spec)
    }
    /// Return the original open handles in the manifest's canonical order.
    /// The future native publisher must preserve physical ownership, verify
    /// its own root/entry identity, run the shared ordered model observer and
    /// complete the atomic publication/journal protocol separately.
    pub fn into_parts(self)->Vec<StagedArtifact> {self.parts}
}

/// Reject incomplete, duplicate, foreign-plan or changed parts. Re-read all
/// content with the existing bounded digest primitive, and compare transient
/// metadata again across the complete observation. This intentionally does
/// not infer same-user immutability or verify the source of the supplied
/// handles; the caller must have obtained them through the owned quarantine.
pub fn verify_complete_set(manifest:&PinnedModelManifest,mut staged:Vec<StagedArtifact>,
    deadline:Instant,cancel:&AtomicBool)->Result<CompleteStagedSet,CompleteSetError> {
    check(deadline,cancel)?;
    if staged.len()!=manifest.parts().len() {return Err(CompleteSetError::Incomplete);}
    let plan=manifest.plan_sha256();
    if staged.iter().any(|part|part.plan_sha256!=plan) {
        return Err(CompleteSetError::WrongPlan);
    }
    // Manifest::new has already established the canonical order and unique
    // names/digests. Exact spec equality rejects duplicates, extras, stale
    // names and an identically sized part substituted for a different shard.
    staged.sort_by(|a,b|a.spec.filename.cmp(&b.spec.filename));
    if staged.iter().zip(manifest.parts()).any(|(actual,expected)|&actual.spec!=expected) {
        return Err(CompleteSetError::UnexpectedPart);
    }
    let mut stamps=Vec::with_capacity(staged.len());
    let mut buffer=vec![0;CHUNK];
    for part in &staged {
        check(deadline,cancel)?;
        let before=stamp(&part.file)?;
        if before.bytes!=part.spec.bytes {return Err(StageError::Changed.into());}
        stamps.push(before);
    }
    for (part,before) in staged.iter_mut().zip(stamps.iter()) {
        check(deadline,cancel)?;
        if &stamp(&part.file)?!=before {return Err(StageError::Changed.into());}
        if digest_prefix(&mut part.file,part.spec.bytes,&mut buffer,deadline,cancel)?
            !=part.spec.expected_sha256 {
            return Err(StageError::HashMismatch.into());
        }
        if &stamp(&part.file)?!=before {return Err(StageError::Changed.into());}
        if part.file.seek(SeekFrom::Start(0)).map_err(|_|StageError::Io)?!=0 {
            return Err(StageError::Io.into());
        }
    }
    for (part,before) in staged.iter().zip(stamps.iter()) {
        check(deadline,cancel)?;
        if &stamp(&part.file)?!=before {return Err(StageError::Changed.into());}
    }
    check(deadline,cancel)?;
    Ok(CompleteStagedSet{plan_sha256:plan,total_bytes:manifest.total_bytes(),parts:staged})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs,fs::OpenOptions,io::Cursor,path::PathBuf,time::Duration};
    use std::sync::atomic::AtomicU64;
    static SEQ:AtomicU64=AtomicU64::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self {
            let path=std::env::temp_dir().join(format!("autoference-complete-set-{}-{}-{}",
                std::process::id(),SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn stage(&self,ticket:ArtifactTicket,bytes:&[u8])->StagedArtifact {
            let leaf=SEQ.fetch_add(1,Ordering::Relaxed).to_string();
            let file=OpenOptions::new().create_new(true).read(true).write(true)
                .open(self.0.join(leaf)).unwrap();
            stage_artifact(ticket,file,&mut Cursor::new(bytes),StagingMode::Fresh,
                deadline(),&AtomicBool::new(false),|_,_|{}).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}
    }
    fn sha(bytes:&[u8])->String {
        let mut h=Sha256::new();h.update(bytes);digest_hex(h)
    }
    fn deadline()->Instant {Instant::now()+Duration::from_secs(5)}
    fn manifest(repo:&str)->PinnedModelManifest {
        PinnedModelManifest::new(repo.into(),"a".repeat(40),
            vec![ArtifactSpec{filename:"fixture-00002-of-00002.gguf".into(),bytes:3,expected_sha256:sha(b"def")},
                ArtifactSpec{filename:"fixture-00001-of-00002.gguf".into(),bytes:3,expected_sha256:sha(b"abc")}]).unwrap()
    }
    fn tickets(m:&PinnedModelManifest)->Vec<ArtifactTicket> {
        m.clone().authorize(true,StorageBudget{free_bytes:Some(100),reserve_bytes:0,
            authorized_additional_bytes:6}).unwrap().into_tickets()
    }
    fn staged(f:&Fixture,m:&PinnedModelManifest)->Vec<StagedArtifact> {
        tickets(m).into_iter().zip([b"abc".as_slice(),b"def".as_slice()])
            .map(|(ticket,bytes)|f.stage(ticket,bytes)).collect()
    }
    #[test]
    fn exact_complete_set_retains_order_and_original_open_files() {
        let f=Fixture::new();
        let m=manifest("fixture/model");
        let mut parts=staged(&f,&m);
        parts.reverse();
        let set=verify_complete_set(&m,parts,deadline(),&AtomicBool::new(false)).unwrap();
        assert_eq!(set.plan_sha256(),m.plan_sha256());
        assert_eq!(set.total_bytes(),6);
        assert!(set.parts().eq(m.parts().iter()));
        let observed=set.into_parts().into_iter().map(|part|{
            let mut file=part.into_file();let mut bytes=Vec::new();file.read_to_end(&mut bytes).unwrap();bytes
        }).collect::<Vec<_>>();
        assert_eq!(observed,vec![b"abc".to_vec(),b"def".to_vec()]);
    }
    #[test]
    fn incomplete_duplicate_and_identical_bytes_from_foreign_plan_fail() {
        let f=Fixture::new();
        let m=manifest("fixture/model");
        let c=AtomicBool::new(false);
        let mut parts=staged(&f,&m);parts.pop();
        assert!(matches!(verify_complete_set(&m,parts,deadline(),&c),Err(CompleteSetError::Incomplete)));
        let duplicate=(0..2).map(|_|f.stage(tickets(&m).remove(0),b"abc")).collect();
        assert!(matches!(verify_complete_set(&m,duplicate,deadline(),&c),Err(CompleteSetError::UnexpectedPart)));
        let foreign=manifest("fixture/other");
        assert!(matches!(verify_complete_set(&m,staged(&f,&foreign),deadline(),&c),Err(CompleteSetError::WrongPlan)));
    }
    #[test]
    fn altered_bytes_and_cancelled_or_expired_observation_never_return_set() {
        let f=Fixture::new();
        let m=manifest("fixture/model");
        let c=AtomicBool::new(false);
        let mut parts=staged(&f,&m);
        parts[0].file.seek(SeekFrom::Start(0)).unwrap();
        parts[0].file.write_all(b"xxx").unwrap();
        parts[0].file.sync_all().unwrap();
        assert!(matches!(verify_complete_set(&m,parts,deadline(),&c),
            Err(CompleteSetError::Staging(StageError::HashMismatch))));
        assert!(matches!(verify_complete_set(&m,staged(&f,&m),deadline(),&AtomicBool::new(true)),
            Err(CompleteSetError::Staging(StageError::Cancelled))));
        assert!(matches!(verify_complete_set(&m,staged(&f,&m),Instant::now(),&c),
            Err(CompleteSetError::Staging(StageError::Deadline))));
    }
}
