//! Offline cross-contract security regression. Neither fixture grants execution.
use autoference_core::{
    supervision::{ControllerEvent, GuardBudget, StopReason, StopToken},
    workload::policy_fixture::{
        review_fixture, ControlHypothesis, ControlScope, FixtureControlLimits,
        FixtureDecision, FixtureEvidence, Refusal, RestorationObservation,
    },
};
use std::time::{Duration, Instant};

fn limits() -> FixtureControlLimits {
    FixtureControlLimits { max_owned_workers: 4, max_ipc_batch_units: 16 }
}

fn evidence(remaining_ms: u64) -> FixtureEvidence {
    FixtureEvidence {
        scope: ControlScope::OwnedWorkload,
        independently_authorized: true,
        independently_supervised: true,
        capability_verified: true,
        previous_qualified_retained: true,
        restoration_prepared: true,
        requested_ms: 20,
        remaining_ms,
    }
}

#[test]
fn prospective_control_cannot_extend_independent_budget() {
    let now = Instant::now();
    let session = GuardBudget::new(
        100, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_millis(100),
    ).unwrap().begin(now).unwrap();
    let control = ControlHypothesis::OwnedWorkerCount { workers: 2 };
    let remaining = |at| session.remaining(at).as_millis() as u64;
    assert_eq!(review_fixture(control, limits(), evidence(remaining(now))),
        Ok(FixtureDecision::StructurallyEligibleForIndependentReview));
    let late = now + Duration::from_millis(90);
    assert_eq!(review_fixture(control, limits(), evidence(remaining(late))),
        Err(Refusal::Expired));
    let deadline = now + Duration::from_millis(100);
    assert_eq!(session.stop_reason(deadline, None), Some(StopReason::Deadline));
    assert_eq!(review_fixture(control, limits(), evidence(remaining(deadline))),
        Err(Refusal::Expired));
    // Neither planning nor a terminal decision observes cleanup.
    assert!(!RestorationObservation::Unknown.can_propose_successful_cleanup());
}

#[test]
fn prohibited_host_policy_and_stop_channel_remain_separate() {
    let now = Instant::now();
    let session = GuardBudget::new(
        100, StopToken::from_bytes([7; 32]).unwrap(), Duration::from_millis(100),
    ).unwrap().begin(now).unwrap();
    for control in [
        ControlHypothesis::PersistentHostPolicy,
        ControlHypothesis::SystemSchedulerReplacement,
        ControlHypothesis::ServiceManagement,
        ControlHypothesis::FirmwareOrPrivilegedSetting,
        ControlHypothesis::SecurityWeakening,
    ] {
        assert_eq!(review_fixture(control, limits(), evidence(100)),
            Err(Refusal::ProhibitedScope));
    }
    let wrong = StopToken::from_bytes([8; 32]).unwrap().stop_frame();
    assert_eq!(session.stop_reason(now, Some(ControllerEvent::Stop(wrong))),
        Some(StopReason::ProtocolFault));
    assert_eq!(session.stop_reason(now, Some(ControllerEvent::ControllerLost)),
        Some(StopReason::ControllerLost));
    let stop = StopToken::from_bytes([7; 32]).unwrap().stop_frame();
    assert_eq!(session.stop_reason(now, Some(ControllerEvent::Stop(stop))),
        Some(StopReason::Cancelled));
    for observation in [RestorationObservation::NotAttempted,
        RestorationObservation::Failed, RestorationObservation::Unknown] {
        assert!(!observation.can_propose_successful_cleanup());
    }
}
