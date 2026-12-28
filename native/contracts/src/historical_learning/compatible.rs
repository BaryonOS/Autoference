//! O02.2: bounded CPU-only compatibility projection for a single explicitly
//! selected trusted engine record. No database access, consent minting, runtime
//! admission, scheduling, training, promotion or contribution authority.
use super::{known_attempt, known_origin, parse_record, valid_domain, StoredRow, Report, Execution, MAX_FIELD, MAX_ROWS, MAX_BYTES};
use std::collections::{BTreeMap, BTreeSet};
use crate::{identity_consistent, local_exploration_key, project_configuration, qualification};
use serde_json::{json, Value};
use std::time::Instant;

// Original experiments use positive SQLite INTEGER PRIMARY KEY values.
const EXPERIMENT_IDS: std::ops::RangeInclusive<u64> = 1..=i64::MAX as u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    NotSelected,
    Deadline,
    Limit,
    Incompatible,
    InvalidEvidence,
    /// A valid, linked inherited observation that this CPU screen slice does
    /// not use. It supplies no cell; the reason is recorded, never trained on.
    OutOfScope(&'static str),
}

/// Metadata and linkage must come from the trusted local engine snapshot.
/// The selected run is supplied by the separately authorized caller, not
/// inferred from historical recency, renderer data or remote advice.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub run_id: &'a str,
    pub status: &'a str,
    pub signature: &'a str,
    pub metadata: &'a str,
}

pub struct Evidence<'a> {
    pub run_id: &'a str,
    pub experiment_id: u64,
    pub row: &'a StoredRow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibleCell {
    /// Local-only key, not an empirical wire identity or device identifier.
    pub key: String,
    /// Original immutable row identifier in the selected run.
    pub experiment_id: u64,
}

fn verified_scope(meta: &Value) -> Option<Value> {
    // Historical records without a stored, independently recomputable identity
    // are intentionally not supported in this conservative first slice.
    if !known_origin(meta) || meta["measurement_identity"].is_null() {
        return None;
    }
    identity_consistent(meta)
}

fn compatible_scope(current: &Value, source: &Value) -> bool {
    match (verified_scope(current), verified_scope(source)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn valid_run_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// Validate a positive cold CPU screen observation against the original and
/// current reviewed domains. An eligible cell is still only historical
/// evidence: a new reference, independent admission and qualification are
/// required before any use. Do not treat refused or absent rows as unexplored.
/// Source/current manifests are internal bounded inputs; this is not a public
/// deserializer or cryptographic attestation against a hostile database writer.
pub fn cpu_screen_cell(
    selected_run: Option<&str>,
    current_metadata: &str,
    source: Source<'_>,
    evidence: Evidence<'_>,
    objective: &str,
    deadline: Instant,
) -> Result<CompatibleCell, Refusal> {
    if Instant::now() >= deadline {
        return Err(Refusal::Deadline);
    }
    if selected_run != Some(source.run_id) || !valid_run_id(source.run_id) {
        return Err(Refusal::NotSelected);
    }
    let (current, prior) = linked_source(current_metadata, source, &evidence)?;
    let row = evidence.row;
    // Explicitly narrow: exclude reference/final timing, failed attempts,
    // unknown or external categories, and all hybrid execution in this slice.
    if row.phase != "screen" || row.status != "ok" || !known_attempt(row) {
        return Err(Refusal::InvalidEvidence);
    }
    let config: Value = parse_record(&row.config).ok_or(Refusal::InvalidEvidence)?;
    let data: Value = parse_record(&row.data).ok_or(Refusal::InvalidEvidence)?;
    if !known_origin(&data) || data["physical_execution_started"] != Value::Bool(true)
        || !crate::projection::cpu_configuration(&config)
        || !qualification::valid_screen_observation(&json!({
            "phase": row.phase, "status": row.status, "key": row.key,
            "config": config, "data": data
        }))
    {
        return Err(Refusal::InvalidEvidence);
    }
    // Project in BOTH scopes using the topology from each verified manifest.
    // Reuse the canonical v6 cell definition; never invent a second identity.
    let key = |m: &Value| {
        let projected = project_configuration(&config, &m["search_space"],
            &m["numeric_bounds"], &m["hardware"])?;
        if !crate::projection::cpu_configuration(&projected) {
            return None;
        }
        local_exploration_key(m, &config, &m["search_space"],
            &m["numeric_bounds"], &m["hardware"], objective)
    };
    let before = key(&prior).ok_or(Refusal::InvalidEvidence)?;
    let now = key(&current).ok_or(Refusal::Incompatible)?;
    if before != now {
        return Err(Refusal::Incompatible);
    }
    if Instant::now() >= deadline {
        return Err(Refusal::Deadline);
    }
    Ok(CompatibleCell { key: now, experiment_id: evidence.experiment_id })
}

/// Bounds, row-to-source linkage and source/current measurement scope, checked
/// for every row before it can supply a cell or be excluded from this slice.
fn linked_source(current_metadata: &str, source: Source<'_>, evidence: &Evidence<'_>)
    -> Result<(Value, Value), Refusal> {
    let row = evidence.row;
    if [current_metadata, source.metadata, row.config.as_str(), row.data.as_str(),
        row.key.as_str()].iter().any(|field| field.len() > MAX_FIELD)
        || [source.signature, row.signature.as_str(), row.status.as_str(),
            row.phase.as_str(), row.category.as_str()].iter().any(|field| field.len() > 128)
    {
        return Err(Refusal::Limit);
    }
    if source.status != "completed" || evidence.run_id != source.run_id
        || !EXPERIMENT_IDS.contains(&evidence.experiment_id) || row.signature != source.signature
        || crate::hash(&json!(source.signature)).is_none()
    {
        return Err(Refusal::InvalidEvidence);
    }
    let current: Value = parse_record(current_metadata).ok_or(Refusal::Incompatible)?;
    let prior: Value = parse_record(source.metadata).ok_or(Refusal::InvalidEvidence)?;
    if prior["session_id"].as_str() != Some(source.run_id)
        || prior["signature"].as_str() != Some(source.signature)
        || !matches!(prior["mode"].as_str(),
            Some("quick" | "initial" | "adaptive" | "extended" | "long" | "custom" | "resume"))
        || !compatible_scope(&current, &prior)
        || !valid_domain(&current["search_space"], &current["numeric_bounds"])
        || !valid_domain(&prior["search_space"], &prior["numeric_bounds"])
    {
        return Err(Refusal::Incompatible);
    }
    Ok((current, prior))
}

/// Exact artifact observations supplied by the native runtime boundary.
 /// These fields are not an authentication or execution capability.
pub struct CpuArtifacts<'a> {
    pub model_sha256: &'a str,
    pub binary_sha256: &'a str,
    pub context_capacity: u64,
    pub kv_precision: &'a str,
}

/// One linked configuration attempted within the selected direct CPU run.
/// Its outcome remains in the immutable source row; this is not a positive
/// observation, global exploration coverage, or authority to run it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectAttempt {
    pub experiment_id: u64,
    pub effective_configuration: Value,
}

