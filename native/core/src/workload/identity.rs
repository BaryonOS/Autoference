//! W04.1 local scenario-content references and metric-unit declarations.
//! This is neither a comparison-context/cell key nor empirical admission.
//! Only structurally validated scenario fields are projected; no host or model data.

use super::{Arrival, Backend, DeclaredEnvironment, Domain, Locality, Metric, OutputCheck,
    ScenarioFamily, ValidatedScenario, Workload};
use serde_json::{json, Value};

pub const SCENARIO_CONTENT_SCHEMA: &str = "workload-scenario-content-v1";
pub const METRIC_SCHEMA: &str = "workload-phase-metric-v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MetricReference {
    pub schema: &'static str,
    pub phase_index: usize,
    pub workload: &'static str,
    pub generator_version: u16,
    pub metric: &'static str,
    pub unit: &'static str,
}

// Explicit vocabulary. Future registry variants must be reviewed before receiving
// stable identifiers; they abstain rather than inheriting an unrelated identity.
#[allow(unreachable_patterns)]
pub fn workload_id(value: Workload) -> Option<&'static str> {
    Some(match value {
        Workload::CpuInteger => "cpu-integer",
        Workload::CacheAccess => "cache-access",
        Workload::MemoryAccess => "memory-access",
        Workload::Wakeup => "wakeup",
        Workload::IpcEcho => "ipc-echo",
        Workload::Responsiveness => "responsiveness",
        Workload::InferenceV6 => "inference-v6",
        Workload::OfficeLayout => "office-layout",
        Workload::BrowserLayout => "browser-layout",
        Workload::BrowserImageDecode => "browser-image-decode",
        Workload::DevelopmentCompileLink => "development-compile-link",
        Workload::MediaFrameComposite => "media-frame-composite",
        Workload::GameSimulation => "game-simulation",
        Workload::MediaAssetChunk => "media-asset-chunk",
        Workload::AudioBlock => "audio-block",
        Workload::VideoLuma => "video-luma",
        Workload::StorageScratchFixture => "storage-scratch-fixture",
        Workload::LoopbackMessageFixture => "loopback-message-fixture",
        Workload::IdleWindowFixture => "idle-window-fixture",
        Workload::BackgroundDutyFixture => "background-duty-fixture",
        Workload::SustainedDutyFixture => "sustained-duty-fixture",
        _ => return None,
    })
}

#[allow(unreachable_patterns)]
fn domain_id(value: Domain) -> Option<&'static str> {
    Some(match value {
        Domain::Cpu => "cpu-compute",
        Domain::Cache => "cache",
        Domain::Memory => "memory",
        Domain::Scheduling => "scheduling",
        Domain::Ipc => "ipc",
        Domain::Responsiveness => "responsiveness",
        Domain::AiInference => "ai-inference",
        Domain::OfficeProductivity => "office-productivity",
        Domain::BrowserLike => "browser-like",
        Domain::Development => "development",
        Domain::Gaming => "gaming",
        Domain::Graphics => "graphics",
        Domain::Media => "media",
        Domain::Storage => "storage",
        Domain::Networking => "networking",
        Domain::IdleBackground => "idle-background",
        _ => return None,
    })
}

#[allow(unreachable_patterns)]
fn family_id(value: ScenarioFamily) -> Option<&'static str> {
    Some(match value {
        ScenarioFamily::Component => "component",
        ScenarioFamily::Scheduling => "scheduling",
        ScenarioFamily::Inference => "inference",
        ScenarioFamily::Mixed => "mixed",
        ScenarioFamily::Office => "office",
        ScenarioFamily::Browser => "browser",
        ScenarioFamily::Development => "development",
        ScenarioFamily::GamingGraphics => "gaming-graphics",
        ScenarioFamily::Media => "media",
        ScenarioFamily::StorageNetworking => "storage-networking",
        ScenarioFamily::IdleBackground => "idle-background",
        _ => return None,
    })
}

