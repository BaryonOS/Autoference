//! W04.2 independent software fixture trace; no executor or admission authority.
//! Reuses R's immutable guard deadline and pure safety checks. Synthetic
//! observations never become measured performance, hardware or cleanup proof.

use super::{Arrival, DeclaredEnvironment, ValidatedScenario, Workload};
use crate::supervision::{ControllerEvent, GuardSession, StopReason};
use crate::supervision::linux_limits::{
    CpuReferenceSafety, HostSafetySample, SafetyRefusal, Stage, SwapCounters, WorkloadDevice,
};
use std::time::{Duration, Instant};

/// A deliberately small software test bound, not a physical workload budget.
pub const MAX_FIXTURE_UNITS: u32 = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BeginRefusal {
    UnsupportedScope,
    Budget,
    MissingSafety,
    Safety(SafetyRefusal),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Pending,
    Complete,
    GuardStopped(StopReason),
    ClockRegression,
    MissingSafety,
    Safety(SafetyRefusal),
    UnknownContamination,
    Contaminated,
    UnexpectedOrdinal,
    IncorrectOutput,
    Abandoned,
}

pub struct Observation<'a> {
    pub now: Instant,
    pub controller_event: Option<ControllerEvent>,
    pub safety: Option<&'a HostSafetySample>,
    /// Unknown is not equivalent to an uncontaminated observation.
    pub contaminated: Option<bool>,
    pub ordinal: u32,
    pub observed_output: u64,
}

/// Only an in-memory trace of supplied software observations. Never owns
/// a PID, real device, file, process or actuating adapter.
pub struct FixtureTrace {
    plan: ValidatedScenario,
    guard: GuardSession,
    safety: CpuReferenceSafety,
    preflight_swap: SwapCounters,
    last_now: Instant,
    next_ordinal: u32,
    outcome: Outcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureReport {
    pub outcome: Outcome,
    pub correct_units: u32,
}

impl FixtureTrace {
    /// Initial narrow scope: one fixed-work CPU-integer phase, one worker,
    /// no allocated working set or warmup/cooldown. Other regimes abstain
    /// until their actual adapters and independent enforcement are reviewed.
    pub fn begin(
        plan: ValidatedScenario,
        guard: GuardSession,
        safety: CpuReferenceSafety,
        preflight: Option<&HostSafetySample>,
        now: Instant,
    ) -> Result<Self, BeginRefusal> {
        let manifest = plan.manifest();
        if manifest.environment != DeclaredEnvironment::SoftwareFixture
            || manifest.phases.len() != 1
            || manifest.warmup_ms != 0
            || manifest.cooldown_ms != 0
        {
            return Err(BeginRefusal::UnsupportedScope);
        }
        let phase = &manifest.phases[0];
        if phase.workload != Workload::CpuInteger || phase.arrival != Arrival::FixedWork
            || phase.start_ms != 0 || phase.workers != 1 || phase.working_set_bytes != 0
        {
            return Err(BeginRefusal::UnsupportedScope);
        }
        let remaining = guard.remaining(now);
        if phase.max_units > MAX_FIXTURE_UNITS || remaining.is_zero()
            || remaining > Duration::from_millis(phase.duration_ms)
        {
            return Err(BeginRefusal::Budget);
        }
        let preflight_swap = safety.check(
            preflight.ok_or(BeginRefusal::MissingSafety)?, now, Stage::BeforeLaunch,
            WorkloadDevice::CpuOnly, None,
        ).map_err(BeginRefusal::Safety)?.swap;
        Ok(Self { plan, guard, safety, preflight_swap, last_now: now,
            next_ordinal: 0, outcome: Outcome::Pending })
    }

    /// The input for the next fixture observation; never a launch capability.
    /// Expected outputs are intentionally not exposed through this boundary.
    pub fn next_input(&self) -> Option<(u32, u64)> {
        if self.outcome != Outcome::Pending { return None; }
        self.plan.item(0, self.next_ordinal).ok()
            .map(|item| (self.next_ordinal, item.operand))
    }

