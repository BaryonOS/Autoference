//! R04.1: one local owned-task controller, not an OS scheduler.
//! Pure in-memory lifecycle and conflict handling. The trusted native owner
//! must independently obtain fresh admission and enforce cleanup; neither a
//! reservation nor a UI status grants process/resource authority.
use crate::ResourceAdmission;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard, Weak};

const MAX_PROGRESS_UNITS: u32 = 1_000_000;

// Unique only within this native process; never persist as recovery identity.
static LAST_JOB_ID: Mutex<u64> = Mutex::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobId(u64);

impl JobId {
    /// Lossless presentation label, scoped to this native process lifetime.
    /// Not a persistent identity, device identifier, or authority token.
    pub fn local_label(self) -> String {
        self.0.to_string()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobKind {
    LocalInference,
    InferenceBenchmark,
    GeneratedExperiment,
}

impl JobKind {
    fn background(self) -> bool {
        self != Self::LocalInference
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DrainReason {
    Cancel,
    Pause,
    Complete,
    Fault,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Cancelled,
    Refused,
    Completed,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobPhase {
    AwaitingAdmission,
    Starting,
    Running,
    Draining(DrainReason),
    Paused,
    Terminal(Outcome),
    RecoveryRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobSnapshot {
    pub id: JobId,
    pub kind: JobKind,
    pub phase: JobPhase,
    pub completed_units: u32,
    pub planned_units: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ControllerSnapshot {
    pub active: Option<JobSnapshot>,
    pub paused: Option<JobSnapshot>,
    pub last_terminal: Option<JobSnapshot>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControllerError {
    Poisoned,
    InvalidProgress,
    IdExhausted,
    Busy,
    BackgroundBusyCanPause,
    PausedJobExists,
    RecoveryRequired,
    StaleJob,
    InvalidTransition,
    UnsupportedPause,
}

/// Expiry belongs to the new timed report interface, not the existing
/// controller error contract used by untimed callers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimedReportError {
    Controller(ControllerError),
    ObservationExpired,
}

impl From<ControllerError> for TimedReportError {
    fn from(error: ControllerError) -> Self { Self::Controller(error) }
}

impl TimedReportError {
    pub fn into_controller_error(self) -> ControllerError {
        match self {
            Self::Controller(error) => error,
            Self::ObservationExpired => ControllerError::InvalidTransition,
        }
    }
}

/// An in-process backend correlation handle, not a guard or admission
/// capability. No public constructor or serialized token. The Arc allocation
/// prevents delayed events from another controller or prior attempt matching
/// a reused numerical UI ID. Never persist or send it to the renderer.
#[derive(Clone)]
pub struct BackendTicket {
    id: JobId,
    identity: Arc<()>,
}

impl BackendTicket {
    pub fn id(&self) -> JobId {
        self.id
    }
}

/// Only a trusted native backend observing the actual admission/owned
/// workload may report these events. This contract does not authenticate
/// evidence or independently establish it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendEvent {
    Admission(ResourceAdmission),
    RunningObserved,
    Progress(u32),
    WorkComplete,
    Fault,
    CleanupObserved { confirmed: bool },
    OwnershipLost,
}

struct Active {
    snapshot: JobSnapshot,
    identity: Arc<()>,
}

#[derive(Default)]
struct State {
    inspection: Weak<()>,
    active: Option<Active>,
    paused: Option<JobSnapshot>,
    last_terminal: Option<JobSnapshot>,
}

impl State {
    fn active_for(&mut self, ticket: &BackendTicket) -> Result<&mut Active, ControllerError> {
        self.active.as_mut().filter(|a| {
            a.snapshot.id == ticket.id && Arc::ptr_eq(&a.identity, &ticket.identity)
        }).ok_or(ControllerError::StaleJob)
    }

    fn allocate(&mut self, kind: JobKind, planned_units: u32) -> Result<BackendTicket, ControllerError> {
        if planned_units == 0 || planned_units > MAX_PROGRESS_UNITS {
            return Err(ControllerError::InvalidProgress);
        }
        // One monotonically increasing process-local sequence across all
        // controller instances. No reuse after a controller is dropped.
        // Lock order is per-controller State, then this short ID allocator.
        let id = {
            let mut last = LAST_JOB_ID.lock().map_err(|_| ControllerError::Poisoned)?;
            let next = last.checked_add(1).ok_or(ControllerError::IdExhausted)?;
            *last = next;
            JobId(next)
        };
        let identity = Arc::new(());
        self.active = Some(Active {
            snapshot: JobSnapshot {
                id, kind, phase: JobPhase::AwaitingAdmission, completed_units: 0, planned_units,
            },
            identity: Arc::clone(&identity),
        });
        Ok(BackendTicket { id, identity })
    }

    fn release(&mut self, phase: JobPhase) {
        let mut snapshot = self.active.take().expect("active entry under controller lock").snapshot;
        snapshot.phase = phase;
        if phase == JobPhase::Paused {
            self.paused = Some(snapshot);
        } else {
            self.last_terminal = Some(snapshot);
        }
    }

    fn confirm_cleanup(&mut self, phase: JobPhase) -> Result<JobPhase, ControllerError> {
        let released = match phase {
            JobPhase::Draining(DrainReason::Cancel) => JobPhase::Terminal(Outcome::Cancelled),
            JobPhase::Draining(DrainReason::Pause) => JobPhase::Paused,
            JobPhase::Draining(DrainReason::Complete) => JobPhase::Terminal(Outcome::Completed),
            JobPhase::Draining(DrainReason::Fault) => JobPhase::Terminal(Outcome::Failed),
            JobPhase::RecoveryRequired => return Err(ControllerError::RecoveryRequired),
            _ => return Err(ControllerError::InvalidTransition),
        };
        self.release(released);
        Ok(released)
    }

    fn check_idle(&self, requested: Option<JobKind>) -> Result<(), ControllerError> {
        if self.inspection.strong_count() != 0 {
            return Err(ControllerError::Busy);
        }
        if let Some(active) = &self.active {
            if active.snapshot.phase == JobPhase::RecoveryRequired {
                return Err(ControllerError::RecoveryRequired);
            }
            if requested == Some(JobKind::LocalInference) && active.snapshot.kind.background()
                && self.paused.is_none()
                && matches!(active.snapshot.phase, JobPhase::AwaitingAdmission | JobPhase::Starting | JobPhase::Running)
            {
                return Err(ControllerError::BackgroundBusyCanPause);
            }
            return Err(ControllerError::Busy);
        }
        Ok(())
    }
}

/// Share this controller instance between trusted native tasks and successive
/// UI sessions. No worker/thread creation, task queue, autonomous preemption,
/// OS-wide monitoring, disk persistence or implicit resume.
#[derive(Default)]
pub struct TaskController {
    state: Mutex<State>,
}

/// Move into the blocking reader. Dropping the UI request must not release
/// the slot while native work is still in flight. This grants no job authority.
#[must_use]
pub struct InspectionPermit {
    _owner: Arc<()>,
}

impl TaskController {
    fn lock(&self) -> Result<MutexGuard<'_, State>, ControllerError> {
        self.state.lock().map_err(|_| ControllerError::Poisoned)
    }

    pub fn snapshot(&self) -> Result<ControllerSnapshot, ControllerError> {
        self.snapshot_with_inspection().map(|(jobs, _)| jobs)
    }

    fn snapshot_with_inspection(&self) -> Result<(ControllerSnapshot, bool), ControllerError> {
        let state = self.lock()?;
        let jobs = ControllerSnapshot {
            active: state.active.as_ref().map(|a| a.snapshot),
            paused: state.paused,
            last_terminal: state.last_terminal,
        };
        Ok((jobs, state.inspection.strong_count() != 0))
    }

    /// A bounded local observation has no admission, launch or backend events.
    pub fn reserve_inspection(&self) -> Result<InspectionPermit, ControllerError> {
        let mut state = self.lock()?;
        state.check_idle(None)?;
        let owner = Arc::new(());
        state.inspection = Arc::downgrade(&owner);
        Ok(InspectionPermit { _owner: owner })
    }

    /// Reserve one local slot, initially awaiting separate fresh admission.
    /// A foreground request may suggest a user-directed background pause,
    /// never automatically preempt, queue, start or allocate OS resources.
    pub fn reserve(&self, kind: JobKind, planned_units: u32) -> Result<BackendTicket, ControllerError> {
        let mut state = self.lock()?;
        state.check_idle(Some(kind))?;
        if state.paused.is_some() && kind.background() {
            return Err(ControllerError::PausedJobExists);
        }
        state.allocate(kind, planned_units)
    }

    /// Explicit new attempt after a clean pause. Old tickets and progress
    /// cannot authorize reuse of a previous workload or admission decision.
    pub fn resume(&self, id: JobId) -> Result<BackendTicket, ControllerError> {
        let mut state = self.lock()?;
        state.check_idle(Some(JobKind::InferenceBenchmark))?;
        let paused = state.paused.filter(|s| s.id == id).ok_or(ControllerError::StaleJob)?;
        let ticket = state.allocate(paused.kind, paused.planned_units)?;
        state.paused = None;
        Ok(ticket)
    }

    /// Idempotent cancellation of this exact current/parked/last terminal job.
    /// Cancellation of a started workload does not release the active slot
    /// until independent cleanup is actually confirmed.
    pub fn cancel(&self, id: JobId) -> Result<(), ControllerError> {
        let mut state = self.lock()?;
        if let Some(active) = state.active.as_mut().filter(|a| a.snapshot.id == id) {
            match active.snapshot.phase {
                JobPhase::AwaitingAdmission => state.release(JobPhase::Terminal(Outcome::Cancelled)),
                JobPhase::Starting | JobPhase::Running | JobPhase::Draining(DrainReason::Pause | DrainReason::Complete) => {
                    active.snapshot.phase = JobPhase::Draining(DrainReason::Cancel);
                }
                JobPhase::Draining(DrainReason::Cancel | DrainReason::Fault) => {}
                JobPhase::RecoveryRequired => return Err(ControllerError::RecoveryRequired),
                _ => return Err(ControllerError::InvalidTransition),
            }
            return Ok(());
        }
        if state.paused.is_some_and(|s| s.id == id) {
            let mut snapshot = state.paused.take().unwrap();
            snapshot.phase = JobPhase::Terminal(Outcome::Cancelled);
            state.last_terminal = Some(snapshot);
            return Ok(());
        }
        if state.last_terminal.is_some_and(|s| s.id == id) {
            return Ok(());
        }
        Err(ControllerError::StaleJob)
    }

    /// Pause means controlled stop and cleanup, not suspending a process
    /// while holding scarce resources. Only background jobs may be parked.
    pub fn pause(&self, id: JobId) -> Result<(), ControllerError> {
        let mut state = self.lock()?;
        if state.paused.is_some_and(|s| s.id == id) {
            return Ok(());
        }
        if state.paused.is_some() {
            return Err(ControllerError::PausedJobExists);
        }
        let active = state.active.as_mut().filter(|a| a.snapshot.id == id).ok_or(ControllerError::StaleJob)?;
        if !active.snapshot.kind.background() {
            return Err(ControllerError::UnsupportedPause);
        }
        match active.snapshot.phase {
            JobPhase::AwaitingAdmission => state.release(JobPhase::Paused),
            JobPhase::Starting | JobPhase::Running => active.snapshot.phase = JobPhase::Draining(DrainReason::Pause),
            JobPhase::Draining(DrainReason::Pause) => {}
            JobPhase::RecoveryRequired => return Err(ControllerError::RecoveryRequired),
            _ => return Err(ControllerError::InvalidTransition),
        }
        Ok(())
    }

    /// A delayed work failure cannot replace a stop already in progress.
    /// Actual cleanup faults still use BackendEvent::Fault.
    pub fn fault_if_active(&self, ticket: &BackendTicket) -> Result<(), ControllerError> {
        let mut state = self.lock()?;
        let active = state.active_for(ticket)?;
        match active.snapshot.phase {
            JobPhase::Starting | JobPhase::Running => {
                active.snapshot.phase = JobPhase::Draining(DrainReason::Fault);
                Ok(())
            }
            JobPhase::Draining(_) => Ok(()),
            JobPhase::RecoveryRequired => Err(ControllerError::RecoveryRequired),
            _ => Err(ControllerError::InvalidTransition),
        }
    }

    /// Confirm observed cleanup and return this job's disposition before another job can start.
    /// Sample the optional stop flag under the same lock. Only an otherwise
    /// successful job can change disposition here. A fault stays a fault.
    pub fn confirm_cleanup(&self, ticket: &BackendTicket, cancel: Option<&AtomicBool>)
        -> Result<JobPhase, ControllerError> {
        let mut state = self.lock()?;
        let phase = state.active_for(ticket)?.snapshot.phase;
        let phase = match phase {
            JobPhase::Draining(DrainReason::Complete) if cancel.is_some_and(|flag| flag.load(Ordering::Acquire))
                => JobPhase::Draining(DrainReason::Cancel),
            phase => phase,
        };
        state.confirm_cleanup(phase)
    }

    pub fn report(&self, ticket: &BackendTicket, event: BackendEvent) -> Result<(), ControllerError> {
        self.report_before(ticket, event, None).map_err(TimedReportError::into_controller_error)
    }

    /// A monitored event must remain current even while waiting for the controller lock.
    pub fn report_before(&self, ticket: &BackendTicket, event: BackendEvent,
        valid_until: Option<std::time::Instant>) -> Result<(), TimedReportError> {
        let mut state = self.lock()?;
        let active = state.active_for(ticket)?;
        let phase = active.snapshot.phase;
        if phase == JobPhase::RecoveryRequired {
            return Err(ControllerError::RecoveryRequired.into());
        }
        // A stale positive observation cannot authorize progress or completion.
        // Negative evidence from the same active ticket still requires a stop
        // or recovery. A delayed work fault must not replace a prior drain.
        if valid_until.is_some_and(|end| std::time::Instant::now() >= end) {
            match (phase, event) {
                (JobPhase::Draining(_), BackendEvent::Fault) => return Ok(()),
                (_, BackendEvent::Fault | BackendEvent::OwnershipLost
                    | BackendEvent::CleanupObserved { confirmed: false }
                    | BackendEvent::Admission(ResourceAdmission::Unknown | ResourceAdmission::Rejected)) => {}
                _ => return Err(TimedReportError::ObservationExpired),
            }
        }
        match (phase, event) {
            (JobPhase::AwaitingAdmission, BackendEvent::Admission(ResourceAdmission::Admitted)) => {
                active.snapshot.phase = JobPhase::Starting;
            }
            (JobPhase::AwaitingAdmission, BackendEvent::Admission(ResourceAdmission::Unknown | ResourceAdmission::Rejected)) => {
                state.release(JobPhase::Terminal(Outcome::Refused));
            }
            (JobPhase::Starting, BackendEvent::RunningObserved) => {
                active.snapshot.phase = JobPhase::Running;
            }
            (JobPhase::Running, BackendEvent::Progress(units)) => {
                if units < active.snapshot.completed_units || units > active.snapshot.planned_units {
                    return Err(ControllerError::InvalidProgress.into());
                }
                active.snapshot.completed_units = units;
            }
            (JobPhase::Running, BackendEvent::WorkComplete) => {
                active.snapshot.phase = JobPhase::Draining(DrainReason::Complete);
            }
            (JobPhase::Starting | JobPhase::Running | JobPhase::Draining(_), BackendEvent::Fault) => {
                active.snapshot.phase = JobPhase::Draining(DrainReason::Fault);
            }
            (_, BackendEvent::CleanupObserved { confirmed: true }) => {
                state.confirm_cleanup(phase)?;
            }
            (_, BackendEvent::CleanupObserved { confirmed: false } | BackendEvent::OwnershipLost) => {
                active.snapshot.phase = JobPhase::RecoveryRequired;
            }
            _ => return Err(ControllerError::InvalidTransition.into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::thread;

    fn start(controller: &TaskController, kind: JobKind) -> BackendTicket {
        let ticket = controller.reserve(kind, 10).unwrap();
        controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
        controller.report(&ticket, BackendEvent::RunningObserved).unwrap();
        ticket
    }

    #[test]
    fn cleanup_returns_the_disposition_at_release_even_after_late_cancellation() {
        let controller = TaskController::default();
        let first = start(&controller, JobKind::InferenceBenchmark);
        assert_eq!(controller.confirm_cleanup(&first, None), Err(ControllerError::InvalidTransition));
        controller.report(&first, BackendEvent::WorkComplete).unwrap();
        controller.cancel(first.id()).unwrap();
        let receipt = controller.confirm_cleanup(&first, None).unwrap();

        let next = start(&controller, JobKind::InferenceBenchmark);
        assert_eq!(controller.confirm_cleanup(&first, None), Err(ControllerError::StaleJob));
        controller.report(&next, BackendEvent::Fault).unwrap();
        assert_eq!(controller.confirm_cleanup(&next, Some(&AtomicBool::new(true))), Ok(JobPhase::Terminal(Outcome::Failed)));
        assert_eq!(receipt, JobPhase::Terminal(Outcome::Cancelled));

        let paused = start(&controller, JobKind::GeneratedExperiment);
        controller.pause(paused.id()).unwrap();
        assert_eq!(controller.confirm_cleanup(&paused, None), Ok(JobPhase::Paused));
    }

    #[test]
    fn expired_observations_leave_progress_and_completion_unchanged() {
        let controller = TaskController::default();
        let ticket = start(&controller, JobKind::InferenceBenchmark);
        let before = controller.snapshot().unwrap();
        let expired = Some(std::time::Instant::now());
        for event in [BackendEvent::Progress(1), BackendEvent::WorkComplete] {
            assert_eq!(controller.report_before(&ticket, event, expired), Err(TimedReportError::ObservationExpired));
            assert_eq!(controller.snapshot().unwrap(), before);
        }
    }

    #[test]
    fn expired_negative_ownership_reports_still_require_recovery() {
        for event in [BackendEvent::OwnershipLost, BackendEvent::CleanupObserved { confirmed: false }] {
            let controller = TaskController::default();
            let ticket = start(&controller, JobKind::InferenceBenchmark);
            let expired = Some(std::time::Instant::now());
            controller.report_before(&ticket, event, expired).unwrap();
            assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::RecoveryRequired);
            assert!(matches!(controller.reserve(JobKind::LocalInference, 1), Err(ControllerError::RecoveryRequired)));
        }
        let controller = TaskController::default();
        let ticket = start(&controller, JobKind::InferenceBenchmark);
        controller.report(&ticket, BackendEvent::WorkComplete).unwrap();
        assert_eq!(controller.report_before(&ticket, BackendEvent::CleanupObserved { confirmed: true },
            Some(std::time::Instant::now())), Err(TimedReportError::ObservationExpired));
        assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::Draining(DrainReason::Complete));
    }

    #[test]
    fn expired_admission_refusal_still_releases_the_job() {
        for admission in [ResourceAdmission::Rejected, ResourceAdmission::Unknown] {
            let controller = TaskController::default();
            let ticket = controller.reserve(JobKind::InferenceBenchmark, 10).unwrap();
            controller.report_before(&ticket, BackendEvent::Admission(admission), Some(std::time::Instant::now())).unwrap();
            assert!(controller.snapshot().unwrap().active.is_none());
            assert!(controller.reserve(JobKind::LocalInference, 1).is_ok());
        }
        let controller = TaskController::default();
        let ticket = controller.reserve(JobKind::InferenceBenchmark, 10).unwrap();
        assert_eq!(controller.report_before(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted),
            Some(std::time::Instant::now())), Err(TimedReportError::ObservationExpired));
    }

    #[test]
    fn expired_fault_stops_the_current_job_without_overwriting_a_drain() {
        for running in [false, true] {
            let controller = TaskController::default();
            let ticket = controller.reserve(JobKind::InferenceBenchmark, 10).unwrap();
            controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
            if running { controller.report(&ticket, BackendEvent::RunningObserved).unwrap(); }
            controller.report_before(&ticket, BackendEvent::Fault, Some(std::time::Instant::now())).unwrap();
            assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::Draining(DrainReason::Fault));
        }
        let controller = TaskController::default();
        let ticket = start(&controller, JobKind::InferenceBenchmark);
        controller.cancel(ticket.id()).unwrap();
        controller.report_before(&ticket, BackendEvent::Fault, Some(std::time::Instant::now())).unwrap();
        assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::Draining(DrainReason::Cancel));
    }

    #[test]
    fn controller_error_keeps_its_original_exhaustive_contract() {
        fn classify(error: ControllerError) -> u8 {
            match error {
                ControllerError::Poisoned => 0,
                ControllerError::InvalidProgress => 1,
                ControllerError::IdExhausted => 2,
                ControllerError::Busy => 3,
                ControllerError::BackgroundBusyCanPause => 4,
                ControllerError::PausedJobExists => 5,
                ControllerError::RecoveryRequired => 6,
                ControllerError::StaleJob => 7,
                ControllerError::InvalidTransition => 8,
                ControllerError::UnsupportedPause => 9,
            }
        }
        assert_eq!(classify(TimedReportError::ObservationExpired.into_controller_error()), 8);
    }

    #[test]
    fn blocking_reader_holds_slot_across_views_and_preserves_a_paused_job() {
        let controller = TaskController::default();
        let old = start(&controller, JobKind::InferenceBenchmark);
        assert!(matches!(controller.reserve_inspection(), Err(ControllerError::Busy)));
        controller.pause(old.id()).unwrap();
        controller.report(&old, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        let paused = controller.snapshot().unwrap();
        let permit = controller.reserve_inspection().unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            wait.recv().unwrap();
            drop(permit);
        });
        let ControllerSnapshot {active, paused: held, last_terminal} = controller.snapshot().unwrap();
        assert_eq!(ControllerSnapshot {active, paused: held, last_terminal}, paused);
        assert!(matches!(controller.reserve_inspection(), Err(ControllerError::Busy)));
        assert!(matches!(controller.reserve(JobKind::LocalInference, 1), Err(ControllerError::Busy)));
        assert!(matches!(controller.resume(old.id()), Err(ControllerError::Busy)));
        release.send(()).unwrap();
        worker.join().unwrap();
        assert_eq!(controller.snapshot().unwrap(), paused);
        let fresh = controller.resume(old.id()).unwrap();
        controller.report(&fresh, BackendEvent::OwnershipLost).unwrap();
        assert!(matches!(controller.reserve_inspection(), Err(ControllerError::RecoveryRequired)));
    }

    #[test]
    fn concurrent_reservations_cannot_overlap() {
        let controller = Arc::new(TaskController::default());
        let barrier = Arc::new(Barrier::new(3));
        let workers: Vec<_> = [JobKind::InferenceBenchmark, JobKind::GeneratedExperiment]
            .into_iter().map(|kind| {
                let c = Arc::clone(&controller);
                let b = Arc::clone(&barrier);
                thread::spawn(move || {
                    b.wait();
                    c.reserve(kind, 10).is_ok()
                })
            }).collect();
        barrier.wait();
        let outcomes: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
        assert_eq!(outcomes.iter().filter(|&&won| won).count(), 1);
        assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::AwaitingAdmission);
    }

    #[test]
    fn ui_restart_reads_backend_state_and_cancel_is_idempotent() {
        let controller = Arc::new(TaskController::default());
        let first_view = Arc::clone(&controller);
        let ticket = start(&controller, JobKind::LocalInference);
        controller.report(&ticket, BackendEvent::Progress(3)).unwrap();
        drop(first_view);
        let second_view = Arc::clone(&controller);
        assert_eq!(second_view.snapshot().unwrap().active.unwrap().completed_units, 3);
        second_view.cancel(ticket.id()).unwrap();
        second_view.cancel(ticket.id()).unwrap();
        assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::Draining(DrainReason::Cancel));
        assert!(matches!(controller.reserve(JobKind::InferenceBenchmark, 10), Err(ControllerError::Busy)));
        controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        second_view.cancel(ticket.id()).unwrap();
        assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase, JobPhase::Terminal(Outcome::Cancelled));
    }

    #[test]
    fn foreground_pause_waits_for_cleanup_and_resume_requires_new_admission() {
        let controller = TaskController::default();
        let old = start(&controller, JobKind::InferenceBenchmark);
        controller.report(&old, BackendEvent::Progress(4)).unwrap();
        assert!(matches!(controller.reserve(JobKind::LocalInference, 10), Err(ControllerError::BackgroundBusyCanPause)));
        controller.pause(old.id()).unwrap();
        controller.pause(old.id()).unwrap();
        assert!(matches!(controller.reserve(JobKind::LocalInference, 10), Err(ControllerError::Busy)));
        controller.report(&old, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        assert_eq!(controller.snapshot().unwrap().paused.unwrap().completed_units, 4);
        let foreground = start(&controller, JobKind::LocalInference);
        assert_eq!(controller.pause(foreground.id()), Err(ControllerError::PausedJobExists));
        assert!(matches!(controller.resume(old.id()), Err(ControllerError::Busy)));
        controller.report(&foreground, BackendEvent::WorkComplete).unwrap();
        controller.report(&foreground, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        let resumed = controller.resume(old.id()).unwrap();
        assert_ne!(resumed.id(), old.id());
        let active = controller.snapshot().unwrap().active.unwrap();
        assert_eq!(active.phase, JobPhase::AwaitingAdmission);
        assert_eq!(active.completed_units, 0);
        assert_eq!(controller.report(&old, BackendEvent::RunningObserved), Err(ControllerError::StaleJob));
        assert_eq!(controller.report(&resumed, BackendEvent::RunningObserved), Err(ControllerError::InvalidTransition));
    }

    #[test]
    fn stale_or_foreign_tickets_and_invalid_progress_do_not_change_state() {
        let first = TaskController::default();
        let second = TaskController::default();
        let a = start(&first, JobKind::LocalInference);
        let b = start(&second, JobKind::LocalInference);
        assert_ne!(a.id(), b.id());
        assert_eq!(first.report(&b, BackendEvent::Fault), Err(ControllerError::StaleJob));
        assert_eq!(first.pause(a.id()), Err(ControllerError::UnsupportedPause));
        first.report(&a, BackendEvent::Progress(4)).unwrap();
        for bad in [3, 11] {
            assert_eq!(first.report(&a, BackendEvent::Progress(bad)), Err(ControllerError::InvalidProgress));
        }
        assert_eq!(first.snapshot().unwrap().active.unwrap().completed_units, 4);
        assert_eq!(first.report(&a, BackendEvent::CleanupObserved { confirmed: true }), Err(ControllerError::InvalidTransition));
    }

    #[test]
    fn foreign_controller_ids_cannot_cancel_pause_or_resume_unrelated_jobs() {
        let first = TaskController::default();
        let second = TaskController::default();
        let a = start(&first, JobKind::GeneratedExperiment);
        let b = start(&second, JobKind::GeneratedExperiment);
        assert_ne!(a.id(), b.id());
        assert_eq!(first.cancel(b.id()), Err(ControllerError::StaleJob));
        assert_eq!(first.pause(b.id()), Err(ControllerError::StaleJob));
        assert_eq!(first.snapshot().unwrap().active.unwrap().phase, JobPhase::Running);
        assert_eq!(second.cancel(a.id()), Err(ControllerError::StaleJob));

        first.pause(a.id()).unwrap();
        second.pause(b.id()).unwrap();
        first.report(&a, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        second.report(&b, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        assert_eq!(first.cancel(b.id()), Err(ControllerError::StaleJob));
        assert_eq!(first.pause(b.id()), Err(ControllerError::PausedJobExists));
        assert!(matches!(first.resume(b.id()), Err(ControllerError::StaleJob)));
        assert_eq!(first.snapshot().unwrap().paused.unwrap().id, a.id());
        let resumed = first.resume(a.id()).unwrap();
        assert_ne!(resumed.id(), a.id());
        assert_ne!(resumed.id(), b.id());
        drop(second);
        let third = TaskController::default();
        let new = third.reserve(JobKind::LocalInference, 1).unwrap();
        assert_ne!(new.id(), b.id());
    }

    #[test]
    fn cancellation_before_admission_and_late_completion_fail_closed() {
        let controller = TaskController::default();
        let pending = controller.reserve(JobKind::LocalInference, 1).unwrap();
        controller.cancel(pending.id()).unwrap();
        assert_eq!(controller.report(&pending, BackendEvent::Admission(ResourceAdmission::Admitted)), Err(ControllerError::StaleJob));
        let running = start(&controller, JobKind::LocalInference);
        controller.report(&running, BackendEvent::WorkComplete).unwrap();
        controller.cancel(running.id()).unwrap();
        controller.report(&running, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase, JobPhase::Terminal(Outcome::Cancelled));
        for decision in [ResourceAdmission::Unknown, ResourceAdmission::Rejected] {
            let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
            controller.report(&ticket, BackendEvent::Admission(decision)).unwrap();
            assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase, JobPhase::Terminal(Outcome::Refused));
        }
    }

    #[test]
    fn unverified_cleanup_or_ownership_loss_blocks_all_new_work() {
        for failure in [BackendEvent::CleanupObserved { confirmed: false }, BackendEvent::OwnershipLost] {
            let controller = TaskController::default();
            let ticket = start(&controller, JobKind::GeneratedExperiment);
            controller.cancel(ticket.id()).unwrap();
            controller.report(&ticket, failure).unwrap();
            assert_eq!(controller.snapshot().unwrap().active.unwrap().phase, JobPhase::RecoveryRequired);
            assert!(matches!(controller.reserve(JobKind::LocalInference, 1), Err(ControllerError::RecoveryRequired)));
            assert_eq!(controller.cancel(ticket.id()), Err(ControllerError::RecoveryRequired));
            assert_eq!(controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }), Err(ControllerError::RecoveryRequired));
        }
    }

    #[test]
    fn setup_failure_after_cancel_preserves_the_first_stop_and_checks_ownership() {
        let controller = TaskController::default();
        let ticket = controller.reserve(JobKind::LocalInference, 1).unwrap();
        controller.report(&ticket, BackendEvent::Admission(ResourceAdmission::Admitted)).unwrap();
        controller.cancel(ticket.id()).unwrap();
        controller.fault_if_active(&ticket).unwrap();
        controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        assert_eq!(controller.snapshot().unwrap().last_terminal.unwrap().phase,
            JobPhase::Terminal(Outcome::Cancelled));
        let other = start(&controller, JobKind::LocalInference);
        assert_eq!(controller.fault_if_active(&ticket), Err(ControllerError::StaleJob));
        controller.fault_if_active(&other).unwrap();
        assert_eq!(controller.snapshot().unwrap().active.unwrap().phase,
            JobPhase::Draining(DrainReason::Fault));
    }

    #[test]
    fn fault_during_cleanup_cannot_be_relabelled_success_or_pause() {
        let controller = TaskController::default();
        let ticket = start(&controller, JobKind::GeneratedExperiment);
        controller.pause(ticket.id()).unwrap();
        controller.report(&ticket, BackendEvent::Fault).unwrap();
        controller.cancel(ticket.id()).unwrap();
        controller.report(&ticket, BackendEvent::CleanupObserved { confirmed: true }).unwrap();
        let view = controller.snapshot().unwrap();
        assert!(view.active.is_none() && view.paused.is_none());
        assert_eq!(view.last_terminal.unwrap().phase, JobPhase::Terminal(Outcome::Failed));
    }
}

/// Bounded, read-only local status projection; no execution/control authority.
pub mod status;
