//! W04.1 local IPC experiment-identity fixture.
//! Uses the existing scenario, selector projection, policy and digest contracts.
//! No empirical compatibility, measurement, execution or publication authority.

use super::{identity, policy_fixture::{ControllerDimensions, ExperimentLimits, PolicyHypothesis},
    Arrival, DeclaredEnvironment, Metric, ScenarioFamily, ValidatedScenario, Workload};
use crate::research_selection::{Bounds, Condition, Domain as ParameterDomain, Parameter, Setting, Settings};
use serde_json::{json, Map, Value};

pub mod scheduled;

const CONTEXT_SCHEMA: &str = "local-ipc-experiment-context-fixture-v1";
const CELL_SCHEMA: &str = "local-ipc-experiment-cell-fixture-v1";
const ATTEMPT_SCHEMA: &str = "local-ipc-experiment-attempt-fixture-v1";
const MAX_UNITS: u32 = 256;
const MAX_REPEATS: u32 = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Objective {
    RoundTripMin,
    ElapsedMin,
}

impl Objective {
    fn descriptor(self) -> (&'static str, Metric, &'static str) {
        match self {
            Self::RoundTripMin => ("ipc-roundtrip-min-v1", Metric::RoundTripNs, "minimize"),
            Self::ElapsedMin =>
                ("ipc-elapsed-min-v1", Metric::ElapsedNs, "minimize"),
        }
    }
}

/// Frozen counts of repeated attempts with identical generated inputs.
/// These are not counts of independent devices or scientific justification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RepeatPlan {
    pub reference: u16,
    pub confirmatory: u16,
    pub drift: u16,
}

impl RepeatPlan {
    fn valid(self) -> bool {
        u32::from(self.reference) + u32::from(self.confirmatory) + u32::from(self.drift)
            <= MAX_REPEATS
    }

