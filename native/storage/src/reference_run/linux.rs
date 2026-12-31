//! One supervised CPU reference measurement in a role of the application's
//! own executable, inside a transient delegated user scope (ADR-007/008/009).
//!
//! The application (`run_supervised`) starts `systemd-run --user --scope -p
//! Delegate=yes -- <own exe> SUPERVISOR_ROLE <parent pid> <descriptors>`.
//! argv carries descriptor numbers only, never a path: the supervisor
//! (`run_supervisor`) opens each one once as `/proc/<parent>/fd/N`, the same
//! magic-link channel ADR-008 uses for the model. A second open of the same
//! open file gives the supervisor its own file offset.
//!
//! The supervisor:
//! - proves its scope (`user_scope::acquire`);
//! - re-inspects the runtime closure and asks the trust store itself;
//! - derives the job's inputs itself: the allocation estimate from the model
//!   geometry (H03.2 groundwork), the CPU reserve from local topology, the
//!   prompt from the runtime's own tokenizer;
//! - runs exactly one `run_linux_cpu_reference` (the O03.1 repeated prefix);
//! - prints JSON lines on stdout: progress, then one result.
//!
//! The result holds no key, path, user name or host name. Stdin carries the
//! request line. Its end, or any later byte, cancels the run, so the run is
//! also cancelled when the application dies. The supervisor is never
//! signalled, because signalling would skip teardown.
use autoference_core::{
    hardware::resources::{linux_memory, CapacityComparison},
    hardware::{cpu_reserve::{self, CpuReserve}, graphics_card::GraphicsCard},
    inference_measurement::GuardedStreamError,
    local_model::CpuMemoryEstimate,
    runtime::{
        import::ImportedRuntime, loopback::ReadyError, owned_session::{CompletionError, Ownership}, trust::RuntimeClosure,
        ObservedRuntime, RuntimePin,
    },
    supervision::{
        linux_limits::{
            SafetyRefusal,
            host_resources::{DiskBudget, HostField, HostResourceError},
            scope::prepare::{CpuPlanWatchError, CpuWatchError},
            CgroupBudget, Placement,
        },
        user_scope::{self, scope_command, SYSTEMD_RUN},
        GuardBudget, StopToken, LAUNCHER_CEILING, SUPERVISOR_ROLE,
    },
    task_controller::{JobKind, TaskController},
    ResourceAdmission,
};
use crate::runtime_journal::{CleanupObservation, CpuMonitorError, CpuRunError, JobStart, RecoveryStatus, RuntimeJournal};
use crate::runtime_trust::{RuntimeTrustStore, MAX_RUNTIME_BYTES, STORE_FILE};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(test)]
use super::drive;
use super::{drive_until, emit, memory_ceiling, prepare, read_request, runtime_code, watch_stdin, Host, Prepared, ReferenceInputs, PROGRESS_POLL};

/// The run journal, beside the trust store in the folder handed over.
pub const JOURNAL_FILE: &str = "runtime-journal-v1.sqlite3";
/// Beside it: the boot and the scope of the last run, to tell later whether it ended.
pub const LAST_RUN_FILE: &str = "last-run-v1";
/// Locked by the one supervisor that may use the journal.
pub const LOCK_FILE: &str = "supervisor-v1.lock";
const CLEANUP: Duration = Duration::from_secs(30);
/// `TasksMax=512` (guard.py:36), the Rust limits contract's own maximum.
const TASKS_MAX: u32 = 512;

/// What the application holds and hands over: the selected single-file
/// model, the trusted imported runtime copy, and the folder of the trust
/// store (the run journal lives there too).
pub struct Handover<'a> {
    pub model: &'a File,
    pub runtime: &'a ImportedRuntime,
    pub state: &'a File,
}

mod cold;
pub use cold::{run_supervised_cold, supervised_cpu_launch};

/// Application side: run one supervised measurement and wait for it.
/// `program` is the application's own absolute executable. `progress`
/// receives (completed, planned) work units. Setting `cancel` closes the
/// supervisor's stdin, and the supervisor then tears the run down.
/// `Ok` is the measurement; `Err` is one of `REASONS`.
pub fn run_comparison_step(
    program: &Path,
    handover: Handover,
    inputs: &ReferenceInputs,
    cancel: &AtomicBool,
    progress: impl FnMut(u32, u32),
) -> Result<Value, &'static str> {
    run_request(program, handover, inputs.to_json(), None, cancel, progress)
}

pub(super) fn run_request(program: &Path, handover: Handover, inputs: Value, deadline: Option<Instant>, cancel: &AtomicBool,
    mut progress: impl FnMut(u32, u32)) -> Result<Value, &'static str> {
    if !Path::new(SYSTEMD_RUN).is_file() {
        return Err("reference_systemd_run_missing");
    }
    if !program.is_absolute() {
        return Err("reference_supervisor_failed");
    }
    let descriptors = [handover.model, &handover.runtime.directory, &handover.runtime.executable, handover.state]
        .map(|file| file.as_raw_fd().to_string());
    let mut command = scope_command(program);
    // systemd-run needs only the user manager's address; nothing else of the
    // session reaches the supervisor, and the launcher clears its own.
    let session = ["XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"];
    command.arg(SUPERVISOR_ROLE).arg(std::process::id().to_string()).args(descriptors)
        .env_clear().envs(session.iter().filter_map(|name| Some((name, std::env::var_os(name)?))))
        .current_dir("/").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "reference_scope_unavailable")?;
    let (outcome, ended_well) = drive_until(&mut child, &inputs, cancel, &mut progress, deadline);
    // No result line: systemd-run itself refused (no user manager, no bus).
    outcome.ok_or(if ended_well { "reference_supervisor_failed" } else { "reference_scope_unavailable" })?
}

