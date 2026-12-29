//! v6 measurement arithmetic for the bounded cold non-speculative path and
//! the optional warm prefix-cache comparison.
//! Software observations only; never guard, context-allocation or quality proof.
use super::{final_metrics, median, positive, valid_cold_request, METRICS};
use super::v6_workload::{self, Cache, Counters, Phase, Request};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Counts,
    Timing,
    Phase,
}

/// Provider-reported durations and independently observed monotonic durations.
/// Seconds are used for first meaningful SSE chunk and wall time, milliseconds
/// for native evaluation. As in Python v6, TTFT is first content/token chunk,
/// not a guarantee of the first physical accelerator token.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub native_prompt_ms: f64,
    pub native_generation_ms: f64,
    pub first_chunk_seconds: f64,
    pub wall_seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColdSample {
    request: Request,
    record: Value,
}

/// Exactly Python's hashlib.sha256(json.dumps(token_ids).encode()) for bounded
/// signed-32-bit-domain nonnegative IDs. Do not substitute compact canonical
/// JSON (the v6 token digest deliberately retains comma-space separators).
fn token_digest(ids: &[u32]) -> Option<String> {
    if ids.is_empty() || ids.len() > 64 || ids.iter().any(|&v| v > i32::MAX as u32) {
        return None;
    }
    let mut text = String::from("[");
    for (i,id) in ids.iter().enumerate() {
        if i != 0 { text.push_str(", "); }
        write!(&mut text,"{id}").ok()?;
    }
    text.push(']');
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        write!(&mut digest, "{byte:02x}").ok()?;
    }
    Some(digest)
}

/// One optional prefix-cache measurement, as Python v6
/// `Server.completion(ids, 64, warm=True)`. Deliberately a separate type:
/// a warm record can never enter `summarize`.
#[derive(Clone, Debug, PartialEq)]
pub struct WarmSample {
    request: Request,
    record: Value,
}

/// Finite positive durations, with the first chunk no later than the end.
pub(super) fn valid_timing(timing: &Timing) -> bool {
    [timing.native_prompt_ms,timing.native_generation_ms,
        timing.first_chunk_seconds,timing.wall_seconds].iter()
        .all(|v|v.is_finite()&&*v>0.0)
        && timing.first_chunk_seconds<=timing.wall_seconds
}

/// Shared v6 record arithmetic. As in Python, `prefill` and `prompt_tokens`
/// use the evaluated prompt tokens only; reused tokens are `cached_tokens`.
fn observe(request: Request, counts: Counters, ids: &[u32], timing: Timing) -> Result<Value,Refusal> {
    if !request.accepts_counts(counts) || ids.len()!=request.generated_tokens() as usize
    { return Err(Refusal::Counts); }
    let digest=token_digest(ids).ok_or(Refusal::Counts)?;
    if !valid_timing(&timing) { return Err(Refusal::Timing); }
    let (Some(prompt),Some(cached))=(counts.evaluated_prompt,counts.cached_prompt)
        else { return Err(Refusal::Counts); };
    let generated=u64::from(request.generated_tokens());
    let prefill=prompt as f64*1000.0/timing.native_prompt_ms;
    let gen=generated as f64*1000.0/timing.native_generation_ms;
    if !prefill.is_finite()||prefill<=0.0||!gen.is_finite()||gen<=0.0 {
        return Err(Refusal::Timing);
    }
    Ok(json!({
        "gen":gen,"prefill":prefill,"ttft":timing.first_chunk_seconds,
        "wall":timing.wall_seconds,"prompt_tokens":prompt,
        "cached_tokens":cached,"total_prompt_tokens":prompt+cached,
        "generated_tokens":generated,"stream_token_count":ids.len(),
        "token_ids_sha256":digest,"draft_n":0,"draft_n_accepted":0,
        "acceptance_rate":null,
        "timings":{"prompt_n":prompt,"predicted_n":generated,"cache_n":cached,
            "prompt_ms":timing.native_prompt_ms,"predicted_ms":timing.native_generation_ms}
    }))
}

