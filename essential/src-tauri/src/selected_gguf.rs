//! The WebView can request a native dialog. It cannot supply or receive a path.
use autoference_core::discovery::custom::{AuthorizedModelRoot, AuthorizedRuntimeFile};
use autoference_core::local_model::{selection_linux::SelectedGguf, ObservationError};
use autoference_core::runtime::{declares_reference_context, REFERENCE_CONTEXT};
use gtk::{prelude::*, Dialog, DialogFlags, ResponseType};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use tauri::{
    async_runtime::{channel, spawn_blocking},
    Manager,
};

type Reply = Result<Value, &'static str>;

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Gguf,
    ModelFolder,
    Runtime,
    Service,
}

pub async fn inspect(window: tauri::WebviewWindow, dutch: bool, purpose: Purpose) -> Reply {
    if window.label() != "main" {
        return Err("unavailable");
    }
    let permit = super::reserve_inspection(window.app_handle())?;
    let (sender, mut receiver) = channel(1);
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            gtk::glib::MainContext::default().spawn_local(async move {
                let response = match owner.gtk_window() {
                    Ok(parent) if purpose == Purpose::Service => {
                        super::selected_service::choose(
                            &parent,
                            owner.app_handle().clone(),
                            dutch,
                            permit,
                        )
                        .await
                    }
                    Ok(parent) => choose(&parent, dutch, purpose, permit).await,
                    Err(_) => Err("unavailable"),
                };
                let _ = sender.try_send(response);
            });
        })
        .map_err(|_| "unavailable")?;
    receiver.recv().await.ok_or("unavailable")?
}

