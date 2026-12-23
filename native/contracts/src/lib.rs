//! Native port of the existing local scientific identity contracts.
//! No activation, admission, experiment scheduling or contribution authority.
#![forbid(unsafe_code)]
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write;

mod projection;
pub mod qualification;
pub mod reference_quality;
pub mod file_identity;
pub mod collective_fixture;
pub mod collective_empirical;
pub mod historical_learning;
pub use projection::{normalize_configuration, project_configuration};

const MAX_CANONICAL: usize = 8 * 1024 * 1024;
const V2: &str = "measurement-identity-v2";
const V1: &str = "measurement-identity-v1";
const PROTOCOL: &str = "native-sse-cold512-gen64-v6-evidence-log4";

fn string(value: &str, out: &mut String) -> Option<()> {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x20'..='\x7e' => out.push(c),
            _ => {
                let mut units = [0; 2];
                for unit in c.encode_utf16(&mut units) {
                    write!(out, "\\u{unit:04x}").ok()?;
                }
            }
        }
        if out.len() > MAX_CANONICAL { return None; }
    }
    out.push('"');
    Some(())
}

fn append(value: &Value, out: &mut String, depth: usize) -> Option<()> {
    if depth > 64 || out.len() > MAX_CANONICAL { return None; }
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(v) => out.push_str(if *v {"true"} else {"false"}),
        Value::Number(v) => {
            // Existing manifest/configuration identity fields are integers,
            // strings, booleans, null and containers. Float spelling in Python
            // and Rust can differ; abstain rather than invent a new digest.
            if let Some(n) = v.as_i64() { write!(out,"{n}").ok()?; }
            else if let Some(n) = v.as_u64() { write!(out,"{n}").ok()?; }
            else { return None; }
        }
        Value::String(v) => string(v,out)?,
        Value::Array(values) => {
            out.push('[');
            for (i,v) in values.iter().enumerate() {
                if i != 0 {out.push(',');}
                append(v,out,depth+1)?;
            }
            out.push(']');
        }
        Value::Object(values) => {
            out.push('{');
            let mut keys: Vec<_> = values.keys().collect();
            keys.sort_unstable();
            for (i,key) in keys.into_iter().enumerate() {
                if i != 0 {out.push(',');}
                string(key,out)?;
                out.push(':');
                append(values.get(key)?,out,depth+1)?;
            }
            out.push('}');
        }
    }
    (out.len() <= MAX_CANONICAL).then_some(())
}

/// Reproduce Python json.dumps(sort_keys=True,separators=(',',':'),
/// ensure_ascii=True) for supported integer-only JSON; abstain otherwise.
pub fn canonical_json(value: &Value) -> Option<String> {
    let mut out = String::new();
    append(value,&mut out,0)?;
    Some(out)
}

pub fn digest(value: &Value) -> Option<String> {
    let bytes = Sha256::digest(canonical_json(value)?.as_bytes());
    let mut result = String::with_capacity(64);
    for b in bytes { write!(result,"{b:02x}").ok()?; }
    Some(result)
}

