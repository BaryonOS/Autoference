//! The WebView can request a native dialog. It cannot supply or receive a path.
use autoference_core::discovery::custom::{AuthorizedModelRoot, AuthorizedRuntimeFile, SelectionError};
use autoference_core::historical_learning::Execution;
use autoference_core::local_model::{selection_linux::SelectedGguf, ObservationError, MAX_SHARDS};
use autoference_core::runtime::{declares_context, DEFAULT_CONTEXT};
use crate::native_text::{texts, Texts};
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
mod local_copy;
type Learning = (Execution, std::path::PathBuf);

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Gguf,
    ModelFolder,
    Runtime,
    Service,
    /// ADR-009: import a runtime and offer its copy for a trust decision.
    TrustRuntime,
    /// A permanent runtime folder chosen instead of the default.
    RuntimeFolder,
}

pub async fn inspect(window: tauri::WebviewWindow, language: &str, purpose: Purpose) -> Reply {
    dispatch(window, texts(language), purpose, None).await
}

pub async fn learn(window: tauri::WebviewWindow, language: &str, scope: Execution, database: std::path::PathBuf) -> Reply {
    dispatch(window, texts(language), Purpose::Gguf, Some((scope, database))).await
}

async fn dispatch(window: tauri::WebviewWindow, text: &'static Texts, purpose: Purpose, learning: Option<Learning>) -> Reply {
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
                            text,
                            permit,
                        )
                        .await
                    }
                    Ok(parent) => choose(&parent, text, purpose, permit, learning, owner.app_handle().clone()).await,
                    Err(_) => Err("unavailable"),
                };
                let _ = sender.try_send(response);
            });
        })
        .map_err(|_| "unavailable")?;
    receiver.recv().await.ok_or("unavailable")?
}

fn progress_dialog(parent: &gtk::ApplicationWindow, title: &str, cancel: &str) -> (Dialog, Arc<AtomicBool>) {
    let progress = Dialog::with_buttons(
        Some(title), Some(parent), DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
        &[(cancel, ResponseType::Cancel)],
    );
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    progress.connect_response(move |_, _| stop.store(true, Ordering::Release));
    let spinner = gtk::Spinner::new();
    progress.content_area().add(&spinner);
    spinner.start();
    progress.show_all();
    (progress, cancelled)
}

// Translations may be longer than the English line breaks allow for.
fn wrap(label: &gtk::Label) {
    label.set_line_wrap(true);
    label.set_max_width_chars(72);
}

/// Opens the file window of the system and puts what was chosen in `entry`.
fn browse_button(picker: &Dialog, entry: &gtk::Entry, title: &'static str, text: &'static Texts, purpose: Purpose) -> gtk::Button {
    let button = gtk::Button::from_icon_name(Some("folder-open-symbolic"), gtk::IconSize::Button);
    button.set_tooltip_text(Some(title));
    if let Some(accessible) = button.accessible() { accessible.set_name(title); }
    let (picker, entry) = (picker.downgrade(), entry.downgrade());
    button.connect_clicked(move |_| {
        let (Some(picker), Some(entry)) = (picker.upgrade(), entry.upgrade()) else { return };
        let action = if matches!(purpose, Purpose::ModelFolder | Purpose::RuntimeFolder) {
            gtk::FileChooserAction::SelectFolder
        } else {
            gtk::FileChooserAction::Open
        };
        let chooser = gtk::FileChooserDialog::with_buttons(Some(title), Some(&picker), action,
            &[(text.cancel, ResponseType::Cancel), (text.next_step, ResponseType::Accept)]);
        chooser.set_modal(true);
        chooser.set_default_response(ResponseType::Accept);
        if purpose == Purpose::Gguf {
            let filter = gtk::FileFilter::new();
            for pattern in ["*.gguf", "*.GGUF"] { filter.add_pattern(pattern); }
            chooser.set_filter(&filter);
        }
        chooser.connect_response(move |chooser, response| {
            if response == ResponseType::Accept {
                // The entry holds text, so a name that is not UTF-8 cannot be chosen.
                if let Some(path) = chooser.filename().as_deref().and_then(std::path::Path::to_str) { entry.set_text(path); }
            }
            chooser.close();
            entry.grab_focus();
        });
        chooser.show();
    });
    button
}

