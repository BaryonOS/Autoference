//! Closed v1 request for the CPU-only, all-reserved-work-CPUs path.
//! Only a digest of the local placement crosses the child pipe.
use super::{run_request, CpuReserve, Handover, ReferenceInputs};
use crate::screen_record::session::{CpuCell, PhaseRun};
use autoference_core::{
    digest, historical_learning::compatible::CpuArtifacts,
    research_selection::fidelity::{quality_complete, ColdSample, RequestFailure},
    runtime::{CpuReferenceConfig, KvPrecision, REFERENCE_CONTEXT},
    v6_workload::{required_requests, Phase},
};
use serde_json::{json, Value};
use std::{path::Path, time::{Duration, Instant}, sync::atomic::{AtomicBool, Ordering}};

const INVALID: &str = "reference_request_invalid";
const FAILED: &str = "reference_supervisor_failed";

pub(super) struct Binding<'a> {
    pub(super) phase: Phase,
    config: &'a Value,
    expected: CpuArtifacts<'a>,
    placement: &'a str,
}

impl<'a> Binding<'a> {
    pub(super) fn parse(value: &'a Value, inputs: &ReferenceInputs) -> Result<Self, &'static str> {
        if inputs.card || inputs.context != REFERENCE_CONTEXT || value.as_object().map(|m| m.len()) != Some(5) {
            return Err(INVALID);
        }
        let hash = |key: &str| value[key].as_str().filter(|s| s.len() == 64 &&
            s.bytes().all(|c| c.is_ascii_hexdigit())).ok_or(INVALID);
        let phase = match value["phase"].as_str() {
            Some("screen") => Phase::Screen,
            Some("final") => Phase::Final,
            _ => return Err(INVALID),
        };
        let config = &value["config"];
        if config.as_object().map(|m| m.len()) != Some(7) || config["affinity"] != "all"
            || config["gpu_layers"] != 0 || config["kv_offload"] != false
            || config["batch"] != 256 || config["ubatch"] != 64
            || !["threads", "threads_batch"].iter().all(|k| config[*k].as_u64().is_some_and(|n| (1..=65536).contains(&n)))
        { return Err(INVALID); }
        Ok(Self { phase, config, placement: hash("placement")?, expected: CpuArtifacts {
            model_sha256: hash("model")?, binary_sha256: hash("binary")?,
            context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0",
        }})
    }

    pub(super) fn check(&self, cpus: &CpuReserve, config: &CpuReferenceConfig) -> Result<u32, &'static str> {
        if digest(&json!(cpus.all)).as_deref() != Some(self.placement)
            || config.on_card() || config.precision != KvPrecision::Q8_0 || config.context != REFERENCE_CONTEXT
            || self.config["batch"] != config.batch || self.config["ubatch"] != config.ubatch
            || self.config["threads"] != config.threads || self.config["threads_batch"] != config.threads_batch
        { return Err(INVALID); }
        Ok(required_requests(self.phase).iter().map(|r| r.generated_tokens()).sum())
    }

    pub(super) fn cell<'b>(&'b self, selected: &'b [u32]) -> CpuCell<'b> {
        CpuCell { expected: &self.expected, config: self.config, selected }
    }
}

/// Pass the same authorized application executable and open handles used for
/// run_supervised. A refusal supplies no usable samples or cleanup receipt.
pub fn run_supervised_cold(
    program: &Path, handover: Handover, inputs: &ReferenceInputs, cell: CpuCell<'_>, phase: Phase,
    cancel: &AtomicBool, progress: impl FnMut(u32, u32),
) -> Result<PhaseRun, &'static str> {
    run_until(program, handover, (inputs, None, None), cell, phase, cancel, progress)
}

/// Launch for Session::next_placed_phase or Session::final_placed_phase.
/// Keep the refusal available to the caller without turning an uncertain
/// teardown into permission to continue the search.
pub fn supervised_cpu_launch<'a>(
    program: &'a Path, handover: Handover<'a>, inputs: &'a ReferenceInputs,
    expected: &'a CpuArtifacts<'a>, cancel: &'a AtomicBool,
    progress: impl FnMut(u32, u32) + 'a, refusal: &'a mut Option<&'static str>,
) -> impl FnOnce(&Value, &[u32], Phase, Instant) -> PhaseRun + 'a {
    *refusal = None;
    move |config, selected, phase, end| {
        let cell = CpuCell { expected, config, selected };
        run_until(program, handover, (inputs, Some(end), None), cell, phase, cancel, progress)
            .unwrap_or_else(|reason| {
                *refusal = Some(reason);
                PhaseRun { samples: Err(RequestFailure::Aborted), cleanup_confirmed: false, report: None }
            })
    }
}

