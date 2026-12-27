//! One supervised CPU reference measurement in a role of the application's own
//! executable. What both systems share is here: the request, the closed list of
//! reasons and the fixed result fields. `linux` runs it inside a delegated user
//! scope, `windows` inside an owned job.
use autoference_core::{
    advisor::preflight::CpuAllocationEstimate,
    hardware::{cpu_reserve::CpuReserve, graphics_card::GraphicsCard, resources::{ByteCapacity, Timed}},
    local_model::{AuthorizedLocalSelection, CpuMemoryEstimate},
    runtime::{
        declares_context, trust::TrustState, CpuReferenceConfig, CpuReferencePlan, KvPrecision, ObservedRuntime, RuntimeError, CONTEXTS,
    },
    supervision::linux_limits::CpuReferenceSafety,
    thread_settings::{self, Threads},
    v6_repetition::{Plan, MANIFEST_SCHEMA, MIN_REPETITIONS},
};
use crate::reference_limit::TimeLimit;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{run_comparison_step, Handover, JOURNAL_FILE, LAST_RUN_FILE, LOCK_FILE};
#[cfg(target_os = "linux")]
use linux::supervise;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{run_comparison_step, run_supervisor_on, Computer, Handover, LOCK_FILE};
#[cfg(windows)]
use windows::supervise;

// A separate file position for every metadata read and supervised run.
#[cfg(target_os = "linux")]
pub(crate) fn model_selection(model: &std::fs::File) -> Result<AuthorizedLocalSelection, &'static str> {
    use std::{fs::File, os::fd::AsRawFd};
    let file = File::open(format!("/proc/self/fd/{}", model.as_raw_fd())).map_err(|_| "reference_model_invalid")?;
    let bytes = file.metadata().map_err(|_| "reference_model_invalid")?.len();
    AuthorizedLocalSelection::from_open_files(true, vec![file], bytes).map_err(|_| "reference_model_invalid")
}

pub(crate) fn model_memory(selection: AuthorizedLocalSelection, context: u32, deadline: Instant, cancel: &AtomicBool)
    -> Result<CpuMemoryEstimate, &'static str>
{
    let (declared, memory) = selection.memory_at(context, deadline, cancel).map_err(|_| "reference_model_invalid")?;
    if declared.is_some() && !declares_context(declared, context) {
        return Err("reference_context_too_large");
    }
    memory.ok_or("reference_estimate_unavailable")
}

/// A standalone measurement retains its fixed result fields. Only a comparison
/// needs the standard counts alongside a nonstandard thread choice.
pub fn run_supervised(
    program: &std::path::Path, handover: Handover, inputs: &ReferenceInputs,
    cancel: &AtomicBool, progress: impl FnMut(u32, u32),
) -> Result<Value, &'static str> {
    let mut result = run_comparison_step(program, handover, inputs, cancel, progress)?;
    result.as_object_mut().ok_or("reference_supervisor_failed")?.remove("standard_threads");
    Ok(result)
}

const MAX_LINE: u64 = 1 << 20;
const PROGRESS_POLL: Duration = Duration::from_millis(100);
/// The KV precision and its label: autotune's default `--kv-cache` (autotune.py:45).
const KV: (KvPrecision, &str) = (KvPrecision::Q8_0, "q8_0");

/// Every reason a run can be refused for, all stable and path-free.
/// `run_supervised` returns only these, so no supervisor text reaches the caller.
pub const REASONS: &[&str] = &[
    "reference_systemd_run_missing", "reference_scope_unavailable", "reference_supervisor_failed",
    "reference_scope_root", "reference_scope_not_unified", "reference_scope_not_transient",
    "reference_scope_no_cgroup2", "reference_scope_ownership", "reference_scope_not_sole",
    "reference_scope_not_delegated", "reference_scope_readback", "reference_scope_io",
    "reference_parent_mismatch", "reference_handover", "reference_request_invalid", "reference_inference_disabled",
    "reference_runtime_untrusted", "reference_runtime_revoked", "reference_trust_unavailable",
    "reference_runtime_refused", "reference_model_invalid", "reference_model_split", "reference_budget_invalid",
    "reference_journal_unavailable", "reference_busy", "reference_recovery_required", "reference_job_refused",
    "reference_cancelled", "reference_entropy", "reference_launch_failed", "reference_runtime_not_ready",
    "reference_measurement_failed", "reference_monitor_refused", "reference_memory_insufficient", "reference_teardown_failed",
    "reference_estimate_unavailable", "reference_cpu_reserve_unavailable", "reference_prompt_unavailable",
    "runtime-symlink", "runtime-ownership", "runtime-acl", "runtime-ancestor-owner",
    "runtime-ancestor-group-writable", "runtime-ancestor-world-writable", "runtime-root",
    "runtime-executable-not-member", "runtime-invalid-name", "runtime-changed", "runtime-unmapped-library",
    "reference_deadline", "reference_changed", "reference_context_too_large",
    "reference_computer_busy", "reference_too_warm", "reference_sensor_missing", "reference_card_unusable",
    "reference_resting", "reference_total_used", "reference_not_on_mains", "reference_two_minutes",
    "runtime-link-escapes", "runtime-not-elf", "runtime-not-private", "runtime-unsupported", "runtime-io",
];