    fn count(self, purpose: Purpose) -> u16 {
        match purpose {
            Purpose::Exploration => 0,
            Purpose::Reference => self.reference,
            Purpose::Confirmatory => self.confirmatory,
            Purpose::Drift => self.drift,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Exploration,
    Reference,
    Confirmatory,
    Drift,
}

impl Purpose {
    fn label(self) -> &'static str {
        match self {
            Self::Exploration => "exploration",
            Self::Reference => "reference",
            Self::Confirmatory => "confirmatory",
            Self::Drift => "drift",
        }
    }
}

/// Code-owned fixture parameter definition. Do not accept arbitrary setting
/// names, device identifiers, paths, or raw manifests. O's shared projector
/// determines active values; this module does not implement condition logic.
fn batching_domain(max_units: u32) -> Option<ParameterDomain> {
    ParameterDomain::new(vec![
        Parameter { name: "batch_enabled".into(), bounds: Bounds::Boolean, when: vec![] },
        Parameter { name: "batch_units".into(),
            bounds: Bounds::Integer { min: 1, max: i64::from(max_units), step: 1 },
            when: vec![Condition { parameter: "batch_enabled".into(), equals: Setting::Boolean(true) }] },
    ])
}

fn projected_batching(domain: &ParameterDomain, input: &Settings) -> Option<Value> {
    let effective = domain.project(input)?;
    let mut fields = Map::new();
    for (name, value) in effective {
        let v = match (name.as_str(), value) {
            ("batch_enabled", Setting::Boolean(value)) => json!(value),
            ("batch_units", Setting::Integer(value)) => json!(value),
            _ => return None,
        };
        fields.insert(name, v);
    }
    Some(Value::Object(fields))
}

fn dimensions(d: ControllerDimensions) -> Value {
    json!({
        "sample_ms": d.sample_ms.to_string(),
        "threshold_permille": d.threshold_permille,
        "hysteresis_permille": d.hysteresis_permille,
        "minimum_residence_ms": d.minimum_residence_ms.to_string(),
        "max_worker_step": d.max_worker_step,
        "reserved_workers": d.reserved_workers,
        "max_switches": d.max_switches,
        "switch_cost_cap_ms": d.switch_cost_cap_ms.to_string(),
        "settling_cap_ms": d.settling_cap_ms.to_string()
    })
}

fn policy_content(policy: PolicyHypothesis, limits: ExperimentLimits) -> Option<Value> {
    policy.validate(limits).ok()?;
    Some(match policy {
        PolicyHypothesis::Static => json!({"mode":"static"}),
        PolicyHypothesis::Threshold(d) =>
            json!({"mode":"threshold","dimensions":dimensions(d)}),
        PolicyHypothesis::Predictive(d) =>
            json!({"mode":"predictive","dimensions":dimensions(d)}),
    })
}

/// A local fixture comparison context, not a C wire context or O qualification.
/// Only a fixed, model-less IPC scenario is supported in this first adapter.
/// It contains no host, model, device, user, or observed timing information.
pub struct FixtureContext {
    reference: String,
    scenario_reference: String,
    domain: ParameterDomain,
    limits: ExperimentLimits,
    workers: u16,
    repeats: RepeatPlan,
}

impl FixtureContext {
    pub fn new(plan: &ValidatedScenario, objective: Objective, repeats: RepeatPlan,
        limits: ExperimentLimits) -> Option<Self> {
        let s = plan.manifest();
        let phase = s.phases.first()?;
        if s.environment != DeclaredEnvironment::SoftwareFixture
            || s.family != ScenarioFamily::Scheduling || s.replicate != 0
            || s.phases.len() != 1 || phase.workload != Workload::IpcEcho
            || phase.arrival != Arrival::FixedWork || phase.max_units > MAX_UNITS
            || !repeats.valid() || limits.duration_ms != phase.duration_ms
            || limits.max_switches > MAX_REPEATS as u16
            || limits.max_transition_cost_ms > limits.duration_ms
        {
            return None;
        }
        PolicyHypothesis::Static.validate(limits).ok()?;
        if phase.workers > limits.available_workers - limits.minimum_reserved_workers {
            return None;
        }
        let (objective_id, metric, direction) = objective.descriptor();
        let metric = identity::phase_metric(plan, 0, metric)?;
        let scenario_reference = identity::scenario_content_reference(plan)?;
        let context = json!({
            "schema": CONTEXT_SCHEMA,
            "scenario_sha256": &scenario_reference,
            "environment_intent": "software-fixture",
            "domain": "ipc",
            "protocol": "ipc-fixed-work-identity-fixture-v1",
            "parameter_definition": "ipc-batch-fixture-parameters-v1",
            "qualification_definition": "generated-token-echo-identity-fixture-v1",
            "policy_definition": "local-experimental-policy-fixture-v1",
            "objective": { "id": objective_id, "direction": direction,
                "metric_schema": metric.schema, "phase_index": metric.phase_index,
                "workload": metric.workload, "generator_version": metric.generator_version,
                "metric": metric.metric, "unit": metric.unit },
            "repeat_plan": { "reference": repeats.reference,
                "confirmatory": repeats.confirmatory, "drift": repeats.drift,
                "input_mode": "same-generated-input" },
            "declared_policy_limits": {
                "duration_ms": limits.duration_ms.to_string(),
                "available_workers": limits.available_workers,
                "minimum_reserved_workers": limits.minimum_reserved_workers,
                "max_switches": limits.max_switches,
                "max_transition_cost_ms": limits.max_transition_cost_ms.to_string()
            }
        });
        Some(Self { reference: autoference_contracts::digest(&context)?, scenario_reference,
            domain: batching_domain(phase.max_units)?, limits, workers: phase.workers, repeats })
    }

    pub fn reference(&self) -> &str { &self.reference }

