//! Independent M05.1 native content-reuse and removal policy.
//! This consumes actual ordered model observations, not provider labels,
//! paths, renderer assertions or a new model identity. It has no filesystem,
//! installation, deletion, activation or model qualification authority.
use super::{LocalModelObservation,MAX_SHARDS};

const MAX_PLACEMENTS:usize=1024;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Ownership { VerifiedAppOwned, Borrowed, Unknown }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Usage { InUse, VerifiedIdle, Unknown }

/// Ownership and usage are per physical placement, not per model digest.
/// Only an independent native inventory/ownership/usage adapter may provide
/// these observations. The type itself does not establish that authority.
#[derive(Clone,Copy)]
pub struct Placement<'a> {
    pub model:&'a LocalModelObservation,
    pub ownership:Ownership,
    pub usage:Usage,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ReuseError { InvalidObservation, InputLimit, IdentityConflict }

fn digest(value:&str)->bool {
    value.len()==64&&value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))
}
fn valid(observed:&LocalModelObservation)->bool {
    let identity=&observed.identity;
    !observed.layouts.is_empty()&&observed.layouts.len()<=MAX_SHARDS
        && identity.shard_sha256.len()==observed.layouts.len()
        && digest(&identity.model_sha256)
        && identity.shard_sha256.iter().all(|value|digest(value))
        && identity.total_bytes>0
        && observed.layouts.iter().all(|layout|layout.file_bytes>0)
        && observed.layouts.iter().try_fold(0u64,|sum,layout|sum.checked_add(layout.file_bytes))
            ==Some(identity.total_bytes)
}

/// Identical bytes must yield identical ordered shared identity and structure.
/// A contradictory observation is not a cache miss: refuse it without trying
/// another hash, comparing names, or treating a conflicting digest as equal.
fn same_content(a:&LocalModelObservation,b:&LocalModelObservation)->Result<bool,ReuseError> {
    if !valid(a)||!valid(b) {return Err(ReuseError::InvalidObservation);}
    if a.identity.model_sha256==b.identity.model_sha256 {
        if a!=b {return Err(ReuseError::IdentityConflict);}
        return Ok(true);
    }
    if a.identity.shard_sha256==b.identity.shard_sha256 {
        return Err(ReuseError::IdentityConflict);
    }
    Ok(false)
}

/// Matching indices into the supplied bounded placement list. Retain every
/// observed physical copy; never merge their ownership/usage classifications.
/// No placement is selected, downloaded, executed or authorized for deletion.
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct ReuseMatches {
    pub owned:Vec<usize>,
    pub borrowed:Vec<usize>,
    pub unresolved:Vec<usize>,
}

