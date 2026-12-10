//! Prospective model-less input schedule and phase-specific comparison fixture.
//! No empirical compatibility, qualification, publication or execution.

use super::{batching_domain, policy_content, projected_batching, Purpose, RepeatPlan, MAX_REPEATS};
use crate::research_selection::{Bounds, Direction, Domain, Parameter, Setting, Settings};
use crate::workload::{
    identity, policy_fixture::{ExperimentLimits, PolicyHypothesis},
    study::{applicability, Applicability, Component, Dimension, Factor},
    DeclaredEnvironment, Metric, ValidatedScenario, Workload,
};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Input {
    pub purpose: Purpose,
    pub ordinal: u16,
    pub seed: u64,
    pub replicate: u32,
}

struct Attempt {
    input: Input,
    scenario: String,
}

/// A frozen ordered schedule. Every cell in a comparison shares these exact
/// declared inputs. Repeated inputs are possible only as explicitly enumerated
/// attempts; this does not assert independent devices or justify replication.
pub struct InputSchedule {
    reference: String,
    baseline: ValidatedScenario,
    attempts: Vec<Attempt>,
}

impl InputSchedule {
    pub fn new(baseline: ValidatedScenario, repeats: RepeatPlan, inputs: &[Input]) -> Option<Self> {
        let manifest = baseline.manifest();
        if manifest.environment != DeclaredEnvironment::SoftwareFixture
            || manifest.phases.iter().any(|p| p.workload == Workload::InferenceV6)
            || !repeats.valid()
            || inputs.len() != 1 + usize::from(repeats.reference)
                + usize::from(repeats.confirmatory) + usize::from(repeats.drift)
        {
            return None;
        }
        let first = inputs.first()?;
        if first.seed != manifest.seed || first.replicate != manifest.replicate {
            return None;
        }
        let expected = std::iter::once((Purpose::Exploration, 0))
            .chain((1..=repeats.reference).map(|n| (Purpose::Reference, n)))
            .chain((1..=repeats.confirmatory).map(|n| (Purpose::Confirmatory, n)))
            .chain((1..=repeats.drift).map(|n| (Purpose::Drift, n)));
        let mut attempts = Vec::with_capacity(inputs.len());
        let mut entries = Vec::with_capacity(inputs.len());
        for (&input, (purpose, ordinal)) in inputs.iter().zip(expected) {
            if (input.purpose, input.ordinal) != (purpose, ordinal) { return None; }
            let mut scenario = manifest.clone();
            scenario.seed = input.seed;
            scenario.replicate = input.replicate;
            let reference = identity::scenario_content_reference(&scenario.validate().ok()?)?;
            entries.push(json!({"purpose": purpose.label(), "ordinal": ordinal,
                "seed": input.seed.to_string(), "replicate": input.replicate,
                "scenario_sha256": &reference}));
            attempts.push(Attempt { input, scenario: reference });
        }
        let reference = autoference_contracts::digest(&json!({
            "schema": "model-less-input-schedule-fixture-v1",
            "baseline_scenario_sha256": identity::scenario_content_reference(&baseline)?,
            "entries": entries
        }))?;
        Some(Self { reference, baseline, attempts })
    }

    pub fn reference(&self) -> &str { &self.reference }

    /// Recompute exact declared content; never accept a caller's digest.
    pub fn contains(&self, plan: &ValidatedScenario, purpose: Purpose, ordinal: u16) -> bool {
        let Some(reference) = identity::scenario_content_reference(plan) else { return false; };
        self.attempts.iter().any(|a| a.input.purpose == purpose && a.input.ordinal == ordinal
            && a.scenario == reference)
    }
}

/// Code-owned phase parameter registries only, not arbitrary supplied schemas.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParameterDefinition {
    OwnedWorkerCount,
    IpcBatching,
}

impl ParameterDefinition {
    fn label(self) -> &'static str {
        match self {
            Self::OwnedWorkerCount => "owned-worker-count-fixture-v1",
            Self::IpcBatching => "ipc-batch-fixture-parameters-v1",
        }
    }

    fn domain(self, workload: Workload, workers: u16, units: u32) -> Option<Domain> {
        let dimension = match self {
            Self::OwnedWorkerCount => Dimension::OwnedWorkerCount,
            Self::IpcBatching => Dimension::OwnedIpcBatching,
        };
        if !matches!(applicability(Factor { dimension, component: Component::Cpu }, workload),
            Applicability::Relevant(_)) { return None; }
        match self {
            Self::OwnedWorkerCount => Domain::new(vec![Parameter { name: "workers".into(),
                bounds: Bounds::Integer { min: 1, max: i64::from(workers), step: 1 }, when: vec![] }]),
            Self::IpcBatching => batching_domain(units),
        }
    }

    fn project(self, domain: &Domain, input: &Settings) -> Option<Value> {
        match self {
            Self::IpcBatching => projected_batching(domain, input),
            Self::OwnedWorkerCount => match domain.project(input)?.get("workers")? {
                Setting::Integer(value) => Some(json!({"workers": value})),
                _ => None,
            }
        }
    }
}