/// What the application decides for a run. The supervisor derives every
/// other input itself, and no CPU ID or estimate crosses the request.
#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceInputs {
    pub deadline: Duration,
    /// Place in `thread_settings::candidates`; 0 is the standard. The
    /// supervisor derives the thread counts itself.
    pub setting: usize,
    /// One of `runtime::CONTEXTS`, chosen by the person and never changed for them.
    pub context: u32,
    /// Every layer on the graphics card the supervisor finds itself, and a
    /// refusal without a usable one: never the processor instead.
    pub card: bool,
}

impl ReferenceInputs {
    /// The inputs for the user's chosen limit. Refused while this build has
    /// inference switched off, so the status never says off while a run starts.
    pub fn for_limit(limit: TimeLimit, context: u32) -> Result<Self, &'static str> {
        if !autoference_core::INFERENCE_ENABLED {
            return Err("reference_inference_disabled");
        }
        if !CONTEXTS.contains(&context) {
            return Err("reference_request_invalid");
        }
        Ok(Self { deadline: limit.deadline(), setting: 0, context, card: false })
    }

    fn to_json(&self) -> Value {
        json!({"deadline_ms": u64::try_from(self.deadline.as_millis()).unwrap_or(u64::MAX), "setting": self.setting, "context": self.context, "card": self.card})
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(Self { deadline: Duration::from_millis(value.get("deadline_ms")?.as_u64()?),
            setting: usize::try_from(value.get("setting")?.as_u64()?).ok()?,
            context: u32::try_from(value.get("context")?.as_u64()?).ok().filter(|c| CONTEXTS.contains(c))?,
            card: value.get("card")?.as_bool()? })
    }
}

/// Application side: hand the request to the started supervisor and read its
/// lines until its answer. Setting `cancel` closes its stdin, and it then tears
/// the run down. Also says whether it ended well; no answer is `None`.
fn drive(
    child: &mut Child, inputs: &Value, cancel: &AtomicBool, progress: &mut impl FnMut(u32, u32),
) -> (Option<Result<Value, &'static str>>, bool) {
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return (Some(Err("reference_supervisor_failed")), false);
    };
    // A write failure means the supervisor already ended; its output says why.
    let _ = stdin.write_all(format!("{inputs}\n").as_bytes());
    let done = AtomicBool::new(false);
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !cancel.load(Ordering::Acquire) && !done.load(Ordering::Acquire) {
                std::thread::sleep(PROGRESS_POLL);
            }
            drop(stdin);
        });
        let outcome = read_outcome(BufReader::new(stdout), progress);
        done.store(true, Ordering::Release);
        outcome
    });
    (outcome, child.wait().is_ok_and(|status| status.success()))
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
    let placement = result.get("placement")?.as_str().filter(|p| matches!(*p, "cpuset" | "affinity" | "rate"))?;
    let count = |value: &Value| value.as_u64().filter(|n| (1..=1 << 16).contains(n));
    let threads = result.get("threads")?.as_array().filter(|t| t.len() == 2)?;
    let standard = result.get("standard_threads")?.as_array().filter(|t| t.len() == 2)?;
    let (physical, logical) = (count(&standard[0])?, count(&standard[1])?);
    if physical > logical { return None; }
    Some(json!({"schema":"essential-reference-measurement-v3", "placement":placement,
        "standard_threads":[physical, logical],
        "threads":[count(&threads[0])?, count(&threads[1])?], "settings":count(result.get("settings")?)?, "card":result.get("card")?.as_bool()?,
        "context":result.get("context")?.as_u64().filter(|n| CONTEXTS.iter().any(|c| u64::from(*c) == *n))?,
        // ADR-007: only a cpuset keeps the processors apart; the evidence must say so.
        "isolation_weaker":placement != "cpuset",
        "runtime_identity":hex("runtime_identity")?, "model_sha256":hex("model_sha256")?,
        "measurement":result.get("measurement").filter(|m| m["schema"] == MANIFEST_SCHEMA)?.clone()}))
}

