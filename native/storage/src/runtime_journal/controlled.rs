//! A native supervisor's one-to-one binding between task and durable intent.
use super::{CleanupObservation, IntentTicket, JournalError, RuntimeJournal};
#[cfg(target_os = "linux")]
mod linux;
use autoference_core::{
    task_controller::{
        BackendEvent, BackendTicket, ControllerError, JobId, JobKind, JobPhase, TaskController,
    },
    ResourceAdmission,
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
    #[cfg(target_os = "linux")]
    Scope(autoference_core::supervision::linux_limits::scope::prepare::SetupError),
}

/// No clone, serialized identity or access to either underlying ticket.
/// Abandoning an active attempt must never advertise a free slot.
#[must_use]
pub struct ControlledJob<'a> {
    controller: &'a TaskController,
    journal: &'a mut RuntimeJournal,
    backend: BackendTicket,
    intent: IntentTicket,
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

    // Hold the writer reservation across one in-memory operation only.
    fn while_current<T>(
        &mut self,
        apply: impl FnOnce(&TaskController, &BackendTicket) -> Result<T, ControllerError>,
    ) -> Result<T, JobError> {
        let lost = |error| {
            let _ = self
                .controller
                .report(&self.backend, BackendEvent::OwnershipLost);
            JobError::Journal(error)
        };
        let tx = self.journal.current_intent(&self.intent).map_err(lost)?;
        let result = apply(self.controller, &self.backend);
        tx.commit().map_err(|error| lost(error.into()))?;
        result.map_err(JobError::Controller)
    }

    pub fn phase(&mut self) -> Result<JobPhase, JobError> {
        self.while_current(|owner, ticket| {
            owner
                .snapshot()?
                .active
                .filter(|s| s.id == ticket.id())
                .map(|s| s.phase)
                .ok_or(ControllerError::StaleJob)
        })
    }

    pub fn report(&mut self, event: BackendEvent) -> Result<(), JobError> {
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
    pub fn finish(mut self, observed: CleanupObservation) -> Result<(), JobError> {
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
        self.controller
            .report(
                &self.backend,
                BackendEvent::CleanupObserved { confirmed: true },
            )
            .map_err(JobError::Controller)?;
        self.released = true;
        Ok(())
    }
}

impl Drop for ControlledJob<'_> {
    fn drop(&mut self) {
        if !self.released {
            let _ = self
                .controller
                .report(&self.backend, BackendEvent::OwnershipLost);
        }
    }
}
