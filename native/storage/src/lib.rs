//! Read-only native access to the existing engine-owned SQLite profile index.
//! Stored incumbents are not evidence of present compatibility or activation.
#![forbid(unsafe_code)]

pub mod collective_cache;
pub mod collective_outbox;
pub mod preferences;
pub mod model_journal;
pub mod participation;
pub mod workload_measurement;
pub mod experiment_record;
pub mod screen_record;
pub mod contribution;
pub mod research_choices;
pub mod research_service;

use rusqlite::{Connection, OpenFlags};
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};
use workload_measurement::StoreError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Inventory {
    Missing,
    NotInitialized,
    UnsupportedSchema,
    Unavailable,
    Stored { generation: u64, prefill: u64, combined: u64 },
}

impl Inventory {
    pub fn state(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::NotInitialized => "not_initialized",
            Self::UnsupportedSchema => "unsupported_schema",
            Self::Unavailable => "unavailable",
            Self::Stored { generation: 0, prefill: 0, combined: 0 } => "empty",
            Self::Stored { .. } => "stored_unverified",
        }
    }
}

pub mod historical_learning;

fn unlinked_metadata(path: &Path) -> Result<Option<std::fs::Metadata>, ()> {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        _ => return Err(()),
    };
    if meta.file_type().is_symlink() { return Err(()); }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject all reparse tags, including non-symlink reparse points.
        if meta.file_attributes() & 0x400 != 0 { return Err(()); }
    }
    Ok(Some(meta))
}

fn ordinary_file(path: &Path) -> Result<Option<std::fs::Metadata>, ()> {
    let file = unlinked_metadata(path)?;
    if file.as_ref().is_some_and(|meta| !meta.is_file()) { return Err(()); }
    Ok(file)
}

fn database_file_exists(path: &Path) -> Result<bool, ()> {
    let file = ordinary_file(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.as_ref().is_some_and(|meta| meta.nlink() != 1) { return Err(()); }
    }
    Ok(file.is_some())
}

fn checked_database(path: &Path) -> Result<bool, ()> {
    // Check from the root before even testing whether the database exists.
    let parents: Vec<_> = path.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()).collect();
    for parent in parents.into_iter().rev() {
        match unlinked_metadata(parent)? {
            Some(meta) if meta.is_dir() => (),
            None => return Ok(false),
            _ => return Err(()),
        }
    }
    let exists = database_file_exists(path)?;
    // A read-only connection can still open or create SQLite's WAL helpers.
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut helper = path.as_os_str().to_os_string();
        helper.push(suffix);
        if database_file_exists(Path::new(&helper))? && !exists { return Err(()); }
    }
    Ok(exists)
}

// SQLite canonicalises paths, and NOFOLLOW rejects /proc/self/fd ancestors.
// Check the open database itself as well as the entry in the held directory.
#[cfg(target_os = "linux")]
fn verify_held_database(db: &Connection, folder: &File, name: &str) -> Result<(), ()> {
    use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
    let entry = Path::new(&format!("/proc/self/fd/{}", folder.as_raw_fd())).join(name);
    let identity = |path: &Path| {
        let file = ordinary_file(path)?.ok_or(())?;
        if file.nlink() != 1 { return Err(()); }
        Ok((file.dev(), file.ino()))
    };
    let expected = identity(&entry)?;
    let opened = Path::new(db.path().ok_or(())?);
    if identity(opened)? != expected { return Err(()); }
    let mut moved = 1;
    db.file_control(rusqlite::DEFAULT_NAME, rusqlite::FileControl::HasMoved(&mut moved)).map_err(|_| ())?;
    if moved != 0 || identity(opened)? != expected || identity(&entry)? != expected { return Err(()); }
    Ok(())
}

fn open_read_only(path: &Path) -> Result<Option<Connection>, ()> {
    if !checked_database(path)? { return Ok(None); }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let conn = Connection::open_with_flags(path, flags).map_err(|_| ())?;
    conn.busy_timeout(Duration::from_millis(250)).map_err(|_| ())?;
    conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;").map_err(|_| ())?;
    Ok(Some(conn))
}

