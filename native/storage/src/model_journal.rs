//! Separate app-owned, local-only SQLite model staging journal.
//! This is not the scientific database, an OS file lock, installation record,
//! model qualification or authority to access paths or transmit data.
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::path::Path;
use std::time::Duration;

pub mod publication;

const APP_ID: i64 = 0x41554d4a; // AUMJ
const VERSION: i64 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JournalError {
    NotAuthorized,
    Invalid,
    WrongSchema,
    Unavailable,
    Conflict,
}
impl From<rusqlite::Error> for JournalError {
    fn from(_: rusqlite::Error) -> Self { Self::Unavailable }
}

fn hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The plan digest must bind the entire validated pinned manifest through a
/// reviewed versioned native contract. The artifact digest identifies expected
/// bytes, not a person/device. Both are local only; no paths are stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JournalKey {
    plan_sha256: String,
    artifact_sha256: String,
    expected_bytes: i64,
}
impl JournalKey {
    pub fn new(plan_sha256: String, artifact_sha256: String, expected_bytes: u64) -> Result<Self, JournalError> {
        if !hash(&plan_sha256) || !hash(&artifact_sha256) || expected_bytes == 0 {
            return Err(JournalError::Invalid);
        }
        let expected_bytes = i64::try_from(expected_bytes).map_err(|_| JournalError::Invalid)?;
        Ok(Self { plan_sha256, artifact_sha256, expected_bytes })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    pub offset: u64,
    pub prefix_sha256: Option<String>,
}
impl Checkpoint {
    pub fn empty() -> Self { Self { offset: 0, prefix_sha256: None } }
    fn valid(&self, expected: i64) -> bool {
        self.offset <= expected as u64 && match (&self.prefix_sha256, self.offset) {
            (None, 0) => true,
            (Some(digest), n) if n > 0 => hash(digest),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State { Pending, VerifiedBytes, Discarded }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub state: State,
    pub generation: u64,
    pub checkpoint: Checkpoint,
}

fn path_exists(path: &Path) -> Result<bool, JournalError> {
    if !path.is_absolute() { return Err(JournalError::Invalid); }
    super::ordinary_file(path).map(|file| file.is_some()).map_err(|_| JournalError::Unavailable)
}

fn configure(conn: &Connection, writable: bool) -> Result<(), JournalError> {
    conn.busy_timeout(Duration::from_millis(250))?;
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    if writable {
        // EXTRA also syncs the directory after a commit. Callers truncate or
        // replace file bytes next, so a commit must not roll back on power loss.
        conn.execute_batch("PRAGMA synchronous=EXTRA;")?;
    } else {
        conn.execute_batch("PRAGMA query_only=ON;")?;
    }
    Ok(())
}

fn identity(conn: &Connection) -> Result<(i64,i64), JournalError> {
    Ok((conn.query_row("PRAGMA application_id", [], |r|r.get(0))?,
        conn.query_row("PRAGMA user_version", [], |r|r.get(0))?))
}

fn check_schema(conn: &Connection) -> Result<(), JournalError> {
    if identity(conn)? != (APP_ID,VERSION) { return Err(JournalError::WrongSchema); }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'", [], |r|r.get(0))?;
    let table: i64 = conn.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name='model_stage' AND type='table'", [], |r|r.get(0))?;
    if count != 1 || table != 1 { return Err(JournalError::WrongSchema); }
    Ok(())
}

// The caller must independently verify a private app-owned parent directory
// and path ownership; never use the engine DB, preferences DB or a renderer
// path. The path check is not a race-proof filesystem sandbox.
fn open_writable(path: &Path, initialize: bool) -> Result<Connection, JournalError> {
    let exists = path_exists(path)?;
    if !exists && !initialize { return Err(JournalError::Unavailable); }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW | if initialize { OpenFlags::SQLITE_OPEN_CREATE } else { OpenFlags::empty() };
    let mut conn = Connection::open_with_flags(path, flags)?;
    configure(&conn, true)?;
    if initialize {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match identity(&tx)? {
            (0,0) => {
                let objects: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r|r.get(0))?;
                if objects != 0 { return Err(JournalError::WrongSchema); }
                tx.execute_batch("CREATE TABLE model_stage(
                    plan_sha256 TEXT NOT NULL CHECK(length(plan_sha256)=64),
                    artifact_sha256 TEXT NOT NULL CHECK(length(artifact_sha256)=64),
                    expected_bytes INTEGER NOT NULL CHECK(expected_bytes>0),
                    generation INTEGER NOT NULL CHECK(generation>0),
                    state INTEGER NOT NULL CHECK(state IN (0,1,2)),
                    offset INTEGER NOT NULL CHECK(offset>=0 AND offset<=expected_bytes),
                    prefix_sha256 TEXT,
                    PRIMARY KEY(plan_sha256,artifact_sha256),
                    CHECK((offset=0 AND prefix_sha256 IS NULL) OR
                          (offset>0 AND prefix_sha256 IS NOT NULL AND length(prefix_sha256)=64)),
                    CHECK(state!=0 OR offset<expected_bytes),
                    CHECK(state!=1 OR (offset=expected_bytes AND prefix_sha256=artifact_sha256))
                    ) STRICT;
                    PRAGMA application_id=1096109386;
                    PRAGMA user_version=1;")?;
            }
            (APP_ID,VERSION) => check_schema(&tx)?,
            _ => return Err(JournalError::WrongSchema),
        }
        tx.commit()?;
    }
    check_schema(&conn)?;
    Ok(conn)
}

fn read_entry(conn: &Connection, key: &JournalKey) -> Result<Option<Entry>, JournalError> {
    type Row = (i64,i64,i64,i64,Option<String>);
    let raw: Option<Row> = conn.query_row(
        "SELECT expected_bytes,generation,state,offset,prefix_sha256 FROM model_stage
         WHERE plan_sha256=?1 AND artifact_sha256=?2",
        params![key.plan_sha256, key.artifact_sha256],
        |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
    ).optional()?;
    let Some((bytes,generation,state,offset,prefix_sha256)) = raw else { return Ok(None); };
    if bytes != key.expected_bytes || generation <= 0 || offset < 0 { return Err(JournalError::Invalid); }
    let checkpoint = Checkpoint { offset: offset as u64, prefix_sha256 };
    let state = match state { 0=>State::Pending, 1=>State::VerifiedBytes, 2=>State::Discarded, _=>return Err(JournalError::Invalid) };
    if !checkpoint.valid(bytes) || (state==State::Pending && offset>=bytes)
        || (state==State::VerifiedBytes && (offset!=bytes || checkpoint.prefix_sha256.as_deref()!=Some(&key.artifact_sha256)))
    {
        return Err(JournalError::Invalid);
    }
    Ok(Some(Entry { state, generation: generation as u64, checkpoint }))
}

/// Inspect only one exact key. Missing DB is not initialized by read-back.
pub fn load(path: &Path, key: &JournalKey) -> Result<Option<Entry>, JournalError> {
    if !path_exists(path)? { return Ok(None); }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    configure(&conn, false)?;
    check_schema(&conn)?;
    read_entry(&conn, key)
}

/// Recover SQLite's own interrupted transaction before inspecting a pending
/// record. Requires a newly approved native caller already holding the
/// exclusive artifact lock. Missing or invalid databases are never created.
pub fn load_for_recovery(path: &Path, key: &JournalKey, affirmative: bool) -> Result<Option<Entry>, JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    let conn = open_writable(path, false)?;
    read_entry(&conn, key)
}

/// One SQLite snapshot for a freshly approved, exclusively locked set.
/// The caller binds the keys to the complete manifest and retains the locks.
pub fn verified_snapshot(path: &Path, keys: &[JournalKey], affirmative: bool)
    -> Result<Vec<Entry>, JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    if keys.is_empty() || keys.len() > autoference_core::local_model::MAX_SHARDS {
        return Err(JournalError::Invalid);
    }
    let mut seen = std::collections::BTreeSet::new();
    if keys.iter().any(|key| key.plan_sha256 != keys[0].plan_sha256 || !seen.insert(&key.artifact_sha256)) {
        return Err(JournalError::Invalid);
    }
    let mut conn = open_writable(path, false)?;
    let tx = conn.transaction()?;
    check_schema(&tx)?;
    let mut entries = Vec::with_capacity(keys.len());
    for key in keys {
        entries.push(read_entry(&tx, key)?.filter(|e| e.state == State::VerifiedBytes)
            .ok_or(JournalError::Conflict)?);
    }
    tx.commit()?;
    Ok(entries)
}

