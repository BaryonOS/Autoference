//! H04.1 prospective isolated characterization fixture. Reuses W's
//! generated-workload and identity contracts and R's stop decisions. No
//! physical execution, allocation of a declared working set, or admission.
use crate::{
    supervision::StopReason,
    workload::{self, Arrival, Capability, CapabilityState, DeclaredEnvironment,
        Metric, PlanError, Scenario, ScenarioFamily, ValidatedScenario, Workload},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProbeError {
    InvalidScenario,
    UnsupportedProbe,
    UnsupportedEnvironment,
    Plan(PlanError),
    Capability(Capability, CapabilityState),
    InvalidMetric,
    IdentityUnavailable,
}

/// One isolated, fixed-work generated CPU/cache/memory fixture. Device transfer
/// requires a reviewed W registry/backend and verified R device association;
/// a CPU memory copy is not a substitute for device-transfer evidence.
#[derive(Clone, Debug)]
pub struct ComponentProbe {
    plan: ValidatedScenario,
    reference: String,
    metric: workload::identity::MetricReference,
}

impl ComponentProbe {
    pub fn from_fixture(
        scenario: Scenario, metric: Metric,
        capabilities: impl FnMut(Capability) -> CapabilityState,
    ) -> Result<Self, ProbeError> {
        use ProbeError::*;
        if scenario.environment != DeclaredEnvironment::SoftwareFixture {
            return Err(UnsupportedEnvironment);
        }
        if scenario.family != ScenarioFamily::Component || scenario.phases.len() != 1 {
            return Err(InvalidScenario);
        }
        let phase = &scenario.phases[0];
        if !matches!(phase.workload, Workload::CpuInteger | Workload::CacheAccess | Workload::MemoryAccess) {
            return Err(UnsupportedProbe);
        }
        if phase.arrival != Arrival::FixedWork || phase.start_ms != 0 || !phase.depends_on.is_empty() {
            return Err(InvalidScenario);
        }
        // The narrow fixture only projects the metrics it can check. The
        // generated memory accesses do not establish physical transfer rate
        // or dependent-load latency, even if those metrics are W declarations.
        if !matches!(metric, Metric::CorrectWork | Metric::ElapsedNs | Metric::CorrectWorkPerSecond) {
            return Err(InvalidMetric);
        }
        // The shared registry must also declare the requested metric.
        let plan = scenario.validate().map_err(Plan)?;
        plan.check_capabilities(capabilities).map_err(|(c, state)| Capability(c, state))?;
        let metric = workload::identity::phase_metric(&plan, 0, metric).ok_or(InvalidMetric)?;
        let reference = workload::identity::scenario_content_reference(&plan).ok_or(IdentityUnavailable)?;
        Ok(Self { plan, reference, metric })
    }

    pub fn scenario_reference(&self) -> &str { &self.reference }
    pub fn metric_reference(&self) -> workload::identity::MetricReference { self.metric }
    pub fn manifest(&self) -> &Scenario { self.plan.manifest() }

    pub fn fixture_attempt(&self) -> FixtureAttempt<'_> {
        FixtureAttempt { probe: self, next: 0, state: AttemptState::Pending }
    }
}

/// Aggregate technical interference decision supplied by a future reviewed
/// scope owner. No app, process, history or personal workload observations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interference {
    NotObserved,
    Observed,
    Unknown,
}

/// Fixture-only terminal state. These states neither grant authority nor
/// satisfy the independent supervisor's cleanup or empirical gates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttemptState {
    Pending,
    Complete,
    Stopped(StopReason),
    Contaminated,
    Unavailable,
    IncorrectOutput,
    InvalidFixture,
}

/// Checks supplied synthetic outputs against the shared deterministic oracle.
/// No work is executed here. The accepted-unit count remains diagnostic when
/// a fixture stops, and cannot be promoted to a complete measurement.
pub struct FixtureAttempt<'a> {
    probe: &'a ComponentProbe,
    next: u32,
    state: AttemptState,
}

