//! The measurement itself, once the checked runtime has been started: the same
//! on every system. Starting, watching and stopping it belong to the caller.
use autoference_core::{
    inference_measurement::{ColdMeasurement, Finish, GuardedStreamError},
    inference_repetition::{run_repetitions, Reason, Refused},
    runtime::{
        loopback::{ApiKey, ReadyError},
        owned_session::{CompletionError, OwnedRuntime, Ownership, Report},
        RuntimeError,
    },
    supervision::{owned_listener::{OwnedListenerError, OwnedLoopbackListener}, ControllerEvent, GuardSession},
    v6_repetition::Plan,
    v6_workload::{prompt_text, token_prefix},
};
use serde_json::{json, Value};
use std::{cell::Cell, sync::atomic::AtomicBool, time::Instant};

/// Readiness is independently established before Ready. Sample is a
/// heartbeat during startup or execution and never advances progress.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuUpdate {
    Sample,
    Ready,
    Progress(u32),
    Complete,
}

/// Why the measurement refused; `E` is the caller's own monitor.
#[derive(Debug)]
pub(crate) enum ServeError<E> {
    Ready(ReadyError<Ownership<E>>),
    /// ADR-009: the checked copy changed or loaded a foreign file.
    Closure(RuntimeError),
    Completion(CompletionError<E>),
    /// The runtime's tokens of the v6 prompt are fewer than a request needs,
    /// or negative (`v6_workload::token_prefix`).
    Prompt,
    /// A repetition refused without a runtime or monitor error.
    Repetition(Refused),
}

/// Work units after `tokens` of the current completion: never below the
/// last report, never above the plan (ADR-008 launcher slice).
pub(crate) fn progress_units(last: u32, tokens: usize, planned: u32) -> u32 {
    last.max(u32::try_from(tokens).unwrap_or(u32::MAX).min(planned))
}

/// ADR-009 checks of the admitted runtime: closure and mappings once its
/// libraries are loaded, mappings again after the measurement (a late
/// `dlopen`).
#[derive(Clone, Copy)]
pub(crate) enum Check {
    Admitted,
    Measured,
}