impl ColdSample {
    /// Restore only the output of an authorized native supervisor. Structural
    /// validation cannot authenticate its origin or recompute discarded IDs.
    pub fn from_supervisor_record(request:Request, record:Value)->Result<Self,Refusal> {
        let prompt=u64::from(request.prompt_tokens());
        let generated=u64::from(request.generated_tokens());
        let timings=&record["timings"];
        // Every field is required below. Exact sizes exclude additional payloads.
        if request.cache()!=Cache::Cold || !super::valid_cold_counts(&record,prompt,generated)
            || record.as_object().map(|o|o.len())!=Some(14)
            || record.get("acceptance_rate")!=Some(&Value::Null)
            || record["draft_n"].as_u64()!=Some(0) || record["draft_n_accepted"].as_u64()!=Some(0)
            || timings.as_object().map(|o|o.len())!=Some(5)
            || timings["prompt_n"].as_u64()!=Some(prompt)
            || timings["predicted_n"].as_u64()!=Some(generated)
            || timings["cache_n"].as_u64()!=Some(0)
        { return Err(Refusal::Counts); }
        let timing=Timing{
            native_prompt_ms:positive(&timings["prompt_ms"]).ok_or(Refusal::Timing)?,
            native_generation_ms:positive(&timings["predicted_ms"]).ok_or(Refusal::Timing)?,
            first_chunk_seconds:positive(&record["ttft"]).ok_or(Refusal::Timing)?,
            wall_seconds:positive(&record["wall"]).ok_or(Refusal::Timing)?,
        };
        if !valid_timing(&timing)
            || !super::close(positive(&record["gen"]).ok_or(Refusal::Timing)?,
                generated as f64*1000.0/timing.native_generation_ms)
            || !super::close(positive(&record["prefill"]).ok_or(Refusal::Timing)?,
                prompt as f64*1000.0/timing.native_prompt_ms)
        { return Err(Refusal::Timing); }
        Ok(Self{request,record})
    }

    /// Only a complete bounded cold request may be converted. Input counters
    /// are trusted adapter observations, not renderer assertions. Legacy
    /// normalization of missing optional native counters belongs to R03.1.
    /// No raw IDs, token text, source path or user data retained in the record.
    pub fn from_observation(
        request: Request, counts: Counters, ids: &[u32], timing: Timing,
    ) -> Result<Self,Refusal> {
        if request.cache()!=Cache::Cold { return Err(Refusal::Counts); }
        let record=observe(request,counts,ids,timing)?;
        if request.generated_tokens()==64
            && !valid_cold_request(&record,u64::from(request.prompt_tokens()))
        { return Err(Refusal::Counts); }
        Ok(Self{request,record})
    }

    pub fn request(&self)->Request {self.request}
    pub fn record(&self)->&Value {&self.record}
}

impl WarmSample {
    /// Only the measured warm request of `optional_prefix(Final)`, with
    /// observed reuse (`cached > 0`, enforced by `Request::accepts_counts`).
    /// Deliberate divergence: an evaluated prompt count of zero is refused
    /// (prefill must be positive), where Python would record `prefill` 0.0.
    pub fn from_observation(
        request: Request, counts: Counters, ids: &[u32], timing: Timing,
    ) -> Result<Self,Refusal> {
        if request.cache()!=Cache::Warm { return Err(Refusal::Counts); }
        Ok(Self{request,record:observe(request,counts,ids,timing)?})
    }

    pub fn request(&self)->Request {self.request}
    pub fn record(&self)->&Value {&self.record}
}

/// Python v6 `d['prefix']={'cold':cold,'warm':warm}`: only the cold and warm
/// measurements of `optional_prefix(Final)`. The populate request yields no
/// record. Not an objective input and not part of `summarize`.
pub fn summarize_prefix(cold:&ColdSample,warm:&WarmSample)->Result<Value,Refusal> {
    let [c,_,w]=v6_workload::optional_prefix(Phase::Final).ok_or(Refusal::Phase)?;
    if cold.request!=c || warm.request!=w {return Err(Refusal::Phase);}
    Ok(json!({"cold":cold.record,"warm":warm.record}))
}

