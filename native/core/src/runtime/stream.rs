//! R03.1: bounded cold-completion request and SSE codec, plus the optional
//! v6 prefix-cache (`cache_prompt`) variant of the same request.
//! No HTTP client, endpoint, process, authorization or persistence.
//! A future trusted native transport must independently enforce its I/O
//! deadline, cancel the owned request, and verify supervisor cleanup.

use super::REFERENCE_CONTEXT;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const MAX_OUTPUT_TOKENS: u32 = 4096;
pub const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_EVENTS: usize = 65_536;
/// The caller retains unconsumed input and receives at most one event per pull.
pub const MAX_FEED_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    InvalidRequest,
    RequestTooLarge,
    Cancelled,
    Deadline,
    LineLimit,
    ResponseLimit,
    EventLimit,
    InvalidFrame,
    InvalidEvent,
    RuntimeReportedError,
    TokenMismatch,
    InvalidTiming,
    UnexpectedTerminal,
    Disconnected,
    Closed,
}

/// A non-executable request description for the reviewed native completion
/// endpoint: cold by default, or `with_prompt_cache` for the optional v6
/// prefix triple. The token sequence and serialized body are never logged here.
pub struct ColdRequest {
    body: Vec<u8>,
    prompt_tokens: u32,
    output_tokens: u32,
    prompt_cache: bool,
}

#[derive(Serialize)]
struct RequestWire<'a> {
    prompt: &'a [u32],
    n_predict: u32,
    temperature: f64,
    seed: u32,
    top_k: u32,
    top_p: f64,
    min_p: f64,
    repeat_penalty: f64,
    ignore_eos: bool,
    cache_prompt: bool,
    stream: bool,
    return_tokens: bool,
}

impl ColdRequest {
    /// Preserve the existing cold v6 sampling/explicit-token settings.
    /// Reference context capacity is not actual prompt occupancy.
    pub fn new(prompt: &[u32], output_tokens: u32) -> Result<Self, StreamError> {
        Self::build(prompt, output_tokens, false)
    }

    /// The optional v6 prefix populate/warm request: identical settings with
    /// `cache_prompt: true`. Its final accounting must report the cache count,
    /// and evaluated plus cached prompt tokens must equal the prompt length.
    pub fn with_prompt_cache(prompt: &[u32], output_tokens: u32) -> Result<Self, StreamError> {
        Self::build(prompt, output_tokens, true)
    }

    fn build(prompt: &[u32], output_tokens: u32, prompt_cache: bool) -> Result<Self, StreamError> {
        let prompt_tokens = u32::try_from(prompt.len()).map_err(|_| StreamError::InvalidRequest)?;
        if prompt_tokens == 0
            || output_tokens == 0
            || output_tokens > MAX_OUTPUT_TOKENS
            || prompt_tokens.checked_add(output_tokens).is_none_or(|n| n > REFERENCE_CONTEXT)
            || prompt.iter().any(|&id| id > i32::MAX as u32)
        {
            return Err(StreamError::InvalidRequest);
        }
        let body = serde_json::to_vec(&RequestWire {
            prompt,
            n_predict: output_tokens,
            temperature: 0.0,
            seed: 74123,
            top_k: 1,
            top_p: 1.0,
            min_p: 0.0,
            repeat_penalty: 1.0,
            ignore_eos: true,
            cache_prompt: prompt_cache,
            stream: true,
            return_tokens: true,
        }).map_err(|_| StreamError::InvalidRequest)?;
        if body.len() > MAX_REQUEST_BYTES {
            return Err(StreamError::RequestTooLarge);
        }
        Ok(Self { body, prompt_tokens, output_tokens, prompt_cache })
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }

    pub fn prompt_tokens(&self) -> u32 {
        self.prompt_tokens
    }

    pub fn output_tokens(&self) -> u32 {
        self.output_tokens
    }
}

/// A transient decoded chunk. Deliberately no Debug, persistence or implicit
/// tokenization: text chunks and raw runtime token IDs are distinct.
pub enum StreamEvent {
    Chunk { content: String, token_ids: Vec<u32> },
    FinalObserved,
    EndMarker,
}

pub struct Advance {
    pub consumed: usize,
    pub event: Option<StreamEvent>,
}

