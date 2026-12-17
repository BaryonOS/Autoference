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
//! - runs exactly one `run_linux_cpu_reference`;
//! - prints JSON lines on stdout: progress, then one result.
//!
//! The result holds no key, path, user name or host name. Stdin carries the
//! request line. Its end, or any later byte, cancels the run, so the run is
//! also cancelled when the application dies. The supervisor is never
//! signalled, because signalling would skip teardown.
use autoference_core::{
    advisor::preflight::CpuAllocationEstimate,
    inference_measurement::{ColdMeasurement, PrefixRun, PrefixStep},
    local_model::AuthorizedLocalSelection,
    runtime::{
        import::ImportedRuntime, trust::{RuntimeClosure, TrustState}, CpuReferenceConfig, KvPrecision,
        ObservedRuntime, RuntimeError, RuntimePin,
    },
    supervision::{
        launch::LAUNCHER_CEILING,
        linux_limits::{host_resources::DiskBudget, CgroupBudget, CpuReferenceSafety, Placement},
        user_scope::{self, scope_command, SYSTEMD_RUN},
        GuardBudget, StopToken, SUPERVISOR_ROLE,
    },
    task_controller::{JobKind, TaskController},
    ResourceAdmission,
};
use crate::runtime_journal::{CleanupObservation, CpuRunError, JobStart, RecoveryStatus, RuntimeJournal};
use crate::runtime_trust::{RuntimeTrustStore, MAX_RUNTIME_BYTES, STORE_FILE};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The run journal, beside the trust store in the folder handed over.
pub const JOURNAL_FILE: &str = "runtime-journal-v1.sqlite3";
const MAX_LINE: u64 = 1 << 20;
const CLEANUP: Duration = Duration::from_secs(30);
const PROGRESS_POLL: Duration = Duration::from_millis(100);

/// Every reason a run can be refused for, all stable and path-free.
/// `run_supervised` returns only these, so no supervisor text reaches the caller.
pub const REASONS: &[&str] = &[
    "reference_systemd_run_missing", "reference_scope_unavailable", "reference_supervisor_failed",
    "reference_scope_root", "reference_scope_not_unified", "reference_scope_not_transient",
    "reference_scope_no_cgroup2", "reference_scope_ownership", "reference_scope_not_sole",
    "reference_scope_not_delegated", "reference_scope_readback", "reference_scope_io",
    "reference_parent_mismatch", "reference_handover", "reference_request_invalid",
    "reference_runtime_untrusted", "reference_runtime_revoked", "reference_trust_unavailable",
    "reference_runtime_refused", "reference_model_invalid", "reference_model_split", "reference_budget_invalid",
    "reference_journal_unavailable", "reference_recovery_required", "reference_job_refused",
    "reference_cancelled", "reference_entropy", "reference_launch_failed", "reference_runtime_not_ready",
    "reference_measurement_failed", "reference_monitor_refused", "reference_teardown_failed",
    "runtime-symlink", "runtime-ownership", "runtime-acl", "runtime-ancestor-owner",
    "runtime-ancestor-group-writable", "runtime-ancestor-world-writable", "runtime-root",
    "runtime-executable-not-member", "runtime-invalid-name", "runtime-changed", "runtime-unmapped-library",
    "runtime-link-escapes", "runtime-not-elf", "runtime-io",
];

/// Measurement inputs. None has a reviewed production producer yet, so the
/// application cannot build one (`production`). Tests supply fixture values.
#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceInputs {
    pub config: CpuReferenceConfig,
    pub thread_ceiling: u32,
    /// The provisional allocation estimate (`CpuAllocationEstimate`).
    pub required_host_bytes: u64,
    /// The model's own tokenization of the v6 prompt (at least 2048 IDs).
    pub prompt: Vec<i64>,
    pub planned_units: u32,
    pub allowed_cpus: Vec<u32>,
    pub reserved_cpus: Vec<u32>,
    pub cpu_quota_us: u64,
    pub cpu_period_us: u64,
    pub tasks_max: u32,
    pub minimum_ram_reserve_bytes: u64,
    pub minimum_disk_reserve_bytes: u64,
    pub deadline: Duration,
}

