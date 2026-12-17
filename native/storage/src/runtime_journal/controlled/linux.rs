//! A delegated leaf stays with the attempt until verified empty removal.
pub(super) mod cpu;
use super::{
    active_phase, while_current, BackendEvent, BackendTicket, ControlledJob, ControllerError,
    IntentTicket, JobError, JobPhase, RuntimeJournal, TaskController, Worker,
};
use autoference_core::supervision::linux_limits::{
    scope::{
        prepare::{prepare_empty_scope, CleanupState, PreparedScope, RecoveryScope, SetupError},
        ScopeReadError,
    },
    CgroupBudget, Placement,
};
use autoference_core::supervision::{launch, GuardBudget};
use autoference_core::task_controller::DrainReason;
use std::{
    fs::File,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub(super) enum Scope {
    Prepared(PreparedScope),
    CleanupOnly(RecoveryScope),
}

impl ControlledJob<'_> {
    /// Only the independent supervisor may supply an exclusive delegation.
    /// No child may have started. The approval is specific to scope creation.
    pub fn prepare_linux_scope(
        &mut self,
        parent: File,
        affirmative: bool,
        budget: &CgroupBudget,
        deadline: Instant,
        cleanup_deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        if self.scope.is_some()
            || !matches!(self.worker, Worker::Unbound)
            || self.phase()? != JobPhase::Starting
        {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        match prepare_empty_scope(
            parent,
            affirmative,
            budget,
            deadline,
            cleanup_deadline,
            cancel,
        ) {
            Ok(scope) => self.scope = Some(Scope::Prepared(scope)),
            Err(failure) => {
                let error = failure.error;
                let reported = if failure.cleanup == CleanupState::RecoveryRequired {
                    self.scope = failure.into_retained_scope().map(Scope::CleanupOnly);
                    self.controller
                        .report(&self.backend, BackendEvent::OwnershipLost)
                } else if error == ScopeReadError::Cancelled.into() {
                    self.controller.cancel(self.id())
                } else {
                    self.controller.fault_if_active(&self.backend)
                };
                reported.map_err(|cause| JobError::ScopeReport(error, cause))?;
                return Err(JobError::Scope(error));
            }
        }
        // Keep the handle for cleanup even when cancellation won during setup.
        self.confirm_linux_start(deadline, cancel)
    }

    fn confirm_linux_start(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        self.split().0.confirm_start(deadline, cancel)
    }

    fn check_linux_budget(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        self.split().0.check_budget(deadline, cancel)
    }

    /// The attempt's parts, its prepared scope if any, and its worker.
    fn split(&mut self) -> (Parts<'_>, Option<&PreparedScope>, &mut Worker) {
        let scope = match &self.scope {
            Some(Scope::Prepared(scope)) => Some(scope),
            _ => None,
        };
        let parts = Parts {
            controller: self.controller,
            backend: &self.backend,
            journal: &mut *self.journal,
            intent: &self.intent,
        };
        (parts, scope, &mut self.worker)
    }

    /// R02.2 owned attachment of the retained child, which must still be gated.
    /// Release its gate only after Ok; report_linux_running rereads membership.
    /// Any Err keeps the gate closed; the child may already be in the leaf, so
    /// stop and reap it before removing the scope.
    pub fn attach_linux_child(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        let (mut parts, scope, worker) = self.split();
        parts.attach(scope, worker, deadline, cancel)
    }

    /// R03.2 release of a retained launcher's start frame; see
    /// `Parts::attach_and_release`. Returns the leaf's placement so the
    /// caller reports affinity as the weaker guarantee (ADR-007).
    pub fn attach_and_release_linux(
        &mut self,
        budget: &GuardBudget,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Placement, JobError> {
        let (mut parts, scope, worker) = self.split();
        parts.attach_and_release(scope, worker, budget, deadline, cancel)
    }

    /// Only after independent admission, placement, readiness and live
    /// monitoring. Bind the running report to the exact retained child.
    /// Returns the placement whose guarantee the evidence carries.
    pub fn report_linux_running(
        &mut self,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Placement, JobError> {
        self.check_linux_budget(deadline, cancel)?;
        if self.phase()? != JobPhase::Starting {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        let (Some(Scope::Prepared(scope)), Worker::Owned(child)) = (&self.scope, &mut self.worker)
        else {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        };
        let placement = scope.placement();
        let observed = scope.observe_owned_child(child, deadline, cancel).map(drop);
        self.finish_linux_observation(observed, deadline, cancel).map(|()| placement)
    }

    fn finish_linux_observation(
        &mut self,
        observed: Result<(), SetupError>,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        if let Err(error) = observed {
            return self.refuse_linux(error, cancel);
        }
        self.check_linux_budget(deadline, cancel)?;
        let result = self.while_current(|owner, ticket| {
            if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
                return Err(ControllerError::InvalidTransition);
            }
            owner.report(ticket, BackendEvent::RunningObserved)
        });
        self.check_linux_budget(deadline, cancel)?;
        result
    }

    fn refuse_linux(&mut self, error: SetupError, cancel: &AtomicBool) -> Result<(), JobError> {
        self.split().0.refuse(error, cancel)
    }
    /// Borrow the retained scope for independent readback, never for launch.
    pub fn linux_scope(&mut self) -> Result<&PreparedScope, JobError> {
        if matches!(self.phase()?, JobPhase::Starting | JobPhase::Running) {
            if let Some(Scope::Prepared(scope)) = &self.scope {
                return Ok(scope);
            }
        }
        Err(JobError::Controller(ControllerError::InvalidTransition))
    }

    /// Run before finish. An unsuccessful removal retains the exact descriptors.
    /// The independent supervisor must still verify teardown of any owned child.
    pub fn remove_empty_linux_scope(&mut self, deadline: Instant) -> Result<(), JobError> {
        if matches!(self.worker, Worker::Owned(_)) {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        let active = self
            .controller
            .snapshot()
            .map_err(JobError::Controller)?
            .active;
        if !active.is_some_and(|job| {
            job.id == self.id()
                && matches!(
                    job.phase,
                    JobPhase::Draining(_) | JobPhase::RecoveryRequired
                )
        }) {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        match self.scope.as_mut() {
            Some(Scope::Prepared(scope)) => scope.remove_empty(deadline),
            Some(Scope::CleanupOnly(scope)) => scope.remove_empty(deadline),
            None => return Err(JobError::Controller(ControllerError::InvalidTransition)),
        }
        .map_err(JobError::Scope)?;
        self.scope = None;
        Ok(())
    }
}

impl ControlledJob<'_> {
    /// Last resort from `Drop`: remove the exact leaf, which refuses unless empty.
    pub(super) fn drop_linux_scope(&mut self, deadline: Instant) {
        let _ = match self.scope.as_mut() {
            Some(Scope::Prepared(scope)) => scope.remove_empty(deadline),
            Some(Scope::CleanupOnly(scope)) => scope.remove_empty(deadline),
            None => Ok(()),
        };
    }
}

/// The borrowed parts of one attempt. `CpuStart` already holds disjoint
/// borrows of the job, so the shared attach-and-release body uses parts.
struct Parts<'b> {
    controller: &'b TaskController,
    backend: &'b BackendTicket,
    journal: &'b mut RuntimeJournal,
    intent: &'b IntentTicket,
}

impl Parts<'_> {
    fn phase(&mut self) -> Result<JobPhase, JobError> {
        while_current(self.controller, self.backend, self.journal, self.intent, active_phase)
    }

    fn confirm_start(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<(), JobError> {
        match self.phase()? {
            JobPhase::Starting => self.check_budget(deadline, cancel),
            JobPhase::Draining(DrainReason::Cancel) => {
                Err(JobError::Scope(ScopeReadError::Cancelled.into()))
            }
            _ => Err(JobError::Controller(ControllerError::InvalidTransition)),
        }
    }

    // The journal recheck itself may have waited for a concurrent writer.
    fn check_budget(&self, deadline: Instant, cancel: &AtomicBool) -> Result<(), JobError> {
        if cancel.load(Ordering::Acquire) {
            self.controller
                .cancel(self.backend.id())
                .map_err(JobError::Controller)?;
            return Err(JobError::Scope(ScopeReadError::Cancelled.into()));
        }
        if Instant::now() >= deadline {
            self.controller
                .fault_if_active(self.backend)
                .map_err(JobError::Controller)?;
            return Err(JobError::Scope(ScopeReadError::Deadline.into()));
        }
        Ok(())
    }

    fn refuse(&self, error: SetupError, cancel: &AtomicBool) -> Result<(), JobError> {
        let reported =
            if error == ScopeReadError::Cancelled.into() || cancel.load(Ordering::Acquire) {
                self.controller.cancel(self.backend.id())
            } else {
                self.controller.fault_if_active(self.backend)
            };
        reported.map_err(|cause| JobError::ScopeReport(error, cause))?;
        Err(JobError::Scope(error))
    }

    fn attach(
        &mut self,
        scope: Option<&PreparedScope>,
        worker: &mut Worker,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(), JobError> {
        self.check_budget(deadline, cancel)?;
        if self.phase()? != JobPhase::Starting {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        let (Some(scope), Worker::Owned(child)) = (scope, worker) else {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        };
        if let Err(error) = scope.attach_owned_child(child, deadline, cancel) {
            return self.refuse(error, cancel);
        }
        // A concurrent drain during attachment must keep the gate closed. The
        // journal recheck may itself wait, so the budget is checked after it.
        self.confirm_start(deadline, cancel)
    }

    /// R03.2: the only release of a retained launcher's start frame, and only
    /// after attachment to the prepared leaf succeeded. Any refusal closes the
    /// gate instead, so the launcher reads EOF and exits without exec. The
    /// launcher must have been spawned through `launch::gate` with its stdin
    /// still attached to the retained child.
    fn attach_and_release(
        &mut self,
        scope: Option<&PreparedScope>,
        worker: &mut Worker,
        budget: &GuardBudget,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Placement, JobError> {
        let attached = self
            .attach(scope, worker, deadline, cancel)
            // The in-memory scope, so no further journal wait follows the final check.
            .and_then(|()| {
                scope
                    .map(PreparedScope::placement)
                    .ok_or(JobError::Controller(ControllerError::InvalidTransition))
            });
        let Worker::Owned(child) = worker else {
            return attached.and(Err(JobError::Controller(ControllerError::InvalidTransition)));
        };
        if attached.is_err() {
            drop(child.stdin.take());
            return attached;
        }
        if launch::release(child, budget).is_err() {
            // Keep the gate error even when recording the fault fails, as refuse does.
            return Err(match self.controller.fault_if_active(self.backend) {
                Ok(_) => JobError::LaunchGate,
                Err(cause) => JobError::LaunchGateReport(cause),
            });
        }
        attached
    }
}

#[test]
fn observation_preserves_the_scope_failure_across_competing_stop_signals() {
    use crate::runtime_journal::{tests::Fixture, JobKind, JobStart};
    use autoference_core::{task_controller::TaskController, ResourceAdmission};
    let active = AtomicBool::new(false);
    let cancelled = JobError::Scope(ScopeReadError::Cancelled.into());
    for reason in [DrainReason::Cancel, DrainReason::Fault] {
        let fixture = Fixture::new();
        let mut journal = fixture.init();
        let controller = TaskController::default();
        let mut job = journal
            .begin_job(
                &controller,
                JobStart::New(JobKind::LocalInference, 1),
                ResourceAdmission::Admitted,
                true,
                [1; 32],
            )
            .unwrap();
        if reason == DrainReason::Cancel {
            controller.cancel(job.id()).unwrap();
            assert_eq!(
                job.confirm_linux_start(Instant::now(), &active),
                Err(cancelled)
            );
        }
        let failure = SetupError::ChildChanged;
        let stop = AtomicBool::new(reason == DrainReason::Cancel);
        assert_eq!(
            job.finish_linux_observation(Err(failure), Instant::now(), &stop),
            Err(JobError::Scope(failure))
        );
        assert_eq!(job.phase(), Ok(JobPhase::Draining(reason)));
        job.report(BackendEvent::OwnershipLost).unwrap();
        assert_eq!(
            job.finish_linux_observation(Err(failure), Instant::now(), &stop),
            Err(JobError::ScopeReport(
                failure,
                ControllerError::RecoveryRequired
            ))
        );
    }
}