/// A transient CAS lease tied to one open journal connection. It is not a
/// filesystem lock or evidence that a worker is alive. The caller must acquire
/// exclusive staging handles, verify their bytes and prevent parallel writes.
pub struct Session {
    conn: Connection,
    key: JournalKey,
    generation: i64,
    checkpoint: Checkpoint,
}

/// Create a journal entry only after a fresh explicit model-transfer approval.
/// Never overwrite an existing entry or silently resume.
pub fn begin(path: &Path, key: JournalKey, affirmative: bool) -> Result<Session, JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    let conn = open_writable(path, true)?;
    let changed = conn.execute(
        "INSERT INTO model_stage VALUES(?1,?2,?3,1,0,0,NULL) ON CONFLICT DO NOTHING",
        params![key.plan_sha256,key.artifact_sha256,key.expected_bytes])?;
    if changed != 1 { return Err(JournalError::Conflict); }
    Ok(Session { conn, key, generation: 1, checkpoint: Checkpoint::empty() })
}

/// Reauthorize a pending stage after independently reading the actual
/// exclusive local file prefix. Exact checkpoint match is necessary. A new
/// generation invalidates stale journal writers, not their OS file handles.
pub fn resume(path: &Path, key: JournalKey, observed: &Checkpoint, affirmative: bool) -> Result<Session, JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    claim(path, key, observed, None)
}

