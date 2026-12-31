//! W04 the research service behind the application: the stored choices, one
//! guarded session at a time on its own thread, and its records. No page and
//! no network here; every answer is versioned JSON. What cannot be read is
//! absent from an answer, never zero. Looking writes nothing, and only the
//! person replaces a file that cannot be read.
use crate::contribution;
use crate::experiment_record::{attempt_json, end_key, name_running, reason_keys, Deletion, ExperimentStore, Totals};
use crate::research_choices::{self as choices, Choices, Halt, Sharing, Tests};
use crate::workload_measurement::StoreError;
use crate::Lock;
use autoference_core::hardware::Class;
use autoference_core::supervision::linux_limits::HostSafetySample;
use autoference_core::supervision::GuardSession;
use autoference_core::workload::executor::{execute, ExecError, Limits, PhaseMeasurement};
use autoference_core::workload::session::{examined, run_session_with, Authorization, Candidate, Earlier,
    End, Examined, NextRun, NothingToRun, Progress, SessionReport, MAX_TOTAL_TIME};
use autoference_core::workload::reviewed::{self, Kind};
use autoference_core::workload::ValidatedScenario;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const STATE_FORMAT: &str = "essential-research-state-v1";
pub const RECORDS_FORMAT: &str = "essential-research-records-v1";
pub const DELETION_FORMAT: &str = "essential-research-deletion-v1";
/// More than the planner needs when every question keeps varying.
pub const MAX_TESTS: u32 = 64;
pub const MAX_LISTED: u32 = 100;
/// A reading that hangs may not hold up the person any longer.
const LONGEST_STOP: Duration = Duration::from_secs(5);

type Answer = Result<Value, &'static str>;

/// What `run_session` receives.
struct Session<'a> {
    authorization: Authorization,
    candidates: &'a [Candidate],
    earlier: &'a [Earlier],
    cancel: &'a AtomicBool,
    observe: &'a mut dyn FnMut(Progress<'_>) -> Result<(), Halt>,
    read: &'a mut (dyn FnMut() -> Option<HostSafetySample> + Send),
}

/// How a session ended. `saved`: the result of every attempt and the time used
/// are stored.
struct Ended {
    end: &'static str,
    /// Its session and number; the numbers count from one.
    latest: Option<(u32, u32)>,
    saved: bool,
}

#[cfg(target_os = "linux")]
fn read_host() -> Option<HostSafetySample> {
    // Not the flag of the session: giving up on it would report a stop by the
    // person as a missing reading.
    autoference_core::supervision::linux_limits::host_resources::observe_host_safety(
        Instant::now() + Duration::from_secs(1), &AtomicBool::new(false))
}

#[cfg(not(target_os = "linux"))]
fn read_host() -> Option<HostSafetySample> { None }

#[cfg(target_os = "linux")]
fn total_memory() -> Option<u64> {
    autoference_core::hardware::resources::linux_memory::observe(
        Instant::now() + Duration::from_secs(1), &AtomicBool::new(false)).map(|read| read.value.total_bytes)
}

#[cfg(not(target_os = "linux"))]
fn total_memory() -> Option<u64> { None }

/// UTC day, counted from 1970.
fn today() -> i64 {
    (SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 86_400) as i64
}

pub struct ResearchService {
    /// Host readings exist on this system.
    available: bool,
    read: fn() -> Option<HostSafetySample>,
    /// How many processors this process may use.
    processors: fn() -> usize,
    class: fn() -> Option<Class>,
    today: fn() -> i64,
    /// All memory of this computer, for the levels on offer.
    memory: Option<u64>,
    choices: PathBuf,
    records: PathBuf,
    state: Mutex<State>,
    /// Of the latest session, apart from `state`, which its observer holds
    /// while it writes: the end of the application must always reach it.
    latest: Mutex<Option<Arc<Shared>>>,
    ended: Condvar,
    /// The application is ending: nothing starts any more.
    closed: AtomicBool,
}

/// Compare the planner inputs, including changes to older rows with unchanged counts.
type Seen = (Totals, Vec<Earlier>, usize, Option<Class>);

#[derive(Default)]
struct State {
    /// Last observation for immediate replies to stop and permission changes.
    class: Option<Class>,
    running: Option<Running>,
    /// Set during the reference measurement, which a session would disturb.
    measuring: Option<Lock>,
    last: Option<Ended>,
    /// What the readable records showed; another copy may change them.
    review: Option<(Seen, Vec<Examined>)>,
}

#[derive(Clone)]
enum Review {
    /// Per kind of work.
    Examined(Vec<Examined>),
    /// This attempt blocks a new session until it is deleted.
    Unreadable(u32, u32),
}

struct Running {
    shared: Arc<Shared>,
    started_at_ms: u64,
    /// Session and number of the latest test.
    latest: Option<(u32, u32)>,
    /// Until its end is in the records, which call it interrupted before that.
    current: Option<NextRun>,
    /// Keeps a second copy of the application from running a session as well.
    _alone: Lock,
}

/// No session starts until this is dropped.
pub struct Measuring(Arc<ResearchService>);

impl Drop for Measuring {
    fn drop(&mut self) { lock(&self.0.state).measuring = None; }
}

/// The time used today. All time of the session counts, not only its tests.
struct Usage {
    day: i64,
    used_ms: u64,
    counted_ms: u64,
}

impl Usage {
    fn count(&mut self, today: i64, elapsed_ms: u64) -> u64 {
        if today != self.day { (self.day, self.used_ms) = (today, 0); }
        self.used_ms += elapsed_ms - self.counted_ms;
        self.counted_ms = elapsed_ms;
        self.used_ms
    }
}

/// Shared with the threads of one session.
struct Shared {
    granted: Tests,
    used_before_ms: u64,
    cancel: AtomicBool,
    requested: AtomicBool,
    revoked: AtomicBool,
    begin: Instant,
    allowed_ms: AtomicU64,
    // Zero between attempts or after a sampled loss, even if capacity recovers.
    workers: Mutex<usize>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn elapsed_ms(&self) -> u64 { self.begin.elapsed().as_millis() as u64 }

    fn left_ms(&self) -> u64 {
        self.allowed_ms.load(Ordering::Acquire).saturating_sub(self.elapsed_ms())
    }

    fn sample_capacity(&self, processors: fn() -> usize) -> usize {
        let mut required = lock(&self.workers);
        let available = processors();
        if *required > available {
            *required = 0;
            self.cancel.store(true, Ordering::Release);
        }
        available
    }

    fn stop(&self) {
        self.requested.store(true, Ordering::Release);
        self.cancel.store(true, Ordering::Release);
    }

    // A normal stop can keep a finished measurement. Withdrawal cannot.
    fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
        self.stop();
    }

    // Capacity loss and unreadable permission set cancel without a user request.
    fn cancelled_internally(&self) -> bool {
        self.cancel.load(Ordering::Acquire) && !self.requested.load(Ordering::Acquire)
    }

    fn check(&self, choices: Option<&Choices>) {
        match choices {
            Some(c) if c.tests_allowed == Some(true) => self.restrict(&c.tests),
            Some(_) => self.revoke(),
            // An unreadable grant invalidates the run without implying a user request.
            None => {
                self.revoked.store(true, Ordering::Release);
                self.cancel.store(true, Ordering::Release);
            }
        }
    }

    /// Keep the session within a new choice, or stop it.
    fn restrict(&self, tests: &Tests) {
        let left = tests.day_ms().saturating_sub(self.used_before_ms);
        // An older sample must never undo a tighter limit.
        self.allowed_ms.fetch_min(left, Ordering::AcqRel);
        if !tests.covers(&self.granted) || self.left_ms() == 0 {
            self.revoke();
        }
    }
}

impl Running {
    fn unfinished(&self) -> Option<(u32, u32)> { self.current.as_ref().and(self.latest) }

    fn describe(&self) -> Value {
        let mut answer = json!({ "state": "running", "max_tests": MAX_TESTS,
            "stopping": self.shared.cancel.load(Ordering::Acquire),
            "started_at_ms": self.started_at_ms, "left_ms": self.shared.left_ms() });
        if let (Some(run), Some((_, number))) = (&self.current, self.latest) {
            answer["test"] = number.into();
            answer["kind"] = reviewed::kind(run.scenario.manifest()).id().into();
            let (key, value) = reason_keys(run.reason);
            answer["reason"] = json!({ "key": key });
            if let Some(value) = value { answer["reason"]["value"] = value.into(); }
        }
        answer
    }
}

fn examined_kind(kind: Kind, processors: usize, earlier: &[Earlier]) -> Examined {
    let entries: Vec<_> = reviewed::fitting(kind, processors, u64::MAX).iter().map(|entry| examined(entry, earlier)).collect();
    let all = |wanted| entries.iter().all(|verdict| *verdict == wanted);
    if all(Examined::NotYet) { Examined::NotYet }
    else if all(Examined::Enough) { Examined::Enough }
    else { Examined::Partly }
}

impl ResearchService {
    pub fn new(choices: PathBuf, records: PathBuf) -> Self {
        let class = if records.exists() { Class::read() } else { None };
        Self { available: cfg!(target_os = "linux"), memory: total_memory(), read: read_host, today, choices, records,
            class: Class::read, processors: || std::thread::available_parallelism().map_or(1, |count| count.get()),
            state: Mutex::new(State { class, ..State::default() }),
            latest: Mutex::default(), ended: Condvar::new(), closed: AtomicBool::new(false) }
    }

    fn store(&self) -> Result<ExperimentStore, StoreError> {
        ExperimentStore::open(crate::open_private(&self.records)?)
    }

    fn existing(&self) -> Result<Option<ExperimentStore>, StoreError> { ExperimentStore::open_to_read(&self.records) }