/// Provider-reported accounting only. Not a measurement, qualified result,
/// proof of model quality or evidence of actual context allocation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompletionAccounting {
    pub prompt_tokens: u32,
    pub cached_tokens: u32,
    pub generated_tokens: u32,
    pub native_prompt_ms: f64,
    pub native_generation_ms: f64,
}

// Deserialize only JSON objects, never a positional representation of a
// struct. The map deserializer preserves duplicate-field detection for the
// recognized schema, including nested accounting fields.
pub(super) struct Object<T>(pub(super) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for ObjectVisitor<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(map)).map(Object)
            }
        }
        deserializer.deserialize_map(ObjectVisitor(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
struct WireEvent {
    stop: bool,
    #[serde(default)]
    content: String,
    #[serde(default)]
    tokens: Vec<u32>,
    #[serde(default)]
    truncated: Option<bool>,
    #[serde(default)]
    timings: Option<Object<WireTimings>>,
    #[serde(default)]
    tokens_predicted: Option<u32>,
    #[serde(default)]
    usage: Option<Object<WireUsage>>,
    #[serde(default)]
    error: Option<serde::de::IgnoredAny>,
}

// Defaults apply only to omitted fields. A reported null must still fail
// the same integer check as any other malformed cache counter.
fn reported_u32<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct WireTimings {
    prompt_n: u32,
    predicted_n: u32,
    #[serde(default, deserialize_with = "reported_u32")]
    cache_n: Option<u32>,
    #[serde(default)]
    draft_n: u32,
    #[serde(default)]
    draft_n_accepted: u32,
    prompt_ms: f64,
    predicted_ms: f64,
}

#[derive(Deserialize)]
struct WireUsage {
    prompt_tokens: u32,
    completion_tokens: u32,
}

#[derive(Clone, Copy)]
enum Phase {
    Reading,
    Final(CompletionAccounting),
    EndMarker(CompletionAccounting),
    Closed,
    Failed,
}

/// A pull-oriented SSE subset: LF or CRLF, one data line per event, blank
/// delimiter, optional comment lines, explicit final accounting and optional
/// [DONE]. Unknown SSE fields and ambiguous/multiline events refuse.
/// Input may be split anywhere, including inside UTF-8/JSON. The decoder
/// never accumulates a queue of events or a transcript.
pub struct CompletionStream {
    expected_prompt: u32,
    expected_output: u32,
    prompt_cache: bool,
    deadline: Instant,
    phase: Phase,
    line: Vec<u8>,
    data: Option<Vec<u8>>,
    response_bytes: usize,
    events: usize,
    streamed_tokens: u32,
    reported_cache_count: Option<u32>,
}

impl CompletionStream {
    pub fn new(request: &ColdRequest, deadline: Instant) -> Self {
        Self {
            expected_prompt: request.prompt_tokens,
            expected_output: request.output_tokens,
            prompt_cache: request.prompt_cache,
            deadline,
            phase: Phase::Reading,
            line: Vec::new(),
            data: None,
            response_bytes: 0,
            events: 0,
            streamed_tokens: 0,
            reported_cache_count: None,
        }
    }

    /// The caller must handle the returned event before feeding more bytes.
    /// Passing an empty slice checks cancellation/deadline without reading.
    /// The trusted transport must separately bound blocking I/O.
    pub fn advance(&mut self, input: &[u8], cancel: &AtomicBool) -> Result<Advance, StreamError> {
        let step = self.advance_at(input, Instant::now(), cancel)?;
        // Parsing itself may have consumed the remainder of the budget.
        if let Err(error) = self.check(Instant::now(), cancel) {
            self.fail();
            return Err(error);
        }
        Ok(step)
    }

    fn check(&self, now: Instant, cancel: &AtomicBool) -> Result<(), StreamError> {
        if matches!(self.phase, Phase::Closed | Phase::Failed) {
            return Err(StreamError::Closed);
        }
        if cancel.load(Ordering::Acquire) {
            return Err(StreamError::Cancelled);
        }
        if now >= self.deadline {
            return Err(StreamError::Deadline);
        }
        Ok(())
    }

    fn fail(&mut self) {
        self.phase = Phase::Failed;
        self.line.clear();
        self.data = None;
    }

    fn advance_at(&mut self, input: &[u8], now: Instant, cancel: &AtomicBool) -> Result<Advance, StreamError> {
        let result = self.advance_inner(input, now, cancel);
        if result.is_err() {
            self.fail();
        }
        result
    }

    fn advance_inner(&mut self, input: &[u8], now: Instant, cancel: &AtomicBool) -> Result<Advance, StreamError> {
        self.check(now, cancel)?;
        for (index, &byte) in input.iter().take(MAX_FEED_BYTES).enumerate() {
            if self.response_bytes >= MAX_RESPONSE_BYTES {
                return Err(StreamError::ResponseLimit);
            }
            self.response_bytes += 1;
            if byte == b'\n' {
                if let Some(event) = self.complete_line()? {
                    self.check(now, cancel)?;
                    return Ok(Advance { consumed: index + 1, event: Some(event) });
                }
            } else {
                if self.line.len() >= MAX_LINE_BYTES {
                    return Err(StreamError::LineLimit);
                }
                self.line.push(byte);
            }
        }
        self.check(now, cancel)?;
        Ok(Advance { consumed: input.len().min(MAX_FEED_BYTES), event: None })
    }

    fn complete_line(&mut self) -> Result<Option<StreamEvent>, StreamError> {
        let mut line = std::mem::take(&mut self.line);
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.is_empty() {
            return match self.data.take() {
                Some(data) => self.decode_event(&data).map(Some),
                None => Ok(None),
            };
        }
        if line[0] == b':' {
            return Ok(None);
        }
        if !line.starts_with(b"data:") || self.data.is_some() {
            return Err(StreamError::InvalidFrame);
        }
        self.data = Some(line);
        Ok(None)
    }

    fn decode_event(&mut self, data: &[u8]) -> Result<StreamEvent, StreamError> {
        if self.events >= MAX_EVENTS {
            return Err(StreamError::EventLimit);
        }
        self.events += 1;
        let raw = &data[5..];
        let raw = raw.strip_prefix(b" ").unwrap_or(raw);
        if raw == b"[DONE]" {
            let Phase::Final(accounting) = self.phase else {
                return Err(StreamError::UnexpectedTerminal);
            };
            self.phase = Phase::EndMarker(accounting);
            return Ok(StreamEvent::EndMarker);
        }
        if !matches!(self.phase, Phase::Reading) {
            return Err(StreamError::UnexpectedTerminal);
        }
        // Typed serde decoding rejects duplicate recognized fields, wrong
        // scalar types and invalid JSON; unknown upstream fields are ignored.
        let Object(wire): Object<WireEvent> = serde_json::from_slice(raw)
            .map_err(|_| StreamError::InvalidEvent)?;
        if wire.error.is_some() {
            return Err(StreamError::RuntimeReportedError);
        }
        if wire.tokens.iter().any(|&id| id > i32::MAX as u32) {
            return Err(StreamError::TokenMismatch);
        }
        if !wire.stop {
            if wire.timings.is_some() || wire.usage.is_some() || wire.truncated == Some(true) {
                return Err(StreamError::UnexpectedTerminal);
            }
            let count = u32::try_from(wire.tokens.len()).map_err(|_| StreamError::TokenMismatch)?;
            self.streamed_tokens = self.streamed_tokens.checked_add(count)
                .filter(|&n| n <= self.expected_output)
                .ok_or(StreamError::TokenMismatch)?;
            if wire.tokens_predicted.is_some_and(|n| n > self.expected_output) {
                return Err(StreamError::TokenMismatch);
            }
            return Ok(StreamEvent::Chunk { content: wire.content, token_ids: wire.tokens });
        }

        // Match the existing cold, non-speculative v6 accounting: do not
        // double-count the final object's summary text or token list.
        let Object(timings) = wire.timings.ok_or(StreamError::UnexpectedTerminal)?;
        // A prompt-cache request must report its cache count; evaluated plus
        // cached tokens then account for the whole prompt. Cold is unchanged.
        let cached_tokens = match (self.prompt_cache, timings.cache_n) {
            (true, None) => return Err(StreamError::TokenMismatch),
            (_, count) => count.unwrap_or(0),
        };
        if wire.truncated != Some(false)
            || timings.prompt_n.checked_add(cached_tokens) != Some(self.expected_prompt)
            || (!self.prompt_cache && cached_tokens != 0)
            || timings.predicted_n != self.expected_output
            || self.streamed_tokens != self.expected_output
            || timings.draft_n != 0
            || timings.draft_n_accepted != 0
            || wire.tokens_predicted.is_some_and(|n| n != self.expected_output)
            || wire.usage.is_some_and(|Object(u)| {
                u.prompt_tokens != self.expected_prompt || u.completion_tokens != self.expected_output
            })
        {
            return Err(StreamError::TokenMismatch);
        }
        if !timings.prompt_ms.is_finite() || timings.prompt_ms <= 0.0
            || !timings.predicted_ms.is_finite() || timings.predicted_ms <= 0.0
        {
            return Err(StreamError::InvalidTiming);
        }
        self.reported_cache_count = timings.cache_n;
        self.phase = Phase::Final(CompletionAccounting {
            prompt_tokens: timings.prompt_n,
            cached_tokens,
            generated_tokens: timings.predicted_n,
            native_prompt_ms: timings.prompt_ms,
            native_generation_ms: timings.predicted_ms,
        });
        Ok(StreamEvent::FinalObserved)
    }

    /// Call only after the trusted source reports clean end-of-body/EOF.
    /// A final event alone is not success; truncated framing, cancellation,
    /// deadline, duplicate terminal data and premature EOF fail closed.
    pub fn finish(&mut self, cancel: &AtomicBool) -> Result<CompletionAccounting, StreamError> {
        self.finish_at(Instant::now(), cancel)
    }

    /// The actual wire counter is available only after successful end-of-body.
    pub(crate) fn observed_cached_tokens(&self) -> Option<u32> {
        if matches!(self.phase, Phase::Closed) {
            self.reported_cache_count
        } else {
            None
        }
    }

    fn finish_at(&mut self, now: Instant, cancel: &AtomicBool) -> Result<CompletionAccounting, StreamError> {
        let result = (|| {
            self.check(now, cancel)?;
            if !self.line.is_empty() || self.data.is_some() {
                return Err(StreamError::InvalidFrame);
            }
            match self.phase {
                Phase::Final(accounting) | Phase::EndMarker(accounting) => Ok(accounting),
                _ => Err(StreamError::Disconnected),
            }
        })();
        if result.is_ok() {
            self.phase = Phase::Closed;
        } else {
            self.fail();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fixture_request(output: u32) -> ColdRequest {
        ColdRequest::new(&[1, 2, 3], output).unwrap()
    }

    fn decoder(output: u32, start: Instant) -> CompletionStream {
        CompletionStream::new(&fixture_request(output), start + Duration::from_secs(2))
    }

    fn event(json: &str) -> String {
        format!("data: {json}\n\n")
    }

    fn final_event(output: u32) -> String {
        event(&format!(r#"{{"stop":true,"truncated":false,"timings":{{"prompt_n":3,"predicted_n":{output},"cache_n":0,"prompt_ms":1.5,"predicted_ms":2.5}},"tokens_predicted":{output},"usage":{{"prompt_tokens":3,"completion_tokens":{output}}}}}"#))
    }

    fn pump(
        stream: &mut CompletionStream,
        input: &[u8],
        fragment: usize,
        now: Instant,
        cancel: &AtomicBool,
    ) -> Result<Vec<StreamEvent>, StreamError> {
        let mut cursor = 0;
        let mut events = Vec::new();
        while cursor < input.len() {
            let end = cursor.saturating_add(fragment).min(input.len());
            let next = stream.advance_at(&input[cursor..end], now, cancel)?;
            assert!(next.consumed > 0 && next.consumed <= end - cursor);
            cursor += next.consumed;
            if let Some(event) = next.event {
                events.push(event);
            }
        }
        Ok(events)
    }

    #[test]
    fn cold_request_preserves_sampling_and_bounds_occupancy() {
        let request = fixture_request(2);
        let wire: serde_json::Value = serde_json::from_slice(request.body()).unwrap();
        assert_eq!(wire["prompt"], serde_json::json!([1, 2, 3]));
        assert_eq!(wire["n_predict"], 2);
        assert_eq!(wire["seed"], 74123);
        assert_eq!(wire["temperature"], 0.0);
        assert_eq!(wire["top_k"], 1);
        assert_eq!(wire["top_p"], 1.0);
        assert_eq!(wire["min_p"], 0.0);
        assert_eq!(wire["repeat_penalty"], 1.0);
        assert_eq!(wire["ignore_eos"], true);
        assert_eq!(wire["cache_prompt"], false);
        assert_eq!(wire["stream"], true);
        assert_eq!(wire["return_tokens"], true);
        assert_eq!(request.prompt_tokens(), 3);
        assert_eq!(request.output_tokens(), 2);
        assert!(matches!(ColdRequest::new(&[], 2), Err(StreamError::InvalidRequest)));
        assert!(matches!(ColdRequest::new(&[1], 0), Err(StreamError::InvalidRequest)));
        assert!(matches!(ColdRequest::new(&[1], MAX_OUTPUT_TOKENS + 1), Err(StreamError::InvalidRequest)));
        assert!(matches!(ColdRequest::new(&[u32::MAX], 1), Err(StreamError::InvalidRequest)));
        assert!(matches!(ColdRequest::new(&vec![1; REFERENCE_CONTEXT as usize], 1), Err(StreamError::InvalidRequest)));
    }

    #[test]
    fn prompt_cache_request_requires_reported_cache_accounting() {
        let request = ColdRequest::with_prompt_cache(&[1, 2, 3], 1).unwrap();
        let wire: serde_json::Value = serde_json::from_slice(request.body()).unwrap();
        let cold: serde_json::Value = serde_json::from_slice(fixture_request(1).body()).unwrap();
        assert_eq!(wire["cache_prompt"], true);
        // Only the cache flag differs from the cold wire.
        assert_eq!(wire.as_object().unwrap().len(), cold.as_object().unwrap().len());
        assert!(wire.as_object().unwrap().iter().all(|(k, v)| k == "cache_prompt" || cold[k] == *v));
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let chunk = event(r#"{"stop":false,"tokens":[7]}"#);
        let reused = final_event(1).replace(r#""prompt_n":3,"predicted_n":1,"cache_n":0"#,
            r#""prompt_n":1,"predicted_n":1,"cache_n":2"#);
        let mut stream = CompletionStream::new(&request, start + Duration::from_secs(2));
        pump(&mut stream, format!("{chunk}{reused}").as_bytes(), 5, start, &cancel).unwrap();
        let accounting = stream.finish_at(start, &cancel).unwrap();
        assert_eq!((accounting.prompt_tokens, accounting.cached_tokens), (1, 2));
        assert_eq!(stream.observed_cached_tokens(), Some(2));
        for invalid in [
            final_event(1).replace(r#""cache_n":0,"#, ""),
            reused.replace(r#""cache_n":2"#, r#""cache_n":1"#),
            reused.replace(r#""prompt_n":1"#, r#""prompt_n":2"#),
        ] {
            let mut stream = CompletionStream::new(&request, start + Duration::from_secs(2));
            assert_eq!(pump(&mut stream, format!("{chunk}{invalid}").as_bytes(), 5, start, &cancel).err(),
                Some(StreamError::TokenMismatch));
        }
        // The cold decoder still refuses any reported reuse.
        let mut stream = decoder(1, start);
        assert_eq!(pump(&mut stream, format!("{chunk}{reused}").as_bytes(), 5, start, &cancel).err(),
            Some(StreamError::TokenMismatch));
    }

    #[test]
    fn fragmented_fake_runtime_preserves_raw_token_accounting_and_utf8() {
        let first = event(r#"{"stop":false,"content":"é","tokens":[7]}"#).replace('\n', "\r\n");
        let second = event(r#"{"stop":false,"content":" second","tokens":[8]}"#);
        let body = format!(": fixture\n\n{first}{second}{}data: [DONE]\n\n", final_event(2));
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        for size in [1, 2, 7, 64, MAX_FEED_BYTES] {
            let mut stream = decoder(2, start);
            let events = pump(&mut stream, body.as_bytes(), size, start, &cancel).unwrap();
            assert_eq!(events.len(), 4);
            match &events[0] {
                StreamEvent::Chunk { content, token_ids } => {
                    assert_eq!(content, "é");
                    assert_eq!(token_ids.as_slice(), &[7]);
                }
                _ => panic!("missing first chunk"),
            }
            assert!(matches!(&events[2], StreamEvent::FinalObserved));
            assert!(matches!(&events[3], StreamEvent::EndMarker));
            assert_eq!(stream.observed_cached_tokens(), None);
            let accounting = stream.finish_at(start, &cancel).unwrap();
            assert_eq!(stream.observed_cached_tokens(), Some(0));
            assert_eq!(accounting.prompt_tokens, 3);
            assert_eq!(accounting.cached_tokens, 0);
            assert_eq!(accounting.generated_tokens, 2);
            assert_eq!(accounting.native_prompt_ms, 1.5);
            assert_eq!(stream.finish_at(start, &cancel), Err(StreamError::Closed));
        }
    }

    #[test]
    fn omitted_cache_counter_retains_legacy_accounting_without_observation() {
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let chunk = event(r#"{"stop":false,"tokens":[7]}"#);
        let final_event = final_event(1).replace(r#""cache_n":0,"#, "");
        let body = format!("{chunk}{final_event}");
        let mut stream = decoder(1, start);
        pump(&mut stream, body.as_bytes(), 7, start, &cancel).unwrap();
        assert_eq!(stream.finish_at(start, &cancel).unwrap().cached_tokens, 0);
        assert_eq!(stream.observed_cached_tokens(), None);
    }

    #[test]
    fn pull_backpressure_consumes_only_through_first_event() {
        let first = event(r#"{"stop":false,"tokens":[7]}"#);
        let second = event(r#"{"stop":false,"tokens":[8]}"#);
        let body = format!("{first}{second}{}", final_event(2));
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let mut stream = decoder(2, start);
        let step = stream.advance_at(body.as_bytes(), start, &cancel).unwrap();
        assert_eq!(step.consumed, first.len());
        assert!(matches!(step.event, Some(StreamEvent::Chunk { .. })));
        let tail = pump(&mut stream, &body.as_bytes()[step.consumed..], MAX_FEED_BYTES, start, &cancel).unwrap();
        assert_eq!(tail.len(), 2);
        assert_eq!(stream.finish_at(start, &cancel).unwrap().generated_tokens, 2);
    }

    #[test]
    fn malformed_events_duplicate_critical_fields_and_unknown_frames_refuse() {
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        for bad in [
            event(r#"{"stop":false,"stop":true,"tokens":[1]}"#),
            event(r#"{"stop":false,"tokens":[1],"tokens":[2]}"#),
            event(r#"{"stop":false,"tokens":[-1]}"#),
            event(r#"{"stop":false,"tokens":[true]}"#),
            event(r#"{"stop":false,"tokens":[4294967295]}"#),
            event(r#"{"content":"missing stop"}"#),
            event(r#"[false,"",[]]"#),
            event(r#"{"stop":true,"timings":[3,1,0,0,0,1.5,2.5],"truncated":false}"#),
            event(r#"{"stop":false,"error":{"message":"untrusted"}}"#),
            "event: custom\n\n".to_owned(),
            "data: {\"stop\":false}\ndata: {}\n\n".to_owned(),
        ] {
            let mut stream = decoder(1, start);
            assert!(pump(&mut stream, bad.as_bytes(), 5, start, &cancel).is_err());
            assert!(matches!(stream.advance_at(b"", start, &cancel), Err(StreamError::Closed)));
        }
    }

    #[test]
    fn refuses_final_counter_truncation_cache_draft_and_timing_mismatches() {
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let chunk = event(r#"{"stop":false,"tokens":[7]}"#);
        let valid = final_event(1);
        for bad in [
            valid.replace("\"prompt_n\":3", "\"prompt_n\":4"),
            valid.replace("\"predicted_n\":1", "\"predicted_n\":2"),
            valid.replace("\"cache_n\":0", "\"cache_n\":1"),
            valid.replace("\"cache_n\":0", "\"cache_n\":0,\"cache_n\":0"),
            valid.replace("\"cache_n\":0", "\"cache_n\":0,\"draft_n\":1"),
            valid.replace("\"truncated\":false", "\"truncated\":true"),
            valid.replace("\"prompt_ms\":1.5", "\"prompt_ms\":0"),
            valid.replace("\"completion_tokens\":1", "\"completion_tokens\":2"),
            valid.replace("{\"prompt_tokens\":3,\"completion_tokens\":1}", "[3,1]"),
            valid.replace("\"prompt_n\":3", "\"prompt_n\":3,\"prompt_n\":3"),
        ] {
            let mut stream = decoder(1, start);
            pump(&mut stream, chunk.as_bytes(), 8, start, &cancel).unwrap();
            assert!(pump(&mut stream, bad.as_bytes(), 8, start, &cancel).is_err());
            assert_eq!(stream.finish_at(start, &cancel), Err(StreamError::Closed));
        }
        let mut stream = decoder(1, start);
        assert!(matches!(pump(&mut stream, valid.as_bytes(), 8, start, &cancel), Err(StreamError::TokenMismatch)));
        let mut stream = decoder(1, start);
        let excessive = event(r#"{"stop":false,"tokens":[7,8]}"#);
        assert!(matches!(pump(&mut stream, excessive.as_bytes(), 8, start, &cancel), Err(StreamError::TokenMismatch)));
    }

    #[test]
    fn disconnect_cancel_deadline_and_trailing_data_never_complete() {
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let chunk = event(r#"{"stop":false,"tokens":[7]}"#);
        let complete = format!("{chunk}{}", final_event(1));
        let mut stream = decoder(1, start);
        pump(&mut stream, chunk.as_bytes(), 1, start, &cancel).unwrap();
        assert_eq!(stream.finish_at(start, &cancel), Err(StreamError::Disconnected));
        let mut stream = decoder(1, start);
        assert!(matches!(pump(&mut stream, b"data: [DONE]\n\n", 1, start, &cancel), Err(StreamError::UnexpectedTerminal)));
        let mut stream = decoder(1, start);
        pump(&mut stream, complete.as_bytes(), 9, start, &cancel).unwrap();
        pump(&mut stream, b"data:", 1, start, &cancel).unwrap();
        assert_eq!(stream.finish_at(start, &cancel), Err(StreamError::InvalidFrame));
        let mut stream = decoder(1, start);
        pump(&mut stream, complete.as_bytes(), 9, start, &cancel).unwrap();
        assert!(matches!(pump(&mut stream, chunk.as_bytes(), 1, start, &cancel), Err(StreamError::UnexpectedTerminal)));
        let mut stream = decoder(1, start);
        pump(&mut stream, complete.as_bytes(), 9, start, &cancel).unwrap();
        cancel.store(true, Ordering::Release);
        assert_eq!(stream.finish_at(start, &cancel), Err(StreamError::Cancelled));
        cancel.store(false, Ordering::Release);
        let mut stream = decoder(1, start);
        assert!(matches!(stream.advance_at(b"", start + Duration::from_secs(2), &cancel), Err(StreamError::Deadline)));
    }

    #[test]
    fn long_fake_stream_and_response_line_event_caps() {
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        let mut stream = decoder(1024, start);
        let chunk = event(r#"{"stop":false,"tokens":[7]}"#);
        for _ in 0..1024 {
            let events = pump(&mut stream, chunk.as_bytes(), 3, start, &cancel).unwrap();
            assert_eq!(events.len(), 1);
        }
        pump(&mut stream, final_event(1024).as_bytes(), 11, start, &cancel).unwrap();
        assert_eq!(stream.finish_at(start, &cancel).unwrap().generated_tokens, 1024);

        let mut stream = decoder(1, start);
        let long = vec![b'x'; MAX_LINE_BYTES + 1];
        assert!(matches!(pump(&mut stream, &long, MAX_FEED_BYTES, start, &cancel), Err(StreamError::LineLimit)));
        let mut stream = decoder(1, start);
        stream.response_bytes = MAX_RESPONSE_BYTES - 1;
        assert!(matches!(stream.advance_at(b"\n\n", start, &cancel), Err(StreamError::ResponseLimit)));
        let mut stream = decoder(1, start);
        stream.events = MAX_EVENTS;
        assert!(matches!(pump(&mut stream, chunk.as_bytes(), 8, start, &cancel), Err(StreamError::EventLimit)));
    }
}
