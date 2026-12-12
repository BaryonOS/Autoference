//! A delegated leaf stays with the attempt until verified empty removal.
use super::{BackendEvent, ControlledJob, ControllerError, JobError, JobPhase};
use autoference_core::supervision::linux_limits::{
    scope::{
        prepare::{prepare_empty_scope, CleanupState, PreparedScope, RecoveryScope},
        ScopeReadError,
    },
    CgroupBudget,
};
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
        if self.scope.is_some() || self.phase()? != JobPhase::Starting {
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
                if failure.cleanup == CleanupState::RecoveryRequired {
                    self.scope = failure.into_retained_scope().map(Scope::CleanupOnly);
                    self.report(BackendEvent::OwnershipLost)?;
                } else if error == ScopeReadError::Cancelled.into() {
                    self.controller
                        .cancel(self.id())
                        .map_err(JobError::Controller)?;
                } else if self.phase()? == JobPhase::Starting {
                    self.report(BackendEvent::Fault)?;
                }
                return Err(JobError::Scope(error));
            }
        }
        // Keep the handle for cleanup even when cancellation won during setup.
        if self.phase()? != JobPhase::Starting {
            return Err(JobError::Controller(ControllerError::InvalidTransition));
        }
        // The journal recheck itself may have waited for a concurrent writer.
        if cancel.load(Ordering::Acquire) {
            self.controller
                .cancel(self.id())
                .map_err(JobError::Controller)?;
            return Err(JobError::Scope(ScopeReadError::Cancelled.into()));
        }
        if Instant::now() >= deadline {
            self.report(BackendEvent::Fault)?;
            return Err(JobError::Scope(ScopeReadError::Deadline.into()));
        }
        Ok(())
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
