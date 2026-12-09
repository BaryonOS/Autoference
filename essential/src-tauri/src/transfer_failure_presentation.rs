//! Descriptive UI projection of a native staging failure. No operations or authority.
use autoference_models::model_staging::StageError;
use serde_json::{json, Value};

pub fn transfer_failure(error: StageError) -> Value {
    let state = match error {
        StageError::InvalidManifest => "invalid_manifest",
        StageError::NotAuthorized => "authorization_required",
        StageError::StorageUnknown => "storage_unknown",
        StageError::InsufficientStorage => "insufficient_storage",
        StageError::InvalidStagingFile => "invalid_staging_file",
        StageError::ResumeMismatch => "resume_mismatch",
        StageError::CheckpointRejected => "checkpoint_rejected",
        StageError::SourceTooShort | StageError::SourceTooLong => "source_length_mismatch",
        StageError::HashMismatch => "hash_mismatch",
        StageError::Changed => "changed",
        StageError::Cancelled => "cancelled",
        StageError::Deadline => "deadline",
        StageError::Io => "unavailable",
    };
    json!({"state": state})
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_models::model_staging::{ArtifactSpec, PinnedModelManifest, StorageBudget};

    fn manifest() -> PinnedModelManifest {
        PinnedModelManifest::new(
            "example/fixture".into(), "a".repeat(40),
            vec![ArtifactSpec { filename: "fixture.gguf".into(), bytes: 100,
                expected_sha256: "b".repeat(64) }],
        ).unwrap()
    }

    #[test]
    fn actual_native_refusal_distinguishes_storage_and_approval() {
        for (affirmative, free_bytes, reserve_bytes, authorized_additional_bytes, expected) in [
            (false, Some(1000), 100, 100, "authorization_required"),
            (true, None, 100, 100, "storage_unknown"),
            (true, Some(199), 100, 100, "insufficient_storage"),
            (true, Some(1000), 100, 99, "insufficient_storage"),
            (true, Some(99), 100, 100, "insufficient_storage"),
        ] {
            let refusal = manifest().authorize(affirmative, StorageBudget {
                free_bytes, reserve_bytes, authorized_additional_bytes,
            }).err().expect("native admission must refuse");
            assert_eq!(transfer_failure(refusal), json!({"state": expected}));
        }
    }

    #[test]
    fn failure_projection_never_returns_an_action_or_authority() {
        for (error, expected) in [
            (StageError::InvalidManifest, "invalid_manifest"),
            (StageError::NotAuthorized, "authorization_required"),
            (StageError::StorageUnknown, "storage_unknown"),
            (StageError::InsufficientStorage, "insufficient_storage"),
            (StageError::InvalidStagingFile, "invalid_staging_file"),
            (StageError::ResumeMismatch, "resume_mismatch"),
            (StageError::CheckpointRejected, "checkpoint_rejected"),
            (StageError::SourceTooShort, "source_length_mismatch"),
            (StageError::SourceTooLong, "source_length_mismatch"),
            (StageError::HashMismatch, "hash_mismatch"),
            (StageError::Changed, "changed"),
            (StageError::Cancelled, "cancelled"),
            (StageError::Deadline, "deadline"),
            (StageError::Io, "unavailable"),
        ] {
            assert_eq!(transfer_failure(error), json!({"state": expected}));
        }
    }
}