/// Supervisor role entry, after the binary closed every inherited
/// descriptor above 2. Prints one result line; the exit code is 0 when it did.
/// `inference_enabled` is the shipped binary's `autoference_core::INFERENCE_ENABLED`:
/// the role is reachable from argv, so it refuses on its own while launch is off.
/// Only the test fixture binary passes `true` regardless.
pub fn run_supervisor(args: Vec<OsString>, inference_enabled: bool) -> i32 {
    i32::from(emit(&supervisor_line(&args, inference_enabled)).is_err())
}

fn supervisor_line(args: &[OsString], inference_enabled: bool) -> Value {
    if !inference_enabled {
        return json!({"refused": "reference_inference_disabled"});
    }
    let cancel = Arc::new(AtomicBool::new(false));
    match supervise(args, &cancel) {
        Ok(result) => json!({"result": result}),
        Err(reason) => json!({"refused": reason}),
    }
}

fn emit(line: &Value) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn read_request() -> Result<(ReferenceInputs, Value), &'static str> {
    let mut line = String::new();
    std::io::stdin().lock().take(MAX_LINE).read_line(&mut line).map_err(|_| "reference_request_invalid")?;
    let value: Value = serde_json::from_str(&line).map_err(|_| "reference_request_invalid")?;
    Ok((ReferenceInputs::from_json(&value).ok_or("reference_request_invalid")?, value))
}

/// The request's end, or any later byte, cancels the run.
fn watch_stdin(cancel: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let _ = std::io::stdin().read(&mut [0; 1]);
        cancel.store(true, Ordering::Release);
    });
}

/// What a system tells about itself, for `prepare`.
struct Host<'a> {
    ram: &'a dyn Fn() -> Option<Timed<ByteCapacity>>,
    cpus: &'a dyn Fn() -> Option<CpuReserve>,
    /// The graphics card to use, or `None` for the processor.
    card: &'a dyn Fn(&CpuMemoryEstimate) -> Result<Option<GraphicsCard>, &'static str>,
}

struct Prepared {
    plan: CpuReferencePlan,
    estimate: CpuAllocationEstimate,
    policy: CpuReferenceSafety,
    cpus: CpuReserve,
    threads: Threads,
    /// How many settings can be compared here.
    settings: usize,
    workload: Plan,
    planned_units: u32,
}

/// Everything the supervisor derives itself before it starts the runtime.
fn prepare(
    runtime: ObservedRuntime, runtime_identity: String,
    selection: impl Fn() -> Result<AuthorizedLocalSelection, &'static str>,
    inputs: &ReferenceInputs, host: Host, deadline: Instant, cancel: &AtomicBool,
) -> Result<Prepared, &'static str> {
    // H03.2 groundwork: catalog.estimate_candidate's CPU host peak
    // (`reference_host_bytes`) for the catalog.baseline geometry, Q8_0 with
    // batch 256 and microbatch 64, from the metadata only. The start hashes
    // the whole model, derives the peak again and refuses a lower estimate.
    let memory = model_memory(selection()?, inputs.context, deadline, cancel)?;
    let card = (host.card)(&memory)?;
    let required_host_bytes = memory.required_host(card.is_some()).ok_or("reference_estimate_unavailable")?;
    // No extra RAM or disk reserve (autotune.py:52 `--extra-reserve-gib` 0);
    // the core floors apply (max(8 GiB, 15 % of RAM), `MIN_DISK_RESERVE`).
    let policy = CpuReferenceSafety::new(0, Duration::from_secs(2)).map_err(|_| "reference_budget_invalid")?;
    // Said before a large model is read; the watch at the start decides.
    if (host.ram)().and_then(|ram| policy.peak_shortfall(&ram, required_host_bytes, Instant::now())) == Some(true) {
        return Err("reference_memory_insufficient");
    }
    let cpus = (host.cpus)().ok_or("reference_cpu_reserve_unavailable")?;
    let all = u32::try_from(cpus.all.len()).map_err(|_| "reference_cpu_reserve_unavailable")?;
    // catalog.baseline (catalog.py:373): physical cores, every CPU, 256/64.
    // The other settings differ from it only in thread counts, so the memory
    // estimate above holds for each of them.
    let settings = thread_settings::candidates(cpus.physical, all);
    let threads = *settings.get(inputs.setting).ok_or("reference_request_invalid")?;
    let config = CpuReferenceConfig { threads: threads.generation, threads_batch: threads.prompt, batch: 256, ubatch: 64, precision: KV.0, context: inputs.context, card };
    // catalog.norm caps both thread counts at the affinity's CPUs (catalog.py:379).
    let plan = runtime.plan_cpu(selection()?, config, all).map_err(runtime_code)?;
    let estimate = CpuAllocationEstimate { model_sha256: None, runtime_sha256: runtime_identity, config, required_host_bytes };
    // shortcut: the smallest count with a median and spread, not a Python
    // value (v6 runs the triple once); upgrade with a reviewed budget model.
    let workload = Plan::new(MIN_REPETITIONS, KV.1).and_then(|plan| plan.in_context(inputs.context.into())).ok_or("reference_request_invalid")?;
    let planned_units = workload.steps().iter().map(|(_, request)| request.generated_tokens()).sum();
    Ok(Prepared { plan, estimate, policy, cpus, threads, settings: settings.len(), workload, planned_units })
}

