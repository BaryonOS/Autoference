use super::*;
use autoference_models::model_staging::{
    complete_set::ObserveSetError,
    owned::{
        journaled::{
            local_copy::{copy_local_with_repair, prepare_local_store, saved::{saved_copies, SavedCopy, SavedCopyPage}, CopyOutcome},
            BindingError, VerifiedSetError,
        },
        OwnershipError,
    },
    StageError,
};
use autoference_storage::preferences::{self, Load};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ResultView {
    Saved,
    Reused,
    Budget,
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

pub(super) fn binding_observation_error(error: BindingError) -> ObservationError {
    match error {
        BindingError::Ownership(OwnershipError::Staging(error)) => stage_observation_error(error),
        _ => ObservationError::InvalidSelection,
    }
}

pub(super) fn verified_observation_error(error: VerifiedSetError) -> ObservationError {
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

pub(super) async fn choose_saved(
    parent: &gtk::ApplicationWindow,
    text: &'static Texts,
    app: tauri::AppHandle,
) -> Result<SavedCopy, &'static str> {
    let cancel = text.cancel;
    let mut cursor: Option<String> = None;
    let mut previous: Vec<Option<String>> = Vec::new();
    loop {
        let (progress, stop) = progress_dialog(parent,
            text.finding_copies, cancel);
        let token = stop.clone();
        let deadline = Instant::now() + Duration::from_secs(10);
        let handle = app.clone();
        let after = cursor.clone();
        let result = spawn_blocking(move || {
            let path = model_directory(&handle).ok_or("unavailable")?;
            if !path.try_exists().map_err(|_| "unavailable")? {
                return Ok(SavedCopyPage::default());
            }
            saved_copies(&path, true, deadline, &token, after.as_deref()).map_err(search_error)
        }).await;
        let stopped = stop.load(Ordering::Acquire);
        progress.hide();
        progress.close();
        if stopped { return Err("cancelled"); }
        let title = text.saved_copies;
        let SavedCopyPage { mut copies, next_after } = result.map_err(|_| "unavailable")??;
        // A page of only empty folders is skipped, not shown; Previous keeps the
        // last shown page because the skipped cursor is never recorded.
        if copies.is_empty() && next_after.is_some() {
            cursor = next_after;
            continue;
        }
        if copies.is_empty() {
            // Only empty folders follow the last shown page: return to it.
            if let Some(prior) = previous.pop() {
                cursor = prior;
                continue;
            }
            show(parent, title, text.no_copies,
                &[(text.close, ResponseType::Cancel)]).await;
            return Err("cancelled");
        }
        let (prompt, action) = (text.choose_copy, text.next_step);
        let picker = Dialog::with_buttons(Some(title), Some(parent),
            DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
            &[(cancel, ResponseType::Cancel), (action, ResponseType::Accept)]);
        if !previous.is_empty() {
            picker.add_button(text.previous_page, ResponseType::Other(2));
        }
        if next_after.is_some() {
            picker.add_button(text.next_page, ResponseType::Other(3));
        }
        let list = gtk::ComboBoxText::new();
        for (i, copy) in copies.iter().enumerate() {
            let n = copy.paths().len();
            list.append_text(&text.copy_entry.replace("{number}", &(i + 1).to_string())
                .replace("{count}", &n.to_string()).replace("{bytes}", &copy.bytes().to_string()));
        }
        list.set_active(Some(0));
        let label = gtk::Label::with_mnemonic(prompt);
        label.set_mnemonic_widget(Some(&list));
        super::wrap(&label);
        let area = picker.content_area();
        area.set_border_width(16);
        area.set_spacing(10);
        area.add(&label);
        area.add(&list);
        area.show_all();
        picker.set_default_response(ResponseType::Cancel);
        if let Some(button) = picker.widget_for_response(ResponseType::Cancel) { button.grab_focus(); }
        let response = picker.run_future().await;
        let index = list.active().map(|n| n as usize);
        picker.hide();
        picker.close();
        if response == ResponseType::Other(2) {
            if let Some(prior) = previous.pop() {
                cursor = prior;
                continue;
            }
        }
        if response == ResponseType::Other(3) {
            if let Some(next) = next_after {
                previous.push(cursor.take());
                cursor = Some(next);
                continue;
            }
        }
        if response != ResponseType::Accept { return Err("cancelled"); }
        let i = index.filter(|&i| i < copies.len()).ok_or("unavailable")?;
        return Ok(copies.swap_remove(i));
    }
}

pub(super) fn storage_budget(app: &tauri::AppHandle) -> Option<u64> {
    let path = crate::preferences_path(app)?;
    let Load::Loaded(needs) = preferences::load(&path) else { return None };
    needs.storage.parse::<u64>().ok()?.checked_mul(1 << 30)
}

pub(super) fn save(
    app: tauri::AppHandle,
    sources: Vec<std::fs::File>,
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
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::NotAuthorized,
        )))) => ResultView::Declined,
        Err(VerifiedSetError::Binding(BindingError::Ownership(OwnershipError::Staging(
            StageError::InsufficientStorage | StageError::StorageUnknown,
        )))) => ResultView::Budget,
        Err(error) => match verified_observation_error(error) {
            ObservationError::Cancelled => ResultView::Cancelled,
            ObservationError::Deadline => ResultView::TimedOut,
            _ => ResultView::Unavailable,
        },
    }
}

