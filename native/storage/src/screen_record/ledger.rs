//! Dedicated CPU ledger in the application's authorized private state folder.
use super::*;
use std::{os::unix::fs::MetadataExt, path::Path};

#[cfg(test)]
mod tests;

/// Open the native ledger or initialize a newly created file. An existing
/// database, including one left empty by a crash, is never initialized here.
pub fn open_cpu_ledger(state: &Path) -> Result<Connection, StoreError> {
    let folder = autoference_core::runtime::trust::private_folder(state)
        .map_err(|_| StoreError::Unavailable)?;
    let owner = folder.metadata().map_err(|_| StoreError::Unavailable)?.uid();
    const NAME: &str = "cold-cpu.sqlite3";
    let path = state.join(NAME);
    let new = !crate::checked_database(&path).map_err(|_| StoreError::Unavailable)?;
    if new {
        // create_new grants initialization to exactly one opener. A racing
        // loser must retry the open, never initialize an existing empty file.
        crate::create_private(&path).map_err(|_| StoreError::Unavailable)?;
    }
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let file = state.join(format!("{NAME}{suffix}"));
        let meta = crate::ordinary_file(&file).map_err(|_| StoreError::Unavailable)?;
        if meta.as_ref().is_some_and(|m| m.uid() != owner || m.mode() & 0o077 != 0 || m.nlink() != 1)
            || (suffix.is_empty() && meta.is_none()) {
            return Err(StoreError::Unavailable);
        }
    }
    let mut db = crate::open_private(&path)?;
    db.execute_batch("PRAGMA foreign_keys=ON;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if new {
        for (_, sql) in ENGINE_TABLES.into_iter().chain(CAMPAIGN_TABLES) {
            tx.execute(sql, [])?;
        }
        tx.execute_batch("CREATE INDEX exp_signature ON experiments(signature,status,phase,config_key);
            CREATE INDEX exp_run_status ON experiments(run_id,status,id);
            CREATE INDEX campaign_members ON campaign_sessions(campaign_id,run_id);
            PRAGMA user_version=1;")?;
    }
    check_schema(&tx)?;
    for (name, expected) in CAMPAIGN_TABLES {
        check_table(&tx, name, expected)?;
    }
    tx.commit()?;
    Ok(db)
}