/// After the gate release: admit the owned runtime, check it (`Check`), have
/// it tokenize the v6 prompt, run every step of `workload`, check its mappings
/// again, complete.
/// `alive` never reaps, so the caller stays the sole waiter.
#[allow(clippy::too_many_arguments)]
pub(crate) fn serve<E, W: Workload>(
    port: u16,
    key: &ApiKey,
    alive: impl FnMut() -> bool,
    prove: impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
    planned: u32,
    mut updater: impl FnMut(CpuUpdate) -> Result<(), E>,
    mut check: impl FnMut(Check) -> Result<(), RuntimeError>,
    guard: &GuardSession,
    workload: W,
    mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<W::Output, ServeError<E>> {
    // Output tokens of finished completions, so progress spans every step.
    let (finished, current) = (Cell::new(0usize), Cell::new(0usize));
    let mut units = 0;
    let update = |report| {
        updater(match report {
            Report::Sample => CpuUpdate::Sample,
            Report::Ready => CpuUpdate::Ready,
            Report::Progress(tokens) => {
                current.set(tokens);
                units = progress_units(units, finished.get().saturating_add(tokens), planned);
                CpuUpdate::Progress(units)
            }
            Report::Complete => CpuUpdate::Complete,
        })
    };
    let mut runtime = OwnedRuntime::admit(port, key, deadline, cancel, alive, prove, update)
        .map_err(ServeError::Ready)?;
    check(Check::Admitted).map_err(ServeError::Closure)?;
    let measured = workload.run(&mut runtime, guard, cancel, &mut poll, || {
        finished.set(finished.get().saturating_add(current.replace(0)));
    })?;
    check(Check::Measured).map_err(ServeError::Closure)?;
    // A stop can arrive during the post-measurement mapping check.
    let (now, event) = poll();
    if let Some(reason) = guard.stop_reason(now.max(Instant::now()), event) {
        return Err(ServeError::Completion(CompletionError::Stream(GuardedStreamError::Stopped(reason))));
    }
    runtime.complete().map_err(ServeError::Completion)?;
    Ok(measured)
}

// Both protocols share admission, progress, the final mapping check and completion.
pub(crate) trait Workload {
    type Output;
    fn run<E>(
        self,
        runtime: &mut OwnedRuntime<'_, impl FnMut() -> bool,
            impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
            impl FnMut(Report) -> Result<(), E>>,
        guard: &GuardSession,
        cancel: &AtomicBool,
        poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        finished: impl Fn(),
    ) -> Result<Self::Output, ServeError<E>>;
}

// Use the owned runtime's tokenizer with special tokens for each length.
fn prompt<E>(length: u32, tokenize: impl FnOnce(&[u8]) -> Result<Vec<i64>, CompletionError<E>>)
    -> Result<Vec<i64>, ServeError<E>>
{
    let text = prompt_text(length).ok_or(ServeError::Prompt)?;
    let body = json!({"content": text, "add_special": true}).to_string();
    let tokens = tokenize(body.as_bytes()).map_err(ServeError::Completion)?;
    token_prefix(length, &tokens).ok_or(ServeError::Prompt)
}

impl Workload for Plan {
    type Output = Value;

    fn run<E>(
        self,
        runtime: &mut OwnedRuntime<'_, impl FnMut() -> bool,
            impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
            impl FnMut(Report) -> Result<(), E>>,
        guard: &GuardSession,
        cancel: &AtomicBool,
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        finished: impl Fn(),
    ) -> Result<Self::Output, ServeError<E>> {
        let length = self.steps().first().map(|(_, request)| request.prompt_tokens()).ok_or(ServeError::Prompt)?;
        let prompt = prompt(length, |body| runtime.tokenize(guard, cancel, body, &mut poll))?;
        // The step's own error is kept; `Resource` only stops the repetitions.
        let mut failure = None;
        run_repetitions(self, &prompt, |run, _, index| {
            let finish: Finish<_> = ColdMeasurement::finish_observed;
            let step = (|end, c: &AtomicBool| run.measure(index, Instant::now(), end, c), finish);
            let observed = runtime.measure(guard, cancel, step, &mut poll).map_err(|error| {
                failure = Some(error);
                Reason::Resource
            });
            finished();
            observed
        })
        .map_err(|refused| failure.map_or(ServeError::Repetition(refused), ServeError::Completion))
    }
}

#[cfg(target_os = "linux")]
impl Workload for autoference_core::v6_workload::Phase {
    type Output = Vec<autoference_core::research_selection::fidelity::ColdSample>;

    fn run<E>(
        self,
        runtime: &mut OwnedRuntime<'_, impl FnMut() -> bool,
            impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
            impl FnMut(Report) -> Result<(), E>>,
        guard: &GuardSession,
        cancel: &AtomicBool,
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        finished: impl Fn(),
    ) -> Result<Self::Output, ServeError<E>> {
        runtime.verify_reference_slot(guard, cancel, &mut poll).map_err(ServeError::Completion)?;
        let requests = autoference_core::v6_workload::required_requests(self);
        let mut samples = Vec::with_capacity(requests.len());
        for request in requests {
            let ids = prompt(request.prompt_tokens(), |body| runtime.tokenize(guard, cancel, body, &mut poll))?;
            let finish: Finish<_> = ColdMeasurement::finish;
            let step = (|end, c: &AtomicBool| ColdMeasurement::new(request, &ids, Instant::now(), end, c), finish);
            samples.push(runtime.measure(guard, cancel, step, &mut poll).map_err(ServeError::Completion)?);
            finished();
        }
        Ok(samples)
    }
}


#[cfg(target_os = "linux")]
pub(crate) struct CheckedFinal;

#[cfg(target_os = "linux")]
impl Workload for CheckedFinal {
    type Output = crate::screen_record::session::CheckedSamples;

    fn run<E>(
        self,
        runtime: &mut OwnedRuntime<'_, impl FnMut() -> bool,
            impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
            impl FnMut(Report) -> Result<(), E>>,
        guard: &GuardSession,
        cancel: &AtomicBool,
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        finished: impl Fn(),
    ) -> Result<Self::Output, ServeError<E>> {
        let samples = autoference_core::v6_workload::Phase::Final.run(
            runtime, guard, cancel, &mut poll, finished)?;
        let quality = runtime.check_quality(guard, cancel, poll).map_err(ServeError::Completion)?;
        Ok(Self::Output { samples, quality })
    }
}
