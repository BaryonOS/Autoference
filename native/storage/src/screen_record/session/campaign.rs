//! Fresh campaign membership in the caller's engine transaction.
use super::*;

fn schema(tx: &Connection) -> Result<(), StoreError> {
    check_table(tx, "research_campaigns",
        "CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL)")?;
    check_table(tx, "campaign_sessions",
        "CREATE TABLE campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL)")
}

fn origin(meta: &Value) -> Value {
    json!({"origin_session_id":meta["session_id"],"source_kind":"fresh"})
}

/// A fresh campaign cannot replace or silently join an existing one.
pub(super) fn insert(tx: &Connection, meta: &Value, started: f64) -> Result<(), StoreError> {
    schema(tx)?;
    let run = meta["session_id"].as_str().ok_or(StoreError::InvalidRecord)?;
    let campaign = meta["campaign_id"].as_str().ok_or(StoreError::InvalidRecord)?;
    let measurement = meta["campaign_storage_signature"].as_str().ok_or(StoreError::InvalidRecord)?;
    let signature = meta["signature"].as_str().ok_or(StoreError::InvalidRecord)?;
    tx.execute("INSERT INTO main.research_campaigns VALUES(?1,?2,?3,?4)",
        params![campaign, measurement, started, origin(meta).to_string()])?;
    tx.execute("INSERT INTO main.runs VALUES(?1,?2,?3,NULL,'running',?4)",
        params![run, signature, started, meta.to_string()])?;
    tx.execute("INSERT INTO main.campaign_sessions VALUES(?1,?2,'fresh')", params![run, campaign])?;
    Ok(())
}

pub(super) fn check(tx: &Connection, meta: &Value) -> Result<(), StoreError> {
    schema(tx)?;
    let stored: String = tx.query_row(
        "SELECT c.metadata FROM main.campaign_sessions s
         JOIN main.research_campaigns c ON c.id=s.campaign_id
         WHERE s.run_id=?1 AND s.campaign_id=?2 AND s.source_kind='fresh'
           AND c.measurement_signature=?3 AND length(CAST(c.metadata AS BLOB))<=?4",
        params![meta["session_id"].as_str(), meta["campaign_id"].as_str(),
            meta["campaign_storage_signature"].as_str(), MAX_FIELD as i64], |r| r.get(0))?;
    if serde_json::from_str::<Value>(&stored).ok() != Some(origin(meta)) {
        return Err(StoreError::InvalidRecord);
    }
    Ok(())
}
