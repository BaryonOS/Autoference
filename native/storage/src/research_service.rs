//! W04 the research service behind the application: the stored choices, one
//! guarded session at a time on its own thread, and its records. No page and
//! no network here; every answer is versioned JSON. What cannot be read is
//! absent from an answer, never zero.
use crate::experiment_record::{attempt_json, end_key, reason_keys, Deletion, ExperimentStore, Totals};
use crate::research_choices::{self as choices, Choices, Sharing, Tests};
use crate::workload_measurement::StoreError;
use autoference_core::supervision::linux_limits::HostSafetySample;
use autoference_core::workload::session::{examined, run_session, Authorization, Candidate, Earlier,
    Examined, NextRun, Progress, SessionReport, MAX_TOTAL_TIME};
use autoference_core::workload::{identity::workload_id, reviewed, Workload};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const STATE_FORMAT: &str = "essential-research-state-v1";
pub const RECORDS_FORMAT: &str = "essential-research-records-v1";
pub const DELETION_FORMAT: &str = "essential-research-deletion-v1";
/// More than the planner needs when every question keeps varying.
pub const MAX_TESTS: u32 = 64;
pub const MAX_LISTED: u32 = 100;

type Answer = Result<Value, &'static str>;

/// What `run_session` receives.
struct Session<'a> {
    authorization: Authorization,
    candidates: &'a [Candidate],
    earlier: &'a [Earlier],
    cancel: &'a AtomicBool,
    observe: &'a mut dyn FnMut(Progress<'_>) -> Result<(), StoreError>,
    read: &'a mut (dyn FnMut() -> Option<HostSafetySample> + Send),
}

/// How a session ended. `saved`: the result of every attempt is in the records.
struct Ended {
    end: &'static str,
    tests: u32,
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

pub struct ResearchService {
    /// Host readings exist on this system.
    available: bool,
    choices: PathBuf,
    records: PathBuf,
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    last: Option<Ended>,
    /// Until the records change.
    review: Option<Review>,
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
    granted: Tests,
    granted_ms: u64,
    used_before_ms: u64,
    started_at_ms: u64,
    current: Option<Current>,
}

struct Current {
    session: u32,
    number: u32,
    run: NextRun,
    /// Its end is not in the records yet, which call it interrupted.
    unfinished: bool,
}

/// Shared with the threads of one session.
struct Shared {
    cancel: AtomicBool,
    begin: Instant,
    allowed_ms: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn day_ms(tests: &Tests) -> u64 { u64::from(tests.minutes_per_day) * 60_000 }

impl Shared {
    fn elapsed_ms(&self) -> u64 { self.begin.elapsed().as_millis() as u64 }

    fn left_ms(&self) -> u64 {
        self.allowed_ms.load(Ordering::Acquire).saturating_sub(self.elapsed_ms())
    }

    fn stop(&self) { self.cancel.store(true, Ordering::Release); }
}

impl Running {
    /// Keep the session within a new choice, or stop it.
    fn restrict(&self, tests: &Tests) {
        let left = day_ms(tests).saturating_sub(self.used_before_ms);
        self.shared.allowed_ms.store(self.granted_ms.min(left), Ordering::Release);
        let covered = self.granted.kinds.iter().all(|kind| tests.kinds.contains(kind))
            && tests.memory_ceiling_bytes >= self.granted.memory_ceiling_bytes
            && tests.memory_free_bytes <= self.granted.memory_free_bytes;
        if !covered || self.shared.left_ms() == 0 {
            self.shared.stop();
        }
    }

    fn unfinished(&self) -> Option<(u32, u32)> {
        self.current.as_ref().filter(|c| c.unfinished).map(|c| (c.session, c.number))
    }

    fn describe(&self) -> Value {
        let mut answer = json!({ "state": "running", "max_tests": MAX_TESTS,
            "stopping": self.shared.cancel.load(Ordering::Acquire),
            "started_at_ms": self.started_at_ms, "left_ms": self.shared.left_ms() });
        if let Some(Current { number, run, .. }) = &self.current {
            answer["test"] = (*number).into();
            answer["kind"] = run.scenario.manifest().phases.first().and_then(|p| workload_id(p.workload)).into();
            let (key, value) = reason_keys(run.reason);
            answer["reason"] = json!({ "key": key });
            if let Some(value) = value { answer["reason"]["value"] = value.into(); }
        }
        answer
    }
}

fn examined_kind(kind: Workload, earlier: &[Earlier]) -> Examined {
    let entries: Vec<_> = reviewed::candidates(kind).iter().map(|entry|
        reviewed::question(entry).map_or(Examined::NotYet, |q| examined(&q, earlier))).collect();
    let all = |wanted| entries.iter().all(|verdict| *verdict == wanted);
    if all(Examined::NotYet) { Examined::NotYet }
    else if all(Examined::Enough) { Examined::Enough }
    else { Examined::Partly }
}

impl ResearchService {
    pub fn new(choices: PathBuf, records: PathBuf) -> Self {
        Self { available: cfg!(target_os = "linux"), choices, records, state: Mutex::default(),
            ended: Condvar::new() }
    }

