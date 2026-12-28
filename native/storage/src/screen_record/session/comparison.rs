//! Descriptive ranges only. No incumbent update or profile activation.
use super::*;
use autoference_core::research_selection::fidelity::{observed_rate_range, ObservedRateRange};

#[derive(Debug, PartialEq)]
pub struct Comparison {
    pub baseline: ObservedRateRange,
    pub candidate: ObservedRateRange,
}

impl Session<'_> {
    /// Compare two distinct finals from this session against the baseline fixed
    /// in the initial manifest. Neither an external row nor a screen can qualify.
    pub fn compare(&mut self, observed: &CpuArtifacts<'_>, config: &Value)
        -> Result<Comparison, StoreError>
    {
        let ledger = self.budget.as_ref().ok_or(StoreError::InvalidRecord)?;
        let (baseline_key, candidate_key) = ledger.comparison_keys(observed, config)
            .map_err(|_| StoreError::InvalidRecord)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if data_version(&tx)? != self.version { return Err(StoreError::InvalidRecord); }
        check_run(&tx, &self.meta)?;
        campaign::check(&tx, &self.meta)?;
        // The live ledger has acknowledged both finals. Roll back on any read failure.
        confirm_previous(&tx, &self.meta)?;
        let baseline = final_row(&tx, &self.meta, &baseline_key)?;
        let candidate = final_row(&tx, &self.meta, &candidate_key)?;
        let range = |row| observed_rate_range(row, &baseline, &self.scope.objective)
            .ok_or(StoreError::InvalidRecord);
        let result = Comparison { baseline: range(&baseline)?, candidate: range(&candidate)? };
        tx.commit()?;
        Ok(result)
    }
}

fn final_row(db: &Connection, meta: &Value, key: &str) -> Result<Value, StoreError> {
    let mut statement = db.prepare("SELECT data FROM main.experiments
        WHERE run_id=?1 AND signature=?2 AND phase='final' AND category='final_validation'
          AND config_key=?3 AND config=?3 AND id>0 AND ended IS NOT NULL AND status='ok'
          AND length(CAST(data AS BLOB))<=?4 LIMIT 2")?;
    let mut rows = statement.query(params![meta["session_id"].as_str(), meta["signature"].as_str(),
        key, MAX_FIELD as i64])?;
    let text: String = rows.next()?.ok_or(StoreError::InvalidRecord)?.get(0)?;
    let data: Value = serde_json::from_str(&text).map_err(|_| StoreError::InvalidRecord)?;
    if rows.next()?.is_some() || data["source"] != "autoference" || data["synthetic"] != false
        || data["physical_execution_started"] != true
    { return Err(StoreError::InvalidRecord); }
    Ok(json!({"phase":"final","status":"ok","config":data["config"],"key":key,"data":data}))
}