#[allow(unreachable_patterns)]
fn backend_id(value: Backend) -> Option<&'static str> {
    Some(match value {
        Backend::PortableGenerated => "portable-generated",
        Backend::ExistingInferenceV6 => "existing-inference-v6",
        Backend::HeadlessMediaFixture => "headless-media-fixture",
        Backend::HeadlessIoFixture => "headless-io-fixture",
        _ => return None,
    })
}

#[allow(unreachable_patterns)]
fn output_id(value: OutputCheck) -> Option<&'static str> {
    Some(match value {
        OutputCheck::IntegerTransform => "integer-transform",
        OutputCheck::MemoryReadback => "memory-readback",
        OutputCheck::ReleaseToken => "release-token",
        OutputCheck::IpcEcho => "ipc-echo",
        OutputCheck::ExistingInferenceQualityGate => "existing-inference-quality-gate",
        OutputCheck::GeneratedProxyChecksum => "generated-proxy-checksum",
        OutputCheck::GeneratedScratchReadback => "generated-scratch-readback",
        OutputCheck::GeneratedMessageIntegrity => "generated-message-integrity",
        OutputCheck::GeneratedDutyWindow => "generated-duty-window",
        _ => return None,
    })
}

#[allow(unreachable_patterns)]
pub(crate) fn metric_id(value: Metric) -> Option<(&'static str, &'static str)> {
    Some(match value {
        Metric::CorrectWork => ("correct-work", "work_units"),
        Metric::ElapsedNs => ("elapsed", "nanoseconds"),
        Metric::CorrectWorkPerSecond => ("correct-work-rate", "work_units_per_second"),
        Metric::BytesPerSecond => ("byte-rate", "bytes_per_second"),
        Metric::AccessLatencyNs => ("access-latency", "nanoseconds"),
        Metric::ReleaseToRunNs => ("release-to-run", "nanoseconds"),
        Metric::RoundTripNs => ("round-trip", "nanoseconds"),
        Metric::DeadlineMisses => ("deadline-misses", "count"),
        Metric::PrefillTokensPerSecond => ("prefill-token-rate", "prompt_tokens_per_second"),
        Metric::DecodeTokensPerSecond => ("decode-token-rate", "generated_tokens_per_second"),
        Metric::CompletionLatencyNs => ("completion-latency", "nanoseconds"),
        Metric::DroppedUnits => ("dropped-units", "count"),
        _ => return None,
    })
}

/// A declaration, not an observed metric or objective/qualification identity.
/// Work-unit meaning remains bound to the exact workload and generator.
pub fn phase_metric(plan: &ValidatedScenario, phase_index: usize, metric: Metric) -> Option<MetricReference> {
    let phase = plan.manifest().phases.get(phase_index)?;
    let def = phase.workload.definition();
    if !def.metrics.contains(&metric) { return None; }
    let (metric, unit) = metric_id(metric)?;
    Some(MetricReference { schema: METRIC_SCHEMA, phase_index,
        workload: workload_id(phase.workload)?, generator_version: phase.generator_version,
        metric, unit })
}

