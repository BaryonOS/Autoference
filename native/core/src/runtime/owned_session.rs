//! ADR-008 after the gate release: wait until the owned runtime binds
//! its port, admit it through `await_ready`, then measure completions while the
//! listener stays the witnessed socket. Composition only: the caller owns the
//! child, its cleanup, the key and the monitor; no process, signal or port choice.
mod quality;
use super::loopback::{
    await_ready, deadline_passed, pause, ApiKey, HttpError, LoopbackClient, ReadyError, Request, Route, MAX_BODY_BYTES,
};
use super::stream::{Object, StreamError};
use crate::inference_measurement::{
    run_guarded_stream, ColdMeasurement, Finish, GuardedStreamError, MeasurementError,
};
use crate::supervision::owned_listener::{OwnedListenerError, OwnedLoopbackListener};
use crate::supervision::{ControllerEvent, GuardSession, StopReason};
use std::cell::RefCell;
use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Every connect, read and write timeout, so also the longest a stalled stream
/// runs without a guard check, and the minimum spacing of monitor heartbeats
/// while a completion is sent, awaits its response head and streams. While
/// waiting for the bind and for readiness, heartbeats follow the poll backoff
/// instead (10 to 100 ms, then 20 to 200 ms apart), so they can be closer.
pub const POLL_INTERVAL: Duration = Duration::from_millis(100);
const BIND_BACKOFF_START: Duration = Duration::from_millis(10);

/// Monitor reports in order: `Sample` heartbeats while loading, `Ready` once,
/// then per completion `Sample` and one `Progress`, and `Complete` at the end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Report {
    Sample,
    Ready,
    /// Output tokens accepted so far in the current completion.
    Progress(usize),
    Complete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ownership<E> {
    ChildExited,
    Listener(OwnedListenerError),
    /// The port's listener is no longer the witnessed socket.
    Replaced,
    /// The caller's monitor refused a report.
    Monitor(E),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompletionError<E> {
    Ownership(Ownership<E>),
    Http(HttpError),
    /// A keyed runtime request answered other than 200.
    Status(u16),
    Stream(GuardedStreamError<E>),
    /// An earlier completion failed; the session can neither measure nor complete.
    Poisoned,
    /// `complete` before any successful completion.
    Unmeasured,
    /// `/tokenize` answered without a bounded JSON `tokens` array of integers.
    Tokens,
}

// At REVIEWED_REVISION, tools/server/server-context.cpp builds /props
// with meta.slot_n_ctx. Ignore unrelated properties and reject duplicate
// proof fields rather than selecting the last value.
fn reference_slot(bytes: &[u8]) -> bool {
    #[derive(serde::Deserialize)]
    struct Settings { n_ctx: u32 }
    #[derive(serde::Deserialize)]
    struct Properties { total_slots: u32, default_generation_settings: Object<Settings> }
    serde_json::from_slice::<Object<Properties>>(bytes).is_ok_and(|Object(props)| {
        props.total_slots == 1 && props.default_generation_settings.0.n_ctx == super::REFERENCE_CONTEXT
    })
}

/// An admitted runtime: its listener was proven owned before any request,
/// before the key, after readiness, and is proven again before each completion.
pub struct OwnedRuntime<'k, A, P, U> {
    client: LoopbackClient,
    key: &'k ApiKey,
    witness: OwnedLoopbackListener,
    alive: A,
    prove: P,
    update: U,
    poisoned: bool,
    measured: bool,
}