/// A measurement-only aggregate, not a complete engine row or qualification.
/// Only the mandatory sequence is accepted here; independent fidelity and
/// optional prefix measurements remain separately scoped. Reuse the existing
/// v6 weighting implementation rather than creating a second objective.
pub fn summarize(phase:Phase,samples:&[ColdSample])->Result<Value,Refusal> {
    let required=v6_workload::required_requests(phase);
    if samples.len()!=required.len() ||
        samples.iter().zip(required.iter()).any(|(s,r)|s.request!=*r)
    {return Err(Refusal::Phase);}
    // The warm-up is validated but deliberately excluded from all objectives.
    let screen:Vec<_>=samples.iter().skip(1).filter(|s|s.request.prompt_tokens()==512)
        .map(|s|s.record.clone()).collect();
    let long:Vec<_>=samples.iter().skip(1).filter(|s|s.request.prompt_tokens()!=512)
        .map(|s|s.record.clone()).collect();
    let mut metrics=serde_json::Map::new();
    let mut spread=serde_json::Map::new();
    for key in METRICS {
        let values:Vec<_>=screen.iter().map(|s|positive(&s[key]))
            .collect::<Option<_>>().ok_or(Refusal::Timing)?;
        let lo=values.iter().copied().fold(f64::INFINITY,f64::min);
        let hi=values.iter().copied().fold(f64::NEG_INFINITY,f64::max);
        metrics.insert(key.into(),json!(median(values).ok_or(Refusal::Timing)?));
        spread.insert(key.into(),json!([lo,hi]));
    }
    let mut result=json!({"screen":screen,"long":long,"metrics":metrics,"spread":spread});
    if phase==Phase::Final {
        let [gen,prefill,ttft,wall]=final_metrics(&result).ok_or(Refusal::Timing)?;
        result["final_metrics"]=json!({"gen":gen,"prefill":prefill,"ttft":ttft,"wall":wall});
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(request:Request,rate:f64)->ColdSample {
        let p=u64::from(request.prompt_tokens());
        let g=u64::from(request.generated_tokens());
        ColdSample::from_observation(request,Counters{
            evaluated_prompt:Some(p),cached_prompt:Some(0),generated:Some(g),
            streamed:Some(g),truncated:Some(false),..Counters::default()
        },&(0..g as u32).collect::<Vec<_>>(),Timing{
            native_prompt_ms:p as f64*1000.0/rate,native_generation_ms:g as f64*1000.0/rate,
            first_chunk_seconds:0.1,wall_seconds:1.0,
        }).unwrap()
    }
    #[test]
    fn supervisor_records_bind_counts_rates_and_closed_fields() {
        for request in v6_workload::required_requests(Phase::Final) {
            let s=sample(request,32.0);
            let record=s.record();
            assert_eq!(ColdSample::from_supervisor_record(request,record.clone()),Ok(s.clone()));
            for (path,value) in [
                ("/generated_tokens",json!(0)),("/stream_token_count",json!(1)),
                ("/cached_tokens",json!(1)),("/timings/cache_n",json!(1)),
                ("/timings/prompt_ms",json!(0)),("/timings/predicted_n",json!(7)),
                ("/ttft",json!(2)),("/gen",json!(31)),("/prefill",json!(-1)),
                ("/token_ids_sha256",json!("invalid")),("/draft_n",json!(1)),
            ] {
                let mut bad=record.clone();
                *bad.pointer_mut(path).unwrap()=value;
                assert!(ColdSample::from_supervisor_record(request,bad).is_err(),"{path}");
            }
            for path in ["","/timings"] {
                let mut bad=record.clone();
                bad.pointer_mut(path).unwrap()["raw"]=json!("text");
                assert!(ColdSample::from_supervisor_record(request,bad).is_err());
            }
            let mut bad=record.clone();
            bad.as_object_mut().unwrap().remove("acceptance_rate");
            bad["raw"]=json!("text");
            assert!(ColdSample::from_supervisor_record(request,bad).is_err());
        }
    }

    #[test]
    fn exact_python_token_digest_and_rates() {
        let s=sample(v6_workload::required_requests(Phase::Screen)[1],32.0);
        assert_eq!(s.record()["token_ids_sha256"],"ccf91e2b960f51464b77d855d580f583fe4e1cf0472832315bad6d855cf732f6");
        assert_eq!(s.record()["gen"].as_f64(),Some(32.0));
        assert_eq!(s.record()["prefill"].as_f64(),Some(32.0));
        assert!(valid_cold_request(s.record(),512));
        assert_eq!(token_digest(&[0,7,i32::MAX as u32]).as_deref(),
            Some("432d784c55df4483726092642f3817221bc49c8a758c0afe3fe39f45608c2787"));
    }

    #[test]
    fn final_summary_requires_every_phase_and_excludes_warmup() {
        let requests=v6_workload::required_requests(Phase::Final);
        let samples:Vec<_>=requests.iter().copied().zip([1000.0,20.0,40.0,60.0,90.0])
            .map(|(r,v)|sample(r,v)).collect();
        let data=summarize(Phase::Final,&samples).unwrap();
        assert_eq!(data["metrics"]["gen"].as_f64(),Some(30.0));
        assert_eq!(data["spread"]["gen"],json!([20.0,40.0]));
        let expected=(0.2*30.0_f64.ln()+0.3*60.0_f64.ln()+0.5*90.0_f64.ln()).exp();
        assert!((data["final_metrics"]["gen"].as_f64().unwrap()-expected).abs()<1e-9);
        assert!(summarize(Phase::Final,&samples[..4]).is_err());
        assert!(summarize(Phase::Screen,&samples).is_err());
        assert!(data.get("guard").is_none());
    }

    #[test]
    fn refuses_missing_counters_warm_cache_and_nonfinite_timing() {
        let r=v6_workload::required_requests(Phase::Screen)[1];
        let counts=Counters{evaluated_prompt:Some(512),cached_prompt:Some(0),generated:Some(64),
            streamed:Some(64),truncated:Some(false),..Counters::default()};
        let ids=vec![0;64];
        let timing=Timing{native_prompt_ms:1.0,native_generation_ms:1.0,
            first_chunk_seconds:0.01,wall_seconds:0.1};
        assert!(matches!(ColdSample::from_observation(r,Counters{cached_prompt:None,..counts},&ids,timing),Err(Refusal::Counts)));
        assert!(matches!(ColdSample::from_observation(r,counts,&ids[..63],timing),Err(Refusal::Counts)));
        assert!(matches!(ColdSample::from_observation(r,counts,&ids,Timing{native_prompt_ms:f64::NAN,..timing}),Err(Refusal::Timing)));
        assert!(matches!(ColdSample::from_observation(r,counts,&ids,Timing{first_chunk_seconds:2.0,..timing}),Err(Refusal::Timing)));
        let warm=v6_workload::optional_prefix(Phase::Final).unwrap()[2];
        assert!(matches!(ColdSample::from_observation(warm,counts,&ids,timing),Err(Refusal::Counts)));
    }

    #[test]
    fn warm_prefill_uses_evaluated_tokens_and_prefix_pairs_only_cold_and_warm() {
        let [cold,populate,warm]=v6_workload::optional_prefix(Phase::Final).unwrap();
        let counts=Counters{evaluated_prompt:Some(8),cached_prompt:Some(2040),generated:Some(64),
            streamed:Some(64),truncated:Some(false),..Counters::default()};
        let ids=vec![0;64];
        let timing=Timing{native_prompt_ms:1.0,native_generation_ms:32.0,
            first_chunk_seconds:0.01,wall_seconds:0.1};
        let w=WarmSample::from_observation(warm,counts,&ids,timing).unwrap();
        assert_eq!(w.record()["prefill"].as_f64(),Some(8000.0));
        assert_eq!(w.record()["gen"].as_f64(),Some(2000.0));
        assert_eq!((w.record()["prompt_tokens"].as_u64(),w.record()["cached_tokens"].as_u64(),
            w.record()["total_prompt_tokens"].as_u64()),(Some(8),Some(2040),Some(2048)));
        assert_eq!(w.record()["timings"]["cache_n"].as_u64(),Some(2040));
        // No reuse, a cold or populate request, or nothing evaluated: refused.
        assert_eq!(WarmSample::from_observation(warm,Counters{evaluated_prompt:Some(2048),
            cached_prompt:Some(0),..counts},&ids,timing),Err(Refusal::Counts));
        assert_eq!(WarmSample::from_observation(populate,counts,&ids,timing),Err(Refusal::Counts));
        assert_eq!(WarmSample::from_observation(cold,counts,&ids,timing),Err(Refusal::Counts));
        assert_eq!(WarmSample::from_observation(warm,Counters{evaluated_prompt:Some(0),
            cached_prompt:Some(2048),..counts},&ids,timing),Err(Refusal::Timing));
        let c=ColdSample::from_observation(cold,Counters{evaluated_prompt:Some(2048),
            cached_prompt:Some(0),..counts},&ids,timing).unwrap();
        let prefix=summarize_prefix(&c,&w).unwrap();
        assert_eq!((&prefix["cold"],&prefix["warm"]),(c.record(),w.record()));
        let screen=sample(v6_workload::required_requests(Phase::Screen)[1],32.0);
        assert_eq!(summarize_prefix(&screen,&w),Err(Refusal::Phase));
    }
}