/// Exact declared scenario content, not a scientific compatibility identity.
/// All u64 fields use canonical unsigned decimal strings to preserve the full
/// range across Rust, Python and JavaScript. Smaller integer fields remain JSON
/// integers. Ordered phases are significant; neutral variant fields are absent.
pub fn scenario_content(plan: &ValidatedScenario) -> Option<Value> {
    let scenario = plan.manifest();
    let mut phases = Vec::with_capacity(scenario.phases.len());
    let mut inference_extension_required = false;
    for phase in &scenario.phases {
        let def = phase.workload.definition();
        inference_extension_required |= def.domain == Domain::AiInference;
        let locality = match phase.locality {
            Locality::None => json!({"kind":"none"}),
            Locality::Sequential => json!({"kind":"sequential"}),
            Locality::Strided { words } => json!({"kind":"strided","stride_words":words}),
            Locality::Scattered => json!({"kind":"scattered"}),
        };
        let arrival = match phase.arrival {
            Arrival::FixedWork => json!({"kind":"fixed-work"}),
            Arrival::FixedTime => json!({"kind":"fixed-time"}),
            Arrival::Periodic { period_ms, deadline_ms } => json!({
                "kind":"periodic","period_ms":period_ms.to_string(),"deadline_ms":deadline_ms.to_string()
            }),
        };
        phases.push(json!({
            "domain": domain_id(def.domain)?,
            "workload": workload_id(phase.workload)?,
            "generator_version": phase.generator_version,
            "backend": backend_id(def.backend)?,
            "output_check": output_id(def.output_check)?,
            "depends_on": &phase.depends_on,
            "start_ms": phase.start_ms.to_string(),
            "duration_ms": phase.duration_ms.to_string(),
            "max_units": phase.max_units,
            "workers": phase.workers,
            "working_set_bytes": phase.working_set_bytes.to_string(),
            "locality": locality,
            "arrival": arrival,
        }));
    }
    let environment_intent = match scenario.environment {
        DeclaredEnvironment::SoftwareFixture => "software-fixture",
        DeclaredEnvironment::VirtualMachine => "virtual-machine",
        DeclaredEnvironment::BareMetal => "bare-metal",
    };
    Some(json!({
        "schema": SCENARIO_CONTENT_SCHEMA,
        "scenario_version": scenario.version,
        "family": family_id(scenario.family)?,
        "seed": scenario.seed.to_string(),
        "replicate": scenario.replicate,
        "environment_intent": environment_intent,
        "warmup_ms": scenario.warmup_ms.to_string(),
        "cooldown_ms": scenario.cooldown_ms.to_string(),
        "inference_extension_required": inference_extension_required,
        "phases": phases,
        "envelope": {
            "max_elapsed_ms": scenario.envelope.max_elapsed_ms.to_string(),
            "max_workers": scenario.envelope.max_workers,
            "max_working_set_bytes": scenario.envelope.max_working_set_bytes.to_string(),
            "max_work_units": scenario.envelope.max_work_units.to_string()
        }
    }))
}

