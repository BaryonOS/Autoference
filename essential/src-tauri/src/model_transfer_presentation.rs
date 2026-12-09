//! U02.2 read-only projection of an exact app-owned artifact journal record.
//! No journal access, file paths, transfer, recovery, deletion or IPC.
use autoference_storage::model_journal::{Entry, JournalError, State};
use serde_json::{json, Value};

/// The future trusted native caller must load the entry using the exact
/// manifest-bound journal key and supply that artifact's expected byte count.
/// A durable record is neither a live transfer nor proof of installation,
/// current bytes, available space, worker ownership or safe resume.
pub fn stage_summary(expected_bytes: u64, result: Result<Option<Entry>, JournalError>) -> Value {
    let unavailable = || json!({"state": "unavailable"});
    if expected_bytes == 0 || expected_bytes > i64::MAX as u64 {
        return unavailable();
    }
    let entry = match result {
        Ok(Some(entry)) => entry,
        Ok(None) => return json!({"state": "missing"}),
        Err(JournalError::NotAuthorized) => return json!({"state": "authorization_required"}),
        Err(JournalError::Conflict) => return json!({"state": "changed"}),
        Err(_) => return unavailable(),
    };
    let offset = entry.checkpoint.offset;
    if entry.generation == 0 || offset > expected_bytes {
        return unavailable();
    }
    let state = match entry.state {
        State::Pending if offset < expected_bytes => "pending",
        State::VerifiedBytes if offset == expected_bytes => "verified_bytes",
        State::Discarded => return json!({"state": "discarded"}),
        _ => return unavailable(),
    };
    // Preserve byte precision through the presentation boundary. No digest,
    // generation, identity, raw error, local path or authority is projected.
    json!({"state": state, "durable_bytes": offset.to_string(),
           "expected_bytes": expected_bytes.to_string()})
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_storage::model_journal::Checkpoint;

    fn entry(state: State, offset: u64) -> Entry {
        Entry { state, generation: 1, checkpoint: Checkpoint {
            offset, prefix_sha256: (offset > 0).then(|| "a".repeat(64)),
        }}
    }

    #[test]
    fn exact_checkpoint_and_verified_bytes_are_not_installed() {
        let total = 9_007_199_254_740_993;
        assert_eq!(stage_summary(total, Ok(Some(entry(State::Pending, total - 1)))),
                   json!({"state":"pending","durable_bytes":"9007199254740992","expected_bytes":"9007199254740993"}));
        assert_eq!(stage_summary(total, Ok(Some(entry(State::VerifiedBytes, total)))),
                   json!({"state":"verified_bytes","durable_bytes":"9007199254740993","expected_bytes":"9007199254740993"}));
        assert_eq!(stage_summary(total, Ok(Some(entry(State::Discarded, total)))),
                   json!({"state":"discarded"}));
    }

    #[test]
    fn missing_invalid_and_conflicted_records_have_no_progress_or_authority() {
        assert_eq!(stage_summary(100, Ok(None)), json!({"state":"missing"}));
        assert_eq!(stage_summary(100, Err(JournalError::NotAuthorized)), json!({"state":"authorization_required"}));
        assert_eq!(stage_summary(100, Err(JournalError::Conflict)), json!({"state":"changed"}));
        for result in [
            Err(JournalError::WrongSchema), Err(JournalError::Unavailable),
            Ok(Some(entry(State::Pending, 100))), Ok(Some(entry(State::VerifiedBytes, 99))),
            Ok(Some(entry(State::Discarded, 101))),
        ] {
            assert_eq!(stage_summary(100, result), json!({"state":"unavailable"}));
        }
        assert_eq!(stage_summary(0, Ok(None)), json!({"state":"unavailable"}));
    }
}