    /// Record a guard decision while waiting for output. A pending decision
    /// gives no credit and does not substitute for the next safety sample.
    pub fn observe_guard(&mut self, now: Instant, event: Option<ControllerEvent>) -> Outcome {
        if self.outcome != Outcome::Pending { return self.outcome; }
        if now < self.last_now {
            self.outcome = Outcome::ClockRegression;
            return self.outcome;
        }
        self.last_now = now;
        if let Some(reason) = self.guard.stop_reason(now, event) {
            self.outcome = Outcome::GuardStopped(reason);
        }
        self.outcome
    }

    /// Validate one supplied observation. First terminal outcome is retained;
    /// no later message can add correct units or restart a stopped trace.
    pub fn record(&mut self, mut observation: Observation<'_>) -> Outcome {
        let outcome = self.observe_guard(observation.now, observation.controller_event.take());
        if outcome != Outcome::Pending { return outcome; }
        self.outcome = self.check_observation(observation);
        self.outcome
    }

    fn check_observation(&mut self, observation: Observation<'_>) -> Outcome {
        let Some(sample) = observation.safety else { return Outcome::MissingSafety; };
        if let Err(reason) = self.safety.check(
            sample, observation.now, Stage::Running, WorkloadDevice::CpuOnly, Some(self.preflight_swap),
        ) {
            return Outcome::Safety(reason);
        }
        match observation.contaminated {
            None => return Outcome::UnknownContamination,
            Some(true) => return Outcome::Contaminated,
            Some(false) => {}
        }
        if observation.ordinal != self.next_ordinal { return Outcome::UnexpectedOrdinal; }
        let Ok(item) = self.plan.item(0, observation.ordinal) else { return Outcome::UnexpectedOrdinal; };
        if !item.matches_output(observation.observed_output) { return Outcome::IncorrectOutput; }
        self.next_ordinal += 1;
        if self.next_ordinal == self.plan.manifest().phases[0].max_units {
            Outcome::Complete
        } else {
            Outcome::Pending
        }
    }

    /// Consume the owned in-memory trace. Abandonment is explicit. No claim
    /// about real process termination, device restoration or external cleanup.
    pub fn close(self) -> FixtureReport {
        FixtureReport { outcome: if self.outcome == Outcome::Pending {
            Outcome::Abandoned
        } else { self.outcome }, correct_units: self.next_ordinal }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervision::{GuardBudget, StopToken};
    use crate::workload::{Envelope, Locality, Phase, Scenario, ScenarioFamily, SCENARIO_VERSION};

    fn plan() -> Scenario {
        Scenario { version: SCENARIO_VERSION, family: ScenarioFamily::Component, seed: 7,
            replicate: 0, environment: DeclaredEnvironment::SoftwareFixture, warmup_ms: 0, cooldown_ms: 0,
            phases: vec![Phase { workload: Workload::CpuInteger, generator_version: 1,
                depends_on: vec![], start_ms: 0, duration_ms: 100, max_units: 2,
                workers: 1, working_set_bytes: 0, locality: Locality::None, arrival: Arrival::FixedWork }],
            envelope: Envelope { max_elapsed_ms: 100, max_workers: 1,
                max_working_set_bytes: 0, max_work_units: 2 } }
    }

    fn guard(now: Instant, millis: u64) -> GuardSession {
        GuardBudget::new(millis, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_secs(1))
            .unwrap().begin(now).unwrap()
    }

    fn policy() -> CpuReferenceSafety {
        CpuReferenceSafety::new(0, Duration::from_millis(20)).unwrap()
    }

    fn sample(now: Instant) -> HostSafetySample {
        HostSafetySample { observed_at: now, ram_total_bytes: Some(32 << 30),
            ram_available_bytes: Some(16 << 30), cpu_max_millidegrees_c: Some(50_000),
            memory_some_hundredths: Some(0), memory_full_hundredths: Some(0),
            io_full_hundredths: Some(0), swap: Some(SwapCounters { input_bytes: 0, output_bytes: 0 }) }
    }

    fn trace(now: Instant) -> FixtureTrace {
        FixtureTrace::begin(plan().validate().unwrap(), guard(now, 100), policy(), Some(&sample(now)), now).unwrap()
    }

    fn observation<'a>(now: Instant, safety: &'a HostSafetySample, ordinal: u32) -> Observation<'a> {
        let expected = plan().validate().unwrap().item(0, ordinal).unwrap().expected_output;
        Observation { now, controller_event: None, safety: Some(safety), contaminated: Some(false),
            ordinal, observed_output: expected }
    }

