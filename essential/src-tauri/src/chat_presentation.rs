//! U03.1 presentation projection of the merged R03.1/R04.1 contracts.
//! No IPC, controller ownership, runtime access, authorization or persistence.
//! A future trusted native coordinator must bind events to the same attempt.
use autoference_core::runtime::stream::StreamEvent;
use autoference_core::task_controller::{DrainReason, JobKind, JobPhase, JobSnapshot, Outcome};
use serde_json::{json, Value};

/// Only report the observed state of a local inference job. A background
/// experiment, a missing snapshot or a stream marker is not a chat session.
pub fn phase_key(snapshot: &JobSnapshot) -> Option<&'static str> {
    if snapshot.kind != JobKind::LocalInference {
        return None;
    }
    Some(match snapshot.phase {
        JobPhase::AwaitingAdmission => "awaiting_admission",
        JobPhase::Starting => "starting",
        JobPhase::Running => "running",
        JobPhase::Draining(DrainReason::Cancel) => "draining_cancel",
        JobPhase::Draining(DrainReason::Complete) => "draining_complete",
        JobPhase::Draining(DrainReason::Fault) => "draining_fault",
        JobPhase::Terminal(Outcome::Cancelled) => "cancelled",
        JobPhase::Terminal(Outcome::Refused) => "refused",
        JobPhase::Terminal(Outcome::Completed) => "completed",
        JobPhase::Terminal(Outcome::Failed) => "failed",
        JobPhase::RecoveryRequired => "recovery_required",
        JobPhase::Paused | JobPhase::Draining(DrainReason::Pause) => return None,
    })
}

/// Internal presentation projection, deliberately not a Tauri command or
/// a research record. Do not retain, log or sync the transient text.
/// Raw token IDs and provider accounting are not needed to render text.
pub fn stream_event(event: StreamEvent) -> Value {
    match event {
        StreamEvent::Chunk { content, .. } => json!({"kind": "chunk", "content": content}),
        StreamEvent::FinalObserved => json!({"kind": "final_observed"}),
        StreamEvent::EndMarker => json!({"kind": "end_marker"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::task_controller::{BackendEvent, TaskController};
    use autoference_core::ResourceAdmission;

    #[test]
    fn cancellation_and_completion_wait_for_native_cleanup() {
        let controller = TaskController::default();
        for cancel in [true, false] {
            let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
            let phase = || phase_key(&controller.snapshot().unwrap().active.unwrap());
            assert_eq!(phase(), Some("awaiting_admission"));
            controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
            assert_eq!(phase(), Some("starting"));
            controller.report(&ticket, BackendEvent::RunningObserved).unwrap();
            assert_eq!(phase(), Some("running"));
            if cancel {
                controller.cancel(ticket.id()).unwrap();
                assert_eq!(phase(), Some("draining_cancel"));
            } else {
                controller.report(&ticket, BackendEvent::WorkComplete).unwrap();
                assert_eq!(phase(), Some("draining_complete"));
            }
            controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
            let snapshot = controller.snapshot().unwrap();
            assert!(snapshot.active.is_none());
            assert_eq!(phase_key(&snapshot.last_terminal.unwrap()),
                       Some(if cancel { "cancelled" } else { "completed" }));
        }
    }

    #[test]
    fn background_and_unknown_admission_do_not_become_chat_execution() {
        let controller = TaskController::default();
        let background = controller.reserve(JobKind::GeneratedExperiment, 1).unwrap();
        assert_eq!(phase_key(&controller.snapshot().unwrap().active.unwrap()), None);
        controller.cancel(background.id()).unwrap();
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Unknown)).unwrap();
        assert_eq!(phase_key(&controller.snapshot().unwrap().last_terminal.unwrap()), Some("refused"));
    }

    #[test]
    fn fault_cleanup_and_unknown_ownership_are_distinct() {
        let controller = TaskController::default();
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
        controller.report(&ticket, BackendEvent::Fault).unwrap();
        assert_eq!(phase_key(&controller.snapshot().unwrap().active.unwrap()), Some("draining_fault"));
        controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        assert_eq!(phase_key(&controller.snapshot().unwrap().last_terminal.unwrap()), Some("failed"));
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        controller.report(&ticket, BackendEvent::OwnershipLost).unwrap();
        assert_eq!(phase_key(&controller.snapshot().unwrap().active.unwrap()), Some("recovery_required"));
    }

    #[test]
    fn stream_projection_keeps_text_separate_from_raw_tokens_and_terminal_state() {
        let text = "<img src=x onerror=alert(1)> 🌱";
        assert_eq!(stream_event(StreamEvent::Chunk { content: text.into(), token_ids: vec![42] }),
                   json!({"kind": "chunk", "content": text}));
        assert_eq!(stream_event(StreamEvent::FinalObserved), json!({"kind": "final_observed"}));
        assert_eq!(stream_event(StreamEvent::EndMarker), json!({"kind": "end_marker"}));
    }
}
