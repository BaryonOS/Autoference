//! Local publication intent journal, separate from byte staging and the
//! scientific store. A journal row never authorizes rename or execution and
//! is never sufficient evidence that a model is currently installed.
use super::{configure, hash, identity, path_exists, JournalError};
use autoference_core::local_model::{AuthorizedLocalSelection, LocalModelObservation};
pub use autoference_core::local_model::ObservationError;
use std::{fs::File,sync::atomic::AtomicBool,time::Instant};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::path::Path;

const APP_ID:i64=0x41554d50; // AUMP
const VERSION:i64=1;
const MAX_SHARDS:usize=128;

/// Bind the existing authorized transfer-plan digest to the shared ordered
/// GGUF observer's content identity. Do not compute a second model hash.
/// Only a native caller that verified the complete plan against the actual
/// retained handles, topology, ownership and storage may supply this input.
/// The public observation type is not an unforgeable capability.
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct PublicationKey {
    plan_sha256:String,
    model_sha256:String,
    bytes:i64,
    shards:i64,
}
impl PublicationKey {
    pub fn from_observation(plan_sha256:&str, observed:&LocalModelObservation)
        ->Result<Self,JournalError> {
        let id=&observed.identity;
        let count=id.shard_sha256.len();
        if !hash(plan_sha256)||!hash(&id.model_sha256)||count==0||count>MAX_SHARDS
            || observed.layouts.len()!=count
            || id.shard_sha256.iter().any(|digest|!hash(digest))
            || observed.layouts.iter().try_fold(0u64,|sum,layout|sum.checked_add(layout.file_bytes))
                !=Some(id.total_bytes) {
            return Err(JournalError::Invalid);
        }
        let bytes=i64::try_from(id.total_bytes).map_err(|_|JournalError::Invalid)?;
        if bytes<=0 {return Err(JournalError::Invalid);}
        Ok(Self{plan_sha256:plan_sha256.into(),model_sha256:id.model_sha256.clone(),
            bytes,shards:count as i64})
    }
}
/// Exact digest/length of a part in the canonical pinned-manifest order.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct ExpectedPart<'a> {
    pub sha256:&'a str,
    pub bytes:u64,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum PublicationObservationError {
    NotAuthorized,
    ManifestMismatch,
    Observe(ObservationError),
    Journal(JournalError),
}