    #[test]
    fn exact_order_deterministic_inputs_and_terminal_completion() {
        let now = Instant::now();
        let mut a = trace(now);
        let mut b = trace(now);
        for ordinal in 0..2 {
            assert_eq!(a.next_input(), b.next_input());
            let later = now + Duration::from_millis(u64::from(ordinal) + 1);
            let s = sample(later);
            let outcome = if ordinal == 1 { Outcome::Complete } else { Outcome::Pending };
            assert_eq!(a.record(observation(later, &s, ordinal)), outcome);
            assert_eq!(b.record(observation(later, &s, ordinal)), outcome);
        }
        assert_eq!(a.next_input(), None);
        let s = sample(now);
        assert_eq!(a.record(observation(now, &s, 0)), Outcome::Complete);
        assert_eq!(a.close(), FixtureReport { outcome: Outcome::Complete, correct_units: 2 });
        assert_eq!(b.close(), FixtureReport { outcome: Outcome::Complete, correct_units: 2 });
    }

    #[test]
    fn refuses_unsupported_scope_and_excess_guard_budget() {
        let now = Instant::now();
        let mut s = plan(); s.environment = DeclaredEnvironment::BareMetal;
        assert!(matches!(FixtureTrace::begin(s.validate().unwrap(), guard(now, 100), policy(), Some(&sample(now)), now),
            Err(BeginRefusal::UnsupportedScope)));
        let mut s = plan(); s.phases[0].working_set_bytes = 8; s.envelope.max_working_set_bytes = 8;
        assert!(matches!(FixtureTrace::begin(s.validate().unwrap(), guard(now, 100), policy(), Some(&sample(now)), now),
            Err(BeginRefusal::UnsupportedScope)));
        let mut s = plan(); s.phases[0].max_units = MAX_FIXTURE_UNITS + 1;
        s.envelope.max_work_units = u64::from(MAX_FIXTURE_UNITS) + 1;
        assert!(matches!(FixtureTrace::begin(s.validate().unwrap(), guard(now, 100), policy(), Some(&sample(now)), now),
            Err(BeginRefusal::Budget)));
        assert!(matches!(FixtureTrace::begin(plan().validate().unwrap(), guard(now, 101), policy(), Some(&sample(now)), now),
            Err(BeginRefusal::Budget)));
        assert!(matches!(FixtureTrace::begin(plan().validate().unwrap(), guard(now, 100), policy(), None, now),
            Err(BeginRefusal::MissingSafety)));
    }

    #[test]
    fn stop_fault_deadline_and_abandonment_never_create_correct_work() {
        let now = Instant::now(); let s = sample(now);
        for (event, expected) in [
            (ControllerEvent::Stop(StopToken::from_bytes([7; 32]).unwrap().stop_frame()), StopReason::Cancelled),
            (ControllerEvent::Stop([0; crate::supervision::STOP_FRAME_LEN]), StopReason::ProtocolFault),
            (ControllerEvent::ControllerLost, StopReason::ControllerLost),
        ] {
            let mut t = trace(now);
            assert_eq!(t.record(Observation { controller_event: Some(event), ..observation(now, &s, 0) }),
                Outcome::GuardStopped(expected));
            assert_eq!(t.next_input(), None);
            assert_eq!(t.record(observation(now, &s, 0)), Outcome::GuardStopped(expected));
            assert_eq!(t.close().correct_units, 0);
        }
        let mut t = trace(now);
        assert_eq!(t.record(observation(now + Duration::from_millis(100), &s, 0)),
            Outcome::GuardStopped(StopReason::Deadline));
        assert_eq!(t.close().correct_units, 0);
        assert_eq!(trace(now).close(), FixtureReport { outcome: Outcome::Abandoned, correct_units: 0 });
    }