    fn store(&self) -> Result<ExperimentStore, StoreError> {
        ExperimentStore::open(crate::open_private(&self.records).map_err(|()| StoreError::Unavailable)?)
    }

    /// `None` while nothing was ever recorded, so that looking creates no file.
    fn existing(&self) -> Result<Option<ExperimentStore>, StoreError> {
        crate::checked_database(&self.records).map_err(|()| StoreError::Unavailable)?
            .then(|| self.store()).transpose()
    }

    fn recorded(&self, state: &mut State) -> Result<(Totals, Review), StoreError> {
        let store = self.existing()?;
        let totals = store.as_ref().map(ExperimentStore::totals).transpose()?.unwrap_or_default();
        if let Some(review) = &state.review { return Ok((totals, review.clone())); }
        let review = match store.as_ref().map(ExperimentStore::unreadable).transpose()?.flatten() {
            Some((session, number)) => Review::Unreadable(session, number),
            None => {
                let earlier = store.as_ref().map(ExperimentStore::earlier).transpose()?.unwrap_or_default();
                Review::Examined(reviewed::KINDS.map(|kind| examined_kind(kind, &earlier)).to_vec())
            }
        };
        state.review = Some(review.clone());
        Ok((totals, review))
    }

    pub fn state(&self) -> Value { self.describe(&mut lock(&self.state)) }

    fn describe(&self, state: &mut State) -> Value {
        let stored = choices::load(&self.choices);
        let readable = stored.is_ok();
        let Choices { joined, tests_allowed, tests, sharing } = stored.unwrap_or_default();
        let kinds: Vec<_> = tests.kinds.iter().map(|k| workload_id(*k)).collect();
        let mut chosen = json!({ "readable": readable, "tests": { "kinds": kinds,
            "minutes_per_day": tests.minutes_per_day, "memory_ceiling_bytes": tests.memory_ceiling_bytes,
            "memory_free_bytes": tests.memory_free_bytes } });
        if let Some(joined) = joined { chosen["joined"] = joined.into(); }
        if let Some(allowed) = tests_allowed { chosen["tests"]["allowed"] = allowed.into(); }
        if let Some(sharing) = sharing { chosen["sharing"] = sharing.key().into(); }

        let recorded = self.recorded(state);
        let mut today = json!({ "allowed_ms": day_ms(&tests) });
        let mut records = json!({ "state": "unavailable" });
        let mut verdicts = vec![];
        if let Ok((totals, review)) = recorded {
            today["used_ms"] = state.running.as_ref().map_or(totals.used_today_ms,
                |r| r.used_before_ms + r.shared.elapsed_ms()).into();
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
        }
        let mut kinds: Vec<_> = reviewed::KINDS.iter().map(|k| json!({ "kind": workload_id(*k) })).collect();
        for (kind, verdict) in kinds.iter_mut().zip(verdicts) {
            kind["examined"] = match verdict {
                Examined::NotYet => "not-yet",
                Examined::Partly => "partly",
                Examined::Enough => "enough",
            }.into();
        }
        let mut answer = json!({ "schema": STATE_FORMAT, "available": self.available, "sharing_open": false,
            "choices": chosen, "limits": {
                "minutes_per_day": [choices::MINUTES_PER_DAY.start(), choices::MINUTES_PER_DAY.end()],
                "memory_ceiling_bytes": [choices::MEMORY_CEILING_BYTES.start(), choices::MEMORY_CEILING_BYTES.end()],
                "memory_free_bytes": [choices::MEMORY_FREE_BYTES.start(), choices::MEMORY_FREE_BYTES.end()] },
            "session": state.running.as_ref().map_or_else(|| json!({ "state": "idle" }), Running::describe),
            "today": today, "kinds": kinds, "records": records });
        if let Some(last) = &state.last {
            answer["last"] = json!({ "end": last.end, "tests": last.tests, "saved": last.saved });
        }
        answer
    }