impl ReferenceInputs {
    /// Always refused today. No reviewed tokenizer gives the prompt IDs
    /// (`v6_workload::token_prefix`). No H03.2 producer gives the allocation
    /// estimate (`advisor::preflight`). The CPU set, reserves and deadline
    /// have no reviewed policy. Synthetic stand-ins would make the result
    /// an invented measurement (AGENTS.md rules 4 and 5).
    pub fn production() -> Result<Self, &'static str> {
        Err("reference_inputs_unavailable")
    }

    fn to_json(&self) -> Value {
        let c = self.config;
        json!({"threads":c.threads, "threads_batch":c.threads_batch, "batch":c.batch, "ubatch":c.ubatch,
            "kv":match c.precision { KvPrecision::Q8_0 => "q8_0", KvPrecision::F16 => "f16" },
            "thread_ceiling":self.thread_ceiling, "required_host_bytes":self.required_host_bytes,
            "prompt":self.prompt, "planned_units":self.planned_units, "allowed_cpus":self.allowed_cpus,
            "reserved_cpus":self.reserved_cpus, "cpu_quota_us":self.cpu_quota_us, "cpu_period_us":self.cpu_period_us,
            "tasks_max":self.tasks_max, "minimum_ram_reserve_bytes":self.minimum_ram_reserve_bytes,
            "minimum_disk_reserve_bytes":self.minimum_disk_reserve_bytes, "deadline_ms":self.deadline.as_millis() as u64})
    }

    fn from_json(value: &Value) -> Option<Self> {
        let u64_of = |key: &str| value.get(key)?.as_u64();
        let u32_of = |key: &str| u32::try_from(u64_of(key)?).ok();
        let list = |key: &str| -> Option<Vec<u32>> {
            value.get(key)?.as_array()?.iter().map(|v| u32::try_from(v.as_u64()?).ok()).collect()
        };
        let precision = match value.get("kv")?.as_str()? {
            "q8_0" => KvPrecision::Q8_0,
            "f16" => KvPrecision::F16,
            _ => return None,
        };
        Some(Self {
            config: CpuReferenceConfig {
                threads: u32_of("threads")?, threads_batch: u32_of("threads_batch")?, batch: u32_of("batch")?,
                ubatch: u32_of("ubatch")?, precision,
            },
            thread_ceiling: u32_of("thread_ceiling")?,
            required_host_bytes: u64_of("required_host_bytes")?,
            prompt: value.get("prompt")?.as_array()?.iter().map(Value::as_i64).collect::<Option<_>>()?,
            planned_units: u32_of("planned_units")?,
            allowed_cpus: list("allowed_cpus")?,
            reserved_cpus: list("reserved_cpus")?,
            cpu_quota_us: u64_of("cpu_quota_us")?,
            cpu_period_us: u64_of("cpu_period_us")?,
            tasks_max: u32_of("tasks_max")?,
            minimum_ram_reserve_bytes: u64_of("minimum_ram_reserve_bytes")?,
            minimum_disk_reserve_bytes: u64_of("minimum_disk_reserve_bytes")?,
            deadline: Duration::from_millis(u64_of("deadline_ms")?),
        })
    }
}

/// What the application holds and hands over: the selected single-file
/// model, the trusted imported runtime copy, and the folder of the trust
/// store (the run journal lives there too).
pub struct Handover<'a> {
    pub model: &'a File,
    pub runtime: &'a ImportedRuntime,
    pub state: &'a File,
}

