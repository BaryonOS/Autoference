//! Repeated v6 prefix-cache workload: `repetitions` independent
//! cold -> populate -> warm triples of `optional_prefix(Final)`, with a
//! versioned identity, explicit per-observation faults and a manifest of
//! per-phase medians and `[min, max]` spreads (Python autotune's spread).
//! Python v6 runs one triple; repeating it is an O03.1 extension that keeps
//! the v6 request shapes, sampling, context minimum and KV precision labels.
//! Software arithmetic only; no runtime, guard or quality authority.
use super::{median, positive, METRICS};
pub use super::v6_measurement::Timing;
use super::v6_measurement::{valid_timing, ColdSample, Refusal, WarmSample};
use super::v6_workload::{optional_prefix, Cache, Counters, Phase, Request,
    MIN_CONTEXT_CAPACITY, SAMPLING_SEED, TOP_K};
use serde_json::{json, Map, Value};

pub const SCHEMA: &str = "o03.1-repeated-prefix-v1";
pub const MANIFEST_SCHEMA: &str = "o03.1-repeated-prefix-manifest-v1";
/// A median and spread need at least two samples per measured phase.
pub const MIN_REPETITIONS: u32 = 2;
// shortcut: fixed cap without a budget model, upgrade when a production
// caller derives the repetition count from its remaining allowance.
pub const MAX_REPETITIONS: u32 = 16;
const UNITS: [(&str, &str); 4] = [("gen", "generated_tokens_per_second"),
    ("prefill", "prompt_tokens_per_second"), ("ttft", "seconds"), ("wall", "seconds")];

fn phase_name(cache: Cache) -> &'static str {
    match cache { Cache::Cold => "cold", Cache::Populate => "populate", Cache::Warm => "warm" }
}

/// Why one observation, or the run, cannot contribute to the manifest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    /// A required counter (evaluated, cached, generated, streamed, truncated) was absent.
    MissingCounter,
    /// Reported prompt/output accounting differs from the planned real token
    /// occupancy, or the prompt was truncated.
    Occupancy,
    /// A cold step reported reused prompt tokens.
    ColdCached,
    /// A warm step reported no reused prompt tokens.
    WarmNotCached,
    /// Non-finite, non-positive or inconsistent timing.
    Timing,
    /// Out-of-order, unexpected or missing step.
    Plan,
}

/// Classify counters exactly as `Request::accepts_counts`, but name the rule.
pub fn fault(request: Request, c: Counters) -> Option<Fault> {
    let (Some(prompt), Some(cached), Some(generated), Some(streamed), Some(truncated)) =
        (c.evaluated_prompt, c.cached_prompt, c.generated, c.streamed, c.truncated)
        else { return Some(Fault::MissingCounter) };
    let planned = u64::from(request.prompt_tokens());
    if truncated || prompt.checked_add(cached) != Some(planned)
        || generated != u64::from(request.generated_tokens()) || streamed != generated
        || c.reported_total_prompt.is_some_and(|n| n != planned)
        || c.reported_generated.is_some_and(|n| n != generated)
    { return Some(Fault::Occupancy); }
    match request.cache() {
        Cache::Cold if cached != 0 => Some(Fault::ColdCached),
        Cache::Warm if cached == 0 => Some(Fault::WarmNotCached),
        _ => None,
    }
}

/// One finished step as observed by the trusted measurement. Opaque: the
/// raw output IDs and unclassified counters are readable only by `Run`.
pub struct Observation {
    request: Request,
    counts: Counters,
    ids: Vec<u32>,
    timing: Timing,
}