// Input is closed. Refuse trailing bytes and writers left open by another
// process. Never wait for an inherited pipe once the supervisor has exited.
pub(super) fn terminal_output(child: &mut std::process::Child,
    output: &mut std::io::BufReader<impl std::io::Read + std::os::fd::AsFd>) -> bool {
    use std::io::{BufRead, ErrorKind};
    use rustix::fs::{fcntl_setfl, OFlags};
    if fcntl_setfl(output.get_ref(), OFlags::NONBLOCK).is_err() { return false; }
    loop {
        let exited = match child.try_wait() {
            Ok(status) => status.is_some(),
            Err(_) => return false,
        };
        match output.fill_buf() {
            Ok(bytes) => return bytes.is_empty(),
            Err(e) if !exited && e.kind() == ErrorKind::WouldBlock => std::thread::sleep(PROGRESS_POLL),
            Err(_) => return false,
        }
    }
}

pub(super) fn supervise(args: &[OsString], cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    // First, while the process is still alone in its scope.
    let scope = user_scope::acquire().map_err(|refusal| refusal.code())?;
    let outcome = supervise_in(&scope, args, cancel);
    finish_scope(outcome, scope.release(), cancel)
}

fn finish_scope(outcome: Result<Value, &'static str>, release: Result<(), user_scope::ScopeRefusal>,
    cancel: &AtomicBool) -> Result<Value, &'static str> {
    // A remaining child cgroup prevents removal of work. Cleanup uncertainty
    // takes precedence over both cancellation and a completed measurement.
    release.map_err(|_| "reference_teardown_failed")?;
    if !matches!(outcome, Err("reference_teardown_failed")) && cancel.load(Ordering::Acquire) {
        // Preserve only the binding after a stopped cold run. The parent
        // still checks EOF and exit status before accepting cleanup.
        if let Ok(reply) = &outcome {
            if let Some(binding) = reply.get("cold_v1") {
                return Ok(json!({"cold_v1":binding,"cancelled":true}));
            }
        }
        return Err("reference_cancelled");
    }
    outcome
}