    pub fn set_joined(&self, joined: bool) -> Answer {
        self.change(|choices| {
            choices.joined = Some(joined);
            if !joined { choices.sharing = None; }
        })
    }

    /// Sharing is closed in this build: only `none` can be stored.
    pub fn set_sharing(&self, sharing: &str) -> Answer {
        match Sharing::parse(sharing).ok_or("choice_invalid")? {
            Sharing::None => self.change(|choices| choices.sharing = Some(Sharing::None)),
            _ => Err("sharing_closed"),
        }
    }

    pub fn allow_tests(&self, tests: Option<Tests>) -> Answer {
        let tests = tests.filter(|tests| !tests.kinds.is_empty()).ok_or("choice_invalid")?;
        // Before the choice is stored: a failing store must not keep a session running.
        if let Some(running) = &lock(&self.state).running { running.restrict(&tests); }
        self.change(|choices| (choices.tests_allowed, choices.tests) = (Some(true), tests))
    }

    pub fn refuse_tests(&self) -> Answer {
        self.stop();
        self.change(|choices| choices.tests_allowed = Some(false))
    }

    fn change(&self, change: impl FnOnce(&mut Choices)) -> Answer {
        let mut state = lock(&self.state);
        let unavailable = |_| "choices_unavailable";
        let mut choices = choices::load(&self.choices).map_err(unavailable)?;
        change(&mut choices);
        choices::save(&self.choices, &choices).map_err(unavailable)?;
        Ok(self.describe(&mut state))
    }

    /// Start one session with what is left of today; the answer does not wait
    /// for it.
    pub fn start(self: &Arc<Self>) -> Answer {
        self.start_with(|s| run_session(s.authorization, s.candidates, s.earlier, 0, s.cancel, s.observe, s.read))
    }

    fn start_with(self: &Arc<Self>, run: impl FnOnce(Session) -> Result<SessionReport, StoreError>
        + Send + 'static) -> Answer {
        if !self.available { return Err("tests_unsupported"); }
        let mut state = lock(&self.state);
        if state.running.is_some() { return Err("session_running"); }
        let choices = choices::load(&self.choices).map_err(|_| "choices_unavailable")?;
        if choices.tests_allowed != Some(true) { return Err("tests_off"); }
        let tests = choices.tests;
        // Time that cannot be read must not count as unused.
        let unavailable = |_| "records_unavailable";
        let mut store = self.store().map_err(unavailable)?;
        if store.unreadable().map_err(unavailable)?.is_some() { return Err("record_unreadable"); }
        let used_before_ms = store.totals().map_err(unavailable)?.used_today_ms;
        let earlier = store.earlier().map_err(unavailable)?;
        let granted_ms = day_ms(&tests).saturating_sub(used_before_ms).min(MAX_TOTAL_TIME.as_millis() as u64);
        if granted_ms == 0 { return Err("no_time_left"); }
        let authorization = Authorization::new(Duration::from_millis(granted_ms), MAX_TESTS,
            tests.memory_ceiling_bytes, tests.memory_free_bytes).ok_or("choice_invalid")?;
        let candidates: Vec<_> = tests.kinds.iter().flat_map(|kind| reviewed::candidates(*kind)).collect();
        let shared = Arc::new(Shared { cancel: AtomicBool::new(false), begin: Instant::now(),
            allowed_ms: AtomicU64::new(granted_ms) });
        let (service, session) = (Arc::clone(self), Arc::clone(&shared));
        // The lock is held until `running` is set, so the thread cannot end before that.
        std::thread::Builder::new().name("research-session".into()).spawn(move || {
            let mut read = || {
                // The authorization is fixed, but the person may have lowered a limit since.
                if session.left_ms() == 0 { session.stop(); }
                read_host()
            };
            let mut recording = store.recording();
            // Under the lock, so that no answer sees the records and the state apart.
            let mut observe = |progress: Progress<'_>| {
                let mut state = lock(&service.state);
                recording.observe(progress)?;
                if let Some(running) = &mut state.running {
                    match progress {
                        Progress::Started { number, run } => running.current = recording.latest()
                            .map(|(session, _)| Current { session, number, run: run.clone(), unfinished: true }),
                        Progress::Ended { .. } => if let Some(current) = &mut running.current {
                            current.unfinished = false;
                        },
                    }
                }
                Ok(())
            };
            let report = catch_unwind(AssertUnwindSafe(|| run(Session { authorization, candidates: &candidates,
                earlier: &earlier, cancel: &session.cancel, observe: &mut observe, read: &mut read })));
            let mut state = lock(&service.state);
            let tests = state.running.as_ref().and_then(|r| r.current.as_ref()).map_or(0, |c| c.number);
            state.last = Some(match report {
                Ok(Ok(report)) => Ended { end: end_key(report.end), tests, saved: true },
                Ok(Err(_)) => Ended { end: "not-recorded", tests, saved: false },
                Err(_) => Ended { end: "failed", tests, saved: false },
            });
            (state.running, state.review) = (None, None);
            service.ended.notify_all();
        }).map_err(|_| "session_unavailable")?;
        state.running = Some(Running { shared, granted: tests, granted_ms, used_before_ms, current: None,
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
    /// the application for a reading that hangs.
    pub fn shut_down(&self) { drop(self.stopped(lock(&self.state))); }

    fn stopped<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        if let Some(running) = &state.running { running.shared.stop(); }
        self.ended.wait_timeout_while(state, Duration::from_secs(5), |state| state.running.is_some())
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
        for attempt in &mut listed {
            if unfinished == Some((attempt.session, attempt.number)) { attempt.outcome = "running".into(); }
        }
        let next = listed.last().filter(|_| more).map(|a| json!({ "session": a.session, "number": a.number }));
        let mut answer = json!({ "schema": RECORDS_FORMAT,
            "records": listed.into_iter().map(|a| known(attempt_json(a))).collect::<Vec<_>>() });
        if let Some(next) = next { answer["next"] = next; }
        Ok(answer)
    }

    /// The whole record as the document of `ExperimentStore::export`.
    pub fn export(&self) -> Result<String, &'static str> {
        let _state = lock(&self.state);
        self.existing().and_then(|store| store.map(|store| store.export()).transpose())
            .map_err(|_| "records_unavailable")?.ok_or("records_empty")
    }

