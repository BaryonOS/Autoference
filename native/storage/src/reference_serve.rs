//! The measurement itself, once the checked runtime has been started: the same
//! on every system. Starting, watching and stopping it belong to the caller.
use autoference_core::{
    inference_measurement::{ColdMeasurement, Finish},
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
pub(crate) fn serve<E>(
    port: u16,
    key: &ApiKey,
    alive: impl FnMut() -> bool,
    prove: impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
    planned: u32,
    mut updater: impl FnMut(CpuUpdate) -> Result<(), E>,
    mut check: impl FnMut(Check) -> Result<(), RuntimeError>,
    guard: &GuardSession,
    workload: Plan,
    mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Value, ServeError<E>> {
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
    // adapter.py `Server.bench_prompt`: the runtime's own tokens of the v6
    // text, special tokens included (`Server.tokens` default), cut exactly.
    let length = workload.steps().first().map(|(_, request)| request.prompt_tokens()).ok_or(ServeError::Prompt)?;
    let text = prompt_text(length).ok_or(ServeError::Prompt)?;
    let body = json!({"content": text, "add_special": true}).to_string();
    let tokens = runtime.tokenize(guard, cancel, body.as_bytes(), &mut poll).map_err(ServeError::Completion)?;
    let prompt = token_prefix(length, &tokens).ok_or(ServeError::Prompt)?;
    // The step's own error is kept; `Resource` only stops the repetitions.
    let mut failure = None;
    let manifest = run_repetitions(workload, &prompt, |run, _, index| {
        let finish: Finish<_> = ColdMeasurement::finish_observed;
        let step = (|end, c: &AtomicBool| run.measure(index, Instant::now(), end, c), finish);
        let observed = runtime.measure(guard, cancel, step, &mut poll).map_err(|error| {
            failure = Some(error);
            Reason::Resource
        });
        finished.set(finished.get() + current.replace(0));
        observed
    })
    .map_err(|refused| failure.map_or(ServeError::Repetition(refused), ServeError::Completion))?;
    check(Check::Measured).map_err(ServeError::Closure)?;
    runtime.complete().map_err(ServeError::Completion)?;
    Ok(manifest)
}