fn supervise_in(scope: &user_scope::DelegatedScope, args: &[OsString], cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    let parent_id = std::os::unix::process::parent_id;
    let [parent, model, directory, executable, state] = handover(args, parent_id())?;
    let open = |fd: u32| File::open(format!("/proc/{parent}/fd/{fd}")).map_err(|_| "reference_handover");
    let (model, directory, executable, state) = (open(model)?, open(directory)?, open(executable)?, open(state)?);
    // The parent may have died between the check and the opens.
    handover(args, parent_id())?;
    let (mut inputs, request) = read_request()?;
    let cold = request.get("cold_v1").map(|binding| cold::Binding::parse(binding, &inputs)).transpose()?;
    // One run never gets more than the guard allows, however long the whole limit is.
    inputs.deadline = inputs.deadline.min(LAUNCHER_CEILING);
    watch_stdin(cancel.clone());
    let cancel: &AtomicBool = cancel;
    let start = Instant::now();
    if cold.is_some() {
        inputs.deadline = cold::remaining(&request, inputs.deadline)?;
    }
    let deadline = start + inputs.deadline;
    let cleanup = deadline + CLEANUP;
    // The trust store and journal are read only from a folder that passes the walk.
    autoference_core::runtime::trust::check_private_folder(&state).map_err(runtime_code)?;
    let state = PathBuf::from(format!("/proc/self/fd/{}", state.as_raw_fd()));

    // ADR-009: the supervisor decides trust itself, from the store.
    let closure = RuntimeClosure::inspect(directory, &executable, MAX_RUNTIME_BYTES, deadline, cancel).map_err(runtime_code)?;
    let runtime_identity = closure.identity().to_owned();
    let selected = super::ReferenceSelection::read(&request)?;
    if selected.as_ref().is_some_and(|s| s.runtime_identity != runtime_identity) {
        return Err("reference_changed");
    }
    let store = RuntimeTrustStore::open_at(&state.join(STORE_FILE)).map_err(|_| "reference_trust_unavailable")?;
    let trusted = closure.trust(&store).map_err(runtime_code)?;
    drop(store);
    let pin = RuntimePin::reviewed_reference().map_err(runtime_code)?;
    let runtime = ObservedRuntime::inspect(trusted, pin, deadline, cancel).map_err(runtime_code)?;
    let selection = || super::model_selection(&model);
    let host = Host {
        ram: &|| linux_memory::observe(deadline, cancel), cpus: &cpu_reserve::observe,
        card: &|memory| if inputs.card { usable_card(memory).map(Some) } else { Ok(None) },
    };
    let Prepared { plan, mut estimate, policy, cpus, threads, settings, workload, planned_units } =
        prepare(runtime, runtime_identity, selection, &inputs, host, deadline, cancel)?;
    // The existing plan watch compares this against the model it hashes
    // before handing anything to the runtime. No second model read.
    estimate.model_sha256 = selected.map(|s| s.model_sha256);
    let planned_units = if let Some(binding) = &cold {
        binding.check(&cpus, &estimate.config)?
    } else { planned_units };
    let required_host_bytes = estimate.required_host_bytes;
    let work = scope.work().map_err(|refusal| refusal.code())?;
    let limits = cpu_period(&work).and_then(|period| budget(required_host_bytes, &cpus, period))
        .ok_or("reference_budget_invalid")?;
    let disk = DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 0 };
    let guard_start = Instant::now();
    let millis = u64::try_from(deadline.saturating_duration_since(guard_start).as_millis()).map_err(|_| "reference_request_invalid")?;
    let token = || StopToken::from_bytes(random().ok_or("reference_entropy")?).map_err(|_| "reference_entropy");
    let launch = GuardBudget::new(millis, token()?, LAUNCHER_CEILING).map_err(|_| "reference_request_invalid")?;
    let guard = GuardBudget::new(millis, token()?, LAUNCHER_CEILING).map_err(|_| "reference_request_invalid")?
        .begin(guard_start).map_err(|_| "reference_request_invalid")?;
    let scratch = File::open(&state).map_err(|_| "reference_handover")?;
    let program = std::env::current_exe().map_err(|_| "reference_launch_failed")?;
    if cancel.load(Ordering::Acquire) {
        return Err("reference_cancelled");
    }

    // Held until this supervisor ends: a second copy of the application could
    // otherwise clear an intent whose run is just about to start.
    let _alone = lock(&state)?;
    let mut journal = open_journal(&state)?;
    let controller = TaskController::default();
    let attempt = random().ok_or("reference_entropy")?;
    // The user asked for this run (affirmative). The host admission itself is
    // the CPU watch inside the run, against the estimate and the reserves.
    let start = JobStart::New(JobKind::InferenceBenchmark, planned_units);
    // Persist the scope first while the journal is clean and its owner lock
    // held. A crash before intent creation leaves no pending workload.
    note_run(&state, scope.directory()).map_err(|_| "reference_journal_unavailable")?;
    let mut job = journal.begin_job(&controller, start, ResourceAdmission::Admitted, true, attempt)
        .map_err(|_| "reference_job_refused")?;
    if job.prepare_linux_scope(work, true, &limits, deadline, cleanup, cancel).is_err() {
        // Nothing was started. `finish` itself refuses while a scope or worker
        // remains, so a clean end here never hides a leftover; otherwise the
        // dropped job leaves the journal needing recovery.
        let _ = job.remove_empty_linux_scope(cleanup);
        return Err(match job.finish(CleanupObservation::Confirmed) {
            Ok(()) => "reference_job_refused",
            Err(_) => "reference_teardown_failed",
        });
    }
    let done = AtomicBool::new(false);
    let (run, torn) = std::thread::scope(|threads| {
        threads.spawn(|| report_progress(&controller, &done));
        let _done = super::Done(&done);
        let poll = || (Instant::now(), None);
        if let Some(binding) = &cold {
            let cell = binding.cell(&cpus.all);
            let pack = |items: &[autoference_core::research_selection::fidelity::ColdSample], quality: &[Value]| {
                json!({"samples":items.iter().map(|s| s.record()).collect::<Vec<_>>(), "quality":quality})
            };
            if binding.phase == autoference_core::v6_workload::Phase::Final {
                let (run, torn) = job.run_linux_cpu_final(plan, &estimate, policy, &scratch, disk, &program,
                    cell, &launch, &guard, poll, deadline, cleanup, cancel);
                return (run.map(|(o,p,c)| (o,p,pack(&c.samples, &c.quality))), torn);
            }
            let (run, torn) = job.run_linux_cpu_cell(plan, &estimate, policy, &scratch, disk, &program,
                cell, &launch, &guard, binding.phase, poll, deadline, cleanup, cancel);
            return (run.map(|(o,p,s)| (o,p,pack(&s, &[]))), torn);
        }
        job.run_linux_cpu_reference(
            plan, &estimate, policy, &scratch, disk, &program, Stdio::null(), &launch, &guard, workload,
            || (Instant::now(), None), deadline, cleanup, cancel,
        )
    });
    torn.map_err(|_| "reference_teardown_failed")?;
    if cold.is_some() && cancel.load(Ordering::Acquire) && run.as_ref().is_err_and(|error|
        matches!(error, CpuRunError::Closure(autoference_core::runtime::RuntimeError::IDENTITY_CANCELLED))
        || crate::screen_record::session::request_cancelled(*error))
    {
        return Ok(json!({"cold_v1":request["cold_v1"],"cancelled":true}));
    }
    let (observation, placement, manifest) = run.map_err(|error| refused_run(inputs.card, error))?;
    let placement = match placement { Placement::Cpuset => "cpuset", Placement::Affinity => "affinity" };
    if cold.is_some() {
        return Ok(json!({"cold_v1":request["cold_v1"], "placement":placement, "measurement":manifest}));
    }
    Ok(json!({"context": inputs.context, "threads": [threads.generation, threads.prompt],
        "standard_threads": [cpus.physical, cpus.all.len()], "settings": settings, "card": inputs.card, "placement": placement,
        "runtime_identity": observation.runtime_identity, "model_sha256": observation.model.identity.model_sha256,
        "measurement": manifest}))
}

