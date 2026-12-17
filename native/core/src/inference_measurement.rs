//! Bind the merged R03.1 cold codec to the O v6 measurement record, and the
//! optional v6 prefix-cache triple to its separate warm record, and drive one
//! measurement over caller-supplied stream bytes under the supervisor guard.
//! No endpoint, model/tokenizer invocation, process or execution authority.
use crate::runtime::stream::{ColdRequest, CompletionStream, StreamError, StreamEvent};
use crate::supervision::{ControllerEvent, GuardSession, StopReason};
use autoference_contracts::qualification::{
    v6_measurement::{ColdSample, Refusal, Timing, WarmSample},
    v6_repetition::Observation,
    v6_workload::{self, Cache, Counters, Phase, Request},
};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum MeasurementError {
    UnsupportedRequest,
    InvalidClock,
    Codec(StreamError),
    Measurement(Refusal),
    Failed,
}

pub struct ColdMeasurement {
    request: Request,
    encoded: ColdRequest,
    stream: CompletionStream,
    start: Instant,
    deadline: Instant,
    last: Instant,
    first: Option<Instant>,
    ids: Vec<u32>,
    failed: bool,
}

impl ColdMeasurement {
    /// Trusted caller supplies the actual generated-text tokenizer output and
    /// request start, before dispatch. No arbitrary endpoint or raw prompt text.
    /// R03.2 must independently enforce transport and cleanup deadlines and
    /// bind the generated-text tokenizer to the admitted runtime/model.
    pub fn new(request:Request,tokenized:&[i64],start:Instant,deadline:Instant,
        cancel:&AtomicBool)->Result<Self,MeasurementError> {
        Self::open(request,request.cache()==Cache::Cold,tokenized,start,deadline,cancel)
    }

    fn open(request:Request,allowed:bool,tokenized:&[i64],start:Instant,deadline:Instant,
        cancel:&AtomicBool)->Result<Self,MeasurementError> {
        if cancel.load(Ordering::Acquire) {
            return Err(MeasurementError::Codec(StreamError::Cancelled));
        }
        let now=Instant::now();
        if start>now || now>=deadline || start>=deadline {
            return Err(MeasurementError::InvalidClock);
        }
        if !allowed ||
            !request.fits_capacity(u64::from(crate::runtime::REFERENCE_CONTEXT))
        {return Err(MeasurementError::UnsupportedRequest);}
        let prefix=v6_workload::token_prefix(request.prompt_tokens(),tokenized)
            .ok_or(MeasurementError::UnsupportedRequest)?;
        let ids:Vec<u32>=prefix.into_iter().map(|n|u32::try_from(n).ok())
            .collect::<Option<_>>().ok_or(MeasurementError::UnsupportedRequest)?;
        let encoded=if request.cache()==Cache::Cold {
            ColdRequest::new(&ids,request.generated_tokens())
        } else {
            ColdRequest::with_prompt_cache(&ids,request.generated_tokens())
        }.map_err(MeasurementError::Codec)?;
        let stream=CompletionStream::new(&encoded,deadline);
        Ok(Self{request,encoded,stream,start,deadline,last:start,first:None,
            ids:Vec::with_capacity(request.generated_tokens() as usize),failed:false})
    }

    pub fn request_body(&self)->&[u8] {self.encoded.body()}
    /// Count of output token IDs accepted so far; zero after any refusal.
    pub fn streamed_tokens(&self)->usize {self.ids.len()}

