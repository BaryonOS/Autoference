//! The supervised run on Windows (ADR-007/008/009). The application starts its
//! own executable in the supervisor role and writes one request line with the
//! places of the model, the runtime copy and the private folder; paths cross
//! stdin only. The supervisor checks all of them itself, holds the runtime in
//! an owned job and ends with one answer.
//!
//! There is no journal and no recovery: the job ends everything in it when the
//! supervisor ends, for whatever reason. A computer that gives no processor
//! temperature gets the limits of `run_limits`, which are looked at in a thread
//! of their own that needs nothing from the measurement.
use super::{drive, emit, memory_ceiling, prepare, read_request, runtime_code, watch_stdin, Host, Prepared, ReferenceInputs};
use crate::reference_compare::named;
use crate::reference_serve::{serve, Check, CpuUpdate, ServeError};
use crate::run_limits::{self, Reading, Turn};
use crate::runtime_trust::{RuntimeTrustStore, MAX_RUNTIME_BYTES, STORE_FILE};
use autoference_core::{
    hardware::{cpu_reserve, resources::{ByteCapacity, Timed}},
    local_model::AuthorizedLocalSelection,
    runtime::{import::ImportedRuntime, loopback::ApiKey, owned_session::CompletionError, trust::{private_folder_at, RuntimeClosure}, ObservedRuntime, RuntimePin},
    supervision::{
        launch_windows::{draw_port, hold as hold_runtime, stop_token},
        linux_limits::CpuReferenceSafety,
        owned_listener::prove_owned_listener,
        GuardBudget, LAUNCHER_CEILING, SUPERVISOR_ROLE,
    },
};
use autoference_windows_fs::{job::{JobLimits, OwnedJob}, program, readings::{self, Memory, Processors}};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Locked by the one supervisor that may run.
pub const LOCK_FILE: &str = "supervisor-v1.lock";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_SHARE_READ: u32 = 1;

/// What the application holds open. The supervisor gets the paths of these and
/// opens and checks them itself.
pub struct Handover<'a> {
    pub model: &'a File,
    pub runtime: &'a ImportedRuntime,
}

/// Where the supervisor reads the computer. Only the test fixture replaces it.
pub struct Computer {
    /// Autoference's private folder with the trust store, the record of the time
    /// used and the lock. The supervisor asks Windows for it and not the
    /// application, so no other folder can start with fresh minutes.
    pub folder: fn() -> Option<PathBuf>,
    pub on_mains: fn() -> Option<bool>,
    pub memory: fn() -> Option<Memory>,
    pub processors: fn() -> Option<Processors>,
}

impl Computer {
    pub const THIS: Self = Self { folder: || program::local_data().ok().map(|data| crate::runtime_trust::runtime_root(&data)), on_mains: readings::on_mains, memory: readings::memory, processors: readings::processors };

    pub(crate) fn reserve(processors: &Processors) -> Option<cpu_reserve::CpuReserve> {
        cpu_reserve::from_masks(processors.allowed, &processors.cores, &processors.caches)
    }

    fn ram(&self) -> Option<Timed<ByteCapacity>> {
        let observed_at = Instant::now();
        let Memory { total, available } = (self.memory)()?;
        Some(Timed { observed_at, value: ByteCapacity { total_bytes: total, available_bytes: available } })
    }

    /// Whether the cache, and the peak, would leave less than the reserve that
    /// the policy keeps free, both from one reading.
    pub fn shortfalls(&self, cache: u64, peak: Option<u64>) -> (Option<bool>, Option<bool>) {
        let (Some(ram), Ok(policy)) = (self.ram(), CpuReferenceSafety::new(0, Duration::from_secs(2))) else { return (None, None) };
        let now = Instant::now();
        (policy.cache_shortfall(&ram, cache, now), peak.and_then(|peak| policy.peak_shortfall(&ram, peak, now)))
    }

    fn reading(&self) -> Reading {
        Reading { on_mains: (self.on_mains)(), memory_left: self.shortfalls(1, None).0.map(|short| !short) }
    }
}

/// Application side: run one supervised measurement and wait for it. `Ok` is
/// the measurement; `Err` is one of `REASONS`.
pub fn run_comparison_step(
    program: &Path, handover: Handover, inputs: &ReferenceInputs, cancel: &AtomicBool, progress: impl FnMut(u32, u32),
) -> Result<Value, &'static str> {
    run_request(program, handover, inputs.to_json(), cancel, progress)
}

