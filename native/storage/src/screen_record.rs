//! Engine-side transitions on a dedicated v1 connection. No discovery or migration.
#[cfg(target_os = "linux")]
mod ledger;
#[cfg(target_os = "linux")]
pub use ledger::open_cpu_ledger;
pub mod session;
use autoference_core::{research_selection::fidelity::{
    final_validation_pass, guard_valid, quality_complete, valid_screen_observation, ColdSample, FidelityBudget, Outcome, RequestFailure, Reservation,
}, v6_workload::Request};
use std::{sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};
use crate::workload_measurement::StoreError;
use autoference_core::{canonical_json, historical_learning::MAX_FIELD};
use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

struct ScreenRecord<'a> {
    id: i64,
    version: i64,
    meta: &'a Value,
    phase: &'static str,
    category: &'a str,
    key: String,
    started: f64,
}

fn now() -> Result<f64, StoreError> {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64())
        .map_err(|_| StoreError::Unavailable)
}

fn check_table(tx: &Connection, name: &str, expected: &str) -> Result<(), StoreError> {
    let sql: String = tx.query_row("SELECT sql FROM main.sqlite_schema WHERE type='table' AND name=?",
        [name], |r| r.get(0)).map_err(|_| StoreError::WrongSchema)?;
    if sql.split_ascii_whitespace().ne(expected.split_ascii_whitespace()) {
        return Err(StoreError::WrongSchema);
    }
    Ok(())
}

const ENGINE_TABLES: [(&str, &str); 2] = [
    ("runs", "CREATE TABLE runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT)"),
    ("experiments", "CREATE TABLE experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT)"),
];

const CAMPAIGN_TABLES: [(&str, &str); 2] = [
    ("research_campaigns",
        "CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL)"),
    ("campaign_sessions",
        "CREATE TABLE campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL)"),
];

fn check_schema(tx: &Connection) -> Result<(), StoreError> {
    let version: i64 = tx.query_row("PRAGMA main.user_version", [], |r| r.get(0))?;
    let trusted: i64 = tx.query_row("PRAGMA trusted_schema", [], |r| r.get(0))?;
    let sync: i64 = tx.query_row("PRAGMA main.synchronous", [], |r| r.get(0))?;
    let journal: String = tx.query_row("PRAGMA main.journal_mode", [], |r| r.get(0))?;
    if version != 1 || trusted != 0 || sync < 2 || matches!(journal.as_str(), "off" | "memory")
        || tx.path().is_none_or(str::is_empty) {
        return Err(StoreError::WrongSchema);
    }
    let triggers: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM main.sqlite_schema WHERE type='trigger'
            AND lower(tbl_name) IN ('runs','experiments','research_campaigns','campaign_sessions','interrupted_experiments'))
         OR EXISTS(SELECT 1 FROM temp.sqlite_schema WHERE type='trigger')", [], |r| r.get(0))?;
    if triggers { return Err(StoreError::WrongSchema); }
    for (name, expected) in ENGINE_TABLES {
        check_table(tx, name, expected)?;
    }
    Ok(())
}

fn check_run(tx: &Connection, meta: &Value) -> Result<(), StoreError> {
    check_schema(tx)?;
    let stored: String = tx.query_row(
        "SELECT metadata FROM main.runs WHERE id=? AND signature=? AND status='running'
         AND ended IS NULL AND length(CAST(metadata AS BLOB))<=?",
        params![meta["session_id"].as_str(), meta["signature"].as_str(), MAX_FIELD as i64], |r| r.get(0))?;
    if serde_json::from_str::<Value>(&stored).as_ref().ok() != Some(meta) {
        return Err(StoreError::InvalidRecord);
    }
    Ok(())
}

fn data_version(db: &Connection) -> Result<i64, StoreError> {
    Ok(db.query_row("PRAGMA main.data_version", [], |r| r.get(0))?)
}