/// A new file that only this user can open, in a folder that is made when missing.
fn create_private(path: &Path) -> Result<File, ()> {
    let mut dir = std::fs::DirBuilder::new();
    let mut file = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        dir.mode(0o700);
        file.mode(0o600);
    }
    dir.recursive(true).create(path.parent().ok_or(())?).map_err(|_| ())?;
    if checked_database(path)? { return Err(()); }
    file.write(true).create_new(true).open(path).map_err(|_| ())
}

/// An app-private database that only this user can open, created when missing.
fn open_private(path: &Path) -> Result<Connection, StoreError> {
    let unavailable = |()| StoreError::Unavailable;
    if !checked_database(path).map_err(unavailable)? { create_private(path).map_err(unavailable)?; }
    open_existing_private(path)
}

fn open_existing_private(path: &Path) -> Result<Connection, StoreError> {
    let conn = Connection::open_with_flags(path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    // SQLite opens a file without write access for reading only, also while another program
    // holds it on Windows. That passes, and says nothing about damage.
    if conn.is_readonly("main")? { return Err(StoreError::Unavailable); }
    conn.busy_timeout(Duration::from_millis(250))?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
    Ok(conn)
}

/// Whether a newer build of this application wrote the database. Asks only for numbers that
/// SQLite answers without reading the tables, because it can call a table that it does not
/// know damage. So every new format of a file must raise its `user_version`; all are at 1 now.
/// Not read from the file itself: closing that would drop the locks of this process on it.
pub fn newer_format(path: &Path) -> bool { reads_as_newer(path) == Ok(true) }

fn reads_as_newer(path: &Path) -> Result<bool, StoreError> {
    let Some(conn) = open_read_only(path).map_err(|()| StoreError::Unavailable)? else { return Ok(false) };
    let number = |name| conn.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    // `AU` and `AF` start every application id here; the preferences have none.
    let id = number("application_id")?;
    Ok((id == 0 || matches!(id >> 16, 0x4155 | 0x4146)) && number("user_version")? > 1)
}

/// Remove a database together with its helpers; the helpers first, because
/// `checked_database` refuses them without it. One of a newer build stays,
/// and so does one that cannot tell now, such as while another program holds it.
fn remove_private(path: &Path) -> Result<(), ()> {
    if !checked_database(path)? { return Ok(()); }
    if !matches!(reads_as_newer(path), Ok(false) | Err(StoreError::Damaged)) { return Err(()); }
    for suffix in ["-wal", "-shm", "-journal", ""] {
        let mut file = path.as_os_str().to_os_string();
        file.push(suffix);
        match std::fs::remove_file(Path::new(&file)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(()),
            _ => (),
        }
    }
    Ok(())
}

/// One place on this computer, held until this is dropped or its process ends.
struct Lock(File);

impl Lock {
    /// `None` while another copy of the application holds it.
    fn take(path: &Path) -> Result<Option<Self>, ()> {
        let open = || File::options().write(true).open(path).map_err(|_| ());
        let file = if checked_database(path)? {
            open()?
        } else {
            match create_private(path) {
                Ok(file) => file,
                // A concurrent first owner can win creation. Revalidate the
                // entire path before opening its file and trying the same lock.
                Err(()) if checked_database(path)? => open()?,
                Err(()) => return Err(()),
            }
        };
        match file.try_lock() {
            Ok(()) => Ok(Some(Self(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(_)) => Err(()),
        }
    }
}

/// Closing the file is not enough: a child that starts at this moment has a
/// copy until it runs its own program, and that copy keeps the lock.
impl Drop for Lock {
    fn drop(&mut self) { let _ = self.0.unlock(); }
}

/// No database creation, migration, recovery, mutation or raw record export.
/// A successful inventory is only a snapshot of stored incumbent pointers.
pub fn inspect(path: &Path) -> Inventory {
    let mut conn = match open_read_only(path) {
        Ok(Some(conn)) => conn,
        Ok(None) => return Inventory::Missing,
        Err(()) => return Inventory::Unavailable,
    };
    let result = (|| {
        let deadline = Instant::now() + Duration::from_millis(350);
        conn.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
        let tx = conn.unchecked_transaction()?;
        let result = inspect_snapshot(&tx)?;
        tx.commit()?;
        Ok::<Inventory, rusqlite::Error>(result)
    })();
    result.unwrap_or(Inventory::Unavailable)
}

fn inspect_snapshot(conn: &Connection) -> rusqlite::Result<Inventory> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != 1 {
        return Ok(Inventory::UnsupportedSchema);
    }
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name IN ('runs','experiments')",
        [], |row| row.get(0),
    )?;
    if tables != 2 {
        return Ok(Inventory::Unavailable);
    }
    if let Some(state) = profile_schema_issue(conn)? { return Ok(state); }
    inspect_profiles(conn)
}

fn profile_schema_issue(conn: &Connection) -> rusqlite::Result<Option<Inventory>> {
    let (objects, tables): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE type='table') FROM sqlite_schema WHERE name COLLATE NOCASE IN
        ('local_profile_schema','local_profiles','local_profile_incumbents','local_profile_history')",
        [], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if objects == 0 {
        return Ok(Some(Inventory::NotInitialized));
    }
    if objects != 4 || tables != 4 {
        return Ok(Some(Inventory::Unavailable));
    }
    let schema: (i64, Option<i64>, Option<i64>) = conn.query_row(
        "SELECT COUNT(*), MIN(version), MAX(version) FROM local_profile_schema",
        [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if schema != (1, Some(1), Some(1)) {
        return Ok(Some(Inventory::UnsupportedSchema));
    }
    Ok(None)
}

fn inspect_profiles(conn: &Connection) -> rusqlite::Result<Inventory> {
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM local_profile_incumbents", [], |r| r.get(0),
    )?;
    let Ok(total) = u64::try_from(total) else { return Ok(Inventory::Unavailable); };
    if conn.query_row(
        "SELECT EXISTS(SELECT context FROM local_profiles EXCEPT SELECT context FROM local_profile_history)",
        [], |r| r.get::<_, bool>(0),
    )? {
        return Ok(Inventory::Unavailable);
    }
    // Start from history so a lost incumbent pointer cannot look like an empty store.
    let mut statement = conn.prepare(
        "WITH latest AS (SELECT context, MAX(id) AS id FROM local_profile_history GROUP BY context)
         SELECT p.objective, p.profile, p.context, p.evidence, p.lower, p.score, p.upper,
                candidate.id IS NOT NULL AND reference.id IS NOT NULL
                AND typeof(p.experiment_id)='integer' AND p.experiment_id>0
                AND typeof(p.reference_id)='integer' AND p.reference_id>0
         FROM latest l JOIN local_profile_history h ON h.id=l.id
         LEFT JOIN local_profile_incumbents i ON i.context=l.context AND i.profile=h.current
         LEFT JOIN local_profiles p ON p.profile=i.profile AND p.context=i.context AND p.state='eligible'
         LEFT JOIN runs r ON r.id=p.run_id AND r.status='completed'
         LEFT JOIN experiments candidate ON candidate.id=p.experiment_id AND candidate.run_id=r.id
              AND candidate.signature=r.signature AND candidate.phase='final' AND candidate.status='ok'
         LEFT JOIN experiments reference ON reference.id=p.reference_id AND reference.run_id=r.id
              AND reference.signature=r.signature AND reference.phase='final' AND reference.status='ok'
         WHERE h.current IS NOT NULL OR h.reason IS NOT 'quarantine' ORDER BY l.context",
    )?;
    let mut rows = statement.query([])?;
    let (mut generation, mut prefill, mut combined) = (0u64, 0u64, 0u64);
    let mut previous = None;
    while let Some(row) = rows.next()? {
        let text = |index: usize| row.get_ref(index).ok()?.as_str().ok();
        let (Some(key), Some(context), Some(evidence)) = (text(1), text(2), text(3)) else {
            return Ok(Inventory::Unavailable);
        };
        if !row.get::<_, bool>(7)? || key.len() != 64
            || previous.as_deref() == Some(context)
            || autoference_core::local_profile_key(context, evidence).as_deref() != Some(key) {
            return Ok(Inventory::Unavailable);
        }
        previous = Some(context.to_owned());
        let (Ok(lower), Ok(score), Ok(upper)) =
            (row.get::<_, f64>(4), row.get::<_, f64>(5), row.get::<_, f64>(6)) else {
            return Ok(Inventory::Unavailable);
        };
        if !(0.0 < lower && lower <= score && score <= upper && upper.is_finite()) {
            return Ok(Inventory::Unavailable);
        }
        match text(0) {
            Some("gen") => generation += 1,
            Some("prefill") => prefill += 1,
            Some("combined") => combined += 1,
            _ => return Ok(Inventory::Unavailable),
        }
    }
    if generation.checked_add(prefill).and_then(|n| n.checked_add(combined)) != Some(total) {
        return Ok(Inventory::Unavailable);
    }
    Ok(Inventory::Stored { generation, prefill, combined })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_first_open_has_one_owner_and_reports_contention() {
        let path = std::env::temp_dir().canonicalize().unwrap()
            .join(format!("autoference-first-lock-{}", std::process::id()));
        let barrier = std::sync::Barrier::new(8);
        let owners = std::thread::scope(|scope| {
            let starters: Vec<_> = (0..8).map(|_| scope.spawn(|| {
                barrier.wait();
                Lock::take(&path)
            })).collect();
            starters.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
        });
        let acquired = owners.iter().filter(|r| matches!(r, Ok(Some(_)))).count();
        let busy = owners.iter().filter(|r| matches!(r, Ok(None))).count();
        drop(owners);
        std::fs::remove_file(path).unwrap();
        assert_eq!((acquired, busy), (1, 7));
    }

    #[test]
    fn a_lock_ends_with_its_owner_although_a_child_still_has_a_copy() {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!("autoference-lock-{}", std::process::id()));
        let lock = Lock::take(&path).unwrap().unwrap();
        let copy = lock.0.try_clone().unwrap();
        assert!(Lock::take(&path).unwrap().is_none());
        drop(lock);
        let again = Lock::take(&path).unwrap().is_some();
        drop(copy);
        std::fs::remove_file(&path).unwrap();
        assert!(again);
    }

    fn schema() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA user_version=1;
             CREATE TABLE runs(id TEXT PRIMARY KEY, signature TEXT, status TEXT);
             CREATE TABLE experiments(id INTEGER PRIMARY KEY, run_id TEXT, signature TEXT, phase TEXT, status TEXT);",
        ).unwrap();
        conn
    }

    fn profiles(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE local_profile_schema(version INTEGER PRIMARY KEY);
             INSERT INTO local_profile_schema VALUES(1);
             CREATE TABLE local_profiles(profile TEXT PRIMARY KEY, context TEXT,
                 objective TEXT, state TEXT, evidence TEXT, score REAL, lower REAL, upper REAL,
                 run_id TEXT, experiment_id INTEGER, reference_id INTEGER);
             CREATE TABLE local_profile_incumbents(context TEXT PRIMARY KEY, profile TEXT);
             CREATE TABLE local_profile_history(id INTEGER PRIMARY KEY, context TEXT, current TEXT,
                 reason TEXT DEFAULT 'strict-observed-range-improvement');
             INSERT INTO runs VALUES('r','sig','completed');
             INSERT INTO experiments VALUES(1,'r','sig','final','ok'),(2,'r','sig','final','ok');",
        ).unwrap();
    }

    fn add_profile(conn: &Connection, evidence: &str, objective: &str) {
        let context = "c".repeat(64);
        let key = autoference_core::local_profile_key(&context, evidence).unwrap();
        conn.execute("INSERT INTO local_profiles VALUES(?1,?2,?3,'eligible',?4,2,1,3,'r',1,2)",
                     [&key, &context, objective, evidence]).unwrap();
        conn.execute("INSERT OR REPLACE INTO local_profile_incumbents VALUES(?1,?2)",
                     [&context, &key]).unwrap();
        conn.execute("INSERT INTO local_profile_history(context,current) VALUES(?1,?2)",
                     [&context, &key]).unwrap();
    }

    #[test]
    fn bundled_sqlite_includes_reviewed_security_fixes() {
        assert!(rusqlite::version_number() >= 3_054_001);
    }

    #[test]
    fn distinguishes_missing_extension_and_empty_index() {
        let conn = schema();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::NotInitialized);
        profiles(&conn);
        assert_eq!(inspect_snapshot(&conn).unwrap().state(), "empty");
    }

    #[test]
    fn counts_only_structurally_consistent_pointers() {
        let conn = schema();
        profiles(&conn);
        add_profile(&conn, &"a".repeat(64), "gen");
        add_profile(&conn, &"b".repeat(64), "gen");
        assert_eq!(inspect_snapshot(&conn).unwrap(),
            Inventory::Stored { generation: 1, prefill: 0, combined: 0 });
        conn.execute("UPDATE local_profiles SET state='quarantined' WHERE evidence=?1", ["b".repeat(64)]).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
        conn.execute("UPDATE local_profile_incumbents SET profile=(SELECT current FROM local_profile_history WHERE id=1)", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
        conn.execute("INSERT INTO local_profile_history(context,current) SELECT context,profile FROM local_profile_incumbents", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap().state(), "stored_unverified");
    }

    #[test]
    fn broken_index_cannot_look_empty_or_consistent() {
        for change in [
            "DELETE FROM local_profile_incumbents",
            "DELETE FROM local_profile_history",
            "DELETE FROM local_profile_history; DELETE FROM local_profile_incumbents",
            "UPDATE local_profiles SET evidence=lower(hex(zeroblob(32)))",
            "UPDATE local_profiles SET lower=0",
            "UPDATE local_profiles SET upper=1",
            "UPDATE local_profiles SET score=4",
            "UPDATE local_profiles SET upper=1e999",
        ] {
            let conn = schema();
            profiles(&conn);
            add_profile(&conn, &"a".repeat(64), "combined");
            conn.execute_batch(change).unwrap();
            assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable, "{change}");
        }
    }

    #[test]
    fn only_quarantine_can_clear_the_last_incumbent_pointer() {
        let conn = schema();
        profiles(&conn);
        add_profile(&conn, &"a".repeat(64), "gen");
        conn.execute_batch("DELETE FROM local_profile_incumbents;
                            UPDATE local_profile_history SET current=NULL;").unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
        conn.execute("UPDATE local_profile_history SET reason='quarantine'", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap().state(), "empty");
    }

    #[test]
    fn both_sources_must_still_belong_to_the_completed_run() {
        for change in [
            "UPDATE runs SET status='interrupted'",
            "DELETE FROM experiments WHERE id=2",
            "UPDATE experiments SET id=0 WHERE id=1; UPDATE local_profiles SET experiment_id=0",
            "UPDATE experiments SET id=-1 WHERE id=2; UPDATE local_profiles SET reference_id=-1",
            "ALTER TABLE local_profiles RENAME COLUMN reference_id TO old_id;
             ALTER TABLE local_profiles ADD COLUMN reference_id TEXT;
             UPDATE local_profiles SET reference_id=old_id",
            "UPDATE experiments SET status='unsafe' WHERE id=1",
            "UPDATE experiments SET run_id='other' WHERE id=2",
            "UPDATE experiments SET phase='screen' WHERE id=1",
            "UPDATE experiments SET signature='other' WHERE id=2",
        ] {
            let conn = schema();
            profiles(&conn);
            add_profile(&conn, &"a".repeat(64), "prefill");
            conn.execute_batch(change).unwrap();
            assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable, "{change}");
        }
    }

    #[test]
    fn fails_closed_on_unknown_schema_and_objective() {
        let conn = schema();
        profiles(&conn);
        conn.execute("UPDATE local_profile_schema SET version=2", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::UnsupportedSchema);
        conn.execute("UPDATE local_profile_schema SET version=1", []).unwrap();
        add_profile(&conn, &"a".repeat(64), "unknown");
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
    }

    #[test]
    fn missing_path_is_not_created() {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "autoference-nonexistent-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        assert_eq!(inspect(&path), Inventory::Missing);
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn engine_readers_refuse_links_and_see_live_wal() {
        use autoference_core::historical_learning::Execution;
        use std::{fs, os::unix::fs::{DirBuilderExt, symlink}, path::PathBuf};
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "autoference-reader-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let fixture = Fixture(dir);
        let db = fixture.0.join("engine.db");
        let learning = |path: &Path| historical_learning::analyze_latest_completed(path, Execution::Cpu).state;
        assert_eq!(learning(&db), "missing");
        let writer = Connection::open(&db).unwrap();
        writer.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
            PRAGMA user_version=1;
            CREATE TABLE runs(id, signature, metadata, status, ended);
            CREATE TABLE experiments(id);").unwrap();
        assert_eq!(inspect(&db), Inventory::NotInitialized);
        assert_eq!(learning(&db), "learning_no_session");
        drop(writer);

        let alias = fixture.0.join("alias.db");
        symlink(&db, &alias).unwrap();
        assert_eq!(inspect(&alias), Inventory::Unavailable);
        assert_eq!(learning(&alias), "unavailable");
        fs::remove_file(&alias).unwrap();
        symlink(&fixture.0, &alias).unwrap();
        assert_eq!(inspect(&alias.join("engine.db")), Inventory::Unavailable);
        assert_eq!(inspect(&alias.join("absent.db")), Inventory::Unavailable);
        assert_eq!(learning(&alias.join("absent.db")), "unavailable");
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&db, &alias).unwrap();
        assert_eq!(inspect(&db), Inventory::Unavailable);
        fs::remove_file(&alias).unwrap();
        for suffix in ["-wal", "-shm", "-journal"] {
            let helper = fixture.0.join(format!("engine.db{suffix}"));
            let target = fixture.0.join("absent");
            symlink(&target, &helper).unwrap();
            assert_eq!(inspect(&db), Inventory::Unavailable);
            assert_eq!(learning(&db), "unavailable");
            assert!(!target.exists());
            fs::remove_file(&helper).unwrap();
            fs::write(&target, b"fixture").unwrap();
            fs::hard_link(&target, &helper).unwrap();
            assert_eq!(inspect(&db), Inventory::Unavailable);
            assert_eq!(fs::read(&target).unwrap(), b"fixture");
            fs::remove_file(helper).unwrap();
            fs::remove_file(target).unwrap();
        }
        assert_eq!(inspect(&db), Inventory::NotInitialized);
    }

    /// The existing Python store creates this disposable test-only fixture.
    #[test]
    #[ignore = "requires engine-generated contract fixture"]
    fn reads_engine_contract_without_mutation() {
        let path = std::path::PathBuf::from(std::env::var_os("AUTOFERENCE_CONTRACT_DB").unwrap());
        let before = std::fs::read(&path).unwrap();
        assert_eq!(inspect(&path), Inventory::Stored { generation: 1, prefill: 0, combined: 0 });
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

/// Local owned-workload recovery intent; no execution or cleanup authority.
pub mod runtime_journal;

/// ADR-009 runtime trust decisions; no path or execution authority.
pub mod reference_limit;
pub mod runtime_trust;
/// The limits of a run without a processor temperature: Windows only.
#[cfg(any(windows, test))]
pub mod run_limits;
#[cfg(any(target_os = "linux", windows))]
mod reference_serve;
#[cfg(any(target_os = "linux", windows))]
pub mod reference_run;
pub mod reference_compare;
pub mod chosen_settings;
#[cfg(any(target_os = "linux", windows))]
pub mod last_choice;