pub(super) fn run_request(program: &Path, handover: Handover, mut request: Value,
    cancel: &AtomicBool, mut progress: impl FnMut(u32, u32),
) -> Result<Value, &'static str> {
    if !program.is_absolute() { return Err("reference_supervisor_failed"); }
    // Before the supervisor can answer that it still rests.
    if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    let place = |file: &File| program::path_of(file).ok().and_then(|path| path.to_str().map(str::to_owned)).ok_or("reference_handover");
    let name = program::path_of(&handover.runtime.executable).ok()
        .and_then(|path| path.file_name()?.to_str().map(str::to_owned)).ok_or("reference_handover")?;
    request["places"] = json!({"model": place(handover.model)?, "runtime": place(&handover.runtime.directory)?,
        "program": name});
    let windows = program::windows_folder().map_err(|_| "reference_supervisor_failed")?;
    let mut child = Command::new(program).arg(SUPERVISOR_ROLE).env_clear().env("SystemRoot", &windows).current_dir(&windows)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW)
        .spawn().map_err(|_| "reference_supervisor_failed")?;
    let (outcome, _) = drive(&mut child, &request, cancel, &mut progress);
    outcome.unwrap_or(Err("reference_supervisor_failed"))
}

/// The supervisor role of the test fixture, on a computer it describes itself.
pub fn run_supervisor_on(computer: &Computer) -> i32 {
    let line = match supervise_on(computer, &Arc::default()) {
        Ok(result) => json!({"result": result}),
        Err(reason) => json!({"refused": reason}),
    };
    i32::from(emit(&line).is_err())
}

pub(super) fn supervise(args: &[OsString], cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    if !args.is_empty() { return Err("reference_handover"); }
    supervise_on(&Computer::THIS, cancel)
}

struct Places { selected: Option<super::ReferenceSelection>, model: PathBuf, runtime: PathBuf, program: String }

fn places(request: &Value) -> Option<Places> {
    let text = |name: &str| request["places"][name].as_str();
    let path = |name: &str| text(name).map(PathBuf::from).filter(|path| path.is_absolute());
    Some(Places { selected: None, model: path("model")?, runtime: path("runtime")?, program: text("program")?.to_owned() })
}

fn supervise_on(computer: &Computer, cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    let started = Instant::now();
    program::keep_own_streams().map_err(|_| "reference_supervisor_failed")?;
    let (inputs, request) = read_request()?;
    let mut places = places(&request).ok_or("reference_handover")?;
    places.selected = super::ReferenceSelection::read(&request)?;
    if inputs.card { return Err("reference_card_unusable"); }
    watch_stdin(cancel.clone());
    let (_held, state) = private_folder_at(&(computer.folder)().ok_or("reference_journal_unavailable")?).map_err(runtime_code)?;
    let _alone = lock(&state)?;
    // Refused here, a run costs no rest.
    run_limits::allowed(computer.reading())?;
    let turn = Turn::begin(&state, readings::uptime())?;
    let deadline = started + inputs.deadline.min(run_limits::RUN);
    let outcome = watched(|| computer.reading(), deadline, cancel,
        |halt, job| measure(computer, &places, &state, &inputs, deadline, halt, job));
    // Something may still run after a failed teardown, so that counts in full.
    if outcome != Err("reference_teardown_failed") { turn.end(readings::uptime()); }
    match outcome {
        // The person chose more time, so that is not what ran out.
        Err("reference_deadline") if inputs.deadline > run_limits::RUN => Err(run_limits::RUN_ENDED),
        outcome => outcome,
    }
}

fn lock(state: &Path) -> Result<File, &'static str> {
    let file = OpenOptions::new().write(true).create(true).truncate(false).open(state.join(LOCK_FILE))
        .map_err(|_| "reference_journal_unavailable")?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err("reference_busy"),
        Err(_) => Err("reference_journal_unavailable"),
    }
}

/// The measurement beside its watch. When this returns, the job is closed.
fn watched(
    read: impl Fn() -> Reading + Send, deadline: Instant, cancel: &AtomicBool,
    measure: impl FnOnce(&AtomicBool, &OnceLock<OwnedJob>) -> Result<Value, &'static str>,
) -> Result<Value, &'static str> {
    let (halt, done, job) = (AtomicBool::new(false), AtomicBool::new(false), OnceLock::new());
    let (halt, done, job) = (&halt, &done, &job);
    std::thread::scope(|threads| {
        let stop = move || {
            halt.store(true, Ordering::Release);
            if let Some(job) = job.get() { let _ = OwnedJob::stop(job); }
        };
        let watch = threads.spawn(move || {
            let look = || run_limits::watch(deadline, cancel, done, Instant::now, read, stop);
            // A watch that fails is a broken limit too.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(look)).unwrap_or_else(|_| {
                while !done.load(Ordering::Acquire) { stop(); std::thread::sleep(run_limits::LOOK); }
                Some("reference_monitor_refused")
            })
        });
        let outcome = {
            let _done = super::Done(done);
            measure(halt, job)
        };
        // Why it was stopped, not what the measurement made of that.
        match watch.join() {
            // The measurement can notice the deadline before the watch does.
            Ok(None) => outcome.map_err(|reason| named(reason, deadline)),
            Ok(Some(_)) if outcome == Err("reference_teardown_failed") => outcome,
            Ok(Some(broken)) => Err(broken),
            Err(_) => Err("reference_monitor_refused"),
        }
    })
}