/// The card, when this user can reach it and the whole model fits in the part
/// that is free now.
fn usable_card(memory: &CpuMemoryEstimate) -> Result<GraphicsCard, &'static str> {
    let needed = memory.card_bytes.ok_or("reference_estimate_unavailable")?;
    GraphicsCard::find().and_then(|card| card.for_run(needed)).ok_or("reference_card_unusable")
}

/// The parent pid and four descriptor numbers; the pid must be our parent's,
/// so only the process that started us can name descriptors to open.
fn handover(args: &[OsString], actual_parent: u32) -> Result<[u32; 5], &'static str> {
    let numbers: Option<Vec<u32>> = args.iter().map(|arg| arg.to_str()?.parse().ok()).collect();
    let numbers: [u32; 5] = numbers.and_then(|n| n.try_into().ok()).ok_or("reference_handover")?;
    if numbers[0] != actual_parent {
        return Err("reference_parent_mismatch");
    }
    Ok(numbers)
}

fn report_progress(controller: &TaskController, done: &AtomicBool) {
    let mut last = None;
    while !done.load(Ordering::Acquire) {
        if let Some(active) = controller.snapshot().ok().and_then(|snapshot| snapshot.active) {
            let now = (active.completed_units, active.planned_units);
            if last != Some(now) && emit(&json!({"progress": [now.0, now.1]})).is_ok() {
                last = Some(now);
            }
        }
        std::thread::sleep(PROGRESS_POLL);
    }
}

/// The memory ceiling (`memory_ceiling`), rounded up to the page size, because the kernel page-rounds `memory.max` and the
/// readback is compared exactly. The CPU quota is 100 % per job CPU
/// (adapter.py:162, `CPUQuota=` in guard.py:36) of `period`.
fn budget(required_host_bytes: u64, cpus: &CpuReserve, period: u64) -> Option<CgroupBudget> {
    let page = u64::try_from(rustix::param::page_size()).ok()?;
    let memory = memory_ceiling(required_host_bytes)?.checked_next_multiple_of(page)?;
    let quota = period.checked_mul(u64::try_from(cpus.all.len()).ok()?)?;
    CgroupBudget::new(memory, quota, period, TASKS_MAX, &cpus.all, &cpus.reserved).ok()
}

/// Python sets only `CPUQuota=` (guard.py:36), so its period is a default.
/// The period comes from the fresh `work` cgroup's own `cpu.max`, as the
/// kernel reports it, instead of a constant.
fn cpu_period(work: &File) -> Option<u64> {
    let mut text = String::new();
    File::open(format!("/proc/self/fd/{}/cpu.max", work.as_raw_fd())).ok()?.take(64).read_to_string(&mut text).ok()?;
    period_of(&text)
}

/// `cpu.max` is `<quota|max> <period>`.
fn period_of(text: &str) -> Option<u64> {
    let mut words = text.split_ascii_whitespace();
    let (_quota, period) = (words.next()?, words.next()?.parse().ok()?);
    (words.next().is_none() && period > 0).then_some(period)
}

fn random() -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    let filled = rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::empty()).ok()?;
    (filled == bytes.len() && bytes != [0; 32]).then_some(bytes)
}

fn lock(state: &Path) -> Result<File, &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600)
        .open(state.join(LOCK_FILE)).map_err(|_| "reference_journal_unavailable")?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err("reference_busy"),
        Err(_) => Err("reference_journal_unavailable"),
    }
}

fn boot() -> std::io::Result<String> {
    Ok(std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?.trim().to_owned())
}

fn note_run(state: &Path, scope: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let staged = state.join(format!("{LAST_RUN_FILE}.new"));
    let _ = std::fs::remove_file(&staged);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&staged)?;
    write!(file, "{}\n{}", boot()?, scope.display())?;
    file.sync_all()?;
    std::fs::rename(&staged, state.join(LAST_RUN_FILE))?;
    File::open(state)?.sync_all()
}

fn last_run(state: &Path) -> std::io::Result<String> {
    use std::os::unix::fs::OpenOptionsExt;
    use rustix::fs::OFlags;
    let file = std::fs::OpenOptions::new().read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(state.join(LAST_RUN_FILE))?;
    if !file.metadata()?.is_file() { return Err(std::io::ErrorKind::InvalidData.into()); }
    let mut text = String::new();
    file.take(8193).read_to_string(&mut text)?;
    if text.len() > 8192 { return Err(std::io::ErrorKind::InvalidData.into()); }
    Ok(text)
}

/// Whether everything the noted run started is certainly gone: the computer
/// restarted since, or its scope no longer exists. A scope holds every process
/// started in it, and systemd removes it only when it is empty. Nothing is
/// guessed or stopped: a scope that is still there means it did not end.
fn run_ended(noted: std::io::Result<String>, boot: &str) -> bool {
    match noted {
        Ok(text) => text.split_once('\n').is_some_and(|(then, scope)| {
            let valid_boot = |id: &str| id.len() == 36 && id.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
            });
            valid_boot(then) && valid_boot(boot) && Path::new(scope).is_absolute()
                && !scope.bytes().any(|b| b.is_ascii_control())
                && scope.ends_with(".scope")
                && (then != boot || user_scope::recorded_scope_gone(Path::new(scope)))
        }),
        Err(_) => false,
    }
}