fn direction(metric: Metric) -> Option<Direction> {
    Some(match metric {
        Metric::CorrectWork | Metric::CorrectWorkPerSecond | Metric::BytesPerSecond => Direction::Maximize,
        Metric::ElapsedNs | Metric::AccessLatencyNs | Metric::ReleaseToRunNs | Metric::RoundTripNs
        | Metric::DeadlineMisses | Metric::CompletionLatencyNs | Metric::DroppedUnits => Direction::Minimize,
        _ => return None,
    })
}

/// A local phase-specific comparison declaration. The qualification identity
/// identifies a prospective required output check, not a passed check or an
/// O/C qualification or admission key. The frozen scenario is a resource cap,
/// not the effective manipulated worker count.
pub struct ScheduledContext {
    reference: String,
    schedule: InputSchedule,
    parameters: ParameterDefinition,
    domain: Domain,
    limits: ExperimentLimits,
}

impl ScheduledContext {
    pub fn new(schedule: InputSchedule, phase_index: usize, metric: Metric,
        parameters: ParameterDefinition, limits: ExperimentLimits) -> Option<Self> {
        let plan = &schedule.baseline;
        let manifest = plan.manifest();
        let phase = manifest.phases.get(phase_index)?;
        PolicyHypothesis::Static.validate(limits).ok()?;
        if limits.duration_ms != phase.duration_ms
            || limits.max_switches > MAX_REPEATS as u16
            || limits.max_transition_cost_ms > limits.duration_ms
            || manifest.envelope.max_workers > limits.available_workers - limits.minimum_reserved_workers
        {
            return None;
        }
        let domain = parameters.domain(phase.workload, phase.workers, phase.max_units)?;
        let direction = match direction(metric)? {
            Direction::Minimize => "minimize",
            Direction::Maximize => "maximize",
        };
        let metric = identity::phase_metric(plan, phase_index, metric)?;
        let content = identity::scenario_content(plan)?;
        let output_check = content["phases"].get(phase_index)?.get("output_check")?.as_str()?;
        let reference = autoference_contracts::digest(&json!({
            "schema": "model-less-scheduled-comparison-fixture-v1",
            "input_schedule_sha256": schedule.reference(),
            "environment_intent": "software-fixture",
            "protocol": "phase-objective-generated-fixture-v1",
            "parameter_definition": parameters.label(),
            "qualification": {"definition": "generated-output-and-safety-required-fixture-v1",
                "output_check": output_check},
            "policy_definition": "local-experimental-policy-fixture-v1",
            "objective": {"direction": direction, "metric_schema": metric.schema,
                "phase_index": metric.phase_index, "workload": metric.workload,
                "generator_version": metric.generator_version, "metric": metric.metric, "unit": metric.unit},
            "declared_policy_limits": {"duration_ms": limits.duration_ms.to_string(),
                "available_workers": limits.available_workers,
                "minimum_reserved_workers": limits.minimum_reserved_workers,
                "max_switches": limits.max_switches,
                "max_transition_cost_ms": limits.max_transition_cost_ms.to_string()}
        }))?;
        Some(Self { reference, schedule, parameters, domain, limits })
    }

    pub fn reference(&self) -> &str { &self.reference }

    pub fn cell(&self, settings: &Settings, policy: PolicyHypothesis) -> Option<ScheduledCell<'_>> {
        let projected = self.parameters.project(&self.domain, settings)?;
        let content = policy_content(policy, self.limits)?;
        let reserve = match policy {
            PolicyHypothesis::Static => self.limits.minimum_reserved_workers,
            PolicyHypothesis::Threshold(d) | PolicyHypothesis::Predictive(d) => d.reserved_workers,
        };
        if self.schedule.baseline.manifest().envelope.max_workers > self.limits.available_workers - reserve {
            return None;
        }
        let reference = autoference_contracts::digest(&json!({
            "schema": "model-less-scheduled-cell-fixture-v1",
            "context_sha256": self.reference(),
            "effective_parameters": projected, "policy": content
        }))?;
        Some(ScheduledCell { reference, schedule: &self.schedule })
    }
}

pub struct ScheduledCell<'a> {
    reference: String,
    schedule: &'a InputSchedule,
}

