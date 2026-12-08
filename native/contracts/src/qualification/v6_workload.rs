//! Independent v6 generated-workload planning and accounting fixtures.
//! No tokenizer, inference, safety admission, deadline or execution authority.
use std::fmt::Write;

pub const MIN_CONTEXT_CAPACITY: u64 = 524_288;
pub const SAMPLING_SEED: u64 = 74_123;
pub const TOP_K: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase { Reference, Screen, Verify, Final }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cache {
    Cold,
    /// Optional warm-cache population (not an objective measurement).
    Populate,
    /// Optional warm-cache measurement; actual reuse must be observed.
    Warm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    prompt: u32,
    generated: u32,
    cache: Cache,
}

impl Request {
    pub fn prompt_tokens(self) -> u32 { self.prompt }
    pub fn generated_tokens(self) -> u32 { self.generated }
    pub fn cache(self) -> Cache { self.cache }

    /// The capacity check is planning only, never actual token occupancy.
    pub fn fits_capacity(self, context_capacity: u64) -> bool {
        context_capacity >= MIN_CONTEXT_CAPACITY
            && u64::from(self.prompt) + u64::from(self.generated) < context_capacity
    }

    /// Independently observed counters are required; missing cache counts
    /// are not silently treated as zero in the native contract.
    pub fn accepts_counts(self, evidence: Counters) -> bool {
        let (Some(prompt), Some(cached), Some(generated), Some(streamed), Some(false)) =
            (evidence.evaluated_prompt, evidence.cached_prompt, evidence.generated,
                evidence.streamed, evidence.truncated) else { return false; };
        prompt.checked_add(cached) == Some(u64::from(self.prompt))
            && generated == u64::from(self.generated) && streamed == generated
            && match self.cache {
                Cache::Cold => cached == 0,
                Cache::Populate => true,
                Cache::Warm => cached > 0,
            }
            && evidence.reported_total_prompt.is_none_or(|n| n == u64::from(self.prompt))
            && evidence.reported_generated.is_none_or(|n| n == generated)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub evaluated_prompt: Option<u64>,
    pub cached_prompt: Option<u64>,
    pub generated: Option<u64>,
    pub streamed: Option<u64>,
    pub truncated: Option<bool>,
    /// Optional redundant API totals, if available.
    pub reported_total_prompt: Option<u64>,
    pub reported_generated: Option<u64>,
}

const fn request(prompt: u32, generated: u32, cache: Cache) -> Request {
    Request { prompt, generated, cache }
}

/// The Python v6 mandatory request sequence. Final fidelity requests may
/// fail/abort in actual execution; an incomplete final cannot qualify.
pub fn required_requests(phase: Phase) -> Vec<Request> {
    let mut result = vec![request(64, 8, Cache::Cold), request(512, 64, Cache::Cold)];
    if phase != Phase::Screen {
        result.push(request(512, 64, Cache::Cold));
    }
    if phase == Phase::Final {
        result.push(request(2048, 64, Cache::Cold));
        result.push(request(8192, 64, Cache::Cold));
    }
    result
}

/// Optional separately budgeted fidelity, not mandatory final qualification.
pub fn independent_fidelity(phase: Phase, tokens: u32) -> Option<Request> {
    (matches!(phase, Phase::Screen | Phase::Verify) && matches!(tokens, 2048 | 8192))
        .then_some(request(tokens, 64, Cache::Cold))
}

/// Optional prefix comparison from Python v6, allowed only after final
/// qualification/remaining-budget decisions by its owning caller.
pub fn optional_prefix(phase: Phase) -> Option<[Request; 3]> {
    (phase == Phase::Final).then_some([
        request(2048, 64, Cache::Cold),
        request(2048, 8, Cache::Populate),
        request(2048, 64, Cache::Warm),
    ])
}

/// Exact deterministic ASCII input text from adapter.Server.bench_prompt.
/// The actual reviewed tokenizer must subsequently provide at least n tokens;
/// this function makes no assertion about token count or model equivalence.
pub fn prompt_text(n: u32) -> Option<String> {
    if !matches!(n, 64 | 512 | 2048 | 8192) { return None; }
    let mut text = String::from("A structured technical archive follows. Each record describes a different observation.\n");
    for i in 0..(32_u32.max(n / 17 + 20)) {
        writeln!(text, "Record {i:05}: an instrument measures temperature, pressure, throughput, memory usage and elapsed time. The observation is independent of the previous record.").ok()?;
    }
    Some(text)
}

/// Require exactly the requested prefix of the actual tokenizer result.
/// Negative or short token streams abstain; no synthetic token padding.
pub fn token_prefix(n: u32, tokens: &[i64]) -> Option<Vec<i64>> {
    if !matches!(n, 64 | 512 | 2048 | 8192) { return None; }
    // A generous fixed cap for the deterministic generated text, not an
    // assumption about a model's actual tokenizer.
    if tokens.len() > 262_144 || tokens.iter().any(|&v| v < 0) { return None; }
    Some(tokens.get(..n as usize)?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use sha2::{Digest, Sha256};

    #[test]
    fn exact_python_prompt_text_vectors() {
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/o03_1_v6_prompt_text.json")).unwrap();
        for case in fixtures.as_array().unwrap() {
            let n = case["prompt_tokens"].as_u64().unwrap() as u32;
            let text = prompt_text(n).unwrap();
            let hash: String = Sha256::digest(text.as_bytes()).iter()
                .map(|b| format!("{b:02x}")).collect();
            assert_eq!(text.len() as u64, case["utf8_bytes"].as_u64().unwrap());
            assert_eq!(text.lines().count() as u64 - 1, case["records"].as_u64().unwrap());
            assert_eq!(Some(hash.as_str()), case["text_sha256"].as_str());
        }
        assert!(prompt_text(524_288).is_none());
    }

    #[test]
    fn phase_requests_and_optional_fidelity_remain_separate() {
        let shape = |p| required_requests(p).iter()
            .map(|r| (r.prompt_tokens(), r.generated_tokens())).collect::<Vec<_>>();
        assert_eq!(shape(Phase::Screen), vec![(64,8),(512,64)]);
        assert_eq!(shape(Phase::Reference), vec![(64,8),(512,64),(512,64)]);
        assert_eq!(shape(Phase::Verify), shape(Phase::Reference));
        assert_eq!(shape(Phase::Final), vec![(64,8),(512,64),(512,64),(2048,64),(8192,64)]);
        assert!(independent_fidelity(Phase::Screen,8192).is_some());
        assert!(independent_fidelity(Phase::Final,8192).is_none());
        assert!(independent_fidelity(Phase::Verify,4096).is_none());
        assert!(optional_prefix(Phase::Reference).is_none());
        let prefix = optional_prefix(Phase::Final).unwrap();
        assert_eq!(prefix.map(Request::cache), [Cache::Cold,Cache::Populate,Cache::Warm]);
        assert!(prefix[0].fits_capacity(524288));
        assert!(!prefix[0].fits_capacity(524287));
    }

    #[test]
    fn exact_occupancy_missing_counters_and_truncation() {
        let cold = required_requests(Phase::Screen)[1];
        let good = Counters {
            evaluated_prompt: Some(512), cached_prompt: Some(0), generated: Some(64),
            streamed: Some(64), truncated: Some(false), reported_total_prompt: None,
            reported_generated: None,
        };
        assert!(cold.accepts_counts(good));
        assert!(!cold.accepts_counts(Counters {cached_prompt:None,..good}));
        assert!(!cold.accepts_counts(Counters {truncated:None,..good}));
        assert!(!cold.accepts_counts(Counters {truncated:Some(true),..good}));
        assert!(!cold.accepts_counts(Counters {evaluated_prompt:Some(511),cached_prompt:Some(1),..good}));
        assert!(!cold.accepts_counts(Counters {streamed:Some(63),..good}));
        assert!(!cold.accepts_counts(Counters {reported_total_prompt:Some(524288),..good}));
        assert!(!cold.accepts_counts(Counters {evaluated_prompt:Some(u64::MAX),cached_prompt:Some(1),..good}));
    }

    #[test]
    fn warm_measurement_requires_real_cache_reuse() {
        let requests = optional_prefix(Phase::Final).unwrap();
        let warm = Counters {
            evaluated_prompt: Some(8), cached_prompt: Some(2040), generated: Some(64),
            streamed: Some(64), truncated: Some(false), ..Counters::default()
        };
        assert!(requests[2].accepts_counts(warm));
        assert!(!requests[0].accepts_counts(warm));
        assert!(!requests[2].accepts_counts(Counters {evaluated_prompt:Some(2048),cached_prompt:Some(0),..warm}));
        assert!(!requests[2].accepts_counts(Counters {evaluated_prompt:Some(7),..warm}));
        assert!(requests[1].accepts_counts(Counters {generated:Some(8),streamed:Some(8),..warm}));
    }

    #[test]
    fn token_prefix_never_invents_occupancy() {
        let tokens: Vec<i64> = (0..520).collect();
        assert_eq!(token_prefix(512,&tokens).unwrap(), tokens[..512]);
        assert!(token_prefix(512,&tokens[..511]).is_none());
        assert!(token_prefix(64,&[-1;64]).is_none());
        assert!(token_prefix(64,&vec![0;262145]).is_none());
        assert!(token_prefix(100,&tokens).is_none());
    }
}
