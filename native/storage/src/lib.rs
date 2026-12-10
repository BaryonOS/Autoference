//! Read-only native access to the existing engine-owned SQLite profile index.
//! Stored incumbents are not evidence of present compatibility or activation.
#![forbid(unsafe_code)]

pub mod collective_cache;
pub mod collective_outbox;
pub mod preferences;
pub mod model_journal;
pub mod participation;

use rusqlite::{Connection, OpenFlags};
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};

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

/// No database creation, migration, recovery, mutation or raw record export.
/// A successful inventory is only a snapshot of stored incumbent pointers.
pub fn inspect(path: &Path) -> Inventory {
    match path.metadata() {
        Ok(meta) if meta.is_file() => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Inventory::Missing,
        _ => return Inventory::Unavailable,
    }
    let result = (|| {
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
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
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name IN
        ('local_profile_schema','local_profiles','local_profile_incumbents','local_profile_history')",
        [], |row| row.get(0),
    )?;
    if tables == 0 {
        return Ok(Inventory::NotInitialized);
    }
    if tables != 4 {
        return Ok(Inventory::Unavailable);
    }
    let schema: (i64, Option<i64>, Option<i64>) = conn.query_row(
        "SELECT COUNT(*), MIN(version), MAX(version) FROM local_profile_schema",
        [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if schema != (1, Some(1), Some(1)) {
        return Ok(Inventory::UnsupportedSchema);
    }
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM local_profile_incumbents", [], |r| r.get(0),
    )?;
    let Ok(total) = u64::try_from(total) else { return Ok(Inventory::Unavailable); };
    let mut statement = conn.prepare(
        "SELECT p.objective, COUNT(*) FROM local_profile_incumbents i
         JOIN local_profiles p ON p.profile=i.profile AND p.context=i.context
         WHERE p.state='eligible' GROUP BY p.objective",
    )?;
    let mut rows = statement.query([])?;
    let (mut generation, mut prefill, mut combined) = (0u64, 0u64, 0u64);
    while let Some(row) = rows.next()? {
        let objective: String = row.get(0)?;
        let count: i64 = row.get(1)?;
        let Ok(count) = u64::try_from(count) else { return Ok(Inventory::Unavailable); };
        match objective.as_str() {
            "gen" => generation = count,
            "prefill" => prefill = count,
            "combined" => combined = count,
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
    fn schema() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA user_version=1;
             CREATE TABLE runs(id TEXT PRIMARY KEY);
             CREATE TABLE experiments(id INTEGER PRIMARY KEY);",
        ).unwrap();
        conn
    }

    fn profiles(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE local_profile_schema(version INTEGER PRIMARY KEY);
             INSERT INTO local_profile_schema VALUES(1);
             CREATE TABLE local_profiles(profile TEXT PRIMARY KEY, context TEXT,
                 objective TEXT, state TEXT);
             CREATE TABLE local_profile_incumbents(context TEXT PRIMARY KEY, profile TEXT);
             CREATE TABLE local_profile_history(id INTEGER PRIMARY KEY);",
        ).unwrap();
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
        conn.execute_batch(
            "INSERT INTO local_profiles VALUES('old','c','gen','eligible');
             INSERT INTO local_profiles VALUES('best','c','gen','eligible');
             INSERT INTO local_profile_incumbents VALUES('c','best');",
        ).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(),
            Inventory::Stored { generation: 1, prefill: 0, combined: 0 });
        conn.execute("UPDATE local_profiles SET state='quarantined' WHERE profile='best'", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
        conn.execute("UPDATE local_profile_incumbents SET profile='old'", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap().state(), "stored_unverified");
    }

    #[test]
    fn fails_closed_on_unknown_schema_and_objective() {
        let conn = schema();
        profiles(&conn);
        conn.execute("UPDATE local_profile_schema SET version=2", []).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::UnsupportedSchema);
        conn.execute("UPDATE local_profile_schema SET version=1", []).unwrap();
        conn.execute_batch(
            "INSERT INTO local_profiles VALUES('p','c','unknown','eligible');
             INSERT INTO local_profile_incumbents VALUES('c','p');",
        ).unwrap();
        assert_eq!(inspect_snapshot(&conn).unwrap(), Inventory::Unavailable);
    }

    #[test]
    fn missing_path_is_not_created() {
        let path = std::env::temp_dir().join(format!(
            "autoference-nonexistent-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        assert_eq!(inspect(&path), Inventory::Missing);
        assert!(!path.exists());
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
