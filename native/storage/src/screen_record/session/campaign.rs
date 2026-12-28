//! Native campaign membership in the caller's engine transaction.
use super::*;
use autoference_core::{historical_learning::{parse_record, MAX_ROWS},
    research_selection::fidelity::measurement_identity};

fn schema(tx: &Connection) -> Result<(), StoreError> {
    check_table(tx, "research_campaigns",
        "CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL)")?;
    check_table(tx, "campaign_sessions",
        "CREATE TABLE campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL)")
}

pub(super) fn valid_origin(meta: &Value) -> bool {
    let Some(run) = meta["session_id"].as_str() else { return false; };
    let Some(sources) = meta["resume_sources"].as_array() else { return false; };
    let parent = match (meta["campaign_source_kind"].as_str(), sources.as_slice()) {
        (Some("fresh"), []) if meta["mode"] == "adaptive"
            && meta["same_protocol_resume_enabled"] == false => run,
        (Some("resume_run"), [source]) if meta["mode"] == "resume"
            && meta["same_protocol_resume_enabled"] == true => {
            let Some(id) = source["run_id"].as_str() else { return false; };
            let Some(ids) = source["experiment_ids"].as_array() else { return false; };
            let mut seen = std::collections::BTreeSet::new();
            if id == run || id.is_empty() || source["signature"].as_str().is_none()
                || source["measurement_identity"] != meta["measurement_identity"]
                || ids.is_empty() || ids.len() > MAX_ROWS
                || !ids.iter().all(|v| v.as_i64().is_some_and(|n| n > 0 && seen.insert(n)))
            { return false; }
            id
        }
        _ => return false,
    };
    meta["campaign_id"] == format!("campaign-{parent}")
        && meta["campaign_storage_signature"] == meta["measurement_identity"]["signature"]
}

fn origin(meta: &Value) -> Value {
    let run = if meta["campaign_source_kind"] == "resume_run" {
        &meta["resume_sources"][0]["run_id"]
    } else { &meta["session_id"] };
    json!({"origin_session_id":run,"source_kind":"fresh"})
}

// A resumed run cannot become another session's origin.
fn check_parent(tx: &Connection, meta: &Value) -> Result<String, StoreError> {
    let source = &meta["resume_sources"][0];
    let text: String = tx.query_row(
        "SELECT metadata FROM main.runs WHERE id=?1 AND signature=?2
         AND status='completed' AND ended IS NOT NULL AND length(CAST(metadata AS BLOB))<=?3",
        params![source["run_id"].as_str(), source["signature"].as_str(), MAX_FIELD as i64],
        |r| r.get(0))?;
    let prior = parse_record(&text).ok_or(StoreError::InvalidRecord)?;
    if prior["native_screen_version"] != 1 || prior["campaign_source_kind"] != "fresh"
        || prior["session_id"] != source["run_id"] || prior["signature"] != source["signature"]
        || !valid_origin(&prior) || prior["campaign_id"] != meta["campaign_id"]
        || prior["measurement_identity"] != meta["measurement_identity"]
        || measurement_identity(&prior, false).as_ref() != Some(&prior["measurement_identity"])
        || measurement_identity(meta, false).as_ref() != Some(&meta["measurement_identity"])
    { return Err(StoreError::InvalidRecord); }
    membership(tx, &prior)?;
    Ok(text)
}

/// A fresh campaign cannot replace or silently join an existing one.
pub(super) fn insert(tx: &Connection, meta: &Value, started: f64) -> Result<(), StoreError> {
    schema(tx)?;
    let run = meta["session_id"].as_str().ok_or(StoreError::InvalidRecord)?;
    let campaign = meta["campaign_id"].as_str().ok_or(StoreError::InvalidRecord)?;
    let measurement = meta["campaign_storage_signature"].as_str().ok_or(StoreError::InvalidRecord)?;
    let signature = meta["signature"].as_str().ok_or(StoreError::InvalidRecord)?;
    if !valid_origin(meta) { return Err(StoreError::InvalidRecord); }
    if meta["campaign_source_kind"] == "fresh" {
        tx.execute("INSERT INTO main.research_campaigns VALUES(?1,?2,?3,?4)",
            params![campaign, measurement, started, origin(meta).to_string()])?;
    } else {
        check_parent(tx, meta)?;
    }
    tx.execute("INSERT INTO main.runs VALUES(?1,?2,?3,NULL,'running',?4)",
        params![run, signature, started, meta.to_string()])?;
    tx.execute("INSERT INTO main.campaign_sessions VALUES(?1,?2,?3)",
        params![run, campaign, meta["campaign_source_kind"].as_str()])?;
    Ok(())
}

pub(super) fn check(tx: &Connection, meta: &Value) -> Result<(), StoreError> {
    schema(tx)?;
    if !valid_origin(meta) { return Err(StoreError::InvalidRecord); }
    if meta["campaign_source_kind"] == "resume_run" {
        let prior = check_parent(tx, meta)?;
        continuation::check_screens(tx, meta, &prior)?;
    }
    membership(tx, meta)
}

fn membership(tx: &Connection, meta: &Value) -> Result<(), StoreError> {
    let stored: String = tx.query_row(
        "SELECT c.metadata FROM main.campaign_sessions s
         JOIN main.research_campaigns c ON c.id=s.campaign_id
         WHERE s.run_id=?1 AND s.campaign_id=?2 AND s.source_kind=?5
           AND c.measurement_signature=?3 AND length(CAST(c.metadata AS BLOB))<=?4",
        params![meta["session_id"].as_str(), meta["campaign_id"].as_str(),
            meta["campaign_storage_signature"].as_str(), MAX_FIELD as i64, meta["campaign_source_kind"].as_str()],
        |r| r.get(0))?;
    if parse_record(&stored) != Some(origin(meta)) {
        return Err(StoreError::InvalidRecord);
    }
    Ok(())
}
