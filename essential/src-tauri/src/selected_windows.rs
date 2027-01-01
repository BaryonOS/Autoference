//! Choosing on Windows. The WebView can request a window of the system. It
//! cannot supply or receive a path. One model file or a saved copy, and one
//! runtime program; the other choices of `selected_gguf` are not offered here.
use crate::native_text::{texts, Texts};
use autoference_core::local_model::{AuthorizedLocalSelection, ObservationError};
use autoference_core::runtime::{RuntimeError, DEFAULT_CONTEXT};
use autoference_storage::reference_run::Computer;
use autoference_windows_fs::{dialog::{self, Answer, Question}, program::path_of};
use autoference_models::model_staging::owned::{journaled::local_copy::saved::SavedCopy};
use crate::saved_models::{self, ResultView};
use serde_json::{json, Value};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tauri::{async_runtime::spawn_blocking, Manager};

type Reply = Result<Value, &'static str>;
/// The only program that is offered for a copy.
const PROGRAM: &str = "llama-server.exe";

/// Runs `then` with the window handle and the texts, one inspection at a time.
async fn blocking(window: tauri::WebviewWindow, language: &str,
    then: impl FnOnce(tauri::AppHandle, isize, &'static Texts) -> Reply + Send + 'static) -> Reply {
    if window.label() != "main" { return Err("unavailable"); }
    let permit = super::reserve_inspection(window.app_handle())?;
    let owner = window.hwnd().map_err(|_| "unavailable")?.0 as isize;
    let (app, text) = (window.app_handle().clone(), texts(language));
    spawn_blocking(move || {
        let _permit = permit;
        then(app, owner, text)
    }).await.map_err(|_| "unavailable")?
}

fn pick(owner: isize, title: &str, pattern: &str) -> Result<PathBuf, &'static str> {
    dialog::pick_file(owner, title, pattern).map_err(|_| "unavailable")?.ok_or("cancelled")
}