async fn choose(
    parent: &gtk::ApplicationWindow,
    text: &'static Texts,
    purpose: Purpose,
    permit: super::InspectionPermit,
    learning: Option<Learning>,
    app: tauri::AppHandle,
) -> Reply {
    let cancel = text.cancel;
    let flags = DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT;
    // Folders are browsed only when the person asks for it with the button beside the path.
    let (title, prompt) = match purpose {
        Purpose::Service => return Err("unavailable"),
        Purpose::Gguf => (text.gguf_title, text.gguf_prompt),
        Purpose::ModelFolder => (text.model_folder_title, text.model_folder_prompt),
        Purpose::Runtime => (text.runtime_title, text.runtime_prompt),
        Purpose::TrustRuntime => (text.copy_runtime_title, text.copy_runtime_prompt),
        Purpose::RuntimeFolder => (text.runtime_folder_title, text.runtime_folder_prompt),
    };
    let action = if purpose == Purpose::Gguf { text.next_step } else { text.inspect };
    let picker = Dialog::with_buttons(
        Some(title),
        Some(parent),
        flags,
        &[
            (cancel, ResponseType::Cancel),
            (action, ResponseType::Accept),
        ],
    );
    let add_part = (purpose == Purpose::Gguf).then(|| picker.add_button(
        text.add_part,
        ResponseType::Apply,
    ));
    let entry = gtk::Entry::new();
    entry.set_width_chars(48);
    entry.set_max_length(4096);
    entry.set_truncate_multiline(false);
    entry.set_activates_default(true);
    let label = gtk::Label::with_mnemonic(prompt);
    wrap(&label);
    label.set_mnemonic_widget(Some(&entry));
    let area = picker.content_area();
    area.set_border_width(16);
    area.set_spacing(10);
    area.add(&label);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.pack_start(&entry, true, true, 0);
    line.pack_start(&browse_button(&picker, &entry, title, text, purpose), false, false, 0);
    area.add(&line);
    let checksum = matches!(purpose, Purpose::Gguf | Purpose::Runtime).then(|| {
        let input = gtk::Entry::new();
        input.set_width_chars(64);
        // Keep one extra character so an overlong paste cannot become a valid digest.
        input.set_max_length(65);
        input.set_truncate_multiline(false);
        input.set_activates_default(true);
        let label = gtk::Label::with_mnemonic(if purpose == Purpose::Runtime { text.runtime_checksum } else { text.part_checksum });
        wrap(&label);
        label.set_mnemonic_widget(Some(&input));
        area.add(&label);
        area.add(&input);
        let warning = gtk::Label::new(None);
        warning.set_no_show_all(true);
        area.add(&warning);
        (input, warning)
    });
    area.show_all();
    picker.set_default_response(if purpose == Purpose::Gguf {
        ResponseType::Accept
    } else {
        ResponseType::Cancel
    });
    let mut paths = Vec::new();
    let mut expected = Vec::new();
    let mut stored = None;
    let library = (purpose == Purpose::Gguf).then(|| picker.add_button(
        text.saved_copies_button,
        ResponseType::Other(1),
    ));
    if let (Some(button), Some((input, _))) = (&library, &checksum) {
        for field in [&entry, input] {
            let button = button.clone();
            let path = entry.downgrade();
            let hash = input.downgrade();
            field.connect_changed(move |_| {
                button.set_sensitive(path.upgrade().is_some_and(|p| p.text().is_empty())
                    && hash.upgrade().is_some_and(|h| h.text().is_empty()));
            });
        }
    }
    entry.grab_focus();
    let result = loop {
        let response = picker.run_future().await;
        if response == ResponseType::Other(1) && purpose == Purpose::Gguf && paths.is_empty()
            && entry.text().is_empty() && checksum.as_ref().is_some_and(|(input, _)| input.text().is_empty()) {
            picker.hide();
            match local_copy::choose_saved(parent, text, app.clone()).await {
                Ok(copy) => {
                    paths.extend_from_slice(copy.paths());
                    stored = Some(copy);
                    break Ok(());
                }
                Err(reason) => break Err(reason),
            }
        }
        if !matches!(response, ResponseType::Accept | ResponseType::Apply) {
            break Err("cancelled");
        }
        let path = std::path::PathBuf::from(entry.text().as_str());
        if path.as_os_str().is_empty() {
            break Err("location");
        }
        if let Some((input, warning)) = &checksum {
            if append_checksum(&mut expected, paths.len(), &input.text()).is_err() {
                warning.set_text(if !paths.is_empty() && expected.is_empty() { text.checksum_blank } else { text.checksum_invalid });
                warning.show();
                input.grab_focus();
                input.select_region(0, -1);
                continue;
            }
            warning.hide();
            input.set_text("");
        }
        entry.set_text("");
        paths.push(path);
        if response == ResponseType::Accept {
            break Ok(());
        }
        let Some(add) = &add_part else { break Err("cancelled") };
        if let Some(button) = &library { button.hide(); }
        if paths.len() >= MAX_SHARDS {
            break Err("split");
        }
        let next = paths.len() + 1;
        add.set_sensitive(next < MAX_SHARDS);
        picker.set_title(&text.choose_part.replace("{number}", &next.to_string()));
        entry.grab_focus();
    };
    entry.set_text("");
    if let Some((input, _)) = checksum { input.set_text(""); }
    picker.hide();
    picker.close();
    result?;
    if purpose == Purpose::RuntimeFolder {
        let path = paths.pop().ok_or("location")?;
        return spawn_blocking(move || {
            let _permit = permit;
            super::choose_runtime_root(&app, &path)
        })
        .await
        .map_err(|_| "unavailable")?;
    }
    if purpose == Purpose::TrustRuntime {
        let path = paths.pop().ok_or("location")?;
        // The offer is bound to this held folder's identity; a later switch, a
        // retargeted link or a recreated folder leaves it ungrantable. The copy
        // goes through the same held descriptor, so it lands in that folder.
        let (folder, _) = super::runtime_folder(&app)?;
        let held = super::folder_id(&folder)?;
        let pinned = folder.try_clone().map_err(|_| "unavailable")?;
        let runtimes = std::path::PathBuf::from(format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&folder))).join("runtimes");
        let deadline = Instant::now() + Duration::from_secs(120);
        let (offer, copy) = spawn_blocking(move || {
            let _permit = permit;
            let _folder = folder;
            autoference_storage::runtime_trust::offer_import(&path, &runtimes, deadline, &AtomicBool::new(false))
        })
        .await
        .map_err(|_| "unavailable")?
        .map_err(|error| match error {
            autoference_core::runtime::RuntimeError::Closure(reason) => reason.code(),
            _ => "unavailable",
        })?;
        let reply = super::trust_offer_json(&offer);
        *app.state::<super::PendingTrust>().0.lock().map_err(|_| "unavailable")? = Some((held, pinned, offer));
        *app.state::<super::reference_measurement::PendingCopy>().0.lock().map_err(|_| "unavailable")? = Some(copy);
        return Ok(reply);
    }
    if purpose != Purpose::Gguf {
        let path = paths.pop().ok_or("location")?;
        let checksum = expected.pop();
        let progress = checksum.as_ref().map(|_| progress_dialog(parent,
            text.checking_runtime, cancel));
        let token = progress.as_ref().map(|(_, stop)| stop.clone()).unwrap_or_default();
        let deadline = Instant::now() + Duration::from_secs(30);
        let report = spawn_blocking(move || {
            let _permit = permit;
            inspect_location(&path, purpose, checksum.as_deref(), deadline, &token)
        })
        .await;
        if let Some((dialog, stop)) = progress {
            let cancelled = stop.load(Ordering::Acquire);
            dialog.hide();
            dialog.close();
            if cancelled { return Err("cancelled"); }
        }
        if Instant::now() >= deadline { return Err("timeout"); }
        return report.map_err(|_| "unavailable")?;
    }
    let count = paths.len();
    let (file, permit) = spawn_blocking(move || (SelectedGguf::from_ordered_paths(&paths), permit))
        .await
        .map_err(|_| "unavailable")?;
    let selected = file.map_err(|error| match error {
        ObservationError::Topology => "split",
        _ => "location",
    })?;
    if stored.as_ref().is_some_and(|s| s.bytes() != selected.bytes()) {
        return Err("location");
    }
    let confirm = Dialog::with_buttons(
        Some(text.confirm_title),
        Some(parent),
        flags,
        &[
            (cancel, ResponseType::Cancel),
            (
                if learning.is_some() { text.check_and_train } else { text.inspect },
                ResponseType::Accept,
            ),
        ],
    );
    let can_copy = learning.is_none() && stored.is_none();
    if can_copy {
        confirm.add_button(text.keep_copy, ResponseType::Apply);
    }
    let bytes = selected.bytes();
    let model_required = learning.is_some();
    let message = if let Some((scope, _)) = &learning {
        let target = match scope {
            Execution::Cpu => "CPU",
            Execution::Hybrid => text.hybrid,
        };
        text.confirm_learning.replace("{target}", target)
    } else {
        text.confirm_check.to_owned()
    };
    let message = message.replace("{count}", &count.to_string()).replace("{bytes}", &bytes.to_string());
    let message = if expected.is_empty() { message } else { format!("{message}\n{}", text.confirm_checksum) };
    let label = gtk::Label::new(Some(&message));
    wrap(&label);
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
    let answer = confirm.run_future().await;
    confirm.hide();
    confirm.close();
    let copy = match answer {
        ResponseType::Accept => false,
        ResponseType::Apply if can_copy && local_copy::confirm(parent, text, bytes).await => true,
        _ => return Err("cancelled"),
    };

    let progress_label = if model_required { text.checking_session } else if copy { text.saving_copy } else { text.checking_gguf };
    if !model_required { super::reference_measurement::release_model(&app)?; }
    let (progress, cancelled) = progress_dialog(parent, progress_label, cancel);
    let token = cancelled.clone();
    let supplied = !expected.is_empty();
    let deadline = Instant::now() + Duration::from_secs(if copy || stored.is_some() { 1800 } else { 300 });
    let repair = copy.then(|| local_copy::repair_prompt(&progress, text, deadline, token.clone()));
    // `app` moves into the worker; this handle keeps the held model afterwards.
    let holder = app.clone();
    let result = spawn_blocking(move || {
        let _permit = permit;
        let sources = (copy || stored.is_some()).then(|| selected.copy_sources(true)).transpose()?;
        if let Some(saved) = &stored {
            saved.check_selection(sources.as_deref().ok_or(ObservationError::InvalidSelection)?, deadline, &token)
                .map_err(local_copy::binding_observation_error)?;
        }
        // A single-file model stays held for a later reference measurement.
        let held = (count == 1 && !model_required).then(|| selected.copy_sources(true)).transpose()?;
        let selection = selected.authorize(true)?;
        let (observation, estimate) = if model_required {
            (selection.observe(deadline, &token)?, None)
        } else {
            selection.observe_with_memory_at(DEFAULT_CONTEXT, deadline, &token)?
        };
        let matched = !supplied || observation.identity.shard_sha256 == expected;
        if let Some(saved) = stored {
            saved.verify(sources.as_deref().ok_or(ObservationError::InvalidSelection)?,
                &observation.identity.shard_sha256,
                local_copy::storage_budget(&app).ok_or(ObservationError::InvalidSelection)?,
                true, deadline, &token)
                .map_err(local_copy::verified_observation_error)?;
        }
        let saved = sources.zip(repair).filter(|_| matched).map(|(files, approve)|
            local_copy::save(app, files, &observation.identity.shard_sha256, deadline, &token, approve));
        let estimate = estimate.filter(|m| matched && m.cache_bytes > 0 && m.cache_bytes < 1 << 53);
        let details = match learning {
            Some((scope, database)) if matched => {
                let report = autoference_storage::historical_learning::analyze_latest_for_model(
                    &database, scope, &observation, deadline, token);
                super::learning_view(scope, report, true)
            }
            Some(_) => Value::Null,
            None => estimate.as_ref().map_or(Value::Null, |m| {
                memory_shortfalls(m.cache_bytes, m.host_bytes, deadline, token)
            }),
        };
        // The optional resource probe is bounded by the same inspection deadline.
        // A durable copy outcome is reported separately from inspection details.
        let expired = Instant::now() >= deadline;
        Ok::<_, ObservationError>((observation, estimate, matched, details, saved, expired, held))
    })
    .await;
    // A late stop can withhold inspection details but cannot undo a commit.
    let stopped = cancelled.load(Ordering::Acquire);
    progress.hide();
    progress.close();
    if let Ok(Ok((_, _, _, _, Some(outcome), expired, _))) = &result {
        local_copy::report(parent, text, outcome, *expired || stopped).await;
    }
    if stopped {
        return Err("cancelled");
    }
    let (observation, estimate, matched, details, saved, expired, held) = result.map_err(|_| "unavailable")?.map_err(|e| match e {
        ObservationError::Cancelled => "cancelled",
        ObservationError::Deadline => "timeout",
        ObservationError::Topology => "split",
        ObservationError::MetadataConflict
        | ObservationError::Inspect(autoference_core::gguf::InspectError::InvalidStructure)
            if count > 1 => "split",
        _ => "invalid",
    })?;
    local_copy::inspection_status(saved, expired)?;
    if !matched {
        return Err("mismatch");
    }
    if model_required {
        return Ok(details);
    }
    if let (Some(model), Ok(mut slot)) = (held.and_then(|mut files| files.pop()), holder.state::<super::reference_measurement::HeldModel>().0.lock()) {
        *slot = Some(model);
    }
    super::reference_measurement::remember(&holder);
    let shortfall = details;
    Ok(json!({
        "schema":"essential-selected-gguf-v1", "file_bytes":bytes, "file_count":count,
        "checksums_matched":supplied,
        "tensors":observation.tensor_count, "context":observation.context_length_reported,
        "reference_minimum":DEFAULT_CONTEXT,
        "reference_q8_kv_bytes":estimate.as_ref().map(|m| m.cache_bytes),
        "reference_cpu_peak_bytes":estimate.and_then(|m| m.host_bytes),
        "cpu_cache_shortfall":shortfall.get("cache"),
        "cpu_peak_shortfall":shortfall.get("peak"),
        "cpu_pressure_exceeded":shortfall.get("pressure"),
        "declares_minimum":declares_context(observation.context_length_reported, DEFAULT_CONTEXT),
        "version":observation.layouts[0].version, "execution_enabled":false,
        "compatibility_verified":false
    }))
}

