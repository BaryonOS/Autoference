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

pub fn load(path: &Path) -> Load {
    match path.metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Load::Missing,
        Ok(meta) if meta.is_file() => (),
        _ => return Load::Unavailable,
    }
    let result = (|| {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
        if version(&conn)? != 1 { return Ok(Load::Unavailable); }
        let row: Option<[String; 6]> = conn.query_row(
            "SELECT task, language, priority, modality, storage, responsiveness FROM needs WHERE singleton=1",
            [], |r| Ok([r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?]),
        ).optional()?;
        Ok::<Load, rusqlite::Error>(match row {
            None => Load::Missing,
            Some(fields) => Requirements::parse(fields.each_ref().map(String::as_str))
                .map(Load::Loaded).unwrap_or(Load::Unavailable),
        })
    })();
    result.unwrap_or(Load::Unavailable)
}

pub fn save(path: &Path, needs: &Requirements) -> Result<(), ()> {
    if path.exists() && !path.is_file() { return Err(()); }
    std::fs::create_dir_all(path.parent().ok_or(())?).map_err(|_| ())?;
    let result = (|| {
        let mut conn = Connection::open_with_flags(path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        match version(&tx)? {
            0 => {
                let tables: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'", [], |r| r.get(0))?;
                if tables != 0 { return Err(rusqlite::Error::InvalidQuery); }
                tx.execute_batch("CREATE TABLE needs(singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                    task TEXT NOT NULL, language TEXT NOT NULL, priority TEXT NOT NULL,
                    modality TEXT NOT NULL, storage TEXT NOT NULL, responsiveness TEXT NOT NULL);
                    PRAGMA user_version=1;")?;
            }
            1 => (),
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
    #[test]
    fn preferences_persist_only_after_explicit_save_and_refuse_unknown_schema() {
        let dir = std::env::temp_dir().join(format!("essential-prefs-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let path = dir.join("preferences.sqlite3");
        assert_eq!(load(&path),Load::Missing);
        assert!(!path.exists());
        let a = Requirements::parse(["general","en","speed","text","5","high"]).unwrap();
        let b = Requirements::parse(["coding","nl","quality","vision","30","balanced"]).unwrap();
        save(&path,&a).unwrap();
        assert_eq!(load(&path),Load::Loaded(a));
        save(&path,&b).unwrap();
        assert_eq!(load(&path),Load::Loaded(b.clone()));
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA user_version=2").unwrap();
        }
        assert_eq!(load(&path),Load::Unavailable);
        assert!(save(&path,&b).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
