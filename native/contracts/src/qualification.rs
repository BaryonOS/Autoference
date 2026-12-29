//! Conservative port of the existing v6 multi-context smoke qualification.
//! This is software evidence validation, not general model quality or admission.
use serde_json::Value;

const QUALITY: [&str; 7] = ["arithmetic","instruction","rust","logic","refactor","recall","tool_use"];
const METRICS: [&str; 4] = ["gen","prefill","ttft","wall"];
const WORKLOADS: [(u64,f64);3] = [(512,0.2),(2048,0.3),(8192,0.5)];

/// Structural key of an existing local index entry. Neither input authenticates its source.
pub fn local_profile_key(context: &str, evidence: &str) -> Option<String> {
    if context.len() != 64 || evidence.len() != 64 { return None; }
    let fields = serde_json::json!({
        "schema": "local-qualified-profile-v1", "context": context, "evidence": evidence
    });
    super::hash(&fields["context"])?;
    super::hash(&fields["evidence"])?;
    super::digest(&fields)
}

fn number(v:&Value)->Option<f64> {v.as_f64().filter(|n|n.is_finite())}
fn positive(v:&Value)->Option<f64> {number(v).filter(|n|*n>0.0)}
fn close(a:f64,b:f64)->bool {
    a.is_finite() && b.is_finite() && (a-b).abs() <= (1e-9*a.abs().max(b.abs())).max(1e-12)
}
fn median(mut values:Vec<f64>)->Option<f64> {
    if values.is_empty() || values.iter().any(|v|!v.is_finite()) {return None;}
    values.sort_by(f64::total_cmp);
    let mid=values.len()/2;
    let v=if values.len()%2==0 {(values[mid-1]+values[mid])/2.0} else {values[mid]};
    v.is_finite().then_some(v)
}
fn truthy(v:&Value)->bool {
    match v {
        Value::Null=>false,Value::Bool(b)=>*b,Value::Number(n)=>n.as_f64().is_some_and(|v|v!=0.0),
        Value::String(s)=>!s.is_empty(),Value::Array(a)=>!a.is_empty(),Value::Object(o)=>!o.is_empty(),
    }
}

/// A completed failing check is evidence. Missing, duplicate and unrun
/// checks cannot establish either a successful or a negative measurement.
pub fn quality_complete(row:&Value)->bool {
    let Some(items)=row["data"]["quality"].as_array() else {return false;};
    items.len()==QUALITY.len() && QUALITY.iter().all(|name|items.iter().any(|item|
        item["name"].as_str()==Some(*name) && matches!(item["status"].as_str(),Some("pass"|"fail"))))
}

pub fn quality_pass(row:&Value)->bool {
    quality_complete(row) && row["data"]["quality"].as_array().is_some_and(|items|
        items.iter().all(|item|item["status"]=="pass"))
}

pub fn valid_cold_request(sample:&Value,n:u64)->bool {
    valid_cold_counts(sample,n,64)
        && METRICS.iter().all(|k|positive(&sample[*k]).is_some())
}

fn valid_cold_counts(sample:&Value,n:u64,generated:u64)->bool {
    [("prompt_tokens",n),("total_prompt_tokens",n),("cached_tokens",0),
        ("generated_tokens",generated),("stream_token_count",generated)].into_iter().all(|(k,v)|sample[k].as_u64()==Some(v))
        && super::hash(&sample["token_ids_sha256"]).is_some()
}

/// Terminal supervision evidence, required independently of request success.
pub fn guard_valid(g:&Value)->bool {
    g["state"].as_str()==Some("stopped") && g["supervisor_valid"]==Value::Bool(true)
        && g["cleanup_confirmed"]==Value::Bool(true) && g["watchdog_returncode"].as_i64()==Some(0)
}