impl ScheduledCell<'_> {
    pub fn reference(&self) -> &str { &self.reference }

    pub fn attempt_for(&self, plan: &ValidatedScenario, purpose: Purpose, ordinal: u16) -> Option<String> {
        if !self.schedule.contains(plan, purpose, ordinal) { return None; }
        autoference_contracts::digest(&json!({
            "schema": "model-less-scheduled-attempt-fixture-v1",
            "cell_sha256": self.reference(),
            "scenario_content_sha256": identity::scenario_content_reference(plan)?,
            "purpose": purpose.label(), "ordinal": ordinal
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::{Arrival, Envelope, Locality, Phase, Scenario, ScenarioFamily, SCENARIO_VERSION};

    fn base(workload: Workload) -> Scenario {
        Scenario { version: SCENARIO_VERSION, family: if workload == Workload::IpcEcho {
            ScenarioFamily::Scheduling } else { ScenarioFamily::Component }, seed: u64::MAX, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![Phase { workload, generator_version: 1, depends_on: vec![], start_ms: 0,
                duration_ms: 200, max_units: 16, workers: 2, working_set_bytes: 0,
                locality: Locality::None, arrival: Arrival::FixedWork }],
            envelope: Envelope { max_elapsed_ms: 200, max_workers: 2,
                max_working_set_bytes: 0, max_work_units: 16 } }
    }

    fn inputs() -> [Input; 3] {
        [Input { purpose: Purpose::Exploration, ordinal: 0, seed: u64::MAX, replicate: 0 },
         Input { purpose: Purpose::Reference, ordinal: 1, seed: 1, replicate: 0 },
         Input { purpose: Purpose::Confirmatory, ordinal: 1, seed: 2, replicate: 1 }]
    }

    fn repeats() -> RepeatPlan { RepeatPlan { reference: 1, confirmatory: 1, drift: 0 } }

    fn schedule(workload: Workload) -> InputSchedule {
        InputSchedule::new(base(workload).validate().unwrap(), repeats(), &inputs()).unwrap()
    }

    fn limits() -> ExperimentLimits {
        ExperimentLimits { duration_ms: 200, available_workers: 4, minimum_reserved_workers: 2,
            max_switches: 3, max_transition_cost_ms: 30 }
    }

    fn workers(n: i64) -> Settings {
        Settings::from([("workers".into(), Setting::Integer(n))])
    }

    #[test]
    fn exact_schedule_binds_each_attempt_without_changing_shared_cell() {
        let ctx = ScheduledContext::new(schedule(Workload::CpuInteger), 0, Metric::ElapsedNs,
            ParameterDefinition::OwnedWorkerCount, limits()).unwrap();
        let cell = ctx.cell(&workers(1), PolicyHypothesis::Static).unwrap();
        let mut s = base(Workload::CpuInteger);
        let exploration = cell.attempt_for(&s.clone().validate().unwrap(), Purpose::Exploration, 0).unwrap();
        s.seed = 1;
        let reference = cell.attempt_for(&s.clone().validate().unwrap(), Purpose::Reference, 1).unwrap();
        s.seed = 2; s.replicate = 1;
        let confirm = cell.attempt_for(&s.clone().validate().unwrap(), Purpose::Confirmatory, 1).unwrap();
        assert_ne!(exploration, reference); assert_ne!(reference, confirm);
        assert!(cell.attempt_for(&s.clone().validate().unwrap(), Purpose::Reference, 1).is_none());
        s.phases[0].max_units -= 1;
        assert!(cell.attempt_for(&s.validate().unwrap(), Purpose::Confirmatory, 1).is_none());
        assert_ne!(cell.reference(), ctx.cell(&workers(2), PolicyHypothesis::Static).unwrap().reference());
        assert!(ctx.cell(&workers(3), PolicyHypothesis::Static).is_none());
    }

    #[test]
    fn schedule_order_exact_input_and_scope_are_not_caller_defined_digests() {
        let base = base(Workload::CpuInteger);
        let a = schedule(Workload::CpuInteger);
        assert_eq!(a.reference(), schedule(Workload::CpuInteger).reference());
        assert_ne!(a.reference(), schedule(Workload::IpcEcho).reference());
        let mut changed = inputs(); changed[2].seed = 3;
        let b = InputSchedule::new(base.clone().validate().unwrap(), repeats(), &changed).unwrap();
        assert_ne!(a.reference(), b.reference());
        changed.swap(1, 2);
        assert!(InputSchedule::new(base.clone().validate().unwrap(), repeats(), &changed).is_none());
        assert!(InputSchedule::new(base.clone().validate().unwrap(), repeats(), &inputs()[..2]).is_none());
        let mut wrong = inputs(); wrong[0].seed = 0;
        assert!(InputSchedule::new(base.clone().validate().unwrap(), repeats(), &wrong).is_none());
        let mut wrong = base.clone(); wrong.environment = DeclaredEnvironment::VirtualMachine;
        assert!(InputSchedule::new(wrong.validate().unwrap(), repeats(), &inputs()).is_none());
        let mut ai = base; ai.family = ScenarioFamily::Inference; ai.phases[0].workload = Workload::InferenceV6;
        assert!(InputSchedule::new(ai.validate().unwrap(), repeats(), &inputs()).is_none());
    }

    #[test]
    fn phase_objectives_and_parameter_definitions_are_applicable_and_distinct() {
        let a = ScheduledContext::new(schedule(Workload::CpuInteger), 0, Metric::ElapsedNs,
            ParameterDefinition::OwnedWorkerCount, limits()).unwrap();
        let b = ScheduledContext::new(schedule(Workload::CpuInteger), 0, Metric::CorrectWorkPerSecond,
            ParameterDefinition::OwnedWorkerCount, limits()).unwrap();
        assert_ne!(a.reference(), b.reference());
        assert!(ScheduledContext::new(schedule(Workload::CpuInteger), 0, Metric::RoundTripNs,
            ParameterDefinition::OwnedWorkerCount, limits()).is_none());
        assert!(ScheduledContext::new(schedule(Workload::CpuInteger), 0, Metric::ElapsedNs,
            ParameterDefinition::IpcBatching, limits()).is_none());
        let c = ScheduledContext::new(schedule(Workload::IpcEcho), 0, Metric::RoundTripNs,
            ParameterDefinition::IpcBatching, limits()).unwrap();
        let mut settings = Settings::from([("batch_enabled".into(), Setting::Boolean(false))]);
        let neutral = c.cell(&settings, PolicyHypothesis::Static).unwrap().reference().to_owned();
        settings.insert("batch_units".into(), Setting::Integer(999));
        assert_eq!(c.cell(&settings, PolicyHypothesis::Static).unwrap().reference(), neutral.as_str());
        settings.insert("device_id".into(), Setting::Integer(1));
        assert!(c.cell(&settings, PolicyHypothesis::Static).is_none());
    }

    #[test]
    fn phase_graph_and_reserve_changes_are_bound_and_refused_as_appropriate() {
        let mut scenario = base(Workload::CpuInteger);
        let mut next = scenario.phases[0].clone();
        next.start_ms = 200; next.depends_on = vec![0];
        scenario.phases.push(next); scenario.envelope.max_elapsed_ms = 400;
        scenario.envelope.max_work_units = 32;
        let plan = scenario.clone().validate().unwrap();
        let a = InputSchedule::new(plan, repeats(), &inputs()).unwrap();
        scenario.phases[1].depends_on.clear();
        let b = InputSchedule::new(scenario.validate().unwrap(), repeats(), &inputs()).unwrap();
        assert_ne!(a.reference(), b.reference());
        assert!(ScheduledContext::new(a, 2, Metric::ElapsedNs,
            ParameterDefinition::OwnedWorkerCount, limits()).is_none());
        assert!(ScheduledContext::new(b, 1, Metric::ElapsedNs,
            ParameterDefinition::OwnedWorkerCount, ExperimentLimits { available_workers: 3, ..limits() }).is_none());
    }
    #[test]
    fn actual_schedule_context_cell_and_attempt_match_shared_vector() {
        let v: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/w04_1_scheduled_experiment_identity.json")).unwrap();
        assert_eq!(v["kind"], "software-fixture");
        let s = base(Workload::CpuInteger);
        let plan = s.clone().validate().unwrap();
        assert_eq!(identity::scenario_content(&plan).unwrap(), v["baseline"]);
        assert_eq!(identity::scenario_content_reference(&plan).as_deref(), v["baseline_sha256"].as_str());
        let schedule = InputSchedule::new(plan, repeats(), &inputs()).unwrap();
        assert_eq!(Some(schedule.reference()), v["schedule_sha256"].as_str());
        let ctx = ScheduledContext::new(schedule, 0, Metric::ElapsedNs,
            ParameterDefinition::OwnedWorkerCount, limits()).unwrap();
        assert_eq!(Some(ctx.reference()), v["context_sha256"].as_str());
        let cell = ctx.cell(&workers(1), PolicyHypothesis::Static).unwrap();
        assert_eq!(Some(cell.reference()), v["cell_sha256"].as_str());
        let mut confirm = s;
        confirm.seed = 2; confirm.replicate = 1;
        let confirm = confirm.validate().unwrap();
        assert_eq!(cell.attempt_for(&confirm, Purpose::Confirmatory, 1).as_deref(),
            v["attempt_sha256"].as_str());
        assert_eq!(identity::scenario_content_reference(&confirm).as_deref(),
            v["attempt"]["scenario_content_sha256"].as_str());
    }
}
