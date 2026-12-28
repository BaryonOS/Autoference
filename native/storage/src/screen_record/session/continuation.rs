//! Admission and provenance for an explicitly selected direct CPU run.
use super::*;
use crate::historical_learning::selected::read_snapshot;

// A returned row limit cannot bound the number of unrelated rows scanned.
// The guard outlives the transaction and removes the callback on unwind too.
pub(super) fn admit<T>(db: &mut Connection, cancel: Option<&Arc<AtomicBool>>, deadline: Instant,
    run: impl FnOnce(&mut Connection) -> Result<T, SessionError>) -> Result<T, SessionError>
{
    let Some(cancel) = cancel.cloned() else { return run(db); };
    struct Remove<'a>(&'a mut Connection);
    impl Drop for Remove<'_> {
        fn drop(&mut self) {
            let _ = self.0.progress_handler(0, None::<fn() -> bool>);
        }
    }
    db.progress_handler(1000, Some(move || cancel.load(Ordering::Acquire) || Instant::now() >= deadline))?;
    let guard = Remove(db);
    run(guard.0)
}

pub(super) fn load(tx: &rusqlite::Transaction<'_>, run: &str, meta: &mut Value,
    observed: &CpuArtifacts<'_>, deadline: Instant, cancel: &AtomicBool)
    -> Result<Vec<Value>, StoreError>
{
    // The historical reader normally uses a new read-only connection.
    // Its unqualified reads must see the writer's main tables here too.
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM temp.sqlite_schema)", [], |r| r.get::<_, bool>(0))? {
        return Err(StoreError::InvalidRecord);
    }
    let report = read_snapshot(tx, run, &meta.to_string(), observed, deadline, cancel)
        .map_err(|_| StoreError::InvalidRecord)?;
    let attempts = report.direct_attempts.ok_or(StoreError::InvalidRecord)?;
    // A native direct run must account for every terminal CPU attempt and
    // every positive screen. A partial report cannot seed a new session.
    let (total, ended, screens): (i64, i64, i64) = tx.query_row(
        "SELECT count(*), count(ended), count(*) FILTER (WHERE phase='screen' AND status='ok')
         FROM main.experiments WHERE run_id=?1", [run],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    if total != ended || total != attempts.len() as i64 || screens == 0 || screens != report.source_runs.len() as i64 {
        return Err(StoreError::InvalidRecord);
    }
    let (signature, text): (String, String) = tx.query_row(
        "SELECT signature, metadata FROM main.runs WHERE id=?1 AND ended IS NOT NULL
         AND length(CAST(metadata AS BLOB))<=?2 AND length(CAST(signature AS BLOB))=64",
        params![run, MAX_FIELD as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let prior = autoference_core::historical_learning::parse_record(&text)
        .ok_or(StoreError::InvalidRecord)?;
    if prior["objective"] != meta["objective"] || prior["protocol"] != meta["protocol"] {
        return Err(StoreError::InvalidRecord);
    }
    // Only positive linked screens are observations. Other attempts still
    // exclude a cell. A declared reference remains eligible for fresh measurement.
    let ids: Vec<_> = report.source_runs.keys().copied().collect();
    meta["mode"] = json!("resume");
    meta["campaign_id"] = json!(format!("campaign-{run}"));
    meta["campaign_source_kind"] = json!("resume_run");
    meta["same_protocol_resume_enabled"] = json!(true);
    meta["resume_sources"] = json!([{
        "run_id":run, "signature":signature, "version":prior["version"],
        "measurement_identity":prior["measurement_identity"], "experiment_ids":ids,
        "timing_eligible":false, "timing_eligible_experiment_ids":[],
        "source_scope":"directly authorized run"
    }]);
    Ok(attempts.into_iter().map(|a| a.effective_configuration)
        .filter(|config| config != &meta["baseline"]).collect())
}

/// Recovery has no live session snapshot. Recheck the recorded IDs against
/// the original positive screens without authorizing any new measurement.
pub(super) fn check_screens(db: &Connection, meta: &Value, prior: &str) -> Result<(), StoreError> {
    use crate::historical_learning::selected::{read_row, ROW_FIELDS};
    use autoference_core::historical_learning::compatible::{cpu_screen_cell, Evidence, Source};
    let source = &meta["resume_sources"][0];
    let run_id = source["run_id"].as_str().ok_or(StoreError::InvalidRecord)?;
    let signature = source["signature"].as_str().ok_or(StoreError::InvalidRecord)?;
    let ids = source["experiment_ids"].as_array().ok_or(StoreError::InvalidRecord)?;
    let current = meta.to_string();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bytes = prior.len() + current.len();
    let mut stmt = db.prepare(&format!("SELECT {ROW_FIELDS} FROM main.experiments
        WHERE run_id=?1 AND phase='screen' AND status='ok' AND ended IS NOT NULL ORDER BY id LIMIT ?3"))?;
    let mut rows = stmt.query(params![run_id, MAX_FIELD as i64, ids.len() as i64 + 1])?;
    for expected in ids {
        let (id, row) = read_row(rows.next()?.ok_or(StoreError::InvalidRecord)?, &mut bytes)
            .map_err(|_| StoreError::InvalidRecord)?;
        if expected.as_u64() != Some(id) { return Err(StoreError::InvalidRecord); }
        cpu_screen_cell(Some(run_id), &current,
            Source {run_id, status:"completed", signature, metadata:prior},
            Evidence {run_id, experiment_id:id, row:&row}, "combined", deadline)
            .map_err(|_| StoreError::InvalidRecord)?;
    }
    if rows.next()?.is_some() { return Err(StoreError::InvalidRecord); }
    Ok(())
}