    /// The manipulated effective parameters and policy belong to the cell, not
    /// the context. A successful projection is not a permitted actuator.
    pub fn cell(&self, input: &Settings, policy: PolicyHypothesis) -> Option<FixtureCell> {
        let effective = projected_batching(&self.domain, input)?;
        let reserve = match policy {
            PolicyHypothesis::Static => self.limits.minimum_reserved_workers,
            PolicyHypothesis::Threshold(d) | PolicyHypothesis::Predictive(d) => d.reserved_workers,
        };
        let policy = policy_content(policy, self.limits)?;
        if self.workers > self.limits.available_workers - reserve { return None; }
        let cell = json!({ "schema": CELL_SCHEMA, "context_sha256": &self.reference,
            "effective_parameters": effective, "policy": policy });
        Some(FixtureCell { reference: autoference_contracts::digest(&cell)?,
            scenario_reference: self.scenario_reference.clone(), repeats: self.repeats })
    }
}

/// An opaque fixture cell identity; cannot be used as an empirical cell key.
pub struct FixtureCell {
    reference: String,
    scenario_reference: String,
    repeats: RepeatPlan,
}

impl FixtureCell {
    pub fn reference(&self) -> &str { &self.reference }

    /// Exploration uses ordinal zero. Other purposes must use positive,
    /// predeclared ordinals. All repeat attempts keep the same generated input.
    pub fn attempt(&self, purpose: Purpose, ordinal: u16) -> Option<String> {
        match purpose {
            Purpose::Exploration if ordinal == 0 => {},
            Purpose::Exploration => return None,
            _ if ordinal > 0 && ordinal <= self.repeats.count(purpose) => {},
            _ => return None,
        }
        autoference_contracts::digest(&json!({
            "schema": ATTEMPT_SCHEMA, "cell_sha256": &self.reference,
            "scenario_content_sha256": &self.scenario_reference,
            "purpose": purpose.label(), "ordinal": ordinal
        }))
    }