/// Historical combined-objective observations only. Empty or refused
/// evidence is never proof that a configuration is unexplored.
pub struct CompatibleRun {
    pub cells: BTreeMap<String, Vec<u64>>,
    /// Original source run for every accepted experiment ID; local only.
    pub source_runs: BTreeMap<u64, String>,
    /// Complete linked CPU attempts for the selected direct run only.
    /// None means unknown/inherited/invalid coverage, never an empty history.
    /// The caller must separately establish complete current-session coverage.
    pub direct_attempts: Option<Vec<DirectAttempt>>,
    pub rejected_rows: usize,
    /// Inherited IDs excluded with their reason (non-screen phase or hybrid
    /// execution). Stale, tampered or malformed IDs refuse the whole lookup.
    pub out_of_scope: BTreeMap<u64, &'static str>,
    pub analysis: Report,
}

/// Bind the selected current manifest to freshly observed artifact bytes,
/// the fixed reviewed CPU reference context and KV protocol. Hardware and
/// software environment fields must still be independently supplied by the
/// trusted native caller, never copied from the historical source or IPC.
pub fn verify_current_cpu(metadata: &str, observed: &CpuArtifacts<'_>) -> Result<(), Refusal> {
    if metadata.len() > MAX_FIELD { return Err(Refusal::Limit); }
    let current: Value = parse_record(metadata).ok_or(Refusal::Incompatible)?;
    if verified_scope(&current).is_none()
        || !valid_domain(&current["search_space"], &current["numeric_bounds"])
        || observed.context_capacity != 524_288
        || current["context"].as_u64() != Some(observed.context_capacity)
        || !matches!(observed.kv_precision, "q8_0" | "f16")
        || current["kv_cache"].as_str() != Some(observed.kv_precision)
        || current["model"]["sha256"].as_str() != Some(observed.model_sha256)
        || current["server_sha256"].as_str() != Some(observed.binary_sha256)
        || current["runtime_evidence_logging"]["level"].as_u64() != Some(4)
    {
        return Err(Refusal::Incompatible);
    }
    Ok(())
}

/// One exact source declaration from the selected run's recorded, flattened
/// resume provenance. Not permission to recursively expand that source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizedSource {
    run_id: String,
    signature: String,
    ids: Vec<u64>,
}
impl AuthorizedSource {
    pub fn run_id(&self)->&str {&self.run_id}
    pub fn signature(&self)->&str {&self.signature}
    pub fn ids(&self)->&[u64] {&self.ids}
}

/// Verify the selected local run before resolving any inherited IDs. The
/// trusted native caller must have authorized this exact run. The previously
/// recorded source list is bounded, nonrecursive and independently checked.
pub fn flattened_sources(selected:Option<&str>,current_metadata:&str,
    observed:&CpuArtifacts<'_>,source:Source<'_>,deadline:Instant)
    ->Result<Vec<AuthorizedSource>,Refusal> {
    if Instant::now()>=deadline{return Err(Refusal::Deadline);}
    if selected!=Some(source.run_id)||!valid_run_id(source.run_id){
        return Err(Refusal::NotSelected);
    }
    if source.metadata.len()>MAX_FIELD{return Err(Refusal::Limit);}
    if source.status!="completed"||crate::hash(&json!(source.signature)).is_none(){
        return Err(Refusal::InvalidEvidence);
    }
    verify_current_cpu(current_metadata,observed)?;
    let current:Value=parse_record(current_metadata).ok_or(Refusal::Incompatible)?;
    let prior:Value=parse_record(source.metadata).ok_or(Refusal::InvalidEvidence)?;
    if prior["session_id"].as_str()!=Some(source.run_id)
        || prior["signature"].as_str()!=Some(source.signature)
        || !matches!(prior["mode"].as_str(),Some("quick"|"initial"|"adaptive"|"extended"|"long"|"custom"|"resume"))
        || !compatible_scope(&current,&prior)
        || !valid_domain(&prior["search_space"],&prior["numeric_bounds"])
        || current["search_space"]!=prior["search_space"]
        || current["numeric_bounds"]!=prior["numeric_bounds"]
        || current["hardware"]["affinity"]!=prior["hardware"]["affinity"]
    {return Err(Refusal::Incompatible);}
    let Some(list)=prior.get("resume_sources").filter(|v|!v.is_null()) else {
        return Ok(Vec::new());
    };
    let list=list.as_array().ok_or(Refusal::InvalidEvidence)?;
    if list.len()>32{return Err(Refusal::Limit);}
    let identity=verified_scope(&current).ok_or(Refusal::Incompatible)?;
    let mut runs=BTreeSet::new();
    let mut all_ids=BTreeSet::new();
    let mut result=Vec::new();
    for entry in list {
        if Instant::now()>=deadline{return Err(Refusal::Deadline);}
        let rid=entry["run_id"].as_str().ok_or(Refusal::InvalidEvidence)?;
        let signature=crate::hash(&entry["signature"]).ok_or(Refusal::InvalidEvidence)?;
        if !valid_run_id(rid)||rid==source.run_id||!runs.insert(rid)
            || entry["measurement_identity"]!=identity
        {return Err(Refusal::InvalidEvidence);}
        let raw=entry["experiment_ids"].as_array().ok_or(Refusal::InvalidEvidence)?;
        if raw.is_empty(){return Err(Refusal::InvalidEvidence);}
        if raw.len()>MAX_ROWS || all_ids.len().saturating_add(raw.len())>MAX_ROWS {
            return Err(Refusal::Limit);
        }
        let mut ids=Vec::with_capacity(raw.len());
        for v in raw {
            let id=v.as_u64().filter(|n| EXPERIMENT_IDS.contains(n))
                .ok_or(Refusal::InvalidEvidence)?;
            if !all_ids.insert(id){return Err(Refusal::InvalidEvidence);}
            ids.push(id);
        }
        ids.sort_unstable();
        result.push(AuthorizedSource{run_id:rid.to_owned(),signature:signature.to_owned(),ids});
    }
    result.sort_by(|a,b|a.run_id.cmp(&b.run_id));
    if Instant::now()>=deadline{return Err(Refusal::Deadline);}
    Ok(result)
}