pub fn valid_screen_observation(row:&Value)->bool {
    let Some(phase)=row["phase"].as_str() else {return false;};
    if row["status"].as_str()!=Some("ok") || !matches!(phase,"reference"|"screen"|"verify"|"final") {return false;}
    let config=&row["config"];
    let data=&row["data"];
    let evidence=&data["evidence"];
    let Some(key)=super::canonical_json(config) else {return false;};
    if !config.is_object() || row["key"].as_str()!=Some(key.as_str()) || data["config"]!=*config || !guard_valid(&data["guard"]) {return false;}
    if !["context_verified","gpu_placement_verified","kv_precision_log_evidence","kv_placement_verified"]
        .iter().all(|k|evidence[*k]==Value::Bool(true)) || truthy(&evidence["runtime_mismatches"]) {return false;}
    if config["speculative"].as_str()==Some("draft-mtp") && evidence["mtp_acceptance_verified"]!=Value::Bool(true) {return false;}
    let Some(samples)=data["screen"].as_array() else {return false;};
    if samples.is_empty() || (phase!="screen" && samples.len()<2) || !samples.iter().all(|s|valid_cold_request(s,512)) {return false;}
    METRICS.iter().all(|k| {
        let values:Option<Vec<_>>=samples.iter().map(|s|positive(&s[*k])).collect();
        match (positive(&data["metrics"][*k]), values.and_then(median)) {
            (Some(reported),Some(expected))=>close(reported,expected),_=>false,
        }
    })
}

fn final_metrics(data:&Value)->Option<[f64;4]> {
    let samples:Vec<_>=data["screen"].as_array()?.iter().chain(data["long"].as_array()?.iter()).collect();
    let mut result=[0.0;4];
    for (n,w) in WORKLOADS {
        let group:Vec<_>=samples.iter().filter(|s|s["total_prompt_tokens"].as_u64()==Some(n)).collect();
        if group.is_empty() || (n==512 && group.len()<2) {return None;}
        for (i,key) in METRICS.iter().enumerate() {
            let vals:Option<Vec<_>>=group.iter().map(|s|positive(&s[*key])).collect();
            let m=median(vals?)?;
            result[i]+=w*if i<2 {m.ln()} else {m};
        }
    }
    for value in &mut result[..2] {*value=value.exp();}
    result.iter().all(|v|v.is_finite()&&*v>0.0).then_some(result)
}

/// Reproduces the local v6 final qualification gate for well-formed records.
/// Malformed or unsupported records fail closed. No activation authority.
pub fn final_validation_pass(row:&Value,reference:&Value)->bool {
    if row["phase"].as_str()!=Some("final") || !quality_pass(reference) || !quality_pass(row)
        || !valid_screen_observation(row) {return false;}
    let data=&row["data"];
    let Some(long)=data["long"].as_array() else {return false;};
    if ![2048,8192].iter().all(|n|long.iter().any(|m|valid_cold_request(m,*n))) ||
        !long.iter().all(|m|[2048,8192].iter().any(|n|valid_cold_request(m,*n))) {return false;}
    let Some(computed)=final_metrics(data) else {return false;};
    if !METRICS.iter().enumerate().all(|(i,k)|positive(&data["final_metrics"][*k]).is_some_and(|v|close(v,computed[i]))) {return false;}
    let Some(screen)=data["screen"].as_array() else {return false;};
    for k in ["gen","prefill"] {
        let values:Option<Vec<_>>=screen.iter().map(|s|positive(&s[k])).collect();
        let Some(values)=values else {return false;};
        let lo=values.iter().copied().fold(f64::INFINITY,f64::min);
        let hi=values.iter().copied().fold(f64::NEG_INFINITY,f64::max);
        let Some(spread)=data["spread"][k].as_array().filter(|a|a.len()==2) else {return false;};
        let Some(metric)=positive(&data["metrics"][k]) else {return false;};
        if !number(&spread[0]).is_some_and(|v|close(v,lo)) || !number(&spread[1]).is_some_and(|v|close(v,hi))
            || (hi-lo)/metric.max(0.001)>0.12 {return false;}
    }
    true
}

/// Local store admission requires both the primary reference and candidate
/// to pass their complete final checks. This is only the measurement gate:
/// source identity, provenance, scope, evidence digest and current environment
/// must still be independently validated.
pub fn qualified_pair(candidate:&Value,reference:&Value)->bool {
    final_validation_pass(reference,reference)&&final_validation_pass(candidate,reference)
}