    /// Pull one codec event at a time; retain only bounded raw output IDs
    /// until finish, never return or persist content. The trusted transport
    /// supplies bytes and respects the returned consumed count.
    pub fn advance(&mut self,bytes:&[u8],cancel:&AtomicBool)->Result<usize,MeasurementError> {
        if self.failed {return Err(MeasurementError::Failed);}
        let result=(|| {
            let step=self.stream.advance(bytes,cancel).map_err(MeasurementError::Codec)?;
            let now=Instant::now();
            if now>=self.deadline {return Err(MeasurementError::Codec(StreamError::Deadline));}
            if now<self.last {return Err(MeasurementError::InvalidClock);}
            self.last=now;
            if let Some(StreamEvent::Chunk{content,token_ids})=step.event {
                if self.first.is_none()&&(!content.is_empty()||!token_ids.is_empty()) {
                    self.first=Some(now);
                }
                if self.ids.len().checked_add(token_ids.len())
                    .is_none_or(|n|n>self.request.generated_tokens() as usize)
                {return Err(MeasurementError::Codec(StreamError::TokenMismatch));}
                self.ids.extend(token_ids);
            }
            Ok(step.consumed)
        })();
        if result.is_err() {self.failed=true;self.ids.clear();}
        result
    }

    /// Call only after a trusted clean end-of-body; a final SSE event alone
    /// does not qualify. Native v6 requires the cold cache count to have been
    /// reported on the wire. That count does not establish context allocation.
    pub fn finish(self,cancel:&AtomicBool)->Result<ColdSample,MeasurementError> {
        let (request,counts,ids,timing)=self.observed(cancel)?;
        ColdSample::from_observation(request,counts,&ids,timing).map_err(MeasurementError::Measurement)
    }

    fn observed(mut self,cancel:&AtomicBool)
        ->Result<(Request,Counters,Vec<u32>,Timing),MeasurementError> {
        if self.failed {return Err(MeasurementError::Failed);}
        let a=self.stream.finish(cancel).map_err(MeasurementError::Codec)?;
        let end=Instant::now();
        if end>=self.deadline {return Err(MeasurementError::Codec(StreamError::Deadline));}
        if end<self.last {return Err(MeasurementError::InvalidClock);}
        let first=self.first.ok_or(MeasurementError::InvalidClock)?;
        if cancel.load(Ordering::Acquire) {
            return Err(MeasurementError::Codec(StreamError::Cancelled));
        }
        let counts=Counters{
            evaluated_prompt:Some(u64::from(a.prompt_tokens)),
            cached_prompt:self.stream.observed_cached_tokens().map(u64::from),
            generated:Some(u64::from(a.generated_tokens)),
            streamed:Some(self.ids.len() as u64),truncated:Some(false),
            ..Counters::default()
        };
        let timing=Timing{
            native_prompt_ms:a.native_prompt_ms,native_generation_ms:a.native_generation_ms,
            first_chunk_seconds:first.duration_since(self.start).as_secs_f64(),
            wall_seconds:end.duration_since(self.start).as_secs_f64(),
        };
        Ok((self.request,counts,self.ids,timing))
    }
}

/// The result of one step of the optional v6 prefix triple. The populate
/// request is validated but, as in Python (`measure=False`), yields no record.
#[derive(Debug,PartialEq)]
pub enum PrefixStep {
    Cold(ColdSample),
    Populated,
    Warm(WarmSample),
}

/// The optional v6 prefix triple, `optional_prefix(Final)`: every step sends
/// the identical 2048 prompt IDs held here; the cold step without and the
/// populate and warm steps with `cache_prompt`. Whether to run it at all is
/// the caller's final-phase budget decision, as in Python. A failed step
/// ends the triple; the caller must not report a partial comparison.
pub struct PrefixRun {
    prompt:Vec<i64>,
}

impl PrefixRun {
    pub fn new(tokenized:&[i64])->Result<Self,MeasurementError> {
        v6_workload::token_prefix(2048,tokenized).map(|prompt|Self{prompt})
            .ok_or(MeasurementError::UnsupportedRequest)
    }

    /// Step 0 (cold), 1 (populate) or 2 (warm) over the same prompt IDs.
    pub fn measure(&self,step:usize,start:Instant,deadline:Instant,
        cancel:&AtomicBool)->Result<ColdMeasurement,MeasurementError> {
        let request=v6_workload::optional_prefix(Phase::Final).and_then(|r|r.get(step).copied())
            .ok_or(MeasurementError::UnsupportedRequest)?;
        ColdMeasurement::open(request,true,&self.prompt,start,deadline,cancel)
    }
}

