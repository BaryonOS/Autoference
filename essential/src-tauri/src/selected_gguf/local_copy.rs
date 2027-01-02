use super::*;
pub(super) use crate::saved_models::*;
use autoference_models::model_staging::owned::journaled::local_copy::saved::{SavedCopy, SavedCopyPage};

pub(super) async fn choose_saved(
    parent: &gtk::ApplicationWindow,
    text: &'static Texts,
    app: tauri::AppHandle,
    allow_removal: bool,
) -> Result<SavedCopy, &'static str> {
    let cancel = text.cancel;
    let mut cursor: Option<String> = None;
    let mut previous: Vec<Option<String>> = Vec::new();
    let mut told = false;
    let mut offer_recovery = allow_removal;
    loop {
        let (progress, stop) = progress_dialog(parent,
            text.finding_copies, cancel);
        let token = stop.clone();
        let deadline = Instant::now() + Duration::from_secs(10);
        let handle = app.clone();
        let after = cursor.clone();
        let result = spawn_blocking(move || {
            saved_page(&handle, deadline, &token, after.as_deref())
        }).await;
        let stopped = stop.load(Ordering::Acquire);
        progress.hide();
        progress.close();
        if stopped { return Err("cancelled"); }
        let title = text.saved_copies;
        let (SavedCopyPage { mut copies, next_after, unreadable }, pending_removals) = result.map_err(|_| "unavailable")??;
        if unreadable && !(offer_recovery && pending_removals) && copies.is_empty() && next_after.is_none() && previous.is_empty() {
            return Err("unavailable");
        }
        if unreadable && !told {
            told = true;
            show(parent, title, text.unavailable_message, &[(text.close, ResponseType::Cancel)]).await;
        }
        if offer_recovery && pending_removals {
            offer_recovery = false;
            let mut buttons = vec![(cancel, ResponseType::Cancel)];
            if !copies.is_empty() || next_after.is_some() {
                buttons.push((text.next_step, ResponseType::Other(1)));
            }
            buttons.push((text.finish_action, ResponseType::Accept));
            match show(parent, title, text.finish_prompt, &buttons).await {
                ResponseType::Accept => {
                    let (message, _) = spawn_blocking(move || finish_deletions(&app, text)).await.map_err(|_| "unavailable")??;
                    show(parent, title, message, &[(text.close, ResponseType::Cancel)]).await;
                    return Err("copy_result_shown");
                }
                ResponseType::Other(1) => {}
                _ => return Err("cancelled"),
            }
        }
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
            // The notice about copies that cannot be read was shown already.
            if told { return Err("unavailable"); }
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
                .replace("{count}", &n.to_string()).replace("{bytes}", &text.byte_count(copy.bytes())));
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
    let message = text.copy_message.replace("{bytes}", &text.byte_count(bytes));
    show(
        parent,
        text.copy_title,
        &message,
        &[(text.cancel, ResponseType::Cancel), (text.copy_action, ResponseType::Accept)],
    )
    .await
        == ResponseType::Accept
}

/// Ask, delete the saved copy and tell how that ended.
pub(super) async fn delete(parent: &gtk::ApplicationWindow, text: &'static Texts, app: tauri::AppHandle, saved: SavedCopy)
    -> Result<(), &'static str> {
    let message = text.delete_message.replace("{bytes}", &text.byte_count(saved.bytes()));
    if show(parent, text.delete_title, &message,
        &[(text.cancel, ResponseType::Cancel), (text.delete_action, ResponseType::Accept)]).await == ResponseType::Accept {
        let (message, _) = spawn_blocking(move || remove(&app, text, saved)).await.map_err(|_| "unavailable")??;
        show(parent, text.delete_title, message, &[(text.close, ResponseType::Cancel)]).await;
        return Ok(());
    }
    Err("cancelled")
}

// The inspection may expire even though the copy was durably committed.
// The caller reports the copy outcome first; stale inspection details are
// withheld separately and cannot change the recorded copy result.
pub(super) async fn report(parent: &gtk::ApplicationWindow, text: &'static Texts, result: &ResultView, details_withheld: bool) {
    let (title, message) = outcome(text, *result, details_withheld);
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
