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

/// Unix-only integration with the existing storage/core observer dependency.
/// An observation is not a publication permit: the publisher still owns
/// root/entry identity, journal-state, storage and atomic rename checks.
#[cfg(any(target_os="linux",target_os="macos",target_os="windows"))]
pub struct ObservedStagedSet {
    set:CompleteStagedSet,
    key:autoference_storage::model_journal::publication::PublicationKey,
}

#[cfg(any(target_os="linux",target_os="macos",target_os="windows"))]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ObserveSetError {
    Staging(StageError),
    Observe(autoference_storage::model_journal::publication::PublicationObservationError),
}

#[cfg(any(target_os="linux",target_os="macos",target_os="windows"))]
impl ObservedStagedSet {
    pub fn key(&self)->&autoference_storage::model_journal::publication::PublicationKey {&self.key}
    pub fn into_set(self)->CompleteStagedSet {self.set}

    pub(super) fn files(&self)->impl Iterator<Item=&File> {
        self.set.parts.iter().map(|part|&part.file)
    }

    // Keep the candidate private until the shared observer has matched every
    // locked file to the ordered manifest, including topology and digests.
    pub(super) fn observe_locked(manifest:PinnedModelManifest,files:Vec<File>,
        deadline:Instant,cancel:&AtomicBool)->Result<Self,ObserveSetError> {
        if files.len()!=manifest.parts.len() {
            return Err(ObserveSetError::Staging(StageError::Changed));
        }
        let plan_sha256=manifest.plan_sha256();
        let parts=manifest.parts.into_iter().zip(files).map(|(spec,file)|
            StagedArtifact{file,spec,plan_sha256:plan_sha256.clone()}).collect();
        CompleteStagedSet{plan_sha256,total_bytes:manifest.total_bytes,parts}
            .observe_publication(true,deadline,cancel)
    }
}

#[cfg(any(target_os="linux",target_os="macos",target_os="windows"))]
impl CompleteStagedSet {
    /// Consume the complete set, preserve original descriptors and their
    /// ownership locks, and observe topology/content on duplicated handles.
    /// No pathname is opened, journal row created, or file moved.
    pub fn observe_publication(mut self,affirmative:bool,deadline:Instant,cancel:&AtomicBool)
        ->Result<ObservedStagedSet,ObserveSetError> {
        use autoference_storage::model_journal::publication::{self,ExpectedPart,PublicationObservationError};
        use ObserveSetError::{Staging,Observe};
        if !affirmative {return Err(Observe(PublicationObservationError::NotAuthorized));}
        check(deadline,cancel).map_err(Staging)?;
        let mut stamps=Vec::with_capacity(self.parts.len());
        let mut files=Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            check(deadline,cancel).map_err(Staging)?;
            let before=stamp(&part.file).map_err(Staging)?;
            if before.bytes!=part.spec.bytes {return Err(Staging(StageError::Changed));}
            files.push(part.file.try_clone().map_err(|_|Staging(StageError::Io))?);
            stamps.push(before);
        }
        let expected=self.parts.iter().map(|part|ExpectedPart{
            sha256:&part.spec.expected_sha256,bytes:part.spec.bytes}).collect::<Vec<_>>();
        let key=publication::observe_ordered_parts(true,&self.plan_sha256,files,&expected,deadline,cancel)
            .map_err(Observe)?;
        drop(expected);
        // File::try_clone can share the cursor. Restore the original handles
        // and ensure no ordinary mutation occurred across the full observation.
        for (part,before) in self.parts.iter_mut().zip(stamps.iter()) {
            check(deadline,cancel).map_err(Staging)?;
            if &stamp(&part.file).map_err(Staging)?!=before {return Err(Staging(StageError::Changed));}
            if part.file.seek(SeekFrom::Start(0)).map_err(|_|Staging(StageError::Io))?!=0 {
                return Err(Staging(StageError::Io));
            }
        }
        for (part,before) in self.parts.iter().zip(stamps.iter()) {
            check(deadline,cancel).map_err(Staging)?;
            if &stamp(&part.file).map_err(Staging)?!=before {return Err(Staging(StageError::Changed));}
        }
        check(deadline,cancel).map_err(Staging)?;
        Ok(ObservedStagedSet{set:self,key})
    }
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