/// Application side: run one supervised measurement and wait for it.
/// `program` is the application's own absolute executable. `progress`
/// receives (completed, planned) work units. Setting `cancel` closes the
/// supervisor's stdin, and the supervisor then tears the run down.
/// `Ok` is the measurement; `Err` is one of `REASONS`.
pub fn run_supervised(
    program: &Path,
    handover: Handover,
    inputs: &ReferenceInputs,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u32, u32),
) -> Result<Value, &'static str> {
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
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("reference_supervisor_failed");
    };
    let mut request = inputs.to_json().to_string();
    request.push('\n');
    // A write failure means the supervisor already ended; its output says why.
    let _ = stdin.write_all(request.as_bytes());
    let done = AtomicBool::new(false);
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !cancel.load(Ordering::Acquire) && !done.load(Ordering::Acquire) {
                std::thread::sleep(PROGRESS_POLL);
            }
            drop(stdin);
        });
        let outcome = read_outcome(BufReader::new(stdout), &mut progress);
        done.store(true, Ordering::Release);
        outcome
    });
    let exited = child.wait();
    // No result line: systemd-run itself refused (no user manager, no bus).
    outcome.ok_or(if exited.is_ok_and(|status| !status.success()) {
        "reference_scope_unavailable"
    } else {
        "reference_supervisor_failed"
    })?
}

fn read_outcome(mut reader: impl BufRead, progress: &mut impl FnMut(u32, u32)) -> Option<Result<Value, &'static str>> {
    let mut line = String::new();
    loop {
        line.clear();
        if (&mut reader).take(MAX_LINE).read_line(&mut line).ok()? == 0 {
            return None;
        }
        let value: Value = serde_json::from_str(&line).ok()?;
        if let Some([done, planned]) = value.get("progress").and_then(Value::as_array).map(Vec::as_slice) {
            let unit = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
            progress(unit(done)?, unit(planned)?);
        } else if let Some(reason) = value.get("refused").and_then(Value::as_str) {
            return Some(Err(REASONS.iter().find(|known| **known == reason).copied().unwrap_or("reference_supervisor_failed")));
        } else {
            return Some(project(value.get("result")?).ok_or("reference_supervisor_failed"));
        }
    }
}

/// Only the fixed fields leave the supervisor's result.
fn project(result: &Value) -> Option<Value> {
    let hex = |key: &str| result.get(key)?.as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let placement = result.get("placement")?.as_str().filter(|p| matches!(*p, "cpuset" | "affinity"))?;
    Some(json!({"schema":"essential-reference-measurement-v1", "placement":placement,
        // ADR-007: affinity is the weaker placement; the evidence must say so.
        "isolation_weaker":placement == "affinity",
        "runtime_identity":hex("runtime_identity")?, "model_sha256":hex("model_sha256")?,
        "measurement":result.get("measurement").filter(|m| m.is_object())?.clone()}))
}

/// Supervisor role entry, after the binary closed every inherited
/// descriptor above 2. Prints one result line; the exit code is 0 when it did.
pub fn run_supervisor(args: Vec<OsString>) -> i32 {
    let cancel = Arc::new(AtomicBool::new(false));
    let line = match supervise(&args, &cancel) {
        Ok(result) => json!({"result": result}),
        Err(reason) => json!({"refused": reason}),
    };
    i32::from(emit(&line).is_err())
}

fn emit(line: &Value) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn supervise(args: &[OsString], cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    // First, while the process is still alone in its scope.
    let scope = user_scope::acquire().map_err(|refusal| refusal.code())?;
    let outcome = supervise_in(&scope, args, cancel);
    // A leaf left by a failed teardown keeps `work`; that is reported already.
    let _ = scope.release();
    // A refusal after a cancel is the cancel, unless cleanup is in doubt.
    outcome.map_err(|code| match code {
        "reference_teardown_failed" => code,
        _ if cancel.load(Ordering::Acquire) => "reference_cancelled",
        _ => code,
    })
}