fn nonempty(v: &Value) -> Option<&str> {
    v.as_str().filter(|s|!s.is_empty())
}
fn hash(v: &Value) -> Option<&str> {
    nonempty(v).filter(|s|s.len()==64 && s.bytes().all(|b|b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
fn positive(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n|*n>0)
}
fn select(value: &Value, fields: &[&str]) -> Option<Value> {
    value.as_object()?;
    Some(Value::Object(fields.iter().map(|name|((*name).to_owned(),value.get(*name).cloned().unwrap_or(Value::Null))).collect()))
}

fn stable_cpu(info: &str) -> Option<Value> {
    // Limit this port to the normal Linux cpuinfo text representation;
    // ambiguous Unicode line/space rules must never silently change identity.
    if !info.is_ascii() || info.chars().any(|c|c.is_control() && !matches!(c,'\n'|'\r'|'\t')) {return None;}
    const FIELDS: &[&str] = &["vendor_id","cpu family","model","model name","stepping","microcode",
        "flags","bugs","cache size","clflush size","address sizes","CPU implementer","CPU architecture",
        "CPU variant","CPU part","CPU revision","Features"];
    let mut fields = Map::new();
    for line in info.split(['\r','\n']) {
        let Some((name,value)) = line.split_once(':') else {continue;};
        let name = name.trim();
        if !FIELDS.contains(&name) {continue;}
        let value = if matches!(name,"flags"|"bugs"|"Features") {
            let mut words: Vec<_> = value.split_whitespace().collect();
            words.sort_unstable(); words.join(" ")
        } else {value.trim().to_owned()};
        fields.insert(name.to_owned(),Value::String(value));
    }
    if !fields.contains_key("model name") && !fields.contains_key("CPU part") {return None;}
    Some(Value::Object(fields))
}

pub fn measurement_identity(meta: &Value, legacy: bool) -> Option<Value> {
    let version = nonempty(meta.get("version")?)?;
    if !matches!(version,"0.1.7"|"0.1.8"|"0.1.9") {return None;}
    let model = hash(meta.get("model")?.get("sha256")?)?;
    let binary = hash(meta.get("server_sha256")?)?;
    let context = positive(meta.get("context")?)?;
    if context < 524288 {return None;}
    let precision = nonempty(meta.get("kv_cache")?)?;
    let protocol = nonempty(meta.get("protocol")?)?;
    if !matches!(precision,"q8_0"|"f16") || protocol != format!("{PROTOCOL}-{precision}") {return None;}
    let hw = meta.get("hardware")?;
    let platform = meta.get("platform_inventory")?;
    let snap = meta.get("initial_telemetry")?;
    let cpu = stable_cpu(nonempty(hw.get("cpuinfo")?)?)?;
    if hw.get("affinity")?.as_object()?.is_empty() || hw.get("cores")?.as_array()?.is_empty() {return None;}
    let kernel = nonempty(platform.get("kernel")?)?;
    let os_release = nonempty(platform.get("os_release")?)?;
    let server = nonempty(meta.get("server_version")?)?;
    let mem_total = positive(snap.get("mem_total")?)?;
    let mut devices = Vec::new();
    for gpu in snap.get("gpus")?.as_array()? {
        for field in ["pci","vendor","device"] {nonempty(gpu.get(field)?)?;}
        let fields: &[&str] = if legacy {
            &["pci","vendor","device","driver","vram_total","link_width","link_speed"]
        } else { &["pci","vendor","device","driver","vram_total"] };
        devices.push(select(gpu,fields)?);
    }
    devices.sort_by(|a,b|a["pci"].as_str().cmp(&b["pci"].as_str()));
    let mut hardware = json!({"cpu":cpu,"affinity":hw.get("affinity")?,"cores":hw.get("cores")?,
        "l3":hw.get("l3")?,"memory_total_bytes":mem_total,"gpus":devices});
    if legacy {
        let gpu = meta.get("safe_gpu")?;
        let mapped = if gpu.is_null() {Value::Null} else {
            for field in ["engine_device","pci","driver"] {nonempty(gpu.get(field)?)?;}
            select(gpu,&["pci","engine_device","driver"])?
        };
        hardware.as_object_mut()?.insert("mapped_gpu".to_owned(),mapped);
    }
    let empty = json!({});
    let parts = json!({
        "model":{"sha256":model},
        "engine":{"binary_sha256":binary,"version":server,"build_options":platform.get("cmake_options").unwrap_or(&empty)},
        "hardware":hardware,
        "environment":{"kernel":kernel,"os_release":os_release},
        "workload":{"protocol":protocol,"context_capacity":context,"screen_prompt_tokens":512,
            "generated_tokens":64,"cache":"cold","kv_precision":precision,
            "evidence_logging":meta.get("runtime_evidence_logging")?}
    });
    let mut components = Map::new();
    for (name,value) in parts.as_object()? {
        components.insert(name.clone(),Value::String(digest(value)?));
    }
    let schema = if legacy {V1} else {V2};
    let components = Value::Object(components);
    Some(json!({"schema":schema,"signature":digest(&json!([schema,&components]))?,"components":components}))
}

/// Legacy v1 signatures are checked exactly without modifying source records.
pub fn identity_consistent(meta: &Value) -> Option<Value> {
    let current = measurement_identity(meta,false)?;
    if let Some(stored) = meta.get("measurement_identity").filter(|v|!v.is_null()) {
        let legacy;
        let expected = if stored.get("schema").and_then(Value::as_str)==Some(V1) {
            legacy = measurement_identity(meta,true)?; &legacy
        } else {&current};
        if canonical_json(stored)? != canonical_json(expected)? {return None;}
    }
    Some(current)
}

pub fn gpu_execution_identity(gpu: &Value) -> Option<Value> {
    let keys = ["pci","vendor","device","driver","engine_device"];
    for field in keys {nonempty(gpu.get(field)?)?;}
    positive(gpu.get("vram_total")?)?;
    let mut result = select(gpu,&keys)?;
    let fields = result.as_object_mut()?;
    fields.insert("schema".to_owned(),json!("gpu-execution-identity-v1"));
    fields.insert("vram_total".to_owned(),gpu.get("vram_total")?.clone());
    fields.insert("device_local_verified".to_owned(),json!(gpu.get("device_local_verified")==Some(&Value::Bool(true))));
    Some(result)
}
fn gpu_link(gpu: &Value) -> Option<Value> {
    for k in ["link_width","link_speed"] {nonempty(gpu.get(k)?)?;}
    select(gpu,&["link_width","link_speed"])
}

/// Local-only v6 cold-screen key; not a collective or device identifier.
/// The caller must provide an independently established current domain.
pub fn local_exploration_key(meta: &Value, config: &Value, space: &Value, bounds: &Value,
    topology: &Value, objective: &str) -> Option<String> {
    if !matches!(objective,"gen"|"prefill"|"combined") {return None;}
    let identity = identity_consistent(meta)?;
    let mut effective = project_configuration(config,space,bounds,topology)?;
    let execution = if projection::cpu_configuration(&effective) {
        for (field,_) in projection::neutral_fields() {effective.as_object_mut()?.remove(field);}
        json!({"kind":"cpu"})
    } else if positive(effective.get("gpu_layers")?).is_some() {
        let gpu = meta.get("discovered_gpu").or_else(||meta.get("safe_gpu"))?;
        json!({"kind":"gpu","mapping":gpu_execution_identity(gpu)?,"link":gpu_link(gpu)?})
    } else {return None;};
    let schema = "local-exploration-v1";
    Some(format!("{schema}:{}",digest(&json!({"schema":schema,"measurement":identity.get("signature")?,
        "execution":execution,"objective":objective,"workload":"v6-cold-screen-512-64","effective":effective}))?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonicalization_is_ascii_sorted_and_abstains_on_float() {
        assert_eq!(canonical_json(&json!({"z":"é😀","a":"\n\x7f"})).as_deref(),
            Some(r#"{"a":"\n\u007f","z":"\u00e9\ud83d\ude00"}"#));
        assert!(canonical_json(&json!(1.0)).is_none());
        assert_eq!(digest(&json!({})).as_deref(),Some("44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"));
    }

    #[test]
    fn normalizer_abstains_on_malformed_fields() {
        let topology = json!({"affinity":{"all":[0,1],"none":[]}});
        let base = json!({"affinity":"all","threads":2,"threads_batch":2,"batch":64,
            "ubatch":32,"gpu_layers":0});
        assert!(normalize_configuration(&base, &topology).is_some());
        for (field, value) in [("affinity", json!("none")), ("affinity", json!("other")),
            ("gpu_layers", json!(-1)), ("gpu_layers", json!(false)),
            ("load_mode", Value::Null), ("speculative", Value::Null)] {
            let mut config = base.clone();
            config[field] = value;
            assert_eq!(normalize_configuration(&config, &topology), None, "{config}");
        }
        let mut gpu = base;
        gpu["gpu_layers"] = json!(1);
        assert!(normalize_configuration(&gpu, &topology).is_some());
        gpu["cpu_moe"] = json!(1);
        assert_eq!(normalize_configuration(&gpu, &topology), None);
    }

    #[test]
    #[ignore = "requires independently generated Python contract fixtures"]
    fn matches_python_contract_vectors() {
        let path = std::env::var_os("AUTOFERENCE_IDENTITY_VECTORS").unwrap();
        let data: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for case in data["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let meta = &case["meta"];
            assert_eq!(measurement_identity(meta,false).unwrap_or(Value::Null),case["v2"],"{name}: v2");
            assert_eq!(measurement_identity(meta,true).unwrap_or(Value::Null),case["v1"],"{name}: v1");
            assert_eq!(identity_consistent(meta).unwrap_or(Value::Null),case["consistent"],"{name}: consistent");
            assert_eq!(project_configuration(&case["config"],&case["space"],&case["bounds"],&case["topology"])
                .unwrap_or(Value::Null),case["projected"],"{name}: projection");
            let key = local_exploration_key(meta,&case["config"],&case["space"],&case["bounds"],&case["topology"],case["objective"].as_str().unwrap());
            assert_eq!(key.as_deref(),case["key"].as_str(),"{name}: key");
        }
        let normalization = data["normalization"].as_array().unwrap();
        assert!(!normalization.is_empty());
        for case in normalization {
            assert_eq!(normalize_configuration(&case["config"],&case["topology"]).unwrap_or(Value::Null),
                case["normalized"],"{}: normalization",case["name"]);
        }
        for case in data["qualification"].as_array().unwrap() {
            let name=case["name"].as_str().unwrap();
            let row=&case["candidate"];
            let reference=&case["reference"];
            assert_eq!(qualification::quality_pass(row),case["quality"].as_bool().unwrap(),"{name}: quality");
            assert_eq!(qualification::valid_screen_observation(row),case["screen"].as_bool().unwrap(),"{name}: screen");
            assert_eq!(qualification::final_validation_pass(row,reference),case["final"].as_bool().unwrap(),"{name}: final");
            assert_eq!(qualification::qualified_pair(row,reference),case["pair"].as_bool().unwrap(),"{name}: pair");
        }
        for case in data["digests"].as_array().unwrap() {
            assert_eq!(canonical_json(&case["value"]).as_deref(),case["canonical"].as_str());
            assert_eq!(digest(&case["value"]).as_deref(),case["sha256"].as_str());
        }
    }
}