/// Keep the supervisor excluded through the ledger commit. A session with
/// no durable attempt could never have entered the launch callback.
pub(crate) fn recovery_lock(state: &Path, held: &File, attempted: bool) -> Result<File, &'static str> {
    let pinned = PathBuf::from(format!("/proc/self/fd/{}", held.as_raw_fd()));
    let owner = lock(&pinned)?;
    if !attempted { return Ok(owner); }
    let path = state.join(JOURNAL_FILE);
    let unavailable = "reference_journal_unavailable";
    if !crate::checked_database(&path).map_err(|_| unavailable)? { return Err(unavailable); }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let db = Connection::open_with_flags(path, flags).map_err(|_| unavailable)?;
    crate::verify_held_database(&db, held, JOURNAL_FILE).map_err(|_| unavailable)?;
    let mut journal = RuntimeJournal::open_existing(db).map_err(|_| unavailable)?;
    if matches!(journal.status().map_err(|_| unavailable)?, RecoveryStatus::RecoveryRequired { .. })
        && !run_ended(last_run(&pinned), &boot().map_err(|_| unavailable)?)
    {
        return Err("reference_recovery_required");
    }
    // Only the supervisor reconciles its own pending intent on fresh admission.
    Ok(owner)
}

/// A new private journal on first use; an existing one when it is clean, or
/// when the interrupted run it holds has certainly ended.
fn open_journal(state: &Path) -> Result<RuntimeJournal, &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = state.join(JOURNAL_FILE);
    fn unavailable<E>(_: E) -> &'static str {
        "reference_journal_unavailable"
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
        Ok(file) => {
            file.sync_all().map_err(unavailable)?;
            File::open(state).and_then(|folder| folder.sync_all()).map_err(unavailable)?;
            RuntimeJournal::initialize_new(Connection::open(&path).map_err(unavailable)?, true).map_err(unavailable)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            // Ended between creating the file and the first commit: still a first use.
            if std::fs::symlink_metadata(&path).is_ok_and(|file| file.is_file() && file.len() == 0) {
                return RuntimeJournal::initialize_new(Connection::open(&path).map_err(unavailable)?, true).map_err(unavailable);
            }
            let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let mut journal = RuntimeJournal::open_existing(Connection::open_with_flags(&path, flags).map_err(unavailable)?)
                .map_err(unavailable)?;
            match journal.status().map_err(unavailable)? {
                RecoveryStatus::Clean { .. } => Ok(journal),
                RecoveryStatus::RecoveryRequired { .. } => {
                    if !run_ended(last_run(state), &boot().map_err(unavailable)?) {
                        return Err("reference_recovery_required");
                    }
                    if let Some(ticket) = journal.pending_for_recovery(true).map_err(unavailable)? {
                        journal.confirm_cleanup(&ticket, CleanupObservation::Confirmed).map_err(unavailable)?;
                    }
                    Ok(journal)
                }
            }
        }
        Err(_) => Err("reference_journal_unavailable"),
    }
}

/// The host reading that refused, at whichever step the monitor reported it.
fn host_refusal(error: &CpuRunError) -> Option<&HostResourceError> {
    let monitor = match error {
        CpuRunError::Monitor(monitor)
        | CpuRunError::Ready(ReadyError::Owned(Ownership::Monitor(monitor)))
        | CpuRunError::Completion(CompletionError::Ownership(Ownership::Monitor(monitor))
            | CompletionError::Stream(GuardedStreamError::Caller(monitor))) => monitor,
        _ => return None,
    };
    match monitor {
        CpuMonitorError::Refused(CpuPlanWatchError::Watch(CpuWatchError::Host(host)))
        | CpuMonitorError::RefusedReport(CpuPlanWatchError::Watch(CpuWatchError::Host(host)), _) => Some(host),
        _ => None,
    }
}

/// A run on the card also uses host memory, so a shortage there leaves the card out
/// of a comparison and does not repeat it.
fn refused_run(card: bool, error: CpuRunError) -> &'static str {
    match host_refusal(&error) {
        Some(HostResourceError::Safety(SafetyRefusal::RamReserve)) if card => "reference_memory_insufficient",
        _ => run_code(error),
    }
}

fn run_code(error: CpuRunError) -> &'static str {
    // What the person can act on gets its own message, before the general ones.
    match host_refusal(&error) {
        Some(HostResourceError::Capacity(HostField::Memory, CapacityComparison::Insufficient)) => return "reference_memory_insufficient",
        // Room was checked before the start, so below the reserve means that other programs took it.
        Some(HostResourceError::Safety(SafetyRefusal::RamReserve | SafetyRefusal::SwapActivity | SafetyRefusal::MemoryPressure
            | SafetyRefusal::IoPressure)) => return "reference_computer_busy",
        Some(HostResourceError::Safety(SafetyRefusal::CpuTemperature)) => return "reference_too_warm",
        Some(HostResourceError::Missing(HostField::Thermal | HostField::Pressure | HostField::Swap | HostField::Memory)
            | HostResourceError::Safety(SafetyRefusal::MissingRam
            | SafetyRefusal::MissingCpuTemperature | SafetyRefusal::MissingPressure | SafetyRefusal::MissingSwap)) =>
            return "reference_sensor_missing",
        _ => {}
    }
    match error {
        CpuRunError::CANCELLED => "reference_cancelled",
        CpuRunError::Monitor(CpuMonitorError::Refused(CpuPlanWatchError::Allocation(
            autoference_core::advisor::preflight::PreflightCapacity::MismatchedAllocation))) => "reference_changed",
        CpuRunError::Monitor(_) => "reference_monitor_refused",
        CpuRunError::Card => "reference_card_unusable",
        CpuRunError::Entropy => "reference_entropy",
        CpuRunError::Args(error) | CpuRunError::Closure(error) => runtime_code(error),
        CpuRunError::Spawn(_) => "reference_launch_failed",
        CpuRunError::Ready(_) => "reference_runtime_not_ready",
        CpuRunError::Prompt | CpuRunError::Completion(CompletionError::Tokens) => "reference_prompt_unavailable",
        CpuRunError::Completion(_) | CpuRunError::Repetition(_) => "reference_measurement_failed",
    }
}