fn measure(
    computer: &Computer, places: &Places, state: &Path, inputs: &ReferenceInputs, deadline: Instant, halt: &AtomicBool, job: &OnceLock<OwnedJob>,
) -> Result<Value, &'static str> {
    // ADR-009: the supervisor decides trust itself, from the store.
    let (directory, folder) = private_folder_at(&places.runtime).map_err(runtime_code)?;
    let closure = RuntimeClosure::inspect_copy(directory, folder, &places.program, MAX_RUNTIME_BYTES, deadline, halt).map_err(runtime_code)?;
    let runtime_identity = closure.identity().to_owned();
    if places.selected.as_ref().is_some_and(|s| s.runtime_identity != runtime_identity) {
        return Err("reference_changed");
    }
    let store = RuntimeTrustStore::open_at(&state.join(STORE_FILE)).map_err(|_| "reference_trust_unavailable")?;
    let trusted = closure.trust(&store).map_err(runtime_code)?;
    drop(store);
    let pin = RuntimePin::reviewed_reference().map_err(runtime_code)?;
    let runtime = ObservedRuntime::inspect(trusted, pin, deadline, halt).map_err(runtime_code)?;
    let selection = || {
        let file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&places.model).map_err(|_| "reference_model_invalid")?;
        let bytes = file.metadata().map_err(|_| "reference_model_invalid")?.len();
        AuthorizedLocalSelection::from_open_files(true, vec![file], bytes).map_err(|_| "reference_model_invalid")
    };
    let processors = (computer.processors)().ok_or("reference_cpu_reserve_unavailable")?;
    let host = Host {
        ram: &|| computer.ram(), card: &|_| Ok(None),
        cpus: &|| Computer::reserve(&processors),
    };
    let Prepared { plan, estimate, policy: _, cpus, threads, settings, workload, planned_units } =
        prepare(runtime, runtime_identity, selection, inputs, host, deadline, halt)?;

    // Reads the whole model and derives the memory again.
    let (observed, needed, mut hold) = plan.observe_and_hold(deadline, halt).map_err(runtime_code)?;
    if places.selected.as_ref().is_some_and(|s| s.model_sha256 != observed.model.identity.model_sha256) {
        return Err("reference_changed");
    }
    if needed.is_none_or(|needed| needed > estimate.required_host_bytes) { return Err("reference_estimate_unavailable"); }
    let limits = job_limits(estimate.required_host_bytes, cpus.all.len(), &processors).ok_or("reference_budget_invalid")?;
    let owned = OwnedJob::create(limits).map_err(|_| "reference_launch_failed")?;
    if !owned.settings().is_ok_and(|settings| settings.limits == limits) { return Err("reference_monitor_refused"); }
    let job = job.get_or_init(|| owned);

    let millis = u64::try_from(inputs.deadline.as_millis()).map_err(|_| "reference_request_invalid")?;
    let guard = GuardBudget::new(millis, stop_token().map_err(|_| "reference_entropy")?, LAUNCHER_CEILING)
        .map_err(|_| "reference_request_invalid")?.begin(Instant::now()).map_err(|_| "reference_request_invalid")?;
    let key = ApiKey::generate().map_err(|_| "reference_entropy")?;
    let port = draw_port().map_err(|_| "reference_entropy")?;
    let args = hold.launch_args(port).map_err(runtime_code)?;
    let held = hold_runtime(job, &hold.program().map_err(runtime_code)?, &key, &args).map_err(|_| "reference_launch_failed")?;
    if !job.owns(held.child()).is_ok_and(|inside| inside) { return Err("reference_monitor_refused"); }
    if halt.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    let mut child = held.release().map_err(|_| "reference_launch_failed")?;

    let mut last = None;
    let update = |update| {
        if halt.load(Ordering::Acquire) { return Err(()); }
        if let CpuUpdate::Progress(units) = update {
            if last.replace(units) != Some(units) { let _ = emit(&json!({"progress": [units, planned_units]})); }
        }
        Ok(())
    };
    let pid = child.id();
    let measured = serve(port, &key, || program::running(&child), |port| prove_owned_listener(pid, port), planned_units, update,
        |check| {
            if matches!(check, Check::Admitted) { hold.recheck(deadline, halt)?; }
            hold.mapped(&child)
        }, &guard, workload, || (Instant::now(), None), deadline, halt);
    // Only wait for a job that was stopped; any other ends with this program.
    if job.stop().is_err() || child.wait().is_err() { return Err("reference_teardown_failed"); }
    let manifest = measured.map_err(|error| match error {
        ServeError::Ready(_) => "reference_runtime_not_ready",
        ServeError::Closure(error) => runtime_code(error),
        ServeError::Prompt | ServeError::Completion(CompletionError::Tokens) => "reference_prompt_unavailable",
        ServeError::Completion(_) | ServeError::Repetition(_) => "reference_measurement_failed",
    })?;
    Ok(json!({"context": inputs.context, "threads": [threads.generation, threads.prompt],
        "standard_threads": [cpus.physical, cpus.all.len()], "settings": settings, "card": false,
        "placement": "rate", "runtime_identity": observed.runtime_identity, "model_sha256": observed.model.identity.model_sha256,
        "measurement": manifest}))
}

