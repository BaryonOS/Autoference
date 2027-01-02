//! Private copies of a chosen model, the same on Linux and Windows. Nothing here
//! opens a window or gives a path to the WebView.
mod byte_count;

use crate::native_text::Texts;
use autoference_core::local_model::ObservationError;
use autoference_models::model_staging::{
    complete_set::ObserveSetError,
    owned::{
        journaled::{
            local_copy::{copy_local_with_repair, prepare_local_store, saved::{resume_removals, saved_copies_with_pending, SavedCopy, SavedCopyPage}, CopyOutcome},
            BindingError, VerifiedSetError,
        },
        OwnershipError,
    },
    StageError,
};
use autoference_storage::model_journal::JournalError;
use autoference_storage::preferences::{self, Load};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tauri::Manager;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResultView {
    Saved,
    Reused,
    Budget,
    InsufficientSpace,
    /// The storage budget did not allow checking a saved copy; nothing is known about the copy.
    Unchecked,
    Declined,
    Cancelled,
    TimedOut,
    Unavailable,
}

fn stage_observation_error(error: StageError) -> ObservationError {
    match error {
        StageError::Cancelled => ObservationError::Cancelled,
        StageError::Deadline => ObservationError::Deadline,
        _ => ObservationError::InvalidSelection,
    }
}

pub(crate) fn binding_observation_error(error: BindingError) -> ObservationError {
    match error {
        BindingError::Ownership(OwnershipError::Staging(error)) => stage_observation_error(error),
        _ => ObservationError::InvalidSelection,
    }
}

pub(crate) fn verified_observation_error(error: VerifiedSetError) -> ObservationError {
    use autoference_storage::model_journal::publication::PublicationObservationError;
    match error {
        VerifiedSetError::Binding(error) => binding_observation_error(error),
        VerifiedSetError::Observation(ObserveSetError::Staging(error)) => stage_observation_error(error),
        VerifiedSetError::Observation(ObserveSetError::Observe(PublicationObservationError::Observe(error))) => error,
        _ => ObservationError::InvalidSelection,
    }
}

fn search_error(error: BindingError) -> &'static str {
    match binding_observation_error(error) {
        ObservationError::Cancelled => "cancelled",
        ObservationError::Deadline => "timeout",
        _ => "unavailable",
    }
}

fn model_directory(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    // Keep model storage separate from the WebView's inherited group access.
    let data = app.path().app_local_data_dir().ok()?;
    Some(data.with_file_name(format!("{}.models", app.config().identifier)))
}

/// One page of saved copies; empty when nothing was ever saved.
pub(crate) fn saved_page(app: &tauri::AppHandle, deadline: Instant, cancel: &AtomicBool, after: Option<&str>)
    -> Result<(SavedCopyPage, bool), &'static str> {
    let path = model_directory(app).ok_or("unavailable")?;
    if !path.try_exists().map_err(|_| "unavailable")? {
        return Ok((SavedCopyPage::default(), false));
    }
    saved_copies_with_pending(&path, true, deadline, cancel, after).map_err(search_error)
}

// Dialog text and its status key for a window that cannot be opened.
pub(crate) type CopyNotice = (&'static str, &'static str);