fn supervise_in(scope: &user_scope::DelegatedScope, args: &[OsString], cancel: &Arc<AtomicBool>) -> Result<Value, &'static str> {
    let parent_id = std::os::unix::process::parent_id;
    let [parent, model, directory, executable, state] = handover(args, parent_id())?;
    let open = |fd: u32| File::open(format!("/proc/{parent}/fd/{fd}")).map_err(|_| "reference_handover");
    let (model, directory, executable, state) = (open(model)?, open(directory)?, open(executable)?, open(state)?);
    // The parent may have died between the check and the opens.
    handover(args, parent_id())?;
    let inputs = read_request()?;
    watch_stdin(cancel.clone());
    let cancel: &AtomicBool = cancel;
    let deadline = Instant::now() + inputs.deadline;
    let cleanup = deadline + CLEANUP;
    let state = PathBuf::from(format!("/proc/self/fd/{}", state.as_raw_fd()));

    // ADR-009: the supervisor decides trust itself, from the store.
    let closure = RuntimeClosure::inspect(directory, &executable, MAX_RUNTIME_BYTES, deadline, cancel).map_err(runtime_code)?;
    let runtime_identity = closure.identity().to_owned();
    let store = RuntimeTrustStore::open_at(&state.join(STORE_FILE)).map_err(|_| "reference_trust_unavailable")?;
    let trusted = closure.trust(&store).map_err(runtime_code)?;
    drop(store);
    let pin = RuntimePin::reviewed_reference().map_err(runtime_code)?;
    let runtime = ObservedRuntime::inspect(trusted, pin, deadline, cancel).map_err(runtime_code)?;
    let bytes = model.metadata().map_err(|_| "reference_model_invalid")?.len();
    let selection = || {
        let file = File::open(format!("/proc/self/fd/{}", model.as_raw_fd())).map_err(|_| "reference_model_invalid")?;
        AuthorizedLocalSelection::from_open_files(true, vec![file], bytes).map_err(|_| "reference_model_invalid")
    };
    let model_sha256 = selection()?.observe(deadline, cancel).map_err(|_| "reference_model_invalid")?.identity.model_sha256;
    let plan = runtime.plan_cpu(selection()?, inputs.config, inputs.thread_ceiling).map_err(runtime_code)?;
    let estimate = CpuAllocationEstimate {
        model_sha256, runtime_sha256: runtime_identity, config: inputs.config,
        required_host_bytes: inputs.required_host_bytes,
    };
    let limits = budget(&inputs).ok_or("reference_budget_invalid")?;
    let prefix = PrefixRun::new(&inputs.prompt).map_err(|_| "reference_request_invalid")?;
    let policy = CpuReferenceSafety::new(inputs.minimum_ram_reserve_bytes, Duration::from_secs(2))
        .map_err(|_| "reference_budget_invalid")?;
    let disk = DiskBudget { minimum_reserve_bytes: inputs.minimum_disk_reserve_bytes, additional_scratch_bytes: 0 };
    let millis = u64::try_from(inputs.deadline.as_millis()).map_err(|_| "reference_request_invalid")?;
    let token = || StopToken::from_bytes(random().ok_or("reference_entropy")?).map_err(|_| "reference_entropy");
    let launch = GuardBudget::new(millis, token()?, LAUNCHER_CEILING).map_err(|_| "reference_request_invalid")?;
    let guard = GuardBudget::new(millis, token()?, LAUNCHER_CEILING).map_err(|_| "reference_request_invalid")?
        .begin(Instant::now()).map_err(|_| "reference_request_invalid")?;
    let scratch = File::open(&state).map_err(|_| "reference_handover")?;
    let program = std::env::current_exe().map_err(|_| "reference_launch_failed")?;
    if cancel.load(Ordering::Acquire) {
        return Err("reference_cancelled");
    }

    let work = scope.work().map_err(|refusal| refusal.code())?;
    let mut journal = open_journal(&state)?;
    let controller = TaskController::default();
    let attempt = random().ok_or("reference_entropy")?;
    // The user asked for this run (affirmative). The host admission itself is
    // the CPU watch inside the run, against the estimate and the reserves.
    let start = JobStart::New(JobKind::InferenceBenchmark, inputs.planned_units);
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
        let outcome = job.run_linux_cpu_reference(
            plan, &estimate, policy, &scratch, disk, &program, Stdio::null(), &launch, &guard,
            (|end, cancel: &AtomicBool| prefix.measure(0, Instant::now(), end, cancel), ColdMeasurement::finish_prefix),
            || (Instant::now(), None), deadline, cleanup, cancel,
        );
        done.store(true, Ordering::Release);
        outcome
    });
    torn.map_err(|_| "reference_teardown_failed")?;
    let (observation, placement, step) = run.map_err(run_code)?;
    let PrefixStep::Cold(sample) = step else { return Err("reference_measurement_failed") };
    Ok(json!({"placement": match placement { Placement::Cpuset => "cpuset", Placement::Affinity => "affinity" },
        "runtime_identity": observation.runtime_identity, "model_sha256": observation.model.identity.model_sha256,
        "measurement": sample.record()}))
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