pub fn find_reuse(requested:&LocalModelObservation,placements:&[Placement<'_>])
    ->Result<ReuseMatches,ReuseError> {
    if placements.len()>MAX_PLACEMENTS {return Err(ReuseError::InputLimit);}
    if !valid(requested) {return Err(ReuseError::InvalidObservation);}
    let mut result=ReuseMatches{owned:Vec::new(),borrowed:Vec::new(),unresolved:Vec::new()};
    for (index,placement) in placements.iter().enumerate() {
        if same_content(requested,placement.model)? {
            match placement.ownership {
                Ownership::VerifiedAppOwned=>result.owned.push(index),
                Ownership::Borrowed=>result.borrowed.push(index),
                Ownership::Unknown=>result.unresolved.push(index),
            }
        }
    }
    Ok(result)
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum RemovalDisposition {
    RetainBorrowed,
    OwnershipUnknown,
    InUse,
    UsageUnknown,
    ChangedContent,
    RequiresApproval,
    NeedsExclusiveOwnedRevalidation,
}

/// A candidate for the future native removal transaction, not a deletion
/// token. Even the final disposition requires fresh handle/entry identity,
/// exclusive usage and storage/journal ownership, and an atomic transaction.
/// Do not infer app ownership from equal content, an import request or an
/// existing DB row; external files must remain untouched.
pub fn assess_removal(expected:&LocalModelObservation,placement:Placement<'_>,affirmative:bool)
    ->Result<RemovalDisposition,ReuseError> {
    use RemovalDisposition::*;
    match placement.ownership {
        Ownership::Borrowed=>return Ok(RetainBorrowed),
        Ownership::Unknown=>return Ok(OwnershipUnknown),
        Ownership::VerifiedAppOwned=>(),
    }
    if !same_content(expected,placement.model)? {return Ok(ChangedContent);}
    match placement.usage {
        Usage::InUse=>return Ok(InUse),
        Usage::Unknown=>return Ok(UsageUnknown),
        Usage::VerifiedIdle=>(),
    }
    Ok(if affirmative {NeedsExclusiveOwnedRevalidation} else {RequiresApproval})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_model::AuthorizedLocalSelection;
    use std::{fs,fs::File,path::PathBuf,sync::atomic::{AtomicBool,AtomicU64,Ordering},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
    static SEQ:AtomicU64=AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self {
            let path=std::env::temp_dir().join(format!("autoference-reuse-{}-{}-{}",
                std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();Self(path)
        }
        fn observe(&self,name:&str,bytes:&[u8])->LocalModelObservation {
            let path=self.0.join(name);fs::write(&path,bytes).unwrap();
            AuthorizedLocalSelection::from_open_files(true,vec![File::open(path).unwrap()],1024)
                .unwrap().observe(Instant::now()+Duration::from_secs(5),&AtomicBool::new(false)).unwrap()
        }
    }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn u32b(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
    fn u64b(v:&mut Vec<u8>,n:u64){v.extend(n.to_le_bytes());}
    fn string(v:&mut Vec<u8>,s:&str){u64b(v,s.len() as u64);v.extend(s.as_bytes());}
    fn model(last:u8)->Vec<u8> {
        // Existing core single-tensor fixture. Vary only the final payload
        // byte so size, structure and name cannot stand in for identity.
        let mut v=b"GGUF".to_vec();u32b(&mut v,3);u64b(&mut v,1);u64b(&mut v,3);
        string(&mut v,"general.architecture");u32b(&mut v,8);string(&mut v,"llama");
        string(&mut v,"llama.context_length");u32b(&mut v,4);u32b(&mut v,4096);
        string(&mut v,"llama.block_count");u32b(&mut v,4);u32b(&mut v,1);
        string(&mut v,"a");u32b(&mut v,1);u64b(&mut v,32);u32b(&mut v,2);u64b(&mut v,0);
        v.resize((v.len()+31)&!31,0);v.resize(v.len()+18,0);*v.last_mut().unwrap()=last;v
    }
    fn placement(model:&LocalModelObservation,ownership:Ownership,usage:Usage)->Placement<'_> {
        Placement{model,ownership,usage}
    }
    #[test]
    fn exact_bytes_at_distinct_paths_preserve_independent_ownership() {
        let f=Fixture::new();let bytes=model(0);
        let a=f.observe("a",&bytes);let b=f.observe("b",&bytes);
        let c=f.observe("c",&bytes);let different=f.observe("different",&model(1));
        assert_eq!(a.identity.total_bytes,different.identity.total_bytes);
        let observed=[placement(&a,Ownership::VerifiedAppOwned,Usage::VerifiedIdle),
            placement(&b,Ownership::Borrowed,Usage::InUse),
            placement(&c,Ownership::Unknown,Usage::Unknown),
            placement(&different,Ownership::VerifiedAppOwned,Usage::VerifiedIdle)];
        assert_eq!(find_reuse(&a,&observed).unwrap(),
            ReuseMatches{owned:vec![0],borrowed:vec![1],unresolved:vec![2]});
        assert_eq!(fs::read(f.0.join("b")).unwrap(),bytes);
        assert!(find_reuse(&a,&[]).unwrap().owned.is_empty());
    }
    #[test]
    fn borrowed_in_use_unknown_and_changed_content_never_admit_removal() {
        let f=Fixture::new();let bytes=model(0);let a=f.observe("a",&bytes);
        let b=f.observe("b",&bytes);let other=f.observe("other",&model(1));
        use Ownership::*;use Usage::{InUse,VerifiedIdle};use RemovalDisposition as R;
        for (candidate,approve,want) in [
            (placement(&b,Borrowed,VerifiedIdle),true,R::RetainBorrowed),
            (placement(&b,Ownership::Unknown,VerifiedIdle),true,R::OwnershipUnknown),
            (placement(&b,VerifiedAppOwned,InUse),true,R::InUse),
            (placement(&b,VerifiedAppOwned,Usage::Unknown),true,R::UsageUnknown),
            (placement(&other,VerifiedAppOwned,VerifiedIdle),true,R::ChangedContent),
            (placement(&b,VerifiedAppOwned,VerifiedIdle),false,R::RequiresApproval),
            (placement(&b,VerifiedAppOwned,VerifiedIdle),true,R::NeedsExclusiveOwnedRevalidation),
        ] {assert_eq!(assess_removal(&a,candidate,approve),Ok(want));}
        assert_eq!(fs::read(f.0.join("b")).unwrap(),bytes);
        assert_eq!(fs::read(f.0.join("other")).unwrap(),model(1));
    }
    #[test]
    fn contradictory_identity_and_unbounded_input_fail_closed() {
        let f=Fixture::new();let a=f.observe("a",&model(0));
        let mut forged=f.observe("b",&model(1));forged.identity.model_sha256=a.identity.model_sha256.clone();
        let p=placement(&forged,Ownership::VerifiedAppOwned,Usage::VerifiedIdle);
        assert_eq!(find_reuse(&a,&[p]),Err(ReuseError::IdentityConflict));
        let mut invalid=a.clone();invalid.identity.total_bytes+=1;
        assert_eq!(find_reuse(&invalid,&[]),Err(ReuseError::InvalidObservation));
        let p=placement(&a,Ownership::Borrowed,Usage::Unknown);
        assert_eq!(find_reuse(&a,&vec![p;MAX_PLACEMENTS+1]),Err(ReuseError::InputLimit));
    }
}