/// Content address only. Use existing F canonical JSON and SHA-256; no second
/// hash implementation, no device identifier, and no authority to publish.
pub fn scenario_content_reference(plan: &ValidatedScenario) -> Option<String> {
    autoference_contracts::digest(&scenario_content(plan)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::{Envelope, Phase, Scenario, SCENARIO_VERSION};

    fn phase(workload: Workload) -> Phase {
        Phase { workload, generator_version: workload.definition().generator_version, depends_on: vec![], start_ms: 0,
            duration_ms: 20, max_units: 4, workers: 1, working_set_bytes: 0,
            locality: Locality::None, arrival: Arrival::FixedWork }
    }

    fn scenario() -> Scenario {
        Scenario { version: SCENARIO_VERSION, family: ScenarioFamily::Component,
            seed: u64::MAX, replicate: 0, environment: DeclaredEnvironment::SoftwareFixture,
            warmup_ms: 2, cooldown_ms: 3, phases: vec![phase(Workload::CpuInteger)],
            envelope: Envelope { max_elapsed_ms: 100, max_workers: 2,
                max_working_set_bytes: 64, max_work_units: 16 } }
    }

    #[test]
    fn actual_validated_manifest_matches_shared_golden_vector() {
        let plan = scenario().validate().unwrap();
        let vector: Value = serde_json::from_str(include_str!("../../tests/fixtures/w04_1_validated_scenario_content.json")).unwrap();
        assert_eq!(vector["kind"], "software-fixture");
        assert_eq!(scenario_content(&plan).unwrap(), vector["content"]);
        assert_eq!(scenario_content_reference(&plan).as_deref(), vector["sha256"].as_str());
        assert_eq!(scenario_content_reference(&plan), scenario_content_reference(&plan.clone()));
    }

    #[test]
    fn exact_reference_includes_seeds_repeats_environment_limits_and_ordered_graph() {
        let s = scenario();
        let reference = scenario_content_reference(&s.clone().validate().unwrap()).unwrap();
        let mut variants = Vec::new();
        let mut v = s.clone(); v.seed -= 1; variants.push(v);
        let mut v = s.clone(); v.replicate = 1; variants.push(v);
        let mut v = s.clone(); v.environment = DeclaredEnvironment::VirtualMachine; variants.push(v);
        let mut v = s.clone(); v.warmup_ms += 1; variants.push(v);
        let mut v = s.clone(); v.envelope.max_work_units += 1; variants.push(v);
        for v in variants {
            assert_ne!(scenario_content_reference(&v.validate().unwrap()).unwrap(), reference);
        }
        let mut graph = s.clone();
        let mut next = phase(Workload::CpuInteger); next.start_ms = 20;
        graph.phases.push(next);
        let independent = scenario_content_reference(&graph.clone().validate().unwrap()).unwrap();
        graph.phases[1].depends_on = vec![0];
        let dependent = scenario_content_reference(&graph.validate().unwrap()).unwrap();
        assert_ne!(independent, dependent);
    }

    #[test]
    fn metric_units_require_phase_applicability_and_preserve_inference_boundary() {
        let plan = scenario().validate().unwrap();
        assert_eq!(phase_metric(&plan, 0, Metric::ElapsedNs).unwrap().unit, "nanoseconds");
        assert_eq!(phase_metric(&plan, 0, Metric::CorrectWorkPerSecond).unwrap().unit, "work_units_per_second");
        assert!(phase_metric(&plan, 0, Metric::DecodeTokensPerSecond).is_none());
        assert!(phase_metric(&plan, 1, Metric::ElapsedNs).is_none());
        let mut s = scenario(); s.family = ScenarioFamily::Inference;
        s.phases = vec![phase(Workload::InferenceV6)];
        let ai = s.validate().unwrap();
        assert_eq!(scenario_content(&ai).unwrap()["inference_extension_required"], true);
        let prefill = phase_metric(&ai, 0, Metric::PrefillTokensPerSecond).unwrap();
        let decode = phase_metric(&ai, 0, Metric::DecodeTokensPerSecond).unwrap();
        assert_ne!(prefill.unit, decode.unit);
        assert!(phase_metric(&ai, 0, Metric::CorrectWork).is_none());
        assert_ne!(scenario_content_reference(&ai), scenario_content_reference(&plan));
        let content = scenario_content(&ai).unwrap();
        assert!(content.get("model").is_none());
        assert!(content.get("context_capacity").is_none());
        assert!(content.get("device_id").is_none());
    }
    #[test]
    fn merged_productivity_variants_have_distinct_content_and_metric_units() {
        let cases = [
            (Workload::OfficeLayout, ScenarioFamily::Office),
            (Workload::BrowserLayout, ScenarioFamily::Browser),
            (Workload::BrowserImageDecode, ScenarioFamily::Browser),
            (Workload::DevelopmentCompileLink, ScenarioFamily::Development),
        ];
        let mut keys = std::collections::BTreeSet::new();
        for (workload, family) in cases {
            let mut s = scenario();
            s.family = family;
            s.phases = vec![phase(workload)];
            s.phases[0].working_set_bytes = crate::workload::productivity::DECLARED_SCRATCH_PER_WORKER;
            s.envelope.max_working_set_bytes = s.phases[0].working_set_bytes;
            let plan = s.validate().unwrap();
            assert!(keys.insert(scenario_content_reference(&plan).unwrap()));
            assert_eq!(phase_metric(&plan, 0, Metric::CompletionLatencyNs).unwrap().unit, "nanoseconds");
            assert!(phase_metric(&plan, 0, Metric::DecodeTokensPerSecond).is_none());
        }
    }

}