impl FixtureAttempt<'_> {
    pub fn state(&self) -> AttemptState { self.state }
    pub fn checked_units(&self) -> u32 { self.next }

    /// The stop decision originates outside the fixture. A later stop or
    /// contamination observation must not resurrect or promote a failed run.
    pub fn record(
        &mut self, stop: Option<StopReason>, interference: Interference, observed_output: u64,
    ) -> AttemptState {
        if self.state != AttemptState::Pending { return self.state; }
        if let Some(reason) = stop {
            self.state = AttemptState::Stopped(reason);
        } else if interference != Interference::NotObserved {
            self.state = match interference {
                Interference::Observed => AttemptState::Contaminated,
                _ => AttemptState::Unavailable,
            };
        } else {
            match self.probe.plan.item(0, self.next) {
                Ok(item) if item.matches_output(observed_output) => {
                    // next is strictly below the validated u32 max_units.
                    self.next += 1;
                    if self.next == self.probe.plan.manifest().phases[0].max_units {
                        self.state = AttemptState::Complete;
                    }
                }
                Ok(_) => self.state = AttemptState::IncorrectOutput,
                Err(_) => self.state = AttemptState::InvalidFixture,
            }
        }
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::{Envelope, Locality, Phase, SCENARIO_VERSION};

    fn scenario(workload: Workload) -> Scenario {
        let memory = matches!(workload, Workload::CacheAccess | Workload::MemoryAccess);
        Scenario {
            version: SCENARIO_VERSION,
            family: ScenarioFamily::Component,
            seed: 7, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture,
            warmup_ms: 2, cooldown_ms: 3,
            phases: vec![Phase {
                workload, generator_version: workload.definition().generator_version,
                depends_on: vec![], start_ms: 0, duration_ms: 20,
                max_units: 4, workers: 1,
                working_set_bytes: if memory { 64 } else { 0 },
                locality: if memory { Locality::Sequential } else { Locality::None },
                arrival: Arrival::FixedWork,
            }],
            envelope: Envelope { max_elapsed_ms: 25, max_workers: 1,
                max_working_set_bytes: 64, max_work_units: 4 },
        }
    }

    fn probe(scenario: Scenario) -> Result<ComponentProbe, ProbeError> {
        ComponentProbe::from_fixture(scenario, Metric::CorrectWork, |_| CapabilityState::Available)
    }

    #[test]
    fn component_fixture_reuses_declared_identity_and_metric_scope() {
        for workload in [Workload::CpuInteger, Workload::CacheAccess, Workload::MemoryAccess] {
            let input = scenario(workload);
            let first = probe(input.clone()).unwrap();
            let second = probe(input.clone()).unwrap();
            assert_eq!(first.scenario_reference(), second.scenario_reference());
            assert_eq!(first.scenario_reference(),
                workload::identity::scenario_content_reference(&input.clone().validate().unwrap()).unwrap());
            assert_eq!(first.metric_reference().metric, "correct-work");
            let mut changed = input;
            changed.seed += 1;
            assert_ne!(first.scenario_reference(), probe(changed).unwrap().scenario_reference());
        }
    }

    #[test]
    fn component_fixture_refuses_scope_budget_and_capability_gaps() {
        let original = scenario(Workload::MemoryAccess);
        for state in [CapabilityState::Unknown, CapabilityState::Unsupported] {
            assert_eq!(ComponentProbe::from_fixture(original.clone(), Metric::CorrectWork,
                |_| state).unwrap_err(), ProbeError::Capability(Capability::AddressableMemory, state));
        }
        let mut too_large = original.clone();
        too_large.envelope.max_working_set_bytes = 63;
        assert_eq!(probe(too_large).unwrap_err(), ProbeError::Plan(PlanError::Budget));
        let mut too_long = original.clone();
        too_long.envelope.max_elapsed_ms = 24;
        assert_eq!(probe(too_long).unwrap_err(), ProbeError::Plan(PlanError::Budget));
        let mut too_many = original.clone();
        too_many.envelope.max_work_units = 3;
        assert_eq!(probe(too_many).unwrap_err(), ProbeError::Plan(PlanError::Budget));
        let mut physical = original.clone();
        physical.environment = DeclaredEnvironment::BareMetal;
        assert_eq!(probe(physical).unwrap_err(), ProbeError::UnsupportedEnvironment);
        assert_eq!(ComponentProbe::from_fixture(original.clone(), Metric::BytesPerSecond,
            |_| CapabilityState::Available).unwrap_err(), ProbeError::InvalidMetric);
        let mut overlapping = original.clone();
        overlapping.phases.push(original.phases[0].clone());
        assert_eq!(probe(overlapping).unwrap_err(), ProbeError::InvalidScenario);
        assert_eq!(probe(scenario(Workload::Wakeup)).unwrap_err(), ProbeError::UnsupportedProbe);
    }

    #[test]
    fn fixture_checks_exact_bounded_work_and_preserves_terminal_failures() {
        let probe = probe(scenario(Workload::CacheAccess)).unwrap();
        let mut attempt = probe.fixture_attempt();
        for index in 0..4 {
            let output = probe.plan.item(0, index).unwrap().expected_output;
            let state = attempt.record(None, Interference::NotObserved, output);
            assert_eq!(state, if index == 3 { AttemptState::Complete } else { AttemptState::Pending });
        }
        assert_eq!(attempt.checked_units(), 4);
        assert_eq!(attempt.record(None, Interference::NotObserved, 0), AttemptState::Complete);
        assert_eq!(attempt.checked_units(), 4);

        let mut incorrect = probe.fixture_attempt();
        let output = probe.plan.item(0, 0).unwrap().expected_output;
        assert_eq!(incorrect.record(None, Interference::NotObserved, output ^ 1), AttemptState::IncorrectOutput);
        assert_eq!(incorrect.record(None, Interference::NotObserved, output), AttemptState::IncorrectOutput);
        assert_eq!(incorrect.checked_units(), 0);
    }

    #[test]
    fn cancellation_and_interference_precede_output_credit() {
        let probe = probe(scenario(Workload::CpuInteger)).unwrap();
        let first = probe.plan.item(0, 0).unwrap().expected_output;
        for reason in [StopReason::Cancelled, StopReason::Deadline,
            StopReason::ControllerLost, StopReason::ProtocolFault] {
            let mut attempt = probe.fixture_attempt();
            assert_eq!(attempt.record(Some(reason), Interference::NotObserved, first),
                AttemptState::Stopped(reason));
            assert_eq!(attempt.record(None, Interference::NotObserved, first), AttemptState::Stopped(reason));
            assert_eq!(attempt.checked_units(), 0);
        }
        for (signal, terminal) in [(Interference::Observed, AttemptState::Contaminated),
            (Interference::Unknown, AttemptState::Unavailable)] {
            let mut attempt = probe.fixture_attempt();
            assert_eq!(attempt.record(None, Interference::NotObserved, first), AttemptState::Pending);
            let second = probe.plan.item(0, 1).unwrap().expected_output;
            assert_eq!(attempt.record(None, signal, second), terminal);
            assert_eq!(attempt.record(None, Interference::NotObserved, second), terminal);
            assert_eq!(attempt.checked_units(), 1);
        }
    }
}