// A subsequent reservation or a clean close proves the ledger accepted
// the previous receipt. Until then it cannot be read as a completed result.
fn confirm_previous(tx: &Connection, meta: &Value) -> Result<(), StoreError> {
    if meta["native_screen_version"] == 1 {
        tx.execute("UPDATE main.experiments SET status=CASE status
            WHEN 'pending_ok' THEN 'ok' ELSE 'negative' END
            WHERE run_id=? AND signature=? AND ended IS NOT NULL
              AND status IN ('pending_ok','pending_negative')",
            params![meta["session_id"].as_str(), meta["signature"].as_str()])?;
    }
    Ok(())
}

impl<'a> ScreenRecord<'a> {
    #[cfg(test)]
    fn begin(conn: &mut Connection, meta: &'a Value, config: &Value, category: &'a str)
        -> Result<Self, StoreError>
    {
        let version = data_version(conn)?;
        Self::begin_at(conn, version, meta, config, category)
    }

    fn begin_at(conn: &mut Connection, version: i64, meta: &'a Value, config: &Value, category: &'a str)
        -> Result<Self, StoreError>
    {
        let phase = match category {
            "random" | "novelty" | "interaction" | "exploit" => "screen",
            "final_validation" => "final",
            _ => return Err(StoreError::InvalidRecord),
        };
        let key = canonical_json(config).ok_or(StoreError::InvalidRecord)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if data_version(&tx)? != version { return Err(StoreError::InvalidRecord); }
        check_run(&tx, meta)?;
        // Repeat the conflict check inside the writer transaction. The
        // selector's history can predate a concurrent start or interruption.
        let conflict: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM main.experiments
            WHERE run_id=?1 AND (status='running' OR (phase=?3 AND config_key=?2)))",
            params![meta["session_id"].as_str(), key, phase], |r| r.get(0))?;
        if conflict { return Err(StoreError::InvalidRecord); }
        confirm_previous(&tx, meta)?;
        let started = now()?;
        tx.execute("INSERT INTO main.experiments
            (run_id,signature,phase,category,config_key,config,started,status,data)
            VALUES(?1,?2,?6,?3,?4,?4,?5,'running','{}')",
            params![meta["session_id"].as_str(), meta["signature"].as_str(), category, key, started, phase])?;
        let id = tx.last_insert_rowid();
        if id <= 0 { return Err(StoreError::InvalidRecord); }
        tx.commit()?;
        Ok(Self { id, version, meta, phase, category, key, started })
    }

    fn finish(&self, conn: &mut Connection, status: &str, data: &Value,
        still_valid: impl Fn() -> bool) -> Result<Value, StoreError> {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if data_version(&tx)? != self.version { return Err(StoreError::InvalidRecord); }
        check_run(&tx, self.meta)?;
        let config: Value = serde_json::from_str(&self.key).map_err(|_| StoreError::InvalidRecord)?;
        let encoded = data.to_string();
        if encoded.len() > MAX_FIELD || !data.is_object() {
            return Err(StoreError::InvalidRecord);
        }
        let row = json!({"id":self.id,"run_id":self.meta["session_id"],"signature":self.meta["signature"],
            "phase":self.phase,"category":self.category,"key":self.key,"config":config,
            "status":status,"data":data});
        // A measured receipt is provisional until the ledger accepts it after
        // commit. Both native and Python recovery abandon unfinished rows.
        let (stored, ended) = match status {
            // Older recovery replaces the payload of every running row.
            "ok" | "negative" => (self.provisional(), None),
            _ => (status, Some(now()?)),
        };
        let changed = tx.execute("UPDATE main.experiments SET status=?1,data=?2,ended=?3
            WHERE id=?4 AND run_id=?5 AND signature=?6 AND phase=?10
              AND category=?7 AND config_key=?8 AND config=?8 AND started=?9
              AND status='running' AND ended IS NULL AND data='{}'",
            params![stored, encoded, ended, self.id, self.meta["session_id"].as_str(),
                self.meta["signature"].as_str(), self.category, self.key, self.started, self.phase])?;
        if changed != 1 || !still_valid() { return Err(StoreError::InvalidRecord); }
        tx.commit()?;
        Ok(row)
    }

    fn provisional(&self) -> &'static str {
        if self.meta["native_screen_version"] == 1 { "provisional" } else { "running" }
    }

    // Change only this receipt. Rejection can follow either the provisional
    // write or a cancellation inside the acknowledgement commit.
    fn transition(&self, conn: &mut Connection, data: &Value, from: &str, status: &str,
        allowed: impl Fn() -> bool) -> Result<bool, StoreError>
    {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if data_version(&tx)? != self.version { return Err(StoreError::InvalidRecord); }
        check_run(&tx, self.meta)?;
        let changed = tx.execute("UPDATE main.experiments SET status=?1,ended=?2
            WHERE id=?3 AND run_id=?4 AND signature=?5 AND phase=?10
              AND category=?6 AND config_key=?7 AND config=?7 AND started=?8
              AND status=?11 AND (ended IS NULL)=(?11 IN ('running','provisional')) AND data=?9",
            params![status, now()?, self.id, self.meta["session_id"].as_str(),
                self.meta["signature"].as_str(), self.category, self.key, self.started,
                data.to_string(), self.phase, from])?;
        if changed != 1 { return Err(StoreError::InvalidRecord); }
        if !allowed() { return Ok(false); }
        tx.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;

/// Trusted native session only. The caller owns authorization, the dedicated
/// engine connection, process isolation, independent watchdog and runtime proof.
/// Cancelling before launch or failing to commit cannot admit a final.
pub struct Screen<'a> {
    pub reservation: &'a Reservation,
    pub config: &'a Value,
    pub category: &'a str,
    pub session_start: Instant,
    pub cancel: &'a AtomicBool,
}

