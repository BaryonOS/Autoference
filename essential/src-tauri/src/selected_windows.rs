//! Choosing on Windows. The WebView can request a window of the system. It
//! cannot supply or receive a path. One model file and one runtime program; the
//! other choices of `selected_gguf` are not offered here.
use crate::native_text::{texts, Texts};
use autoference_core::local_model::{AuthorizedLocalSelection, ObservationError};
use autoference_core::runtime::{RuntimeError, DEFAULT_CONTEXT};
use autoference_storage::reference_run::Computer;
use autoference_windows_fs::{dialog, program::path_of};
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

pub async fn inspect_model(window: tauri::WebviewWindow, language: &str) -> Reply {
    blocking(window, language, |app, owner, text| {
        let file = File::open(pick(owner, text.gguf_title, "*.gguf")?).map_err(|_| "location")?;
        let bytes = file.metadata().ok().filter(|found| found.is_file() && found.len() > 0).ok_or("location")?.len();
        // A model that has no drive letter could be chosen but never measured.
        path_of(&file).map_err(|_| "location")?;
        let question = text.confirm_check_windows.replace("{bytes}", &bytes.to_string());
        if !dialog::confirm(owner, text.confirm_title, &question) { return Err("cancelled"); }
        // Shared with every other program until a run, so the person can still move or delete it.
        let held = file.try_clone().map_err(|_| "location")?;
        super::reference_measurement::release_model(&app)?;
        let deadline = Instant::now() + Duration::from_secs(300);
        let (observation, estimate) = AuthorizedLocalSelection::from_open_files(true, vec![file], bytes)
            .and_then(|selection| selection.observe_with_memory_at(DEFAULT_CONTEXT, deadline, &AtomicBool::new(false)))
            .map_err(|error| match error {
                ObservationError::Deadline => "timeout",
                ObservationError::Topology => "split",
                _ => "invalid",
            })?;
        let estimate = estimate.filter(|m| m.cache_bytes > 0 && m.cache_bytes < 1 << 53);
        let shortfall = estimate.as_ref().map_or(Value::Null, |m| {
            let (cache, peak) = Computer::THIS.shortfalls(m.cache_bytes, m.host_bytes);
            json!({"cache": cache, "peak": peak, "pressure": null})
        });
        super::reference_measurement::hold_model(&app, held, observation.identity.model_sha256.clone());
        super::reference_measurement::remember(&app);
        Ok(super::gguf_report(&observation, estimate.as_ref(), &shortfall, bytes, 1, false))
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
        let (offer, copy) = autoference_storage::runtime_trust::offer_import(&path, &held.join("runtimes"), deadline, &AtomicBool::new(false))
            .map_err(|error| match error {
                RuntimeError::Closure(reason) => reason.code(),
                _ => "unavailable",
            })?;
        let reply = super::trust_offer_json(&offer);
        *app.state::<super::PendingTrust>().0.lock().map_err(|_| "unavailable")? = Some((held, folder, offer));
        *app.state::<super::reference_measurement::PendingCopy>().0.lock().map_err(|_| "unavailable")? = Some(copy);
        Ok(reply)
    }).await
}