// The parent and its delegated child share CLOCK_MONOTONIC. Only their
// local request carries this cutoff. Instant has no portable wire format.
fn monotonic() -> Result<Duration, &'static str> {
    use rustix::time::{clock_gettime, ClockId};
    clock_gettime(ClockId::Monotonic).try_into().map_err(|_| INVALID)
}

fn cutoff_ns(end: Instant) -> Result<u64, &'static str> {
    // Read the shared clock first in the parent and last in the child.
    // Time between readings can only shorten the reservation.
    let base = monotonic()?;
    let left = end.checked_duration_since(Instant::now()).ok_or("reference_deadline")?;
    let cutoff = base.checked_add(left).ok_or(INVALID)?;
    u64::try_from(cutoff.as_nanos()).map_err(|_| INVALID)
}

pub(super) fn remaining(request: &Value, ceiling: Duration) -> Result<Duration, &'static str> {
    let end = Duration::from_nanos(request["cutoff_ns"].as_u64().ok_or(INVALID)?);
    let left = end.saturating_sub(monotonic()?).min(ceiling);
    if left.is_zero() { return Err("reference_deadline"); }
    Ok(left)
}

impl crate::reference_run::ReferenceSelection {
    pub(crate) fn selected_cold(&self, program: &Path, handover: Handover, setting: usize,
        cell: CpuCell<'_>, (phase, end): (Phase, Instant), cancel: &AtomicBool,
    ) -> Result<PhaseRun, &'static str> {
        let inputs = ReferenceInputs { setting, card: false, context: REFERENCE_CONTEXT,
            deadline: end.saturating_duration_since(Instant::now()) };
        run_until(program, handover, (&inputs, Some(end), Some(self)), cell, phase, cancel, |_, _| {})
    }
}

fn run_until(
    program: &Path, handover: Handover, (inputs, reservation, selection): (&ReferenceInputs, Option<Instant>, Option<&crate::reference_run::ReferenceSelection>),
    cell: CpuCell<'_>, phase: Phase, cancel: &AtomicBool, progress: impl FnMut(u32, u32),
) -> Result<PhaseRun, &'static str> {
    let now = Instant::now();
    let limit = now.checked_add(inputs.deadline).ok_or(INVALID)?;
    let end = reservation.map_or(limit, |deadline| deadline.min(limit));
    if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    if end <= now { return Err("reference_deadline"); }
    if cell.expected.context_capacity != u64::from(REFERENCE_CONTEXT) || cell.expected.kv_precision != "q8_0"
        || cell.selected.is_empty() || cell.config.as_object().map(|m| m.len()) != Some(7) {
        return Err(INVALID);
    }
    let name = match phase { Phase::Screen => "screen", Phase::Final => "final", _ => return Err(INVALID) };
    let mut request = inputs.to_json();
    if let Some(selected) = selection {
        request["selection"] = json!({"model":selected.model_sha256,"runtime":selected.runtime_identity});
    }
    request["cutoff_ns"] = json!(cutoff_ns(end)?);
    request["cold_v1"] = json!({"phase":name,"config":cell.config,
        "placement":digest(&json!(cell.selected)).ok_or(INVALID)?,
        "model":cell.expected.model_sha256,"binary":cell.expected.binary_sha256});
    Binding::parse(&request["cold_v1"], inputs)?;
    if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    let reply = run_request(program, handover, request, Some(end), cancel, progress);
    finish_reply(reply, program, phase, cancel, end)
}

fn finish_reply(reply: Result<Value, &'static str>, program: &Path, phase: Phase,
    cancel: &AtomicBool, end: Instant) -> Result<PhaseRun, &'static str> {
    // Refusals, especially unconfirmed teardown, survive concurrent stops.
    // Closing stdin at the deadline looks like cancellation to the child.
    if matches!(reply, Err("reference_cancelled")) && !cancel.load(Ordering::Acquire) && Instant::now() >= end {
        return Err("reference_deadline");
    }
    let reply = reply?;
    // Only the installed application's own authorized supervisor can produce
    // eligible evidence. External test programs remain synthetic.
    let synthetic = !autoference_core::INFERENCE_ENABLED || std::env::current_exe().ok().as_deref() != Some(program);
    let measured = if reply.get("cancelled").is_some() {
        if !reply["cold_v1"].is_object() || reply["cancelled"] != true
            || reply.as_object().map(|o| o.len()) != Some(2) { return Err(FAILED); }
        None
    } else {
        Some(decode(phase, &reply, synthetic).ok_or(FAILED)?)
    };
    if cancel.load(Ordering::Acquire) {
        return Ok(PhaseRun { samples: Err(RequestFailure::Aborted), cleanup_confirmed: true,
            report: Some(json!({"synthetic":synthetic,"guard":stopped_guard()})) });
    }
    if Instant::now() >= end { return Err("reference_deadline"); }
    measured.ok_or(FAILED)
}