impl Observation {
    pub fn new(request: Request, counts: Counters, ids: Vec<u32>, timing: Timing) -> Self {
        Self { request, counts, ids, timing }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan {
    repetitions: u32,
    kv_cache: &'static str,
    context: u64,
}

impl Plan {
    /// `kv_cache` is the fixed v6 KV precision label (`q8_0` or `f16`).
    pub fn new(repetitions: u32, kv_cache: &str) -> Option<Self> {
        let kv_cache = match kv_cache { "q8_0" => "q8_0", "f16" => "f16", _ => return None };
        (MIN_REPETITIONS..=MAX_REPETITIONS).contains(&repetitions)
            .then_some(Self { repetitions, kv_cache, context: MIN_CONTEXT_CAPACITY })
    }

    /// The same requests in a smaller context. Its protocol names no v6 base,
    /// so its results never count as, or mix with, the v6 reference.
    pub fn in_context(self, context: u64) -> Option<Self> {
        let needed = optional_prefix(Phase::Final)?.iter()
            .map(|q| u64::from(q.prompt_tokens()) + u64::from(q.generated_tokens())).max()?;
        (needed < context && context <= MIN_CONTEXT_CAPACITY).then_some(Self { context, ..self })
    }

    pub fn repetitions(self) -> u32 { self.repetitions }

    /// Ordered steps: (repetition, request). Every step sends the same
    /// prompt IDs, as Python repeats identical IDs; a cold miss and a warm
    /// hit are established by the observed cache counts, not by the prompt.
    // shortcut: no per-repetition prompt variant, as Python v6 has none;
    // upgrade with a versioned prompt generator if a runtime reuses cache
    // across `cache_prompt: false` requests and cold counts start refusing.
    pub fn steps(self) -> Vec<(u32, Request)> {
        let triple = optional_prefix(Phase::Final).into_iter().flatten();
        (0..self.repetitions).flat_map(|r| triple.clone().map(move |q| (r, q))).collect()
    }

    /// Every token that the whole run reads or writes, counted per step.
    pub fn evaluated_tokens(self) -> u64 {
        self.steps().iter().map(|(_, q)| u64::from(q.prompt_tokens()) + u64::from(q.generated_tokens())).sum()
    }

    /// Every protocol parameter, integers and strings only, so that a change
    /// to any of them changes the identity.
    pub fn protocol(self) -> Value {
        let requests: Vec<_> = optional_prefix(Phase::Final).into_iter().flatten().map(|q| json!([q.prompt_tokens(), q.generated_tokens(), phase_name(q.cache())]))
            .collect();
        json!({
            "schema": SCHEMA,
            "base_protocol": format!("{}-{}", if self.context == MIN_CONTEXT_CAPACITY { crate::PROTOCOL } else { "chosen-context-v1" }, self.kv_cache),
            "context_capacity": self.context, "kv_cache": self.kv_cache,
            "sampling_seed": SAMPLING_SEED, "top_k": TOP_K,
            "prompt": "v6-bench-prompt-identical-ids", "requests": requests,
            "order": "cold-populate-warm-per-repetition", "repetitions": self.repetitions,
        })
    }

    pub fn protocol_id(self) -> Option<String> { crate::digest(&self.protocol()) }

    pub fn phase_id(self, cache: Cache) -> Option<String> {
        crate::digest(&json!({"protocol": self.protocol_id()?, "phase": phase_name(cache)}))
    }

    /// Only the measured phases (cold, warm) carry metrics.
    pub fn metric_id(self, cache: Cache, metric: &str) -> Option<String> {
        let (_, unit) = UNITS.into_iter().find(|(m, _)| *m == metric)?;
        if cache == Cache::Populate { return None; }
        crate::digest(&json!({"protocol": self.protocol_id()?, "phase": phase_name(cache),
            "metric": metric, "unit": unit}))
    }

    fn phases(self) -> Option<Value> {
        let mut phases = Vec::new();
        for cache in [Cache::Cold, Cache::Populate, Cache::Warm] {
            phases.push(json!({"name": phase_name(cache), "id": self.phase_id(cache)?,
                "measured": cache != Cache::Populate}));
        }
        Some(Value::Array(phases))
    }

    /// Check the plan and the closed set of aggregate fields after transport.
    /// This does not authenticate the observations behind the reported statistics.
    pub fn accepts_manifest(self, value: &Value) -> bool {
        let fields = |v: &Value, n| v.as_object().is_some_and(|object| object.len() == n);
        if !fields(value, 5) || value["schema"] != MANIFEST_SCHEMA || value["protocol"] != self.protocol()
            || !self.protocol_id().is_some_and(|id| value["protocol_id"] == id)
            || !self.phases().is_some_and(|phases| value["phases"] == phases)
            || !fields(&value["results"], 2)
        {
            return false;
        }
        for cache in [Cache::Cold, Cache::Warm] {
            let result = &value["results"][phase_name(cache)];
            if !fields(result, 2) || result["samples"] != self.repetitions || !fields(&result["metrics"], UNITS.len()) {
                return false;
            }
            for (key, unit) in UNITS {
                let metric = &result["metrics"][key];
                if !fields(metric, 4) || metric["unit"] != unit
                    || !self.metric_id(cache, key).is_some_and(|id| metric["id"] == id)
                {
                    return false;
                }
                let Some([lo, hi]) = metric["spread"].as_array().map(Vec::as_slice) else { return false; };
                let (Some(lo), Some(mid), Some(hi)) = (positive(lo), positive(&metric["median"]), positive(hi))
                    else { return false; };
                if mid < lo || mid > hi { return false; }
                // For two samples the extrema determine the median, up to JSON rounding.
                if self.repetitions == 2 && !super::close(mid, (lo + hi) / 2.0) { return false; }
            }
        }
        true
    }
}

/// Accumulates one plan's observations strictly in order. Any fault ends the
/// run: a retried step could otherwise select favourable measurements.
pub struct Run {
    plan: Plan,
    next: usize,
    failed: bool,
    cold: Vec<ColdSample>,
    warm: Vec<WarmSample>,
}

impl Run {
    pub fn new(plan: Plan) -> Self { Self { plan, next: 0, failed: false, cold: Vec::new(), warm: Vec::new() } }

    /// The next expected (repetition, request), or `None` when complete.
    pub fn expected(&self) -> Option<(u32, Request)> { self.plan.steps().get(self.next).copied() }

    pub fn accept(&mut self, o: &Observation) -> Result<(), Fault> {
        let result = self.step(o);
        self.failed |= result.is_err();
        result
    }

    fn step(&mut self, o: &Observation) -> Result<(), Fault> {
        if self.failed { return Err(Fault::Plan); }
        let (_, request) = self.expected().ok_or(Fault::Plan)?;
        if o.request != request { return Err(Fault::Plan); }
        if let Some(f) = fault(request, o.counts) { return Err(f); }
        let refused = |r| match r { Refusal::Counts => Fault::Occupancy,
            Refusal::Timing => Fault::Timing, Refusal::Phase => Fault::Plan };
        match request.cache() {
            Cache::Cold => self.cold.push(ColdSample::from_observation(
                request, o.counts, &o.ids, o.timing).map_err(refused)?),
            Cache::Warm => self.warm.push(WarmSample::from_observation(
                request, o.counts, &o.ids, o.timing).map_err(refused)?),
            // Python validates populate timing although it records nothing.
            Cache::Populate => if !valid_timing(&o.timing) { return Err(Fault::Timing); },
        }
        self.next += 1;
        Ok(())
    }

    /// The manifest of a complete run; no paths, hosts, users or raw IDs.
    pub fn manifest(self) -> Result<Value, Fault> {
        if self.failed || self.expected().is_some() { return Err(Fault::Plan); }
        let p = self.plan;
        let protocol_id = p.protocol_id().ok_or(Fault::Plan)?;
        let phases = p.phases().ok_or(Fault::Plan)?;
        let cold: Vec<_> = self.cold.iter().map(ColdSample::record).collect();
        let warm: Vec<_> = self.warm.iter().map(WarmSample::record).collect();
        let mut results = Map::new();
        for (cache, records) in [(Cache::Cold, cold), (Cache::Warm, warm)] {
            let mut metrics = Map::new();
            for (key, unit) in UNITS {
                let values: Vec<_> = records.iter().map(|r| positive(&r[key]))
                    .collect::<Option<_>>().ok_or(Fault::Timing)?;
                let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                metrics.insert(key.into(), json!({"id": p.metric_id(cache, key).ok_or(Fault::Plan)?,
                    "unit": unit, "median": median(values).ok_or(Fault::Timing)?, "spread": [lo, hi]}));
            }
            results.insert(phase_name(cache).into(),
                json!({"samples": records.len(), "metrics": metrics}));
        }
        Ok(json!({"schema": MANIFEST_SCHEMA, "protocol": p.protocol(), "protocol_id": protocol_id,
            "phases": phases, "results": results}))
    }
}

// The four v6 metric names must stay aligned with the shared qualification set.
const _: () = assert!(METRICS.len() == UNITS.len());

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(request: Request) -> Counters {
        let (p, g) = (u64::from(request.prompt_tokens()), u64::from(request.generated_tokens()));
        let cached = if request.cache() == Cache::Warm { p - 8 } else { 0 };
        Counters { evaluated_prompt: Some(p - cached), cached_prompt: Some(cached), generated: Some(g),
            streamed: Some(g), truncated: Some(false), ..Counters::default() }
    }
    fn observe(request: Request, rate: f64) -> Observation {
        let g = request.generated_tokens();
        Observation { request, counts: counts(request), ids: (0..g).collect(),
            timing: Timing { native_prompt_ms: 1000.0 / rate, native_generation_ms: 2000.0 / rate,
                first_chunk_seconds: 0.5 / rate, wall_seconds: 3.0 / rate } }
    }
    fn complete(plan: Plan) -> Value {
        let mut run = Run::new(plan);
        while let Some((r, q)) = run.expected() { run.accept(&observe(q, f64::from(r + 1))).unwrap(); }
        run.manifest().unwrap()
    }

    #[test]
    fn manifest_matches_only_its_plan_after_json_round_trip() {
        let plan = Plan::new(2, "q8_0").unwrap().in_context(4096).unwrap();
        let other = Plan::new(3, "f16").unwrap();
        for p in [plan, other] {
            let bytes = serde_json::to_vec(&complete(p)).unwrap();
            let wire = serde_json::from_slice(&bytes).unwrap();
            assert!(p.accepts_manifest(&wire));
        }
        let good = complete(plan);
        assert!(!plan.in_context(8192).unwrap().accepts_manifest(&good));
        for (path, replacement) in [
            ("/schema", json!(SCHEMA)), ("/protocol_id", json!(other.protocol_id())),
            ("/protocol/context_capacity", json!(8192)), ("/phases/1/measured", json!(true)),
            ("/results/cold/samples", json!(3)), ("/results/warm/metrics/wall/unit", json!("ms")),
            ("/results/cold/metrics/gen/id", json!(plan.metric_id(Cache::Warm, "gen"))),
            ("/results/cold/metrics/gen/median", json!(0)),
            ("/results/cold/metrics/gen/median", json!(40.0)),
            ("/results/warm/metrics/prefill/median", json!(1e100)),
            ("/results/cold/metrics/gen/spread", json!([0, 64])),
            ("/results/cold/metrics/gen/spread", json!([64, 32])),
            ("/results/cold/metrics/gen/spread", json!([32, 64, 96])),
        ] {
            let mut changed = good.clone();
            *changed.pointer_mut(path).unwrap() = replacement;
            assert!(!plan.accepts_manifest(&changed), "{path}");
        }
        for path in ["", "/protocol", "/phases/2", "/results", "/results/warm",
            "/results/cold/metrics", "/results/warm/metrics/ttft"]
        {
            let mut changed = good.clone();
            changed.pointer_mut(path).unwrap()["extra"] = json!("private");
            assert!(!plan.accepts_manifest(&changed), "{path}");
        }
    }

    #[test]
    fn python_identity_and_prompt_vectors() {
        use sha2::{Digest, Sha256};
        let v: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/o03_1_repetition_vectors.json")).unwrap();
        let cases = v["identities"].as_array().unwrap();
        assert_eq!(cases.len(), 2);
        for case in cases {
            let plan = Plan::new(case["repetitions"].as_u64().unwrap() as u32,
                case["kv_cache"].as_str().unwrap()).unwrap();
            assert_eq!(plan.protocol(), case["protocol"]);
            assert_eq!(plan.protocol_id().as_deref(), case["protocol_id"].as_str());
            for cache in [Cache::Cold, Cache::Populate, Cache::Warm] {
                let name = phase_name(cache);
                assert_eq!(plan.phase_id(cache).as_deref(), case["phase_ids"][name].as_str());
                for (metric, _) in UNITS {
                    assert_eq!(plan.metric_id(cache, metric).as_deref(),
                        case["metric_ids"][name][metric].as_str());
                }
            }
        }
        // Every repetition sends the v6 2048-token bench prompt.
        let text = super::super::v6_workload::prompt_text(2048).unwrap();
        let hash: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(Some(hash.as_str()), v["prompt"]["text_sha256"].as_str());
    }

    #[test]
    fn plan_bounds_order_and_identity_change_with_every_parameter() {
        assert!(Plan::new(1, "q8_0").is_none() && Plan::new(17, "q8_0").is_none());
        assert!(Plan::new(2, "q4_0").is_none());
        // Another context is another protocol, and names no v6 base.
        let reference = Plan::new(2, "q8_0").unwrap();
        let small = reference.in_context(8_192).unwrap();
        assert_eq!((small.protocol()["context_capacity"].as_u64(), small.protocol()["base_protocol"].as_str()),
            (Some(8_192), Some("chosen-context-v1-q8_0")));
        assert_ne!(small.protocol_id(), reference.protocol_id());
        assert_eq!(reference.in_context(MIN_CONTEXT_CAPACITY), Some(reference));
        assert!(reference.in_context(2_112).is_none() && reference.in_context(MIN_CONTEXT_CAPACITY + 1).is_none());
        let plan = Plan::new(3, "q8_0").unwrap();
        let steps = plan.steps();
        assert_eq!(steps.len(), 9);
        assert_eq!(steps.iter().map(|(r, q)| (*r, q.cache())).collect::<Vec<_>>()[..4],
            [(0, Cache::Cold), (0, Cache::Populate), (0, Cache::Warm), (1, Cache::Cold)]);
        let ids: Vec<_> = [plan, Plan::new(4, "q8_0").unwrap(), Plan::new(3, "f16").unwrap()]
            .map(|p| p.protocol_id().unwrap()).into();
        assert!(ids[0] != ids[1] && ids[0] != ids[2] && ids[1] != ids[2]);
        // Phase and metric identities are distinct and bound to the protocol.
        let a = plan.metric_id(Cache::Cold, "gen").unwrap();
        assert_ne!(a, plan.metric_id(Cache::Warm, "gen").unwrap());
        assert_ne!(a, plan.metric_id(Cache::Cold, "prefill").unwrap());
        assert_ne!(a, Plan::new(4, "q8_0").unwrap().metric_id(Cache::Cold, "gen").unwrap());
        assert_ne!(plan.phase_id(Cache::Cold), plan.phase_id(Cache::Warm));
        assert!(plan.metric_id(Cache::Populate, "gen").is_none());
        assert!(plan.metric_id(Cache::Cold, "energy").is_none());
    }

    #[test]
    fn fault_names_every_rule_and_agrees_with_accepts_counts() {
        let [cold, populate, warm] = optional_prefix(Phase::Final).unwrap();
        let c = counts(cold);
        let w = counts(warm);
        let cases = [
            (cold, c, None),
            (cold, Counters { cached_prompt: None, ..c }, Some(Fault::MissingCounter)),
            (cold, Counters { truncated: None, ..c }, Some(Fault::MissingCounter)),
            (cold, Counters { streamed: None, ..c }, Some(Fault::MissingCounter)),
            (cold, Counters { evaluated_prompt: Some(2047), ..c }, Some(Fault::Occupancy)),
            (cold, Counters { truncated: Some(true), ..c }, Some(Fault::Occupancy)),
            (cold, Counters { generated: Some(63), streamed: Some(63), ..c }, Some(Fault::Occupancy)),
            (cold, Counters { reported_total_prompt: Some(2049), ..c }, Some(Fault::Occupancy)),
            (cold, Counters { evaluated_prompt: Some(2040), cached_prompt: Some(8), ..c },
                Some(Fault::ColdCached)),
            (warm, w, None),
            (warm, Counters { evaluated_prompt: Some(2048), cached_prompt: Some(0), ..w },
                Some(Fault::WarmNotCached)),
            (populate, Counters { generated: Some(8), streamed: Some(8), ..c }, None),
            (populate, Counters { generated: Some(8), streamed: Some(8), ..w }, None),
        ];
        for (request, counters, expected) in cases {
            assert_eq!(fault(request, counters), expected);
            assert_eq!(expected.is_none(), request.accepts_counts(counters));
        }
    }

    #[test]
    fn run_refuses_order_timing_and_incomplete_runs_and_reports_medians() {
        let plan = Plan::new(2, "f16").unwrap();
        let [cold, populate, warm] = optional_prefix(Phase::Final).unwrap();
        let mut run = Run::new(plan);
        assert_eq!(run.accept(&observe(warm, 1.0)), Err(Fault::Plan));
        // A faulted run stays refused; a retried step cannot replace it.
        assert_eq!(run.accept(&observe(cold, 1.0)), Err(Fault::Plan));
        let mut run = Run::new(plan);
        for t in [Timing { native_prompt_ms: f64::NAN, ..observe(cold, 1.0).timing },
            Timing { native_generation_ms: -1.0, ..observe(cold, 1.0).timing },
            Timing { first_chunk_seconds: 9.0, ..observe(cold, 1.0).timing }] {
            assert_eq!(Run::new(plan).accept(&Observation { timing: t, ..observe(cold, 1.0) }),
                Err(Fault::Timing));
        }
        run.accept(&observe(cold, 1.0)).unwrap();
        let bad = Observation { timing: Timing { wall_seconds: f64::INFINITY, ..observe(populate, 1.0).timing },
            ..observe(populate, 1.0) };
        let mut retry = Run::new(plan);
        retry.accept(&observe(cold, 1.0)).unwrap();
        assert_eq!(retry.accept(&bad), Err(Fault::Timing));
        assert_eq!(retry.manifest(), Err(Fault::Plan));
        run.accept(&observe(populate, 1.0)).unwrap();
        assert_eq!(run.manifest(), Err(Fault::Plan));

        let m = complete(plan);
        let keys: Vec<_> = m.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["phases", "protocol", "protocol_id", "results", "schema"]);
        assert_eq!(m["protocol"]["repetitions"], 2);
        assert_eq!(m["protocol"]["kv_cache"], "f16");
        assert_eq!(m["protocol"]["context_capacity"], 524_288);
        assert_eq!(m["protocol"]["sampling_seed"], 74_123);
        // Rates 1 and 2: medians are means of two, spreads are [min, max].
        let gen = &m["results"]["cold"]["metrics"]["gen"];
        assert_eq!((gen["median"].as_f64(), &gen["spread"]), (Some(48.0), &json!([32.0, 64.0])));
        assert_eq!(m["results"]["warm"]["metrics"]["prefill"]["median"].as_f64(), Some(12.0));
        assert_eq!(m["results"]["warm"]["samples"], 2);
        assert_eq!(gen["id"].as_str(), plan.metric_id(Cache::Cold, "gen").as_deref());
        // Records' token digests stay out of the manifest.
        assert!(!m.to_string().contains("token_ids_sha256"));
    }
}
