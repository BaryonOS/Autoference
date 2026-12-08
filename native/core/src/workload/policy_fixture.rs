//! W06.1 prospective experiment-only policy definitions and refusal fixtures.
//! No platform settings, process control, controller loop, or authority grant.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControllerDimensions {
    pub sample_ms: u64,
    pub threshold_permille: u16,
    pub hysteresis_permille: u16,
    pub minimum_residence_ms: u64,
    pub max_worker_step: u16,
    pub reserved_workers: u16,
    pub max_switches: u16,
    pub switch_cost_cap_ms: u64,
    pub settling_cap_ms: u64,
}

/// Static policies cannot carry inactive controller parameters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyHypothesis {
    Static,
    Threshold(ControllerDimensions),
    Predictive(ControllerDimensions),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExperimentLimits {
    pub duration_ms: u64,
    pub available_workers: u16,
    pub minimum_reserved_workers: u16,
    pub max_switches: u16,
    pub max_transition_cost_ms: u64,
}

/// Independent local supervisor and policy owners provide these bounds in
/// the future. This validation is structural only, never actual admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    InvalidLimits,
    InvalidDimensions,
    Budget,
    ProhibitedScope,
    UnsupportedControl,
    MissingIndependentEvidence,
    Expired,
    RestorationUnverified,
}

impl PolicyHypothesis {
    pub fn validate(self, limits: ExperimentLimits) -> Result<(), Refusal> {
        if limits.duration_ms == 0 || limits.available_workers == 0
            || limits.minimum_reserved_workers >= limits.available_workers
        {
            return Err(Refusal::InvalidLimits);
        }
        let dimensions = match self {
            Self::Static => return Ok(()),
            Self::Threshold(d) | Self::Predictive(d) => d,
        };
        if dimensions.sample_ms == 0
            || dimensions.threshold_permille > 1000
            || dimensions.hysteresis_permille > dimensions.threshold_permille
            || dimensions.hysteresis_permille > 1000 - dimensions.threshold_permille
            || dimensions.minimum_residence_ms < dimensions.sample_ms
            || dimensions.max_worker_step == 0
            || dimensions.reserved_workers < limits.minimum_reserved_workers
            || dimensions.reserved_workers >= limits.available_workers
            || dimensions.max_worker_step > limits.available_workers - dimensions.reserved_workers
            || dimensions.max_switches == 0
            || dimensions.switch_cost_cap_ms == 0
            || dimensions.settling_cap_ms == 0
        {
            return Err(Refusal::InvalidDimensions);
        }
        let transition = dimensions.switch_cost_cap_ms
            .checked_add(dimensions.settling_cap_ms).ok_or(Refusal::Budget)?;
        let total = transition.checked_mul(u64::from(dimensions.max_switches)).ok_or(Refusal::Budget)?;
        if dimensions.sample_ms > limits.duration_ms
            || dimensions.minimum_residence_ms > limits.duration_ms
            || dimensions.max_switches > limits.max_switches
            || total > limits.duration_ms || total > limits.max_transition_cost_ms
        {
            return Err(Refusal::Budget);
        }
        Ok(())
    }
}

/// Candidate types only; no OS command, executable, path, arbitrary value
/// or remote instruction is expressible here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlHypothesis {
    OwnedWorkerCount { workers: u16 },
    OwnedIpcBatchSize { units: u16 },
    OwnedCpuPlacement,
    TemporaryHostSetting,
    PersistentHostPolicy,
    SystemSchedulerReplacement,
    ServiceManagement,
    FirmwareOrPrivilegedSetting,
    SecurityWeakening,
    Unknown,
}

/// The initial software fixture supports only two owned-workload hypotheses.
/// Temporary host settings deliberately abstain pending a reviewed adapter.
/// These are not device/runtime support observations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureControlLimits {
    pub max_owned_workers: u16,
    pub max_ipc_batch_units: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlScope {
    OwnedWorkload,
    TemporaryHostExperiment,
}

