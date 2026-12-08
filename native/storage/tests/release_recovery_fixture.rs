//! Durable, test-only release transition contract. No installer or trusted input.
#![forbid(unsafe_code)]
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP_ID: i64 = 0x41555254;
const VERSION: i64 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Artifact {
    sequence: i64,
    sha256: String,
}

impl Artifact {
    fn valid(&self) -> bool {
        self.sequence > 0 && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind { Update, Rollback }

#[derive(Clone, Debug, Eq, PartialEq)]
struct Pending {
    kind: Kind,
    target: Artifact,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct State {
    generation: i64,
    high_water: i64,
    current: Artifact,
    fallback: Option<Artifact>,
    pending: Option<Pending>,
}

impl State {
    fn valid(&self) -> bool {
        if self.generation <= 0 || !self.current.valid()
            || self.high_water < self.current.sequence
            || self.fallback.as_ref().is_some_and(|a| !a.valid() || a.sequence >= self.current.sequence)
        {
            return false;
        }
        match &self.pending {
            None => true,
            Some(p) if p.target.valid() => match p.kind {
                Kind::Update => p.target.sequence == self.high_water
                    && p.target.sequence > self.current.sequence,
                Kind::Rollback => self.fallback.as_ref() == Some(&p.target),
            },
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Refusal { Unauthorized, Invalid, Replay, Conflict, Schema, Unavailable }

impl From<rusqlite::Error> for Refusal {
    fn from(_: rusqlite::Error) -> Self { Self::Unavailable }
}

fn configure(conn: &Connection) -> Result<(), Refusal> {
    conn.busy_timeout(Duration::from_millis(250))?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
    Ok(())
}

fn identity(conn: &Connection) -> Result<(i64, i64), Refusal> {
    Ok((conn.query_row("PRAGMA application_id", [], |r| r.get(0))?,
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))?))
}

fn object_count(conn: &Connection) -> Result<i64, Refusal> {
    Ok(conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'", [], |r| r.get(0))?)
}

fn artifact_pair(sequence: Option<i64>, sha256: Option<String>) -> Result<Option<Artifact>, Refusal> {
    match (sequence, sha256) {
        (None, None) => Ok(None),
        (Some(sequence), Some(sha256)) => {
            let artifact = Artifact { sequence, sha256 };
            if artifact.valid() { Ok(Some(artifact)) } else { Err(Refusal::Invalid) }
        }
        _ => Err(Refusal::Invalid),
    }
}

fn read(conn: &Connection) -> Result<State, Refusal> {
    if identity(conn)? != (APP_ID, VERSION) || object_count(conn)? != 1 {
        return Err(Refusal::Schema);
    }
    let table: i64 = conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name='release_fixture'", [], |r| r.get(0))?;
    if table != 1 { return Err(Refusal::Schema); }
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM release_fixture", [], |r| r.get(0))?;
    if rows != 1 { return Err(Refusal::Invalid); }
    type Raw = (i64, i64, i64, String, Option<i64>, Option<String>, Option<i64>, Option<i64>, Option<String>);
    let (generation, high_water, sequence, sha256, fallback_seq, fallback_hash,
         kind, pending_seq, pending_hash): Raw = conn.query_row(
        "SELECT generation,high_water,current_seq,current_hash,fallback_seq,fallback_hash,
         pending_kind,pending_seq,pending_hash FROM release_fixture WHERE singleton=1",
        [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?)))?;
    let pending = match (kind, artifact_pair(pending_seq, pending_hash)?) {
        (None, None) => None,
        (Some(1), Some(target)) => Some(Pending { kind: Kind::Update, target }),
        (Some(2), Some(target)) => Some(Pending { kind: Kind::Rollback, target }),
        _ => return Err(Refusal::Invalid),
    };
    let state = State { generation, high_water, current: Artifact { sequence, sha256 },
        fallback: artifact_pair(fallback_seq, fallback_hash)?, pending };
    if state.valid() { Ok(state) } else { Err(Refusal::Invalid) }
}

// The caller supplies an empty disposable fixture DB and synthetic installed identity.
// Never reset or silently bootstrap a previously initialized state.
fn bootstrap(conn: &mut Connection, current: Artifact, affirmative: bool) -> Result<State, Refusal> {
    if !affirmative { return Err(Refusal::Unauthorized); }
    if !current.valid() { return Err(Refusal::Invalid); }
    configure(conn)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if identity(&tx)? != (0,0) || object_count(&tx)? != 0 { return Err(Refusal::Schema); }
    tx.execute_batch("CREATE TABLE release_fixture(
        singleton INTEGER PRIMARY KEY CHECK(singleton=1),
        generation INTEGER NOT NULL CHECK(generation>0),
        high_water INTEGER NOT NULL CHECK(high_water>0),
        current_seq INTEGER NOT NULL CHECK(current_seq>0 AND current_seq<=high_water),
        current_hash TEXT NOT NULL CHECK(length(current_hash)=64),
        fallback_seq INTEGER, fallback_hash TEXT,
        pending_kind INTEGER, pending_seq INTEGER, pending_hash TEXT,
        CHECK((fallback_seq IS NULL AND fallback_hash IS NULL) OR
              (fallback_seq IS NOT NULL AND fallback_seq>0 AND fallback_seq<current_seq
               AND fallback_hash IS NOT NULL AND length(fallback_hash)=64)),
        CHECK((pending_kind IS NULL AND pending_seq IS NULL AND pending_hash IS NULL) OR
              (pending_kind IS NOT NULL AND pending_kind IN (1,2) AND pending_seq IS NOT NULL
               AND pending_seq>0 AND pending_seq<=high_water AND pending_hash IS NOT NULL
               AND length(pending_hash)=64))) STRICT;
        PRAGMA application_id=0x41555254; PRAGMA user_version=1;")?;
    tx.execute("INSERT INTO release_fixture VALUES(1,1,?1,?1,?2,NULL,NULL,NULL,NULL,NULL)",
        params![current.sequence, current.sha256.as_str()])?;
    tx.commit()?;
    Ok(State { generation:1, high_water:current.sequence, current, fallback:None, pending:None })
}

enum Action {
    PrepareUpdate(Artifact),
    PrepareRollback,
    Finish { observed: Artifact, qualified: bool },
    Cancel { observed: Artifact },
}

// Synthetic facts stand in for future signature, owned-handle and qualified
// startup evidence. This helper is not compiled into the consumer runtime.
fn change(conn: &mut Connection, expected_generation: i64, action: Action,
          affirmative: bool) -> Result<State, Refusal> {
    if !affirmative { return Err(Refusal::Unauthorized); }
    configure(conn)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut state = read(&tx)?;
    if state.generation != expected_generation { return Err(Refusal::Conflict); }
    match action {
        Action::PrepareUpdate(target) => {
            if state.pending.is_some() { return Err(Refusal::Conflict); }
            if !target.valid() { return Err(Refusal::Invalid); }
            if target.sequence <= state.high_water { return Err(Refusal::Replay); }
            // Consume the sequence even if the installation is later cancelled.
            state.high_water = target.sequence;
            state.pending = Some(Pending { kind: Kind::Update, target });
        }
        Action::PrepareRollback => {
            if state.pending.is_some() { return Err(Refusal::Conflict); }
            let target = state.fallback.clone().ok_or(Refusal::Conflict)?;
            state.pending = Some(Pending { kind: Kind::Rollback, target });
        }
        Action::Finish { observed, qualified } => {
            let pending = state.pending.take().ok_or(Refusal::Conflict)?;
            if !qualified || observed != pending.target { return Err(Refusal::Invalid); }
            // A rolled-back failed release must not become an automatic fallback.
            state.fallback = if pending.kind == Kind::Update { Some(state.current.clone()) } else { None };
            state.current = pending.target;
        }
        Action::Cancel { observed } => {
            if state.pending.is_none() { return Err(Refusal::Conflict); }
            if observed != state.current { return Err(Refusal::Invalid); }
            state.pending = None;
        }
    }
    state.generation = state.generation.checked_add(1).ok_or(Refusal::Conflict)?;
    if !state.valid() { return Err(Refusal::Invalid); }
    let fallback_seq = state.fallback.as_ref().map(|a| a.sequence);
    let fallback_hash = state.fallback.as_ref().map(|a| a.sha256.as_str());
    let pending_kind = state.pending.as_ref().map(|p| if p.kind == Kind::Update { 1i64 } else { 2i64 });
    let pending_seq = state.pending.as_ref().map(|p| p.target.sequence);
    let pending_hash = state.pending.as_ref().map(|p| p.target.sha256.as_str());
    let updated = tx.execute("UPDATE release_fixture SET generation=?1,high_water=?2,current_seq=?3,
        current_hash=?4,fallback_seq=?5,fallback_hash=?6,pending_kind=?7,pending_seq=?8,pending_hash=?9
        WHERE singleton=1 AND generation=?10",
        params![state.generation,state.high_water,state.current.sequence,state.current.sha256.as_str(),
                fallback_seq,fallback_hash,pending_kind,pending_seq,pending_hash,expected_generation])?;
    if updated != 1 { return Err(Refusal::Conflict); }
    tx.commit()?;
    Ok(state)
}

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture { dir: PathBuf, path: PathBuf }
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("autoference-release-fixture-{}-{}-{}",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&dir).unwrap();
        // macOS may expose the temporary directory through a parent symlink.
        // Resolve only the newly created fixture directory; keep NOFOLLOW on reopen.
        let dir = std::fs::canonicalize(dir).unwrap();
        let path = dir.join("state.sqlite3");
        Self { dir, path }
    }
    fn create(&self) -> Connection { Connection::open(&self.path).unwrap() }
    fn reopen(&self) -> Connection {
        Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
}
fn artifact(sequence: i64, byte: char) -> Artifact {
    Artifact { sequence, sha256: byte.to_string().repeat(64) }
}

#[test]
fn bootstrap_refuses_unknown_or_preexisting_state() {
    let mut c = Connection::open_in_memory().unwrap();
    assert_eq!(bootstrap(&mut c, artifact(1,'a'),false),Err(Refusal::Unauthorized));
    assert_eq!(object_count(&c).unwrap(),0);
    c.execute_batch("CREATE TABLE unrelated(id INTEGER);").unwrap();
    assert_eq!(bootstrap(&mut c, artifact(1,'a'),true),Err(Refusal::Schema));
    assert_eq!(object_count(&c).unwrap(),1);
}

#[test]
fn pending_update_persists_and_cancel_consumes_sequence() {
    let f = Fixture::new();
    let mut c = f.create();
    let original = artifact(1,'a');
    let target = artifact(2,'b');
    bootstrap(&mut c,original.clone(),true).unwrap();
    let staged = change(&mut c,1,Action::PrepareUpdate(target.clone()),true).unwrap();
    assert_eq!(staged.high_water,2);
    assert_eq!(staged.current,original);
    drop(c);
    let mut c = f.reopen();
    assert_eq!(read(&c).unwrap(),staged);
    assert_eq!(change(&mut c,1,Action::Cancel { observed:original.clone() },true),Err(Refusal::Conflict));
    assert_eq!(change(&mut c,2,Action::Cancel { observed:target.clone() },true),Err(Refusal::Invalid));
    assert_eq!(read(&c).unwrap(),staged);
    let cancelled = change(&mut c,2,Action::Cancel { observed:original.clone() },true).unwrap();
    assert_eq!(cancelled.high_water,2);
    assert!(cancelled.pending.is_none());
    assert_eq!(change(&mut c,3,Action::PrepareUpdate(target),true),Err(Refusal::Replay));
    assert_eq!(read(&c).unwrap(),cancelled);
    assert_eq!(bootstrap(&mut c,original,true),Err(Refusal::Schema));
}

#[test]
fn qualified_readback_and_explicit_rollback_keep_high_water() {
    let f = Fixture::new();
    let mut c = f.create();
    let original = artifact(1,'a');
    let target = artifact(3,'c');
    bootstrap(&mut c,original.clone(),true).unwrap();
    let staged = change(&mut c,1,Action::PrepareUpdate(target.clone()),true).unwrap();
    assert_eq!(change(&mut c,2,Action::Finish { observed:target.clone(),qualified:false },true),Err(Refusal::Invalid));
    assert_eq!(change(&mut c,2,Action::Finish { observed:artifact(3,'d'),qualified:true },true),Err(Refusal::Invalid));
    assert_eq!(read(&c).unwrap(),staged);
    let installed = change(&mut c,2,Action::Finish { observed:target.clone(),qualified:true },true).unwrap();
    assert_eq!(installed.current,target);
    assert_eq!(installed.fallback,Some(original.clone()));
    assert_eq!(change(&mut c,3,Action::PrepareRollback,false),Err(Refusal::Unauthorized));
    let rollback = change(&mut c,3,Action::PrepareRollback,true).unwrap();
    drop(c);
    let mut c = f.reopen();
    assert_eq!(read(&c).unwrap(),rollback);
    let restored = change(&mut c,4,Action::Finish { observed:original.clone(),qualified:true },true).unwrap();
    assert_eq!(restored.current,original);
    assert_eq!(restored.high_water,3);
    assert!(restored.fallback.is_none());
    assert_eq!(change(&mut c,5,Action::PrepareUpdate(target),true),Err(Refusal::Replay));
    assert!(change(&mut c,5,Action::PrepareUpdate(artifact(4,'d')),true).is_ok());
}

#[test]
fn concurrent_generations_refuse_stale_writes() {
    let f = Fixture::new();
    let mut a = f.create();
    bootstrap(&mut a,artifact(1,'a'),true).unwrap();
    let mut b = f.reopen();
    let state = read(&b).unwrap();
    let staged = change(&mut a,state.generation,Action::PrepareUpdate(artifact(2,'b')),true).unwrap();
    assert_eq!(change(&mut b,state.generation,Action::PrepareUpdate(artifact(3,'c')),true),Err(Refusal::Conflict));
    assert_eq!(read(&b).unwrap(),staged);
}

#[test]
fn invalid_schema_or_corrupt_state_refuses_changes() {
    let mut c = Connection::open_in_memory().unwrap();
    bootstrap(&mut c,artifact(1,'a'),true).unwrap();
    c.execute_batch("UPDATE release_fixture SET current_hash='gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg'").unwrap();
    assert_eq!(read(&c),Err(Refusal::Invalid));
    assert_eq!(change(&mut c,1,Action::PrepareUpdate(artifact(2,'b')),true),Err(Refusal::Invalid));
    c.execute_batch("PRAGMA user_version=2;").unwrap();
    assert_eq!(read(&c),Err(Refusal::Schema));
}