/// Bind recovery to the generation observed before file verification or user
/// confirmation, even when a competing renewal preserved the same prefix.
pub fn resume_entry(path: &Path, key: JournalKey, observed: &Entry, affirmative: bool) -> Result<Session, JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    if observed.state != State::Pending { return Err(JournalError::Conflict); }
    claim(path, key, &observed.checkpoint, Some(observed.generation))
}

fn claim(path: &Path, key: JournalKey, observed: &Checkpoint, generation: Option<u64>) -> Result<Session, JournalError> {
    if !observed.valid(key.expected_bytes) { return Err(JournalError::Invalid); }
    let mut conn = open_writable(path, false)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let entry = read_entry(&tx,&key)?.ok_or(JournalError::Conflict)?;
    if entry.state != State::Pending || &entry.checkpoint != observed
        || generation.is_some_and(|expected| expected != entry.generation) {
        return Err(JournalError::Conflict);
    }
    let old = i64::try_from(entry.generation).map_err(|_|JournalError::Invalid)?;
    let generation = old.checked_add(1).ok_or(JournalError::Conflict)?;
    let changed = tx.execute(
        "UPDATE model_stage SET generation=?1 WHERE plan_sha256=?2 AND artifact_sha256=?3 AND generation=?4 AND state=0",
        params![generation,key.plan_sha256,key.artifact_sha256,old])?;
    if changed != 1 { return Err(JournalError::Conflict); }
    tx.commit()?;
    Ok(Session { conn, key, generation, checkpoint: entry.checkpoint })
}

fn require_current(conn: &Connection, key: &JournalKey, generation: i64, checkpoint: &Checkpoint) -> Result<(), JournalError> {
    let entry = read_entry(conn,key)?.ok_or(JournalError::Conflict)?;
    if entry.state != State::Pending || entry.generation != generation as u64
        || &entry.checkpoint != checkpoint {
        return Err(JournalError::Conflict);
    }
    Ok(())
}