    /// Deleting what the running session is writing stops that session first.
    pub fn delete(&self, what: Deletion) -> Answer {
        let mut state = lock(&self.state);
        let own = state.running.as_ref().is_some_and(|running| {
            let current = running.current.as_ref();
            match what {
                Deletion::Everything => true,
                Deletion::Session(session) => current.is_some_and(|c| c.session == session),
                Deletion::Attempt { session, number } => running.unfinished() == Some((session, number)),
            }
        });
        if own {
            state = self.stopped(state);
            if state.running.is_some() { return Err("session_running"); }
        }
        let removed = self.existing()
            .and_then(|store| store.map_or(Ok(0), |mut store| store.delete(what)))
            .map_err(|_| "records_unavailable")?;
        state.review = None;
        if what == Deletion::Everything { state.last = None; }
        Ok(json!({ "schema": DELETION_FORMAT, "removed": removed }))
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
    use crate::research_choices::tests::Dir;
    use autoference_core::workload::session::{plan_next, Attempt, End, NothingToRun, Outcome};
    use autoference_core::supervision::StopReason;
    use rusqlite::Connection;
    use std::sync::mpsc;

    const CPU: &str = "cpu-integer";

    fn service(dir: &Dir) -> Arc<ResearchService> {
        Arc::new(ResearchService { available: true,
            ..ResearchService::new(dir.0.join("choices.sqlite3"), dir.0.join("records.sqlite3")) })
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
        let mut recording = store.recording();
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

    fn finished(_: Session) -> Result<SessionReport, StoreError> {
        Ok(SessionReport { attempts: vec![], end: End::Planner(NothingToRun::Finished) })
    }

    /// A session of one test that lasts until it is stopped. Bounded, so that a
    /// stop that never comes is a failure instead of a hang.
    fn until_stopped(session: Session) -> Result<SessionReport, StoreError> {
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
        choices::save(&service.choices, &stored).unwrap();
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
        assert_eq!(wait(&service)["last"], json!({ "end": "finished", "tests": 0, "saved": true }));
    }

    #[test]
    fn a_session_gets_what_is_left_of_the_day_and_nothing_starts_without_it() {
        let dir = Dir::new();
        let service = service(&dir);
        // The last one never ended and counts for the longest it could have taken.
        record(&service, &[Some(50_000), Some(6_000), None]);
        assert_eq!(service.state()["today"]["used_ms"], 59_000);
        assert_eq!(service.state()["records"]["interrupted"], 1);
        let granted = |minutes| {
            let (send, received) = mpsc::channel();
            service.allow_tests(tests(&[CPU], minutes)).unwrap();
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
        record(&service, &[Some(1000)]);
        service.allow_tests(tests(&[CPU], 1)).unwrap();
        assert_eq!(service.start_with(until_stopped), Err("no_time_left"));
    }

    #[test]
    fn a_choice_that_no_longer_covers_the_session_stops_it() {
        let change = |used: &[Option<u64>], change: &dyn Fn(&ResearchService) -> bool| {
            let dir = Dir::new();
            let service = service(&dir);
            record(&service, used);
            service.allow_tests(tests(&[CPU, "office-layout"], 5)).unwrap();
            start_until_stopped(&service);
            let running = change(&service);
            if running {
                assert_eq!(service.state()["session"]["stopping"], false);
                service.stop();
            }
            assert_eq!(wait(&service)["last"]["end"], "person");
        };
        let new = |kinds: &[&str], minutes, ceiling, free| Tests::new(kinds.iter().copied(), minutes, ceiling, free);
        let both = [CPU, "office-layout"];
        change(&[], &|s| { s.refuse_tests().unwrap(); false });
        change(&[], &|s| { s.allow_tests(new(&[CPU], 5, 1 << 30, 9 << 30)).unwrap(); false });
        change(&[], &|s| { s.allow_tests(new(&both, 5, (1 << 30) - 1, 9 << 30)).unwrap(); false });
        change(&[], &|s| { s.allow_tests(new(&both, 5, 1 << 30, (9 << 30) + 1)).unwrap(); false });
        change(&[Some(60_000)], &|s| { s.allow_tests(new(&both, 1, 1 << 30, 9 << 30)).unwrap(); false });
        // Something is left after the change, and the session ends when that is used.
        change(&[Some(59_500)], &|s| { s.allow_tests(new(&both, 1, 1 << 30, 9 << 30)).unwrap(); false });
        change(&[], &|s| { s.allow_tests(new(&["cache-access", both[0], both[1]], 9, 2 << 30, 8 << 30)).unwrap(); true });
        // A choice that cannot be stored still stops the session.
        change(&[], &|s| {
            std::fs::write(&s.choices, b"damaged").unwrap();
            assert_eq!(s.refuse_tests(), Err("choices_unavailable"));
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
        assert!(!ready.records.exists());

        std::fs::write(&ready.records, b"damaged").unwrap();
        assert_eq!(ready.start_with(until_stopped), Err("records_unavailable"));
        let state = ready.state();
        assert_eq!(state["records"], json!({ "state": "unavailable" }));
        assert_eq!(state["today"], json!({ "allowed_ms": 420_000 }));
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
        assert_eq!(wait(&service)["last"], json!({ "end": "failed", "tests": 0, "saved": false }));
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
        assert_eq!(service.state()["records"]["interrupted"], 1);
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
        service.delete(Deletion::Attempt { session: 1, number: 2 }).unwrap();
        assert_eq!(service.state()["records"]["state"], "ready");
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
        let last = service.records(Some((1, 2)), 2).unwrap();
        assert_eq!((&last["records"][0]["used_ms"], last.get("next")), (&json!(1), None));
        for limit in [0, MAX_LISTED + 1] {
            assert_eq!(service.records(None, limit), Err("choice_invalid"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_real_session_is_recorded_whatever_this_computer_allows() {
        let dir = Dir::new();
        let service = Arc::new(ResearchService::new(dir.0.join("c"), dir.0.join("r")));
        service.allow_tests(tests(&[CPU], 1)).unwrap();
        service.start().unwrap();
        let state = wait(&service);
        assert_eq!(state["last"]["saved"], true, "{state}");
        let counted: u64 = ["complete", "unmeasured", "failed", "stopped"].iter()
            .map(|key| state["records"][key].as_u64().unwrap()).sum();
        assert_eq!((state["last"]["tests"].as_u64(), &state["records"]["interrupted"]), (Some(counted), &json!(0)));
    }

    #[test]
    fn the_end_of_the_application_stops_the_session_and_waits_for_it() {
        let dir = Dir::new();
        let service = service(&dir);
        service.shut_down();
        service.allow_tests(tests(&[CPU], 7)).unwrap();
        service.start_with(until_stopped).unwrap();
        service.shut_down();
        assert_eq!(lock(&service.state).last.as_ref().map(|last| last.end), Some("person"));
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
        assert!(state["today"]["used_ms"].as_u64().unwrap() >= 6000);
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
}