fn read_request() -> Result<ReferenceInputs, &'static str> {
    let mut line = String::new();
    std::io::stdin().lock().take(MAX_LINE).read_line(&mut line).map_err(|_| "reference_request_invalid")?;
    let value: Value = serde_json::from_str(&line).map_err(|_| "reference_request_invalid")?;
    ReferenceInputs::from_json(&value).ok_or("reference_request_invalid")
}

/// The request's end, or any later byte, cancels the run.
fn watch_stdin(cancel: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let _ = std::io::stdin().read(&mut [0; 1]);
        cancel.store(true, Ordering::Release);
    });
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

/// The kernel page-rounds `memory.max` and the readback is compared exactly,
/// so the ceiling (the preflight's 9 % margin over the estimate) is rounded
/// up to the real page size.
fn budget(inputs: &ReferenceInputs) -> Option<CgroupBudget> {
    let page = u64::try_from(rustix::param::page_size()).ok()?;
    let memory = inputs.required_host_bytes.checked_mul(100)?.div_ceil(91).checked_next_multiple_of(page)?;
    CgroupBudget::new(memory, inputs.cpu_quota_us, inputs.cpu_period_us, inputs.tasks_max,
        &inputs.allowed_cpus, &inputs.reserved_cpus).ok()
}

fn random() -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    let filled = rustix::rand::getrandom(&mut bytes, rustix::rand::GetRandomFlags::empty()).ok()?;
    (filled == bytes.len() && bytes != [0; 32]).then_some(bytes)
}

/// A new private journal on first use; an existing one only when clean.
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
            let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let mut journal = RuntimeJournal::open_existing(Connection::open_with_flags(&path, flags).map_err(unavailable)?)
                .map_err(unavailable)?;
            match journal.status().map_err(unavailable)? {
                RecoveryStatus::Clean { .. } => Ok(journal),
                // shortcut: no recovery in the application yet; add it with the recovery UI.
                RecoveryStatus::RecoveryRequired { .. } => Err("reference_recovery_required"),
            }
        }
        Err(_) => Err("reference_journal_unavailable"),
    }
}

fn runtime_code(error: RuntimeError) -> &'static str {
    match error {
        RuntimeError::Closure(reason) => reason.code(),
        RuntimeError::Untrusted(TrustState::Revoked) => "reference_runtime_revoked",
        RuntimeError::Untrusted(_) => "reference_runtime_untrusted",
        RuntimeError::TrustUnavailable => "reference_trust_unavailable",
        RuntimeError::Identity(_) => "runtime-changed",
        RuntimeError::SplitModelUnsupported => "reference_model_split",
        RuntimeError::Model(_) | RuntimeError::ModelContextUnestablished => "reference_model_invalid",
        _ => "reference_runtime_refused",
    }
}