impl Session {
    /// Check the pending generation before physical writes begin. This does
    /// not substitute for the independently acquired exclusive artifact lock.
    pub fn ensure_current(&self) -> Result<(), JournalError> {
        require_current(&self.conn,&self.key,self.generation,&self.checkpoint)
    }

    /// Exclude other journal writers during one local file mutation. Never
    /// wait for input or approval inside this callback. SQLite cannot roll
    /// back file bytes, so durable prefix recovery still applies on failure.
    pub fn while_current<T>(&mut self, mutate: impl FnOnce() -> T) -> Result<T, JournalError> {
        let tx=self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_current(&tx,&self.key,self.generation,&self.checkpoint)?;
        let result=mutate();
        tx.commit()?;
        Ok(result)
    }

    /// Record only a strictly increasing, independently fsync'd and verified
    /// prefix checkpoint. A crash may leave extra unjournaled file bytes; the
    /// caller must not resume until it verifies/reconciles the exact prefix.
    pub fn checkpoint(&mut self, checkpoint: Checkpoint) -> Result<(), JournalError> {
        if !checkpoint.valid(self.key.expected_bytes) || checkpoint.offset <= self.checkpoint.offset
            || checkpoint.offset >= self.key.expected_bytes as u64
        {
            return Err(JournalError::Invalid);
        }
        let next = self.generation.checked_add(1).ok_or(JournalError::Conflict)?;
        let changed = self.conn.execute(
            "UPDATE model_stage SET generation=?1,offset=?2,prefix_sha256=?3
             WHERE plan_sha256=?4 AND artifact_sha256=?5 AND expected_bytes=?6 AND generation=?7 AND state=0
             AND offset=?8 AND prefix_sha256 IS ?9",
            params![next,checkpoint.offset as i64,checkpoint.prefix_sha256,self.key.plan_sha256,
                self.key.artifact_sha256,self.key.expected_bytes,self.generation,
                self.checkpoint.offset as i64,self.checkpoint.prefix_sha256])?;
        if changed != 1 { return Err(JournalError::Conflict); }
        self.generation = next;
        self.checkpoint = checkpoint;
        Ok(())
    }

    /// Forget the recorded prefix so the stage is copied again from its first
    /// byte. Record this before truncating the file: an interruption in
    /// between then leaves an oversized stage, which the next approved repair
    /// discards, never a journaled prefix that the file no longer holds.
    pub fn rewind(&mut self) -> Result<(), JournalError> {
        // Nothing to forget, but a stale writer must still learn that it is stale.
        if self.checkpoint.offset == 0 { return self.ensure_current(); }
        let next = self.generation.checked_add(1).ok_or(JournalError::Conflict)?;
        let changed = self.conn.execute(
            "UPDATE model_stage SET generation=?1,offset=0,prefix_sha256=NULL
             WHERE plan_sha256=?2 AND artifact_sha256=?3 AND expected_bytes=?4 AND generation=?5 AND state=0
             AND offset=?6 AND prefix_sha256 IS ?7",
            params![next,self.key.plan_sha256,self.key.artifact_sha256,self.key.expected_bytes,
                self.generation,self.checkpoint.offset as i64,self.checkpoint.prefix_sha256])?;
        if changed != 1 { return Err(JournalError::Conflict); }
        self.generation = next;
        self.checkpoint = Checkpoint::empty();
        Ok(())
    }