/// One program, the memory of the estimate, and the processor time of as many
/// processors as the measurement may use. Which processors those are is left
/// to Windows, so this keeps less apart than a cpuset.
fn job_limits(required_host_bytes: u64, usable: usize, processors: &Processors) -> Option<JobLimits> {
    // Windows keeps whole pages, and what it keeps is compared with this.
    let bytes = memory_ceiling(required_host_bytes)?.checked_next_multiple_of(4096)?;
    let all = processors.cores.iter().map(|core| core.count_ones()).sum::<u32>();
    let cpu_rate = u32::try_from(usable).ok()?.checked_mul(10_000)?.checked_div(all)?;
    Some(JobLimits { job_commit_bytes: bytes, process_commit_bytes: bytes, active_processes: 1, cpu_rate })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: Reading = Reading { on_mains: Some(true), memory_left: Some(true) };

    /// The measurement here looks at nothing, so only the watch can end the program.
    fn deaf(read: impl Fn() -> Reading + Send, limit: Duration, cancel: bool) -> (Result<Value, &'static str>, Duration) {
        let start = Instant::now();
        let outcome = watched(read, start + limit, &AtomicBool::new(cancel), |_, job| {
            let limits = JobLimits { job_commit_bytes: 256 << 20, process_commit_bytes: 256 << 20, active_processes: 1, cpu_rate: 9_000 };
            let job = job.get_or_init(|| OwnedJob::create(limits).unwrap());
            let ping = program::windows_folder().unwrap().join(r"System32\ping.exe");
            let mut child = job.launch(Command::new(ping).args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null())).unwrap().release().unwrap();
            child.wait().unwrap();
            Ok(Value::Null)
        });
        (outcome, start.elapsed())
    }

    #[test]
    fn the_watch_ends_the_program_without_help_from_the_measurement() {
        for (read, limit, cancel, reason) in [
            (GOOD, 2, false, "reference_deadline"), (GOOD, 60, true, "reference_cancelled"),
            (Reading { on_mains: None, ..GOOD }, 60, false, run_limits::NOT_ON_MAINS),
            (Reading { memory_left: Some(false), ..GOOD }, 60, false, "reference_memory_insufficient"),
        ] {
            let (outcome, took) = deaf(move || read, Duration::from_secs(limit), cancel);
            assert_eq!(outcome, Err(reason));
            assert!(took < Duration::from_secs(10), "{reason}: {took:?}");
        }
    }

    #[test]
    fn a_watch_that_fails_ends_the_program_too() {
        let (outcome, took) = deaf(|| panic!("no reading"), Duration::from_secs(60), false);
        assert_eq!(outcome, Err("reference_monitor_refused"));
        assert!(took < Duration::from_secs(10), "{took:?}");
    }

    #[test]
    fn time_running_out_first_in_the_measurement_and_a_failed_teardown_keep_their_names() {
        let ended = |reason| watched(|| GOOD, Instant::now(), &AtomicBool::new(false), move |_, _| Err(reason));
        assert_eq!(ended("reference_model_invalid"), Err("reference_deadline"));
        assert_eq!(ended("reference_teardown_failed"), Err("reference_teardown_failed"));
    }
}