// Only the copy worker waits with the locked preview. GTK receives counts
// and a one-use reply channel, never a descriptor or a model path.
pub(super) fn repair_prompt(
    progress: &Dialog,
    text: &'static Texts,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
) -> impl FnMut(usize, u64, u64) -> bool + Send + 'static {
    use std::sync::mpsc::{sync_channel, SyncSender};
    let (send, mut requests) = channel::<(usize, u64, u64, SyncSender<bool>)>(1);
    let parent = progress.clone();
    let stopped = cancel.clone();
    gtk::glib::MainContext::default().spawn_local(async move {
        while let Some((part, keep, tail, reply)) = requests.recv().await {
            if stopped.load(Ordering::Acquire) || Instant::now() >= deadline || !parent.is_visible() {
                break;
            }
            let message = text.repair_message.replace("{number}", &part.to_string())
                .replace("{keep}", &keep.to_string()).replace("{tail}", &tail.to_string());
            let prompt = dialog(&parent, text.repair_title, &message,
                &[(text.cancel, ResponseType::Cancel), (text.repair, ResponseType::Accept)]);
            let child = prompt.clone();
            let stop = parent.connect_response(move |_, _| child.response(ResponseType::Cancel));
            let answer = gtk::glib::future_with_timeout(
                deadline.saturating_duration_since(Instant::now()), prompt.run_future()).await;
            parent.disconnect(stop);
            prompt.hide();
            prompt.close();
            let _ = reply.try_send(matches!(answer, Ok(ResponseType::Accept)));
        }
    });
    move |part, keep, tail| {
        let (reply, result) = sync_channel(1);
        !cancel.load(Ordering::Acquire) && Instant::now() < deadline
            && send.try_send((part, keep, tail, reply)).is_ok()
            && result.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap_or(false)
    }
}

pub(super) async fn confirm(parent: &gtk::ApplicationWindow, text: &'static Texts, bytes: u64) -> bool {
    let message = text.copy_message.replace("{bytes}", &bytes.to_string());
    show(
        parent,
        text.copy_title,
        &message,
        &[(text.cancel, ResponseType::Cancel), (text.copy_action, ResponseType::Accept)],
    )
    .await
        == ResponseType::Accept
}

// The inspection may expire even though the copy was durably committed.
// The caller reports the copy outcome first; stale inspection details are
// withheld separately and cannot change the recorded copy result.
pub(super) fn inspection_status(saved: Option<ResultView>, expired: bool) -> Result<(), &'static str> {
    match saved {
        Some(ResultView::Cancelled) => Err("cancelled"),
        Some(ResultView::TimedOut) => Err("timeout"),
        _ if expired => Err("timeout"),
        _ => Ok(()),
    }
}

pub(super) async fn report(parent: &gtk::ApplicationWindow, text: &'static Texts, result: &ResultView, details_withheld: bool) {
    use ResultView::*;
    let (title, message) = match result {
        Declined => (text.declined_title, text.declined_message),
        Saved => (text.saved_title, text.saved_message),
        Reused => (text.reused_title, text.reused_message),
        Budget => (text.budget_title, text.budget_message),
        Cancelled => (text.cancelled_title, text.cancelled_message),
        TimedOut => (text.timed_out_title, text.timed_out_message),
        Unavailable => (text.unavailable_title, text.unavailable_message),
    };
    let message = if details_withheld && matches!(result, Saved | Reused) {
        format!("{message}\n{}", text.details_withheld)
    } else {
        message.to_owned()
    };
    show(
        parent,
        title,
        &message,
        &[(text.close, ResponseType::Cancel)],
    )
    .await;
}

async fn show(
    parent: &gtk::ApplicationWindow,
    title: &str,
    message: &str,
    buttons: &[(&str, ResponseType)],
) -> ResponseType {
    let prompt = dialog(parent, title, message, buttons);
    let answer = prompt.run_future().await;
    prompt.hide();
    prompt.close();
    answer
}

fn dialog(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    message: &str,
    buttons: &[(&str, ResponseType)],
) -> Dialog {
    let dialog = Dialog::with_buttons(
        Some(title),
        Some(parent),
        DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
        buttons,
    );
    let label = gtk::Label::new(Some(message));
    super::wrap(&label);
    label.set_margin_start(20);
    label.set_margin_end(20);
    label.set_margin_top(20);
    label.set_margin_bottom(20);
    dialog.content_area().add(&label);
    label.show();
    dialog.set_default_response(ResponseType::Cancel);
    if let Some(button) = dialog.widget_for_response(ResponseType::Cancel) {
        button.grab_focus();
    }
    dialog
}


#[cfg(test)]
mod tests {
    use super::*;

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