/// The memory ceiling is the estimate over the 91 % planning allowance
/// (autotune.allocation_requirement: ceil(host_bytes / 0.91)).
fn memory_ceiling(required_host_bytes: u64) -> Option<u64> {
    Some(required_host_bytes.checked_mul(100)?.div_ceil(91))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_carries_only_the_deadline_and_a_place_in_the_list() {
        let inputs = ReferenceInputs { deadline: Duration::from_secs(60), setting: 2, context: 8_192, card: true };
        let request = inputs.to_json();
        assert_eq!(request, json!({"deadline_ms": 60_000, "setting": 2, "context": 8_192, "card": true}));
        assert_eq!(ReferenceInputs::from_json(&request), Some(inputs));
        assert_eq!(ReferenceInputs::from_json(&json!({"deadline_ms": -1})), None);
        let expected = if autoference_core::INFERENCE_ENABLED {
            Ok(ReferenceInputs { deadline: TimeLimit::RECOMMENDED.deadline(), setting: 0, context: 8_192, card: false })
        } else {
            Err("reference_inference_disabled")
        };
        assert_eq!(ReferenceInputs::for_limit(TimeLimit::RECOMMENDED, 8_192), expected);
    }

    #[test]
    fn the_supervisor_role_refuses_before_its_scope_while_inference_is_off() {
        // No scope, descriptors or runtime are needed: the switch is checked first.
        assert_eq!(supervisor_line(&[], false), json!({"refused": "reference_inference_disabled"}));
        assert!(REASONS.contains(&"reference_inference_disabled"));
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
        let result = json!({"result":{"placement":"affinity","threads":[14,28],"standard_threads":[14,28],"settings":3,"card":false,"context":8192,"runtime_identity":hex,"model_sha256":hex,
            "measurement":{"schema":MANIFEST_SCHEMA},"path":"/var/lib/someone/model.gguf"}});
        let (Some(Ok(projected)), _) = read(&format!("{result}\n")) else { panic!() };
        assert_eq!(projected["isolation_weaker"], true);
        assert!(projected.get("path").is_none() && !projected.to_string().contains("/var/"));
        assert_eq!(projected["standard_threads"], json!([14, 28]));
        for invalid in [Value::Null, json!([0, 1]), json!([2, 1]), json!([1, 65537]), json!([1, 2, 3])] {
            let mut wrong = result.clone();
            wrong["result"]["standard_threads"] = invalid;
            assert_eq!(read(&format!("{wrong}\n")).0, Some(Err("reference_supervisor_failed")));
        }
        let mut wrong = result.clone();
        wrong["result"]["placement"] = json!("none");
        assert_eq!(read(&format!("{wrong}\n")).0, Some(Err("reference_supervisor_failed")));
        // Only the repetition manifest passes as the measurement.
        wrong = result.clone();
        wrong["result"]["measurement"] = json!({"wall": 1.0});
        assert_eq!(read(&format!("{wrong}\n")).0, Some(Err("reference_supervisor_failed")));
        for code in REASONS {
            assert!(!code.contains('/') && code.len() < 48, "{code}");
        }
    }
}