impl ColdMeasurement {
    /// Finish one step of a `PrefixRun`. A populate or warm measurement
    /// finished through `finish` is refused, since only cold makes a ColdSample.
    pub fn finish_prefix(self,cancel:&AtomicBool)->Result<PrefixStep,MeasurementError> {
        let (request,counts,ids,timing)=self.observed(cancel)?;
        match request.cache() {
            Cache::Cold=>ColdSample::from_observation(request,counts,&ids,timing).map(PrefixStep::Cold),
            Cache::Populate=>if request.accepts_counts(counts) {Ok(PrefixStep::Populated)}
                else {Err(Refusal::Counts)},
            Cache::Warm=>WarmSample::from_observation(request,counts,&ids,timing).map(PrefixStep::Warm),
        }.map_err(MeasurementError::Measurement)
    }
}

impl ColdMeasurement {
    /// Finish any step as an opaque observation for the repeated prefix
    /// workload (`inference_repetition`), which classifies it; its content is
    /// readable only by `v6_repetition::Run`. Same clean end-of-body,
    /// deadline, clock and cancel checks as `finish`.
    pub fn finish_observed(self,cancel:&AtomicBool)->Result<Observation,MeasurementError> {
        let (request,counts,ids,timing)=self.observed(cancel)?;
        Ok(Observation::new(request,counts,ids,timing))
    }
}

/// Why a guarded measurement stream ended without its result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuardedStreamError<E> {
    /// The guard deadline, a controller event or the cancel flag.
    Stopped(StopReason),
    Measurement(MeasurementError),
    /// The caller's resource sampler or progress report refused.
    Caller(E),
}

/// `ColdMeasurement::finish` or `finish_prefix`.
pub type Finish<T> = fn(ColdMeasurement, &AtomicBool) -> Result<T, MeasurementError>;