/// Inputs for testing required decision branches, not authenticated evidence.
/// A true field is not a real authorization, capability, restoration proof or
/// independently issued supervisor token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureEvidence {
    pub scope: ControlScope,
    pub independently_authorized: bool,
    pub independently_supervised: bool,
    pub capability_verified: bool,
    pub previous_qualified_retained: bool,
    pub restoration_prepared: bool,
    pub requested_ms: u64,
    pub remaining_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureDecision {
    StructurallyEligibleForIndependentReview,
}

/// Refusal-only contract fixture. Success does not authorize or perform any
/// change. Real adapters must separately validate scope, safety, ownership,
/// bounds, monotonic expiry, incumbent and transactional restoration.
pub fn review_fixture(
    control: ControlHypothesis,
    bounds: FixtureControlLimits,
    evidence: FixtureEvidence,
) -> Result<FixtureDecision, Refusal> {
    match control {
        ControlHypothesis::PersistentHostPolicy
        | ControlHypothesis::SystemSchedulerReplacement
        | ControlHypothesis::ServiceManagement
        | ControlHypothesis::FirmwareOrPrivilegedSetting
        | ControlHypothesis::SecurityWeakening
        | ControlHypothesis::Unknown => return Err(Refusal::ProhibitedScope),
        ControlHypothesis::OwnedCpuPlacement | ControlHypothesis::TemporaryHostSetting =>
            return Err(Refusal::UnsupportedControl),
        ControlHypothesis::OwnedWorkerCount { workers }
            if workers == 0 || workers > bounds.max_owned_workers => return Err(Refusal::InvalidDimensions),
        ControlHypothesis::OwnedIpcBatchSize { units }
            if units == 0 || units > bounds.max_ipc_batch_units => return Err(Refusal::InvalidDimensions),
        _ => {}
    }
    if evidence.scope != ControlScope::OwnedWorkload { return Err(Refusal::ProhibitedScope); }
    if !evidence.independently_authorized || !evidence.independently_supervised
        || !evidence.capability_verified || !evidence.previous_qualified_retained
    {
        return Err(Refusal::MissingIndependentEvidence);
    }
    if evidence.requested_ms == 0 || evidence.requested_ms > evidence.remaining_ms {
        return Err(Refusal::Expired);
    }
    if !evidence.restoration_prepared {
        return Err(Refusal::RestorationUnverified);
    }
    Ok(FixtureDecision::StructurallyEligibleForIndependentReview)
}

/// Separate restoration outcome, never inferred from successful planning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestorationObservation {
    NotAttempted,
    RestoredAndVerified,
    Failed,
    Unknown,
}

