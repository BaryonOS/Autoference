//! Local application preferences, not a second scientific database.
//! All values are explicit finite choices; no free text or research transmission.
use autoference_core::requirements::Requirements;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Load {
    Missing,
    Loaded(Requirements),
    Unavailable,
}

fn version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

// Keep the exact v1 declaration originally written by onboarding.
const SCHEMA: &str = "CREATE TABLE needs(singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                    task TEXT NOT NULL, language TEXT NOT NULL, priority TEXT NOT NULL,
                    modality TEXT NOT NULL, storage TEXT NOT NULL, responsiveness TEXT NOT NULL)";

fn expected_schema(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT COUNT(*)=1 AND COUNT(*) FILTER (WHERE type='table' AND name='needs' AND sql=?1)=1
         FROM sqlite_schema", [SCHEMA], |row| row.get(0))
}

pub fn load(path: &Path) -> Load {
    let mut conn = match super::open_read_only(path) {
        Ok(Some(conn)) => conn,
        Ok(None) => return Load::Missing,
        Err(()) => return Load::Unavailable,
    };
    let result = (|| {
        let tx = conn.transaction()?;
        if version(&tx)? != 1 || !expected_schema(&tx)? { return Ok(Load::Unavailable); }
        let row: Option<[String; 6]> = tx.query_row(
            "SELECT task, language, priority, modality, storage, responsiveness FROM needs WHERE singleton=1",
            [], |r| Ok([r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?]),
        ).optional()?;
        tx.commit()?;
        Ok::<Load, rusqlite::Error>(match row {
            None => Load::Missing,
            Some(fields) => Requirements::parse(fields.each_ref().map(String::as_str))
                .map(Load::Loaded).unwrap_or(Load::Unavailable),
        })
    })();
    result.unwrap_or(Load::Unavailable)
}

pub fn save(path: &Path, needs: &Requirements) -> Result<(), ()> {
    if !super::checked_database(path)? {
        let mut dir = std::fs::DirBuilder::new();
        let mut file = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            dir.mode(0o700);
            file.mode(0o600);
        }
        dir.recursive(true).create(path.parent().ok_or(())?).map_err(|_| ())?;
        if super::checked_database(path)? { return Err(()); }
        file.write(true).create_new(true).open(path).map_err(|_| ())?;
    }
    let result = (|| {
        let mut conn = Connection::open_with_flags(path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        match version(&tx)? {
            0 => {
                let objects: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
                if objects != 0 { return Err(rusqlite::Error::InvalidQuery); }
                tx.execute_batch(SCHEMA)?;
                tx.pragma_update(None, "user_version", 1)?;
            }
            1 if expected_schema(&tx)? => (),
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        let [task, language, priority, modality, storage, responsiveness] = needs.fields();
        tx.execute("INSERT INTO needs VALUES(1,?1,?2,?3,?4,?5,?6)
            ON CONFLICT(singleton) DO UPDATE SET task=excluded.task, language=excluded.language,
            priority=excluded.priority, modality=excluded.modality, storage=excluded.storage,
            responsiveness=excluded.responsiveness",
            params![task,language,priority,modality,storage,responsiveness])?;
        tx.commit()
    })();
    result.map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "essential-prefs-{}-{}-{}", std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[cfg(unix)]
    #[test]
    fn preferences_never_follow_links_or_initialize_over_orphan_helpers() {
        use std::{fs, os::unix::fs::symlink};
        let dir = Fixture::new();
        let path = dir.0.join("prefs");
        let original = Requirements::parse(["general","en","speed","text","5","high"]).unwrap();
        let changed = Requirements::parse(["coding","nl","quality","vision","30","balanced"]).unwrap();
        save(&path,&original).unwrap();
        let before = fs::read(&path).unwrap();
        let alias = dir.0.join("alias");
        symlink(&path, &alias).unwrap();
        assert!(save(&alias,&changed).is_err());
        assert_eq!(load(&alias),Load::Unavailable);
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&path,&alias).unwrap();
        assert!(save(&path,&changed).is_err());
        fs::remove_file(&alias).unwrap();
        symlink(&dir.0,&alias).unwrap();
        assert!(save(&alias.join("new/prefs"),&changed).is_err());
        assert!(!dir.0.join("new").exists());
        let helper = dir.0.join("prefs-shm");
        symlink(&path,&helper).unwrap();
        assert!(save(&path,&changed).is_err());
        assert_eq!(fs::read(&path).unwrap(),before);
        fs::remove_file(&helper).unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&helper,b"fixture").unwrap();
        assert!(save(&path,&changed).is_err());
        assert!(!path.exists());
        assert_eq!(fs::read(&helper).unwrap(),b"fixture");
    }

    #[test]
    fn extra_schema_objects_block_both_read_and_update() {
        let dir = Fixture::new();
        let path = dir.0.join("preferences.sqlite3");
        let a = Requirements::parse(["general","en","speed","text","5","high"]).unwrap();
        save(&path,&a).unwrap();
        Connection::open(&path).unwrap().execute_batch("CREATE TABLE unrelated(value)").unwrap();
        let before = std::fs::read(&path).unwrap();
        assert_eq!(load(&path),Load::Unavailable);
        assert!(save(&path,&a).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),before);
    }

    #[test]
    fn preferences_persist_only_after_explicit_save_and_refuse_unknown_schema() {
        let dir = Fixture::new();
        let path = dir.0.join("config").join("preferences.sqlite3");
        assert_eq!(load(&path),Load::Missing);
        assert!(!path.parent().unwrap().exists());
        let a = Requirements::parse(["general","en","speed","text","5","high"]).unwrap();
        let b = Requirements::parse(["coding","nl","quality","vision","30","balanced"]).unwrap();
        save(&path,&a).unwrap();
        #[cfg(unix)]
        for entry in [&*path, path.parent().unwrap()] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(entry.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        assert_eq!(load(&path),Load::Loaded(a));
        save(&path,&b).unwrap();
        assert_eq!(load(&path),Load::Loaded(b.clone()));
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA user_version=2").unwrap();
        }
        assert_eq!(load(&path),Load::Unavailable);
        assert!(save(&path,&b).is_err());
    }
}