fn memory_shortfalls(cache: u64, peak: Option<u64>, deadline: Instant, cancel: Arc<AtomicBool>) -> Value {
    use autoference_core::{hardware::resources::linux_memory, supervision::linux_limits::CpuReferenceSafety};
    static BUSY: AtomicBool = AtomicBool::new(false);
    let budget = Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now()));
    let Ok(policy) = CpuReferenceSafety::new(0, budget) else { return Value::Null };
    let until = deadline.min(Instant::now() + budget);
    super::optional_probe(&BUSY, budget, move || {
        let Some(host) = linux_memory::observe_with_pressure(until, &cancel) else { return Value::Null };
        let now = Instant::now();
        if now >= until || cancel.load(Ordering::Acquire) { return Value::Null; }
        let memory = host.host_memory.as_ref();
        json!({
            "cache":memory.and_then(|m| policy.cache_shortfall(m, cache, now)),
            "peak":memory.zip(peak).and_then(|(m, n)| policy.peak_shortfall(m, n, now)),
            "pressure":host.pressure.as_ref().and_then(|p| policy.pressure_exceeded(p, now)),
        })
    })
}

fn append_checksum(expected: &mut Vec<String>, part: usize, value: &str) -> Result<(), &'static str> {
    if value.is_empty() && expected.is_empty() {
        return Ok(());
    }
    if expected.len() != part || value.len() != 64 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("checksum");
    }
    expected.push(value.to_ascii_lowercase());
    Ok(())
}