impl<'k, A, P, U, E> OwnedRuntime<'k, A, P, U>
where
    A: FnMut() -> bool,
    P: FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
    U: FnMut(Report) -> Result<(), E>,
{
    /// Run right after the gate release. `alive` reports whether the owned,
    /// unreaped child is still running (an error must read as `false`);
    /// `prove` is `prove_owned_listener` for that child's PID. While the child
    /// has not bound the port (`NoListener`, `NotOwned`) proofs are retried
    /// with a bounded backoff until `deadline`, `cancel` or child exit; any
    /// other proof error refuses at once. Then `await_ready`, whose ownership
    /// check is: child alive, a fresh proof equal to the first witness, child
    /// still alive, and a `Sample` heartbeat. On success reports `Ready` once.
    pub fn admit(
        port: u16,
        key: &'k ApiKey,
        deadline: Instant,
        cancel: &AtomicBool,
        mut alive: A,
        mut prove: P,
        mut update: U,
    ) -> Result<Self, ReadyError<Ownership<E>>> {
        let endpoint = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let client = LoopbackClient::new(endpoint, POLL_INTERVAL).map_err(ReadyError::Http)?;
        let witness = wait_for_bind(port, deadline, cancel, &mut alive, &mut prove, &mut update)?;
        #[cfg(windows)]
        let client = client.answered_by(witness.pid());
        let mut runtime = Self { client, key, witness, alive, prove, update, poisoned: false, measured: false };
        await_ready(&client, key, deadline, cancel, || runtime.owned())?;
        (runtime.update)(Report::Ready).map_err(|e| ReadyError::Owned(Ownership::Monitor(e)))?;
        Ok(runtime)
    }

    fn owned(&mut self) -> Result<(), Ownership<E>> {
        if !(self.alive)() {
            return Err(Ownership::ChildExited);
        }
        let fresh = (self.prove)(self.client.endpoint().port()).map_err(Ownership::Listener)?;
        // Same port and same socket inode; a rebind by anyone is a refusal.
        if fresh != self.witness {
            return Err(Ownership::Replaced);
        }
        if !(self.alive)() {
            return Err(Ownership::ChildExited);
        }
        (self.update)(Report::Sample).map_err(Ownership::Monitor)
    }

    /// One completion: stop on the guard or `cancel`, prove ownership again,
    /// open the measurement with `begin` (its request start is taken there),
    /// send its body with the key, and stream the reply through
    /// `run_guarded_stream`. Request, body and guard share one deadline, so a
    /// stalled stream ends as `Stopped(Deadline)`. While the head is awaited
    /// and during the stream, `poll`, the guard, `cancel` and monitor
    /// heartbeats (at least `POLL_INTERVAL` apart) are checked alike. Any
    /// error poisons the session: later `measure` and `complete` calls refuse
    /// without a report.
    pub fn measure<T>(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        steps: (
            impl FnOnce(Instant, &AtomicBool) -> Result<ColdMeasurement, MeasurementError>,
            Finish<T>,
        ),
        poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<T, CompletionError<E>> {
        if self.poisoned {
            return Err(CompletionError::Poisoned);
        }
        let result = self.measure_once(guard, cancel, steps, poll);
        self.poisoned = result.is_err();
        self.measured |= result.is_ok();
        result
    }

    /// `POST /tokenize` with `body` (`adapter.py` `Server.tokens`) under the
    /// checks `measure` makes: guard, `cancel`, ownership right before the key
    /// leaves, heartbeats while the reply is awaited and read. Returns the
    /// reply's `tokens`. Any error poisons the session.
    pub fn tokenize(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        body: &[u8],
        poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<Vec<i64>, CompletionError<E>> {
        self.read_guarded(guard, cancel, Route::Standard(Request::Tokenize(body)), poll, || CompletionError::Tokens, |bytes| {
            let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
            // adapter.py Server.tokens: a non-empty list of integers.
            let tokens: Vec<i64> = value.get("tokens")?.as_array()?.iter().map(|v| v.as_i64()).collect::<Option<_>>()?;
            (!tokens.is_empty()).then_some(tokens)
        })
    }

    /// Check the running server's slot before any cold prompt. This does
    /// not attest to cache placement or precision. Never retain the body.
    pub fn verify_reference_slot(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<(), CompletionError<E>> {
        self.read_guarded(guard, cancel, Route::Standard(Request::Props), poll, || CompletionError::Http(HttpError::Malformed),
            |bytes| reference_slot(bytes).then_some(()))
    }

    /// Run the original v6 smoke checks on the measured runtime. Keep only
    /// names and verdicts. A missing or malformed response poisons the run.
    pub fn check_quality(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<Vec<serde_json::Value>, CompletionError<E>> {
        if self.poisoned { return Err(CompletionError::Poisoned); }
        if !self.measured { return Err(CompletionError::Unmeasured); }
        let mut results = Vec::with_capacity(quality::NAMES.len());
        for (index, &name) in quality::NAMES.iter().enumerate() {
            let body = quality::request(index);
            let request = Route::Quality { body: &body, tool: name == "tool_use" };
            let pass = self.read_guarded(guard, cancel, request, &mut poll,
                || CompletionError::Http(HttpError::Malformed), |bytes| quality::passed(index, bytes))?;
            results.push(serde_json::json!({"name": name, "status": if pass { "pass" } else { "fail" }}));
        }
        Ok(results)
    }

    fn read_guarded<T>(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        request: Route<'_>,
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
        invalid: impl Fn() -> CompletionError<E>,
        decode: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Result<T, CompletionError<E>> {
        if self.poisoned {
            return Err(CompletionError::Poisoned);
        }
        self.poisoned = true;
        let deadline = self.checked(guard, cancel, &mut poll)?;
        let (deadline, limit) = if let Route::Quality { tool, .. } = request {
            // adapter.py reserves 12 s per text check and strictly over 15 s
            // for the tool check. Neither request can extend the guard.
            let now = Instant::now();
            let remaining = deadline.saturating_duration_since(now);
            if (tool && remaining <= Duration::from_secs(15)) || remaining < Duration::from_secs(12) {
                return Err(stopped(StopReason::Deadline));
            }
            (deadline.min(now + Duration::from_secs(if tool { 90 } else { 100 })), MAX_BODY_BYTES.min(65536))
        } else {
            (deadline, MAX_BODY_BYTES)
        };
        let (client, key) = (self.client, self.key);
        let mut last = None;
        let mut waiting = || {
            let (now, event) = poll();
            if let Some(reason) = guard.stop_reason(now, event) {
                return Err(stopped(reason));
            }
            if cancel.load(Ordering::Acquire) {
                return Err(stopped(StopReason::Cancelled));
            }
            // send_route first calls waiting after connect, before any keyed bytes.
            if last.is_none() {
                last = Some(now);
                return self.owned().map_err(CompletionError::Ownership);
            }
            if last.is_some_and(|at: Instant| now < at + POLL_INTERVAL) {
                return Ok(());
            }
            last = Some(now);
            (self.update)(Report::Sample).map_err(|e| CompletionError::Stream(GuardedStreamError::Caller(e)))
        };
        let response = client.send_route(request, Some(key), deadline, cancel, &mut waiting)
            .map_err(http)??;
        if response.status != 200 {
            return Err(CompletionError::Status(response.status));
        }
        let (mut reply, mut bytes, mut chunk) = (response.body, Vec::new(), [0; 4096]);
        loop {
            match reply.read(&mut chunk) {
                Ok(0) => break,
                Ok(count) if (bytes.len() + count) as u64 <= limit => bytes.extend_from_slice(&chunk[..count]),
                Err(error) if deadline_passed(&error) => return Err(stopped(StopReason::Deadline)),
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    waiting()?
                }
                Err(error) => return Err(CompletionError::Http(HttpError::Io(error.kind()))),
                Ok(_) => return Err(CompletionError::Http(HttpError::TooLarge)),
            }
        }
        if matches!(request, Route::Quality { .. }) {
            // A complete body still needs a live guard at acceptance, even on buffered EOF.
            waiting()?;
            if Instant::now() >= deadline { return Err(stopped(StopReason::Deadline)); }
        }
        let value = decode(&bytes).ok_or_else(invalid)?;
        self.poisoned = false;
        Ok(value)
    }

    /// Guard, `cancel` and ownership before a request; its deadline.
    fn checked(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        poll: &mut impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<Instant, CompletionError<E>> {
        let (now, event) = poll();
        if let Some(reason) = guard.stop_reason(now, event) {
            return Err(stopped(reason));
        }
        if cancel.load(Ordering::Acquire) {
            return Err(stopped(StopReason::Cancelled));
        }
        self.owned().map_err(CompletionError::Ownership)?;
        let now = Instant::now();
        Ok(now + guard.remaining(now))
    }

    fn measure_once<T>(
        &mut self,
        guard: &GuardSession,
        cancel: &AtomicBool,
        (begin, finish): (
            impl FnOnce(Instant, &AtomicBool) -> Result<ColdMeasurement, MeasurementError>,
            Finish<T>,
        ),
        mut poll: impl FnMut() -> (Instant, Option<ControllerEvent>),
    ) -> Result<T, CompletionError<E>> {
        let deadline = self.checked(guard, cancel, &mut poll)?;
        let measurement = begin(deadline, cancel).map_err(|error| match error {
            MeasurementError::Codec(StreamError::Cancelled) => stopped(StopReason::Cancelled),
            MeasurementError::Codec(StreamError::Deadline) => stopped(StopReason::Deadline),
            error => CompletionError::Stream(GuardedStreamError::Measurement(error)),
        })?;
        let update = RefCell::new(&mut self.update);
        let mut last = None;
        let mut heartbeat = |now: Instant| {
            if last.is_some_and(|at: Instant| now < at + POLL_INTERVAL) {
                return Ok(());
            }
            last = Some(now);
            (update.borrow_mut())(Report::Sample)
        };
        // While the request is sent and its head awaited (a cold prompt
        // evaluation), each I/O slice gets the stream phase's checks.
        let waiting = || {
            let (now, event) = poll();
            if let Some(reason) = guard.stop_reason(now, event) {
                return Err(GuardedStreamError::Stopped(reason));
            }
            if cancel.load(Ordering::Acquire) {
                return Err(GuardedStreamError::Stopped(StopReason::Cancelled));
            }
            heartbeat(now).map_err(GuardedStreamError::Caller)
        };
        let request = Request::Completion(measurement.request_body());
        let response = self
            .client
            .send_waiting(request, Some(self.key), deadline, cancel, waiting)
            .map_err(http)?
            .map_err(CompletionError::Stream)?;
        if response.status != 200 {
            return Err(CompletionError::Status(response.status));
        }
        let mut body = response.body;
        run_guarded_stream(
            &mut body,
            guard,
            cancel,
            (move |_, _: &AtomicBool| Ok(measurement), finish),
            poll,
            heartbeat,
            |streamed| (update.borrow_mut())(Report::Progress(streamed)),
        )
        .map_err(CompletionError::Stream)
    }

    /// Report the end of the measured work; refused after any failed completion
    /// and before any successful one, so the job never ends as completed
    /// without a measurement.
    pub fn complete(mut self) -> Result<(), CompletionError<E>> {
        if self.poisoned {
            return Err(CompletionError::Poisoned);
        }
        if !self.measured {
            return Err(CompletionError::Unmeasured);
        }
        (self.update)(Report::Complete).map_err(|e| CompletionError::Ownership(Ownership::Monitor(e)))
    }
}

fn stopped<E>(reason: StopReason) -> CompletionError<E> {
    CompletionError::Stream(GuardedStreamError::Stopped(reason))
}

fn http<E>(error: HttpError) -> CompletionError<E> {
    match error {
        HttpError::Deadline => stopped(StopReason::Deadline),
        HttpError::Cancelled => stopped(StopReason::Cancelled),
        error => CompletionError::Http(error),
    }
}

fn wait_for_bind<E>(
    port: u16,
    deadline: Instant,
    cancel: &AtomicBool,
    alive: &mut impl FnMut() -> bool,
    prove: &mut impl FnMut(u16) -> Result<OwnedLoopbackListener, OwnedListenerError>,
    update: &mut impl FnMut(Report) -> Result<(), E>,
) -> Result<OwnedLoopbackListener, ReadyError<Ownership<E>>> {
    let owned = |error| ReadyError::Owned(error);
    let mut backoff = BIND_BACKOFF_START;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(ReadyError::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(ReadyError::Deadline);
        }
        if !alive() {
            return Err(owned(Ownership::ChildExited));
        }
        match prove(port) {
            Ok(witness) if witness.port() == port => {
                return if alive() { Ok(witness) } else { Err(owned(Ownership::ChildExited)) };
            }
            Ok(_) => return Err(owned(Ownership::Replaced)),
            Err(OwnedListenerError::NoListener | OwnedListenerError::NotOwned) => {}
            Err(error) => return Err(owned(Ownership::Listener(error))),
        }
        update(Report::Sample).map_err(|e| owned(Ownership::Monitor(e)))?;
        pause(backoff, deadline, cancel).map_err(|error| match error {
            HttpError::Cancelled => ReadyError::Cancelled,
            _ => ReadyError::Deadline,
        })?;
        backoff = (backoff * 2).min(POLL_INTERVAL);
    }
}

#[test]
fn keyed_properties_require_exactly_one_reference_slot() {
    assert!(reference_slot(br#"{"total_slots":1,"default_generation_settings":{"params":{},"n_ctx":524288},"other":true}"#));
    for raw in [
        r#"{}"#,
        r#"[1,{"n_ctx":524288}]"#,
        r#"{"total_slots":1,"default_generation_settings":[524288]}"#,
        r#"{"total_slots":2,"default_generation_settings":{"n_ctx":524288}}"#,
        r#"{"total_slots":1,"n_ctx":524288}"#,
        r#"{"total_slots":1,"default_generation_settings":{"n_ctx":"524288"}}"#,
        r#"{"total_slots":1,"default_generation_settings":{"n_ctx":4096}}"#,
        r#"{"total_slots":2,"total_slots":1,"default_generation_settings":{"n_ctx":524288}}"#,
        r#"{"total_slots":1,"default_generation_settings":{"n_ctx":1,"n_ctx":524288}}"#,
        r#"{"total_slots":1,"default_generation_settings":{"n_ctx":524288}}{}"#,
    ] {
        assert!(!reference_slot(raw.as_bytes()));
    }
}