impl Screen<'_> {
    /// Standalone screens only. Managed runs use Session::next and Session::run_final.
    /// The proof adapter reports execution provenance, terminal guard state
    /// and runtime evidence. A measured rate alone cannot establish any of them.
    /// Storage failure consumes the ledger. Leave the session incomplete for
    /// recovery instead of continuing with an uncertain transaction outcome.
    pub fn run(self, conn: &mut Connection, budget: FidelityBudget,
        measure: impl FnMut(Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        proof: impl FnOnce() -> Option<Value>) -> Result<(Outcome, FidelityBudget), StoreError>
    {
        if self.category == "final_validation" { return Err(StoreError::InvalidRecord); }
        self.run_at(conn, None, budget, measure, proof)
    }

    // BEGIN IMMEDIATE excludes other writers from each version check through commit.
    fn run_at(self, conn: &mut Connection, session_version: Option<i64>, mut budget: FidelityBudget,
        measure: impl FnMut(Request, Instant) -> (Result<ColdSample, RequestFailure>, bool),
        proof: impl FnOnce() -> Option<Value>) -> Result<(Outcome, FidelityBudget), StoreError>
    {
        let is_final = self.category == "final_validation";
        let meta = if is_final {
            budget.final_metadata(self.reservation, self.config)
        } else {
            budget.screen_metadata(self.reservation, self.config)
        }.map_err(|_| StoreError::InvalidRecord)?.clone();
        let version = match session_version {
            Some(version) => version,
            None if meta.get("native_screen_version").is_some() => return Err(StoreError::InvalidRecord),
            None => data_version(conn)?,
        };
        conn.busy_timeout(Duration::from_millis(250))?;
        let record = ScreenRecord::begin_at(conn, version, &meta, self.config, self.category)?;
        let mut committed = None;
        let mut write_error = None;
        let mut proof_missing = false;
        let mut attempted = false;
        let mut measure = measure;
        let mut proof = Some(proof);
        let guarded = |request, deadline| {
            attempted = true;
            measure(request, deadline)
        };
        let persist = |summary: &Value| {
            proof_missing = true;
            let report = (proof.take()?)()?;
            if report["physical_execution_started"] != true || report["synthetic"] != false
                || report["source"] != "autoference" { return None; }
            let mut data = summary.clone();
            data["config"] = self.config.clone();
            for field in ["guard", "evidence", "physical_execution_started", "source", "synthetic"] {
                data[field] = report[field].clone();
            }
            let allowed = || !self.cancel.load(Ordering::Acquire)
                && self.session_start.elapsed() < Duration::from_millis(self.reservation.not_after_ms());
            if is_final { data["quality"] = report["quality"].clone(); }
            let row = json!({"config":self.config, "status":"ok",
                "phase":record.phase,"key":record.key,"data":data});
            if !valid_screen_observation(&row) || (is_final && !quality_complete(&row)) {
                return None;
            }
            let status = if is_final && !final_validation_pass(&row, &row) {
                "negative"
            } else { "ok" };
            proof_missing = false;
            if !allowed() { return None; }
            match record.finish(conn, status, &data, allowed) {
                Ok(row) => {
                    // The ledger samples cancellation and elapsed time after this
                    // callback returns, including both durable writes.
                    let stored = match (meta["native_screen_version"].as_u64(), status) {
                        (Some(1), "ok") => "pending_ok",
                        (Some(1), "negative") => "pending_negative",
                        _ => status,
                    };
                    let settled = allowed().then(|| record.transition(conn, &data,
                        record.provisional(), stored, allowed));
                    match settled {
                        Some(Ok(true)) => { committed = Some((stored, data)); Some(row) }
                        Some(Err(error)) => { write_error = Some(error); None }
                        _ => { committed = Some((record.provisional(), data)); None }
                    }
                }
                Err(error) => { write_error = Some(error); None }
            }
        };
        let result = if is_final {
            budget.run_final(self.reservation, self.session_start, self.cancel, guarded, persist)
        } else {
            budget.run_screen(self.reservation, self.session_start, self.cancel, guarded, persist)
        };
        // A failed request skips summarization but still needs a stopped
        // supervisor. A reaped process alone cannot establish that fact.
        if attempted {
            if let Some(terminal) = proof {
                proof_missing = !terminal().is_some_and(|report| guard_valid(&report["guard"]));
            }
        }
        let negative = matches!((&result, &committed), (Ok(Outcome::Negative), Some(("negative" | "pending_negative", _))));
        if let Some(error) = write_error { return Err(error); }
        if !negative && !matches!(result, Ok(Outcome::StructurallyEligibleScreen | Outcome::FinalUnqualified)) {
            let (status, reason) = match result {
                Ok(Outcome::CleanupUnconfirmed) => ("unsafe", "cleanup_unconfirmed"),
                _ if proof_missing => ("unsafe", "unverified_execution"),
                Ok(Outcome::Aborted) => ("interrupted", "aborted"),
                Ok(Outcome::DeadlineExceeded) => ("timeout", "deadline"),
                Ok(Outcome::Negative) => ("error", "negative"),
                _ => ("error", "invalid"),
            };
            if let Some((original, data)) = committed {
                record.transition(conn, &data, original, status, || true)?;
            } else {
                record.finish(conn, status, &json!({"config":self.config,"reason":reason}), || true)?;
            }
        }
        if proof_missing { return Err(StoreError::InvalidRecord); }
        result.map(|outcome| (outcome, budget)).map_err(|_| StoreError::InvalidRecord)
    }
}

#[cfg(test)]
mod phase;

#[test]
fn writer_committing_after_selection_prevents_start() {
    let (mut db, meta, config) = tests::fixture();
    let version = data_version(&db).unwrap();
    let writer = Connection::open(db.path().unwrap()).unwrap();
    writer.execute("UPDATE runs SET started=2.0", []).unwrap();
    assert!(matches!(ScreenRecord::begin_at(&mut db, version, &meta, &config, "random"),
        Err(StoreError::InvalidRecord)));
    assert_eq!(db.query_row("SELECT count(*) FROM experiments", [],
        |row| row.get::<_, i64>(0)).unwrap(), 0);
}
