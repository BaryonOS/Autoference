use super::*;
use autoference_models::model_staging::{
    owned::{
        journaled::{
            local_copy::{copy_local_with_repair, prepare_local_store, CopyOutcome},
            BindingError, VerifiedSetError,
        },
        OwnershipError,
    },
    StageError,
};
use autoference_storage::preferences::{self, Load};

pub(super) enum ResultView {
    Saved,
    Reused,
    Budget,
    Declined,
    Unavailable,
}

pub(super) fn save(
    app: tauri::AppHandle,
    sources: Vec<std::fs::File>,
    digests: &[String],
    deadline: Instant,
    cancel: &AtomicBool,
    approve: impl FnMut(usize, u64, u64) -> bool,
) -> ResultView {
    let Some(path) = crate::preferences_path(&app) else {
        return ResultView::Budget;
    };
    let Load::Loaded(needs) = preferences::load(&path) else {
        return ResultView::Budget;
    };
    let Some(budget) = needs
        .storage
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(1 << 30))
    else {
        return ResultView::Budget;
    };
    let Ok(data) = app.path().app_local_data_dir() else {
        return ResultView::Unavailable;
    };
    if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
        return ResultView::Unavailable;
    }
    // WebKit can create its own data directory with inherited group access.
    // Give model bytes a separate private root without changing existing modes.
    let models = data.with_file_name(format!("{}.models", app.config().identifier));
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
        Err(_) => ResultView::Unavailable,
    }
}

// Only the copy worker waits with the locked preview. GTK receives counts
// and a one-use reply channel, never a descriptor or a model path.
pub(super) fn repair_prompt(
    progress: &Dialog,
    dutch: bool,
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
            let (title, message, action, refuse) = if dutch {
                ("Onderbroken kopie herstellen", format!(
                    "Deel {part} van de privékopie heeft {keep} gecontroleerde bytes.\nDe volgende {tail} bytes verwijderen en opnieuw kopiëren?\nHet origineel blijft intact."),
                 "Herstellen", "Annuleren")
            } else {
                ("Repair interrupted copy", format!(
                    "Part {part} of the private copy has {keep} verified bytes.\nDiscard and recopy the next {tail} bytes?\nThe original stays intact."),
                 "Repair", "Cancel")
            };
            let prompt = dialog(&parent, title, &message,
                &[(refuse, ResponseType::Cancel), (action, ResponseType::Accept)]);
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

pub(super) async fn confirm(parent: &gtk::ApplicationWindow, dutch: bool, bytes: u64) -> bool {
    let (title, message, action) = if dutch {
        ("Lokale kopie bevestigen",format!("De geselecteerde bestanden controleren en {bytes} bytes\nin de privéopslag van Autoference bewaren?\nEen bestaande kopie wordt gecontroleerd of hervat.\nHet origineel blijft intact. Het model wordt niet uitgevoerd of gedeeld.\nGa alleen verder als je dit model mag kopiëren."),"Kopie bewaren")
    } else {
        ("Confirm local copy",format!("Check the selected files and save {bytes} bytes\nin private Autoference storage?\nAn existing copy will be checked or resumed.\nThe original stays intact. The model will not run or be shared.\nContinue only if you have permission to copy this model."),"Save copy")
    };
    let cancel = if dutch { "Annuleren" } else { "Cancel" };
    show(
        parent,
        title,
        &message,
        &[(cancel, ResponseType::Cancel), (action, ResponseType::Accept)],
    )
    .await
        == ResponseType::Accept
}

pub(super) async fn report(parent: &gtk::ApplicationWindow, dutch: bool, result: &ResultView) {
    use ResultView::*;
    let (title,message)=match (result,dutch) {
        (Declined,false)=>("Repair cancelled","The interrupted part was left unchanged."),
        (Declined,true)=>("Herstel geannuleerd","Het onderbroken deel is ongewijzigd gebleven."),
        (Saved,false)=>("Local copy saved","Autoference verified and saved the complete model.\nThe original is unchanged."),
        (Saved,true)=>("Lokale kopie bewaard","Autoference heeft het volledige model gecontroleerd en bewaard.\nHet origineel is ongewijzigd."),
        (Reused,false)=>("Local copy verified","The same model is already in private storage.\nNo second copy was made."),
        (Reused,true)=>("Lokale kopie gecontroleerd","Dit model staat al in de privéopslag.\nEr is geen tweede kopie gemaakt."),
        (Budget,false)=>("Check model storage","Save a model storage budget in Your needs.\nAllow enough free space for the whole model and a 2 GiB reserve."),
        (Budget,true)=>("Modelopslag controleren","Sla een opslagbudget voor modellen op bij Jouw wensen.\nZorg voor vrije ruimte voor het hele model en 2 GiB reserve."),
        (Unavailable,false)=>("Copy not confirmed","The private copy could not be verified.\nCheck local storage and try the same files again.\nThe originals are unchanged."),
        (Unavailable,true)=>("Kopie niet bevestigd","De privékopie kon niet worden gecontroleerd.\nControleer de lokale opslag en probeer dezelfde bestanden opnieuw.\nDe originelen zijn ongewijzigd."),
    };
    show(
        parent,
        title,
        message,
        &[(if dutch { "Sluiten" } else { "Close" }, ResponseType::Cancel)],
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