    /// Check the exact supplied declaration against the frozen input before
    /// deriving an attempt reference. No digest is accepted from a caller.
    /// A matching declaration is not evidence that an attempt executed.
    pub fn attempt_for(&self, plan: &ValidatedScenario, purpose: Purpose,
        ordinal: u16) -> Option<String> {
        if identity::scenario_content_reference(plan)?.as_str() != self.scenario_reference.as_str() {
            return None;
        }
        self.attempt(purpose, ordinal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::{Envelope, Locality, Phase, Scenario, SCENARIO_VERSION};

    fn scenario() -> Scenario {
        Scenario { version: SCENARIO_VERSION, family: ScenarioFamily::Scheduling,
            seed: u64::MAX, replicate: 0, environment: DeclaredEnvironment::SoftwareFixture,
            warmup_ms: 0, cooldown_ms: 0, phases: vec![Phase { workload: Workload::IpcEcho,
                generator_version: 1, depends_on: vec![], start_ms: 0, duration_ms: 200,
                max_units: 16, workers: 2, working_set_bytes: 64, locality: Locality::None,
                arrival: Arrival::FixedWork }],
            envelope: Envelope { max_elapsed_ms: 200, max_workers: 8,
                max_working_set_bytes: 64, max_work_units: 16 } }
    }

    fn limits() -> ExperimentLimits {
        ExperimentLimits { duration_ms: 200, available_workers: 8,
            minimum_reserved_workers: 2, max_switches: 3, max_transition_cost_ms: 30 }
    }

    fn repeats() -> RepeatPlan {
        RepeatPlan { reference: 1, confirmatory: 2, drift: 1 }
    }

    fn settings(enabled: bool, units: Option<i64>) -> Settings {
        let mut result = Settings::new();
        result.insert("batch_enabled".into(), Setting::Boolean(enabled));
        if let Some(value) = units { result.insert("batch_units".into(), Setting::Integer(value)); }
        result
    }

    fn adaptive() -> ControllerDimensions {
        ControllerDimensions { sample_ms: 10, threshold_permille: 600, hysteresis_permille: 100,
            minimum_residence_ms: 50, max_worker_step: 2, reserved_workers: 2,
            max_switches: 3, switch_cost_cap_ms: 2, settling_cap_ms: 8 }
    }

    #[test]
    fn neutral_parameters_deduplicate_but_active_axes_do_not() {
        let plan = scenario().validate().unwrap();
        let ctx = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap();
        let a = ctx.cell(&settings(false, None), PolicyHypothesis::Static).unwrap();
        let neutral = ctx.cell(&settings(false, Some(99)), PolicyHypothesis::Static).unwrap();
        assert_eq!(a.reference(), neutral.reference());
        let enabled = ctx.cell(&settings(true, Some(4)), PolicyHypothesis::Static).unwrap();
        let larger = ctx.cell(&settings(true, Some(8)), PolicyHypothesis::Static).unwrap();
        assert_ne!(a.reference(), enabled.reference());
        assert_ne!(enabled.reference(), larger.reference());
        assert!(ctx.cell(&settings(true, None), PolicyHypothesis::Static).is_none());
        assert!(ctx.cell(&settings(true, Some(17)), PolicyHypothesis::Static).is_none());
        let mut invalid = settings(false, None);
        invalid.insert("device_id".into(), Setting::Choice("forbidden".into()));
        assert!(ctx.cell(&invalid, PolicyHypothesis::Static).is_none());
    }

    #[test]
    fn policy_and_repetitions_are_separate_from_comparison_context() {
        let plan = scenario().validate().unwrap();
        let ctx = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap();
        let input = settings(false, None);
        let a = ctx.cell(&input, PolicyHypothesis::Static).unwrap();
        let b = ctx.cell(&input, PolicyHypothesis::Threshold(adaptive())).unwrap();
        let c = ctx.cell(&input, PolicyHypothesis::Predictive(adaptive())).unwrap();
        assert_ne!(a.reference(), b.reference());
        assert_ne!(b.reference(), c.reference());
        let changed = ControllerDimensions { sample_ms: 20, ..adaptive() };
        assert_ne!(b.reference(), ctx.cell(&input, PolicyHypothesis::Threshold(changed)).unwrap().reference());
        let invalid = ControllerDimensions { sample_ms: 0, ..adaptive() };
        assert!(ctx.cell(&input, PolicyHypothesis::Threshold(invalid)).is_none());
        let exploration = a.attempt(Purpose::Exploration, 0).unwrap();
        assert_eq!(a.attempt(Purpose::Exploration, 0), Some(exploration.clone()));
        assert_ne!(b.attempt(Purpose::Exploration, 0), Some(exploration.clone()));
        assert_ne!(a.attempt(Purpose::Reference, 1), a.attempt(Purpose::Confirmatory, 1));
        assert_ne!(a.attempt(Purpose::Confirmatory, 1), a.attempt(Purpose::Confirmatory, 2));
        assert!(a.attempt(Purpose::Exploration, 1).is_none());
        assert!(a.attempt(Purpose::Confirmatory, 0).is_none());
        assert!(a.attempt(Purpose::Confirmatory, 3).is_none());
    }

    #[test]
    fn exact_attempt_binding_refuses_changed_inputs_and_matches_shared_vector() {
        let s = scenario();
        let plan = s.clone().validate().unwrap();
        let ctx = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap();
        let cell = ctx.cell(&settings(false, None), PolicyHypothesis::Static).unwrap();
        let vector: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/w04_1_ipc_experiment_identity.json")).unwrap();
        assert_eq!(vector["kind"], "software-fixture");
        assert_eq!(identity::scenario_content(&plan).unwrap(), vector["scenario"]);
        assert_eq!(identity::scenario_content_reference(&plan).as_deref(), vector["scenario_sha256"].as_str());
        assert_eq!(Some(ctx.reference()), vector["context_sha256"].as_str());
        assert_eq!(Some(cell.reference()), vector["cell_sha256"].as_str());
        let attempt = cell.attempt_for(&plan, Purpose::Confirmatory, 1);
        assert_eq!(attempt.as_deref(), vector["attempt_sha256"].as_str());
        assert_eq!(attempt, cell.attempt(Purpose::Confirmatory, 1));
        assert!(cell.attempt_for(&plan, Purpose::Confirmatory, 3).is_none());
        let mut changed = s.clone(); changed.seed -= 1;
        assert!(cell.attempt_for(&changed.validate().unwrap(), Purpose::Confirmatory, 1).is_none());
        let mut changed = s.clone(); changed.replicate = 1;
        assert!(cell.attempt_for(&changed.validate().unwrap(), Purpose::Confirmatory, 1).is_none());
        let mut changed = s; changed.phases[0].max_units -= 1;
        assert!(cell.attempt_for(&changed.validate().unwrap(), Purpose::Confirmatory, 1).is_none());
        assert!(identity::phase_metric(&plan, 0, Metric::CorrectWorkPerSecond).is_none());
    }

    #[test]
    fn comparison_changes_are_distinct_and_unsupported_scopes_abstain() {
        let s = scenario();
        let plan = s.clone().validate().unwrap();
        let a = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap();
        let b = FixtureContext::new(&plan, Objective::ElapsedMin, repeats(), limits()).unwrap();
        assert_ne!(a.reference(), b.reference());
        let mut changed = s.clone(); changed.seed -= 1;
        let b = FixtureContext::new(&changed.validate().unwrap(), Objective::RoundTripMin, repeats(), limits()).unwrap();
        assert_ne!(a.reference(), b.reference());
        let b = FixtureContext::new(&plan, Objective::RoundTripMin, RepeatPlan { drift: 0, ..repeats() }, limits()).unwrap();
        assert_ne!(a.reference(), b.reference());
        assert!(FixtureContext::new(&plan, Objective::RoundTripMin,
            RepeatPlan { reference: 257, ..repeats() }, limits()).is_none());
        let mut changed = s.clone(); changed.environment = DeclaredEnvironment::BareMetal;
        assert!(FixtureContext::new(&changed.validate().unwrap(), Objective::RoundTripMin, repeats(), limits()).is_none());
        let mut changed = s.clone(); changed.replicate = 1;
        assert!(FixtureContext::new(&changed.validate().unwrap(), Objective::RoundTripMin, repeats(), limits()).is_none());
        let mut changed = s; changed.family = ScenarioFamily::Inference;
        changed.phases[0].workload = Workload::InferenceV6;
        assert!(FixtureContext::new(&changed.validate().unwrap(), Objective::RoundTripMin, repeats(), limits()).is_none());
    }

    #[test]
    fn extra_capacity_is_allowed_but_the_reserved_workers_remain_unavailable() {
        let s = scenario();
        let plan = s.clone().validate().unwrap();
        let roomier = ExperimentLimits { available_workers: 9, ..limits() };
        let context = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), roomier).unwrap();
        assert_ne!(context.reference(),
            FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap().reference());

        let constrained = ExperimentLimits { available_workers: 3, ..limits() };
        assert!(FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), constrained).is_none());
        let mut crowded = s;
        crowded.phases[0].workers = 7;
        assert!(FixtureContext::new(&crowded.validate().unwrap(), Objective::RoundTripMin,
            repeats(), limits()).is_none());

        let context = FixtureContext::new(&plan, Objective::RoundTripMin, repeats(), limits()).unwrap();
        let restrictive = ControllerDimensions { reserved_workers: 7, max_worker_step: 1,
            ..adaptive() };
        assert!(PolicyHypothesis::Threshold(restrictive).validate(limits()).is_ok());
        assert!(context.cell(&settings(false, None), PolicyHypothesis::Threshold(restrictive)).is_none());
    }
}