/// Descriptive observed rate range, not a confidence interval or a qualified
/// profile. The reported point must agree with the fixed v6 final aggregate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObservedRateRange {
    pub score: f64,
    pub lower: f64,
    pub upper: f64,
}

/// Arithmetic parity with local_knowledge._bounds, after the existing
/// structural final gate. No identity, source digest, database, incumbent or
/// activation authority. In particular this is not general quality proof.
pub fn observed_rate_range(candidate: &Value, reference: &Value, objective: &str)
    -> Option<ObservedRateRange>
{
    if !matches!(objective, "gen" | "prefill" | "combined")
        || !qualified_pair(candidate, reference) { return None; }
    let data = &candidate["data"];
    let samples: Vec<_> = data["screen"].as_array()?.iter()
        .chain(data["long"].as_array()?.iter()).collect();
    let mut lower = [0.0; 2];
    let mut upper = [0.0; 2];
    for (n, weight) in WORKLOADS {
        for (i, key) in METRICS[..2].iter().enumerate() {
            let group: Vec<_> = samples.iter().filter(|s| valid_cold_request(s, n))
                .map(|s| positive(&s[*key])).collect::<Option<_>>()?;
            if group.is_empty() { return None; }
            let lo = group.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = group.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            lower[i] += weight * lo.ln();
            upper[i] += weight * hi.ln();
        }
    }
    let objective_value = |rates: [f64; 2]| -> Option<f64> {
        let v = match objective {
            "gen" => rates[0],
            "prefill" => rates[1],
            "combined" => (rates[0] * rates[1]).sqrt(),
            _ => return None,
        };
        (v.is_finite() && v > 0.0).then_some(v)
    };
    let score = objective_value([positive(&data["final_metrics"]["gen"])?,
        positive(&data["final_metrics"]["prefill"])?])?;
    // Refuse overflow or underflow rather than hiding it with min/max.
    let low = objective_value(lower.map(f64::exp))?;
    let high = objective_value(upper.map(f64::exp))?;
    Some(ObservedRateRange { score, lower: score.min(low), upper: score.max(high) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn observed_range_matches_shared_python_vector() {
        let v: Value = serde_json::from_str(include_str!("../tests/fixtures/o05_1_observed_ranges.json")).unwrap();
        let row = &v["row"];
        for objective in ["gen", "prefill", "combined"] {
            let r = observed_rate_range(row, row, objective).unwrap();
            let expected = v["expected"][objective].as_array().unwrap();
            for (actual, want) in [r.score, r.lower, r.upper].into_iter().zip(expected) {
                assert!(close(actual, want.as_f64().unwrap()));
            }
            assert!(r.lower < r.score && r.score < r.upper);
        }
        assert!(observed_rate_range(row, row, "ttft").is_none());
        let mut bad = row.clone();
        bad["data"]["long"].as_array_mut().unwrap().truncate(2);
        assert!(observed_rate_range(&bad, row, "gen").is_none());
        let mut bad = row.clone();
        bad["data"]["final_metrics"]["gen"] = json!(999.0);
        assert!(observed_rate_range(&bad, row, "gen").is_none());
        let mut bad = row.clone();
        bad["data"]["quality"][0]["status"] = json!("fail");
        assert!(observed_rate_range(row, &bad, "gen").is_none());
    }
    #[test]
    fn refuses_empty_or_malformed_records() {
        for v in [Value::Null,json!({}),json!({"data":{"quality":[null]}}),json!({"data":{"guard":{"state":"stopped"}}})] {
            assert!(!qualified_pair(&v,&v));
        }
    }
}

/// Inference-specific v6 workload planning; no runtime authority.
pub mod v6_workload;

/// Bounded v6 measurement arithmetic; not guard or quality evidence.
pub mod v6_measurement;

/// Repeated v6 prefix-cache workload, identity and manifest; no runtime authority.
pub mod v6_repetition;
