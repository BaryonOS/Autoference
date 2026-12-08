//! O02.2: bounded CPU-only compatibility projection for a single explicitly
//! selected trusted engine record. No database access, consent minting, runtime
//! admission, scheduling, training, promotion or contribution authority.
use super::{synthetic, valid_domain, StoredRow, MAX_FIELD};
use crate::{identity_consistent, local_exploration_key, project_configuration, qualification};
use serde_json::{json, Value};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    NotSelected,
    Deadline,
    Limit,
    Incompatible,
    InvalidEvidence,
}

/// Metadata and linkage must come from the trusted local engine snapshot.
/// The selected run is supplied by the separately authorized caller, not
/// inferred from historical recency, renderer data or remote advice.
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

fn known_origin(v: &Value) -> bool {
    v.is_object() && !synthetic(v)
        && match v.get("source") {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s == "autoference",
            _ => false,
        }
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
    let row = evidence.row;
    if [current_metadata, source.metadata, row.config.as_str(), row.data.as_str(),
        row.key.as_str()].iter().any(|field| field.len() > MAX_FIELD)
        || [source.signature, row.signature.as_str(), row.status.as_str(),
            row.phase.as_str(), row.category.as_str()].iter().any(|field| field.len() > 128)
    {
        return Err(Refusal::Limit);
    }
    if source.status != "completed" || evidence.run_id != source.run_id
        || evidence.experiment_id == 0 || row.signature != source.signature
        || crate::hash(&json!(source.signature)).is_none()
    {
        return Err(Refusal::InvalidEvidence);
    }
    let current: Value = serde_json::from_str(current_metadata)
        .map_err(|_| Refusal::Incompatible)?;
    let prior: Value = serde_json::from_str(source.metadata)
        .map_err(|_| Refusal::InvalidEvidence)?;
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
    // Explicitly narrow: exclude reference/final timing, failed attempts,
    // unknown or external categories, and all hybrid execution in this slice.
    if row.phase != "screen" || row.status != "ok"
        || !matches!(row.category.as_str(), "exploit" | "interaction" | "novelty" | "random")
    {
        return Err(Refusal::InvalidEvidence);
    }
    let config: Value = serde_json::from_str(&row.config)
        .map_err(|_| Refusal::InvalidEvidence)?;
    let data: Value = serde_json::from_str(&row.data)
        .map_err(|_| Refusal::InvalidEvidence)?;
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
        data["guard"]["cleanup_confirmed"] = json!(false);
        row.data = data.to_string();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
        row.data = "{".into();
        assert_eq!(check(Some("local-run"),&current,&prior,&row),Err(Refusal::InvalidEvidence));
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
    }
}