    /// The caller must first synchronize and independently read back the
    /// exact file bytes. A verified-byte record is not an installation,
    /// immutable snapshot or permission to execute a model.
    pub fn mark_verified(self, observed_bytes: u64, observed_sha256: &str) -> Result<(), JournalError> {
        if observed_bytes != self.key.expected_bytes as u64 || observed_sha256 != self.key.artifact_sha256 {
            return Err(JournalError::Invalid);
        }
        let next = self.generation.checked_add(1).ok_or(JournalError::Conflict)?;
        let changed = self.conn.execute(
            "UPDATE model_stage SET generation=?1,state=1,offset=expected_bytes,prefix_sha256=artifact_sha256
             WHERE plan_sha256=?2 AND artifact_sha256=?3 AND expected_bytes=?4 AND generation=?5 AND state=0
             AND offset=?6 AND prefix_sha256 IS ?7",
            params![next,self.key.plan_sha256,self.key.artifact_sha256,self.key.expected_bytes,self.generation,
                self.checkpoint.offset as i64,self.checkpoint.prefix_sha256])?;
        if changed != 1 { return Err(JournalError::Conflict); }
        Ok(())
    }
}

/// Explicitly abandon a journal entry at its observed generation. No file is
/// deleted, truncated or renamed; a separate reviewed owned-file cleanup is
/// required. Discarded entries cannot be resumed or resurrected implicitly.
pub fn discard(path: &Path, key: &JournalKey, generation: u64, affirmative: bool) -> Result<(), JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    let old = i64::try_from(generation).map_err(|_|JournalError::Invalid)?;
    if old <= 0 { return Err(JournalError::Invalid); }
    let next = old.checked_add(1).ok_or(JournalError::Conflict)?;
    let conn = open_writable(path, false)?;
    let changed = conn.execute(
        "UPDATE model_stage SET generation=?1,state=2 WHERE plan_sha256=?2 AND artifact_sha256=?3
         AND expected_bytes=?4 AND generation=?5 AND state IN (0,1)",
        params![next,key.plan_sha256,key.artifact_sha256,key.expected_bytes,old])?;
    if changed != 1 { return Err(JournalError::Conflict); }
    Ok(())
}

/// Whether `forget_plan` can use this journal. Missing is fine and stays so.
pub fn check(path: &Path) -> Result<(), JournalError> {
    if path_exists(path)? { open_writable(path, false)?; }
    Ok(())
}

