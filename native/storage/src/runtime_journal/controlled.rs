//! A native supervisor's one-to-one binding between task and durable intent.
use super::{CleanupObservation, IntentTicket, JournalError, RuntimeJournal};
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::cpu::{CpuMonitorError, CpuRunError, CpuStart, CpuUpdate};
use autoference_core::{
    task_controller::{
        BackendEvent, BackendTicket, ControllerError, JobId, JobKind, JobPhase, TaskController,
    },
    ResourceAdmission,
};
use std::{
    process::Child,
    time::{Duration, Instant},
};

pub enum JobStart {
    New(JobKind, u32),
    Resume(JobId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobError {
    Refused,
    Controller(ControllerError),
    Journal(JournalError),
    ChildUnconfirmed,
    ChildUnconfirmedReport(ControllerError),
    #[cfg(target_os = "linux")]
    Scope(autoference_core::supervision::linux_limits::scope::prepare::SetupError),
    #[cfg(target_os = "linux")]
    ScopeReport(
        autoference_core::supervision::linux_limits::scope::prepare::SetupError,
        ControllerError,
    ),
    /// The attached launcher could not receive its start frame; it never runs.
    #[cfg(target_os = "linux")]
    LaunchGate,
    /// As `LaunchGate`, and recording the fault also failed.
    #[cfg(target_os = "linux")]
    LaunchGateReport(ControllerError),
}

enum Worker {
    Unbound,
    Owned(Child),
    Reaped,
}

// Sole waiter, direct child only. A wait error leaves identity uncertain.
fn stop_and_reap(child: &mut Child, deadline: Instant) -> Result<(), JobError> {
    let exited = |child: &mut Child| {
        child
            .try_wait()
            .map(|status| status.is_some())
            .map_err(|_| JobError::ChildUnconfirmed)
    };
    let confirmed = || {
        if Instant::now() < deadline {
            Ok(())
        } else {
            Err(JobError::ChildUnconfirmed)
        }
    };
    if exited(child)? {
        return confirmed();
    }
    // Still request a stop if the cleanup budget is already exhausted.
    let sent = child.kill().is_ok();
    loop {
        if exited(child)? {
            return confirmed();
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !sent || remaining.is_zero() {
            return Err(JobError::ChildUnconfirmed);
        }
        std::thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

/// No clone, serialized identity or access to either underlying ticket.
/// Abandoning an active attempt must never advertise a free slot.
#[must_use]
pub struct ControlledJob<'a> {
    controller: &'a TaskController,
    journal: &'a mut RuntimeJournal,
    backend: BackendTicket,
    intent: IntentTicket,
    worker: Worker,
    #[cfg(target_os = "linux")]
    scope: Option<linux::Scope>,
    released: bool,
}

impl RuntimeJournal {
    /// Only the trusted native owner supplies fresh admission, local approval
    /// and an independent random attempt nonce. No process or scope may exist
    /// yet. The caller must still check cancellation before each side effect.
    pub fn begin_job<'a>(
        &'a mut self,
        controller: &'a TaskController,
        start: JobStart,
        admission: ResourceAdmission,
        affirmative: bool,
        attempt: [u8; 32],
    ) -> Result<ControlledJob<'a>, JobError> {
        if !affirmative || admission != ResourceAdmission::Admitted {
            return Err(JobError::Refused);
        }
        if attempt == [0; 32] {
            return Err(JobError::Journal(JournalError::InvalidAttempt));
        }
        let backend = match start {
            JobStart::New(kind, units) => controller.reserve(kind, units),
            JobStart::Resume(id) => controller.resume(id),
        }
        .map_err(JobError::Controller)?;
        let job = controller
            .snapshot()
            .map_err(JobError::Controller)?
            .active
            .filter(|s| s.id == backend.id() && s.phase == JobPhase::AwaitingAdmission)
            .ok_or(JobError::Controller(ControllerError::StaleJob))?;
        let intent = self
            .record_intent(job.kind, attempt, affirmative)
            .map_err(|error| {
                // A failed commit can have an unknown durable outcome.
                let _ = controller.report(&backend, BackendEvent::OwnershipLost);
                JobError::Journal(error)
            })?;
        // Until this transition succeeds only this function has the ticket.
        // A concurrent pre-admission cancellation or pause is side-effect free.
        let mut job = ControlledJob {
            controller,
            journal: self,
            backend,
            intent,
            worker: Worker::Unbound,
            #[cfg(target_os = "linux")]
            scope: None,
            released: false,
        };
        if let Err(error) = job
            .while_current(|owner, ticket| owner.report(ticket, BackendEvent::Admission(admission)))
        {
            if matches!(error, JobError::Controller(_)) {
                job.journal
                    .confirm_cleanup(&job.intent, CleanupObservation::Confirmed)
                    .map_err(JobError::Journal)?;
                job.released = true;
            }
            return Err(error);
        }
        Ok(job)
    }
}

impl ControlledJob<'_> {
    pub fn id(&self) -> JobId {
        self.backend.id()
    }

    /// The independent supervisor transfers its one direct child immediately
    /// after a separately authorized spawn, even if cancellation has won.
    /// A rejected second handle remains the caller's cleanup responsibility.
    pub fn retain_child(&mut self, child: Child) -> Result<(), Child> {
        if !matches!(self.worker, Worker::Unbound) {
            return Err(child);
        }
        self.worker = Worker::Owned(child);
        Ok(())
    }

    /// Stop before removing the scope. Neither signaling nor reaping waits
    /// for the controller or SQLite. Failed verification latches recovery.
    pub fn stop_child(&mut self, deadline: Instant) -> Result<(), JobError> {
        let Worker::Owned(child) = &mut self.worker else {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        };
        if let Err(error) = stop_and_reap(child, deadline) {
            self.controller
                .report(&self.backend, BackendEvent::OwnershipLost)
                .map_err(JobError::ChildUnconfirmedReport)?;
            return Err(error);
        }
        self.worker = Worker::Reaped;
        // A successful retry establishes exit only. Recovery stays latched.
        match self.controller.fault_if_active(&self.backend) {
            Ok(()) | Err(ControllerError::RecoveryRequired) => Ok(()),
            Err(error) => Err(JobError::Controller(error)),
        }
    }

    fn while_current<T>(
        &mut self,
        apply: impl FnOnce(&TaskController, &BackendTicket) -> Result<T, ControllerError>,
    ) -> Result<T, JobError> {
        while_current(self.controller, &self.backend, self.journal, &self.intent, apply)
    }

    pub fn phase(&mut self) -> Result<JobPhase, JobError> {
        self.while_current(active_phase)
    }

    pub fn report(&mut self, event: BackendEvent) -> Result<(), JobError> {
        if event == BackendEvent::RunningObserved {
            // A retained child needs a platform-specific placement check.
            if !matches!(self.worker, Worker::Unbound) {
                return Err(JobError::Controller(ControllerError::InvalidTransition));
            }
            #[cfg(target_os = "linux")]
            if self.scope.is_some() {
                return Err(JobError::Controller(ControllerError::InvalidTransition));
            }
        }
        match event {
            BackendEvent::Admission(_) | BackendEvent::CleanupObserved { .. } => {
                Err(JobError::Controller(ControllerError::InvalidTransition))
            }
            // Stopping must never wait for the journal.
            BackendEvent::Fault | BackendEvent::OwnershipLost => self
                .controller
                .report(&self.backend, event)
                .map_err(JobError::Controller),
            BackendEvent::RunningObserved
            | BackendEvent::Progress(_)
            | BackendEvent::WorkComplete => {
                self.while_current(|owner, ticket| owner.report(ticket, event))
            }
        }
    }

    /// The independent owner must verify the exact child and scope are gone.
    /// Keep the controller occupied through the **commit**, including on fault.
    pub fn finish(self, observed: CleanupObservation) -> Result<(), JobError> {
        self.finish_phase(observed, None).map(|_| ())
    }

    fn finish_phase(mut self, observed: CleanupObservation, cancel: Option<&std::sync::atomic::AtomicBool>)
        -> Result<JobPhase, JobError> {
        if matches!(self.worker, Worker::Owned(_)) {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        #[cfg(target_os = "linux")]
        if self.scope.is_some() {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        if !matches!(self.phase()?, JobPhase::Draining(_)) {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        self.journal
            .confirm_cleanup(&self.intent, observed)
            .map_err(JobError::Journal)?;
        let phase = self.controller.confirm_cleanup(&self.backend, cancel).map_err(JobError::Controller)?;
        self.released = true;
        Ok(phase)
    }
}

fn active_phase(owner: &TaskController, ticket: &BackendTicket) -> Result<JobPhase, ControllerError> {
    owner
        .snapshot()?
        .active
        .filter(|s| s.id == ticket.id())
        .map(|s| s.phase)
        .ok_or(ControllerError::StaleJob)
}

// Only an in-memory operation may run under the writer reservation.
// Separate borrows let the supervisor keep the scope and child pinned.
fn while_current<T>(
    controller: &TaskController,
    backend: &BackendTicket,
    journal: &mut RuntimeJournal,
    intent: &IntentTicket,
    apply: impl FnOnce(&TaskController, &BackendTicket) -> Result<T, ControllerError>,
) -> Result<T, JobError> {
    let lost = |error| {
        let _ = controller.report(backend, BackendEvent::OwnershipLost);
        JobError::Journal(error)
    };
    let tx = journal.current_intent(intent).map_err(lost)?;
    let result = apply(controller, backend);
    tx.commit().map_err(|error| lost(error.into()))?;
    result.map_err(JobError::Controller)
}

impl Drop for ControlledJob<'_> {
    fn drop(&mut self) {
        if !self.released {
            let deadline = Instant::now() + Duration::from_millis(250);
            let gone = match &mut self.worker {
                // Last resort only. Drop never certifies cleanup.
                Worker::Owned(child) => stop_and_reap(child, deadline).is_ok(),
                _ => true,
            };
            #[cfg(target_os = "linux")]
            if gone {
                // Its own budget, so a slow reap cannot starve leaf removal.
                self.drop_linux_scope(Instant::now() + Duration::from_millis(250));
            }
            #[cfg(not(target_os = "linux"))]
            let _ = gone;
            let _ = self
                .controller
                .report(&self.backend, BackendEvent::OwnershipLost);
        }
    }
}
