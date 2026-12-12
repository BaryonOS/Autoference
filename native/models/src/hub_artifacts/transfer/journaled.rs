//! Blocking worker for one expressly authorized, locked artifact.
use super::{body::BoundedBody, PolicyError, RequestPolicy};
use crate::model_staging::{
    owned::{
        journaled::{BindingError, JournaledStage},
        OwnershipError,
    },
    StageError, StagedArtifact,
};
use reqwest::blocking::Response;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// Never carry a response, URL, filesystem path or client error into diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransferError {
    Cancelled,
    Deadline,
    Transport,
    Policy(PolicyError),
    Staging(BindingError),
}

fn remaining(deadline: Instant, cancel: &AtomicBool) -> Result<Duration, TransferError> {
    if cancel.load(Ordering::Acquire) {
        return Err(TransferError::Cancelled);
    }
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(TransferError::Deadline);
    }
    Ok(left)
}

/// Call off the UI and async runtime threads. The blocking client bounds each
/// I/O wait separately. The stage and body enforce the overall deadline
/// cooperatively. Success still leaves the readback-verified file in quarantine.
pub fn download_stage(
    stage: JournaledStage<'_>,
    deadline: Instant,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<StagedArtifact, TransferError> {
    transfer_with(stage, deadline, cancel, progress, |policy, wait| {
        // A request-wide timeout would also expire a progressing body.
        let client = super::client_builder(wait)
            .build()
            .map_err(|_| super::RequestFailure)?;
        remaining(deadline, cancel).map_err(|_| super::RequestFailure)?;
        super::send(&client, policy)
    })
}

pub(super) fn transfer_with(
    stage: JournaledStage<'_>,
    deadline: Instant,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
    mut send: impl FnMut(&RequestPolicy, Duration) -> Result<Response, super::RequestFailure>,
) -> Result<StagedArtifact, TransferError> {
    remaining(deadline, cancel)?;
    let mut policy = RequestPolicy::from_ticket(stage.ticket(), stage.offset())
        .map_err(TransferError::Policy)?;
    loop {
        remaining(deadline, cancel)?;
        stage.check_storage().map_err(TransferError::Staging)?;
        let wait = remaining(deadline, cancel)?.min(Duration::from_secs(5));
        let response = send(&policy, wait);
        remaining(deadline, cancel)?;
        let response = response.map_err(|_| TransferError::Transport)?;
        if response.status().is_redirection() {
            policy
                .follow_redirect(response.status(), response.headers())
                .map_err(TransferError::Policy)?;
            continue;
        }
        let expected = policy
            .validate_body(response.status(), response.headers())
            .map_err(TransferError::Policy)?;
        let mut body = BoundedBody::new(response, expected, deadline, cancel).map_err(|_| {
            remaining(deadline, cancel)
                .err()
                .unwrap_or(TransferError::Transport)
        })?;
        return stage
            .stage(&mut body, deadline, cancel, progress)
            .map_err(|error| {
                match error {
                    BindingError::Ownership(OwnershipError::Staging(StageError::Cancelled)) => {
                        TransferError::Cancelled
                    }
                    BindingError::Ownership(OwnershipError::Staging(StageError::Deadline)) => {
                        TransferError::Deadline
                    }
                    // The staging reader erases source details, including signed URLs.
                    BindingError::Ownership(OwnershipError::Staging(StageError::Io))
                        if body.failed() => {
                        remaining(deadline, cancel)
                            .err()
                            .unwrap_or(TransferError::Transport)
                    }
                    _ => TransferError::Staging(error),
                }
            });
    }
}