/// Measure one request from `stream` under one guard budget, and return a
/// result only after a clean end-of-body. `begin` opens (and may dispatch)
/// the measurement against the guard deadline; `finish` is
/// `ColdMeasurement::finish` or `finish_prefix`.
///
/// Before every read the loop takes `poll`'s monotonic time and controller
/// event, stops on the guard's decision or `cancel` (also when the measurement
/// itself observes `cancel`, as `Stopped(Cancelled)`), then calls `sample` once
/// per new time. Any sampler error ends the run without a result, so a lost
/// or regressed placement or resource readback cannot be ignored.
/// `progress` runs once, with the streamed token count, when the first output
/// tokens are accepted; the remaining bytes are kept and consumed only after
/// the next stop check and sample.
///
/// The caller bounds every read with a finite timeout no longer than its poll
/// interval (for example `TcpStream::set_read_timeout`); a read that blocks
/// indefinitely cannot be stopped here. The caller still owns the process,
/// its cleanup and the controller's terminal report.
pub fn run_guarded_stream<T, E>(
    stream: &mut impl Read,
    guard: &GuardSession,
    cancel: &AtomicBool,
    (begin, finish): (
        impl FnOnce(Instant, &AtomicBool) -> Result<ColdMeasurement, MeasurementError>,
        Finish<T>,
    ),
    mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    mut sample: impl FnMut(Instant) -> Result<(), E>,
    mut progress: impl FnMut(usize) -> Result<(), E>,
) -> Result<T, GuardedStreamError<E>> {
    // The measurement reads the same flag; either check is one cancellation.
    let measured = |error| match error {
        MeasurementError::Codec(StreamError::Cancelled) => {
            GuardedStreamError::Stopped(StopReason::Cancelled)
        }
        // `begin` receives the guard deadline, so this is the guard's stop.
        MeasurementError::Codec(StreamError::Deadline) => {
            GuardedStreamError::Stopped(StopReason::Deadline)
        }
        error => GuardedStreamError::Measurement(error),
    };
    let now = Instant::now();
    let mut measurement = begin(now + guard.remaining(now), cancel).map_err(measured)?;
    let mut buffer = [0; 4096];
    let (mut start, mut end) = (0, 0);
    let mut reported = false;
    let mut last_sample = None;
    loop {
        let (now, event) = poll();
        if let Some(reason) = guard.stop_reason(now, event) {
            return Err(GuardedStreamError::Stopped(reason));
        }
        if cancel.load(Ordering::Acquire) {
            return Err(GuardedStreamError::Stopped(StopReason::Cancelled));
        }
        // A repeated time cannot be a new monitor observation.
        if last_sample != Some(now) {
            sample(now).map_err(GuardedStreamError::Caller)?;
            last_sample = Some(now);
        }
        if start == end {
            match stream.read(&mut buffer) {
                Ok(0) => return finish(measurement, cancel).map_err(measured),
                Ok(count) => (start, end) = (0, count),
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => {
                    // `loopback::Body` fails with its own marker once the
                    // request deadline (the guard's) passes, possibly after the
                    // check above: report the guard's decision. Any other error,
                    // a crash included, is a disconnect.
                    if crate::runtime::loopback::deadline_passed(&error) {
                        // A cancel that raced the deadline is still a cancellation.
                        if cancel.load(Ordering::Acquire) {
                            return Err(GuardedStreamError::Stopped(StopReason::Cancelled));
                        }
                        let (now, event) = poll();
                        if let Some(reason) = guard.stop_reason(now, event) {
                            return Err(GuardedStreamError::Stopped(reason));
                        }
                    }
                    return Err(GuardedStreamError::Measurement(MeasurementError::Codec(
                        StreamError::Disconnected,
                    )));
                }
            }
        }
        while start < end {
            start += measurement
                .advance(&buffer[start..end], cancel)
                .map_err(measured)?;
            if !reported && measurement.streamed_tokens() > 0 {
                progress(measurement.streamed_tokens()).map_err(GuardedStreamError::Caller)?;
                reported = true;
                // Recheck the terminal conditions before consuming more bytes.
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_contracts::qualification::v6_workload::{required_requests,optional_prefix,Phase};
    use std::time::Duration;

    fn start()->ColdMeasurement {
        ColdMeasurement::new(required_requests(Phase::Screen)[1],&vec![1;520],
            Instant::now()-Duration::from_millis(10),Instant::now()+Duration::from_secs(5),
            &AtomicBool::new(false)).unwrap()
    }
    fn body()->String {
        body_with_cache_counter(Some(serde_json::json!(0)))
    }
    fn body_with_cache_counter(cached: Option<serde_json::Value>) -> String {
        let ids:Vec<_>=(0..64).collect();
        let mut timings = serde_json::json!({"prompt_n":512,"predicted_n":64,
            "prompt_ms":512.0,"predicted_ms":64.0});
        if let Some(count) = cached {
            timings["cache_n"] = count;
        }
        format!("data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({"stop":false,"content":"fixture","tokens":ids}),
            serde_json::json!({"stop":true,"truncated":false,"timings":timings}))
    }
    fn pump(m:&mut ColdMeasurement,body:&[u8],size:usize,cancel:&AtomicBool)->Result<(),MeasurementError> {
        let mut offset=0;
        while offset<body.len() {
            let end=(offset+size).min(body.len());
            let used=m.advance(&body[offset..end],cancel)?;
            assert!(used>0&&used<=end-offset);
            offset+=used;
        }
        Ok(())
    }

    #[test]
    fn fragmented_stream_produces_bounded_v6_record_not_authority() {
        for size in [1,7,4096] {
            let mut m=start();
            let wire:serde_json::Value=serde_json::from_slice(m.request_body()).unwrap();
            assert_eq!(wire["prompt"].as_array().unwrap().len(),512);
            assert_eq!(wire["n_predict"],64);
            let cancel=AtomicBool::new(false);
            pump(&mut m,body().as_bytes(),size,&cancel).unwrap();
            let result=m.finish(&cancel).unwrap();
            assert_eq!(result.record()["cached_tokens"].as_u64(), Some(0));
            assert_eq!(result.record()["gen"].as_f64(),Some(1000.0));
            assert_eq!(result.record()["prefill"].as_f64(),Some(1000.0));
            assert_eq!(result.record()["token_ids_sha256"],"ccf91e2b960f51464b77d855d580f583fe4e1cf0472832315bad6d855cf732f6");
            assert!(result.record().get("content").is_none());
            assert!(result.record().get("guard").is_none());
        }
    }

    #[test]
    fn rejects_missing_cold_cache_counter() {
        let cancel = AtomicBool::new(false);
        let mut measurement = start();
        let body = body_with_cache_counter(None);
        pump(&mut measurement, body.as_bytes(), 7, &cancel).unwrap();
        let result = measurement.finish(&cancel);
        assert!(
            matches!(result, Err(MeasurementError::Measurement(Refusal::Counts))),
            "unexpected result: {result:?}"
        );
    }

    #[test]
    fn rejects_malformed_and_nonzero_cold_cache_counters() {
        let cancel = AtomicBool::new(false);
        for (count, expected) in [
            (serde_json::Value::Null, StreamError::InvalidEvent),
            (serde_json::json!("0"), StreamError::InvalidEvent),
            (serde_json::json!(-1), StreamError::InvalidEvent),
            (serde_json::json!(1), StreamError::TokenMismatch),
        ] {
            let mut measurement = start();
            let body = body_with_cache_counter(Some(count));
            assert!(matches!(
                pump(&mut measurement, body.as_bytes(), 7, &cancel),
                Err(MeasurementError::Codec(error)) if error == expected
            ));
            assert!(matches!(measurement.finish(&cancel), Err(MeasurementError::Failed)));
        }
    }

    #[test]
    fn rejects_incomplete_malformed_cancelled_and_expired_streams() {
        let cancel=AtomicBool::new(false);
        let mut m=start();
        pump(&mut m,b"data: {\"stop\":false,\"tokens\":[1]}\n\n",7,&cancel).unwrap();
        assert!(matches!(m.finish(&cancel),Err(MeasurementError::Codec(StreamError::Disconnected))));
        let mut m=start();
        assert!(pump(&mut m,b"data: invalid\n\n",7,&cancel).is_err());
        assert!(matches!(m.finish(&cancel),Err(MeasurementError::Failed)));
        let mut m=start();
        assert!(m.advance(b"",&AtomicBool::new(true)).is_err());
        assert!(matches!(m.finish(&cancel),Err(MeasurementError::Failed)));
        let now=Instant::now();
        assert!(ColdMeasurement::new(required_requests(Phase::Screen)[1],&vec![1;512],
            now,now,&cancel).is_err());
    }

    #[test]
    fn deadline_passing_mid_stream_refuses_and_discards_partial_output() {
        let cancel=AtomicBool::new(false);
        let now=Instant::now();
        let mut m=ColdMeasurement::new(required_requests(Phase::Screen)[1],&vec![1;512],
            now,now+Duration::from_millis(500),&cancel).unwrap();
        let body=body();
        let split=body.find("\n\n").unwrap()+2;
        pump(&mut m,&body.as_bytes()[..split],4096,&cancel).unwrap();
        assert_eq!(m.streamed_tokens(),64);
        std::thread::sleep(Duration::from_millis(600));
        assert!(matches!(m.advance(&body.as_bytes()[split..],&cancel),
            Err(MeasurementError::Codec(StreamError::Deadline))));
        assert_eq!(m.streamed_tokens(),0);
        assert!(matches!(m.finish(&cancel),Err(MeasurementError::Failed)));
    }
    #[test]
    fn refuses_warm_and_short_or_out_of_range_tokenization() {
        let now=Instant::now();
        let deadline=now+Duration::from_secs(2);
        let cancel=AtomicBool::new(false);
        let warm=optional_prefix(Phase::Final).unwrap()[2];
        assert!(ColdMeasurement::new(warm,&vec![1;2048],now,deadline,&cancel).is_err());
        let cold=required_requests(Phase::Screen)[1];
        assert!(ColdMeasurement::new(cold,&vec![1;511],now,deadline,&cancel).is_err());
        assert!(ColdMeasurement::new(cold,&vec![i64::MAX;512],now,deadline,&cancel).is_err());
    }

    #[test]
    fn prefix_run_sends_identical_prompt_ids_with_python_cache_flags() {
        let now=Instant::now();
        let deadline=now+Duration::from_secs(2);
        let cancel=AtomicBool::new(false);
        let tokenized:Vec<i64>=(0..2100).collect();
        let run=PrefixRun::new(&tokenized).unwrap();
        let wires:Vec<serde_json::Value>=(0..3).map(|step|serde_json::from_slice(
            run.measure(step,now,deadline,&cancel).unwrap().request_body()).unwrap()).collect();
        assert_eq!(wires.iter().map(|w|w["cache_prompt"].clone()).collect::<Vec<_>>(),
            [false,true,true]);
        assert_eq!(wires.iter().map(|w|w["n_predict"].clone()).collect::<Vec<_>>(),[64,8,64]);
        assert_eq!(wires[0]["prompt"].as_array().unwrap().len(),2048);
        assert!(wires.iter().all(|w|w["prompt"]==wires[0]["prompt"]));
        assert!(matches!(run.measure(3,now,deadline,&cancel),Err(MeasurementError::UnsupportedRequest)));
        assert!(matches!(PrefixRun::new(&tokenized[..2047]),Err(MeasurementError::UnsupportedRequest)));
    }

    /// Serves `.0`, then ends the body, or stalls without closing when `.1`.
    struct Wire<'a>(&'a [u8], bool);
    impl Read for Wire<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() && self.1 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            self.0.read(buffer)
        }
    }

    /// Runs `wire` with a sampler that fails from call `fail_at`, or sets
    /// `cancel` there when `cancel_instead`; returns the result and progress count.
    fn guarded(
        mut wire: Wire,
        fail_at: usize,
        cancel_instead: bool,
    ) -> (Result<ColdSample, GuardedStreamError<&'static str>>, usize) {
        use crate::supervision::{GuardBudget, StopToken};
        let guard = GuardBudget::new(
            5_000,
            StopToken::from_bytes([7; 32]).unwrap(),
            Duration::from_secs(5),
        )
        .unwrap()
        .begin(Instant::now())
        .unwrap();
        let (cancel, mut calls, mut reports) = (AtomicBool::new(false), 0, 0);
        let mut tick = Instant::now();
        let result = run_guarded_stream(
            &mut wire,
            &guard,
            &cancel,
            (|_, _: &AtomicBool| Ok(start()), ColdMeasurement::finish),
            || {
                tick += Duration::from_millis(1);
                (tick, None)
            },
            |_| {
                calls += 1;
                if calls < fail_at {
                    Ok(())
                } else if cancel_instead {
                    cancel.store(true, Ordering::Release);
                    Ok(())
                } else {
                    Err("placement readback lost")
                }
            },
            |streamed| {
                assert_eq!(streamed, 64);
                reports += 1;
                Ok(())
            },
        );
        (result, reports)
    }

    #[test]
    fn guarded_stream_sampler_failure_mid_stream_ends_without_a_sample() {
        // The whole body arrives in one read; the second sample follows the
        // first output tokens, before the final event is consumed.
        let body = body();
        let whole = || Wire(body.as_bytes(), false);
        assert_eq!(
            guarded(whole(), 2, false),
            (
                Err(GuardedStreamError::Caller("placement readback lost")),
                1
            )
        );
        // Cancellation with bytes pending (seen by the measurement), and while
        // the stream stalls (seen by the loop), is one stop reason.
        let first = Wire(&body.as_bytes()[..body.find("\n\n").unwrap() + 2], true);
        for wire in [whole(), first] {
            assert_eq!(
                guarded(wire, 2, true),
                (Err(GuardedStreamError::Stopped(StopReason::Cancelled)), 1)
            );
        }
        let (result, reports) = guarded(whole(), usize::MAX, false);
        assert_eq!(result.unwrap().record()["gen"].as_f64(), Some(1000.0));
        assert_eq!(reports, 1);
    }

    #[test]
    fn hard_read_error_after_the_guard_deadline_is_the_deadline_not_a_disconnect() {
        use crate::supervision::{GuardBudget, StopToken};
        // `loopback::Body` fails hard once its deadline (the guard's) passes,
        // which can happen between the loop's poll and the read.
        struct Failing(fn() -> io::Error);
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err((self.0)())
            }
        }
        let expired = || io::Error::other(crate::runtime::loopback::DeadlinePassed);
        // A framing error, an early EOF or a same-text error from elsewhere.
        let framing = || io::Error::new(io::ErrorKind::InvalidData, "invalid chunked framing");
        let eof = || io::Error::from(io::ErrorKind::UnexpectedEof);
        let lookalike = || io::Error::other("request deadline passed");
        let disconnected = GuardedStreamError::Measurement(MeasurementError::Codec(StreamError::Disconnected));
        let late = Duration::from_secs(6);
        for (mut wire, late, expected) in [
            (Failing(expired), late, GuardedStreamError::Stopped(StopReason::Deadline)),
            (Failing(expired), Duration::from_millis(2), disconnected),
            (Failing(framing), late, disconnected),
            (Failing(eof), late, disconnected),
            (Failing(lookalike), late, disconnected),
        ] {
            let t0 = Instant::now();
            let guard = GuardBudget::new(5_000, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(5))
                .unwrap().begin(t0).unwrap();
            let mut polls = 0;
            let result = run_guarded_stream(
                &mut wire,
                &guard,
                &AtomicBool::new(false),
                (|_, _: &AtomicBool| Ok(start()), ColdMeasurement::finish),
                || {
                    polls += 1;
                    (t0 + if polls == 1 { Duration::from_millis(1) } else { late }, None)
                },
                |_| Ok::<(), ()>(()),
                |_| Ok(()),
            );
            assert_eq!(result.unwrap_err(), expected);
        }
        // A cancel that lands while the expired read runs is a cancellation,
        // even though the guard would also report its deadline.
        struct CancelThenExpire<'a>(&'a AtomicBool);
        impl Read for CancelThenExpire<'_> {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.0.store(true, Ordering::Release);
                Err(io::Error::other(crate::runtime::loopback::DeadlinePassed))
            }
        }
        let t0 = Instant::now();
        let guard = GuardBudget::new(5_000, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(5))
            .unwrap().begin(t0).unwrap();
        let cancel = AtomicBool::new(false);
        let mut polls = 0;
        let result = run_guarded_stream(
            &mut CancelThenExpire(&cancel),
            &guard,
            &cancel,
            (|_, _: &AtomicBool| Ok(start()), ColdMeasurement::finish),
            || {
                polls += 1;
                (t0 + if polls == 1 { Duration::from_millis(1) } else { late }, None)
            },
            |_| Ok::<(), ()>(()),
            |_| Ok(()),
        );
        assert_eq!(result.unwrap_err(), GuardedStreamError::Stopped(StopReason::Cancelled));
        // The measurement's own deadline check is the same stop.
        let guard = GuardBudget::new(5_000, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(5))
            .unwrap().begin(Instant::now()).unwrap();
        let body = body();
        let result = run_guarded_stream(
            &mut Wire(body.as_bytes(), false),
            &guard,
            &AtomicBool::new(false),
            (|_, cancel: &AtomicBool| ColdMeasurement::new(required_requests(Phase::Screen)[1], &vec![1; 520],
                Instant::now(), Instant::now() + Duration::from_millis(20), cancel), ColdMeasurement::finish),
            || (Instant::now(), None),
            |_| {
                std::thread::sleep(Duration::from_millis(30));
                Ok::<(), ()>(())
            },
            |_| Ok(()),
        );
        assert_eq!(result.unwrap_err(), GuardedStreamError::Stopped(StopReason::Deadline));
    }
}