async fn choose(
    parent: &gtk::ApplicationWindow,
    dutch: bool,
    purpose: Purpose,
    permit: super::InspectionPermit,
) -> Reply {
    let cancel = if dutch { "Annuleren" } else { "Cancel" };
    let flags = DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT;
    // A native path entry avoids browsing unrelated folders or waking volume monitors.
    let (title, prompt) = match (purpose, dutch) {
        (Purpose::Service, _) => return Err("unavailable"),
        (Purpose::Gguf, false) => ("Choose a local GGUF file", "Full local _path to one .gguf file"),
        (Purpose::Gguf, true) => ("Lokaal GGUF-bestand kiezen", "Volledig lokaal _pad naar één .gguf-bestand"),
        (Purpose::ModelFolder, false) => ("Check a model folder", "Full local folder _path\nCount GGUF entries here without reading files or subfolders."),
        (Purpose::ModelFolder, true) => ("Modelmap controleren", "Volledig lokaal _pad naar de map\nTel GGUF-vermeldingen zonder bestanden of submappen te lezen."),
        (Purpose::Runtime, false) => ("Check a runtime file", "Full local runtime _path\nCheck the filename and mode bits without running or reading the file."),
        (Purpose::Runtime, true) => ("Runtimebestand controleren", "Volledig lokaal _pad naar de runtime\nControleer naam en modusbits zonder het bestand te lezen of uit te voeren."),
    };
    let action = match (purpose, dutch) {
        (Purpose::Gguf, false) => "Continue",
        (Purpose::Gguf, true) => "Verder",
        (_, false) => "Inspect",
        (_, true) => "Controleren",
    };
    let picker = Dialog::with_buttons(
        Some(title),
        Some(parent),
        flags,
        &[
            (cancel, ResponseType::Cancel),
            (action, ResponseType::Accept),
        ],
    );
    let entry = gtk::Entry::new();
    entry.set_width_chars(48);
    entry.set_max_length(4096);
    entry.set_truncate_multiline(false);
    entry.set_activates_default(true);
    let label = gtk::Label::with_mnemonic(prompt);
    label.set_mnemonic_widget(Some(&entry));
    let area = picker.content_area();
    area.set_border_width(16);
    area.set_spacing(10);
    area.add(&label);
    area.add(&entry);
    area.show_all();
    picker.set_default_response(if purpose == Purpose::Gguf {
        ResponseType::Accept
    } else {
        ResponseType::Cancel
    });
    entry.grab_focus();
    let accepted = picker.run_future().await == ResponseType::Accept;
    let path = std::path::PathBuf::from(entry.text().as_str());
    entry.set_text("");
    picker.hide();
    picker.close();
    if !accepted {
        return Err("cancelled");
    }
    if purpose != Purpose::Gguf {
        return spawn_blocking(move || {
            let _permit = permit;
            inspect_location(&path, purpose)
        })
        .await
        .map_err(|_| "unavailable")?;
    }
    let (file, permit) = spawn_blocking(move || (SelectedGguf::from_picker(&path), permit))
        .await
        .map_err(|_| "unavailable")?;
    let selected = file.map_err(|_| "location")?;
    let confirm = Dialog::with_buttons(
        Some(if dutch {
            "Modelcontrole bevestigen"
        } else {
            "Confirm model inspection"
        }),
        Some(parent),
        flags,
        &[
            (cancel, ResponseType::Cancel),
            (
                if dutch { "Controleren" } else { "Inspect" },
                ResponseType::Accept,
            ),
        ],
    );
    let bytes = selected.bytes();
    let message = if dutch {
        format!("Dit bestand lokaal lezen en hashen ({bytes} bytes)?\nHet model wordt niet uitgevoerd of gedeeld.")
    } else {
        format!("Read and hash this file locally ({bytes} bytes)?\nThe model will not run or be shared.")
    };
    let label = gtk::Label::new(Some(&message));
    label.set_margin_start(20);
    label.set_margin_end(20);
    label.set_margin_top(20);
    label.set_margin_bottom(20);
    confirm.content_area().add(&label);
    label.show();
    confirm.set_default_response(ResponseType::Cancel);
    if let Some(button) = confirm.widget_for_response(ResponseType::Cancel) {
        button.grab_focus();
    }
    let approved = confirm.run_future().await == ResponseType::Accept;
    confirm.hide();
    confirm.close();
    if !approved {
        return Err("cancelled");
    }

    let progress = Dialog::with_buttons(
        Some(if dutch {
            "GGUF controleren…"
        } else {
            "Inspecting GGUF…"
        }),
        Some(parent),
        flags,
        &[(cancel, ResponseType::Cancel)],
    );
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    progress.connect_response(move |_, _| stop.store(true, Ordering::Release));
    let spinner = gtk::Spinner::new();
    progress.content_area().add(&spinner);
    spinner.start();
    progress.show_all();
    let token = cancelled.clone();
    let result = spawn_blocking(move || {
        let _permit = permit;
        let deadline = Instant::now() + Duration::from_secs(300);
        selected.authorize(true)?.observe(deadline, &token)
    })
    .await;
    let stopped = cancelled.load(Ordering::Acquire);
    progress.hide();
    progress.close();
    if stopped {
        return Err("cancelled");
    }
    let observation = result.map_err(|_| "unavailable")?.map_err(|e| match e {
        ObservationError::Cancelled => "cancelled",
        ObservationError::Deadline => "timeout",
        ObservationError::Topology => "split",
        _ => "invalid",
    })?;
    Ok(json!({
        "schema":"essential-selected-gguf-v1", "file_bytes":bytes,
        "tensors":observation.tensor_count, "context":observation.context_length_reported,
        "reference_minimum":REFERENCE_CONTEXT,
        "declares_minimum":declares_reference_context(observation.context_length_reported),
        "version":observation.layouts[0].version, "execution_enabled":false,
        "compatibility_verified":false
    }))
}

fn inspect_location(path: &std::path::Path, purpose: Purpose) -> Reply {
    let hint = match purpose {
        Purpose::ModelFolder => {
            let snapshot = AuthorizedModelRoot::from_picker(true, path)
                .and_then(AuthorizedModelRoot::inspect)
                .map_err(|_| "location")?;
            let root = snapshot.current().ok_or("timeout")?;
            json!({"entries":root.direct_gguf_entries, "truncated":root.truncated,
                "skipped":root.other_entries_uninspected})
        }
        Purpose::Runtime => {
            let snapshot = AuthorizedRuntimeFile::from_picker(true, path)
                .and_then(AuthorizedRuntimeFile::inspect)
                .map_err(|_| "location")?;
            let file = snapshot.current().ok_or("timeout")?;
            json!({"runtime":file.runtime, "execute_bit":file.unix_executable_bit_reported})
        }
        Purpose::Gguf | Purpose::Service => return Err("unavailable"),
    };
    Ok(json!({"schema":"essential-location-v1", "hint":hint,
        "execution_enabled":false, "compatibility_verified":false}))
}