/// Only called after explicit confirmation in the native picker. The pending
/// copies have left the list, so keep any unrelated current model selected.
pub(crate) fn finish_deletions(app: &tauri::AppHandle, text: &'static Texts) -> Result<CopyNotice, &'static str> {
    let run = app.state::<super::reference_measurement::ReferenceRun>();
    let _cleanup = run.reserve_idle()?;
    let path = model_directory(app).ok_or("unavailable")?;
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    Ok(match resume_removals(&path, true, deadline, &AtomicBool::new(false)) {
        Ok(()) => (text.finish_done, "native_finish_done"),
        Err(_) => (text.finish_failed, "native_finish_failed"),
    })
}

/// Delete a saved copy that the person just agreed to lose. Gives the message that tells how it ended.
pub(crate) fn remove(app: &tauri::AppHandle, text: &'static Texts, saved: SavedCopy) -> Result<CopyNotice, &'static str> {
    // Lets go of the chosen model, which can be this copy; refuses while a measurement runs.
    super::reference_measurement::release_model(app)?;
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    Ok(removal_message(text, saved.remove(true, deadline, &AtomicBool::new(false))))
}

fn removal_message(text: &'static Texts, result: Result<(), BindingError>) -> CopyNotice {
    match result {
        Ok(()) => (text.deleted_message, "native_deleted_message"),
        Err(BindingError::Ownership(OwnershipError::Staging(StageError::Changed))) => (text.reselect_message, "native_reselect_message"),
        Err(BindingError::Journal(JournalError::WrongSchema)) => (text.records_message, "native_records_message"),
        Err(BindingError::Ownership(OwnershipError::Io)) => (text.copy_io_message, "native_copy_io_message"),
        Err(_) => (text.not_deleted_message, "native_not_deleted_message"),
    }
}

pub(crate) fn storage_budget(app: &tauri::AppHandle) -> Option<u64> {
    let path = super::preferences_path(app)?;
    let Load::Loaded(needs) = preferences::load(&path) else { return None };
    needs.storage.parse::<u64>().ok()?.checked_mul(1 << 30)
}

pub(crate) fn save(
    app: tauri::AppHandle,
    sources: Vec<std::fs::File>,
    bytes: u64,
    digests: &[String],
    deadline: Instant,
    cancel: &AtomicBool,
    approve: impl FnMut(usize, u64, u64) -> bool,
) -> ResultView {
    if cancel.load(Ordering::Acquire) {
        return ResultView::Cancelled;
    }
    if Instant::now() >= deadline {
        return ResultView::TimedOut;
    }
    let Some(budget) = storage_budget(&app) else {
        return ResultView::Budget;
    };
    let Some(models) = model_directory(&app) else {
        return ResultView::Unavailable;
    };
    if cancel.load(Ordering::Acquire) {
        return ResultView::Cancelled;
    }
    if Instant::now() >= deadline {
        return ResultView::TimedOut;
    }
    let Ok(parent) = prepare_local_store(&models, true) else {
        return ResultView::Unavailable;
    };
    match copy_local_with_repair(&parent, sources, digests, budget, true, deadline, cancel, approve) {
        Ok(CopyOutcome::Saved) => ResultView::Saved,
        Ok(CopyOutcome::Reused) => ResultView::Reused,
        Err(error) => save_failure(error, bytes, budget, || {
            // One shared deadline for every picker page.
            let until = deadline.min(Instant::now() + std::time::Duration::from_secs(1));
            has_saved_copy(|after| {
                let (page, _) = saved_page(&app, until, cancel, after)?;
                Ok((!page.copies.is_empty(), page.next_after))
            })
        }),
    }
}

// A failed hint lookup cannot change the reason the save already failed.
fn has_saved_copy(mut page: impl FnMut(Option<&str>) -> Result<(bool, Option<String>), &'static str>) -> bool {
    let mut after = None;
    loop {
        match page(after.as_deref()) {
            Ok((true, _)) => return true,
            Ok((false, Some(next))) => after = Some(next),
            Ok((false, None)) | Err(_) => return false,
        }
    }
}

fn save_failure(error: VerifiedSetError, bytes: u64, budget: u64, has_copy: impl FnOnce() -> bool) -> ResultView {
    match error {
        VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(StageError::NotAuthorized))) => ResultView::Declined,
        VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::InsufficientStorage,
        ))) => {
            if bytes <= budget && has_copy() { ResultView::InsufficientSpace } else { ResultView::Budget }
        }
        VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::StorageUnknown,
        ))) => ResultView::Budget,
        error => match verified_observation_error(error) {
            ObservationError::Cancelled => ResultView::Cancelled,
            ObservationError::Deadline => ResultView::TimedOut,
            _ => ResultView::Unavailable,
        },
    }
}