    #[test]
    fn cancellation_without_output_preserves_only_previously_checked_work() {
        let now = Instant::now();
        let mut t = trace(now);
        assert_eq!(t.record(observation(now, &sample(now), 0)), Outcome::Pending);
        let frame = StopToken::from_bytes([7; 32]).unwrap().stop_frame();
        let later = now + Duration::from_millis(1);
        let cancelled = Outcome::GuardStopped(StopReason::Cancelled);
        assert_eq!(t.observe_guard(later, Some(ControllerEvent::Stop(frame))), cancelled);
        assert_eq!(t.next_input(), None);
        assert_eq!(t.record(observation(later, &sample(later), 1)), cancelled);
        assert_eq!(t.close(), FixtureReport { outcome: cancelled, correct_units: 1 });
    }

    #[test]
    fn guard_only_observations_preserve_deadline_clock_and_safety_rules() {
        let now = Instant::now();
        let later = now + Duration::from_millis(99);
        let deadline = now + Duration::from_millis(100);
        let mut t = trace(now);
        assert_eq!(t.observe_guard(later, None), Outcome::Pending);
        let expired = Outcome::GuardStopped(StopReason::Deadline);
        assert_eq!(t.observe_guard(deadline, Some(ControllerEvent::ControllerLost)), expired);
        assert_eq!(t.close(), FixtureReport { outcome: expired, correct_units: 0 });

        let mut t = trace(now);
        assert_eq!(t.observe_guard(later, None), Outcome::Pending);
        assert_eq!(t.record(observation(now, &sample(now), 0)), Outcome::ClockRegression);

        let mut t = trace(now);
        assert_eq!(t.observe_guard(later, None), Outcome::Pending);
        assert_eq!(
            t.record(Observation { safety: None, ..observation(later, &sample(later), 0) }),
            Outcome::MissingSafety,
        );
        assert_eq!(t.close().correct_units, 0);
    }

    #[test]
    fn missing_stale_unsafe_or_contaminated_observations_fail_closed() {
        let now = Instant::now(); let s = sample(now);
        let mut t = trace(now);
        assert_eq!(t.record(Observation { safety: None, ..observation(now, &s, 0) }), Outcome::MissingSafety);
        let mut t = trace(now);
        assert_eq!(t.record(observation(now + Duration::from_millis(21), &s, 0)), Outcome::Safety(SafetyRefusal::StaleOrFuture));
        let mut hot = sample(now); hot.cpu_max_millidegrees_c = Some(86_000);
        let mut t = trace(now);
        assert_eq!(t.record(observation(now, &hot, 0)), Outcome::Safety(SafetyRefusal::CpuTemperature));
        for (contaminated, expected) in [(None, Outcome::UnknownContamination), (Some(true), Outcome::Contaminated)] {
            let mut t = trace(now);
            assert_eq!(t.record(Observation { contaminated, ..observation(now, &s, 0) }), expected);
            assert_eq!(t.close().correct_units, 0);
        }
    }

    #[test]
    fn invalid_order_output_and_clock_are_terminal() {
        let now = Instant::now(); let s = sample(now);
        let mut t = trace(now);
        assert_eq!(t.record(observation(now, &s, 1)), Outcome::UnexpectedOrdinal);
        let mut t = trace(now);
        let good = observation(now, &s, 0);
        assert_eq!(t.record(Observation { observed_output: good.observed_output ^ 1, ..good }), Outcome::IncorrectOutput);
        assert_eq!(t.close().correct_units, 0);
        let mut t = trace(now);
        let later = now + Duration::from_millis(1);
        assert_eq!(t.record(observation(later, &sample(later), 0)), Outcome::Pending);
        assert_eq!(t.record(observation(now, &s, 1)), Outcome::ClockRegression);
        assert_eq!(t.close(), FixtureReport { outcome: Outcome::ClockRegression, correct_units: 1 });
    }
}
