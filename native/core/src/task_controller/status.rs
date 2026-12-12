//! R04.1: read-only projection of the single managed native controller.
//! No commands to reserve, start, pause, report backend events or signal work.
//! An unavailable snapshot is not an idle controller.
use super::{
    ControllerError, ControllerSnapshot, DrainReason, JobKind, JobPhase, JobSnapshot, Outcome,
};
use serde_json::{json, Value};

fn kind(value: JobKind) -> &'static str {
    match value {
        JobKind::LocalInference => "local_inference",
        JobKind::InferenceBenchmark => "inference_benchmark",
        JobKind::GeneratedExperiment => "generated_experiment",
    }
}

fn job(snapshot: JobSnapshot) -> Value {
    let (phase, drain_reason, outcome) = match snapshot.phase {
        JobPhase::AwaitingAdmission => ("awaiting_admission", None, None),
        JobPhase::Starting => ("starting", None, None),
        JobPhase::Running => ("running", None, None),
        JobPhase::Paused => ("paused", None, None),
        JobPhase::RecoveryRequired => ("recovery_required", None, None),
        JobPhase::Draining(reason) => ("draining", Some(match reason {
            DrainReason::Cancel => "cancel",
            DrainReason::Pause => "pause",
            DrainReason::Complete => "complete",
            DrainReason::Fault => "fault",
        }), None),
        JobPhase::Terminal(outcome) => ("terminal", None, Some(match outcome {
            Outcome::Cancelled => "cancelled",
            Outcome::Refused => "refused",
            Outcome::Completed => "completed",
            Outcome::Failed => "failed",
        })),
    };
    json!({
        "id": snapshot.id.local_label(),
        "kind": kind(snapshot.kind),
        "phase": phase,
        "drain_reason": drain_reason,
        "outcome": outcome,
        "completed_units": snapshot.completed_units,
        "planned_units": snapshot.planned_units,
    })
}

/// Capture the inspection flag and the job records under the same controller lock.
pub fn controller_status_json(controller: &super::TaskController) -> Value {
    let result = controller.snapshot_with_inspection();
    let inspecting = result.as_ref().ok().map(|(_, active)| *active);
    let mut status = status_json(result.map(|(jobs, _)| jobs));
    status["inspection_active"] = json!(inspecting);
    status
}

pub fn status_json(result: Result<ControllerSnapshot, ControllerError>) -> Value {
    let (state, active, paused, last_terminal) = match result {
        Ok(snapshot) => (
            "available",
            snapshot.active.map(job),
            snapshot.paused.map(job),
            snapshot.last_terminal.map(job),
        ),
        Err(_) => ("unavailable", None, None, None),
    };
    json!({
        "schema": "essential-local-task-status-v1",
        "state": state,
        "active": active,
        "paused": paused,
        "last_terminal": last_terminal,
        "execution_enabled": false,
        "control_enabled": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{BackendEvent, TaskController};
    use crate::ResourceAdmission;
    use std::sync::Arc;

    #[test]
    fn unavailable_is_not_reported_as_available_idle() {
        let controller = TaskController::default();
        assert!(status_json(controller.snapshot()).get("inspection_active").is_none());
        let idle = controller_status_json(&controller);
        let unavailable = status_json(Err(ControllerError::Poisoned));
        assert_eq!(idle["state"], "available");
        assert_eq!(idle["inspection_active"], false);
        let reader = controller.reserve_inspection().unwrap();
        let reading = controller_status_json(&controller);
        assert_eq!(reading["inspection_active"], true);
        assert!(reading["active"].is_null());
        drop(reader);
        assert_eq!(controller_status_json(&controller)["inspection_active"], false);
        let _ = std::panic::catch_unwind(|| {
            let _guard = controller.state.lock().unwrap();
            panic!("synthetic controller failure");
        });
        let failed = controller_status_json(&controller);
        assert_eq!(failed["state"], "unavailable");
        assert_eq!(failed.get("inspection_active"), Some(&Value::Null));
        assert_eq!(unavailable["state"], "unavailable");
        for value in [idle, unavailable] {
            for field in ["active", "paused", "last_terminal"] {
                assert!(value[field].is_null());
            }
            assert_eq!(value["execution_enabled"], false);
            assert_eq!(value["control_enabled"], false);
        }
    }

    #[test]
    fn successive_views_observe_same_native_attempt_and_actual_cleanup() {
        let controller = Arc::new(TaskController::default());
        let first_view = Arc::clone(&controller);
        let ticket = controller.reserve(JobKind::InferenceBenchmark, 10).unwrap();
        let initial = status_json(first_view.snapshot());
        let label = ticket.id().local_label();
        assert_eq!(initial["active"]["id"].as_str(), Some(label.as_str()));
        assert_eq!(initial["active"]["phase"], "awaiting_admission");
        drop(first_view);
        controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
        controller.report(&ticket, BackendEvent::RunningObserved).unwrap();
        controller.report(&ticket, BackendEvent::Progress(4)).unwrap();
        let next_view = Arc::clone(&controller);
        let running = status_json(next_view.snapshot());
        assert_eq!(running["active"]["id"], initial["active"]["id"]);
        assert_eq!(running["active"]["phase"], "running");
        assert_eq!(running["active"]["completed_units"], 4);
        controller.cancel(ticket.id()).unwrap();
        controller.cancel(ticket.id()).unwrap();
        let draining = status_json(next_view.snapshot());
        assert_eq!(draining["active"]["phase"], "draining");
        assert_eq!(draining["active"]["drain_reason"], "cancel");
        assert!(draining["last_terminal"].is_null());
        controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        let stopped = status_json(next_view.snapshot());
        assert!(stopped["active"].is_null());
        assert_eq!(stopped["last_terminal"]["phase"], "terminal");
        assert_eq!(stopped["last_terminal"]["outcome"], "cancelled");
        assert_eq!(stopped["last_terminal"]["id"], initial["active"]["id"]);
        assert_eq!(stopped["execution_enabled"], false);
        assert_eq!(stopped["control_enabled"], false);
    }

    #[test]
    fn ownership_loss_is_not_idle_and_never_grants_control() {
        let controller = TaskController::default();
        let ticket = controller.reserve(JobKind::GeneratedExperiment, 1).unwrap();
        controller.report(&ticket, BackendEvent::OwnershipLost).unwrap();
        let value = status_json(controller.snapshot());
        assert_eq!(value["active"]["phase"], "recovery_required");
        assert!(value["last_terminal"].is_null());
        assert_eq!(value["execution_enabled"], false);
        assert_eq!(value["control_enabled"], false);
        assert!(matches!(controller.reserve(JobKind::LocalInference, 1), Err(ControllerError::RecoveryRequired)));
    }
}