/// Delete every record of one plan, so that the same model can be saved as
/// new. Nothing to delete is success. The caller holds the library lock and
/// already took the saved copy away from its published name.
pub fn forget_plan(path: &Path, plan_sha256: &str, affirmative: bool) -> Result<(), JournalError> {
    if !affirmative { return Err(JournalError::NotAuthorized); }
    if !hash(plan_sha256) { return Err(JournalError::Invalid); }
    if !path_exists(path)? { return Ok(()); }
    open_writable(path, false)?.execute("DELETE FROM model_stage WHERE plan_sha256=?1", [plan_sha256])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64,Ordering};
    use std::time::SystemTime;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    struct Fixture { dir: PathBuf, path: PathBuf }
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("autoference-journal-{}-{}-{}",std::process::id(),
                SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            std::fs::create_dir(&dir).unwrap();
            let dir=std::fs::canonicalize(dir).unwrap();
            let path=dir.join("journal.sqlite3");
            Self { dir,path }
        }
    }
    impl Drop for Fixture { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.dir); } }
    fn key() -> JournalKey { JournalKey::new("a".repeat(64),"b".repeat(64),100).unwrap() }
    fn cp(n:u64) -> Checkpoint { Checkpoint { offset:n,prefix_sha256:Some("c".repeat(64)) } }
    #[test]
    fn read_and_declined_approval_never_create_db() {
        let f=Fixture::new();
        assert_eq!(load(&f.path,&key()).unwrap(),None);
        assert!(matches!(begin(&f.path,key(),false),Err(JournalError::NotAuthorized)));
        assert!(!f.path.exists());
        assert!(JournalKey::new("bad".to_owned(),"b".repeat(64),100).is_err());
    }
    #[test]
    fn verified_snapshot_requires_one_current_plan_and_all_its_requested_parts() {
        let f = Fixture::new();
        let second = JournalKey::new("a".repeat(64), "c".repeat(64), 100).unwrap();
        let foreign = JournalKey::new("d".repeat(64), "c".repeat(64), 100).unwrap();
        let keys = [key(), second.clone()];
        let observe = || verified_snapshot(&f.path, &keys, true);
        assert_eq!(verified_snapshot(&f.path, &keys, false), Err(JournalError::NotAuthorized));
        for invalid in [vec![], vec![key(),key()], vec![key(),foreign]] {
            assert_eq!(verified_snapshot(&f.path, &invalid, true), Err(JournalError::Invalid));
        }
        assert!(!f.path.exists());
        begin(&f.path,key(),true).unwrap().mark_verified(100,&"b".repeat(64)).unwrap();
        assert_eq!(observe(), Err(JournalError::Conflict));
        let stage = begin(&f.path,second.clone(),true).unwrap();
        assert_eq!(observe(), Err(JournalError::Conflict));
        stage.mark_verified(100,&"c".repeat(64)).unwrap();
        let initial = observe().unwrap();
        assert_eq!(initial.len(), 2);
        Connection::open(&f.path).unwrap().execute(
            "UPDATE model_stage SET generation=generation+1 WHERE artifact_sha256=?1",
            [&second.artifact_sha256]).unwrap();
        let changed = observe().unwrap();
        assert_eq!(initial[0], changed[0]);
        assert_ne!(initial[1], changed[1]);
        discard(&f.path, &second, changed[1].generation, true).unwrap();
        assert_eq!(observe(), Err(JournalError::Conflict));
    }

    #[test]
    fn durable_checkpoint_reopens_and_requires_exact_fresh_resume() {
        let f=Fixture::new();
        let mut s=begin(&f.path,key(),true).unwrap();
        s.checkpoint(cp(10)).unwrap();
        assert_eq!(s.checkpoint(cp(9)),Err(JournalError::Invalid));
        assert_eq!(s.checkpoint(cp(100)),Err(JournalError::Invalid));
        drop(s);
        let entry=load(&f.path,&key()).unwrap().unwrap();
        assert_eq!(entry.checkpoint,cp(10));
        assert_eq!(entry.state,State::Pending);
        assert!(matches!(resume(&f.path,key(),&cp(11),true),Err(JournalError::Conflict)));
        assert!(matches!(resume(&f.path,key(),&cp(10),false),Err(JournalError::NotAuthorized)));
        let mut s=resume(&f.path,key(),&entry.checkpoint,true).unwrap();
        s.checkpoint(cp(20)).unwrap();
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().checkpoint,cp(20));
    }
    #[test]
    fn rewind_forgets_the_prefix_only_for_the_current_writer() {
        let f=Fixture::new();
        let mut s=begin(&f.path,key(),true).unwrap();
        let fresh=load(&f.path,&key()).unwrap().unwrap();
        s.rewind().unwrap();
        assert_eq!(load(&f.path,&key()).unwrap().unwrap(),fresh);
        // A resume takes the claim; the earlier writer is refused at offset 0 too.
        let mut stale=std::mem::replace(&mut s,resume(&f.path,key(),&Checkpoint::empty(),true).unwrap());
        assert_eq!(stale.rewind(),Err(JournalError::Conflict));
        s.checkpoint(cp(10)).unwrap();
        let before=load(&f.path,&key()).unwrap().unwrap();
        s.rewind().unwrap();
        let after=load(&f.path,&key()).unwrap().unwrap();
        assert_eq!((after.state,after.checkpoint,after.generation),
            (State::Pending,Checkpoint::empty(),before.generation+1));
        // The same writer continues from the first byte.
        s.checkpoint(cp(5)).unwrap();
        drop(s);
        // A writer that lost its claim cannot rewind what another one recorded.
        let entry=load(&f.path,&key()).unwrap().unwrap();
        let mut stale=resume(&f.path,key(),&entry.checkpoint,true).unwrap();
        let mut current=resume(&f.path,key(),&entry.checkpoint,true).unwrap();
        assert_eq!(stale.rewind(),Err(JournalError::Conflict));
        current.checkpoint(cp(20)).unwrap();
        assert_eq!(stale.rewind(),Err(JournalError::Conflict));
        assert_eq!(current.conn.query_row("PRAGMA synchronous",[],|r|r.get::<_,i64>(0)),Ok(3));
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().checkpoint,cp(20));
    }
    #[test]
    fn journal_mutation_excludes_a_competing_writer_only_during_the_callback() {
        let f=Fixture::new();
        let mut writer=begin(&f.path,key(),true).unwrap();
        let other=Connection::open(&f.path).unwrap();
        other.busy_timeout(Duration::ZERO).unwrap();
        let renew=|| other.execute("UPDATE model_stage SET generation=generation+1",[]);
        writer.while_current(|| {
            assert_eq!(renew().unwrap_err().sqlite_error_code(),Some(rusqlite::ErrorCode::DatabaseBusy));
        }).unwrap();
        assert_eq!(renew().unwrap(),1);
        assert_eq!(writer.while_current(|| panic!("stale writer was admitted")),Err::<(),_>(JournalError::Conflict));
    }

    #[test]
    fn preview_cannot_claim_a_newer_generation_with_unchanged_bytes() {
        let f=Fixture::new();
        let mut writer=begin(&f.path,key(),true).unwrap();
        writer.checkpoint(cp(10)).unwrap();
        let preview=load(&f.path,&key()).unwrap().unwrap();
        assert!(matches!(resume_entry(&f.path,key(),&preview,false),Err(JournalError::NotAuthorized)));
        let mut current=resume_entry(&f.path,key(),&preview,true).unwrap();
        assert!(matches!(resume_entry(&f.path,key(),&preview,true),Err(JournalError::Conflict)));
        current.ensure_current().unwrap();
        current.checkpoint(cp(20)).unwrap();
        current.mark_verified(100,&"b".repeat(64)).unwrap();
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().state,State::VerifiedBytes);
    }

    #[test]
    fn resumed_session_rejects_digest_drift_at_the_same_offset_and_generation() {
        let f=Fixture::new();
        let mut initial=begin(&f.path,key(),true).unwrap();
        initial.checkpoint(cp(10)).unwrap();
        drop(initial);
        let mut active=resume(&f.path,key(),&cp(10),true).unwrap();
        let other=Connection::open(&f.path).unwrap();
        other.execute("UPDATE model_stage SET prefix_sha256=?1", ["d".repeat(64)]).unwrap();
        let changed=load(&f.path,&key()).unwrap();
        assert_eq!(active.ensure_current(),Err(JournalError::Conflict));
        assert_eq!(active.checkpoint(cp(15)),Err(JournalError::Conflict));
        assert_eq!(active.mark_verified(100,&"b".repeat(64)),Err(JournalError::Conflict));
        assert_eq!(load(&f.path,&key()).unwrap(),changed);
    }

    #[test]
    fn duplicate_begin_and_stale_generation_cannot_mutate() {
        let f=Fixture::new();
        let mut old=begin(&f.path,key(),true).unwrap();
        assert!(matches!(begin(&f.path,key(),true),Err(JournalError::Conflict)));
        let mut current=resume(&f.path,key(),&Checkpoint::empty(),true).unwrap();
        assert_eq!(old.checkpoint(cp(5)),Err(JournalError::Conflict));
        current.checkpoint(cp(10)).unwrap();
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().checkpoint,cp(10));
    }
    #[test]
    fn wrong_hash_cannot_mark_verified_and_correct_hash_is_not_installation() {
        let f=Fixture::new();
        let session=begin(&f.path,key(),true).unwrap();
        assert_eq!(session.mark_verified(100,&"c".repeat(64)),Err(JournalError::Invalid));
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().state,State::Pending);
        let session=resume(&f.path,key(),&Checkpoint::empty(),true).unwrap();
        session.mark_verified(100,&"b".repeat(64)).unwrap();
        let entry=load(&f.path,&key()).unwrap().unwrap();
        assert_eq!(entry.state,State::VerifiedBytes);
        assert_eq!(entry.checkpoint.offset,100);
        assert!(matches!(resume(&f.path,key(),&entry.checkpoint,true),Err(JournalError::Conflict)));
    }
    #[test]
    fn discard_is_explicit_generation_checked_and_does_not_remove_files() {
        let f=Fixture::new();
        let path=f.dir.join("fixture-stage");
        std::fs::write(&path,b"fixture").unwrap();
        let mut s=begin(&f.path,key(),true).unwrap();
        let initial=load(&f.path,&key()).unwrap().unwrap();
        s.checkpoint(cp(10)).unwrap();
        assert_eq!(discard(&f.path,&key(),initial.generation,true),Err(JournalError::Conflict));
        let current=load(&f.path,&key()).unwrap().unwrap();
        assert_eq!(discard(&f.path,&key(),current.generation,false),Err(JournalError::NotAuthorized));
        discard(&f.path,&key(),current.generation,true).unwrap();
        assert_eq!(s.checkpoint(cp(20)),Err(JournalError::Conflict));
        assert_eq!(load(&f.path,&key()).unwrap().unwrap().state,State::Discarded);
        assert_eq!(std::fs::read(path).unwrap(),b"fixture");
    }
    #[test]
    fn refuses_other_sqlite_schemas_without_modifying_them() {
        let f=Fixture::new();
        {
            let c=Connection::open(&f.path).unwrap();
            c.execute_batch("CREATE TABLE unrelated(n INTEGER); INSERT INTO unrelated VALUES(7);").unwrap();
        }
        assert_eq!(load(&f.path,&key()),Err(JournalError::WrongSchema));
        assert!(matches!(begin(&f.path,key(),true),Err(JournalError::WrongSchema)));
        let c=Connection::open(&f.path).unwrap();
        assert_eq!(identity(&c).unwrap(),(0,0));
        assert_eq!(c.query_row("SELECT n FROM unrelated",[],|r|r.get::<_,i64>(0)).unwrap(),7);
    }
    #[test]
    fn forgetting_a_plan_deletes_all_its_records_and_nothing_else() {
        let f=Fixture::new();
        let plan="a".repeat(64);
        assert_eq!((check(&f.path),forget_plan(&f.path,&plan,true)),(Ok(()),Ok(())));
        assert!(!f.path.exists());
        let second=JournalKey::new(plan.clone(),"c".repeat(64),100).unwrap();
        let other=JournalKey::new("d".repeat(64),"b".repeat(64),100).unwrap();
        begin(&f.path,key(),true).unwrap().mark_verified(100,&"b".repeat(64)).unwrap();
        for k in [&second,&other] {begin(&f.path,k.clone(),true).unwrap();}
        let kept=load(&f.path,&other).unwrap();
        assert_eq!(forget_plan(&f.path,&plan,false),Err(JournalError::NotAuthorized));
        assert_eq!(forget_plan(&f.path,"%",true),Err(JournalError::Invalid));
        assert!(load(&f.path,&key()).unwrap().is_some());
        for _ in 0..2 {
            forget_plan(&f.path,&plan,true).unwrap();
            assert_eq!((load(&f.path,&key()),load(&f.path,&second)),(Ok(None),Ok(None)));
            assert_eq!(load(&f.path,&other).unwrap(),kept);
        }
        assert!(begin(&f.path,key(),true).is_ok());
        Connection::open(&f.path).unwrap().execute_batch("PRAGMA user_version=2;").unwrap();
        let before=std::fs::read(&f.path).unwrap();
        assert_eq!(check(&f.path),Err(JournalError::WrongSchema));
        assert_eq!(forget_plan(&f.path,&plan,true),Err(JournalError::WrongSchema));
        assert_eq!(std::fs::read(&f.path).unwrap(),before);
    }
}
