//! Read-only projection of an already evaluated publication recovery record.
//! No journal access, path operation, installation, authorization or IPC.
use autoference_storage::model_journal::{publication::Recovery, JournalError};
use serde_json::{json, Value};

/// A trusted native caller must obtain the result from a fresh exact
/// publication-key and owned-location observation. Even RecordedAndObserved
/// establishes neither current runtime compatibility nor execution readiness.
pub fn publication_summary(result: Result<Option<Recovery>, JournalError>) -> Value {
    let state = match result {
        Ok(Some(Recovery::ReadyToReauthorizeRename)) => "source_observed",
        Ok(Some(Recovery::ReadyToReauthorizeRecord)) => "destination_observed",
        Ok(Some(Recovery::RecordedAndObserved)) => "recorded_and_observed",
        Ok(Some(Recovery::Blocked)) => "blocked",
        Ok(None) => "missing",
        Err(JournalError::NotAuthorized) => "authorization_required",
        Err(JournalError::Conflict) => "changed",
        Err(_) => "unavailable",
    };
    json!({"state": state})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_recovery_outcomes_are_descriptive_not_permissions() {
        for (result, state) in [
            (Ok(Some(Recovery::ReadyToReauthorizeRename)), "source_observed"),
            (Ok(Some(Recovery::ReadyToReauthorizeRecord)), "destination_observed"),
            (Ok(Some(Recovery::RecordedAndObserved)), "recorded_and_observed"),
            (Ok(Some(Recovery::Blocked)), "blocked"),
            (Ok(None), "missing"),
            (Err(JournalError::NotAuthorized), "authorization_required"),
            (Err(JournalError::Conflict), "changed"),
            (Err(JournalError::Invalid), "unavailable"),
            (Err(JournalError::WrongSchema), "unavailable"),
            (Err(JournalError::Unavailable), "unavailable"),
        ] {
            assert_eq!(publication_summary(result), json!({"state": state}));
        }
    }
}
