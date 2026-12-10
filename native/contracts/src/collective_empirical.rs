//! Offline structural validation of the hosted empirical preview v1.
//!
//! A parsed record is a syntactically valid claim, not verified evidence.
//! Registry resolution, provenance, privacy, qualification, and authorization
//! remain separate. No transport, projection, or execution authority.
use serde_json::{json, Value};

pub const SCHEMA: &str = "collective-empirical-preview-v1";
const MAX_BYTES: usize = 4096;
const MAX_METRIC: u64 = 9_007_199_254_740_991;
const COMBINED_SCREEN: &str = "inference-combined-screen-max-v1";
const V6_REQUIRED: &[&str] = &[
    "affinity", "threads", "threads_batch", "batch", "ubatch", "flash", "repack",
    "gpu_layers", "kv_offload", "load_mode",
];
const V6_OPTIONAL: &[&str] = &[
    "poll", "poll_batch", "cpu_moe", "n_cpu_moe", "moe_cache", "host_buffer",
    "op_offload", "lazy_mode", "speculative", "draft_max", "draft_ubatch",
    "draft_threads",
];

fn exact(v: &Value, keys: &[&str]) -> Option<()> {
    let o = v.as_object()?;
    (o.len() == keys.len() && keys.iter().all(|k| o.contains_key(*k))).then_some(())
}
fn one(v: &Value, choices: &[&str]) -> bool {
    v.as_str().is_some_and(|s| choices.contains(&s))
}
fn number(v: &Value, lo: u64, hi: u64) -> Option<u64> {
    v.as_u64().filter(|n| lo <= *n && *n <= hi)
}
fn hex(v: &Value, len: usize) -> bool {
    v.as_str().is_some_and(|s| s.len() == len &&
        s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
fn need(ok: bool) -> Option<()> {
    ok.then_some(())
}
fn rate_component(v: &Value, unit: &str) -> Option<()> {
    exact(v, &["unit", "value", "uncertainty"])?;
    need(v["unit"] == unit)?;
    number(&v["value"], 1, MAX_METRIC)?;
    if !v["uncertainty"].is_null() {
        number(&v["uncertainty"], 0, MAX_METRIC)?;
    }
    Some(())
}

fn v6_screen(c: &Value, p: &Value, threads: u64, vram: u64) -> Option<()> {
    let i = &c["inference"];
    need(i["prompt_tokens"].as_u64() == Some(512)
        && i["generated_tokens"].as_u64() == Some(64)
        && hex(&i["parameter_set_sha256"], 64))?;
    let fields = i["parameter_fields"].as_array()?;
    need(fields.len() <= V6_REQUIRED.len() + V6_OPTIONAL.len())?;
    let fields: Vec<&str> = fields.iter().map(Value::as_str).collect::<Option<_>>()?;
    need(fields.windows(2).all(|pair| pair[0] < pair[1])
        && V6_REQUIRED.iter().all(|k| fields.contains(k))
        && fields.iter().all(|k| V6_REQUIRED.contains(k) || V6_OPTIONAL.contains(k)))?;
    exact(p, &fields)?;
    let has = |k: &str| p.get(k).is_some();
    let x = &i["execution"];
    exact(x, &["kind", "accelerator_class_sha256", "link_class_sha256"])?;
    match x["kind"].as_str()? {
        "cpu" => need(x["accelerator_class_sha256"].is_null()
            && x["link_class_sha256"].is_null()
            && p["gpu_layers"].as_u64() == Some(0)
            && p["kv_offload"].as_bool() == Some(false)
            && ["cpu_moe", "n_cpu_moe", "moe_cache", "host_buffer"].iter()
                .all(|k| !has(k)))?,
        "gpu" => need(c["hardware"]["accelerator"] == "discrete-gpu"
            && hex(&x["accelerator_class_sha256"], 64)
            && hex(&x["link_class_sha256"], 64)
            && number(&p["gpu_layers"], 1, 65536).is_some())?,
        _ => return None,
    }
    let affinity = &p["affinity"];
    exact(affinity, &["scope", "cache_class_sha256"])?;
    match affinity["scope"].as_str()? {
        "all" | "physical" => need(affinity["cache_class_sha256"].is_null())?,
        "l3-all" | "l3-physical" => need(hex(&affinity["cache_class_sha256"], 64))?,
        _ => return None,
    }
    number(&p["threads_batch"], 1, threads)?;
    need(one(&p["flash"], &["on", "off", "auto"])
        && (i["kv_precision"] != "q8_0" || p["flash"] == "on")
        && p["repack"].is_boolean()
        && one(&p["load_mode"], &["mmap", "none", "dio"]))?;
    need(["poll", "poll_batch"].iter().all(|k| !has(k)
        || matches!(p[*k].as_u64(), Some(0 | 25 | 50))))?;
    need(["cpu_moe", "host_buffer", "op_offload"].iter()
        .all(|k| !has(k) || p[*k].is_boolean()))?;
    if has("n_cpu_moe") {
        let n = number(&p["n_cpu_moe"], 0, 65536)?;
        need(p["cpu_moe"].as_bool() != Some(true) || n == 0)?;
    }
    if has("moe_cache") {
        let cache = number(&p["moe_cache"], 0, vram)?;
        need(has("cpu_moe") && (p["cpu_moe"].as_bool() == Some(true) || cache == 0))?;
    }
    if has("lazy_mode") {
        need(one(&p["lazy_mode"], &["off", "auto", "on"])
            && (p["load_mode"] == "mmap" || p["lazy_mode"] == "off"))?;
    }
    if has("speculative") {
        need(one(&p["speculative"], &["none", "draft-mtp"]))?;
        let draft = p["speculative"] == "draft-mtp";
        let max = number(&p["draft_max"], 1, 32)?;
        need(draft || max == 1)?;
        if has("draft_ubatch") {
            if draft {
                number(&p["draft_ubatch"], 32, p["ubatch"].as_u64()?)?;
            } else {
                need(p["draft_ubatch"].as_u64() == Some(32))?;
            }
        }
        if has("draft_threads") {
            if draft {
                number(&p["draft_threads"], 1, threads)?;
            } else {
                need(p["draft_threads"].as_u64() == Some(0))?;
            }
        }
    } else {
        need(["draft_max", "draft_ubatch", "draft_threads"].iter().all(|k| !has(k)))?;
    }
    Some(())
}

fn validate(row: &Value) -> Option<()> {
    exact(row, &["schema", "source", "context", "parameters", "attempt"])?;
    need(row["schema"] == SCHEMA && row["source"] == "autoference")?;
    let (c, p, a) = (&row["context"], &row["parameters"], &row["attempt"]);
    exact(c, &["domain", "hardware", "environment", "workload", "inference"])?;
    let domain = c["domain"].as_str()?;
    need(matches!(domain, "cpu-compute" | "ai-inference" | "policy-transition"))?;
    let ai = domain == "ai-inference";
    let transition = domain == "policy-transition";
    let i = &c["inference"];
    let v6 = ai && i["schema"] == "inference-v6-screen-v1";
    let (h, e, w) = (&c["hardware"], &c["environment"], &c["workload"]);
    exact(h, &["cpu_isa", "cores", "threads", "memory_mib", "accelerator", "vram_mib"])?;
    need(one(&h["cpu_isa"], &["x86_64", "aarch64", "riscv64"])
        && one(&h["accelerator"], &["none", "integrated-gpu", "discrete-gpu"]))?;
    let cores = number(&h["cores"], 1, 65536)?;
    let threads = number(&h["threads"], cores, 65536)?;
    let memory = number(&h["memory_mib"], 1, 1_073_741_824)?;
    let vram = number(&h["vram_mib"], 0, 1_073_741_824)?;
    need((h["accelerator"] != "none" || vram == 0)
        && (h["accelerator"] != "discrete-gpu" || vram > 0))?;
    exact(e, &["platform", "runtime", "execution_class", "build_sha256", "compatibility_sha256"])?;
    need(one(&e["platform"], &["linux", "windows", "macos", "baryonos"])
        && one(&e["execution_class"], &["bare-metal", "virtual-machine"])
        && hex(&e["build_sha256"], 64) && hex(&e["compatibility_sha256"], 64))?;
    exact(w, &["scenario_sha256", "protocol_sha256", "objective"])?;
    need(hex(&w["scenario_sha256"], 64) && hex(&w["protocol_sha256"], 64))?;
    let objective = w["objective"].as_str()?;
    let unit = match (domain, objective) {
        ("cpu-compute", "throughput-max-v1") => Some("operations_per_second_milli"),
        ("ai-inference", "inference-decode-max-v1") => Some("generated_tokens_per_second_milli"),
        ("ai-inference", "inference-prefill-max-v1") => Some("prompt_tokens_per_second_milli"),
        ("ai-inference", COMBINED_SCREEN) if v6 => None,
        ("policy-transition", "transition-settling-min-v1") => Some("settling_time_ms"),
        _ => return None,
    };
    if ai {
        if v6 {
            exact(i, &["schema", "public_model_sha256", "context_capacity", "prompt_tokens",
                "generated_tokens", "kv_precision", "execution", "parameter_set_sha256",
                "parameter_fields"])?;
        } else {
            exact(i, &["schema", "public_model_sha256", "context_capacity", "prompt_tokens",
                "generated_tokens", "kv_precision"])?;
            exact(p, &["threads", "batch", "ubatch", "gpu_layers", "kv_offload"])?;
        }
        need((v6 || i["schema"] == "inference-preview-v1")
            && e["runtime"] == "llama-cpp" && hex(&i["public_model_sha256"], 64)
            && one(&i["kv_precision"], &["q8_0", "f16"]))?;
        let capacity = number(&i["context_capacity"], 524288, 16777216)?;
        let prompt = number(&i["prompt_tokens"], 1, capacity)?;
        number(&i["generated_tokens"], 1, capacity - prompt)?;
        number(&p["threads"], 1, threads)?;
        let batch = number(&p["batch"], 1, capacity)?;
        number(&p["ubatch"], 1, batch)?;
        let gpu = number(&p["gpu_layers"], 0, 65536)?;
        let offload = p["kv_offload"].as_bool()?;
        need((gpu != 0 || !offload) && (h["accelerator"] != "none" || gpu == 0))?;
        if v6 {
            v6_screen(c, p, threads, vram)?;
        }
    } else {
        need(i.is_null() && e["runtime"] == "owned-generated")?;
        if transition {
            let policy = &p["policy"];
            exact(policy, &["scope", "mode", "definition_sha256"])?;
            need(policy["scope"] == "owned-generated-workload"
                && hex(&policy["definition_sha256"], 64))?;
            match policy["mode"].as_str()? {
                "static" => exact(p, &["policy"])?,
                "threshold" | "predictive" => {
                    exact(p, &["policy", "sample_interval_ms", "min_residence_ms",
                        "hysteresis_milli"])?;
                    let sample = number(&p["sample_interval_ms"], 1, 3600000)?;
                    number(&p["min_residence_ms"], sample, 3600000)?;
                    number(&p["hysteresis_milli"], 0, 1000)?;
                }
                _ => return None,
            }
        } else {
            exact(p, &["workers", "working_set_kib"])?;
            number(&p["workers"], 1, threads)?;
            number(&p["working_set_kib"], 1, memory * 1024)?;
        }
    }

    let mut attempt_fields = vec!["purpose", "ordinal", "status", "reason", "safety",
        "quality", "metric", "occupancy", "release_commit", "evidence_sha256"];
    if let Some(reference) = a.get("public_scenario_content") {
        attempt_fields.push("public_scenario_content");
        // Declared reference only, never raw local scenario content or proof.
        exact(reference, &["schema", "sha256"])?;
        need(reference["schema"] == "workload-scenario-content-v1"
            && hex(&reference["sha256"], 64))?;
    }
    exact(a, &attempt_fields)?;
    match a["purpose"].as_str()? {
        "exploration" => number(&a["ordinal"], 0, 0)?,
        "reference" | "confirmatory" | "drift" => number(&a["ordinal"], 1, 65535)?,
        _ => return None,
    };
    need(hex(&a["release_commit"], 40)
        && one(&a["safety"], &["passed", "failed", "unknown"])
        && one(&a["quality"], &["passed", "failed", "unknown"]))?;
    let status = a["status"].as_str()?;
    let reason = &a["reason"];
    need(match status {
        "unknown" => reason == "not_run",
        "failed" => one(reason, &["execution_error", "measurement_invalid", "cleanup_unverified"]),
        "aborted" => one(reason, &["deadline", "safety_stop", "user_stop", "contaminated"]),
        "rejected" => one(reason, &["unsupported", "resource_refusal", "protocol_mismatch"]),
        "screened" | "qualified" => reason.is_null(),
        "unqualified" => reason == "quality_failed",
        _ => false,
    })?;
    if status == "unknown" {
        need(a["safety"] == "unknown" && a["quality"] == "unknown"
            && a["evidence_sha256"].is_null())?;
    } else {
        need(hex(&a["evidence_sha256"], 64))?;
    }
    let measured = matches!(status, "screened" | "unqualified" | "qualified");
    need(!v6 || !measured || status == "screened")?;
    if measured {
        let quality = match status {
            "qualified" => "passed",
            "unqualified" => "failed",
            _ => "unknown",
        };
        need(a["safety"] == "passed" && a["quality"] == quality)?;
        let m = &a["metric"];
        if let Some(unit) = unit {
            exact(m, &["unit", "value", "samples", "uncertainty"])?;
            need(m["unit"] == unit)?;
            number(&m["value"], if transition { 0 } else { 1 }, MAX_METRIC)?;
            number(&m["samples"], 1, 65535)?;
            if !m["uncertainty"].is_null() {
                number(&m["uncertainty"], 0, MAX_METRIC)?;
            }
        } else {
            // Same-screen rate components, not a derived score or final gate.
            exact(m, &["kind", "samples", "decode", "prefill"])?;
            need(m["kind"] == "v6-cold-screen-rate-pair-v1")?;
            number(&m["samples"], 1, 65535)?;
            rate_component(&m["decode"], "generated_tokens_per_second_milli")?;
            rate_component(&m["prefill"], "prompt_tokens_per_second_milli")?;
        }
        let o = &a["occupancy"];
        if ai {
            if v6 {
                exact(o, &["prompt_tokens", "generated_tokens", "total_prompt_tokens",
                    "cached_tokens", "stream_token_count"])?;
                need(o["total_prompt_tokens"].as_u64() == Some(512)
                    && o["cached_tokens"].as_u64() == Some(0)
                    && o["stream_token_count"].as_u64() == Some(64))?;
            } else {
                exact(o, &["prompt_tokens", "generated_tokens"])?;
            }
            need(o["prompt_tokens"] == i["prompt_tokens"]
                && o["generated_tokens"] == i["generated_tokens"])?;
        } else {
            need(o.is_null())?;
        }
    } else {
        need(a["metric"].is_null() && a["occupancy"].is_null() && a["quality"] == "unknown")?;
        need(status != "rejected" || a["safety"] == "unknown")?;
        need(reason != "safety_stop" || a["safety"] == "failed")?;
        need(reason != "cleanup_unverified" || a["safety"] != "passed")?;
    }
    Some(())
}

/// Structurally checked, still unverified empirical-format content.
pub struct UnverifiedPreview(Value);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewIdentities {
    pub context: String,
    pub cell: String,
    pub record: String,
}

impl UnverifiedPreview {
    /// Accept only bounded, byte-exact canonical JSON. Re-encoding rejects
    /// duplicate keys, alternate number syntax, escapes, and trailing data.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return None;
        }
        let row: Value = serde_json::from_slice(bytes).ok()?;
        validate(&row)?;
        need(super::canonical_json(&row)?.as_bytes() == bytes)?;
        Some(Self(row))
    }

    /// Content references only; not admission keys, receipts or device identities.
    pub fn identities(&self) -> Option<PreviewIdentities> {
        let row = &self.0;
        let context = &row["context"];
        let parameters = &row["parameters"];
        Some(PreviewIdentities {
            context: super::digest(&json!({"schema": SCHEMA, "kind": "context", "context": context}))?,
            cell: super::digest(&json!({"schema": SCHEMA, "kind": "cell",
                "context": context, "parameters": parameters}))?,
            record: super::digest(&json!({"schema": SCHEMA, "kind": "record", "record": row}))?,
        })
    }
}