/// Reuse the same source/current projection and guard evidence gate as direct
/// lookup, but only after verifying the exact recorded inherited ID and source.
/// Python's resume authorizes every valid observation, including reference,
/// verify and final phases and hybrid execution. Such a row, if still valid
/// and in a verified compatible source, is `OutOfScope`, not stale.
pub fn inherited_cpu_screen_cell(current_metadata:&str,authorized:&AuthorizedSource,
    source:Source<'_>,evidence:Evidence<'_>,deadline:Instant)
    ->Result<CompatibleCell,Refusal> {
    if source.run_id!=authorized.run_id()||source.signature!=authorized.signature()
        || evidence.run_id!=source.run_id||evidence.row.signature!=source.signature
        || authorized.ids.binary_search(&evidence.experiment_id).is_err()
    {return Err(Refusal::NotSelected);}
    if let Some(reason)=outside_cpu_screen(evidence.row) {
        if Instant::now()>=deadline{return Err(Refusal::Deadline);}
        let (_,prior)=linked_source(current_metadata,source,&evidence)?;
        // Same source-domain projection as an in-scope cell; otherwise stale.
        let config=parse_record(&evidence.row.config).ok_or(Refusal::InvalidEvidence)?;
        project_configuration(&config,&prior["search_space"],&prior["numeric_bounds"],&prior["hardware"])
            .ok_or(Refusal::InvalidEvidence)?;
        return Err(Refusal::OutOfScope(reason));
    }
    cpu_screen_cell(Some(source.run_id),current_metadata,source,evidence,"combined",deadline)
}

/// Positive classification only: a known, valid, guard-clean, physically
/// executed observation of known origin whose phase or execution lies outside this slice. Anything
/// else, including failed, synthetic or tampered rows, stays fail-closed.
fn outside_cpu_screen(row:&StoredRow)->Option<&'static str> {
    if row.status!="ok"||!known_attempt(row){return None;}
    let config=parse_record(&row.config)?;
    let data=parse_record(&row.data)?;
    let reason=if row.phase!="screen"{"non_screen_phase"}
        else if config["gpu_layers"].as_u64().is_some_and(|n|n>0){"hybrid_execution"}
        else{return None;};
    (known_origin(&data)&&data["physical_execution_started"]==Value::Bool(true)
        &&qualification::valid_screen_observation(&json!({
        "phase":row.phase,"status":row.status,"key":row.key,"config":config,"data":data
    }))).then_some(reason)
}