fn stopped_guard() -> Value {
    json!({"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,"watchdog_returncode":0})
}

// Called only after drive checked the exact binding, EOF, exit and cancellation.
// The child sends measurements only after cache, placement and teardown checks.
fn decode(phase: Phase, reply: &Value, synthetic: bool) -> Option<PhaseRun> {
    let placement = reply["placement"].as_str().filter(|p| matches!(*p, "cpuset" | "affinity"))?;
    let measurement = &reply["measurement"];
    let records = measurement["samples"].as_array()?;
    let required = required_requests(phase);
    if records.len() != required.len() { return None; }
    let samples = required.into_iter().zip(records).map(|(r, v)|
        ColdSample::from_supervisor_record(r, v.clone()).ok()).collect::<Option<Vec<_>>>()?;
    let quality = measurement["quality"].as_array()?;
    let mut report = json!({"source":"autoference", "synthetic":synthetic,
        "physical_execution_started":!synthetic,
        "placement":placement, "isolation_weaker":placement != "cpuset",
        "guard":stopped_guard(),
        "evidence":{"placement":placement,"isolation_weaker":placement != "cpuset",
            "context_verified":true,"gpu_placement_verified":true,
            "kv_precision_log_evidence":true,"kv_placement_verified":true}});
    if phase == Phase::Final {
        if !quality_complete(&json!({"data":{"quality":quality}}))
            || quality.iter().any(|item| item.as_object().map(|o| o.len()) != Some(2)) { return None; }
        report["quality"] = Value::Array(quality.clone());
    } else if !quality.is_empty() { return None; }
    Some(PhaseRun { samples: Ok(samples), cleanup_confirmed: true, report: Some(report) })
}

#[test]
fn only_the_supervisors_actual_cpu_plan_can_start_the_phase() {
    let inputs = ReferenceInputs { deadline: std::time::Duration::from_secs(60), setting: 0,
        context: REFERENCE_CONTEXT, card: false };
    let cpus = CpuReserve { all: vec![1, 2, 3], reserved: vec![0], physical: 3 };
    let config = CpuReferenceConfig { threads: 2, threads_batch: 3, batch: 256, ubatch: 64,
        precision: KvPrecision::Q8_0, context: REFERENCE_CONTEXT, card: None };
    let mut request = json!({"phase":"screen","placement":digest(&json!(cpus.all)),
        "model":"a".repeat(64),"binary":"b".repeat(64),
        "config":{"threads":2,"threads_batch":3,"affinity":"all","batch":256,"ubatch":64,
                  "gpu_layers":0,"kv_offload":false}});
    let check = |value: &Value| Binding::parse(value, &inputs)?.check(&cpus, &config);
    assert!(check(&request).is_ok());
    let binding = Binding::parse(&request, &inputs).unwrap();
    for other in [
        CpuReferenceConfig { batch: 128, ..config },
        CpuReferenceConfig { ubatch: 128, ..config },
        CpuReferenceConfig { precision: KvPrecision::F16, ..config },
        CpuReferenceConfig { context: 4096, ..config },
    ] {
        assert_eq!(binding.check(&cpus, &other), Err(INVALID));
    }
    request["config"]["threads"] = json!(1);
    assert_eq!(check(&request), Err(INVALID));
    request["config"]["threads"] = json!(2);
    request["placement"] = json!(digest(&json!([0, 2, 3])));
    assert_eq!(check(&request), Err(INVALID));
}

#[test]
fn a_stop_receipt_is_bound_to_the_cancelled_request_and_carries_no_result() {
    super::isolated_pipe_test("reference_run::linux::cold::a_stop_receipt_is_bound_to_the_cancelled_request_and_carries_no_result",
        check_stop_receipt);
}

#[cfg(test)]
fn check_stop_receipt() {
    use std::process::{Command, Stdio};
    let mut request = ReferenceInputs { deadline: Duration::from_secs(60), setting: 0,
        context: REFERENCE_CONTEXT, card: false }.to_json();
    request["cold_v1"] = json!({"phase":"screen"});
    let receipt = json!({"cold_v1":request["cold_v1"],"cancelled":true});
    for (response, tail, exit) in [
        (receipt.clone(), "", "0"),
        (receipt.clone(), "x", "0"),
        (receipt.clone(), "", "1"),
        (json!({"cold_v1":{"phase":"final"},"cancelled":true}), "", "0"),
        (json!({"cold_v1":request["cold_v1"],"cancelled":true,"measurement":{}}), "", "0"),
    ] {
        let mut child = Command::new("/bin/sh").env_clear()
            .args(["-c", r#"read -r request && printf '%s\n%s' "$1" "$2"; exit "$3""#, "fixture"])
            .arg(json!({"result":response}).to_string()).arg(tail).arg(exit)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let cancel = AtomicBool::new(true);
        let end = Instant::now() + Duration::from_secs(10);
        let (reply, _) = super::drive_until(&mut child, &request, &cancel, &mut |_, _| {}, Some(end));
        let finish = |reply, stop| finish_reply(reply, Path::new("/unused"), Phase::Screen, stop, end);
        let measured = finish(reply.unwrap(), &cancel);
        if response == receipt && tail.is_empty() && exit == "0" {
            let run = measured.unwrap();
            assert!(matches!(run.samples, Err(RequestFailure::Aborted)));
            assert!(run.cleanup_confirmed);
            let report = run.report.unwrap();
            assert_eq!(report["synthetic"], true);
            assert!(report.get("measurement").is_none());
            assert!(finish(Ok(receipt.clone()), &AtomicBool::new(false)).is_err());
        } else {
            assert!(measured.is_err());
        }
    }
}

#[test]
fn teardown_refusal_survives_deadline_and_cancellation() {
    for stopped in [false, true] {
        let reply = finish_reply(Err("reference_teardown_failed"), Path::new("/unused"),
            Phase::Screen, &AtomicBool::new(stopped), Instant::now());
        assert_eq!(reply.err(), Some("reference_teardown_failed"));
    }
}

#[test]
fn an_expired_reservation_closes_the_pipe_without_sending_a_request() {
    use std::process::{Command, Stdio};
    let mut child = Command::new("/bin/sh").env_clear()
        .args(["-c", "if read -r request; then exit 1; fi"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let result = super::drive_until(&mut child, &json!({}), &AtomicBool::new(false),
        &mut |_, _| panic!("no request"), Some(Instant::now()));
    assert_eq!(result, (None, true));
}

#[test]
fn the_deadline_closes_a_running_request_without_setting_user_cancel() {
    use std::{process::{Command, Stdio}, time::Duration};
    let mut child = Command::new("/bin/sh").env_clear()
        .args(["-c", r#"read -r request || exit 1
            read -r until_eof
            printf '%s\n' '{"refused":"reference_cancelled"}'"#])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let request = ReferenceInputs { deadline: Duration::from_secs(60), setting: 0,
        context: REFERENCE_CONTEXT, card: false };
    let cancel = AtomicBool::new(false);
    let end = Instant::now() + Duration::from_millis(250);
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let (reply, clean) = std::thread::scope(|scope| {
        let stop = &cancel;
        scope.spawn(move || {
            if wait.recv_timeout(Duration::from_secs(5)).is_err() {
                stop.store(true, Ordering::Release);
            }
        });
        let result = super::drive_until(&mut child, &request.to_json(), &cancel, &mut |_, _| {}, Some(end));
        let _ = done.send(());
        result
    });
    assert!(clean && !cancel.load(Ordering::Acquire));
    assert_eq!(finish_reply(reply.unwrap(), Path::new("/unused"), Phase::Screen, &cancel, end).err(),
        Some("reference_deadline"));
}

#[test]
fn the_child_cannot_restart_the_reservation_after_scope_startup() {
    let ceiling = Duration::from_secs(60);
    let end = Instant::now() + ceiling;
    let request = json!({"cutoff_ns":cutoff_ns(end).unwrap()});
    let start = Instant::now();
    assert!(start + remaining(&request, ceiling).unwrap() <= end);
    assert_eq!(remaining(&request, Duration::from_secs(1)), Ok(Duration::from_secs(1)));
    assert_eq!(remaining(&json!({"cutoff_ns":0}), ceiling), Err("reference_deadline"));
    assert_eq!(remaining(&json!({}), ceiling), Err(INVALID));
}