fn run_code(error: CpuRunError) -> &'static str {
    match error {
        CpuRunError::Monitor(_) => "reference_monitor_refused",
        CpuRunError::Entropy => "reference_entropy",
        CpuRunError::Args(error) | CpuRunError::Closure(error) => runtime_code(error),
        CpuRunError::Spawn(_) => "reference_launch_failed",
        CpuRunError::Ready(_) => "reference_runtime_not_ready",
        CpuRunError::Completion(_) => "reference_measurement_failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> ReferenceInputs {
        ReferenceInputs {
            config: CpuReferenceConfig { threads: 2, threads_batch: 4, batch: 256, ubatch: 128, precision: KvPrecision::Q8_0 },
            thread_ceiling: 8, required_host_bytes: 6_000_000_000, prompt: vec![1; 2048], planned_units: 4,
            allowed_cpus: vec![1, 2], reserved_cpus: vec![0], cpu_quota_us: 100_000, cpu_period_us: 100_000,
            tasks_max: 16, minimum_ram_reserve_bytes: 0, minimum_disk_reserve_bytes: 0, deadline: Duration::from_secs(60),
        }
    }

    #[test]
    fn the_request_round_trips_and_refuses_unknown_precision() {
        let request = inputs().to_json();
        assert_eq!(ReferenceInputs::from_json(&request), Some(inputs()));
        let mut bad = request.clone();
        bad["kv"] = json!("q4_0");
        assert_eq!(ReferenceInputs::from_json(&bad), None);
        bad = request;
        bad["allowed_cpus"] = json!([-1]);
        assert_eq!(ReferenceInputs::from_json(&bad), None);
        assert_eq!(ReferenceInputs::production(), Err("reference_inputs_unavailable"));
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
    fn only_known_reasons_and_fixed_result_fields_leave_the_supervisor() {
        let read = |text: &str| {
            let mut seen = Vec::new();
            (read_outcome(text.as_bytes(), &mut |done, planned| seen.push((done, planned))), seen)
        };
        assert_eq!(read("{\"progress\":[1,4]}\n{\"refused\":\"reference_cancelled\"}\n"),
            (Some(Err("reference_cancelled")), vec![(1, 4)]));
        // Text the supervisor did not take from the closed list never passes through.
        assert_eq!(read("{\"refused\":\"/var/lib/someone\"}\n").0, Some(Err("reference_supervisor_failed")));
        assert_eq!(read("").0, None);
        assert_eq!(read("not json\n").0, None);
        let hex = "a".repeat(64);
        let result = json!({"result":{"placement":"affinity","runtime_identity":hex,"model_sha256":hex,
            "measurement":{"wall":1.0},"path":"/var/lib/someone/model.gguf"}});
        let (Some(Ok(projected)), _) = read(&format!("{result}\n")) else { panic!() };
        assert_eq!(projected["isolation_weaker"], true);
        assert!(projected.get("path").is_none() && !projected.to_string().contains("/var/"));
        let mut wrong = result.clone();
        wrong["result"]["placement"] = json!("none");
        assert_eq!(read(&format!("{wrong}\n")).0, Some(Err("reference_supervisor_failed")));
        for code in REASONS {
            assert!(!code.contains('/') && code.len() < 48, "{code}");
        }
    }

    #[test]
    fn the_memory_ceiling_is_page_rounded_above_the_estimate() {
        let page = rustix::param::page_size() as u64;
        let memory = (6_000_000_000u64 * 100).div_ceil(91).next_multiple_of(page);
        assert!(memory.is_multiple_of(page) && memory * 91 >= 6_000_000_000 * 100);
        let expected = CgroupBudget::new(memory, 100_000, 100_000, 16, &[1, 2], &[0]).unwrap();
        assert!(budget(&inputs()) == Some(expected));
        assert!(budget(&ReferenceInputs { required_host_bytes: u64::MAX, ..inputs() }).is_none());
        assert!(budget(&ReferenceInputs { reserved_cpus: vec![1], ..inputs() }).is_none());
    }
}