/// Compare a saved copy with its record. A missing or too small budget is not a damaged copy.
pub(crate) fn check_saved(app: &tauri::AppHandle, saved: &SavedCopy, files: &[std::fs::File], digests: &[String],
    deadline: Instant, cancel: &AtomicBool) -> Result<Option<ResultView>, ObservationError> {
    let Some(budget) = storage_budget(app) else { return Ok(Some(ResultView::Unchecked)) };
    saved.verify(files, digests, budget, true, deadline, cancel).map_or_else(check_failure, |()| Ok(None))
}

fn check_failure(error: VerifiedSetError) -> Result<Option<ResultView>, ObservationError> {
    match error {
        VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::InsufficientStorage | StageError::StorageUnknown,
        ))) | VerifiedSetError::Observation(ObserveSetError::Staging(
            StageError::InsufficientStorage | StageError::StorageUnknown,
        )) => Ok(Some(ResultView::Unchecked)),
        // Another program, such as a virus scanner, has a part open. The text for a
        // deadline says to try again later.
        VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::LockUnavailable)) => Err(ObservationError::Deadline),
        error => Err(verified_observation_error(error)),
    }
}

pub(crate) fn inspection_status(saved: Option<ResultView>, expired: bool) -> Result<(), &'static str> {
    match saved {
        Some(ResultView::Cancelled | ResultView::Unchecked) => Err("cancelled"),
        Some(ResultView::TimedOut) => Err("timeout"),
        _ if expired => Err("timeout"),
        _ => Ok(()),
    }
}