    /// The one place on this computer for a session or a reference measurement.
    fn reserve(&self, state: &State) -> Result<Lock, &'static str> {
        if self.closed.load(Ordering::Acquire) { return Err("session_unavailable"); }
        if state.running.is_some() { return Err("session_running"); }
        if state.measuring.is_some() { return Err("measurement_running"); }
        Lock::take(&self.records.with_extension("lock")).map_err(|()| "session_unavailable")?
            .ok_or("session_running")
    }

    /// Keep sessions away until the answer is dropped.
    pub fn measure(self: &Arc<Self>) -> Result<Measuring, &'static str> {
        let mut state = lock(&self.state);
        state.measuring = Some(self.reserve(&state)?);
        Ok(Measuring(Arc::clone(self)))
    }

    fn recorded(&self, state: &mut State, processors: usize) -> Result<(Totals, Review), StoreError> {
        let previous = state.review.take();
        let store = self.existing()?;
        let totals = store.as_ref().map(ExperimentStore::totals).transpose()?.unwrap_or_default();
        let earlier = match store.as_ref() {
            None => Vec::new(),
            Some(store) => match store.earlier_for(state.class.as_ref()) {
                Ok(earlier) => earlier,
                Err(StoreError::InvalidRecord) => {
                    let (session, number) = store.unreadable()?.ok_or(StoreError::InvalidRecord)?;
                    return Ok((totals, Review::Unreadable(session, number)));
                }
                Err(error) => return Err(error),
            },
        };
        let seen = (totals, earlier, processors, state.class.clone());
        let examined = match previous {
            Some((known, examined)) if known == seen => examined,
            _ => reviewed::KINDS.map(|kind| examined_kind(kind, processors, &seen.1)).to_vec(),
        };
        state.review = Some((seen, examined.clone()));
        Ok((totals, Review::Examined(examined)))
    }

    /// The guard would refuse every test, because it always keeps this much free.
    fn memory_too_small(&self) -> bool {
        self.memory.is_some_and(|total| total <= *choices::MEMORY_FREE_BYTES.start())
    }

    pub fn state(&self) -> Value {
        let class = if self.records.exists() { (self.class)() } else { None };
        let mut state = lock(&self.state);
        state.class = class;
        self.describe(&mut state)
    }

    fn describe(&self, state: &mut State) -> Value {
        let stored = choices::load(&self.choices);
        let readable = stored.is_ok();
        if let Some(running) = &state.running { running.shared.check(stored.as_ref().ok()); }
        let mut choices = stored.unwrap_or_default();
        let levels = self.memory.map(choices::levels);
        // Nobody chose limits yet: the middle level is where the person starts.
        if let Some([_, (_, middle), _]) = levels.as_ref().filter(|_| choices.tests == Tests::default()) {
            choices.tests = middle.clone();
        }
        let mut today = json!({});
        if readable {
            today = json!({ "allowed_ms": choices.tests.day_ms(), "used_ms": choices.used_on((self.today)()) });
        }
        let Choices { joined, tests_allowed, tests, sharing, .. } = choices;
        let kinds: Vec<_> = tests.kinds.iter().map(|k| k.id()).collect();
        let mut chosen = json!({ "readable": readable, "tests": { "kinds": kinds,
            "minutes_per_day": tests.minutes_per_day, "memory_ceiling_bytes": tests.memory_ceiling_bytes,
            "memory_free_bytes": tests.memory_free_bytes } });
        if !readable && crate::newer_format(&self.choices) { chosen["newer"] = true.into(); }
        if let Some(joined) = joined { chosen["joined"] = joined.into(); }
        if let Some(allowed) = tests_allowed { chosen["tests"]["allowed"] = allowed.into(); }
        // Closed: another choice that a later build stored does not hold here.
        if sharing.is_some() { chosen["sharing"] = Sharing::None.key().into(); }

        let processors = state.running.as_ref().map_or_else(self.processors,
            |running| running.shared.sample_capacity(self.processors));
        let recorded = self.recorded(state, processors);
        let mut records = json!({ "state": "unavailable" });
        let mut verdicts = vec![];
        if let Ok((totals, review)) = recorded {
            let unfinished = state.running.as_ref().and_then(Running::unfinished).is_some();
            records = json!({ "state": "ready", "complete": totals.complete, "unmeasured": totals.unmeasured,
                "failed": totals.failed, "stopped": totals.stopped,
                "interrupted": totals.interrupted.saturating_sub(unfinished.into()) });
            match review {
                Review::Examined(examined) => verdicts = examined,
                Review::Unreadable(session, number) => {
                    records["state"] = "attempt-unreadable".into();
                    records["attempt"] = json!({ "session": session, "number": number });
                }
            }
        } else if crate::newer_format(&self.records) {
            records["newer"] = true.into();
        }
        let mut kinds = vec![];
        for (index, of) in reviewed::KINDS.into_iter().enumerate() {
            let needed = reviewed::fitting(of, processors, u64::MAX).iter().map(reviewed::needed_bytes).min();
            // A previously allowed kind stays visible for withdrawal.
            if needed.is_none() && !tests.kinds.contains(&of) { continue; }
            let mut kind = json!({ "kind": of.id() });
            match needed {
                None => kind["processor_limited"] = true.into(),
                Some(bytes) if bytes > *choices::MEMORY_CEILING_BYTES.start() => kind["memory_bytes"] = bytes.into(),
                Some(_) => {}
            }
            if let Some(verdict) = verdicts.get(index) {
                kind["examined"] = match verdict {
                    Examined::NotYet => "not-yet",
                    Examined::Partly => "partly",
                    Examined::Enough => "enough",
                }.into();
            }
            kinds.push(kind);
        }
        let mut answer = json!({ "schema": STATE_FORMAT, "sharing_open": false,
            "available": self.available && !self.memory_too_small(),
            "choices": chosen, "limits": {
                "minutes_per_day": [choices::MINUTES_PER_DAY.start(), choices::MINUTES_PER_DAY.end()],
                "memory_ceiling_bytes": [choices::MEMORY_CEILING_BYTES.start(), choices::MEMORY_CEILING_BYTES.end()],
                "memory_free_bytes": [choices::MEMORY_FREE_BYTES.start(), choices::MEMORY_FREE_BYTES.end()] },
            "session": state.running.as_ref().map_or_else(|| json!({ "state": "idle" }), Running::describe),
            "today": today, "kinds": kinds, "records": records });
        if self.available && self.memory_too_small() { answer["unavailable"] = "memory".into(); }
        // This app can measure here, but not with the readings that tests need.
        if !self.available && autoference_core::INFERENCE_ENABLED { answer["unavailable"] = "readings".into(); }
        if let Some(levels) = levels {
            answer["levels"] = levels.iter().map(|(name, tests)| json!({ "name": name,
                "minutes_per_day": tests.minutes_per_day, "memory_ceiling_bytes": tests.memory_ceiling_bytes,
                "memory_free_bytes": tests.memory_free_bytes })).collect();
        }
        if let Some(last) = &state.last {
            answer["last"] = json!({ "end": last.end, "tests": last.latest.map_or(0, |(_, number)| number) });
            if last.latest.is_some() { answer["last"]["saved"] = last.saved.into(); }
        }
        answer
    }

    pub fn set_joined(&self, joined: bool) -> Answer {
        self.change(&mut lock(&self.state), |choices| {
            choices.joined = Some(joined);
            if !joined { choices.sharing = None; }
        })
    }

    /// Sharing is closed in this build: only `none` can be stored.
    pub fn set_sharing(&self, sharing: &str) -> Answer {
        match Sharing::parse(sharing).ok_or("choice_invalid")? {
            Sharing::None => self.change(&mut lock(&self.state), |choices| choices.sharing = Some(Sharing::None)),
            _ => Err("sharing_closed"),
        }
    }

    pub fn allow_tests(&self, tests: Option<Tests>) -> Answer {
        // A kind that no longer fits stays allowed and does not run; it must not block a tighter limit.
        let tests = tests.filter(|tests| !tests.kinds.is_empty()).ok_or("choice_invalid")?;
        // Before the choice is stored: a failing store must not keep a session running.
        let mut state = lock(&self.state);
        if let Some(running) = &state.running { running.shared.restrict(&tests); }
        choices::change(&self.choices, |choices| {
            // Keep a refusal visible until the previous session has observed it.
            // A local session can be revoked directly. A foreign one holds the
            // session lock until it has finished recording and settling.
            if choices.tests_allowed != Some(true) {
                if let Some(running) = &state.running {
                    running.shared.revoke();
                } else if state.measuring.is_none() {
                    let path = self.records.with_extension("lock");
                    if Lock::take(&path).map_err(|()| StoreError::Unavailable)?.is_none() {
                        return Err(Halt::Changed);
                    }
                }
            }
            (choices.tests_allowed, choices.tests) = (Some(true), tests);
            Ok(())
        }).map_err(|error| if error == Halt::Changed { "session_running" } else { "choices_unavailable" })?;
        Ok(self.describe(&mut state))
    }

    pub fn refuse_tests(&self) -> Answer {
        let mut state = lock(&self.state);
        if let Some(running) = &state.running { running.shared.revoke(); }
        choices::refuse(&self.choices).or_else(|error| {
            if !error.stays() { return Err(error); }
            crate::remove_private(&self.choices).map_err(|()| StoreError::Unavailable)?;
            choices::refuse(&self.choices)
        }).map_err(|_| "choices_unavailable")?;
        Ok(self.describe(&mut state))
    }

    /// Under one lock with the check of a start, which so never sees an old choice.
    fn change(&self, state: &mut State, change: impl FnOnce(&mut Choices)) -> Answer {
        choices::change(&self.choices, |choices| { change(choices); Ok::<_, StoreError>(()) })
            .map_err(|_| "choices_unavailable")?;
        Ok(self.describe(state))
    }

    /// Start one session with what is left of today; the answer does not wait
    /// for it.
    pub fn start(self: &Arc<Self>) -> Answer { self.start_executing(execute) }

    fn start_executing(self: &Arc<Self>, execute: impl Fn(&ValidatedScenario, Limits, &GuardSession, &AtomicBool)
        -> Result<Vec<PhaseMeasurement>, ExecError> + Send + 'static) -> Answer {
        self.start_with(|s| run_session_with(s.authorization, s.candidates, s.earlier, 0, s.cancel, s.observe,
            s.read, execute))
    }

    fn start_with(self: &Arc<Self>, run: impl FnOnce(Session) -> Result<SessionReport, Halt>
        + Send + 'static) -> Answer {
        if !self.available || self.memory_too_small() { return Err("tests_unsupported"); }
        let class = (self.class)();
        let mut state = lock(&self.state);
        let begin = Instant::now();
        let load = || choices::load_repaired(&self.choices).map_err(|_| "choices_unavailable");
        if load()?.tests_allowed != Some(true) { return Err("tests_off"); }
        let alone = self.reserve(&state)?;
        // Again: another copy may have settled its time before it let go. The first charge checks the permission.
        let choices = load()?;
        let day = (self.today)();
        let used_before_ms = choices.used_on(day);
        let tests = choices.tests;
        let granted_ms = tests.day_ms().saturating_sub(used_before_ms).min(MAX_TOTAL_TIME.as_millis() as u64);
        if granted_ms == 0 { return Err("no_time_left"); }
        let unavailable = |_| "records_unavailable";
        let mut store = self.store().map_err(unavailable)?;
        if store.unreadable().map_err(unavailable)?.is_some() { return Err("record_unreadable"); }
        let earlier = store.earlier_for(class.as_ref()).map_err(unavailable)?;
        state.class = class.clone();
        let authorization = Authorization::new(Duration::from_millis(granted_ms), MAX_TESTS,
            tests.memory_ceiling_bytes, tests.memory_free_bytes).ok_or("choice_invalid")?;
        let processors = (self.processors)();
        let candidates: Vec<_> = tests.kinds.iter()
            .flat_map(|kind| reviewed::fitting(*kind, processors, tests.memory_ceiling_bytes)).collect();
        if candidates.is_empty() { return Err("session_unavailable"); }
        let shared = Arc::new(Shared { cancel: AtomicBool::new(false), requested: AtomicBool::new(false),
            revoked: AtomicBool::new(false),
            granted: tests, used_before_ms, begin, workers: Mutex::new(0),
            allowed_ms: AtomicU64::new(granted_ms) });
        *lock(&self.latest) = Some(Arc::clone(&shared));
        let (service, session) = (Arc::clone(self), Arc::clone(&shared));
        // The lock is held until `running` is set, so the thread cannot end before that.
        std::thread::Builder::new().name("research-session".into()).spawn(move || {
            let mut read = || {
                session.sample_capacity(service.processors);
                // Serialize with our own commits. A busy read would look like withdrawal.
                {
                    let _state = lock(&service.state);
                    session.check(choices::load(&service.choices).ok().as_ref());
                }
                (service.read)()
            };
            let mut recording = store.recording(class);
            let mut usage = Usage { day, used_ms: used_before_ms, counted_ms: 0 };
            // Under the lock, so that no answer sees the records and the state apart.
            let mut observe = |progress: Progress<'_>| {
                let mut state = lock(&service.state);
                let today = (service.today)();
                match progress {
                    Progress::Started { run, .. } => {
                        let required = usize::from(run.scenario.manifest().envelope.max_workers);
                        if required > (service.processors)() { return Err(Halt::Capacity); }
                        let used_ms = usage.count(today, session.elapsed_ms());
                        choices::charge(&service.choices, &session.granted, today, used_ms, run.upper_ms)?;
                        recording.observe(progress)?;
                        *lock(&session.workers) = required;
                        if let Some(running) = &mut state.running {
                            (running.latest, running.current) = (recording.latest(), Some(run.clone()));
                        }
                    }
                    Progress::Ended { attempt, stop } => {
                        let mut record = |discard: bool, cause| {
                            recording.record(Progress::Ended { attempt, stop: if discard { cause } else { stop } }, discard)
                        };
                        // Serialize the last permission check with withdrawal until the
                        // result is committed. A short test can finish between samples.
                        let mut checked = false;
                        let settled = choices::change(&service.choices, |choices| {
                            checked = true;
                            session.check(Some(choices));
                            let required = std::mem::take(&mut *lock(&session.workers));
                            let lost = required == 0 || required > (service.processors)();
                            // The executor also reports our own capacity cancellation as StoppedByPerson.
                            let revoked = session.revoked.load(Ordering::Acquire);
                            let requested = session.requested.load(Ordering::Acquire);
                            let guard = stop.filter(|end| matches!(end, End::StoppedByGuard(_)));
                            record(lost || revoked, guard.or(requested.then_some(End::StoppedByPerson)))?;
                            if (lost || revoked || requested) && guard.is_none() {
                                return Err(if revoked || requested { Halt::Changed } else { Halt::Capacity });
                            }
                            (choices.used_day, choices.used_ms) = (today, usage.count(today, session.elapsed_ms()));
                            Ok::<_, Halt>(())
                        });
                        // Unreadable choices cannot authorize a result. The separate
                        // records database can still keep the actual stop reason.
                        if !checked {
                            record(true, stop.filter(|end| *end != End::StoppedByPerson || !session.cancelled_internally()))?;
                        }
                        settled?;
                        if let Some(running) = &mut state.running { running.current = None; }
                        state.review = None;
                    }
                }
                Ok(())
            };
            let report = catch_unwind(AssertUnwindSafe(|| run(Session { authorization, candidates: &candidates,
                earlier: &earlier, cancel: &session.cancel, observe: &mut observe, read: &mut read })));
            let mut state = lock(&service.state);
            let today = (service.today)();
            let settled = choices::settle(&service.choices, today, usage.count(today, session.elapsed_ms()));
            let (end, saved) = match report.map(|report| settled.map_err(Halt::Store).and(report)) {
                Ok(Err(Halt::Changed)) | Ok(Ok(SessionReport { end: End::StoppedByPerson, .. }))
                    if session.cancelled_internally() => ("cancelled", true),
                Ok(Ok(report)) => (end_key(report.end), true),
                Ok(Err(Halt::Changed)) => (end_key(End::StoppedByPerson), true),
                Ok(Err(Halt::Capacity)) => ("cancelled", true),
                Ok(Err(Halt::NoTime)) => (end_key(End::Planner(NothingToRun::TimeUsed)), true),
                Ok(Err(Halt::Store(_))) => ("not-recorded", false),
                Err(_) => ("failed", false),
            };
            state.last = Some(Ended { end, latest: recording.latest(), saved });
            (state.running, state.review) = (None, None);
            service.ended.notify_all();
        }).map_err(|_| "session_unavailable")?;
        state.running = Some(Running { shared, latest: None,
            current: None, _alone: alone,
            started_at_ms: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64 });
        Ok(self.describe(&mut state))
    }

    /// Ask the session to stop, also in the middle of a test.
    pub fn stop(&self) -> Value {
        let mut state = lock(&self.state);
        if let Some(running) = &state.running { running.shared.stop(); }
        self.describe(&mut state)
    }

    /// Stop and wait until the session has ended, but never hold up the end of
    /// the application longer than `LONGEST_STOP` in all.
    pub fn shut_down(&self) {
        let deadline = Instant::now() + LONGEST_STOP;
        self.closed.store(true, Ordering::Release);
        if let Some(session) = &*lock(&self.latest) { session.stop(); }
        // Polled: waiting for a signal would take the lock back without a limit.
        loop {
            let state = match self.state.try_lock() {
                Ok(state) => Some(state),
                Err(TryLockError::Poisoned(error)) => Some(error.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            };
            if let Some(state) = state {
                let Some(running) = &state.running else { return };
                running.shared.stop();
            }
            if Instant::now() >= deadline { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn stopped<'a>(&self, state: MutexGuard<'a, State>, deadline: Instant) -> MutexGuard<'a, State> {
        if let Some(running) = &state.running { running.shared.stop(); }
        let longest = deadline.saturating_duration_since(Instant::now());
        self.ended.wait_timeout_while(state, longest, |state| state.running.is_some())
            .unwrap_or_else(PoisonError::into_inner).0
    }

    /// Newest first; `next` is the cursor for the following page.
    pub fn records(&self, before: Option<(u32, u32)>, limit: u32) -> Answer {
        if !(1..=MAX_LISTED).contains(&limit) { return Err("choice_invalid"); }
        let state = lock(&self.state);
        let mut listed = self.existing()
            .and_then(|store| store.map_or(Ok(vec![]), |store| store.newest(before, limit + 1)))
            .map_err(|_| "records_unavailable")?;
        let more = listed.len() > limit as usize;
        listed.truncate(limit as usize);
        let unfinished = state.running.as_ref().and_then(Running::unfinished);
        name_running(&mut listed, unfinished);
        let next = listed.last().filter(|_| more).map(|a| json!({ "session": a.session, "number": a.number }));
        let mut answer = json!({ "schema": RECORDS_FORMAT,
            "records": listed.into_iter().map(|mut a| {
                // A test that still runs may become shareable: nothing is said yet.
                let contribution = (a.outcome != "running").then(|| match contribution::preview(&a) {
                    Ok(preview) => json!({ "text": preview.text() }),
                    Err(refusal) => json!({ "refused": refusal.key() }),
                });
                // Keep the original localized failure reason in the view. Export
                // retains the exclusion marker alongside that reason.
                if let Some(reason) = a.withheld_failure() { a.cause = Some(reason.to_owned()); }
                let mut record = known(attempt_json(a));
                if let Some(contribution) = contribution { record["contribution"] = contribution; }
                record
            }).collect::<Vec<_>>() });
        if let Some(next) = next { answer["next"] = next; }
        Ok(answer)
    }

    /// The whole record as the document of `ExperimentStore::export`.
    pub fn export(&self) -> Result<String, &'static str> {
        let state = lock(&self.state);
        let unfinished = state.running.as_ref().and_then(Running::unfinished);
        self.existing().and_then(|store| store.map(|store| store.export_during(unfinished)).transpose())
            .map_err(|_| "records_unavailable")?.ok_or("records_empty")
    }

    /// Deleting what the running session is writing stops that session first.
    pub fn delete(&self, what: Deletion) -> Answer {
        let mut state = lock(&self.state);
        let own = state.running.as_ref().is_some_and(|running| {
            match what {
                Deletion::Everything => true,
                Deletion::Session(session) => running.latest.is_some_and(|(own, _)| own == session),
                Deletion::Attempt { session, number } => running.unfinished() == Some((session, number)),
            }
        });
        if own {
            state = self.stopped(state, Instant::now() + LONGEST_STOP);
            if state.running.is_some() { return Err("session_running"); }
        }
        // Another copy may be writing. The own session or measurement holds the lock itself.
        let _alone = (state.running.is_none() && state.measuring.is_none())
            .then(|| self.reserve(&state)).transpose()
            .map_err(|refusal| if refusal == "session_unavailable" { "records_unavailable" } else { refusal })?;
        let removed = match self.remove(what) {
            // The way out for the person; how many there were cannot be known.
            Err(error) if what == Deletion::Everything && error.stays() => {
                crate::remove_private(&self.records).map_err(|()| "records_unavailable")?;
                0
            }
            removed => removed.map_err(|_| "records_unavailable")?,
        };
        state.review = None;
        let kept = |session: u32| self.existing().ok().flatten().is_some_and(|store|
            store.newest(Some((session.saturating_add(1), 0)), 1).is_ok_and(|n| n.iter().any(|a| a.session == session)));
        if what == Deletion::Everything
            || state.last.as_ref().and_then(|last| last.latest).is_some_and(|(session, _)| !kept(session)) {
            state.last = None;
        }
        Ok(json!({ "schema": DELETION_FORMAT, "removed": removed }))
    }

    fn remove(&self, what: Deletion) -> Result<usize, StoreError> {
        if !crate::checked_database(&self.records).map_err(|()| StoreError::Unavailable)? { return Ok(0); }
        self.store()?.delete(what)
    }
}