/// Reuse the shared topology and content observer on approved, already-open
/// files, then match every observed digest and byte count in manifest order.
/// Does not acquire filesystem ownership, prove journal state, rename, or
/// authorize installation. The caller must retain its owned handles and
/// independently verify the plan digest against the complete manifest.
pub fn observe_ordered_parts(affirmative:bool,plan_sha256:&str,files:Vec<File>,
    expected:&[ExpectedPart<'_>],deadline:Instant,cancel:&AtomicBool)
    ->Result<PublicationKey,PublicationObservationError> {
    use PublicationObservationError::*;
    if !affirmative {return Err(NotAuthorized);}
    if !hash(plan_sha256)||files.len()!=expected.len()||expected.is_empty()
        ||expected.len()>MAX_SHARDS
        ||expected.iter().any(|part|part.bytes==0||!hash(part.sha256)) {
        return Err(ManifestMismatch);
    }
    let bytes=expected.iter().try_fold(0u64,|sum,part|sum.checked_add(part.bytes))
        .filter(|sum|i64::try_from(*sum).is_ok()).ok_or(ManifestMismatch)?;
    let observed=AuthorizedLocalSelection::from_open_files(true,files,bytes)
        .map_err(Observe)?.observe(deadline,cancel).map_err(Observe)?;
    if observed.identity.total_bytes!=bytes||
        observed.layouts.len()!=expected.len()||observed.identity.shard_sha256.len()!=expected.len()
        ||expected.iter().zip(observed.layouts.iter()).zip(observed.identity.shard_sha256.iter())
            .any(|((part,layout),digest)|part.bytes!=layout.file_bytes||part.sha256!=digest.as_str()) {
        return Err(ManifestMismatch);
    }
    PublicationKey::from_observation(plan_sha256,&observed).map_err(Journal)
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Phase { Pending, Recorded }
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct PublicationEntry {
    key:PublicationKey,
    generation:u64,
    phase:Phase,
}
impl PublicationEntry {
    pub fn generation(&self)->u64 {self.generation}
    pub fn phase(&self)->Phase {self.phase}
}

/// Results of a fresh native, owned-root observation. Exact requires a
/// complete verified manifest and shared content identity under the same
/// exclusive ownership, not merely a directory name or a prior DB row.
pub enum Location<'a> {
    Absent,
    Exact(&'a PublicationKey),
    Unverified,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Recovery {
    ReadyToReauthorizeRename,
    ReadyToReauthorizeRecord,
    RecordedAndObserved,
    Blocked,
}
/// Pure recovery decision only. No path access, mutations or installation
/// visibility. Both-present, both-absent, mismatched and unknown states
/// always abstain. A Recorded row must still be re-observed.
pub fn reconcile(entry:&PublicationEntry,source:Location<'_>,destination:Location<'_>)->Recovery {
    match (entry.phase,source,destination) {
        (Phase::Pending,Location::Exact(key),Location::Absent) if key==&entry.key
            =>Recovery::ReadyToReauthorizeRename,
        (Phase::Pending,Location::Absent,Location::Exact(key)) if key==&entry.key
            =>Recovery::ReadyToReauthorizeRecord,
        (Phase::Recorded,Location::Absent,Location::Exact(key)) if key==&entry.key
            =>Recovery::RecordedAndObserved,
        _=>Recovery::Blocked,
    }
}

fn check_schema(conn:&Connection)->Result<(),JournalError> {
    if identity(conn)?!=(APP_ID,VERSION) {return Err(JournalError::WrongSchema);}
    let count:i64=conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",[],|r|r.get(0))?;
    let table:i64=conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name='model_publication' AND type='table'",[],|r|r.get(0))?;
    if count!=1||table!=1 {return Err(JournalError::WrongSchema);}
    Ok(())
}
fn open(path:&Path,writable:bool,initialize:bool)->Result<Connection,JournalError> {
    if !path_exists(path)?&&!initialize {return Err(JournalError::Unavailable);}
    let mut flags=OpenFlags::SQLITE_OPEN_NOFOLLOW;
    flags|=if writable {OpenFlags::SQLITE_OPEN_READ_WRITE} else {OpenFlags::SQLITE_OPEN_READ_ONLY};
    if initialize {flags|=OpenFlags::SQLITE_OPEN_CREATE;}
    let conn=Connection::open_with_flags(path,flags)?;
    configure(&conn,writable)?;
    if !initialize {check_schema(&conn)?;}
    Ok(conn)
}
fn read(conn:&Connection,key:&PublicationKey)->Result<Option<PublicationEntry>,JournalError> {
    type Row=(String,i64,i64,i64,i64);
    let row:Option<Row>=conn.query_row(
        "SELECT model_sha256,bytes,shards,generation,phase FROM model_publication WHERE plan_sha256=?1",
        params![key.plan_sha256],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let Some((model,bytes,shards,generation,phase))=row else {return Ok(None);};
    if model!=key.model_sha256||bytes!=key.bytes||shards!=key.shards||generation<=0 {
        return Err(JournalError::Conflict);
    }
    let phase=match phase {0=>Phase::Pending,1=>Phase::Recorded,_=>return Err(JournalError::Invalid)};
    Ok(Some(PublicationEntry{key:key.clone(),generation:generation as u64,phase}))
}

/// Read one exact local record; missing DB is never created. The supplied
/// path must be a dedicated app-owned publication database, not the staging
/// or scientific DB. Native acquisition must verify root, DB and sidecars.
pub fn load(path:&Path,key:&PublicationKey)->Result<Option<PublicationEntry>,JournalError> {
    if !path_exists(path)? {return Ok(None);}
    read(&open(path,false,false)?,key)
}

/// Create durable intent before any rename. No path is published here.
/// Requires affirmative native authorization and independent ownership and
/// verification of the full staged set. Never overwrite an existing intent.
pub fn prepare(path:&Path,key:&PublicationKey,affirmative:bool)->Result<PublicationEntry,JournalError> {
    if !affirmative {return Err(JournalError::NotAuthorized);}
    let mut conn=open(path,true,true)?;
    let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match identity(&tx)? {
        (0,0)=>{
            let objects:i64=tx.query_row("SELECT COUNT(*) FROM sqlite_schema",[],|r|r.get(0))?;
            if objects!=0 {return Err(JournalError::WrongSchema);}
            tx.execute_batch("CREATE TABLE model_publication(
                plan_sha256 TEXT PRIMARY KEY NOT NULL CHECK(length(plan_sha256)=64),
                model_sha256 TEXT NOT NULL CHECK(length(model_sha256)=64),
                bytes INTEGER NOT NULL CHECK(bytes>0),
                shards INTEGER NOT NULL CHECK(shards BETWEEN 1 AND 128),
                generation INTEGER NOT NULL CHECK(generation>0),
                phase INTEGER NOT NULL CHECK(phase IN (0,1))
                ) STRICT;
                PRAGMA application_id=1096109392;
                PRAGMA user_version=1;")?;
        }
        (APP_ID,VERSION)=>check_schema(&tx)?,
        _=>return Err(JournalError::WrongSchema),
    }
    let changed=tx.execute("INSERT INTO model_publication VALUES(?1,?2,?3,?4,1,0) ON CONFLICT DO NOTHING",
        params![key.plan_sha256,key.model_sha256,key.bytes,key.shards])?;
    if changed!=1 {return Err(JournalError::Conflict);}
    tx.commit()?;
    Ok(PublicationEntry{key:key.clone(),generation:1,phase:Phase::Pending})
}

/// Recover SQLite's own interrupted transaction before inspecting an intent.
/// The native publisher must hold its physical lock and independently
/// verify the database/sidecars. Missing databases are never created.
pub fn load_for_recovery(path:&Path,key:&PublicationKey,affirmative:bool)
    ->Result<Option<PublicationEntry>,JournalError> {
    if !affirmative {return Err(JournalError::NotAuthorized);}
    read(&open(path,true,false)?,key)
}

/// Record publication only after a separately authorized native publisher
/// has durably renamed the whole set, synchronized directories, and freshly
/// observed both locations and exact content under its exclusive lock.
/// The journal cannot establish those facts itself. This is bookkeeping,
/// not an installation or activation capability.
pub fn record(path:&Path,entry:&PublicationEntry,source:Location<'_>,destination:Location<'_>,
    affirmative:bool)->Result<PublicationEntry,JournalError> {
    if !affirmative {return Err(JournalError::NotAuthorized);}
    if reconcile(entry,source,destination)!=Recovery::ReadyToReauthorizeRecord {
        return Err(JournalError::Conflict);
    }
    let old=i64::try_from(entry.generation).map_err(|_|JournalError::Invalid)?;
    let next=old.checked_add(1).ok_or(JournalError::Conflict)?;
    let mut conn=open(path,true,false)?;
    let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if read(&tx,&entry.key)?.as_ref()!=Some(entry) {return Err(JournalError::Conflict);}
    let changed=tx.execute("UPDATE model_publication SET generation=?1,phase=1
        WHERE plan_sha256=?2 AND generation=?3 AND phase=0",
        params![next,entry.key.plan_sha256,old])?;
    if changed!=1 {return Err(JournalError::Conflict);}
    tx.commit()?;
    Ok(PublicationEntry{key:entry.key.clone(),generation:next as u64,phase:Phase::Recorded})
}

/// Whether `forget_plan` can use this journal. Missing is fine and stays so.
pub fn check(path:&Path)->Result<(),JournalError> {
    if path_exists(path)? {open(path,true,false)?;}
    Ok(())
}

/// Delete the record of one plan, under the same conditions as the staging
/// journal's `forget_plan`. Nothing to delete is success.
pub fn forget_plan(path:&Path,plan_sha256:&str,affirmative:bool)->Result<(),JournalError> {
    if !affirmative {return Err(JournalError::NotAuthorized);}
    if !hash(plan_sha256) {return Err(JournalError::Invalid);}
    if !path_exists(path)? {return Ok(());}
    open(path,true,false)?.execute("DELETE FROM model_publication WHERE plan_sha256=?1",[plan_sha256])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs,path::PathBuf,sync::atomic::{AtomicU64,Ordering},time::{SystemTime,UNIX_EPOCH}};
    static SEQ:AtomicU64=AtomicU64::new(0);
    struct Fixture{dir:PathBuf,path:PathBuf}
    impl Fixture {
        fn new()->Self {
            let dir=std::env::temp_dir().join(format!("autoference-publication-{}-{}-{}",
                std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&dir).unwrap();
            let dir=fs::canonicalize(dir).unwrap();
            let path=dir.join("publication.sqlite3");
            Self{dir,path}
        }
    }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.dir);}}
    fn key()->PublicationKey {
        PublicationKey{plan_sha256:"a".repeat(64),model_sha256:"b".repeat(64),bytes:20,shards:2}
    }
    #[test]
    fn binds_shared_observer_without_new_identity_algorithm() {
        use autoference_core::local_model::AuthorizedLocalSelection;
        use std::{fs::File,time::{Duration,Instant},sync::atomic::AtomicBool};
        fn u32b(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
        fn u64b(v:&mut Vec<u8>,n:u64){v.extend(n.to_le_bytes());}
        fn string(v:&mut Vec<u8>,s:&str){u64b(v,s.len() as u64);v.extend(s.as_bytes());}
        // Same single-tensor fixture and independent golden vector as the
        // existing core observer test. No real model weights or execution.
        let mut bytes=b"GGUF".to_vec();
        u32b(&mut bytes,3);u64b(&mut bytes,1);u64b(&mut bytes,3);
        string(&mut bytes,"general.architecture");u32b(&mut bytes,8);string(&mut bytes,"llama");
        string(&mut bytes,"llama.context_length");u32b(&mut bytes,4);u32b(&mut bytes,4096);
        string(&mut bytes,"llama.block_count");u32b(&mut bytes,4);u32b(&mut bytes,1);
        string(&mut bytes,"a");u32b(&mut bytes,1);u64b(&mut bytes,32);
        u32b(&mut bytes,2);u64b(&mut bytes,0);
        bytes.resize((bytes.len()+31)&!31,0);bytes.resize(bytes.len()+18,0);
        let f=Fixture::new();let model=f.dir.join("fixture.gguf");
        fs::write(&model,&bytes).unwrap();
        let observed=AuthorizedLocalSelection::from_open_files(true,vec![File::open(&model).unwrap()],1024)
            .unwrap().observe(Instant::now()+Duration::from_secs(5),&AtomicBool::new(false)).unwrap();
        let k=PublicationKey::from_observation(&"a".repeat(64),&observed).unwrap();
        assert_eq!(k.model_sha256,"aea5c06bae48286f8ef37e3662b87560c0996a790f5e02b7d8dd1cb0f4a4b325");
        assert_eq!(k.bytes,210);assert_eq!(k.shards,1);
        let expected=[ExpectedPart{sha256:&observed.identity.shard_sha256[0],bytes:210}];
        let observe=|affirmative,parts:&[ExpectedPart<'_>]|observe_ordered_parts(affirmative,&"a".repeat(64),
            vec![File::open(&model).unwrap()],parts,Instant::now()+Duration::from_secs(5),&AtomicBool::new(false));
        assert_eq!(observe(true,&expected).unwrap(),k);
        assert!(matches!(observe(false,&expected),Err(PublicationObservationError::NotAuthorized)));
        let wrong_digest="b".repeat(64);
        assert!(matches!(observe(true,&[ExpectedPart{sha256:&wrong_digest,bytes:210}]),
            Err(PublicationObservationError::ManifestMismatch)));
        assert!(matches!(observe(true,&[ExpectedPart{sha256:expected[0].sha256,bytes:211}]),
            Err(PublicationObservationError::ManifestMismatch)));
        assert!(matches!(observe(true,&[]),Err(PublicationObservationError::ManifestMismatch)));
        assert!(PublicationKey::from_observation("bad",&observed).is_err());
        let mut invalid=observed;invalid.identity.total_bytes+=1;
        assert!(PublicationKey::from_observation(&"a".repeat(64),&invalid).is_err());
        let p=prepare(&f.path,&k,true).unwrap();
        assert_eq!(load(&f.path,&k).unwrap(),Some(p));
        assert_eq!(fs::read(&model).unwrap(),bytes);
    }
    #[test]
    fn intent_is_durable_and_missing_or_declined_does_not_create() {
        let f=Fixture::new();let k=key();
        assert_eq!(load(&f.path,&k).unwrap(),None);
        assert_eq!(prepare(&f.path,&k,false),Err(JournalError::NotAuthorized));
        assert!(!f.path.exists());
        let pending=prepare(&f.path,&k,true).unwrap();
        assert_eq!(load(&f.path,&k).unwrap(),Some(pending.clone()));
        assert_eq!(prepare(&f.path,&k,true),Err(JournalError::Conflict));
        let mut wrong=k.clone();wrong.model_sha256="c".repeat(64);
        assert_eq!(load(&f.path,&wrong),Err(JournalError::Conflict));
        assert_eq!(reconcile(&pending,Location::Exact(&k),Location::Absent),Recovery::ReadyToReauthorizeRename);
    }
    #[test]
    fn simulated_rename_and_commit_boundaries_fail_closed() {
        let f=Fixture::new();let k=key();let pending=prepare(&f.path,&k,true).unwrap();
        let recovered=load_for_recovery(&f.path,&k,true).unwrap().unwrap();
        assert_eq!(recovered,pending);
        assert_eq!(reconcile(&recovered,Location::Absent,Location::Exact(&k)),Recovery::ReadyToReauthorizeRecord);
        assert_eq!(record(&f.path,&recovered,Location::Absent,Location::Exact(&k),false),Err(JournalError::NotAuthorized));
        assert_eq!(record(&f.path,&recovered,Location::Exact(&k),Location::Absent,true),Err(JournalError::Conflict));
        let recorded=record(&f.path,&recovered,Location::Absent,Location::Exact(&k),true).unwrap();
        assert_eq!(recorded.generation(),2);
        assert_eq!(recorded.phase(),Phase::Recorded);
        assert_eq!(record(&f.path,&pending,Location::Absent,Location::Exact(&k),true),Err(JournalError::Conflict));
        let after=load_for_recovery(&f.path,&k,true).unwrap().unwrap();
        assert_eq!(after,recorded);
        assert_eq!(reconcile(&after,Location::Absent,Location::Exact(&k)),Recovery::RecordedAndObserved);
        assert_eq!(reconcile(&after,Location::Absent,Location::Absent),Recovery::Blocked);
        assert_eq!(reconcile(&after,Location::Exact(&k),Location::Absent),Recovery::Blocked);
        assert_eq!(reconcile(&after,Location::Absent,Location::Unverified),Recovery::Blocked);
    }
    #[test]
    fn ambiguous_locations_and_foreign_keys_never_admit() {
        let f=Fixture::new();let k=key();let p=prepare(&f.path,&k,true).unwrap();
        let mut wrong=k.clone();wrong.shards=1;
        for (src,dst) in [(Location::Absent,Location::Absent),
            (Location::Exact(&k),Location::Exact(&k)),(Location::Unverified,Location::Absent),
            (Location::Exact(&wrong),Location::Absent),(Location::Absent,Location::Exact(&wrong)),
            (Location::Unverified,Location::Exact(&k))] {
            assert_eq!(reconcile(&p,src,dst),Recovery::Blocked);
        }
    }
    #[test]
    fn dropped_transaction_does_not_publish_and_foreign_database_is_untouched() {
        let f=Fixture::new();let k=key();let pending=prepare(&f.path,&k,true).unwrap();
        {
            let mut c=open(&f.path,true,false).unwrap();
            let tx=c.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
            tx.execute("UPDATE model_publication SET generation=2,phase=1",[]).unwrap();
            // Inject interruption before commit; SQLite rolls back on drop.
        }
        assert_eq!(load_for_recovery(&f.path,&k,true).unwrap(),Some(pending));
        let foreign=f.dir.join("foreign.sqlite3");
        let c=Connection::open(&foreign).unwrap();
        c.execute_batch("CREATE TABLE unrelated(n INTEGER); INSERT INTO unrelated VALUES(7);").unwrap();
        drop(c);
        assert_eq!(prepare(&foreign,&k,true),Err(JournalError::WrongSchema));
        let c=Connection::open(&foreign).unwrap();
        assert_eq!(c.query_row("SELECT n FROM unrelated",[],|r|r.get::<_,i64>(0)).unwrap(),7);
    }
    #[test]
    fn forgetting_a_plan_deletes_its_record_and_nothing_else() {
        let f=Fixture::new();let k=key();
        assert_eq!((check(&f.path),forget_plan(&f.path,&k.plan_sha256,true)),(Ok(()),Ok(())));
        assert!(!f.path.exists());
        let mut other=k.clone();other.plan_sha256="d".repeat(64);
        prepare(&f.path,&k,true).unwrap();
        let kept=prepare(&f.path,&other,true).unwrap();
        assert_eq!(forget_plan(&f.path,&k.plan_sha256,false),Err(JournalError::NotAuthorized));
        assert_eq!(forget_plan(&f.path,"%",true),Err(JournalError::Invalid));
        assert!(load(&f.path,&k).unwrap().is_some());
        for _ in 0..2 {
            forget_plan(&f.path,&k.plan_sha256,true).unwrap();
            assert_eq!((load(&f.path,&k),load(&f.path,&other)),(Ok(None),Ok(Some(kept.clone()))));
        }
        prepare(&f.path,&k,true).unwrap();
        Connection::open(&f.path).unwrap().execute_batch("PRAGMA user_version=2;").unwrap();
        let before=fs::read(&f.path).unwrap();
        assert_eq!(check(&f.path),Err(JournalError::WrongSchema));
        assert_eq!(forget_plan(&f.path,&k.plan_sha256,true),Err(JournalError::WrongSchema));
        assert_eq!(fs::read(&f.path).unwrap(),before);
    }
}