/// The title and the message that tell how saving ended.
pub(crate) fn outcome(text: &'static Texts, result: ResultView, details_withheld: bool) -> (&'static str, String) {
    use ResultView::*;
    let (title, message) = match result {
        Declined => (text.declined_title, text.declined_message),
        Saved => (text.saved_title, text.saved_message),
        Reused => (text.reused_title, text.reused_message),
        InsufficientSpace => return (text.budget_title, format!("{}\n\n{}\n{} → {}",
            text.budget_message, text.budget_recovery, text.saved_copies, text.delete_copy)),
        Budget | Unchecked => (text.budget_title, text.budget_message),
        Cancelled => (text.cancelled_title, text.cancelled_message),
        TimedOut => (text.timed_out_title, text.timed_out_message),
        Unavailable => (text.unavailable_title, text.unavailable_message),
    };
    let message = if details_withheld && matches!(result, Saved | Reused) {
        format!("{message}\n{}", text.details_withheld)
    } else {
        message.to_owned()
    };
    (title, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_changed_selection_calls_for_reselection_when_deleting() {
        for language in ["en", "nl"] {
            let text = crate::native_text::texts(language);
            assert_eq!(removal_message(text, Err(StageError::Changed.into())), (text.reselect_message, "native_reselect_message"));
            assert_ne!(text.reselect_message, text.not_deleted_message);
            for error in [OwnershipError::LockUnavailable.into(), BindingError::RecoveryRequired] {
                assert_eq!(removal_message(text, Err(error)), (text.not_deleted_message, "native_not_deleted_message"));
            }
            assert_eq!(removal_message(text, Ok(())), (text.deleted_message, "native_deleted_message"));
        }
    }

    #[test]
    fn only_unrecognised_storage_records_suggest_checking_for_updates() {
        for language in ["en", "nl"] {
            let text = crate::native_text::texts(language);
            assert_eq!(removal_message(text, Err(JournalError::WrongSchema.into())), (text.records_message, "native_records_message"));
            assert_ne!(text.records_message, text.not_deleted_message);
            for error in [JournalError::Unavailable, JournalError::Conflict, JournalError::Invalid, JournalError::NotAuthorized] {
                assert_eq!(removal_message(text, Err(error.into())), (text.not_deleted_message, "native_not_deleted_message"));
            }
        }
    }

    #[test]
    fn removal_io_advice_keeps_recovery_guidance_and_does_not_assume_a_lock() {
        for language in ["en", "nl"] {
            let text = crate::native_text::texts(language);
            let (io, key) = removal_message(text, Err(OwnershipError::Io.into()));
            assert_eq!(io, text.copy_io_message);
            assert_eq!(key, "native_copy_io_message");
            assert_ne!(io, removal_message(text, Err(OwnershipError::LockUnavailable.into())).0);
            assert_eq!(io.lines().last(), text.not_deleted_message.lines().last());
        }
    }

    #[test]
    fn empty_pages_are_skipped_and_lookup_failure_keeps_the_save_result() {
        assert!(has_saved_copy(|after| match after {
            None => Ok((false, Some("next".into()))),
            Some("next") => Ok((true, Some("unused".into()))),
            _ => panic!("read past a selectable copy"),
        }));
        assert!(!has_saved_copy(|_| Ok((false, None))));
        for reason in ["timeout", "cancelled", "unavailable"] {
            let result = save_failure(StageError::InsufficientStorage.into(), 8, 10,
                || has_saved_copy(|_| Err(reason)));
            assert_eq!(result, ResultView::Budget);
        }
    }

    #[test]
    fn only_a_shortfall_for_a_model_within_budget_suggests_freeing_space() {
        let short = |bytes| save_failure(StageError::InsufficientStorage.into(), bytes, 10, || true);
        let empty = save_failure(StageError::InsufficientStorage.into(), 8, 10, || false);
        assert_eq!(empty, ResultView::Budget);
        let unknown = save_failure(StageError::StorageUnknown.into(), 8, 10, || panic!("unexpected lookup"));
        assert_eq!(short(10), ResultView::InsufficientSpace);
        assert_eq!(save_failure(StageError::InsufficientStorage.into(), 11, 10,
            || panic!("unexpected lookup")), ResultView::Budget);
        assert_eq!(unknown, ResultView::Budget);
        for language in ["en", "nl"] {
            let text = crate::native_text::texts(language);
            let (_, message) = outcome(text, short(8), false);
            assert!(message.starts_with(text.budget_message));
            assert!(message.contains(text.budget_recovery));
            assert!(message.ends_with(&format!("{} → {}", text.saved_copies, text.delete_copy)));
            for result in [empty, short(11), unknown, ResultView::Unchecked] {
                assert_eq!(outcome(text, result, false).1, text.budget_message);
            }
        }
    }

    #[test]
    fn inspection_deadline_does_not_change_a_completed_copy_outcome() {
        for outcome in [ResultView::Saved, ResultView::Reused] {
            assert_eq!(inspection_status(Some(outcome), false), Ok(()));
            assert_eq!(inspection_status(Some(outcome), true), Err("timeout"));
        }
        assert_eq!(inspection_status(None, true), Err("timeout"));
        assert_eq!(inspection_status(None, false), Ok(()));
        assert_eq!(inspection_status(Some(ResultView::Cancelled), true), Err("cancelled"));
    }

    #[test]
    fn a_saved_copy_is_not_called_damaged_for_a_budget_or_another_program() {
        for stage in [StageError::InsufficientStorage, StageError::StorageUnknown] {
            for error in [VerifiedSetError::from(stage), VerifiedSetError::Observation(ObserveSetError::Staging(stage))] {
                assert_eq!(check_failure(error), Ok(Some(ResultView::Unchecked)));
            }
        }
        assert_eq!(check_failure(OwnershipError::LockUnavailable.into()), Err(ObservationError::Deadline));
        assert_eq!(check_failure(StageError::Changed.into()), Err(ObservationError::InvalidSelection));
        assert_eq!(inspection_status(Some(ResultView::Unchecked), false), Err("cancelled"));
    }

    #[test]
    fn deadline_and_cancellation_remain_distinct_from_invalid_storage() {
        for (stage, observation, label) in [
            (StageError::Deadline, ObservationError::Deadline, "timeout"),
            (StageError::Cancelled, ObservationError::Cancelled, "cancelled"),
            (StageError::Changed, ObservationError::InvalidSelection, "unavailable"),
        ] {
            let binding = BindingError::from(stage);
            assert_eq!(binding_observation_error(binding), observation);
            assert_eq!(search_error(binding), label);
            assert_eq!(verified_observation_error(VerifiedSetError::Binding(binding)), observation);
            assert_eq!(verified_observation_error(VerifiedSetError::Observation(ObserveSetError::Staging(stage))), observation);
        }
    }
}