/// Offer the saved copies before a file. `None` means that the person wants a file.
fn choose_saved(app: &tauri::AppHandle, owner: isize, text: &'static Texts) -> Result<Option<SavedCopy>, &'static str> {
    let mut pending = false;
    let (mut copies, mut after, mut unreadable) = (Vec::new(), None, false);
    loop {
        let deadline = Instant::now() + Duration::from_secs(10);
        let Ok((page, pending_removals)) = saved_models::saved_page(app, deadline, &AtomicBool::new(false), after.as_deref()) else {
            unreadable = true;
            break;
        };
        pending |= pending_removals;
        unreadable |= page.unreadable;
        copies.extend(page.copies);
        after = page.next_after;
        if after.is_none() { break; }
    }
    if unreadable {
        // Say so, but do not keep the person from the other copies or a file.
        dialog::ask(owner, &Question { title: text.saved_copies, message: text.unavailable_message, rows: &[],
            accept: None, other: None, cancel: text.close });
    }
    if pending {
        let skip = if copies.is_empty() { text.gguf_title } else { text.next_step };
        match dialog::ask(owner, &Question { title: text.saved_copies, message: text.finish_prompt, rows: &[],
            accept: Some(text.finish_action), other: Some(skip), cancel: text.cancel }) {
            Answer::Accepted(0) => {
                let message = saved_models::finish_deletions(app, text)?;
                dialog::ask(owner, &Question { title: text.saved_copies, message, rows: &[],
                    accept: None, other: None, cancel: text.close });
                return Err("copy_result_shown");
            }
            Answer::Other => {}
            _ => return Err("cancelled"),
        }
    }
    if copies.is_empty() { return Ok(None); }
    let rows: Vec<String> = copies.iter().enumerate().map(|(i, copy)| text.copy_entry
        .replace("{number}", &(i + 1).to_string()).replace("{count}", &copy.paths().len().to_string())
        .replace("{bytes}", &copy.bytes().to_string())).collect();
    // The Linux texts mark an access key with an underscore.
    match dialog::ask(owner, &Question { title: text.saved_copies, message: &text.choose_copy.replace('_', ""),
        rows: &rows, accept: Some(text.next_step), other: Some(text.gguf_title), cancel: text.cancel }) {
        Answer::Accepted(row) if row < copies.len() => Ok(Some(copies.swap_remove(row))),
        Answer::Other => Ok(None),
        _ => Err("cancelled"),
    }
}

pub async fn inspect_model(window: tauri::WebviewWindow, language: &str) -> Reply {
    blocking(window, language, |app, owner, text| {
        let mut stored = choose_saved(&app, owner, text)?;
        let paths = match &stored {
            Some(copy) => copy.paths().to_vec(),
            None => vec![pick(owner, text.gguf_title, "*.gguf")?],
        };
        let mut files = Vec::with_capacity(paths.len());
        let mut bytes = 0u64;
        for path in &paths {
            let file = File::open(path).map_err(|error| match error.raw_os_error() {
                // A sharing or lock violation: another program holds it, so try again later.
                Some(32 | 33) => "timeout",
                _ => "location",
            })?;
            let found = file.metadata().ok().filter(|found| found.is_file() && found.len() > 0).ok_or("location")?;
            bytes = bytes.checked_add(found.len()).ok_or("location")?;
            // A model that has no drive letter could be chosen but never measured.
            path_of(&file).map_err(|_| "location")?;
            files.push(file);
        }
        let question = text.confirm_check_windows.replace("{bytes}", &bytes.to_string());
        let copy = match dialog::ask(owner, &Question { title: text.confirm_title, message: &question, rows: &[],
            accept: Some(text.inspect), other: Some(if stored.is_some() { text.delete_copy } else { text.keep_copy }), cancel: text.cancel }) {
            Answer::Accepted(_) => false,
            Answer::Other => {
                if let Some(saved) = stored.take() {
                    // Windows deletes no file that is still open here.
                    drop(files);
                    let question = text.delete_message.replace("{bytes}", &bytes.to_string());
                    if dialog::ask(owner, &Question { title: text.delete_title, message: &question, rows: &[],
                        accept: Some(text.delete_action), other: None, cancel: text.cancel }) == Answer::Accepted(0) {
                        let message = saved_models::remove(&app, text, saved)?;
                        dialog::ask(owner, &Question { title: text.delete_title, message, rows: &[],
                            accept: None, other: None, cancel: text.close });
                        return Err("copy_result_shown");
                    }
                    return Err("cancelled");
                }
                let question = text.copy_message.replace("{bytes}", &bytes.to_string());
                if dialog::ask(owner, &Question { title: text.copy_title, message: &question, rows: &[],
                    accept: Some(text.copy_action), other: None, cancel: text.cancel }) != Answer::Accepted(0) {
                    return Err("cancelled");
                }
                true
            }
            Answer::Cancelled => return Err("cancelled"),
        };
        // Shared with every other program until a run, so the person can still move or delete it.
        let handles = || files.iter().map(File::try_clone).collect::<Result<Vec<_>, _>>().map_err(|_| "location");
        // Only a model of one file can be measured later.
        let held = (files.len() == 1).then(handles).transpose()?.and_then(|mut one| one.pop());
        let sources = (copy || stored.is_some()).then(handles).transpose()?;
        let ticket = super::reference_measurement::release_model(&app)?;
        let deadline = Instant::now() + Duration::from_secs(if sources.is_some() { 1800 } else { 300 });
        let refused = |error| match error {
            ObservationError::Cancelled => "cancelled",
            ObservationError::Deadline => "timeout",
            ObservationError::Topology => "split",
            _ => "invalid",
        };
        let tell = |result, stopped| {
            let (title, message) = saved_models::outcome(text, result, stopped);
            dialog::ask(owner, &Question { title, message: &message, rows: &[], accept: None, other: None, cancel: text.close });
            saved_models::inspection_status(Some(result), false)
        };
        // This can be known before reading the whole model.
        if stored.is_some() && saved_models::storage_budget(&app).is_none() { tell(ResultView::Unchecked, false)?; }
        let label = if copy { text.saving_copy } else { text.checking_gguf };
        let (done, stopped) = dialog::work(owner, label, text.cancel, |working| -> Result<_, &'static str> {
            let stop = working.stop();
            if let (Some(saved), Some(files)) = (&stored, &sources) {
                saved.check_selection(files, deadline, stop)
                    .map_err(|error| refused(saved_models::binding_observation_error(error)))?;
            }
            let (observation, estimate) = AuthorizedLocalSelection::from_open_files(true, files, bytes)
                .and_then(|selection| selection.observe_with_memory_at(DEFAULT_CONTEXT, deadline, stop))
                .map_err(refused)?;
            let digests = &observation.identity.shard_sha256;
            let mut result = None;
            if let (Some(saved), Some(files)) = (&stored, &sources) {
                result = saved_models::check_saved(&app, saved, files, digests, deadline, stop).map_err(refused)?;
            }
            if let (true, Some(files)) = (copy, sources) {
                result = Some(saved_models::save(app.clone(), files, bytes, digests, deadline, stop, |part, keep, tail| {
                    let question = text.repair_message.replace("{number}", &part.to_string())
                        .replace("{keep}", &keep.to_string()).replace("{tail}", &tail.to_string());
                    dialog::ask_until(working.owner(owner), &Question { title: text.repair_title, message: &question, rows: &[],
                        accept: Some(text.repair), other: None, cancel: text.cancel }, Some(deadline)) == Answer::Accepted(0)
                }));
            }
            Ok((observation, estimate, result))
        });
        if stopped && done.is_err() { return Err("cancelled"); }
        let (observation, estimate, result) = done?;
        if let Some(result) = result { tell(result, stopped)?; }
        // A stop at the last moment still means that the person does not want this model now.
        if stopped { return Err("cancelled"); }
        let estimate = estimate.filter(|m| m.cache_bytes > 0 && m.cache_bytes < 1 << 53);
        let shortfall = estimate.as_ref().map_or(Value::Null, |m| {
            let (cache, peak) = Computer::THIS.shortfalls(m.cache_bytes, m.host_bytes);
            json!({"cache": cache, "peak": peak, "pressure": null})
        });
        if let Some(held) = held {
            super::reference_measurement::hold_model(&app, ticket, held, observation.identity.model_sha256.clone())?;
        }
        Ok(super::gguf_report(&observation, estimate.as_ref(), &shortfall, bytes, paths.len(), false))
    }).await
}

/// ADR-009: copy a runtime and offer the identity of the copy for a decision.
pub async fn offer_runtime(window: tauri::WebviewWindow, language: &str) -> Reply {
    blocking(window, language, |app, owner, text| {
        let path = pick(owner, text.copy_runtime_title, PROGRAM)?;
        // Another name can be typed in the window.
        if !path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM)) { return Err("runtime-executable-not-member"); }
        let (folder, _) = super::runtime_folder(&app)?;
        let held = super::folder_id(&folder)?;
        let deadline = Instant::now() + Duration::from_secs(120);
        let (done, stopped) = dialog::work(owner, text.checking_runtime, text.cancel, |working|
            autoference_storage::runtime_trust::stage_offer(&path, &held.join("runtimes"), deadline, working.stop()));
        // Dropping a copy that was made removes its folder.
        if stopped { return Err("cancelled"); }
        let (offer, copy) = done.map_err(|error| match error {
            RuntimeError::IDENTITY_CANCELLED => "cancelled",
            RuntimeError::Closure(reason) => reason.code(),
            _ => "unavailable",
        })?;
        app.state::<super::PendingTrust>().publish(super::RuntimeOffer { from: held, _pinned: folder, offer, copy })
    }).await
}