/// Without the values that are not known.
fn known(value: Value) -> Value {
    match value {
        Value::Object(fields) => fields.into_iter().filter(|(_, v)| !v.is_null())
            .map(|(key, v)| (key, known(v))).collect(),
        Value::Array(items) => items.into_iter().map(known).collect(),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research_choices::tests::{crash, save, Dir};
    use autoference_core::workload::executor::RateSummary;
    use autoference_core::workload::session::{engine_version, plan_next, EarlierResult, Attempt, Outcome};
    use autoference_core::workload::{Metric, Workload};
    use autoference_core::supervision::{linux_limits::SwapCounters, StopReason};
    use rusqlite::Connection;
    use std::sync::mpsc;

    const CPU: &str = "cpu-integer";
    const BESIDE: &str = "everyday-beside-memory";

    #[test]
    fn two_at_once_is_its_own_permission_and_needs_two_processors() {
        let dir = Dir::new();
        let with = |processors: fn() -> usize| ResearchService { processors, ..ResearchService::new(dir.0.join("choices.sqlite3"),
            dir.0.join("records.sqlite3")) };
        let kinds = |service: &ResearchService| service.state()["kinds"].as_array().unwrap().iter()
            .map(|kind| kind["kind"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let (one, two) = (with(|| 1), with(|| 2));
        assert_eq!((kinds(&one).len(), kinds(&two).len()), (reviewed::KINDS.len() - 2, reviewed::KINDS.len()));
        assert!(!kinds(&one).contains(&BESIDE.into()) && kinds(&two).contains(&BESIDE.into()));
        // One that is allowed already stays in the list, so that the person can end it.
        one.allow_tests(tests(&[BESIDE], 7)).unwrap();
        assert!(kinds(&one).contains(&BESIDE.into()));
        // Everyday work and memory work apart are no permission for both at once.
        two.allow_tests(tests(&["office-layout", "memory-access"], 7)).unwrap();
        assert_eq!(two.state()["choices"]["tests"]["kinds"], json!(["office-layout", "memory-access"]));
        assert!(tests(&["office-layout", "memory-access"], 7).unwrap().kinds.iter()
            .flat_map(|kind| reviewed::candidates(*kind)).all(|entry| entry.scenario.phases.len() == 1));
        // Of the questions about threads only those that fit the processors.
        let threads = |processors| reviewed::fitting(Kind::ManyThreads, processors, u64::MAX).len();
        assert_eq!([1, 2, 7, 8, 32, 256].map(threads), [0, 1, 2, 3, 5, 5]);
        two.allow_tests(tests(&[BESIDE], 7)).unwrap();
        assert_eq!(two.state()["choices"]["tests"]["kinds"], json!([BESIDE]));
    }

    #[test]
    fn a_kind_that_no_longer_fits_stays_allowed_and_does_not_run() {
        const MANY: &str = "many-threads";
        let dir = Dir::new();
        let with = |processors: fn() -> usize| Arc::new(ResearchService { available: true, today: || DAY, memory: None, processors,
            ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) });
        let phases = |service: Arc<ResearchService>| {
            let (send, seen) = mpsc::channel();
            service.start_with(move |session| {
                send.send(session.candidates.iter().map(|entry| entry.scenario.phases.len()).collect::<Vec<_>>()).unwrap();
                finished(session)
            }).unwrap();
            wait(&service);
            seen.recv().unwrap()
        };
        with(|| 8).allow_tests(tests(&[CPU, MANY], 7)).unwrap();
        with(|| 1).allow_tests(tests(&[CPU, MANY], 5)).unwrap();
        assert_eq!(with(|| 1).state()["choices"]["tests"]["minutes_per_day"], 5);
        assert_eq!(phases(with(|| 1)), [1]);
        assert_eq!(phases(with(|| 4)), [1, 4, 6]);
        with(|| 8).allow_tests(tests(&[MANY], 5)).unwrap();
        let offered = |count| with(count).state()["kinds"].as_array().unwrap().iter()
            .find(|kind| kind["kind"] == MANY).unwrap().clone();
        assert_eq!(offered(|| 1)["processor_limited"], true);
        assert!(offered(|| 2).get("processor_limited").is_none());
        assert_eq!(with(|| 1).start_with(until_stopped), Err("session_unavailable"));
    }

    #[test]
    fn a_kind_that_needs_more_memory_runs_only_within_a_higher_limit() {
        let dir = Dir::new();
        let service = Arc::new(ResearchService { processors: || 4, available: true, today: || DAY, memory: None,
            ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) });
        let needed = service.state()["kinds"].as_array().unwrap().iter()
            .filter_map(|kind| Some((kind["kind"].as_str()?.to_owned(), kind.get("memory_bytes")?.as_u64()?))).collect::<Vec<_>>();
        let [(whole, bytes)] = &needed[..] else { panic!("{needed:?}") };
        assert_eq!((whole.as_str(), bytes >> 20), ("whole-memory", 777));
        let within = |kinds: &[&str], memory_ceiling_bytes| tests(kinds, 7).map(|tests| Tests { memory_ceiling_bytes, ..tests });
        service.allow_tests(within(&[whole], bytes - 1)).unwrap();
        assert_eq!(service.start_with(until_stopped), Err("session_unavailable"));
        for (ceiling, expected) in [(bytes - 1, 1), (*bytes, 1 + 3)] {
            service.allow_tests(within(&[CPU, whole], ceiling)).unwrap();
            let (send, seen) = mpsc::channel();
            service.start_with(move |session| { send.send(session.candidates.len()).unwrap(); finished(session) }).unwrap();
            wait(&service);
            assert_eq!(seen.recv().unwrap(), expected);
        }
    }

    #[test]
    fn a_kind_is_examined_by_the_questions_that_fit() {
        let two = &reviewed::fitting(Kind::ManyThreads, 2, u64::MAX)[0];
        let rate = RateSummary { median: 100.0, minimum: 99.0, spread: 2.0 };
        let past: Vec<_> = (0..6).map(|n| Earlier { session: n / 2, engine: engine_version(),
            question: reviewed::question(two).unwrap(), replicate: n,
            result: EarlierResult::Complete(vec![rate; two.scenario.phases.len()]) }).collect();
        assert_eq!([1, 2, 4].map(|processors| examined_kind(Kind::ManyThreads, processors, &past)),
            [Examined::NotYet, Examined::Enough, Examined::Partly]);
    }

    const DAY: i64 = 20_000;

    fn service(dir: &Dir) -> Arc<ResearchService> {
        Arc::new(ResearchService { available: true, processors: || 32, today: || DAY, memory: None,
            ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) })
    }

    #[test]
    fn changing_capacity_refreshes_review_and_admission_without_revoking_consent() {
        use std::sync::atomic::AtomicUsize;
        static CPUS: AtomicUsize = AtomicUsize::new(1);
        let dir = Dir::new();
        let service = Arc::new(ResearchService { processors: || CPUS.load(Ordering::Acquire),
            ..Arc::into_inner(service(&dir)).unwrap() });
        let listed = || service.state()["kinds"].as_array().unwrap().iter().any(|k| k["kind"] == BESIDE);
        assert!(!listed());
        lock(&service.state).review.as_mut().unwrap().1.fill(Examined::Enough);
        CPUS.store(2, Ordering::Release);
        assert!(listed());
        assert_eq!(service.state()["kinds"][0]["examined"], "not-yet");
        service.allow_tests(tests(&[BESIDE], 7)).unwrap();
        CPUS.store(1, Ordering::Release);
        assert!(listed());
        assert_eq!(service.start_with(finished), Err("session_unavailable"));
        CPUS.store(2, Ordering::Release);
        start_until_stopped(&service);
        CPUS.store(1, Ordering::Release);
        assert_eq!(wait(&service)["last"]["end"], "cancelled");
        assert_eq!(service.records(None, 1).unwrap()["records"][0]["cause"], "cancelled");
    }

    fn completed(run: NextRun) -> Attempt {
        let phases = run.scenario.manifest().phases.iter().enumerate().map(|(phase_index, phase)|
            PhaseMeasurement { phase_index, correct_units: phase.max_units,
                metric: if matches!(phase.workload, Workload::MemoryAccess | Workload::CacheAccess) {
                    Metric::BytesPerSecond
                } else { Metric::CorrectWorkPerSecond },
                repetitions: 5, first_pass_ns: Some(1),
                rate: Some(RateSummary { median: 100.0, minimum: 99.0, spread: 2.0 }) }).collect();
        Attempt { run, outcome: Outcome::Complete(phases), used: Duration::from_millis(5) }
    }

    #[test]
    fn a_sampled_shortage_survives_recovery_before_the_result() {
        use std::sync::atomic::AtomicUsize;
        static CPUS: AtomicUsize = AtomicUsize::new(2);
        for refresh in [false, true] {
            let dir = Dir::new();
            let service = Arc::new(ResearchService { processors: || CPUS.load(Ordering::Acquire),
                ..Arc::into_inner(service(&dir)).unwrap() });
            service.allow_tests(tests(&[BESIDE], 7)).unwrap();
            let looking = Arc::clone(&service);
            service.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                CPUS.store(1, Ordering::Release);
                if refresh { looking.state(); } else { (session.read)(); }
                CPUS.store(2, Ordering::Release);
                let attempt = completed(run);
                (session.observe)(Progress::Ended { attempt: &attempt, stop: None })?;
                finished(session)
            }).unwrap();
            let state = wait(&service);
            assert_eq!(state["last"]["end"], "cancelled", "refresh={refresh}");
            assert_eq!(state["records"]["stopped"], 1);
            assert_eq!(state["records"]["complete"], 0);
        }
    }

    #[test]
    fn an_explicit_stop_is_preserved_when_capacity_also_falls() {
        use std::sync::atomic::AtomicUsize;
        static CPUS: AtomicUsize = AtomicUsize::new(2);
        for (explicit, damaged) in [(true, false), (true, true), (false, true), (false, false)] {
            CPUS.store(2, Ordering::Release);
            let dir = Dir::new();
            let service = Arc::new(ResearchService { processors: || CPUS.load(Ordering::Acquire),
                ..Arc::into_inner(service(&dir)).unwrap() });
            service.allow_tests(tests(&[BESIDE], 7)).unwrap();
            let person = Arc::clone(&service);
            service.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                if explicit { person.stop(); }
                CPUS.store(1, Ordering::Release);
                (session.read)();
                if damaged { std::fs::write(&person.choices, b"damaged").unwrap(); }
                let attempt = stopped_after(run, 5);
                (session.observe)(Progress::Ended { attempt: &attempt, stop: Some(End::StoppedByPerson) })?;
                Ok(SessionReport { attempts: vec![attempt], end: End::StoppedByPerson })
            }).unwrap();
            let cause = if explicit { "person" } else { "cancelled" };
            assert_eq!(wait(&service)["last"]["end"], if damaged { "not-recorded" } else { cause });
            assert_eq!(service.records(None, 1).unwrap()["records"][0]["cause"], cause);
        }
    }

    #[test]
    fn a_short_run_cannot_save_a_result_after_losing_capacity_between_samples() {
        use std::sync::atomic::AtomicUsize;
        static CPUS: AtomicUsize = AtomicUsize::new(2);
        let dir = Dir::new();
        let service = Arc::new(ResearchService { processors: || CPUS.load(Ordering::Acquire),
            ..Arc::into_inner(service(&dir)).unwrap() });
        service.allow_tests(tests(&[BESIDE], 7)).unwrap();
        use autoference_core::workload::session::GuardStop;
        for guard in [None, Some(End::StoppedByGuard(GuardStop::NoReading))] {
            CPUS.store(2, Ordering::Release);
            service.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                CPUS.store(1, Ordering::Release);
                let attempt = completed(run);
                (session.observe)(Progress::Ended { attempt: &attempt, stop: guard })?;
                Ok(SessionReport { attempts: vec![attempt], end: guard.unwrap_or(End::Planner(NothingToRun::Finished)) })
            }).unwrap();
            let state = wait(&service);
            let cause = if guard.is_some() { "no-reading" } else { "cancelled" };
            assert_eq!(state["last"]["end"], cause);
            assert_eq!(state["records"]["complete"], 0);
            assert_eq!(service.records(None, 1).unwrap()["records"][0]["cause"], cause);
        }
    }

    fn use_time(service: &ResearchService, used_ms: u64) {
        choices::settle(&service.choices, DAY, used_ms).unwrap();
    }

    fn tests(kinds: &[&str], minutes: u32) -> Option<Tests> {
        Tests::new(kinds.iter().copied(), minutes, 1 << 30, 9 << 30)
    }

    fn next(candidates: &[Candidate], earlier: &[Earlier]) -> NextRun {
        let left = Authorization::new(MAX_TOTAL_TIME, 1, 1, 1).unwrap().remaining(Duration::ZERO, 0);
        plan_next(candidates, earlier, &[], left, 0).unwrap()
    }

    fn stopped_after(run: NextRun, used_ms: u64) -> Attempt {
        Attempt { run, outcome: Outcome::Stopped(StopReason::Cancelled), used: Duration::from_millis(used_ms) }
    }

    /// One recorded session with these attempts of today; `None` never ended.
    fn record(service: &ResearchService, used_ms: &[Option<u64>]) {
        let run = next(&reviewed::candidates(reviewed::KINDS[0]), &[]);
        let mut store = service.store().unwrap();
        let mut recording = store.recording(None);
        for (number, used) in (1..).zip(used_ms) {
            recording.observe(Progress::Started { number, run: &run }).unwrap();
            if let Some(used) = used {
                recording.observe(Progress::Ended { attempt: &stopped_after(run.clone(), *used),
                    stop: Some(End::StoppedByPerson) }).unwrap();
            }
        }
        lock(&service.state).review = None;
    }

    fn change_records(service: &ResearchService, sql: &str) {
        assert_eq!(Connection::open(&service.records).unwrap().execute(sql, []).unwrap(), 1);
        lock(&service.state).review = None;
    }

    fn finished(_: Session) -> Result<SessionReport, Halt> {
        Ok(SessionReport { attempts: vec![], end: End::Planner(NothingToRun::Finished) })
    }

    /// A session of one test that lasts until it is stopped. Bounded, so that a
    /// stop that never comes is a failure instead of a hang.
    fn until_stopped(session: Session) -> Result<SessionReport, Halt> {
        let run = next(session.candidates, session.earlier);
        (session.observe)(Progress::Started { number: 1, run: &run })?;
        let begin = Instant::now();
        while !session.cancel.load(Ordering::Acquire) {
            assert!(begin.elapsed() < Duration::from_secs(20), "never stopped");
            (session.read)();
        }
        let attempt = stopped_after(run, 5);
        (session.observe)(Progress::Ended { attempt: &attempt, stop: Some(End::StoppedByPerson) })?;
        Ok(SessionReport { attempts: vec![attempt], end: End::StoppedByPerson })
    }

    /// Start one and return once its test has begun.
    fn start_until_stopped(service: &Arc<ResearchService>) {
        let (announced, seen) = mpsc::channel();
        service.start_with(move |session| {
            let observe = session.observe;
            let mut tell = |progress: Progress<'_>| {
                observe(progress)?;
                let _ = announced.send(());
                Ok(())
            };
            until_stopped(Session { authorization: session.authorization, candidates: session.candidates,
                earlier: session.earlier, cancel: session.cancel, observe: &mut tell, read: session.read })
        }).unwrap();
        seen.recv().unwrap();
    }

    fn wait(service: &ResearchService) -> Value {
        drop(service.ended.wait_while(lock(&service.state), |state| state.running.is_some()).unwrap());
        service.state()
    }

    fn keys(value: &Value) -> Vec<&str> { value.as_object().unwrap().keys().map(String::as_str).collect() }

    #[test]
    fn three_levels_fit_the_memory_and_the_middle_one_is_shown_until_the_person_chooses() {
        let dir = Dir::new();
        let on = |memory| ResearchService { available: true, today: || DAY, memory: Some(memory),
            ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) };
        let level = |name, minutes, mib: u64, gib: u64| json!({ "name": name, "minutes_per_day": minutes,
            "memory_ceiling_bytes": mib << 20, "memory_free_bytes": gib << 30 });
        let large = on((60 << 30) + 1);
        assert_eq!(large.state()["levels"], json!([level("light", 30, 256, 31), level("middle", 60, 1024, 21),
            level("much", 180, 4096, 16)]));
        assert_eq!(on(4 << 30).state()["levels"], json!([level("light", 30, 256, 8), level("middle", 60, 1024, 8),
            level("much", 180, 4096, 8)]));
        assert_eq!(on(u64::MAX).state()["levels"][0]["memory_free_bytes"], json!(1_u64 << 40));
        assert_eq!(large.state()["choices"], json!({ "readable": true, "tests": { "kinds": [], "minutes_per_day": 60,
            "memory_ceiling_bytes": 1 << 30, "memory_free_bytes": 21_u64 << 30 } }));
        assert_eq!(large.state()["today"]["allowed_ms"], 3_600_000);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
        for (_, tests) in choices::levels(60 << 30) {
            assert!(Tests::new([CPU].into_iter(), tests.minutes_per_day, tests.memory_ceiling_bytes,
                tests.memory_free_bytes).is_some());
        }
        large.allow_tests(tests(&[CPU], 7)).unwrap();
        large.refuse_tests().unwrap();
        assert_eq!(large.state()["choices"]["tests"]["minutes_per_day"], 7);
    }

    #[test]
    fn a_computer_without_more_memory_than_the_guard_keeps_free_says_so_and_starts_nothing() {
        let dir = Dir::new();
        for (memory, enough) in [(None, true), (Some((8 << 30) + 1), true), (Some(8 << 30), false)] {
            let here = Arc::new(ResearchService { available: true, today: || DAY, memory,
                ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) });
            let state = here.state();
            assert_eq!((&state["available"], state.get("unavailable")),
                (&json!(enough), (!enough).then(|| json!("memory")).as_ref()), "{memory:?}");
            if !enough {
                here.allow_tests(tests(&[CPU], 7)).unwrap();
                assert_eq!(here.start_with(until_stopped), Err("tests_unsupported"));
            }
        }
    }

    #[test]
    fn a_first_look_shows_defaults_chooses_nothing_and_creates_no_file() {
        let dir = Dir::new();
        let service = service(&dir);
        let state = service.state();
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
        assert_eq!(keys(&state), ["available", "choices", "kinds", "limits", "records", "schema", "session",
            "sharing_open", "today"]);
        assert_eq!(state["schema"], STATE_FORMAT);
        assert_eq!(state["choices"], json!({ "readable": true, "tests": { "kinds": [], "minutes_per_day": 10,
            "memory_ceiling_bytes": 256 << 20, "memory_free_bytes": 8_u64 << 30 } }));
        assert_eq!(state["session"], json!({ "state": "idle" }));
        assert_eq!(state["today"], json!({ "allowed_ms": 600_000, "used_ms": 0 }));
        assert_eq!(state["records"], json!({ "state": "ready", "complete": 0, "unmeasured": 0, "failed": 0,
            "stopped": 0, "interrupted": 0 }));
        assert_eq!(state["kinds"].as_array().unwrap().len(), reviewed::KINDS.len());
        assert_eq!(state["kinds"][0], json!({ "kind": CPU, "examined": "not-yet" }));
        assert_eq!(service.start_with(until_stopped), Err("tests_off"));
        assert_eq!(service.export(), Err("records_empty"));
    }

    #[test]
    fn the_three_choices_are_separate_and_leaving_clears_only_sharing() {
        let dir = Dir::new();
        let service = service(&dir);
        let state = service.set_joined(true).unwrap();
        assert_eq!((&state["choices"]["joined"], &state["session"]["state"]), (&json!(true), &json!("idle")));
        assert_eq!((state["choices"].get("sharing"), state["choices"]["tests"].get("allowed")), (None, None));
        for closed in ["each-time", "automatic"] {
            assert_eq!(service.set_sharing(closed), Err("sharing_closed"));
        }
        assert_eq!(service.set_sharing("unknown"), Err("choice_invalid"));
        assert!(service.state()["choices"].get("sharing").is_none());
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        // A later build may have stored this.
        let stored = Choices { sharing: Some(Sharing::Automatic), ..choices::load(&service.choices).unwrap() };
        save(&service.choices, &stored).unwrap();
        service.set_joined(false).unwrap();
        assert_eq!(choices::load(&service.choices).unwrap(),
            Choices { joined: Some(false), sharing: None, ..stored });
        assert_eq!(service.set_sharing("none").unwrap()["choices"]["sharing"], "none");
    }

    #[test]
    fn tests_run_without_joining_one_session_at_a_time_and_report_their_progress() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&["memory-access"], 7)).unwrap();
        assert!(service.state()["choices"].get("joined").is_none());
        start_until_stopped(&service);
        assert_eq!(service.start_with(until_stopped), Err("session_running"));
        let session = &service.state()["session"];
        assert_eq!(keys(session), ["kind", "left_ms", "max_tests", "reason", "started_at_ms", "state",
            "stopping", "test"]);
        assert_eq!((&session["test"], &session["max_tests"], &session["kind"], &session["reason"]),
            (&json!(1), &json!(MAX_TESTS), &json!("memory-access"), &json!({ "key": "never-measured" })));
        assert!(session["left_ms"].as_u64().unwrap() <= 420_000);
        service.stop();
        assert_eq!(wait(&service)["last"], json!({ "end": "person", "tests": 1, "saved": true }));
        // A flag of an earlier session does not stop the next one.
        service.start_with(|session| {
            assert!(!session.cancel.load(Ordering::Acquire));
            finished(session)
        }).unwrap();
        assert_eq!(wait(&service)["last"], json!({ "end": "finished", "tests": 0 }));
    }

    #[test]
    fn a_session_gets_what_is_left_of_the_day_and_nothing_starts_without_it() {
        let dir = Dir::new();
        let service = service(&dir);
        let granted = |minutes| {
            let (send, received) = mpsc::channel();
            service.allow_tests(tests(&[CPU], minutes)).unwrap();
            use_time(&service, 59_000);
            assert_eq!(service.state()["today"]["used_ms"], 59_000);
            service.start_with(move |session| {
                send.send(session.authorization.remaining(Duration::ZERO, 0)).unwrap();
                finished(session)
            }).unwrap();
            wait(&service);
            received.recv().unwrap()
        };
        let expected = |ms| Authorization::new(Duration::from_millis(ms), MAX_TESTS, 1, 1).unwrap()
            .remaining(Duration::ZERO, 0);
        assert_eq!(granted(1), expected(1000));
        assert_eq!(granted(1440), expected(3_600_000), "one session is never longer than an hour");
        service.allow_tests(tests(&[CPU], 1)).unwrap();
        use_time(&service, 60_000);
        assert_eq!(service.start_with(until_stopped), Err("no_time_left"));
        // Too little for one more test.
        use_time(&service, 58_000);
        service.start_with(until_stopped).unwrap();
        assert_eq!(wait(&service)["last"], json!({ "end": "time-used", "tests": 0 }));
        // Only the time of this day counts.
        choices::settle(&service.choices, DAY - 1, 60_000).unwrap();
        assert_eq!(service.state()["today"], json!({ "allowed_ms": 60_000, "used_ms": 0 }));
        service.start_with(finished).unwrap();
        wait(&service);
    }

    #[test]
    fn a_new_day_starts_from_nothing_also_during_a_session() {
        let mut usage = Usage { day: DAY, used_ms: 5000, counted_ms: 0 };
        assert_eq!((usage.count(DAY, 100), usage.count(DAY, 350)), (5100, 5350));
        assert_eq!((usage.count(DAY + 1, 400), usage.count(DAY + 1, 460)), (50, 110));
    }

    /// The time that a crash leaves charged is that of the whole test.
    #[test]
    fn a_running_test_is_charged_in_full_and_settled_after_it() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        use_time(&service, 1000);
        let begin = Instant::now();
        start_until_stopped(&service);
        assert!(service.state()["today"]["used_ms"].as_u64().unwrap() >= 4000);
        service.stop();
        let used = wait(&service)["today"]["used_ms"].as_u64().unwrap();
        assert!(used <= 1000 + begin.elapsed().as_millis() as u64, "{used}");
        let (announced, seen) = mpsc::channel();
        let (go, wait_for) = mpsc::channel::<()>();
        service.start_with(move |session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            (session.observe)(Progress::Ended { attempt: &stopped_after(run, 5), stop: None })?;
            announced.send(()).unwrap();
            wait_for.recv().unwrap();
            finished(session)
        }).unwrap();
        seen.recv().unwrap();
        let between = service.state()["today"]["used_ms"].as_u64().unwrap();
        go.send(()).unwrap();
        assert!(between >= used && wait(&service)["today"]["used_ms"].as_u64().unwrap() >= between);
    }

    #[test]
    fn a_busy_foreign_commit_cancels_without_claiming_a_person_stopped_the_run() {
        for from_status in [false, true] {
            let dir = Dir::new();
            let service = service(&dir);
            service.allow_tests(tests(&[CPU], 7)).unwrap();
            let reader = Arc::clone(&service);
            service.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                let conn = Connection::open(&reader.choices).unwrap();
                conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
                if from_status {
                    assert_eq!(reader.state()["choices"]["readable"], false);
                } else {
                    (session.read)();
                }
                assert!(session.cancel.load(Ordering::Acquire));
                conn.execute_batch("COMMIT").unwrap();
                // The grant is readable again. The interrupted result is still unusable.
                (session.observe)(Progress::Ended { attempt: &completed(run), stop: Some(End::StoppedByPerson) })?;
                finished(session)
            }).unwrap();
            let state = wait(&service);
            assert_eq!(state["last"]["end"], "cancelled");
            assert_eq!(state["records"]["complete"], 0);
            assert_eq!(service.records(None, 1).unwrap()["records"][0]["cause"], "cancelled");
        }
    }

    #[test]
    fn sampling_waits_for_a_local_choice_commit_without_revoking_the_session() {
        let dir = Dir::new();
        let service = Arc::new(ResearchService { read: cool_and_idle, ..Arc::into_inner(service(&dir)).unwrap() });
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        let (go, begin) = mpsc::sync_channel(0);
        let (done, sampled) = mpsc::channel();
        service.start_with(move |session| {
            begin.recv().unwrap();
            (session.read)();
            done.send(session.cancel.load(Ordering::Acquire)).unwrap();
            finished(session)
        }).unwrap();

        // Hold the commit phase past SQLite's 250 ms read timeout.
        let state = lock(&service.state);
        let conn = Connection::open(&service.choices).unwrap();
        conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
        go.send(()).unwrap();
        let early = sampled.recv_timeout(Duration::from_millis(500));
        conn.execute_batch("COMMIT").unwrap();
        drop(state);
        assert_eq!(early, Err(mpsc::RecvTimeoutError::Timeout));
        assert!(!sampled.recv_timeout(Duration::from_secs(10)).unwrap());
        assert_eq!(wait(&service)["last"]["end"], "finished");
    }

    #[test]
    fn a_choice_that_no_longer_covers_the_session_stops_it() {
        let change = |used_ms: u64, change: &dyn Fn(&ResearchService) -> bool| {
            let dir = Dir::new();
            let service = service(&dir);
            service.allow_tests(tests(&[CPU, "office-layout"], 5)).unwrap();
            use_time(&service, used_ms);
            start_until_stopped(&service);
            let running = change(&service);
            if running {
                assert_eq!(service.state()["session"]["stopping"], false);
                service.stop();
            }
            let end = &wait(&service)["last"]["end"];
            assert_eq!(end, if service.state()["choices"]["readable"] == true { "person" } else { "not-recorded" });
        };
        let new = |kinds: &[&str], minutes, ceiling, free| Tests::new(kinds.iter().copied(), minutes, ceiling, free);
        let both = [CPU, "office-layout"];
        change(0, &|s| { s.refuse_tests().unwrap(); false });
        change(0, &|s| { s.allow_tests(new(&[CPU], 5, 1 << 30, 9 << 30)).unwrap(); false });
        change(0, &|s| { s.allow_tests(new(&both, 5, (1 << 30) - 1, 9 << 30)).unwrap(); false });
        change(0, &|s| { s.allow_tests(new(&both, 5, 1 << 30, (9 << 30) + 1)).unwrap(); false });
        change(60_000, &|s| { s.allow_tests(new(&both, 1, 1 << 30, 9 << 30)).unwrap(); false });
        // Something is left after the change, and the session ends when that is used.
        change(59_500, &|s| { s.allow_tests(new(&both, 1, 1 << 30, 9 << 30)).unwrap(); false });
        change(0, &|s| { s.allow_tests(new(&["cache-access", both[0], both[1]], 9, 2 << 30, 8 << 30)).unwrap(); true });
        // A choice that cannot be stored still stops the session.
        change(0, &|s| {
            // Keep the sampler from seeing the empty file between truncate and write.
            {
                let _state = lock(&s.state);
                std::fs::write(&s.choices, b"damaged").unwrap();
                assert!(choices::load(&s.choices).is_err());
            }
            assert_eq!(s.allow_tests(new(&[CPU], 5, 1 << 30, 9 << 30)), Err("choices_unavailable"));
            false
        });
    }

    #[test]
    fn nothing_starts_on_a_system_without_readings_or_on_content_that_cannot_be_read() {
        let dir = Dir::new();
        let ready = service(&dir);
        ready.allow_tests(tests(&[CPU], 7)).unwrap();
        let elsewhere = Arc::new(ResearchService { available: false,
            ..ResearchService::new(ready.choices.clone(), ready.records.clone()) });
        assert_eq!(elsewhere.start_with(until_stopped), Err("tests_unsupported"));
        assert_eq!(elsewhere.state()["available"], false);
        assert_eq!(elsewhere.state().get("unavailable").is_some(), autoference_core::INFERENCE_ENABLED);
        assert!(!ready.records.exists());

        std::fs::write(&ready.records, b"damaged").unwrap();
        assert_eq!(ready.start_with(until_stopped), Err("records_unavailable"));
        let state = ready.state();
        assert_eq!(state["records"], json!({ "state": "unavailable" }));
        assert_eq!(state["today"], json!({ "allowed_ms": 420_000, "used_ms": 0 }));
        assert_eq!(state["kinds"][0], json!({ "kind": CPU }));
        assert_eq!(std::fs::read(&ready.records).unwrap(), b"damaged");

        std::fs::write(&ready.choices, b"damaged").unwrap();
        assert_eq!(ready.start_with(until_stopped), Err("choices_unavailable"));
        assert_eq!(ready.state()["choices"], json!({ "readable": false, "tests": { "kinds": [],
            "minutes_per_day": 10, "memory_ceiling_bytes": 256 << 20, "memory_free_bytes": 8_u64 << 30 } }));
    }

    #[test]
    fn a_session_that_breaks_down_or_is_not_recorded_says_so() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        service.start_with(|_| panic!("session fault")).unwrap();
        assert_eq!(wait(&service)["last"], json!({ "end": "failed", "tests": 0 }));
        let elsewhere = Arc::clone(&service);
        service.start_with(move |session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            change_records(&elsewhere, "DELETE FROM attempt_phase");
            change_records(&elsewhere, "DELETE FROM attempt");
            (session.observe)(Progress::Ended { attempt: &stopped_after(run, 5), stop: None })?;
            finished(session)
        }).unwrap();
        assert_eq!(wait(&service)["last"], json!({ "end": "not-recorded", "tests": 1, "saved": false }));
    }

    #[test]
    fn the_running_test_is_never_called_interrupted() {
        let dir = Dir::new();
        let service = service(&dir);
        record(&service, &[Some(7), None]);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        start_until_stopped(&service);
        let outcomes = || service.records(None, 9).unwrap()["records"].as_array().unwrap().iter()
            .map(|a| a["outcome"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(outcomes(), ["running", "interrupted", "stopped"]);
        let listed = service.records(None, 9).unwrap();
        assert_eq!(listed["records"][0]["computer"]["threads"], json!(Class::read().map(|class| class.threads)));
        assert_eq!([0, 1, 2].map(|i| listed["records"][i].get("contribution").is_some()), [false, true, true]);
        assert_eq!(service.state()["records"]["interrupted"], 1);
        let exported: Value = serde_json::from_str(&service.export().unwrap()).unwrap();
        assert_eq!([0, 1, 2].map(|i| exported["attempts"][i]["outcome"].as_str().unwrap().to_owned()),
            ["stopped", "interrupted", "running"]);
        let running = &service.records(None, 1).unwrap()["records"][0];
        assert_eq!((running.get("used_ms"), running.get("cause")), (None, None));
        service.stop();
        wait(&service);
        assert_eq!(outcomes(), ["stopped", "interrupted", "stopped"]);
        // Between two tests of one session nothing is running.
        let (announced, seen) = mpsc::channel();
        service.start_with(move |session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            (session.observe)(Progress::Ended { attempt: &stopped_after(run, 5), stop: None })?;
            announced.send(()).unwrap();
            until_stopped(session)
        }).unwrap();
        seen.recv().unwrap();
        let listed = outcomes();
        assert_eq!(listed[listed.len() - 4..], ["stopped", "stopped", "interrupted", "stopped"]);
        service.stop();
        wait(&service);
    }

    #[test]
    fn a_commit_in_the_write_ahead_log_refreshes_older_records() {
        let dir = Dir::new();
        let reader = service(&dir);
        record(&reader, &[Some(7), Some(7)]);
        let writer = Connection::open(&reader.records).unwrap();
        writer.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;").unwrap();
        assert_eq!(reader.state()["records"]["state"], "ready");
        writer.execute("UPDATE attempt SET cause='later-version' WHERE number=1", []).unwrap();
        assert_eq!(reader.state()["records"]["state"], "attempt-unreadable");
    }

    #[test]
    fn a_changed_older_record_invalidates_the_visible_review() {
        let dir = Dir::new();
        let writer = service(&dir);
        record(&writer, &[Some(7), Some(7)]);
        let reader = service(&dir);
        reader.allow_tests(tests(&[CPU], 7)).unwrap();
        let same_time = || std::fs::File::options().write(true).open(&writer.records).unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000)).unwrap();
        same_time();
        assert_eq!(reader.state()["records"]["state"], "ready");
        change_records(&writer, "UPDATE attempt SET cause='later-version' WHERE number=1");
        assert_eq!(reader.state()["records"]["state"], "attempt-unreadable");
        change_records(&writer, "UPDATE attempt SET cause='cancelled' WHERE number=1");
        same_time();
        assert_eq!(reader.state()["records"]["state"], "ready");
        change_records(&writer, "UPDATE attempt SET cause='later-version' WHERE number=1");
        same_time();
        assert_eq!(reader.state()["records"]["state"], "attempt-unreadable");
        assert_eq!(reader.start_with(finished), Err("record_unreadable"));
        assert_eq!(reader.state()["records"]["state"], "attempt-unreadable");
        writer.delete(Deletion::Attempt { session: 1, number: 1 }).unwrap();
        assert_eq!(reader.state()["records"]["state"], "ready");
    }

    #[test]
    fn an_unreadable_attempt_blocks_a_start_until_it_is_deleted() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        record(&service, &[Some(7), Some(7)]);
        change_records(&service, "UPDATE attempt SET cause='later-version' WHERE number=2");
        assert_eq!(service.start_with(finished), Err("record_unreadable"));
        let state = service.state();
        assert_eq!(state["records"], json!({ "state": "attempt-unreadable", "attempt": { "session": 1, "number": 2 },
            "complete": 0, "unmeasured": 0, "failed": 0, "stopped": 2, "interrupted": 0 }));
        assert_eq!(state["kinds"][0], json!({ "kind": CPU }));
        assert_eq!(service.records(None, 1).unwrap()["records"][0]["readable"], false);
        let other = self::service(&dir);
        assert_eq!(other.state()["records"]["state"], "attempt-unreadable");
        service.delete(Deletion::Attempt { session: 1, number: 2 }).unwrap();
        assert_eq!(service.state()["records"]["state"], "ready");
        assert_eq!(other.state()["records"]["state"], "ready");
        // What the other copy remembers follows new records of this one.
        record(&service, &[Some(7)]);
        other.state();
        assert_eq!(lock(&other.state).review.as_ref().map(|((totals, ..), _)| totals.stopped), Some(2));
        // Also when one is deleted and one with the same outcome is added.
        let known = |service: &ResearchService| lock(&service.state).review.as_ref().map(|(seen, _)| seen.clone()).unwrap();
        let before = known(&other);
        let session = before.1.last().unwrap().session;
        service.delete(Deletion::Attempt { session, number: 1 }).unwrap();
        record(&service, &[Some(7)]);
        other.state();
        let after = known(&other);
        assert_eq!(after.0, before.0);
        assert!(after.1.last().unwrap().session > session);
        service.start_with(finished).unwrap();
        wait(&service);
    }

    #[test]
    fn records_are_listed_newest_first_in_bounded_pages() {
        let dir = Dir::new();
        let service = service(&dir);
        assert_eq!(service.records(None, 1).unwrap(), json!({ "schema": RECORDS_FORMAT, "records": [] }));
        assert!(!service.records.exists());
        record(&service, &[Some(1), Some(2)]);
        record(&service, &[Some(3)]);
        let first = service.records(None, 2).unwrap();
        assert_eq!((&first["records"][0]["used_ms"], &first["records"][1]["used_ms"], &first["next"]),
            (&json!(3), &json!(2), &json!({ "session": 1, "number": 2 })));
        assert_eq!(first["records"][0]["contribution"], json!({ "refused": "no-result" }));
        let last = service.records(Some((1, 2)), 2).unwrap();
        assert_eq!((&last["records"][0]["used_ms"], last.get("next")), (&json!(1), None));
        for limit in [0, MAX_LISTED + 1] {
            assert_eq!(service.records(None, limit), Err("choice_invalid"));
        }
    }

    fn cool_and_idle() -> Option<HostSafetySample> {
        Some(HostSafetySample { observed_at: Instant::now(), ram_total_bytes: Some(32 << 30),
            ram_available_bytes: Some(16 << 30), cpu_max_millidegrees_c: Some(50_000),
            memory_some_hundredths: Some(0), memory_full_hundredths: Some(0), io_full_hundredths: Some(0),
            swap: Some(SwapCounters { input_bytes: 0, output_bytes: 0 }) })
    }

    #[test]
    fn a_start_runs_the_planned_tests_and_keeps_every_result() {
        let dir = Dir::new();
        let with = |read| Arc::new(ResearchService { read, ..Arc::into_inner(service(&dir)).unwrap() });
        let ready = with(cool_and_idle);
        ready.allow_tests(tests(&[CPU], 7)).unwrap();
        // This fixture checks planning and persistence. A synthetic host
        // reading must not queue behind the same SQLite commit it monitors.
        // Keep admission through the service and sample it again on each run.
        ready.start_with(|s| {
            let mut first = Some((s.read)());
            run_session_with(s.authorization, s.candidates, s.earlier, 0, s.cancel,
                |progress| {
                    let started = matches!(progress, Progress::Started { .. });
                    (s.observe)(progress)?;
                    if started { assert!((s.read)().is_some()); }
                    Ok(())
                },
                || first.take().unwrap_or_else(cool_and_idle),
                |_, limits, _, _| {
                    assert_eq!(limits.memory_ceiling_bytes, 1 << 30);
                    Err(ExecError::Repetitions)
                })
        }).unwrap();
        let state = wait(&ready);
        let tests = state["last"]["tests"].as_u64().unwrap();
        assert!(tests > 0 && state["last"]["saved"] == true, "{state}");
        assert_eq!((&state["last"]["end"], &state["records"]["failed"]), (&json!("finished"), &json!(tests)));
        // The reading decides, also here: none, or one byte too little for the
        // chosen reserve of 9 GiB together with the ceiling.
        let refused = |read| {
            let service = with(read);
            service.start_executing(|_, _, _, _| unreachable!()).unwrap();
            wait(&service)["last"].clone()
        };
        assert_eq!(refused(|| None), json!({ "end": "no-reading", "tests": 0 }));
        assert_eq!(refused(|| cool_and_idle().map(|sample| HostSafetySample {
            ram_available_bytes: Some((10 << 30) - 1), ..sample })), json!({ "end": "memory-reserve", "tests": 0 }));
    }

    #[test]
    fn a_reference_measurement_and_a_session_keep_each_other_away() {
        let dir = Dir::new();
        let (service, second) = (service(&dir), service(&dir));
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        let measuring = service.measure().unwrap();
        assert_eq!(service.start_with(finished), Err("measurement_running"));
        assert_eq!(service.measure().err(), Some("measurement_running"));
        assert_eq!(second.start_with(finished), Err("session_running"));
        drop(measuring);
        start_until_stopped(&service);
        assert_eq!(service.measure().err(), Some("session_running"));
        assert_eq!(second.measure().err(), Some("session_running"));
        service.stop();
        wait(&service);
        assert!(service.measure().is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "real work under the real guard: depends on the load and the temperature of this computer"]
    fn a_real_session_is_recorded_whatever_this_computer_allows() {
        let dir = Dir::new();
        let service = Arc::new(ResearchService::new(dir.0.join("c"), dir.0.join("r")));
        service.allow_tests(tests(&[CPU], 1)).unwrap();
        service.start().unwrap();
        let state = wait(&service);
        assert!(!["not-recorded", "failed"].contains(&state["last"]["end"].as_str().unwrap()), "{state}");
        let counted: u64 = ["complete", "unmeasured", "failed", "stopped"].iter()
            .map(|key| state["records"][key].as_u64().unwrap()).sum();
        assert_eq!((state["last"]["tests"].as_u64(), &state["records"]["interrupted"]), (Some(counted), &json!(0)));
    }

    #[test]
    fn the_end_of_the_application_stops_the_session_and_waits_for_it() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        service.start_with(until_stopped).unwrap();
        service.shut_down();
        assert_eq!(lock(&service.state).last.as_ref().map(|last| last.end), Some("person"));
        // A start that was still waiting comes too late.
        assert_eq!(service.start_with(finished), Err("session_unavailable"));
    }

    #[test]
    fn deleting_never_leaves_a_running_session_with_half_a_record() {
        let dir = Dir::new();
        let service = service(&dir);
        record(&service, &[Some(1000), Some(2000)]);
        record(&service, &[Some(3000)]);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        start_until_stopped(&service);
        let removed = |what| service.delete(what).unwrap()["removed"].clone();
        assert_eq!(removed(Deletion::Attempt { session: 1, number: 1 }), 1);
        assert_eq!(removed(Deletion::Session(2)), 1);
        let state = service.state();
        assert_eq!((&state["session"]["state"], &state["session"]["stopping"]), (&json!("running"), &json!(false)));
        // Deleting gives the running session no extra time.
        assert!(state["today"]["used_ms"].as_u64().unwrap() >= 3000);
        // What the session itself is writing: it ends first, and nothing of it stays.
        for what in [Deletion::Attempt { session: 3, number: 1 }, Deletion::Session(4), Deletion::Everything] {
            if service.state()["session"]["state"] == "idle" { start_until_stopped(&service); }
            assert_eq!(removed(what), if what == Deletion::Everything { 2 } else { 1 });
            let state = service.state();
            assert_eq!(state["session"]["state"], "idle");
            assert!(state.get("last").is_none_or(|last| last["saved"] == true));
        }
        assert!(service.state().get("last").is_none());
        assert!(service.export().unwrap().contains("\"attempts\": []"));
    }

    #[test]
    fn a_start_next_to_a_refusal_never_runs_on_the_old_choice() {
        let dir = Dir::new();
        let service = service(&dir);
        for _ in 0..20 {
            service.allow_tests(tests(&[CPU], 1440)).unwrap();
            let refused = AtomicBool::new(false);
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| while !refused.load(Ordering::Acquire) { let _ = service.start_with(until_stopped); });
                }
                std::thread::sleep(Duration::from_millis(1));
                service.refuse_tests().unwrap();
                refused.store(true, Ordering::Release);
            });
            let state = service.state();
            assert!(state["session"]["state"] == "idle" || state["session"]["stopping"] == true, "{}", state["session"]);
            wait(&service);
        }
    }

    #[test]
    fn all_time_of_a_session_counts_and_deleting_gives_none_back() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        service.start_with(|session| {
            std::thread::sleep(Duration::from_millis(30));
            finished(session)
        }).unwrap();
        let used = wait(&service)["today"]["used_ms"].as_u64().unwrap();
        assert!(used >= 30, "{used}");
        service.delete(Deletion::Everything).unwrap();
        assert_eq!(service.state()["today"]["used_ms"], used);
    }

    #[test]
    fn permission_in_a_second_copy_applies_during_the_attempt_and_before_saving() {
        use autoference_core::workload::session::GuardStop;
        for change in ["restore", "sample", "refresh", "refuse", "narrow", "guard", "deadline", "failed", "wrong", "widen"] {
            let dir = Dir::new();
            let (first, second) = (service(&dir), service(&dir));
            first.allow_tests(tests(&[CPU, "office-layout"], 7)).unwrap();
            let guard = (change == "guard").then_some(End::StoppedByGuard(GuardStop::NoReading));
            let looking = Arc::clone(&first);
            first.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                let wider = || second.allow_tests(tests(&[CPU, "office-layout"], 8)).unwrap();
                match change {
                    "narrow" => { second.allow_tests(tests(&[CPU], 7)).unwrap(); }
                    "widen" => { wider(); }
                    _ => {
                        second.refuse_tests().unwrap();
                        if change == "sample" { (session.read)(); }
                        if change == "refresh" { looking.state(); }
                        if matches!(change, "sample" | "refresh") {
                            assert!(session.cancel.load(Ordering::Acquire));
                        }
                        if matches!(change, "sample" | "refresh" | "restore") {
                            assert_eq!(second.allow_tests(tests(&[CPU], 7)), Err("session_running"));
                            assert_eq!(second.state()["choices"]["tests"]["allowed"], false);
                        }
                    }
                }
                let mut attempt = completed(run);
                if change == "deadline" {
                    attempt.used = Duration::from_millis(attempt.run.upper_ms);
                    attempt.outcome = Outcome::Stopped(StopReason::Deadline);
                } else if change == "failed" {
                    attempt.outcome = Outcome::Failed(ExecError::Repetitions);
                } else if change == "wrong" {
                    attempt.outcome = Outcome::Failed(ExecError::IncorrectOutput { phase: 0, ordinal: 1 });
                }
                (session.observe)(Progress::Ended { attempt: &attempt, stop: guard })?;
                Ok(SessionReport { attempts: vec![], end: guard.unwrap_or(End::Planner(NothingToRun::Finished)) })
            }).unwrap();
            let state = wait(&first);
            if change == "widen" {
                assert_eq!(state["records"]["complete"], 1);
            } else {
                let cause = if guard.is_some() { "no-reading" } else { "person" };
                assert_eq!(state["last"]["end"], cause, "{change}");
                assert_eq!(state["records"]["complete"], 0);
                let record = &first.records(None, 1).unwrap()["records"][0];
                let reason = match change {
                    "wrong" => "incorrect-output",
                    "failed" => "repetitions",
                    _ => cause,
                };
                assert_eq!(record["cause"], reason, "{change}");
                if matches!(change, "failed" | "wrong") {
                    assert_eq!(record["outcome"], "failed");
                    let reopened = first.existing().unwrap().unwrap();
                    assert_eq!(reopened.earlier().unwrap()[0].result, EarlierResult::Cancelled);
                    assert!(reopened.export().unwrap().contains(&format!("withheld:{reason}")));
                }
                assert_eq!(record["contribution"], json!({"refused":"no-result"}), "{change}");
                assert_eq!(service(&dir).allow_tests(tests(&[CPU], 7)).unwrap()["choices"]["tests"]["allowed"], true);
            }
        }
    }

    #[test]
    fn stop_preserves_finished_work_but_withdrawal_invalidates_it() {
        for withdraw in [false, true] {
            let dir = Dir::new();
            let first = service(&dir);
            first.allow_tests(tests(&[CPU], 7)).unwrap();
            let person = Arc::clone(&first);
            first.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                let attempt = completed(run);
                if withdraw {
                    person.refuse_tests().unwrap();
                    person.allow_tests(tests(&[CPU], 7)).unwrap();
                } else {
                    person.stop();
                }
                (session.observe)(Progress::Ended { attempt: &attempt, stop: Some(End::StoppedByPerson) })?;
                finished(session)
            }).unwrap();
            let state = wait(&first);
            assert_eq!(state["last"]["end"], "person");
            assert_eq!(state["records"]["complete"], u32::from(!withdraw));
            assert_eq!(state["records"]["stopped"], u32::from(withdraw));
        }
    }

    #[test]
    fn unreadable_permission_preserves_the_stop_in_the_separate_records() {
        use autoference_core::workload::session::GuardStop;
        for (stop, cause) in [(None, "cancelled"), (Some(End::StoppedByPerson), "person"),
            (Some(End::StoppedByGuard(GuardStop::NoReading)), "no-reading")] {
            let dir = Dir::new();
            let first = service(&dir);
            first.allow_tests(tests(&[CPU], 7)).unwrap();
            let path = first.choices.clone();
            first.start_with(move |session| {
                let run = next(session.candidates, session.earlier);
                (session.observe)(Progress::Started { number: 1, run: &run })?;
                std::fs::write(path, b"damaged").unwrap();
                let attempt = if stop.is_some() { stopped_after(run, 5) } else { completed(run) };
                (session.observe)(Progress::Ended { attempt: &attempt, stop })?;
                finished(session)
            }).unwrap();
            assert_eq!(wait(&first)["last"]["end"], "not-recorded");
            let reopened = service(&dir);
            let records = reopened.state()["records"].clone();
            assert_eq!(records["interrupted"], 0);
            assert_eq!(records["complete"], 0);
            assert_eq!(records["stopped"], 1);
            assert_eq!(reopened.records(None, 1).unwrap()["records"][0]["cause"], cause);
        }
    }

    #[test]
    fn a_later_increase_never_extends_a_session_after_a_reduction() {
        let dir = Dir::new();
        let (first, second) = (service(&dir), service(&dir));
        first.allow_tests(tests(&[CPU], 7)).unwrap();
        use_time(&first, 30_000);
        let looking = Arc::clone(&first);
        first.start_with(move |session| {
            second.allow_tests(tests(&[CPU], 1)).unwrap();
            (session.read)();
            second.allow_tests(tests(&[CPU], 7)).unwrap();
            (session.read)();
            let state = lock(&looking.state);
            let shared = &state.running.as_ref().unwrap().shared;
            assert_eq!(shared.allowed_ms.load(Ordering::Acquire), 30_000);
            assert!(!session.cancel.load(Ordering::Acquire));
            finished(session)
        }).unwrap();
        assert_eq!(wait(&first)["last"]["end"], "finished");
    }

    #[test]
    fn a_second_copy_starts_nothing_and_its_refusal_reaches_the_running_session() {
        let dir = Dir::new();
        let (first, second) = (service(&dir), service(&dir));
        first.allow_tests(tests(&[CPU], 7)).unwrap();
        let (go, wait_for) = mpsc::channel();
        first.start_with(move |session| {
            wait_for.recv().unwrap();
            until_stopped(session)
        }).unwrap();
        assert_eq!(second.start_with(finished), Err("session_running"));
        second.refuse_tests().unwrap();
        go.send(()).unwrap();
        let state = wait(&first);
        assert_eq!(state["last"], json!({ "end": "person", "tests": 0 }));
        assert_eq!(state["records"]["interrupted"], 0);
        first.allow_tests(tests(&[CPU], 7)).unwrap();
        second.start_with(finished).unwrap();
        wait(&second);
    }

    #[test]
    fn looking_writes_nothing() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        record(&service, &[Some(1)]);
        let bytes = || [&service.choices, &service.records].map(|path| std::fs::read(path).unwrap());
        let before = bytes();
        service.state();
        service.records(None, 9).unwrap();
        service.export().unwrap();
        assert!(before == bytes());
    }

    #[test]
    fn the_last_session_goes_with_its_records() {
        let dir = Dir::new();
        let service = service(&dir);
        record(&service, &[Some(1)]);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        for what in [Deletion::Session(2), Deletion::Attempt { session: 3, number: 1 }] {
            start_until_stopped(&service);
            service.stop();
            wait(&service);
            service.delete(Deletion::Session(1)).unwrap();
            assert_eq!(service.state()["last"], json!({ "end": "person", "tests": 1, "saved": true }));
            service.delete(what).unwrap();
            assert!(service.state().get("last").is_none(), "{what:?}");
        }
    }

    #[test]
    fn only_the_person_replaces_files_that_cannot_be_read() {
        let dir = Dir::new();
        let service = service(&dir);
        service.set_joined(true).unwrap();
        for path in [&service.choices, &service.records] { std::fs::write(path, b"damaged").unwrap(); }
        assert_eq!(service.state()["records"], json!({ "state": "unavailable" }));
        assert_eq!(service.delete(Deletion::Session(1)), Err("records_unavailable"));
        assert_eq!(service.set_joined(true), Err("choices_unavailable"));
        assert_eq!(service.allow_tests(tests(&[CPU], 7)), Err("choices_unavailable"));
        for path in [&service.choices, &service.records] { assert_eq!(std::fs::read(path).unwrap(), b"damaged"); }
        service.delete(Deletion::Everything).unwrap();
        assert_eq!(service.state()["records"]["state"], "ready");
        let choices = &service.refuse_tests().unwrap()["choices"];
        assert_eq!((&choices["readable"], &choices["tests"]["allowed"], choices.get("joined")),
            (&json!(true), &json!(false), None));
    }

    #[test]
    fn a_file_that_is_only_locked_is_never_replaced() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        record(&service, &[Some(1)]);
        let locks = [&service.choices, &service.records].map(|path| {
            let conn = Connection::open(path).unwrap();
            conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
            conn
        });
        assert_eq!(service.refuse_tests(), Err("choices_unavailable"));
        assert_eq!(service.delete(Deletion::Everything), Err("records_unavailable"));
        drop(locks);
        let state = service.state();
        assert_eq!((&state["choices"]["tests"]["allowed"], &state["records"]["stopped"]), (&json!(true), &json!(1)));
    }

    #[test]
    fn the_state_shows_nothing_that_does_not_hold() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        // A later build may have stored this.
        save(&service.choices, &Choices { joined: Some(true), sharing: Some(Sharing::Automatic),
            ..choices::load(&service.choices).unwrap() }).unwrap();
        assert_eq!(service.state()["choices"]["sharing"], "none");
        // Between two tests.
        let (announced, seen) = mpsc::channel();
        service.start_with(move |session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            (session.observe)(Progress::Ended { attempt: &stopped_after(run, 5), stop: None })?;
            announced.send(()).unwrap();
            while !session.cancel.load(Ordering::Acquire) { std::thread::sleep(Duration::from_millis(1)); }
            finished(session)
        }).unwrap();
        seen.recv().unwrap();
        let session = service.stop()["session"].clone();
        assert_eq!(keys(&session), ["left_ms", "max_tests", "started_at_ms", "state", "stopping"]);
        assert_eq!(wait(&service)["last"]["tests"], 1);
        std::fs::write(&service.choices, b"damaged").unwrap();
        assert_eq!(service.state()["today"], json!({}));
    }

    #[test]
    fn quitting_always_stops_the_session_and_waits_no_longer_than_its_bound() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        let (stopped, seen) = mpsc::channel();
        let (go, hang) = mpsc::channel::<()>();
        service.start_with(move |session| {
            while !session.cancel.load(Ordering::Acquire) { std::thread::sleep(Duration::from_millis(1)); }
            stopped.send(()).unwrap();
            let _ = hang.recv();
            finished(session)
        }).unwrap();
        // Held as the observer does while it writes.
        let held = lock(&service.state);
        let (done, quit) = mpsc::channel();
        let (other, begin) = (Arc::clone(&service), Instant::now());
        std::thread::spawn(move || { other.shut_down(); let _ = done.send(begin.elapsed()); });
        assert!(seen.recv_timeout(LONGEST_STOP).is_ok(), "asked to stop without the lock");
        std::thread::sleep(LONGEST_STOP / 2);
        drop(held);
        // Two waits of their own would take half as long again.
        let took = quit.recv_timeout(LONGEST_STOP).unwrap();
        assert!(took < LONGEST_STOP * 13 / 10, "{took:?}");
        go.send(()).unwrap();
        wait(&service);
    }

    #[test]
    fn a_newer_file_is_never_replaced() {
        // The last one stands for words in a table that this SQLite does not know: it says "corrupt".
        for change in ["PRAGMA user_version=2", "PRAGMA user_version=2; CREATE TABLE unrelated(value)",
            "PRAGMA user_version=2; PRAGMA writable_schema=ON; UPDATE sqlite_schema SET sql='CREATE TABLE later('"] {
            let dir = Dir::new();
            let service = service(&dir);
            service.allow_tests(tests(&[CPU], 7)).unwrap();
            record(&service, &[Some(1)]);
            let files = || [&service.choices, &service.records].map(|path| std::fs::read(path).unwrap());
            for path in [&service.choices, &service.records] {
                Connection::open(path).unwrap().execute_batch(change).unwrap();
            }
            let before = files();
            assert_eq!(service.delete(Deletion::Everything), Err("records_unavailable"));
            assert_eq!(service.refuse_tests(), Err("choices_unavailable"));
            assert_eq!(service.start_with(finished), Err("choices_unavailable"));
            assert!(files() == before, "{change}");
            let state = service.state();
            assert_eq!([&state["choices"], &state["records"]].map(|part| part["newer"] == true), [true; 2], "{change}");
        }
    }

    #[test]
    fn a_whole_file_without_write_access_stays() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        record(&service, &[Some(1)]);
        let files = [&service.choices, &service.records];
        let whole = files.map(|path| std::fs::read(path).unwrap());
        #[cfg(windows)]
        let held = files.map(|path| {
            use std::os::windows::fs::OpenOptionsExt;
            // As a program that lets others only read.
            std::fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap()
        });
        #[cfg(unix)]
        for path in files {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400)).unwrap();
        }
        assert_eq!(service.refuse_tests(), Err("choices_unavailable"));
        assert_eq!(service.delete(Deletion::Everything), Err("records_unavailable"));
        #[cfg(windows)]
        drop(held);
        assert!(files.map(|path| std::fs::read(path).unwrap()) == whole);
    }

    #[test]
    fn a_damaged_file_can_always_be_replaced() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        record(&service, &[Some(1)]);
        let whole = [&service.choices, &service.records].map(|path| std::fs::read(path).unwrap());
        let mut stuck = vec![];
        for (at, value) in (0..112).flat_map(|at| [0, 5, 255].map(|value| (at, value))) {
            for (path, bytes) in [&service.choices, &service.records].into_iter().zip(&whole) {
                let mut bytes = bytes.clone();
                bytes[at] = value;
                std::fs::write(path, bytes).unwrap();
            }
            for (path, replaced) in [(&service.choices, service.refuse_tests().is_ok()),
                (&service.records, service.delete(Deletion::Everything).is_ok())] {
                if !replaced && !crate::newer_format(path) { stuck.push((at, value, path == &service.records)); }
            }
        }
        assert_eq!(stuck, [], "byte, value, records");
    }

    #[test]
    fn a_newer_version_is_seen_beside_a_log_and_keeps_a_lock() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        assert!(!crate::newer_format(&service.choices));
        // The new number is only in the log yet, as after a crash.
        let later = Connection::open(&service.choices).unwrap();
        later.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; PRAGMA user_version=2;").unwrap();
        assert_eq!(std::fs::read(&service.choices).unwrap()[63], 1);
        assert!(crate::newer_format(&service.choices));
        drop(later);
        let writer = Connection::open(&service.choices).unwrap();
        writer.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA application_id=0; BEGIN IMMEDIATE;").unwrap();
        assert!(crate::newer_format(&service.choices));
        // While its number cannot be read, it stays as well.
        let holder = Connection::open(&service.records).unwrap();
        holder.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE;").unwrap();
        assert_eq!(crate::remove_private(&service.records), Err(()));
        drop(holder);
        assert_eq!(crate::remove_private(&service.records), Ok(()));
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let file = format!(":{} ", std::fs::metadata(&service.choices).unwrap().ino());
            let locks = std::fs::read_to_string("/proc/locks").unwrap();
            assert!(locks.lines().any(|line| line.contains(" WRITE ") && line.contains(&file)), "the lock is gone");
        }
    }

    #[test]
    fn switching_tests_off_keeps_what_can_be_read_of_a_damaged_row() {
        for (damage, used_ms) in [("minutes_per_day=-1", 9000), ("kinds=CAST(x'ff' AS TEXT)", 9000),
            ("sharing=CAST(x'ff' AS TEXT)", 9000), ("joined=7", 9000), ("tests=7", 9000), ("used_ms=-1", 0)] {
            let dir = Dir::new();
            let service = service(&dir);
            service.set_joined(true).unwrap();
            service.set_sharing("none").unwrap();
            service.allow_tests(tests(&[CPU], 7)).unwrap();
            use_time(&service, 9000);
            Connection::open(&service.choices).unwrap().execute_batch(&format!(
                "PRAGMA ignore_check_constraints=ON; UPDATE choices SET {damage}")).unwrap();
            assert_eq!(service.state()["choices"]["readable"], false, "{damage}");
            assert_eq!(service.set_joined(true), Err("choices_unavailable"), "{damage}");
            let state = service.refuse_tests().unwrap();
            let expected = json!({ "readable": true, "tests": {
                "allowed": false, "kinds": [], "minutes_per_day": 10, "memory_ceiling_bytes": 256 << 20,
                "memory_free_bytes": 8_u64 << 30 } });
            assert_eq!((&state["choices"], &state["today"]["used_ms"]), (&expected, &json!(used_ms)), "{damage}");
        }
    }

    #[test]
    fn a_start_works_after_an_interrupted_write() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        let crashed = Arc::new(ResearchService { available: true, today: || DAY, memory: None,
            ..ResearchService::new(dir.0.join("crashed.sqlite3"), dir.0.join("crashed-records.sqlite3")) });
        record(&service, &[Some(1)]);
        crash(&service.choices, &crashed.choices, "UPDATE choices SET minutes_per_day=1");
        crash(&service.records, &crashed.records, "UPDATE attempt SET used_ms=2");
        let state = crashed.state();
        assert_eq!((&state["choices"]["readable"], &state["records"]["state"]), (&json!(false), &json!("unavailable")));
        crashed.start_with(finished).unwrap();
        let state = wait(&crashed);
        assert_eq!((&state["last"]["end"], &state["choices"]["tests"]["minutes_per_day"]), (&json!("finished"), &json!(7)));
        assert_eq!(crashed.records(None, 1).unwrap()["records"][0]["used_ms"], 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_never_replaced() {
        let dir = Dir::new();
        let service = service(&dir);
        let target = dir.0.join("target");
        std::fs::write(&target, b"damaged").unwrap();
        for path in [&service.choices, &service.records] { std::os::unix::fs::symlink(&target, path).unwrap(); }
        assert_eq!(service.refuse_tests(), Err("choices_unavailable"));
        assert_eq!(service.delete(Deletion::Everything), Err("records_unavailable"));
        for path in [&service.choices, &service.records] { assert!(path.symlink_metadata().unwrap().is_symlink()); }
        assert_eq!(std::fs::read(&target).unwrap(), b"damaged");
    }

    #[test]
    fn a_new_day_gives_a_running_session_no_time_of_the_old_one() {
        static TODAY: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(DAY);
        let dir = Dir::new();
        let service = Arc::new(ResearchService { today: || TODAY.load(Ordering::Acquire),
            ..Arc::into_inner(service(&dir)).unwrap() });
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        use_time(&service, 400_000);
        service.start_with(|session| {
            TODAY.store(DAY + 1, Ordering::Release);
            until_stopped(session)
        }).unwrap();
        while service.state()["session"].get("test").is_none() { std::thread::sleep(Duration::from_millis(1)); }
        service.stop();
        let used = wait(&service)["today"]["used_ms"].as_u64().unwrap();
        assert!(used < 400_000, "{used}");
        assert_eq!(choices::load(&service.choices).unwrap().used_day, DAY + 1);
    }

    #[test]
    fn a_result_counts_as_soon_as_its_test_ends() {
        let dir = Dir::new();
        let service = service(&dir);
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        start_until_stopped(&service);
        // Looked at during the test, so that the verdict is known.
        assert_eq!(service.state()["kinds"][0]["examined"], "not-yet");
        service.stop();
        wait(&service);
        let (announced, seen) = mpsc::channel();
        let looking = Arc::clone(&service);
        service.start_with(move |session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            looking.state();
            (session.observe)(Progress::Ended { attempt: &completed(run), stop: None })?;
            announced.send(looking.state()).unwrap();
            finished(session)
        }).unwrap();
        let state = seen.recv().unwrap();
        assert_eq!((&state["records"]["complete"], &state["kinds"][0]["examined"]), (&json!(1), &json!("partly")));
        wait(&service);
        let shared = service.records(None, 1).unwrap()["records"][0]["contribution"]["text"].as_str().map(str::to_owned).unwrap();
        assert!(shared.contains(r#""outcome":"complete","phases":[{"median":100,"#), "{shared}");
        for own in ["session", "number", "day", "used_ms", "replicate"] { assert!(!shared.contains(own), "{own}: {shared}"); }
        // Each test keeps its own, also when a newer one differs.
        record(&service, &[Some(1)]);
        let both = service.records(None, 2).unwrap();
        assert_eq!((&both["records"][0]["contribution"], &both["records"][1]["contribution"]),
            (&json!({ "refused": "no-result" }), &json!({ "text": shared })));
    }

    #[test]
    fn class_observation_leaves_the_progress_lock_free() {
        static SERVICE: std::sync::OnceLock<std::sync::Weak<ResearchService>> = std::sync::OnceLock::new();
        let dir = Dir::new();
        let service = Arc::new(ResearchService { class: || {
            let service = SERVICE.get().unwrap().upgrade().unwrap();
            assert!(service.state.try_lock().is_ok());
            None
        }, ..Arc::into_inner(service(&dir)).unwrap() });
        SERVICE.set(Arc::downgrade(&service)).unwrap();
        record(&service, &[Some(1)]);
        service.state();
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        service.start_with(finished).unwrap();
        wait(&service);
    }

    #[test]
    fn another_computer_class_keeps_its_record_but_cannot_steer_a_restart() {
        let dir = Dir::new();
        let first = service(&dir);
        first.allow_tests(tests(&[CPU], 7)).unwrap();
        first.start_with(|session| {
            let run = next(session.candidates, session.earlier);
            (session.observe)(Progress::Started { number: 1, run: &run })?;
            (session.observe)(Progress::Ended { attempt: &completed(run), stop: None })?;
            finished(session)
        }).unwrap();
        assert_eq!(wait(&first)["records"]["complete"], 1);
        change_records(&first, "UPDATE attempt SET isa='other',cores=2,threads=4,memory_gib=16");
        drop(first);

        static MATCHES: AtomicBool = AtomicBool::new(true);
        let second = Arc::new(ResearchService {
            class: || Some(Class { isa: if MATCHES.load(Ordering::Acquire) { "other" } else { "current" }.into(),
                cores: 2, threads: 4, memory_gib: 16 }),
            ..Arc::into_inner(service(&dir)).unwrap()
        });
        assert_eq!(second.state()["kinds"][0]["examined"], "partly");
        let writer = service(&dir);
        change_records(&writer, "UPDATE attempt SET isa='different'");
        assert_eq!(second.state()["kinds"][0]["examined"], "not-yet");
        change_records(&writer, "UPDATE attempt SET isa='other'");
        assert_eq!(second.state()["kinds"][0]["examined"], "partly");
        MATCHES.store(false, Ordering::Release);
        let state = second.state();
        assert_eq!(state["records"]["complete"], 1);
        assert_eq!(state["kinds"][0]["examined"], "not-yet");
        second.start_with(|session| {
            let run = next(session.candidates, session.earlier);
            assert_eq!(run.reason, autoference_core::workload::session::Reason::NeverMeasured);
            assert_eq!(run.scenario.manifest().replicate, 1);
            finished(session)
        }).unwrap();
        assert_eq!(wait(&second)["last"]["end"], "finished");
    }

    #[test]
    fn nothing_is_deleted_while_another_copy_runs_a_session() {
        let dir = Dir::new();
        let (first, second) = (service(&dir), service(&dir));
        first.allow_tests(tests(&[CPU], 7)).unwrap();
        start_until_stopped(&first);
        for what in [Deletion::Everything, Deletion::Session(1), Deletion::Attempt { session: 1, number: 1 }] {
            assert_eq!(second.delete(what), Err("session_running"));
        }
        first.stop();
        assert_eq!(wait(&first)["last"]["saved"], true);
        assert_eq!(second.delete(Deletion::Everything).unwrap()["removed"], 1);
        // The own reference measurement writes no records.
        let _measuring = second.measure().unwrap();
        second.delete(Deletion::Everything).unwrap();
    }
}