#[cfg(all(test,any(target_os="linux",target_os="macos",target_os="windows")))]
pub(super) fn synthetic_gguf(split:Option<u32>) -> Vec<u8> {
    fn u32b(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
    fn u64b(v:&mut Vec<u8>,n:u64){v.extend(n.to_le_bytes());}
    fn string(v:&mut Vec<u8>,s:&str){u64b(v,s.len() as u64);v.extend(s.as_bytes());}
    let mut bytes=b"GGUF".to_vec();
    u32b(&mut bytes,3);u64b(&mut bytes,1);u64b(&mut bytes,if split.is_some(){6}else{3});
    string(&mut bytes,"general.architecture");u32b(&mut bytes,8);string(&mut bytes,"llama");
    string(&mut bytes,"llama.context_length");u32b(&mut bytes,4);u32b(&mut bytes,4096);
    string(&mut bytes,"llama.block_count");u32b(&mut bytes,4);u32b(&mut bytes,1);
    if let Some(index)=split {
        for (key,value) in [("split.no",index),("split.count",2),("split.tensors.count",2)] {
            string(&mut bytes,key);u32b(&mut bytes,4);u32b(&mut bytes,value);
        }
    }
    string(&mut bytes,if split==Some(1){"b"}else{"a"});u32b(&mut bytes,1);u64b(&mut bytes,32);
    u32b(&mut bytes,2);u64b(&mut bytes,0);
    bytes.resize((bytes.len()+31)&!31,0);bytes.resize(bytes.len()+18,0);
    bytes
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
    fn deadline()->Instant {Instant::now()+Duration::from_secs(60)}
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
    #[cfg(any(target_os="linux",target_os="macos",target_os="windows"))]
    #[test]
    fn publication_observation_reuses_shared_topology_and_retains_original_files() {
        let bytes=synthetic_gguf(None);
        let fixture=Fixture::new();let c=AtomicBool::new(false);
        let manifest=PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
            vec![ArtifactSpec{filename:"fixture.gguf".into(),bytes:bytes.len() as u64,
                expected_sha256:sha(&bytes)}]).unwrap();
        let make=||{
            let ticket=manifest.clone().authorize(true,StorageBudget{free_bytes:Some(1024),reserve_bytes:0,
                authorized_additional_bytes:1024}).unwrap().into_tickets().pop().unwrap();
            verify_complete_set(&manifest,vec![fixture.stage(ticket,&bytes)],deadline(),&c).unwrap()
        };
        let observed=make().observe_publication(true,deadline(),&c).unwrap();
        let set=observed.into_set();
        assert_eq!(set.plan_sha256(),manifest.plan_sha256());
        let mut file=set.into_parts().pop().unwrap().into_file();
        let mut restored=Vec::new();file.read_to_end(&mut restored).unwrap();
        assert_eq!(restored,bytes);
        let mut changed=make();
        let part=&mut changed.parts[0];
        part.file.seek(SeekFrom::End(-1)).unwrap();part.file.write_all(&[1]).unwrap();
        part.file.sync_all().unwrap();
        assert!(changed.observe_publication(true,deadline(),&c).is_err());
        assert!(make().observe_publication(false,deadline(),&c).is_err());
        assert!(make().observe_publication(true,deadline(),&AtomicBool::new(true)).is_err());
        assert!(make().observe_publication(true,Instant::now(),&c).is_err());
        // Valid manifest digest coverage is not valid GGUF topology.
        let malformed=super::tests::manifest("fixture/model");
        let set=verify_complete_set(&malformed,staged(&fixture,&malformed),deadline(),&c).unwrap();
        assert!(set.observe_publication(true,deadline(),&c).is_err());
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