// A concurrent fork can retain a CLOEXEC pipe writer until exec. Exercise real
// child exit and EOF in a private harness without relaxing terminal_output.
#[cfg(test)]
fn isolated_pipe_test(name: &str, check: fn()) {
    const KEY: &str = "AUTOFERENCE_PIPE_FIXTURE";
    if std::env::var(KEY).as_deref() == Ok(name) {
        check();
        println!("completed {name}");
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(KEY, name)
        .output().unwrap();
    // A renamed or filtered test must not pass by running zero checks.
    assert!(output.status.success() && String::from_utf8_lossy(&output.stdout)
        .contains(&format!("completed {name}")), "{output:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::REASONS;
    use autoference_core::advisor::preflight::PreflightCapacity;

    #[test]
    fn release_failure_precedes_success_and_late_cancellation() {
        let cancelled = AtomicBool::new(true);
        let running = AtomicBool::new(false);
        let failed = Err("reference_teardown_failed");
        for stop in [&running, &cancelled] {
            for result in [Ok(json!({})), Ok(json!({"cold_v1":{},"cancelled":true})), Err("reference_job_refused")] {
                assert_eq!(finish_scope(result, Err(user_scope::ScopeRefusal::Io), stop), failed);
            }
            assert_eq!(finish_scope(failed.clone(), Ok(()), stop), failed);
        }
        assert_eq!(finish_scope(Ok(json!({})), Ok(()), &cancelled), Err("reference_cancelled"));
        assert_eq!(finish_scope(Ok(json!({})), Ok(()), &running), Ok(json!({})));
        assert_eq!(finish_scope(Err("reference_job_refused"), Ok(()), &running), Err("reference_job_refused"));
    }

    #[test]
    fn progress_panic_closes_input_and_reaps_the_supervisor_before_unwinding() {
        let mut child = std::process::Command::new("/bin/sh").env_clear()
            .args(["-c", r#"read -r request && printf '{"progress":[1,1]}\n'; read -r until_eof"#])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let request = ReferenceInputs { deadline: Duration::from_secs(60), setting: 0, context: 8192, card: false };
        let cancel = AtomicBool::new(false);
        let (finished, wait) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let stop = &cancel;
            scope.spawn(move || {
                // Bound the old deadlock even if the observer never learns of the panic.
                if wait.recv_timeout(Duration::from_secs(5)).is_err() {
                    stop.store(true, Ordering::Release);
                }
            });
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                drive(&mut child, &request.to_json(), &cancel, &mut |_, _| panic!("observer"));
            }));
            let _ = finished.send(());
            assert_eq!(result.unwrap_err().downcast_ref::<&str>(), Some(&"observer"));
        });
        let reaped = !Path::new(&format!("/proc/{}", child.id())).exists();
        let _ = child.wait();
        assert!(!cancel.load(Ordering::Acquire));
        assert!(reaped);
    }

    #[test]
    fn a_retained_output_writer_cannot_delay_or_validate_a_finished_supervisor() {
        let (reader, writer) = std::io::pipe().unwrap();
        let mut output = std::io::BufReader::new(reader);
        let mut child = std::process::Command::new("/bin/true").env_clear().spawn().unwrap();
        assert!(child.wait().unwrap().success());
        assert!(!terminal_output(&mut child, &mut output));
        let inherited = writer.try_clone().unwrap();
        drop(writer);
        assert!(!terminal_output(&mut child, &mut output));
        drop(inherited);
        // Parallel tests can fork before drop and retain a CLOEXEC descriptor
        // until exec. Establish actual EOF for the positive case only.
        let limit = Instant::now() + Duration::from_secs(1);
        loop {
            match std::io::BufRead::fill_buf(&mut output) {
                Ok(bytes) => { assert!(bytes.is_empty()); break; }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < limit =>
                    std::thread::sleep(Duration::from_millis(1)),
                Err(e) => panic!("fixture did not reach EOF: {e}"),
            }
        }
        assert!(terminal_output(&mut child, &mut output));
    }

    #[test]
    fn a_success_must_be_terminal_even_when_the_child_exits_cleanly() {
        let request = ReferenceInputs { deadline: Duration::from_secs(60), setting: 0, context: 8192, card: false };
        for tail in ["x", r#"{"refused":"reference_teardown_failed"}"#] {
            let mut child = std::process::Command::new("/bin/sh").env_clear()
                .args(["-c", r#"read -r request && printf '%s\n' "$1"; read -r eof; printf '%s' "$2""#, "fixture"])
                .arg(super::super::tests::answer().to_string()).arg(tail)
                .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            assert_eq!(drive(&mut child, &request.to_json(), &AtomicBool::new(false), &mut |_, _| {}),
                (Some(Err("reference_supervisor_failed")), true));
        }
    }

    #[test]
    fn a_result_requires_a_successful_supervisor_exit_but_refusals_survive() {
        isolated_pipe_test("reference_run::linux::tests::a_result_requires_a_successful_supervisor_exit_but_refusals_survive",
            check_supervisor_exit);
    }

    fn check_supervisor_exit() {
        let run = |line: Value, status: &str, stop: bool| {
            // Return a complete answer before failing, as a supervisor can do during exit.
            let mut child = std::process::Command::new("/bin/sh").env_clear()
                .args(["-c", r#"read -r request && printf '{"progress":[1,1]}\n%s\n' "$1"; exit "$2""#, "fixture"])
                .arg(line.to_string()).arg(status)
                .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            let request = ReferenceInputs { deadline: Duration::from_secs(60), setting: 0, context: 8192, card: false };
            let cancel = AtomicBool::new(false);
            drive(&mut child, &request.to_json(), &cancel, &mut |done, planned| {
                if stop && done == planned { cancel.store(true, Ordering::Release); }
            })
        };
        let result = super::super::tests::answer();
        assert!(matches!(run(result.clone(), "0", false), (Some(Ok(_)), true)));
        assert_eq!(run(result.clone(), "0", true), (Some(Err("reference_cancelled")), true));
        assert_eq!(run(result.clone(), "1", false), (Some(Err("reference_supervisor_failed")), false));
        assert_eq!(run(result, "1", true), (Some(Err("reference_supervisor_failed")), false));
        for reason in ["reference_cancelled", "reference_teardown_failed"] {
            assert_eq!(run(json!({"refused":reason}), "1", true), (Some(Err(reason)), false));
        }
    }

    /// A program that another test starts keeps a copy of a dropped lock until it has replaced itself.
    fn once_free<T>(take: impl Fn() -> Result<T, &'static str>) -> Result<T, &'static str> {
        let begin = Instant::now();
        loop {
            match take() {
                Err("reference_busy") if begin.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(1)),
                taken => return taken,
            }
        }
    }

    #[test]
    fn an_interrupted_run_is_cleared_only_when_it_has_certainly_ended() {
        let folder = std::env::temp_dir().join(format!("reference-recovery-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let interrupt = || {
            let mut journal = open_journal(&folder).unwrap();
            let start = JobStart::New(JobKind::InferenceBenchmark, 1);
            drop(journal.begin_job(&TaskController::default(), start, ResourceAdmission::Admitted, true, random().unwrap()).unwrap());
        };
        let held = File::open(&folder).unwrap();
        // One supervisor at a time.
        let alone = lock(&folder).unwrap();
        assert_eq!(lock(&folder).err(), Some("reference_busy"));
        assert_eq!(recovery_lock(&folder, &held, false).err(), Some("reference_busy"));
        drop(alone);
        once_free(|| recovery_lock(&folder, &held, false)).unwrap();
        assert!(once_free(|| recovery_lock(&folder, &held, true)).is_err());
        once_free(|| lock(&folder)).unwrap();
        // Ended before the journal had any content.
        std::fs::write(folder.join(JOURNAL_FILE), b"").unwrap();
        // A missing note cannot prove cleanup of a pending intent.
        interrupt();
        assert_eq!(open_journal(&folder).err(), Some("reference_recovery_required"));
        assert_eq!(once_free(|| recovery_lock(&folder, &held, true)).err(), Some("reference_recovery_required"));
        let marker = folder.join(LAST_RUN_FILE);
        std::os::unix::fs::symlink(&marker, &marker).unwrap();
        assert!(last_run(&folder).is_err());
        std::fs::remove_file(&marker).unwrap();
        std::fs::write(&marker, vec![b'x'; 8193]).unwrap();
        assert!(last_run(&folder).is_err());
        let previous = "11111111-2222-4333-8444-555555555555\n/previous.scope";
        std::fs::write(folder.join(LAST_RUN_FILE), previous).unwrap();
        open_journal(&folder).unwrap();
        // The scope still exists: here a folder that stands for it.
        interrupt();
        note_run(&folder, &folder).unwrap();
        assert_eq!(open_journal(&folder).err(), Some("reference_recovery_required"));
        assert_eq!(open_journal(&folder).err(), Some("reference_recovery_required"));
        assert_eq!(once_free(|| recovery_lock(&folder, &held, true)).err(), Some("reference_recovery_required"));
        std::fs::write(folder.join(LAST_RUN_FILE), format!("damaged\n{}", folder.display())).unwrap();
        assert_eq!(once_free(|| recovery_lock(&folder, &held, true)).err(), Some("reference_recovery_required"));
        // The computer restarted.
        std::fs::write(folder.join(LAST_RUN_FILE), previous).unwrap();
        let recovered = once_free(|| recovery_lock(&folder, &held, true)).unwrap();
        assert_eq!(lock(&folder).err(), Some("reference_busy"));
        drop(recovered);
        open_journal(&folder).unwrap();
        // A missing path outside the cgroup hierarchy proves nothing.
        interrupt();
        note_run(&folder, &folder.join("gone.scope")).unwrap();
        assert_eq!(once_free(|| recovery_lock(&folder, &held, true)).err(), Some("reference_recovery_required"));
        assert_eq!(open_journal(&folder).err(), Some("reference_recovery_required"));
        std::fs::write(folder.join(LAST_RUN_FILE), previous).unwrap();
        open_journal(&folder).unwrap();
        for damaged in ["", "boot", "\n/gone", &format!("{}\nrelative", boot().unwrap())] {
            assert!(!run_ended(Ok(damaged.to_owned()), &boot().unwrap()), "{damaged:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_refusal_by_the_host_is_named_at_every_step() {
        let refused = |safety| CpuMonitorError::Refused(CpuPlanWatchError::Watch(CpuWatchError::Host(
            HostResourceError::Safety(safety))));
        let stream = |safety| CpuRunError::Completion(CompletionError::Stream(GuardedStreamError::Caller(refused(safety))));
        assert_eq!(run_code(stream(SafetyRefusal::SwapActivity)), "reference_computer_busy");
        assert_eq!(refused_run(false, stream(SafetyRefusal::RamReserve)), "reference_computer_busy");
        assert_eq!(refused_run(true, stream(SafetyRefusal::RamReserve)), "reference_memory_insufficient");
        assert_eq!(refused_run(true, stream(SafetyRefusal::SwapActivity)), "reference_computer_busy");
        assert_eq!(run_code(CpuRunError::Monitor(refused(SafetyRefusal::IoPressure))), "reference_computer_busy");
        assert_eq!(run_code(CpuRunError::Ready(ReadyError::Owned(Ownership::Monitor(refused(SafetyRefusal::CpuTemperature))))),
            "reference_too_warm");
        assert_eq!(run_code(stream(SafetyRefusal::MissingSwap)), "reference_sensor_missing");
        // A virtual machine often has no temperature to read.
        let missing = |field| CpuRunError::Monitor(CpuMonitorError::Refused(CpuPlanWatchError::Watch(CpuWatchError::Host(
            HostResourceError::Missing(field)))));
        assert_eq!(run_code(missing(HostField::Thermal)), "reference_sensor_missing");
        assert_eq!(run_code(missing(HostField::Disk)), "reference_monitor_refused");
        assert_eq!(run_code(stream(SafetyRefusal::InvalidPressure)), "reference_measurement_failed");
        for reason in ["reference_computer_busy", "reference_too_warm", "reference_sensor_missing"] {
            assert!(REASONS.contains(&reason));
        }
    }

    #[test]
    fn only_host_memory_below_the_reserve_is_named_insufficient_memory() {
        let host = |field, comparison| CpuRunError::Monitor(CpuMonitorError::Refused(CpuPlanWatchError::Watch(
            CpuWatchError::Host(HostResourceError::Capacity(field, comparison)))));
        assert_eq!(run_code(host(HostField::Memory, CapacityComparison::Insufficient)), "reference_memory_insufficient");
        // A leaf budget or thread shortfall is not the user's free memory.
        let allocation = CpuRunError::Monitor(CpuMonitorError::Refused(CpuPlanWatchError::Allocation(
            PreflightCapacity::InsufficientCapacity)));
        assert_eq!(run_code(allocation), "reference_monitor_refused");
        assert_eq!(run_code(host(HostField::Memory, CapacityComparison::Unknown)), "reference_monitor_refused");
    }

    #[test]
    fn handover_takes_our_parent_and_four_decimal_numbers() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(handover(&args(&["1", "3", "4", "5", "6"]), 1), Ok([1, 3, 4, 5, 6]));
        // Another process's descriptors are never opened.
        assert_eq!(handover(&args(&["1", "3", "4", "5", "6"]), 2), Err("reference_parent_mismatch"));
        for bad in [&["1", "3", "4", "5"][..], &["1", "3", "4", "5", "6", "7"], &["1", "3", "4", "5", "/tmp/x"], &["1", "3", "-4", "5", "6"]] {
            assert_eq!(handover(&args(bad), 1), Err("reference_handover"), "{bad:?}");
        }
    }

    #[test]
    fn the_memory_ceiling_is_page_rounded_above_the_estimate_and_the_quota_is_one_cpu_each() {
        let page = rustix::param::page_size() as u64;
        let memory = (6_000_000_000u64 * 100).div_ceil(91).next_multiple_of(page);
        assert!(memory.is_multiple_of(page) && memory * 91 >= 6_000_000_000 * 100);
        let cpus = CpuReserve { all: vec![1, 2, 5], physical: 3, reserved: vec![0] };
        let expected = CgroupBudget::new(memory, 300_000, 100_000, 512, &[1, 2, 5], &[0]).unwrap();
        assert!(budget(6_000_000_000, &cpus, 100_000) == Some(expected));
        assert!(budget(u64::MAX, &cpus, 100_000).is_none());
        assert!(budget(6_000_000_000, &cpus, u64::MAX).is_none());
        assert!(budget(6_000_000_000, &CpuReserve { reserved: vec![1], ..cpus }, 100_000).is_none());
    }

    #[test]
    fn the_period_is_the_second_word_of_cpu_max() {
        assert_eq!(period_of("max 100000\n"), Some(100_000));
        assert_eq!(period_of("50000 250000"), Some(250_000));
        for bad in ["", "max", "max 0", "max -1", "max 100000 1", "max x"] {
            assert_eq!(period_of(bad), None, "{bad}");
        }
    }
}