/// Reuse the existing validated historical regression and deterministic
/// hypothesis generator, with only compatible positive screen rows admitted.
/// All direct-run attempts, including failed ones, remain in its exclusion set.
/// This deliberately refuses inherited lineage and changed candidate domains
/// rather than infer a complete attempt set from incomplete evidence.
/// The selected run and rows must be read from one trusted SQLite snapshot.
pub fn analyze_direct_cpu_run(
    selected_run: Option<&str>,
    current_metadata: &str,
    observed: &CpuArtifacts<'_>,
    source: Source<'_>,
    ids: &[u64],
    rows: &[StoredRow],
    deadline: Instant,
) -> Result<CompatibleRun, Refusal> {
    if Instant::now() >= deadline { return Err(Refusal::Deadline); }
    if selected_run != Some(source.run_id) || !valid_run_id(source.run_id) {
        return Err(Refusal::NotSelected);
    }
    if rows.len() > MAX_ROWS || ids.len() != rows.len()
        || current_metadata.len() > MAX_FIELD || source.metadata.len() > MAX_FIELD
    { return Err(Refusal::Limit); }
    if ids.iter().any(|id| !EXPERIMENT_IDS.contains(id)) || ids.windows(2).any(|p| p[0] >= p[1])
        || source.status != "completed" || crate::hash(&json!(source.signature)).is_none()
    { return Err(Refusal::InvalidEvidence); }
    verify_current_cpu(current_metadata, observed)?;
    let current: Value = parse_record(current_metadata).ok_or(Refusal::Incompatible)?;
    let prior: Value = parse_record(source.metadata).ok_or(Refusal::InvalidEvidence)?;
    if prior["session_id"].as_str() != Some(source.run_id)
        || prior["signature"].as_str() != Some(source.signature)
        || !matches!(prior["mode"].as_str(), Some("quick" | "initial" | "adaptive" | "extended" | "long" | "custom" | "resume"))
        || !compatible_scope(&current,&prior)
        || !valid_domain(&prior["search_space"],&prior["numeric_bounds"])
        || current["search_space"] != prior["search_space"]
        || current["numeric_bounds"] != prior["numeric_bounds"]
        || current["hardware"]["affinity"] != prior["hardware"]["affinity"]
        || !matches!(prior.get("resume_sources"), None | Some(Value::Null))
            && !prior["resume_sources"].as_array().is_some_and(|v| v.is_empty())
    { return Err(Refusal::Incompatible); }

    let mut bytes = current_metadata.len().checked_add(source.metadata.len()).ok_or(Refusal::Limit)?;
    let mut accepted = BTreeSet::new();
    let mut cells: BTreeMap<String,Vec<u64>> = BTreeMap::new();
    let mut direct_attempts = Some(Vec::new());
    for (index,(id,row)) in ids.iter().zip(rows).enumerate() {
        if Instant::now() >= deadline { return Err(Refusal::Deadline); }
        for field in [&row.signature,&row.phase,&row.category,&row.status,&row.key,&row.config,&row.data] {
            bytes = bytes.checked_add(field.len()).ok_or(Refusal::Limit)?;
            if field.len()>MAX_FIELD || bytes>MAX_BYTES { return Err(Refusal::Limit); }
        }
        // Every original row must remain linkable. Never silently omit a
        // foreign row, malformed configuration or unknown attempt identity.
        if row.signature != source.signature { return Err(Refusal::InvalidEvidence); }
        let config: Value = parse_record(&row.config).ok_or(Refusal::InvalidEvidence)?;
        let layers = config["gpu_layers"].as_u64().ok_or(Refusal::InvalidEvidence)?;
        if layers != 0 { continue; } // separate hybrid execution domain
        let projected = project_configuration(&config,&prior["search_space"],
            &prior["numeric_bounds"],&prior["hardware"]).ok_or(Refusal::InvalidEvidence)?;
        if !crate::projection::cpu_configuration(&projected) {
            return Err(Refusal::InvalidEvidence);
        }
        // A terminal negative attempt remains an attempt. Do not let an
        // unlinked, unknown-origin or synthetic row certify complete history.
        let linked = known_attempt(row)
            && (matches!(row.status.as_str(),
                "ok" | "unsafe" | "error" | "timeout" | "interrupted" | "skipped")
                // A settled native final can fail quality. It is an attempt
                // only. The positive screen gate below remains unchanged.
                || (prior["native_screen_version"] == 1 && row.phase == "final"
                    && row.status == "negative"))
            && crate::canonical_json(&config).as_deref() == Some(row.key.as_str())
            && parse_record(&row.data).is_some_and(|data|
                known_origin(&data) && data["config"] == config);
        if !linked {
            direct_attempts = None;
        } else if let Some(attempts) = &mut direct_attempts {
            attempts.push(DirectAttempt {experiment_id:*id,
                effective_configuration:projected});
        }
        match cpu_screen_cell(selected_run,current_metadata,
            Source {run_id:source.run_id,status:source.status,signature:source.signature,metadata:source.metadata},
            Evidence {run_id:source.run_id,experiment_id:*id,row},
            "combined",deadline)
        {
            Ok(cell) => {
                accepted.insert(index);
                cells.entry(cell.key).or_default().push(cell.experiment_id);
            }
            Err(Refusal::InvalidEvidence) => {}, // attempt remains in original set
            Err(error) => return Err(error),
        }
    }
    let analysis = if direct_attempts.is_some() {
        super::analyze_filtered(source.run_id,source.signature,source.metadata,
            rows,Execution::Cpu,deadline,|index| accepted.contains(&index))
    } else {
        // Preserve the individually verified observation index, but do not
        // fit or propose when even one relevant attempt cannot be linked.
        let mut report=Report::unavailable("learning_attempts_incomplete");
        report.eligible_rows=accepted.len();
        report.unique_cells=cells.len();
        report
    };
    if Instant::now() >= deadline || analysis.state == "learning_deadline" {
        return Err(Refusal::Deadline);
    }
    if matches!(analysis.state,"learning_incompatible"|"learning_limit")
        || analysis.eligible_rows != accepted.len()
    { return Err(Refusal::InvalidEvidence); }
    let source_runs=cells.values().flatten().map(|id|(*id,source.run_id.to_owned())).collect();
    Ok(CompatibleRun {cells,source_runs,direct_attempts,rejected_rows:rows.len()-accepted.len(),
        out_of_scope:BTreeMap::new(),analysis})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // Synthetic input shape only. A successful software fixture is not a
    // physical measurement, valid empirical record or trusted DB attestation.
    fn fixture() -> (Value, Value, StoredRow) {
        let config = json!({"affinity":"all", "threads":2, "threads_batch":2,
            "batch":128, "ubatch":32, "gpu_layers":0, "kv_offload":false});
        let space = Value::Object(config.as_object().unwrap().iter()
            .map(|(k, v)| (k.clone(), json!([v]))).collect());
        let mut meta = json!({
            "version":"0.1.9", "signature":"d".repeat(64), "session_id":"local-run",
            "mode":"adaptive", "protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
            "kv_cache":"q8_0", "context":524288, "server_sha256":"a".repeat(64),
            "server_version":"fixture-engine", "model":{"sha256":"b".repeat(64)},
            "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
                "affinity":{"all":[0,1,2]}, "cores":[[0],[1],[2]], "l3":[]},
            "platform_inventory":{"kernel":"fixture", "os_release":"fixture","cmake_options":{}},
            "initial_telemetry":{"mem_total":68719476736u64,"gpus":[]},
            "safe_gpu":null,"runtime_evidence_logging":{"level":4},
            "search_space":space,"numeric_bounds":{}
        });
        meta["measurement_identity"] = crate::measurement_identity(&meta, false).unwrap();
        let data = json!({
            "config":config, "physical_execution_started":true,
            "metrics":{"gen":25.0,"prefill":100.0,"ttft":5.0,"wall":8.0},
            "screen":[{"gen":25.0,"prefill":100.0,"ttft":5.0,"wall":8.0,
                "prompt_tokens":512,"total_prompt_tokens":512,"cached_tokens":0,
                "generated_tokens":64,"stream_token_count":64,"token_ids_sha256":"c".repeat(64)}],
            "evidence":{"context_verified":true,"gpu_placement_verified":true,
                "kv_precision_log_evidence":true,"kv_placement_verified":true},
            "guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,
                "watchdog_returncode":0}
        });
        let row = StoredRow { signature: "d".repeat(64), phase: "screen".into(),
            category: "random".into(), status: "ok".into(),
            key: crate::canonical_json(&config).unwrap(), config: config.to_string(),
            data: data.to_string() };
        (meta.clone(), meta, row)
    }

    fn check(selected: Option<&str>, current: &Value, prior: &Value, row: &StoredRow)
        -> Result<CompatibleCell, Refusal> {
        cpu_screen_cell(selected, &current.to_string(),
            Source {run_id:"local-run", status:"completed", signature:&"d".repeat(64),
                metadata:&prior.to_string()},
            Evidence {run_id:"local-run", experiment_id:7, row},
            "gen", Instant::now() + Duration::from_secs(2))
    }

    #[test]
    fn model_match_requires_verified_session_and_unique_identity() {
        let (_, mut meta, row) = fixture();
        let check = |text:&str, sha:&str| super::super::matches_recorded_model(
            "local-run", &row.signature, text, sha);
        let expected = "b".repeat(64);
        let different = "c".repeat(64);
        let original = meta.to_string();
        assert_eq!(check(&original, &expected), Some(true));
        assert_eq!(check(&original, &different), Some(false));
        assert_eq!(check(&original, "invalid"), None);
        let duplicate = original.replacen('{', r#"{"model":{},"#, 1);
        assert_eq!(check(&duplicate, &expected), None);
        meta["model"]["sha256"] = json!(different);
        assert_eq!(check(&meta.to_string(), &different), None);
    }

    #[test]
    fn duplicate_fields_cannot_restore_a_rejected_origin_or_failed_guard() {
        let (current, prior, mut row) = fixture();
        let historical = |meta: &str, row: &StoredRow| super::super::analyze(
            "local-run", &"d".repeat(64), meta, std::slice::from_ref(row), Execution::Cpu,
            Instant::now() + Duration::from_secs(2));
        let metadata = prior.to_string();
        assert_eq!(historical(&metadata, &row).eligible_rows, 1);
        let shadowed = metadata.replacen('{', r#"{"source":"fixture","so\u0075rce":"autoference","#, 1);
        assert_eq!(historical(&shadowed, &row).state, "learning_incompatible");
        assert_eq!(verify_current_cpu(&shadowed, &observed()), Err(Refusal::Incompatible));
        let source = Source {run_id:"local-run", status:"completed", signature:&row.signature, metadata:&shadowed};
        assert_eq!(cpu_screen_cell(Some("local-run"), &current.to_string(), source,
            Evidence {run_id:"local-run",experiment_id:1,row:&row}, "gen",
            Instant::now()+Duration::from_secs(2)), Err(Refusal::InvalidEvidence));
        row.data = row.data.replace(r#""cleanup_confirmed":true"#,
            r#""cleanup_confirmed":false,"cleanup_confirmed":true"#);
        assert_eq!(historical(&metadata, &row).state, "learning_incompatible");
        assert_eq!(check(Some("local-run"), &current, &prior, &row), Err(Refusal::InvalidEvidence));
        let (_, _, mut row) = fixture();
        row.config = row.config.replacen('{', r#"{"gpu_layers":1,"#, 1);
        assert_eq!(historical(&metadata, &row).state, "learning_incompatible");
        assert_eq!(check(Some("local-run"), &current, &prior, &row), Err(Refusal::InvalidEvidence));
    }

    #[test]
    fn unknown_origins_and_phase_category_conflicts_do_not_train() {
        let (_, mut prior, mut row) = fixture();
        let analyze = |meta: &Value, row: &StoredRow| super::super::analyze("local-run",
            &"d".repeat(64), &meta.to_string(), std::slice::from_ref(row), Execution::Cpu,
            Instant::now() + Duration::from_secs(2));
        for marker in [json!("predecessor"), json!("external"), json!(1)] {
            prior["source"] = marker;
            assert_eq!(analyze(&prior, &row).state, "learning_incompatible");
        }
        prior["source"] = json!("autoference");
        for category in ["external", "verify", "reference:primary", "final_validation"] {
            row.category = category.into();
            assert_eq!(analyze(&prior, &row).state, "learning_incompatible");
        }
        row.category = "random".into();
        row.data = row.data.replacen('{', r#"{"source":"predecessor","#, 1);
        assert_eq!(analyze(&prior, &row).state, "learning_incompatible");
    }

    #[test]
    fn explicit_compatible_selection_preserves_original_record() {
        let (current, prior, row) = fixture();
        let before = row.data.clone();
        let cell = check(Some("local-run"), &current, &prior, &row).unwrap();
        assert_eq!(cell.experiment_id, 7);
        let config: Value = serde_json::from_str(&row.config).unwrap();
        assert_eq!(Some(cell.key), crate::local_exploration_key(&current, &config,
            &current["search_space"], &current["numeric_bounds"], &current["hardware"], "gen"));
        assert_eq!(row.data, before);
        assert_eq!(check(None,&current,&prior,&row),Err(Refusal::NotSelected));
        assert_eq!(check(Some("other"),&current,&prior,&row),Err(Refusal::NotSelected));
    }

    #[test]
    fn drift_unknown_origin_and_inconsistent_identity_refuse() {
        let (mut current, prior, row) = fixture();
        current["context"] = json!(1048576);
        current["measurement_identity"] = crate::measurement_identity(&current,false).unwrap();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::Incompatible));
        let (current, mut prior, row) = fixture();
        for marker in ["fixture", "predecessor", "unknown"] {
            prior["source"] = json!(marker);
            assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::Incompatible));
        }
        prior.as_object_mut().unwrap().remove("source");
        prior["measurement_identity"]["signature"] = json!("0".repeat(64));
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::Incompatible));
        prior["measurement_identity"] = Value::Null;
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::Incompatible));
    }

    #[test]
    fn malformed_failed_or_fixture_rows_cannot_supply_a_cell() {
        let (current, prior, mut row) = fixture();
        row.status = "unsafe".into();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        row.status = "ok".into();
        row.category = "fixture".into();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        row.category = "random".into();
        let mut data: Value = serde_json::from_str(&row.data).unwrap();
        data["synthetic"] = json!(true);
        row.data = data.to_string();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        data["synthetic"] = json!(false);
        // Row-level origin on the reuse path, not only the regression path.
        for marker in [json!("predecessor"), json!("fixture"), json!("unknown"), json!(1)] {
            data["source"] = marker;
            row.data = data.to_string();
            assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        }
        data.as_object_mut().unwrap().remove("source");
        data["guard"]["cleanup_confirmed"] = json!(false);
        row.data = data.to_string();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        row.data = "{".into();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
    }

    #[test]
    fn a_screen_must_identify_a_possible_sqlite_experiment() {
        let (current, prior, row) = fixture();
        let cell = |experiment_id| cpu_screen_cell(Some("local-run"), &current.to_string(),
            Source {run_id:"local-run", status:"completed", signature:&row.signature, metadata:&prior.to_string()},
            Evidence {run_id:"local-run", experiment_id, row:&row},
            "gen", Instant::now()+Duration::from_secs(2));
        let last = i64::MAX as u64;
        assert_eq!(cell(last).unwrap().experiment_id, last);
        for id in [0, last + 1] {
            assert_eq!(cell(id), Err(Refusal::InvalidEvidence));
        }
    }

    #[test]
    fn source_linkage_and_deadline_are_not_optional() {
        let (current, prior, row) = fixture();
        let source = || Source {run_id:"local-run", status:"completed",
            signature: &"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            metadata: ""};
        assert_eq!(cpu_screen_cell(Some("local-run"),&current.to_string(),source(),
            Evidence{run_id:"local-run",experiment_id:7,row:&row},"gen",Instant::now()),
            Err(Refusal::Deadline));
        assert_eq!(cpu_screen_cell(Some("local-run"),&current.to_string(),
            Source{metadata:&prior.to_string(),..source()},
            Evidence{run_id:"wrong",experiment_id:7,row:&row},"gen",
            Instant::now()+Duration::from_secs(2)),Err(Refusal::InvalidEvidence));
    }

    // Existing CI generates these vectors independently with Python. Compare
    // compatibility against its identity outputs, not Rust-generated labels.
    #[test]
    #[ignore = "requires independently generated Python contract fixtures"]
    fn matches_python_contract_vectors() {
        let path = std::env::var_os("AUTOFERENCE_IDENTITY_VECTORS").unwrap();
        let data: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let cases = data["cases"].as_array().unwrap();
        let baseline = cases.iter().find(|c| c["name"] == "baseline").unwrap();
        let mut current = baseline["meta"].clone();
        current["measurement_identity"] = baseline["consistent"].clone();
        for case in cases {
            let mut source = case["meta"].clone();
            if source["measurement_identity"].is_null() {
                source["measurement_identity"] = case["consistent"].clone();
            }
            let expected = !case["consistent"].is_null()
                && case["consistent"] == baseline["consistent"];
            assert_eq!(compatible_scope(&current,&source),expected,
                "{}",case["name"].as_str().unwrap());
        }
        // Lineage written by Python's resume_rows and read back from SQLite.
        let resume=&data["resume"];
        let text=|v:&Value|v.as_str().unwrap().to_owned();
        let run=|id:&str|{let r=&resume["runs"][id];Source{run_id:resume["runs"].as_object().unwrap()
            .get_key_value(id).unwrap().0,status:r["status"].as_str().unwrap(),
            signature:r["signature"].as_str().unwrap(),metadata:r["metadata"].as_str().unwrap()}};
        let selected=run("selected");
        let listed:Value=serde_json::from_str(selected.metadata).unwrap();
        let mut current=listed.clone();
        current["session_id"]=json!("current");
        current.as_object_mut().unwrap().remove("resume_sources");
        let current=current.to_string();
        let observed=CpuArtifacts{model_sha256:listed["model"]["sha256"].as_str().unwrap(),
            binary_sha256:listed["server_sha256"].as_str().unwrap(),context_capacity:524288,kv_precision:"q8_0"};
        let deadline=Instant::now()+Duration::from_secs(2);
        let sources=flattened_sources(Some("selected"),&current,&observed,selected,deadline).unwrap();
        let python=listed["resume_sources"].as_array().unwrap();
        assert_eq!(sources.len(),python.len());
        let mut outcomes=BTreeMap::new();
        for (source,entry) in sources.iter().zip(python) {
            let ids:Vec<u64>=entry["experiment_ids"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()).collect();
            assert_eq!((source.run_id(),source.signature(),source.ids()),
                (entry["run_id"].as_str().unwrap(),entry["signature"].as_str().unwrap(),&ids[..]));
            for row in resume["rows"].as_array().unwrap().iter().filter(|r|r["run_id"]==entry["run_id"]) {
                let id=row["id"].as_u64().unwrap();
                let mut stored=StoredRow{signature:text(&row["signature"]),phase:text(&row["phase"]),
                    category:text(&row["category"]),status:text(&row["status"]),key:text(&row["config_key"]),
                    config:text(&row["config"]),data:text(&row["data"])};
                let cell=|stored:&StoredRow|inherited_cpu_screen_cell(&current,source,run(source.run_id()),
                    Evidence{run_id:source.run_id(),experiment_id:id,row:stored},deadline);
                let projected=!entry["configuration_projections"].as_array().unwrap().is_empty();
                outcomes.insert(id,(projected,stored.phase.clone(),cell(&stored).map(|c|c.experiment_id)));
                if ids.contains(&id) {
                    // A listed row that no longer validates is stale, never excluded.
                    for (from,to) in [(r#""cleanup_confirmed": true"#,r#""cleanup_confirmed": false"#),
                        (r#""physical_execution_started": true"#,r#""physical_execution_started": false"#)] {
                        let valid=std::mem::take(&mut stored.data);
                        stored.data=valid.replace(from,to);
                        assert_ne!(stored.data,valid);
                        assert_eq!(cell(&stored),Err(Refusal::InvalidEvidence),"{id} {to}");
                        stored.data=valid;
                    }
                }
            }
        }
        let outcome=|projected:bool,phase:&str,status|outcomes.values().filter(|(p,f,s)|*p==projected&&f==phase&&*s==status).count();
        // Listed screen rows supply a cell; a projection that removes CPU-neutral
        // fields gives the same key in both scopes. Listed reference rows are out
        // of scope; the unlisted unsafe rows were never authorized.
        for projected in [false,true] {
            assert_eq!(outcomes.values().filter(|(p,f,s)|*p==projected&&f=="screen"&&s.is_ok()).count(),1,"{outcomes:?}");
            assert_eq!(outcome(projected,"reference",Err(Refusal::OutOfScope("non_screen_phase"))),1,"{outcomes:?}");
            assert_eq!(outcome(projected,"screen",Err(Refusal::NotSelected)),1,"{outcomes:?}");
        }
        assert_eq!(outcomes.len(),6);
        let mut tampered=listed.clone();
        tampered["resume_sources"][0]["measurement_identity"]["signature"]=json!("0".repeat(64));
        assert_eq!(flattened_sources(Some("selected"),&current,&observed,
            Source{metadata:&tampered.to_string(),..selected},deadline),Err(Refusal::InvalidEvidence));
    }

    fn observed() -> CpuArtifacts<'static> {
        CpuArtifacts {
            model_sha256:"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            binary_sha256:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            context_capacity:524288,kv_precision:"q8_0",
        }
    }

    fn direct(current:&Value,prior:&Value,ids:&[u64],rows:&[StoredRow])
        -> Result<CompatibleRun,Refusal> {
        analyze_direct_cpu_run(Some("local-run"),&current.to_string(),&observed(),
            Source {run_id:"local-run",status:"completed",
                signature:"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
                metadata:&prior.to_string()},ids,rows,Instant::now()+Duration::from_secs(2))
    }

    #[test]
    fn direct_lookup_binds_artifacts_and_preserves_negative_attempts() {
        let (current,prior,row)=fixture();
        assert_eq!(verify_current_cpu(&current.to_string(),&observed()),Ok(()));
        let bad=CpuArtifacts {kv_precision:"f16",..observed()};
        assert_eq!(verify_current_cpu(&current.to_string(),&bad),Err(Refusal::Incompatible));
        let bad=CpuArtifacts {model_sha256:"different",..observed()};
        assert_eq!(verify_current_cpu(&current.to_string(),&bad),Err(Refusal::Incompatible));
        let (_,_,mut failed)=fixture();
        failed.status="unsafe".into();
        let (_,_,mut fixture_row)=fixture();
        fixture_row.category="fixture".into();
        let rows=[row,failed,fixture_row];
        let first=direct(&current,&prior,&[1,2,3],&rows).unwrap();
        let second=direct(&current,&prior,&[1,2,3],&rows).unwrap();
        assert_eq!(first.cells,second.cells);
        assert_eq!(first.cells.values().next().unwrap(),&vec![1]);
        assert_eq!(first.rejected_rows,2);
        assert_eq!(first.analysis.eligible_rows,1);
        assert!(first.analysis.hypothesis.is_none());
        assert!(first.direct_attempts.is_none());
        assert_eq!(first.analysis.state,"learning_attempts_incomplete");
        assert_eq!(rows[1].status,"unsafe");
    }

    #[test]
    fn direct_coverage_retains_distinct_negative_configuration_without_promotion() {
        let (mut current,mut prior,positive)=fixture();
        current["search_space"]["batch"]=json!([128,256]);
        prior["search_space"]["batch"]=current["search_space"]["batch"].clone();
        let (_,_,mut failed)=fixture();
        let mut config:Value=serde_json::from_str(&failed.config).unwrap();
        config["batch"]=json!(256);
        failed.config=config.to_string();
        failed.key=crate::canonical_json(&config).unwrap();
        failed.status="unsafe".into();
        failed.data=json!({"config":config,"physical_execution_started":true}).to_string();
        let mut rows=[positive,failed];
        let report=direct(&current,&prior,&[1,2],&rows).unwrap();
        let attempts=report.direct_attempts.unwrap();
        assert_eq!(attempts.len(),2);
        assert_eq!(attempts[1].experiment_id,2);
        assert_eq!(attempts[1].effective_configuration["batch"],json!(256));
        assert_eq!(report.cells.values().next().unwrap(),&vec![1]);
        assert_eq!(report.rejected_rows,1);
        let original = rows[1].data.clone();
        rows[1].data = original.replacen('{', r#"{"source":"fixture","source":"autoference","#, 1);
        let report=direct(&current,&prior,&[1,2],&rows).unwrap();
        assert!(report.direct_attempts.is_none());
        assert_eq!(report.analysis.state,"learning_attempts_incomplete");
        assert_eq!(report.rejected_rows,1);
        rows[1].data = original;
        rows[1].key="tampered".into();
        let report=direct(&current,&prior,&[1,2],&rows).unwrap();
        assert!(report.direct_attempts.is_none());
        assert_eq!(report.analysis.state,"learning_attempts_incomplete");
        assert!(report.analysis.evaluation.is_none()&&report.analysis.hypothesis.is_none());
    }

    #[test]
    fn direct_lookup_rejects_inherited_lineage_and_incomplete_attempts() {
        let (current,mut prior,row)=fixture();
        prior["resume_sources"]=json!([{"run_id":"another","experiment_ids":[9]}]);
        assert!(matches!(direct(&current,&prior,&[1],&[row]),Err(Refusal::Incompatible)));
        let (current,prior,mut row)=fixture();
        row.config="{".into();
        assert!(matches!(direct(&current,&prior,&[1],&[row]),Err(Refusal::InvalidEvidence)));
        let (mut current,prior,row)=fixture();
        current["search_space"]["batch"]=json!([128,256]);
        assert!(matches!(direct(&current,&prior,&[1],&[row]),Err(Refusal::Incompatible)));
        let (current,prior,row)=fixture();
        assert!(matches!(direct(&current,&prior,&[0],&[row]),Err(Refusal::InvalidEvidence)));
    }

    #[test]
    fn direct_lookup_checks_ids_even_for_negative_attempts() {
        let (current, prior, row) = fixture();
        let mut rows = [row];
        let last = i64::MAX as u64;
        let report = direct(&current, &prior, &[last], &rows).unwrap();
        assert_eq!(report.cells.values().next().unwrap(), &[last]);
        rows[0].status = "unsafe".into();
        assert!(matches!(direct(&current, &prior, &[last + 1], &rows), Err(Refusal::InvalidEvidence)));
    }

    #[test]
    fn flattened_sources_are_exact_nonrecursive_and_bound_to_original_identity() {
        let (current,mut prior,mut row)=fixture();
        prior["resume_sources"]=json!([{
            "run_id":"original","signature":"e".repeat(64),
            "measurement_identity":current["measurement_identity"],"experiment_ids":[9,7,i64::MAX]
        }]);
        let current_text=current.to_string();
        let prior_text=prior.to_string();
        let deadline=Instant::now()+Duration::from_secs(2);
        let selected=Source{run_id:"local-run",status:"completed",
            signature:"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            metadata:&prior_text};
        let sources=flattened_sources(Some("local-run"),&current_text,&observed(),selected,deadline).unwrap();
        assert_eq!(sources.len(),1);
        assert_eq!(sources[0].ids(),&[7,9,i64::MAX as u64]);
        let mut original=current.clone();
        original["session_id"]=json!("original");
        original["signature"]=json!("e".repeat(64));
        original["resume_sources"]=json!([{"run_id":"unrelated","experiment_ids":[99]}]);
        let original_text=original.to_string();
        row.signature="e".repeat(64);
        let source=Source{run_id:"original",status:"completed",signature:&row.signature,metadata:&original_text};
        assert_eq!(inherited_cpu_screen_cell(&current_text,&sources[0],source,
            Evidence{run_id:"original",experiment_id:7,row:&row},deadline).unwrap().experiment_id,7);
        assert_eq!(inherited_cpu_screen_cell(&current_text,&sources[0],source,
            Evidence{run_id:"original",experiment_id:99,row:&row},deadline),Err(Refusal::NotSelected));
        let mut malformed=prior;
        for ids in [json!([7,7]),json!([0]),json!([true]),json!([i64::MAX as u64+1])] {
            malformed["resume_sources"][0]["experiment_ids"]=ids;
            assert!(flattened_sources(Some("local-run"),&current_text,&observed(),
                Source{metadata:&malformed.to_string(),..selected},deadline).is_err());
        }
        malformed["resume_sources"][0]["experiment_ids"]=json!([7]);
        malformed["resume_sources"][0]["run_id"]=json!("local-run");
        assert!(flattened_sources(Some("local-run"),&current_text,&observed(),
            Source{metadata:&malformed.to_string(),..selected},deadline).is_err());
    }

    #[test]
    fn inherited_exclusion_requires_config_inside_source_domain() {
        let (current,mut prior,base)=fixture();
        prior["resume_sources"]=json!([{
            "run_id":"original","signature":"e".repeat(64),
            "measurement_identity":current["measurement_identity"],"experiment_ids":[7]
        }]);
        let current_text=current.to_string();
        let prior_text=prior.to_string();
        let deadline=Instant::now()+Duration::from_secs(2);
        let selected=Source{run_id:"local-run",status:"completed",
            signature:"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            metadata:&prior_text};
        let sources=flattened_sources(Some("local-run"),&current_text,&observed(),selected,deadline).unwrap();
        let mut original=current.clone();
        original["session_id"]=json!("original");
        original["signature"]=json!("e".repeat(64));
        original["search_space"]["batch"]=json!([128,256]);
        original["search_space"]["gpu_layers"]=json!([0,1]);
        let original_text=original.to_string();
        let row=|phase:&str,category:&str,edit:&dyn Fn(&mut Value)|{
            let mut config:Value=serde_json::from_str(&base.config).unwrap();
            edit(&mut config);
            let mut data:Value=serde_json::from_str(&base.data).unwrap();
            data["config"]=config.clone();
            let sample=data["screen"][0].clone();
            data["screen"]=json!([sample.clone(),sample]);
            StoredRow{signature:"e".repeat(64),phase:phase.into(),category:category.into(),
                status:"ok".into(),key:crate::canonical_json(&config).unwrap(),
                config:config.to_string(),data:data.to_string()}
        };
        let cell=|row:&StoredRow|inherited_cpu_screen_cell(&current_text,&sources[0],
            Source{run_id:"original",status:"completed",signature:&row.signature,metadata:&original_text},
            Evidence{run_id:"original",experiment_id:7,row},deadline);
        // Valid exclusions inside the recorded source domain.
        assert_eq!(cell(&row("reference","drift_check",&|_|{})),Err(Refusal::OutOfScope("non_screen_phase")));
        assert_eq!(cell(&row("screen","random",&|c|c["gpu_layers"]=json!(1))),
            Err(Refusal::OutOfScope("hybrid_execution")));
        // Same rows outside the source domain are stale lineage, not exclusions.
        assert_eq!(cell(&row("reference","drift_check",&|c|c["batch"]=json!(512))),Err(Refusal::InvalidEvidence));
        assert_eq!(cell(&row("screen","random",&|c|c["gpu_layers"]=json!(2))),Err(Refusal::InvalidEvidence));
        assert_eq!(cell(&row("screen","random",&|c|{c["gpu_layers"]=json!(1);c["batch"]=json!(512);})),
            Err(Refusal::InvalidEvidence));
    }

}