impl RestorationObservation {
    pub fn can_propose_successful_cleanup(self) -> bool {
        self == Self::RestoredAndVerified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dimensions() -> ControllerDimensions {
        ControllerDimensions { sample_ms: 10, threshold_permille: 600, hysteresis_permille: 100,
            minimum_residence_ms: 50, max_worker_step: 2, reserved_workers: 2,
            max_switches: 3, switch_cost_cap_ms: 2, settling_cap_ms: 8 }
    }
    fn limits() -> ExperimentLimits {
        ExperimentLimits { duration_ms: 200, available_workers: 8, minimum_reserved_workers: 2,
            max_switches: 3, max_transition_cost_ms: 30 }
    }
    fn bounds() -> FixtureControlLimits {
        FixtureControlLimits { max_owned_workers: 6, max_ipc_batch_units: 16 }
    }
    fn evidence() -> FixtureEvidence {
        FixtureEvidence { scope: ControlScope::OwnedWorkload, independently_authorized: true,
            independently_supervised: true, capability_verified: true, previous_qualified_retained: true,
            restoration_prepared: true, requested_ms: 50, remaining_ms: 50 }
    }

    #[test]
    fn bounded_static_threshold_and_predictive_hypotheses() {
        assert_eq!(PolicyHypothesis::Static.validate(limits()), Ok(()));
        assert_eq!(PolicyHypothesis::Threshold(dimensions()).validate(limits()), Ok(()));
        assert_eq!(PolicyHypothesis::Predictive(dimensions()).validate(limits()), Ok(()));
        let d = ControllerDimensions { threshold_permille: 950, hysteresis_permille: 100, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::InvalidDimensions));
        let d = ControllerDimensions { threshold_permille: 1001, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::InvalidDimensions));
        let d = ControllerDimensions { minimum_residence_ms: 9, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::InvalidDimensions));
        let d = ControllerDimensions { reserved_workers: 1, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::InvalidDimensions));
        let d = ControllerDimensions { max_worker_step: 7, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::InvalidDimensions));
    }

    #[test]
    fn transition_cost_and_time_are_checked_without_overflow() {
        let d = ControllerDimensions { switch_cost_cap_ms: u64::MAX, ..dimensions() };
        assert_eq!(PolicyHypothesis::Predictive(d).validate(limits()), Err(Refusal::Budget));
        let d = ControllerDimensions { max_switches: 4, ..dimensions() };
        assert_eq!(PolicyHypothesis::Threshold(d).validate(limits()), Err(Refusal::Budget));
        let l = ExperimentLimits { max_transition_cost_ms: 29, ..limits() };
        assert_eq!(PolicyHypothesis::Threshold(dimensions()).validate(l), Err(Refusal::Budget));
        let l = ExperimentLimits { duration_ms: 0, ..limits() };
        assert_eq!(PolicyHypothesis::Static.validate(l), Err(Refusal::InvalidLimits));
    }

    #[test]
    fn prohibited_and_unsupported_controls_always_abstain() {
        for c in [ControlHypothesis::PersistentHostPolicy, ControlHypothesis::SystemSchedulerReplacement,
            ControlHypothesis::ServiceManagement, ControlHypothesis::FirmwareOrPrivilegedSetting,
            ControlHypothesis::SecurityWeakening, ControlHypothesis::Unknown] {
            assert_eq!(review_fixture(c, bounds(), evidence()), Err(Refusal::ProhibitedScope));
        }
        for c in [ControlHypothesis::OwnedCpuPlacement, ControlHypothesis::TemporaryHostSetting] {
            assert_eq!(review_fixture(c, bounds(), evidence()), Err(Refusal::UnsupportedControl));
        }
        assert_eq!(review_fixture(ControlHypothesis::OwnedWorkerCount { workers: 7 }, bounds(), evidence()),
            Err(Refusal::InvalidDimensions));
        assert_eq!(review_fixture(ControlHypothesis::OwnedIpcBatchSize { units: 0 }, bounds(), evidence()),
            Err(Refusal::InvalidDimensions));
    }

    #[test]
    fn fixture_review_requires_all_independent_conditions_and_expiry() {
        let c = ControlHypothesis::OwnedWorkerCount { workers: 2 };
        assert_eq!(review_fixture(c, bounds(), evidence()),
            Ok(FixtureDecision::StructurallyEligibleForIndependentReview));
        for e in [
            FixtureEvidence { independently_authorized: false, ..evidence() },
            FixtureEvidence { independently_supervised: false, ..evidence() },
            FixtureEvidence { capability_verified: false, ..evidence() },
            FixtureEvidence { previous_qualified_retained: false, ..evidence() },
        ] {
            assert_eq!(review_fixture(c, bounds(), e), Err(Refusal::MissingIndependentEvidence));
        }
        assert_eq!(review_fixture(c, bounds(), FixtureEvidence { remaining_ms: 49, ..evidence() }), Err(Refusal::Expired));
        assert_eq!(review_fixture(c, bounds(), FixtureEvidence { requested_ms: 0, ..evidence() }), Err(Refusal::Expired));
        assert_eq!(review_fixture(c, bounds(), FixtureEvidence { restoration_prepared: false, ..evidence() }), Err(Refusal::RestorationUnverified));
        assert_eq!(review_fixture(c, bounds(), FixtureEvidence { scope: ControlScope::TemporaryHostExperiment, ..evidence() }), Err(Refusal::ProhibitedScope));
    }

    #[test]
    fn unknown_and_failed_restoration_are_not_verified_cleanup() {
        for value in [RestorationObservation::NotAttempted, RestorationObservation::Failed, RestorationObservation::Unknown] {
            assert!(!value.can_propose_successful_cleanup());
        }
        assert!(RestorationObservation::RestoredAndVerified.can_propose_successful_cleanup());
    }
}
