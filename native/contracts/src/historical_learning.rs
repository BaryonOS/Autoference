//! Native prediction from one explicitly selected trusted historical engine session.
//! A prediction is a research hypothesis, never admission or a qualified profile.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

pub const MAX_ROWS: usize = 1024;
pub const MAX_FIELD: usize = 1024 * 1024;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_CELLS: usize = 512;
const K: usize = 8;
const WIDTH: f64 = 0.23;
const PARAMETERS: [&str; 12] = [
    "threads", "threads_batch", "batch", "ubatch", "gpu_layers", "poll",
    "poll_batch", "n_cpu_moe", "moe_cache", "draft_max", "draft_ubatch", "draft_threads",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Execution { Cpu, Hybrid }
impl Execution {
    pub fn parse(s: &str) -> Option<Self> {
        match s { "cpu" => Some(Self::Cpu), "hybrid" => Some(Self::Hybrid), _ => None }
    }
    pub fn id(self) -> &'static str { match self { Self::Cpu => "cpu", Self::Hybrid => "hybrid" } }
    fn contains(self, c: &Value) -> bool {
        match (self, c["gpu_layers"].as_u64()) {
            (Self::Cpu, Some(0)) => c.get("kv_offload").map_or(true, |v| v == &Value::Bool(false)),
            (Self::Hybrid, Some(n)) => n > 0,
            _ => false,
        }
    }
}

/// Internal storage boundary only: never accept renderer-supplied records.
/// A trusted local DB is not cryptographic attestation against a hostile writer.
pub struct StoredRow {
    pub signature: String,
    pub phase: String,
    pub category: String,
    pub status: String,
    pub key: String,
    pub config: String,
    pub data: String,
}

#[derive(Clone, Debug)]
pub struct Evaluation {
    pub training: usize,
    pub calibration: usize,
    pub evaluated: usize,
    pub predicted: usize,
    pub kernel_mae_with_fallback: f64,
    pub median_mae: f64,
    pub interval_coverage: Option<f64>,
    pub accepted: bool,
}
#[derive(Clone, Debug)]
pub struct Hypothesis {
    pub config: Value, // native declarative configuration, not renderer or execution authority
    pub parameter: &'static str,
    pub value: i64,
    pub prediction: f64,
    pub lower: f64,
    pub upper: f64,
}
#[derive(Clone, Debug)]
pub struct Report {
    pub state: &'static str,
    pub eligible_rows: usize,
    pub unique_cells: usize,
    pub evaluation: Option<Evaluation>,
    pub hypothesis: Option<Hypothesis>,
}
impl Report {
    pub fn unavailable(state: &'static str) -> Self {
        Self { state, eligible_rows: 0, unique_cells: 0, evaluation: None, hypothesis: None }
    }
}

/// Read one size-bounded historical field, rejecting duplicate JSON keys.
pub fn parse_record(text: &str) -> Option<Value> {
    if text.len() > MAX_FIELD { return None; }
    crate::collective_fixture::parse_unique_json(text.as_bytes())
}

fn known_origin(v: &Value) -> bool {
    v.is_object() && matches!(v.get("synthetic"), None | Some(Value::Null | Value::Bool(false)))
        && match v.get("source") {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s == "autoference",
            _ => false,
        }
}

fn known_attempt(row: &StoredRow) -> bool {
    let category = row.category.as_str();
    match row.phase.as_str() {
        "screen" => matches!(category, "exploit" | "interaction" | "novelty" | "random"),
        "verify" => category == "verify",
        "reference" => category == "drift_check"
            || category.strip_prefix("reference:").is_some_and(|id| !id.trim().is_empty()),
        "final" => category == "final_validation",
        _ => false,
    }
}
fn active(name: &str, c: &Value) -> bool {
    if matches!(name, "kv_offload" | "cpu_moe" | "n_cpu_moe" | "host_buffer" | "moe_cache") {
        if c["gpu_layers"].as_u64().unwrap_or(0) == 0 { return false; }
        let moe = c["cpu_moe"].as_bool().unwrap_or(false);
        if (name == "n_cpu_moe" && moe) || (name == "moe_cache" && !moe) { return false; }
    }
    if name.starts_with("draft_") {
        if c["speculative"].as_str() != Some("draft-mtp") { return false; }
        if name == "draft_device" && c["gpu_layers"].as_u64().unwrap_or(0) == 0 { return false; }
    }
    name != "lazy_mode" || c["load_mode"].as_str().unwrap_or("mmap") == "mmap"
}
fn valid_domain(space: &Value, bounds: &Value) -> bool {
    let (Some(s), Some(b)) = (space.as_object(), bounds.as_object()) else { return false; };
    !s.is_empty() && s.len() <= 64 && b.keys().all(|k| s.contains_key(k))
        && s.iter().all(|(k, v)| k.len() <= 64 && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && v.as_array().is_some_and(|a| !a.is_empty() && a.len() <= 256
                && a.iter().all(|x| x.is_boolean() || x.as_i64().is_some()
                    || x.as_str().is_some_and(|s| s.len() <= 128 && !s.chars().any(char::is_control)))))
        && b.values().all(|v| v.as_array().is_some_and(|a| a.len() == 3
            && matches!((a[0].as_i64(), a[1].as_i64(), a[2].as_i64()),
                (Some(lo), Some(hi), Some(step)) if lo <= hi && step > 0)))
}
/// Recorded domain normalization and active mixed-parameter distance, analogous
/// to the existing engine surrogate; no held-out outcomes enter normalization.
fn distance(a: &Value, b: &Value, space: &Value, bounds: &Value) -> f64 {
    let mut total = 0.0;
    let mut terms = 0usize;
    for (name, levels) in space.as_object().expect("validated domain") {
        if levels.as_array().expect("validated domain").len() <= 1 { continue; }
        let (aa, bb) = (active(name, a), active(name, b));
        if !aa && !bb { continue; }
        terms += 1;
        if aa && bb {
            if let (Some(range), Some(x), Some(y)) = (bounds[name].as_array(), a[name].as_i64(), b[name].as_i64()) {
                let lo = range[0].as_i64().expect("validated bound") as i128;
                let hi = range[1].as_i64().expect("validated bound") as i128;
                total += (((x as i128 - y as i128).abs() as f64) / (hi - lo).max(1) as f64).min(1.0);
                continue;
            }
        }
        total += if aa == bb && a[name] == b[name] { 0.0 } else { 1.0 };
    }
    total / terms.max(1) as f64
}

#[derive(Clone)]
struct Cell { config: Value, target: f64 }
fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() || values.iter().any(|v| !v.is_finite() || *v <= 0.0) { return None; }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    Some(if values.len() % 2 == 0 { values[mid - 1] / 2.0 + values[mid] / 2.0 } else { values[mid] })
}
fn raw(train: &[Cell], c: &Value, space: &Value, bounds: &Value) -> Option<(f64, f64)> {
    if train.len() < K { return None; }
    let mut neighbors: Vec<_> = train.iter().map(|r| (distance(c, &r.config, space, bounds), r.target)).collect();
    neighbors.sort_by(|a,b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let nearest = neighbors[0].0;
    let (mut weighted, mut weight) = (0.0, 0.0);
    for &(d,y) in neighbors.iter().take(K) {
        let w = (-(d - nearest) / WIDTH).exp();
        weighted += w * y;
        weight += w;
    }
    let y = weighted / weight;
    (y.is_finite() && y > 0.0).then_some((y,nearest))
}
struct Model { radius: f64, distance_limit: f64, fallback: f64 }
fn fit(train: &[Cell], cal: &[Cell], s: &Value, b: &Value, deadline: Instant) -> Option<Model> {
    if train.len() < K || cal.len() < 5 { return None; }
    let fallback = median(&mut train.iter().map(|r| r.target).collect::<Vec<_>>())?;
    let mut errors = Vec::new();
    let mut limit = 0.0f64;
    for r in cal {
        if Instant::now() >= deadline { return None; }
        let (y,d) = raw(train,&r.config,s,b)?;
        errors.push((y-r.target).abs());
        limit = limit.max(d);
    }
    errors.sort_by(f64::total_cmp);
    let index = (errors.len()*9+9)/10-1;
    Some(Model { radius: errors[index], distance_limit: limit, fallback })
}
fn predict(train: &[Cell], model: &Model, c: &Value, s: &Value, b: &Value) -> Option<(f64,f64,f64)> {
    let (y,d) = raw(train,c,s,b)?;
    if d > model.distance_limit { return None; }
    let upper = y + model.radius;
    upper.is_finite().then_some((y,(y-model.radius).max(0.0),upper))
}
fn evaluate(train: &[Cell], cal: &[Cell], eval: &[Cell], model: &Model, s: &Value, b: &Value,
            deadline: Instant) -> Option<Evaluation> {
    if eval.len() < 5 { return None; }
    let (mut predicted,mut covered) = (0usize,0usize);
    let (mut model_error,mut baseline_error) = (0.0,0.0);
    for r in eval {
        if Instant::now() >= deadline { return None; }
        let baseline = (model.fallback-r.target).abs();
        baseline_error += baseline;
        if let Some((y,lower,upper)) = predict(train,model,&r.config,s,b) {
            predicted += 1;
            covered += usize::from(lower<=r.target && r.target<=upper);
            model_error += (y-r.target).abs();
        } else { model_error += baseline; } // abstentions count in fallback-inclusive comparison
    }
    let kernel_mae_with_fallback = model_error/eval.len() as f64;
    let median_mae = baseline_error/eval.len() as f64;
    let interval_coverage = (predicted>0).then(|| covered as f64/predicted as f64);
    // Provisional engineering gate, not a cross-device confidence guarantee.
    let accepted = kernel_mae_with_fallback.is_finite() && median_mae.is_finite()
        && kernel_mae_with_fallback < median_mae && predicted*2>=eval.len()
        && interval_coverage.is_some_and(|v|v>=0.8);
    Some(Evaluation { training:train.len(), calibration:cal.len(), evaluated:eval.len(),
        predicted,kernel_mae_with_fallback,median_mae,interval_coverage,accepted })
}
fn gpu_matches(meta:&Value,data:&Value)->bool {
    let Some(mapped)=meta.get("discovered_gpu").or_else(||meta.get("safe_gpu")) else{return false;};
    let Some(identity)=super::gpu_execution_identity(mapped) else{return false;};
    let Some(initial_link)=super::gpu_link(mapped) else{return false;};
    let Some(gpus)=data["preflight"]["gpus"].as_array() else{return false;};
    let mut live=gpus.iter().filter(|g|g["pci"]==identity["pci"]);
    let Some(g)=live.next() else{return false;};
    live.next().is_none()
        && ["vendor","device","driver","vram_total"].iter().all(|k|g[*k]==identity[*k])
        && data["gpu_execution_identity"]==identity
        && super::gpu_link(g).is_some_and(|link|link==initial_link)
}
fn target(data:&Value)->Option<f64> {
    let (g,p)=(data["metrics"]["gen"].as_f64()?,data["metrics"]["prefill"].as_f64()?);
    if !g.is_finite() || !p.is_finite() || g<=0.0 || p<=0.0 {return None;}
    let y=g.sqrt()*p.sqrt();
    (y.is_finite() && y>0.0 && y<=1e9).then_some(y)
}
fn partition(config:&Value)->Option<usize> {
    let h=super::digest(config)?;
    Some(u8::from_str_radix(&h[..2],16).ok()? as usize%5)
}
fn propose(train:&[Cell],attempted:&BTreeSet<String>,model:&Model,space:&Value,bounds:&Value,
           topology:&Value,scope:Execution,deadline:Instant)->Option<Hypothesis> {
    let mut ranked:Vec<_>=train.iter().collect();
    ranked.sort_by(|a,b|b.target.total_cmp(&a.target));
    let mut proposed=BTreeSet::new();
    let mut best:Option<Hypothesis>=None;
    for row in ranked.into_iter().take(4) {
        for name in PARAMETERS {
            if !active(name,&row.config){continue;}
            let Some(levels)=space[name].as_array() else{continue;};
            let Some(original)=row.config[name].as_i64() else{continue;};
            for level in levels {
                if Instant::now()>=deadline{return None;}
                let Some(value)=level.as_i64() else{continue;};
                if value==original{continue;}
                let mut candidate=row.config.clone(); candidate[name]=json!(value);
                let Some(config)=super::project_configuration(&candidate,space,bounds,topology) else{continue;};
                if !scope.contains(&config){continue;}
                let Some(key)=super::canonical_json(&config) else{continue;};
                if attempted.contains(&key)||!proposed.insert(key){continue;}
                if let Some((prediction,lower,upper))=predict(train,model,&config,space,bounds) {
                    if best.as_ref().map_or(true,|old|lower>old.lower||(lower==old.lower&&prediction>old.prediction)){
                        best=Some(Hypothesis{config,parameter:name,value,prediction,lower,upper});
                    }
                }
                if proposed.len()>=128{return best;}
            }
        }
    }
    best
}

fn verified_session(run_id:&str,signature:&str,metadata:&str)->Option<Value> {
    let meta=parse_record(metadata)?;
    if run_id.is_empty()||run_id.len()>128||meta["session_id"].as_str()!=Some(run_id)
        ||meta["signature"].as_str()!=Some(signature)||super::hash(&json!(signature)).is_none()
        ||!matches!(meta["mode"].as_str(),Some("quick"|"initial"|"adaptive"|"extended"|"long"|"custom"|"resume"))
        ||!known_origin(&meta)||meta["measurement_identity"].is_null() {
        return None;
    }
    super::identity_consistent(&meta)?;
    Some(meta)
}

/// Compare the ordered model identity before reading any experiment payload.
/// A match is local historical scope only, never current runtime compatibility.
pub fn matches_recorded_model(run_id:&str,signature:&str,metadata:&str,model_sha256:&str)->Option<bool> {
    let meta=verified_session(run_id,signature,metadata)?;
    Some(super::hash(&meta["model"]["sha256"])? == super::hash(&json!(model_sha256))?)
}

/// Analyze a single completed trusted engine session, selected by an explicit
/// local user action. No automatic import, activation, export or current-device claim.
pub fn analyze(run_id:&str,signature:&str,metadata:&str,rows:&[StoredRow],scope:Execution,
               deadline:Instant)->Report {
    analyze_filtered(run_id,signature,metadata,rows,scope,deadline,|_|true)
}

/// Retain the original attempt set; restrict only which positive records can
/// enter fitting. Existing historical-only behavior is unchanged.
fn analyze_filtered(run_id:&str,signature:&str,metadata:&str,rows:&[StoredRow],scope:Execution,
                    deadline:Instant,eligible:impl Fn(usize)->bool)->Report {
    let unavailable=Report::unavailable;
    if Instant::now()>=deadline{return unavailable("learning_deadline");}
    if rows.len()>MAX_ROWS||metadata.len()>MAX_FIELD{return unavailable("learning_limit");}
    let Some(meta)=verified_session(run_id,signature,metadata) else {
        return unavailable("learning_incompatible");
    };
    let (space,bounds,topology)=(&meta["search_space"],&meta["numeric_bounds"],&meta["hardware"]);
    if !valid_domain(space,bounds){return unavailable("learning_incompatible");}
    let mut bytes=metadata.len();
    let mut attempted=BTreeSet::new();
    let mut cells:BTreeMap<String,(Value,Vec<f64>)>=BTreeMap::new();
    let mut eligible_rows=0;
    let mut all_attempts_known=true;
    for (index,r) in rows.iter().enumerate(){
        if Instant::now()>=deadline{return unavailable("learning_deadline");}
        for field in [&r.signature,&r.phase,&r.category,&r.status,&r.key,&r.config,&r.data]{
            if field.len()>MAX_FIELD{return unavailable("learning_limit");}
            bytes=match bytes.checked_add(field.len()){Some(n)if n<=MAX_BYTES=>n,_=>return unavailable("learning_limit")};
        }
        if r.signature!=signature{return unavailable("learning_incompatible");}
        let Some(config)=parse_record(&r.config) else{return unavailable("learning_incompatible");};
        if config["gpu_layers"].as_u64().is_none(){all_attempts_known=false;continue;}
        if !scope.contains(&config){continue;}
        let Some(effective)=super::project_configuration(&config,space,bounds,topology) else{all_attempts_known=false;continue;};
        let Some(key)=super::canonical_json(&effective) else{return unavailable("learning_incompatible");};
        attempted.insert(key.clone());
        if !eligible(index){continue;}
        if r.status!="ok"{continue;}
        let Some(data)=parse_record(&r.data) else{return unavailable("learning_incompatible");};
        if !known_attempt(r)||!known_origin(&data){return unavailable("learning_incompatible");}
        if data["physical_execution_started"]!=Value::Bool(true){continue;}
        if scope==Execution::Hybrid&&!gpu_matches(&meta,&data){continue;}
        let Some(y)=target(&data) else{continue;};
        let row=json!({"phase":r.phase,"status":r.status,"key":r.key,"config":config,"data":data});
        if !super::qualification::valid_screen_observation(&row){continue;}
        eligible_rows+=1;
        cells.entry(key).or_insert_with(||(effective,Vec::new())).1.push(y);
        if cells.len()>MAX_CELLS{return unavailable("learning_limit");}
    }
    let mut report=Report{state:"learning_insufficient",eligible_rows,unique_cells:cells.len(),evaluation:None,hypothesis:None};
    let (mut train,mut cal,mut eval)=(Vec::new(),Vec::new(),Vec::new());
    for (_, (config,mut scores)) in cells{
        if Instant::now()>=deadline{return unavailable("learning_deadline");}
        let Some(y)=median(&mut scores) else{return unavailable("learning_incompatible");};
        let Some(split)=partition(&config) else{return unavailable("learning_incompatible");};
        let c=Cell{config,target:y};
        match split{0=>eval.push(c),1=>cal.push(c),_=>train.push(c)}
    }
    if train.len()<K||cal.len()<5||eval.len()<5{return report;}
    let Some(model)=fit(&train,&cal,space,bounds,deadline) else{return unavailable("learning_deadline");};
    let Some(evaluation)=evaluate(&train,&cal,&eval,&model,space,bounds,deadline) else{return unavailable("learning_deadline");};
    report.state=if evaluation.accepted{"learning_validated"}else{"learning_abstained"};
    if evaluation.accepted&&all_attempts_known{
        report.hypothesis=propose(&train,&attempted,&model,space,bounds,topology,scope,deadline);
    }
    report.evaluation=Some(evaluation);
    if Instant::now()>=deadline{return unavailable("learning_deadline");}
    report
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::time::Duration;
    fn deadline()->Instant{Instant::now()+Duration::from_secs(5)}
    fn domain()->(Value,Value){
        (json!({"threads":(1..=64).collect::<Vec<_>>(),"gpu_layers":[0],"cpu_moe":[false,true]}),json!({"threads":[1,64,1]}))
    }
    fn cell(x:i64,y:f64)->Cell{Cell{config:json!({"threads":x,"gpu_layers":0,"cpu_moe":false}),target:y}}
    #[test]
    fn neutral_cpu_fields_do_not_change_distance(){
        let(s,b)=domain();let a=cell(1,1.0).config;let mut c=cell(64,1.0).config;c["cpu_moe"]=json!(true);
        assert_eq!(distance(&a,&c,&s,&b),1.0);c["threads"]=json!(1);assert_eq!(distance(&a,&c,&s,&b),0.0);
    }
    #[test]
    fn learned_prediction_changes_with_data_and_abstains_outside_calibration(){
        let(s,b)=domain();let train:Vec<_>=(1..=8).map(|x|cell(x,10.0+x as f64)).collect();
        let cal:Vec<_>=(9..=13).map(|x|cell(x,10.0+x as f64)).collect();
        let model=fit(&train,&cal,&s,&b,deadline()).unwrap();
        let y=predict(&train,&model,&cell(9,1.0).config,&s,&b).unwrap().0;
        assert!(y>11.0&&y<18.0);assert!(predict(&train,&model,&cell(64,1.0).config,&s,&b).is_none());
        let shifted:Vec<_>=train.iter().map(|r|Cell{config:r.config.clone(),target:r.target*2.0}).collect();
        assert!((raw(&shifted,&cell(9,1.0).config,&s,&b).unwrap().0-2.0*y).abs()<1e-8);
    }
    #[test]
    fn fallback_inclusive_validation_rejects_all_abstentions(){
        let(s,b)=domain();let train:Vec<_>=(1..=8).map(|x|cell(x,10.0)).collect();
        let cal:Vec<_>=(9..=13).map(|x|cell(x,10.0)).collect();let ev:Vec<_>=(60..=64).map(|x|cell(x,20.0)).collect();
        let model=fit(&train,&cal,&s,&b,deadline()).unwrap();let e=evaluate(&train,&cal,&ev,&model,&s,&b,deadline()).unwrap();
        assert_eq!(e.predicted,0);assert_eq!(e.kernel_mae_with_fallback,e.median_mae);assert!(!e.accepted);
    }
    #[test]
    fn repeat_aggregation_and_partition_are_outcome_independent(){
        assert_eq!(partition(&cell(3,10.0).config),partition(&cell(3,100.0).config));
        assert_eq!(median(&mut[10.0,11.0,100.0]),Some(11.0));
    }
    #[test]
    fn fixture_and_unverified_identity_never_enter_production_learning(){
        let m=json!({"session_id":"fixture","signature":"a".repeat(64),"mode":"adaptive","synthetic":true});
        let r=analyze("fixture",&"a".repeat(64),&m.to_string(),&[],Execution::Cpu,deadline());
        assert_eq!(r.state,"learning_incompatible");assert!(r.evaluation.is_none()&&r.hypothesis.is_none());
        assert_eq!(analyze("x","bad","{}",&[],Execution::Hybrid,Instant::now()).state,"learning_deadline");
    }
}

/// Explicit compatible local evidence projection; no execution authority.
pub mod compatible;
