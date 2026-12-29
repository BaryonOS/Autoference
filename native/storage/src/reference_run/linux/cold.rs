//! Closed v1 request for the CPU-only, all-reserved-work-CPUs path.
//! Only a digest of the local placement crosses the child pipe.
use super::{run_request, CpuReserve, Handover, ReferenceInputs};
use crate::screen_record::session::{CpuCell, PhaseRun};
use autoference_core::{
    digest, historical_learning::compatible::CpuArtifacts,
    research_selection::fidelity::{quality_complete, ColdSample},
    runtime::{CpuReferenceConfig, KvPrecision, REFERENCE_CONTEXT},
    v6_workload::{required_requests, Phase},
};
use serde_json::{json, Value};
use std::{path::Path, sync::atomic::{AtomicBool, Ordering}};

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
    if cell.expected.context_capacity != u64::from(REFERENCE_CONTEXT) || cell.expected.kv_precision != "q8_0"
        || cell.selected.is_empty() || cell.config.as_object().map(|m| m.len()) != Some(7) {
        return Err(INVALID);
    }
    let name = match phase { Phase::Screen => "screen", Phase::Final => "final", _ => return Err(INVALID) };
    let mut request = inputs.to_json();
    request["cold_v1"] = json!({"phase":name,"config":cell.config,
        "placement":digest(&json!(cell.selected)).ok_or(INVALID)?,
        "model":cell.expected.model_sha256,"binary":cell.expected.binary_sha256});
    Binding::parse(&request["cold_v1"], inputs)?;
    if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    let reply = run_request(program, handover, &request, cancel, progress)?;
    // Only the installed application's own authorized supervisor can produce
    // eligible evidence. External test programs remain synthetic.
    let synthetic = !autoference_core::INFERENCE_ENABLED || std::env::current_exe().ok().as_deref() != Some(program);
    let measured = decode(phase, &reply, synthetic).ok_or(FAILED)?;
    if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
    Ok(measured)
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
        "guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,"watchdog_returncode":0},
        "evidence":{"context_verified":true,"gpu_placement_verified":true,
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
