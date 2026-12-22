//! Port of catalog.py: inactive-gpu-fields-v1 projection, not runtime admission.
use serde_json::{json, Map, Value};

pub(crate) fn neutral_fields() -> [(&'static str,Value);4] {
    [("cpu_moe",json!(false)),("host_buffer",json!(true)),("moe_cache",json!(0)),("n_cpu_moe",json!(0))]
}
pub(crate) fn cpu_configuration(c: &Value) -> bool {
    c.get("gpu_layers").and_then(Value::as_i64)==Some(0) && c.get("kv_offload")==Some(&Value::Bool(false))
}
fn contains(space: &Map<String,Value>, bounds: &Map<String,Value>, k: &str, v: &Value) -> bool {
    if let Some(b)=bounds.get(k) {
        let Some(v)=v.as_i64() else {return false;};
        let Some(b)=b.as_array().filter(|b|b.len()==3) else {return false;};
        let (Some(lo),Some(hi),Some(step))=(b[0].as_i64(),b[1].as_i64(),b[2].as_i64()) else {return false;};
        step>0 && lo<=v && v<=hi && ((v as i128)-(lo as i128))%(step as i128)==0
    } else {
        space.get(k).and_then(Value::as_array).is_some_and(|a|a.contains(v))
    }
}
fn set_if(c: &mut Map<String,Value>, field: &str, value: Value) {
    if let Some(v)=c.get_mut(field) {*v=value;}
}
fn integer(c: &Map<String,Value>, field: &str) -> Option<i64> {c.get(field)?.as_i64()}
fn normalize(config: &Map<String,Value>, topology: &Value) -> Option<Map<String,Value>> {
    let mut c=config.clone();
    let affinity=c.get("affinity")?.as_str()?;
    let n=i64::try_from(topology.get("affinity")?.get(affinity)?.as_array()?.len()).ok()?;
    if n==0 {return None;}
    for k in ["threads","threads_batch"] {
        let v=integer(&c,k)?.min(n); set_if(&mut c,k,json!(v));
    }
    let ubatch=integer(&c,"ubatch")?.min(integer(&c,"batch")?);
    set_if(&mut c,"ubatch",json!(ubatch));
    let layers=integer(&c,"gpu_layers")?;
    if layers<0 {return None;}
    if layers==0 {
        for (k,v) in neutral_fields() {set_if(&mut c,k,v);}
        set_if(&mut c,"kv_offload",json!(false));
    }
    let cpu_moe=match c.get("cpu_moe") {Some(v)=>v.as_bool()?,None=>false};
    if cpu_moe {set_if(&mut c,"n_cpu_moe",json!(0));}
    else {set_if(&mut c,"moe_cache",json!(0));}
    let load=match c.get("load_mode") {Some(v)=>v.as_str()?,None=>"mmap"};
    if load!="mmap" {set_if(&mut c,"lazy_mode",json!("off"));}
    let speculative=match c.get("speculative") {Some(v)=>v.as_str()?,None=>"none"};
    if speculative!="draft-mtp" {
        for (k,v) in [("draft_max",json!(1)),("draft_ubatch",json!(32)),("draft_threads",json!(0)),("draft_device",json!("cpu"))] {set_if(&mut c,k,v);}
    } else {
        if c.contains_key("draft_ubatch") {
            let v=integer(&c,"draft_ubatch")?.min(ubatch);set_if(&mut c,"draft_ubatch",json!(v));
        }
        if c.contains_key("draft_threads") {
            let d=integer(&c,"draft_threads")?;
            let v=n.min(if d==0 {integer(&c,"threads")?} else {d});
            set_if(&mut c,"draft_threads",json!(v));
        }
        if layers==0 {set_if(&mut c,"draft_device",json!("cpu"));}
    }
    Some(c)
}

/// Return the normal form of a configuration under the conditional semantics
/// of catalog.py `norm`: the one normalizer that `project_configuration`
/// requires a fixed point of. Topology is a trusted local engine input, not IPC
/// data. Source configuration remains unchanged. This neither checks the
/// result against a capability domain nor admits it: project afterwards.
/// Unsupported numeric forms and an unknown affinity abstain. So do inputs for
/// which `norm` still returns a value: an empty affinity, a negative or
/// non-integer layer count, a non-boolean `cpu_moe` with GPU layers, and a
/// null `load_mode` or `speculative`.
pub fn normalize_configuration(config: &Value, topology: &Value) -> Option<Value> {
    super::canonical_json(config)?;
    normalize(config.as_object()?,topology).map(Value::Object)
}

/// Return only the effective projected configuration, not the Python audit
/// record. Domain and topology are trusted local engine inputs, not IPC data.
/// Source configuration remains unchanged. Unsupported numeric forms abstain.
pub fn project_configuration(config: &Value, space: &Value, bounds: &Value, topology: &Value) -> Option<Value> {
    super::canonical_json(config)?;
    super::canonical_json(space)?;
    super::canonical_json(bounds)?;
    let mut c=config.as_object()?.clone();
    let space=space.as_object()?;
    let bounds=bounds.as_object()?;
    if !space.values().all(|v|v.as_array().is_some_and(|a|!a.is_empty())) {return None;}
    if bounds.keys().any(|k|!space.contains_key(k)) {return None;}
    let cpu=cpu_configuration(config);
    if cpu {
        for (key,neutral) in neutral_fields() {
            if let Some(value)=c.get(key) {
                if value!=&neutral {return None;}
                if !space.contains_key(key) {c.remove(key);}
            } else if space.contains_key(key) && contains(space,bounds,key,&neutral) {
                c.insert(key.to_owned(),neutral);
            }
        }
    }
    if c.len()!=space.len() || c.keys().any(|k|!space.contains_key(k)) {return None;}
    let all=i64::try_from(topology.get("affinity")?.get("all")?.as_array()?.len()).ok()?;
    for (k,v) in &c {
        if matches!(k.as_str(),"threads"|"threads_batch"|"draft_threads") {
            let n=v.as_i64()?;
            if n<(if k=="draft_threads" {0} else {1}) || n>all {return None;}
        } else if !contains(space,bounds,k,v) {return None;}
    }
    if normalize(&c,topology)?!=c {return None;}
    Some(Value::Object(c))
}