#[test]
fn checksums_are_optional_only_for_the_whole_selection() {
    let mut expected = Vec::new();
    let hex = "Ab09".repeat(16);
    assert_eq!(append_checksum(&mut expected, 0, ""), Ok(()));
    assert_eq!(append_checksum(&mut expected, 1, &hex), Err("checksum"));
    for bad in ["0".repeat(63), "g".repeat(64), "é".repeat(32), format!("{hex}\n"), format!("{hex}0")] {
        assert_eq!(append_checksum(&mut expected, 0, &bad), Err("checksum"));
    }
    append_checksum(&mut expected, 0, &hex).unwrap();
    assert_eq!(append_checksum(&mut expected, 1, ""), Err("checksum"));
    append_checksum(&mut expected, 1, &"1".repeat(64)).unwrap();
    assert_eq!(expected, [hex.to_ascii_lowercase(), "1".repeat(64)]);
}

fn inspect_location(path: &std::path::Path, purpose: Purpose, checksum: Option<&str>,
                    deadline: Instant, cancel: &AtomicBool) -> Reply {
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
            let snapshot = match checksum {
                Some(expected) => AuthorizedRuntimeFile::compare_picker_sha256(true, path, expected, deadline, cancel),
                None => AuthorizedRuntimeFile::from_picker(true, path).and_then(AuthorizedRuntimeFile::inspect),
            }.map_err(|err| match err {
                SelectionError::ChecksumMismatch => "mismatch",
                SelectionError::TooLarge => "too_large",
                SelectionError::Expired => "timeout",
                SelectionError::Cancelled => "cancelled",
                SelectionError::Unavailable => "unavailable",
                _ => "location",
            })?;
            let file = snapshot.current().ok_or("timeout")?;
            let mut hint = json!({"runtime":file.runtime, "execute_bit":file.unix_executable_bit_reported});
            if checksum.is_some() { hint["checksum_matched"] = json!(true); }
            hint
        }
        Purpose::Gguf | Purpose::Service | Purpose::TrustRuntime | Purpose::RuntimeFolder => return Err("unavailable"),
    };
    Ok(json!({"schema":"essential-location-v1", "hint":hint,
        "execution_enabled":false, "compatibility_verified":false}))
}
