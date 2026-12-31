use autoference_core::{DiscoveryState, KnowledgeState, NativeStatus, ResourceAdmission};
use serde_json::{json, Value};
use autoference_storage::Inventory;
use autoference_storage::experiment_record::Deletion;
use autoference_storage::research_choices::Tests;
use autoference_storage::research_service::ResearchService;
use std::sync::Arc;
use tauri::Manager;
use autoference_core::task_controller::{ControllerError, InspectionPermit, TaskController};

fn reserve_inspection(app: &tauri::AppHandle) -> Result<InspectionPermit, &'static str> {
    app.state::<TaskController>().reserve_inspection().map_err(|error| match error {
        ControllerError::Busy => "inspection_busy",
        _ => "inspection_unavailable",
    })
}

pub mod chat_presentation;
mod offline_collective;
mod offline_outbox;
mod runtime_inventory;
mod accelerator_inventory;
mod cpu_inventory;
#[cfg(target_os = "linux")]
mod selected_gguf;
#[cfg(windows)]
mod selected_windows;
#[cfg(any(target_os = "linux", windows))]
#[allow(dead_code, reason = "some questions are asked on one system only")]
mod native_text;
#[cfg(any(target_os = "linux", windows))]
mod reference_measurement;
#[cfg(any(target_os = "linux", windows))]
mod saved_models;
#[cfg(target_os = "linux")]
mod selected_service;

#[tauri::command]
async fn inspect_selected_service(window: tauri::WebviewWindow, language: String) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { selected_gguf::inspect(window, &language, selected_gguf::Purpose::Service).await }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, language);
        Err("unsupported")
    }
}

/// The usual context, or the smallest one that can be measured for a model that declares less.
#[cfg(any(target_os = "linux", windows))]
fn minimum_context(declared: Option<u64>) -> u32 {
    use autoference_core::runtime::{declares_context, CONTEXTS, DEFAULT_CONTEXT};
    if declares_context(declared, DEFAULT_CONTEXT) { DEFAULT_CONTEXT } else { CONTEXTS[0] }
}

/// What the interface shows of a checked model; no path and no file name.
#[cfg(any(target_os = "linux", windows))]
fn gguf_report(observation: &autoference_core::local_model::LocalModelObservation,
    estimate: Option<&autoference_core::local_model::CpuMemoryEstimate>, shortfall: &Value, bytes: u64, count: usize, supplied: bool) -> Value {
    let minimum = minimum_context(observation.context_length_reported);
    json!({
        "schema":"essential-selected-gguf-v1", "file_bytes":bytes, "file_count":count,
        "checksums_matched":supplied,
        "tensors":observation.tensor_count, "context":observation.context_length_reported,
        "reference_minimum":minimum,
        "reference_q8_kv_bytes":estimate.map(|m| m.cache_bytes),
        "reference_cpu_peak_bytes":estimate.and_then(|m| m.host_bytes),
        "cpu_cache_shortfall":shortfall.get("cache"),
        "cpu_peak_shortfall":shortfall.get("peak"),
        "cpu_pressure_exceeded":shortfall.get("pressure"),
        "declares_minimum":autoference_core::runtime::declares_context(observation.context_length_reported, minimum),
        "version":observation.layouts[0].version, "execution_enabled":false,
        "compatibility_verified":false
    })
}

#[tauri::command]
async fn inspect_selected_gguf(window: tauri::WebviewWindow, language: String) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { selected_gguf::inspect(window, &language, selected_gguf::Purpose::Gguf).await }
    #[cfg(windows)]
    { selected_windows::inspect_model(window, &language).await }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (window, language);
        Err("unsupported")
    }
}

#[tauri::command]
async fn inspect_selected_location(window: tauri::WebviewWindow, language: String, folder: bool) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    {
        use selected_gguf::Purpose;
        selected_gguf::inspect(window, &language, if folder { Purpose::ModelFolder } else { Purpose::Runtime }).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, language, folder);
        Err("unsupported")
    }
}

/// ADR-009: the one runtime closure offered for an explicit local trust
/// decision. Set only by the native runtime picker after import and
/// inspection; taken by the next confirmation, whatever its answer. Bound to
/// the identity (st_dev, st_ino) of the held runtime folder that produced it,
/// not its path: granted only in that folder's store. The folder stays open
/// until the answer, so its inode number cannot be reused by a recreated one.
#[cfg(any(target_os = "linux", windows))]
#[derive(Default)]
struct PendingTrust(std::sync::Mutex<Option<RuntimeOffer>>);

#[cfg(any(target_os = "linux", windows))]
struct RuntimeOffer {
    from: FolderId,
    _pinned: std::fs::File,
    offer: autoference_storage::runtime_trust::TrustOffer,
    copy: autoference_core::runtime::import::StagedRuntime,
}

/// Autoference's runtime folder (imported runtimes, trust store, run journal),
/// held to the ADR-009 walk before any use: created 0700 if missing, refused
/// and never changed otherwise.
/// The folder the user chose instead of the default (owner decision of
/// 2026-12-17). Only a hint: the folder passes the walk again before each use.
const RUNTIME_FOLDER_FILE: &str = "runtime-folder-v1";
/// Set only by the user's explicit choice of temporary storage, for this session.
static TEMPORARY_RUNTIME_FOLDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Serializes switching between temporary storage and a permanent folder.
static RUNTIME_FOLDER_SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The session's temporary folder, under the user's private runtime directory.
fn temporary_runtime_root() -> Result<std::path::PathBuf, &'static str> {
    std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|base| base.is_absolute())
        .map(|base| base.join("autoference")).ok_or("runtime-unsupported")
}

/// Which runtime folder applies and where it is; the choice is reported even
/// when its folder cannot be determined. A stored choice that cannot be read
/// refuses; it never falls back to the default.
fn chosen_runtime_root(app: &tauri::AppHandle) -> (&'static str, Result<std::path::PathBuf, &'static str>) {
    let default = || app.path().local_data_dir()
        .map(|data| autoference_storage::runtime_trust::runtime_root(&data)).map_err(|_| "unavailable");
    // The record of the time used stays in one place there; the supervisor uses no other.
    if cfg!(windows) { return ("default", default()); }
    if TEMPORARY_RUNTIME_FOLDER.load(std::sync::atomic::Ordering::Acquire) {
        return ("temporary", temporary_runtime_root());
    }
    let Ok(config) = app.path().app_config_dir() else { return ("default", Err("unavailable")) };
    match std::fs::read(config.join(RUNTIME_FOLDER_FILE)) {
        Ok(bytes) if bytes.len() <= 4096 => ("chosen", String::from_utf8(bytes).ok().map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute()).ok_or("runtime-folder-unreadable")),
        Ok(_) => ("chosen", Err("runtime-folder-unreadable")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ("default", default()),
        Err(_) => ("chosen", Err("runtime-folder-unreadable")),
    }
}

fn folder_code(error: autoference_core::runtime::RuntimeError) -> &'static str {
    match error {
        autoference_core::runtime::RuntimeError::Closure(reason) => reason.code(),
        _ => "unavailable",
    }
}

fn private_folder_code(root: &std::path::Path) -> Result<std::fs::File, &'static str> {
    autoference_core::runtime::trust::private_folder(root).map_err(folder_code)
}

fn runtime_folder(app: &tauri::AppHandle) -> Result<(std::fs::File, std::path::PathBuf), &'static str> {
    let root = chosen_runtime_root(app).1?;
    Ok((private_folder_code(&root)?, root))
}

fn runtime_root(app: &tauri::AppHandle) -> Result<std::path::PathBuf, &'static str> {
    Ok(runtime_folder(app)?.1)
}

/// A copy or offer from the previous folder must not mix with another folder's trust store.
fn forget_held_runtime(app: &tauri::AppHandle) {
    #[cfg(any(target_os = "linux", windows))]
    if let Ok(mut offer) = app.state::<PendingTrust>().0.lock() { *offer = None; }
    #[cfg(any(target_os = "linux", windows))]
    reference_measurement::forget(app);
}

/// Store Autoference's own folder in the folder the user picked, once it passes the walk.
#[cfg(target_os = "linux")]
fn choose_runtime_root(app: &tauri::AppHandle, root: &std::path::Path) -> Result<Value, &'static str> {
    // A server can report any owner and mode, so nothing there proves that only this user can open it.
    let local = |folder: &std::fs::File| autoference_core::local_model::selection_linux::checked_filesystem(folder)
        .then_some(()).ok_or("runtime-folder-not-local");
    local(&std::fs::File::open(root).map_err(|_| "location")?)?;  // Before anything is created.
    let root = &autoference_storage::runtime_trust::own_folder(root);
    let text = root.to_str().filter(|_| root.is_absolute()).ok_or("location")?;
    local(&private_folder_code(root)?)?;
    let config = app.path().app_config_dir().map_err(|_| "unavailable")?;
    std::fs::create_dir_all(&config).map_err(|_| "unavailable")?;
    let staged = config.join(format!("{RUNTIME_FOLDER_FILE}.new"));
    let _switch = RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    std::fs::write(&staged, text).and_then(|()| std::fs::rename(&staged, config.join(RUNTIME_FOLDER_FILE)))
        .map_err(|_| "unavailable")?;
    TEMPORARY_RUNTIME_FOLDER.store(false, std::sync::atomic::Ordering::Release);
    forget_held_runtime(app);
    Ok(runtime_folder_status(app.clone()))
}

/// Which folder applies and whether it passes, without its path. Only reads:
/// a missing folder is reported ready when it would be created at first use.
#[tauri::command]
fn runtime_folder_status(app: tauri::AppHandle) -> Value {
    let (choice, root) = chosen_runtime_root(&app);
    let state = root.as_ref().map_err(|code| *code).and_then(|root| autoference_core::runtime::trust::probe_private_folder(root).map_err(folder_code))
        .err().unwrap_or("ready");
    #[cfg(target_os = "linux")]
    let advice = matches!(state, "runtime-ancestor-group-writable" | "runtime-ancestor-world-writable")
        .then(|| Some((root.ok()?, app.path().home_dir().ok()?))).flatten()
        .and_then(|(root, home)| autoference_storage::runtime_trust::folder_advice(&root, &home));
    #[cfg(not(target_os = "linux"))]
    let advice: Option<&str> = None;
    json!({"schema":"essential-runtime-folder-v1", "choice":choice, "state":state, "advice":advice})
}

/// The explicit, session-only temporary storage. Imports and trust decisions
/// made here are lost when the session ends.
#[tauri::command]
fn use_temporary_runtime_folder(app: tauri::AppHandle) -> Result<Value, &'static str> {
    use std::sync::atomic::Ordering;
    if cfg!(windows) { return Err("unsupported"); }
    // Checked before the switch, so a refused folder never leaves temporary mode on.
    let switch = RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    private_folder_code(&temporary_runtime_root()?)?;
    if !TEMPORARY_RUNTIME_FOLDER.swap(true, Ordering::AcqRel) { forget_held_runtime(&app); }
    drop(switch);
    Ok(runtime_folder_status(app))
}

/// The native dialog takes a permanent folder; the WebView never sees its path.
#[tauri::command]
async fn choose_runtime_folder(window: tauri::WebviewWindow, language: String) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { selected_gguf::inspect(window, &language, selected_gguf::Purpose::RuntimeFolder).await }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, language);
        Err("unsupported")
    }
}

/// The trust store, reached through the checked folder's held descriptor, so a
/// link retargeted after the check cannot redirect it. Keep the `File` open
/// while the path is used. Also returns the held folder's identity.
fn trust_path(app: &tauri::AppHandle) -> Result<(std::fs::File, std::path::PathBuf, FolderId), &'static str> {
    let (folder, root) = runtime_folder(app)?;
    #[cfg(target_os = "linux")]
    {
        let id = folder_id(&folder)?;
        let held = std::path::PathBuf::from(format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&folder)));
        drop(root);
        Ok((folder, held.join(autoference_storage::runtime_trust::STORE_FILE), id))
    }
    #[cfg(windows)]
    {
        // The folder is held without sharing deletion, so its own path stays right.
        drop(root);
        let id = folder_id(&folder)?;
        let store = id.join(autoference_storage::runtime_trust::STORE_FILE);
        Ok((folder, store, id))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        drop((folder, root));
        Err("runtime-unsupported")
    }
}

#[cfg(not(windows))]
type FolderId = (u64, u64);
/// While the folder is held, nothing else can take its place there.
#[cfg(windows)]
type FolderId = std::path::PathBuf;

#[cfg(windows)]
fn folder_id(folder: &std::fs::File) -> Result<FolderId, &'static str> {
    autoference_windows_fs::program::path_of(folder).map_err(|_| "unavailable")
}

/// The held folder's (st_dev, st_ino), read from the descriptor, never the path.
#[cfg(target_os = "linux")]
fn folder_id(folder: &std::fs::File) -> Result<(u64, u64), &'static str> {
    use std::os::unix::fs::MetadataExt;
    folder.metadata().map(|stat| (stat.dev(), stat.ino())).map_err(|_| "unavailable")
}

#[cfg(any(target_os = "linux", windows))]
impl PendingTrust {
    fn publish(&self, pending: RuntimeOffer) -> Result<Value, &'static str> {
        use autoference_storage::runtime_trust::TrustOffer;
        let reply = json!({"schema":"essential-runtime-trust-offer-v1", "identity":pending.offer.identity(),
            "backend":TrustOffer::BACKEND, "revision":TrustOffer::REVISION, "signature_verified":false});
        *self.0.lock().map_err(|_| "unavailable")? = Some(pending);
        Ok(reply)
    }
}

#[cfg(any(target_os = "linux", windows))]
impl RuntimeOffer {
    fn grant_copy(self, here: &FolderId, store: &autoference_storage::runtime_trust::RuntimeTrustStore,
        identity: &str, confirmed: bool) -> Result<autoference_core::runtime::import::ImportedRuntime, &'static str>
    {
        use autoference_storage::runtime_trust::{Answer, GrantError, TrustStoreError};
        let Self { from, _pinned, offer, copy } = self;
        store.grant((&from == here).then_some(offer), Answer { identity, confirmed }).map_err(|error| match error {
            GrantError::Unknown => "trust_unknown",
            GrantError::NotConfirmed => "cancelled",
            GrantError::Store(TrustStoreError::Revoked) => "trust_revoked",
            GrantError::Store(_) => "unavailable",
        })?;
        Ok(copy.keep())
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn confirmation_promotes_only_its_own_import_even_after_another_pick() {
    use autoference_storage::runtime_trust::{stage_offer, RuntimeTrustStore, STORE_FILE};
    use std::{fs, os::unix::fs::DirBuilderExt, sync::atomic::AtomicBool, time::{Duration, Instant}};

    let root = ["XDG_RUNTIME_DIR", "HOME"].into_iter().filter_map(std::env::var_os)
        .map(|base| std::path::PathBuf::from(base).join(format!("runtime-offer-{}", std::process::id())))
        .find(|path| autoference_core::runtime::trust::probe_private_folder(path).is_ok())
        .expect("a private runtime or home directory for the trust fixture");
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let folder = fs::File::open(&root).unwrap();
    let here = folder_id(&folder).unwrap();
    let store = RuntimeTrustStore::open_at(&root.join(STORE_FILE)).unwrap();
    let slot = PendingTrust::default();
    let pick = |name: &str| {
        let path = root.join(name);
        fs::copy("/bin/true", &path).unwrap();
        let (offer, copy) = stage_offer(&path, &root.join("runtimes"),
            Instant::now() + Duration::from_secs(30), &AtomicBool::new(false)).unwrap();
        let reply = slot.publish(RuntimeOffer { from: here, _pinned: folder.try_clone().unwrap(), offer, copy }).unwrap();
        reply["identity"].as_str().unwrap().to_owned()
    };
    let take = || slot.0.lock().unwrap().take().unwrap();
    let copies = || fs::read_dir(root.join("runtimes")).unwrap().count();
    pick("superseded");
    let first = pick("first");
    assert_eq!(copies(), 1);
    let answering = take();
    let second = pick("second");
    assert_ne!(first, second);
    let granted = answering.grant_copy(&here, &store, &first, true).unwrap();
    assert_eq!(autoference_storage::last_choice::name(&granted.executable).as_deref(), Some("first"));
    assert_eq!(take().grant_copy(&here, &store, &second, false).err(), Some("cancelled"));
    assert_eq!(copies(), 1);
    pick("second");
    assert_eq!(take().grant_copy(&here, &store, &first, true).err(), Some("trust_unknown"));
    pick("second");
    let elsewhere = folder_id(&fs::File::open(root.parent().unwrap()).unwrap()).unwrap();
    assert_eq!(take().grant_copy(&elsewhere, &store, &second, true).err(), Some("trust_unknown"));
    store.revoke(&first).unwrap();
    pick("first");
    assert_eq!(take().grant_copy(&here, &store, &first, true).err(), Some("trust_revoked"));
    assert_eq!(copies(), 1);
    assert!(root.join("second").is_file());

    let id = pick("replace");
    let staged = fs::read_dir(root.join("runtimes")).unwrap().map(|e| e.unwrap().path())
        .find(|dir| dir.join("replace").exists()).unwrap();
    fs::remove_file(staged.join("replace")).unwrap();
    fs::write(staged.join("replace"), b"replacement").unwrap();
    fs::write(staged.join("other"), b"unrelated").unwrap();
    assert_eq!(take().grant_copy(&here, &store, &id, false).err(), Some("cancelled"));
    assert_eq!(fs::read(staged.join("replace")).unwrap(), b"replacement");
    assert_eq!(fs::read(staged.join("other")).unwrap(), b"unrelated");
    drop(store);
    fs::remove_dir_all(root).unwrap();
}

/// Copy a runtime into Autoference's folder and offer its identity; the
/// WebView never supplies or receives a path.
#[tauri::command]
async fn prepare_runtime_trust(window: tauri::WebviewWindow, language: String) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { selected_gguf::inspect(window, &language, selected_gguf::Purpose::TrustRuntime).await }
    #[cfg(windows)]
    { selected_windows::offer_runtime(window, &language).await }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (window, language);
        Err("unsupported")
    }
}

/// The user's answer to the pending offer. Only this grants `LocallyTrusted`.
#[tauri::command]
async fn confirm_runtime_trust(app: tauri::AppHandle, identity: String, confirmed: bool) -> Result<Value, &'static str> {
    #[cfg(any(target_os = "linux", windows))]
    return tauri::async_runtime::spawn_blocking(move || {
        use autoference_storage::runtime_trust::RuntimeTrustStore;
        let _switch = RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
        let pending = app.state::<PendingTrust>().0.lock().map_err(|_| "unavailable")?.take();
        let (_folder, path, here) = trust_path(&app)?;
        let store = RuntimeTrustStore::open_at(&path).map_err(|_| "unavailable")?;
        let copy = pending.ok_or("trust_unknown")?.grant_copy(&here, &store, &identity, confirmed)?;
        reference_measurement::settle_copy(&app, copy, here, &identity)?;
        Ok(json!({"schema":"essential-runtime-trust-v1", "identity":identity, "state":"locally_trusted"}))
    }).await.map_err(|_| "unavailable")?;
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app, identity, confirmed);
        Err("runtime-unsupported")
    }
}

/// The time limits a reference measurement offers, the recommended one and
/// whether this build may run it at all; the interface only displays them.
#[tauri::command]
fn reference_time_limits() -> Value {
    use autoference_storage::reference_limit::TimeLimit;
    let presets: Vec<Value> = TimeLimit::PRESETS.iter().map(|limit| json!({"name":limit.name(), "minutes":limit.minutes()})).collect();
    json!({"schema":"essential-reference-time-limits-v1", "presets":presets,
        "cold_cpu":cfg!(target_os = "linux") && autoference_core::INFERENCE_ENABLED,
        "manual_minutes":[TimeLimit::MANUAL_MINUTES.start(), TimeLimit::MANUAL_MINUTES.end()],
        "contexts":autoference_core::runtime::CONTEXTS,
        "recommended":TimeLimit::RECOMMENDED.name(), "recommendation_calibrated":false,
        "inference_enabled":autoference_core::INFERENCE_ENABLED})
}

/// One supervised CPU reference measurement of the held model with the held,
/// trusted runtime copy, bounded by the user's chosen limit. Takes no path.
/// Refused while this build has inference switched off.
#[tauri::command]
async fn run_reference_measurement(app: tauri::AppHandle, limit: String, minutes: Option<u32>, context: u32, compare: bool, run_id: [u32; 2], cold: Option<bool>) -> Result<Value, &'static str> {
    #[cfg(any(target_os = "linux", windows))]
    { reference_measurement::run(app, limit, minutes, context, compare, run_id, cold.unwrap_or(false)).await }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app, limit, minutes, context, compare, run_id, cold);
        Err("unsupported")
    }
}

/// Recheck the displayed options without changing the saved choice.
#[tauri::command]
async fn check_settings(app: tauri::AppHandle) -> Result<Value, &'static str> {
    #[cfg(any(target_os = "linux", windows))]
    { tauri::async_runtime::spawn_blocking(move || reference_measurement::check(&app)).await.map_err(|_| "settings_unreadable")? }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = app;
        Err("unsupported")
    }
}

/// Use the setting the last comparison found better, or go back to the one
/// before it. Echo the displayed revision. The application holds the thread counts.
#[tauri::command]
async fn choose_settings(app: tauri::AppHandle, undo: bool, view_id: u32) -> Result<Value, &'static str> {
    #[cfg(any(target_os = "linux", windows))]
    {
        tauri::async_runtime::spawn_blocking(move || {
            reference_measurement::change_settings(&app, view_id, undo)
        }).await.map_err(|_| "settings_unreadable")?
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app, undo, view_id);
        Err("unsupported")
    }
}

/// What is still chosen from the last start; `forget` clears it.
#[tauri::command]
async fn remembered_choice(app: tauri::AppHandle, forget: bool, show: Option<[u32; 2]>) -> Result<Value, &'static str> {
    #[cfg(any(target_os = "linux", windows))]
    {
        tauri::async_runtime::spawn_blocking(move || match (forget, show) {
            (false, Some([view_id, context])) => reference_measurement::show_context(&app, view_id, context),
            (true, Some(_)) => Err("reference_changed"),
            (_, None) => reference_measurement::remembered(&app, forget),
        }).await.map_err(|_| "unavailable")?
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app, forget, show);
        Err("unsupported")
    }
}

#[tauri::command]
fn reference_measurement_progress(app: tauri::AppHandle, run_id: Option<[u32; 2]>) -> Value {
    #[cfg(any(target_os = "linux", windows))]
    { reference_measurement::progress(&app, run_id) }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = app;
        let mut reply = json!({"schema":"essential-reference-progress-v1", "running":false, "completed":0, "planned":0});
        if run_id.is_some() {
            reply["matches_run"] = json!(false);
            reply["can_stop"] = json!(false);
            reply["cancel_requested"] = json!(false);
        }
        reply
    }
}

#[tauri::command]
fn cancel_reference_measurement(app: tauri::AppHandle, run_id: [u32; 2]) -> Value {
    #[cfg(any(target_os = "linux", windows))]
    { reference_measurement::cancel(&app, run_id) }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app, run_id);
        json!({"schema":"essential-reference-progress-v1", "running":false, "cancel_requested":false})
    }
}

/// Every copy that is still trusted, also one that was forgotten or replaced.
#[tauri::command]
async fn trusted_runtimes(app: tauri::AppHandle) -> Result<Value, &'static str> {
    use autoference_storage::runtime_trust::RuntimeTrustStore;
    let (folder, path, _) = trust_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _held = folder;
        // Looking creates no store.
        let copies = if path.try_exists().map_err(|_| "unavailable")? {
            RuntimeTrustStore::open_at(&path).and_then(|store| store.trusted()).map_err(|_| "unavailable")?
        } else { Vec::new() };
        Ok(json!({"schema":"essential-trusted-runtimes-v1", "copies":copies}))
    }).await.map_err(|_| "unavailable")?
}

/// Terminal: the identity can no longer launch, whether or not it was trusted.
#[tauri::command]
async fn revoke_runtime_trust(app: tauri::AppHandle, identity: String) -> Result<Value, &'static str> {
    use autoference_storage::runtime_trust::RuntimeTrustStore;
    let (folder, path, _from) = trust_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _switch = RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
        let _held = folder;
        let store = RuntimeTrustStore::open_at(&path).map_err(|_| "unavailable")?;
        store.revoke(&identity).map_err(|_| "trust_unknown")?;
        #[cfg(any(target_os = "linux", windows))]
        reference_measurement::revoked(&app, &_from, &identity);
        Ok(json!({"schema":"essential-runtime-trust-v1", "identity":identity, "state":"revoked"}))
    }).await.map_err(|_| "unavailable")?
}

fn discovery(value: DiscoveryState) -> &'static str {
    match value {
        DiscoveryState::NotInspected => "not_inspected",
        DiscoveryState::Partial => "partial",
        DiscoveryState::Complete => "complete",
        DiscoveryState::Unavailable => "unavailable",
    }
}

#[tauri::command]
async fn application_status(app: tauri::AppHandle) -> Value {
    let status = NativeStatus::current();
    let licences: Vec<_> = app.path().resource_dir().into_iter()
        .flat_map(|folder| ["LICENCE.txt", "THIRD-PARTY-LICENCES.txt"].map(|name| folder.join(name)))
        .filter(|file| file.is_file()).map(|file| plain_path(&file)).collect();
    let newer_data = tauri::async_runtime::spawn_blocking(move || newer_data(&app)).await.unwrap_or_default();
    json!({
        "schema": "essential-status-v1",
        "os": status.os,
        "architecture": status.architecture,
        "available_parallelism": status.available_parallelism,
        "hardware_discovery": discovery(status.hardware_discovery),
        "local_ai_discovery": discovery(status.local_ai_discovery),
        "admission": match status.admission {
            ResourceAdmission::Unknown => "unknown",
            ResourceAdmission::Rejected => "rejected",
            ResourceAdmission::Admitted => "admitted",
        },
        "knowledge": match status.knowledge {
            KnowledgeState::Unavailable => "unavailable",
            KnowledgeState::NoEligibleProfile => "no_eligible_profile",
            KnowledgeState::CandidateForLocalValidation => "candidate_for_local_validation",
        },
        "development_mode": status.development_mode,
        "research_transmission_enabled": status.research_transmission_enabled,
        "inference_enabled": status.inference_enabled,
        "newer_data": newer_data,
        "licences": licences,
    })
}

/// The path as a person can paste it. Windows gives the program's own folder with `\\?\` in front.
fn plain_path(path: &std::path::Path) -> String {
    let path = path.to_string_lossy();
    path.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with("UNC")).unwrap_or(&path).to_owned()
}

/// The folders where the app keeps data, when a newer version left a database there; else none.
fn newer_data(app: &tauri::AppHandle) -> Vec<std::path::PathBuf> {
    // Not a chosen folder for the runtime: it can hold files of the person.
    let own = app.path().local_data_dir().ok().map(|data| autoference_storage::runtime_trust::runtime_root(&data));
    let data = app.path().app_local_data_dir().ok();
    let models = data.as_ref().map(|data| data.with_file_name(format!("{}.models", app.config().identifier)));
    let copies = models.as_ref().and_then(|models| std::fs::read_dir(models.join("local-models-v1")).ok());
    let mut kept: Vec<_> = [app.path().app_config_dir().ok(), data, models, own].into_iter().flatten().filter(|folder| folder.is_dir()).collect();
    kept.dedup(); // On macOS settings and data share a folder.
    let inside = copies.into_iter().flatten().flatten().map(|entry| entry.path());
    if has_newer_data(kept.iter().cloned().chain(inside).chain(chosen_runtime_root(app).1.ok())) { kept } else { vec![] }
}

/// Whether a newer version of the app left a database in one of these folders.
fn has_newer_data(mut folders: impl Iterator<Item = std::path::PathBuf>) -> bool {
    folders.any(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let path = entry.path();
        path.extension().is_some_and(|end| end == "sqlite3") && entry.file_type().is_ok_and(|kind| kind.is_file())
            && autoference_storage::newer_format(&path)
    }))
}

pub mod publication_presentation;

fn knowledge_json(inventory: Inventory) -> Value {
    let counts = match inventory {
        Inventory::Stored { generation, prefill, combined } =>
            json!({"gen": generation, "prefill": prefill, "combined": combined}),
        _ => Value::Null,
    };
    json!({
        "schema": "essential-local-knowledge-inventory-v1",
        "state": inventory.state(),
        "counts": counts,
        "compatibility_verified": false,
        "activation_enabled": false,
    })
}

#[tauri::command]
async fn local_knowledge_summary(app: tauri::AppHandle) -> Value {
    // The renderer supplies neither paths nor SQL. Only the existing default
    // engine location is inspected on desktop; other scopes need a reviewed
    // native selection mechanism. Mobile storage remains sandboxed.
    let path = if cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) {
        app.path().home_dir().ok().map(|p| p.join("ai").join("autotuner-results").join("experiments.sqlite3"))
    } else { None };
    let outbox = app
        .try_state::<offline_outbox::OfflineOutbox>()
        .map_or("unconfigured", |state| state.0);
    let (inventory, offline_collective) = tauri::async_runtime::spawn_blocking(move || {
        let inventory = path.as_deref().map_or(Inventory::Unavailable, autoference_storage::inspect);
        let collective = app
            .try_state::<offline_collective::OfflineCache>()
            .map_or("unconfigured", |cache| cache.state());
        (inventory, collective)
    })
    .await
    .unwrap_or((Inventory::Unavailable, "local_fallback"));
    // The debug startup probe observes status without paths or record contents.
    #[cfg(debug_assertions)]
    if std::env::var_os("AUTOFERENCE_STARTUP_PROBE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("essential-knowledge-ipc:{}", inventory.state());
        eprintln!("essential-offline-collective-ipc:{offline_collective}");
        eprintln!("essential-offline-outbox-ipc:{outbox}");
    }
    let mut response = knowledge_json(inventory);
    response["offline_collective"] = json!({"state": offline_collective, "outbox": outbox});
    response
}

#[tauri::command]
async fn local_runtime_inventory() -> Value {
    match tauri::async_runtime::spawn_blocking(|| {
        let result = autoference_core::discovery::runtime_inventory();
        #[cfg(debug_assertions)]
        if std::env::var_os("AUTOFERENCE_STARTUP_PROBE").as_deref() == Some(std::ffi::OsStr::new("1")) {
            eprintln!("essential-runtime-ipc:{}", result.scope);
        }
        runtime_inventory::project(result)
    }).await {
        Ok(report) => report,
        Err(_) => json!({"schema":"essential-runtime-inventory-v1","scope":"unavailable","truncated":false,"hints":[]}),
    }
}

#[tauri::command]
async fn hardware_inventory() -> Value {
    hardware_inventory_with(autoference_core::hardware::inspect, || {
        #[cfg(target_os = "linux")]
        return autoference_core::hardware::accelerator::inspect_with_permissions()
            .map(|(inventory, permissions)| accelerator_inventory::with_permissions(inventory, permissions))
            .unwrap_or(Value::Null);
        #[cfg(not(target_os = "linux"))]
        accelerator_inventory::project(autoference_core::hardware::accelerator::inspect())
    }, cpu_inventory::inspect).await
}

// A timed-out kernel read cannot be interrupted. Keep its slot until the
// worker exits, discard late data and never pile up workers on refresh.
fn optional_probe(
    busy: &'static std::sync::atomic::AtomicBool,
    budget: std::time::Duration,
    inspect: impl FnOnce() -> Value + Send + 'static,
) -> Value {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Slot(&'static AtomicBool);
    impl Drop for Slot {
        fn drop(&mut self) { self.0.store(false, Ordering::Release); }
    }
    if busy.swap(true, Ordering::AcqRel) {
        return Value::Null;
    }
    let slot = Slot(busy);
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::Builder::new().spawn(move || {
        let report = inspect();
        drop(slot);
        let _ = send.send(report);
    });
    if worker.is_err() { return Value::Null; }
    receive.recv_timeout(budget).unwrap_or(Value::Null)
}

async fn hardware_inventory_with(
    base: fn() -> autoference_core::hardware::HardwareInventory,
    accelerators: fn() -> Value,
    topology: fn() -> Value,
) -> Value {
    use std::sync::atomic::AtomicBool;
    static INTERFACES: AtomicBool = AtomicBool::new(false);
    static PROCESSOR: AtomicBool = AtomicBool::new(false);
    const BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
    let info = tauri::async_runtime::spawn_blocking(base).await;
    match info {
        Ok(info) => {
            let interfaces = tauri::async_runtime::spawn_blocking(move ||
                optional_probe(&INTERFACES, BUDGET, accelerators));
            let processor = tauri::async_runtime::spawn_blocking(move ||
                optional_probe(&PROCESSOR, BUDGET, topology));
            let interfaces = interfaces.await.unwrap_or(Value::Null);
            let processor = processor.await.unwrap_or(Value::Null);
            #[cfg(debug_assertions)]
            if std::env::var_os("AUTOFERENCE_STARTUP_PROBE").as_deref() == Some(std::ffi::OsStr::new("1")) {
                eprintln!("essential-hardware-ipc:{}", info.source);
            }
            json!({
                "schema": "essential-hardware-v1",
                "source": info.source,
                "accelerator_interfaces": interfaces,
                "processor": processor,
                "capabilities": {
                    "cpu_models": info.cpu_models, "logical_cpus": info.logical_cpus,
                    "physical_cores": info.physical_cores, "ram_total_bytes": info.ram_total_bytes,
                    "gpu_state": info.gpu_state,
                    "gpus": info.gpus.iter().map(|g| json!({
                        "vendor": g.vendor, "model": g.model, "dedicated_memory_bytes": g.dedicated_memory_bytes
                    })).collect::<Vec<_>>(),
                },
                "resources": {
                    "ram_available_bytes": info.ram_available_bytes,
                    "gpu_used_dedicated_memory_bytes": info.gpus.iter().map(|g| g.used_dedicated_memory_bytes).collect::<Vec<_>>(),
                    "admission": "unknown"
                }
            })
        }
        Err(_) => json!({"schema":"essential-hardware-v1","source":"unavailable"}),
    }
}

#[cfg(all(test, panic = "unwind"))]
#[test]
fn failed_accelerator_worker_preserves_the_base_report_without_admission() {
    let report = tauri::async_runtime::block_on(hardware_inventory_with(
        || autoference_core::hardware::HardwareInventory {
            source: "desktop_native_partial", logical_cpus: Some(3), ..Default::default()
        },
        || panic!("fixture"),
        || json!({"process_features":[]}),
    ));
    assert_eq!(report["capabilities"]["logical_cpus"], 3);
    assert_eq!(report["processor"], json!({"process_features":[]}));
    assert_eq!(report["resources"]["admission"], "unknown");
    assert_eq!(report.get("accelerator_interfaces"), Some(&Value::Null));
}

#[cfg(all(test, panic = "unwind"))]
#[test]
fn failed_base_skips_optional_inventory() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    let report = tauri::async_runtime::block_on(hardware_inventory_with(
        || panic!("fixture"),
        || { STARTED.store(true, Ordering::SeqCst); Value::Null },
        || { STARTED.store(true, Ordering::SeqCst); Value::Null },
    ));
    assert_eq!(report, json!({"schema":"essential-hardware-v1","source":"unavailable"}));
    assert!(!STARTED.load(Ordering::SeqCst));
}

#[test]
fn slow_probe_refuses_refresh_until_exit_and_never_reuses_late_results() {
    use std::sync::{atomic::{AtomicBool, Ordering}, mpsc};
    use std::time::{Duration, Instant};
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (release, wait) = mpsc::channel();
    let limit = Duration::from_secs(3);
    assert!(optional_probe(&BUSY, Duration::from_millis(5), move || {
        let _ = wait.recv_timeout(limit);
        json!("late")
    }).is_null());
    assert!(BUSY.load(Ordering::Acquire));
    assert!(optional_probe(&BUSY, limit, || json!("overlap")).is_null());
    release.send(()).unwrap();
    let deadline = Instant::now() + limit;
    while BUSY.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(optional_probe(&BUSY, limit, || json!("fresh")), "fresh");
}

pub mod advice_presentation;

#[tauri::command]
async fn model_cache_inventory(app: tauri::AppHandle) -> Value {
    let hints = match app.path().home_dir() {
        Ok(home) => tauri::async_runtime::spawn_blocking(move || autoference_core::model_cache::inventory(&home)).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    json!({"schema":"essential-model-cache-v1",
        "scope": if hints.is_empty() {"unavailable"} else {"default_desktop_cache_hints"},
        "hints":hints.iter().map(|h| json!({
            "provider":h.provider,"state":h.state,"entries":h.entries,"truncated":h.truncated
        })).collect::<Vec<_>>()})
}

fn needs_json(result: autoference_storage::preferences::Load) -> Value {
    use autoference_storage::preferences::Load;
    let (state, requirements) = match result {
        Load::Missing => ("missing", Value::Null),
        Load::Unavailable => ("unavailable", Value::Null),
        Load::Loaded(needs) => ("loaded", json!({
            "task": needs.task, "language": needs.language, "priority": needs.priority,
            "modality": needs.modality, "storage": needs.storage, "responsiveness": needs.responsiveness,
        })),
    };
    json!({"schema":"essential-requirements-v1","state":state,"requirements":requirements})
}

fn preferences_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|p|p.join("preferences-v1.sqlite3"))
}

#[tauri::command]
async fn load_requirements(app: tauri::AppHandle) -> Value {
    use autoference_storage::preferences::Load;
    let result = match preferences_path(&app) {
        Some(path) => tauri::async_runtime::spawn_blocking(move || autoference_storage::preferences::load(&path))
            .await.unwrap_or(Load::Unavailable),
        None => Load::Unavailable,
    };
    needs_json(result)
}

#[tauri::command]
async fn save_requirements(app: tauri::AppHandle, request: Value) -> Result<Value, &'static str> {
    use autoference_core::requirements::{Requirements,FIELDS};
    let fields = request.as_object().filter(|v|v.len()==FIELDS.len()).ok_or("invalid_preferences")?;
    let mut values = [""; 6];
    for (i,key) in FIELDS.iter().enumerate() {
        values[i] = fields.get(*key).and_then(Value::as_str).ok_or("invalid_preferences")?;
    }
    let needs = Requirements::parse(values).ok_or("invalid_preferences")?;
    let path = preferences_path(&app).ok_or("preferences_unavailable")?;
    tauri::async_runtime::spawn_blocking(move || {
        autoference_storage::preferences::save(&path,&needs).map_err(|_|"preferences_unavailable")?;
        Ok(needs_json(autoference_storage::preferences::Load::Loaded(needs)))
    }).await.map_err(|_|"preferences_unavailable")?
}

// Presentation adapter only. Use the existing native M06.1 contract over
// explicitly inspected local service metadata and saved closed preferences.
// No public request, selected manifest, storage/context estimate or authority.
fn local_shortlist(
    reports: &[autoference_models::Inventory],
    needs: autoference_storage::preferences::Load,
) -> (&'static str, Value) {
    use autoference_models::shortlist::{shortlist, Needs};
    use autoference_storage::preferences::Load;
    let needs = match needs {
        Load::Loaded(needs) => needs,
        Load::Missing => return ("preferences_missing", Value::Null),
        Load::Unavailable => return ("preferences_unavailable", Value::Null),
    };
    if !reports.iter().any(|report| report.state == "metadata_responded") {
        return ("metadata_unavailable", Value::Null);
    }
    let needs = Needs {
        task: needs.task,
        language: needs.language,
        modality: needs.modality,
        additional_storage_bytes: None,
        minimum_context_tokens: None,
    };
    match shortlist(needs, reports, None, &[]) {
        Ok(result) => ("available", result.to_json()),
        Err(_) => ("unavailable", Value::Null),
    }
}

#[tauri::command]
async fn inspect_local_models(app: tauri::AppHandle) -> Result<Value, &'static str> {
    let permit = reserve_inspection(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let reports=autoference_models::inspect_local_services();
        model_report(&app, &reports, if reports.is_empty() {"unsupported"} else {"fixed_loopback_metadata"})
    }).await.map_err(|_|"inspection_unavailable")
}

fn model_report(app: &tauri::AppHandle, reports: &[autoference_models::Inventory], scope: &'static str) -> Value {
    let needs=preferences_path(app).as_deref().map(autoference_storage::preferences::load)
        .unwrap_or(autoference_storage::preferences::Load::Unavailable);
    let (shortlist_state, shortlist)=local_shortlist(reports,needs);
    json!({"schema":"essential-local-models-v1", "scope":scope,
        "services":reports.iter().map(|r|r.to_json()).collect::<Vec<_>>(),
        "recommendation":"insufficient_verified_evidence",
        "shortlist_state":shortlist_state,"shortlist":shortlist,
        "inference_enabled":false,"download_enabled":false})
}

fn learning_path(app:&tauri::AppHandle)->Option<std::path::PathBuf> {
    if cfg!(any(target_os="linux",target_os="macos",target_os="windows")){
        app.path().home_dir().ok().map(|p|p.join("ai").join("autotuner-results").join("experiments.sqlite3"))
    }else{None}
}

/// Explicit, bounded native historical learning. No renderer path, digest or SQL.
#[tauri::command]
async fn analyze_local_learning(window:tauri::WebviewWindow,scope:String,
    match_gguf:Option<bool>,language:Option<String>)->Result<Value,&'static str>{
    use autoference_core::historical_learning::{Execution,Report};
    if window.label()!="main" {return Err("learning_unavailable");}
    let scope=Execution::parse(&scope).ok_or("invalid_learning_scope")?;
    let app=window.app_handle();
    let path=learning_path(app);
    if match_gguf==Some(true) {
        #[cfg(target_os="linux")]
        return selected_gguf::learn(window,&language.ok_or("learning_unavailable")?,scope,
            path.ok_or("learning_unavailable")?).await;
        #[cfg(not(target_os="linux"))]
        {let _=language;return Err("unsupported");}
    }
    let permit = reserve_inspection(app).map_err(|error| {
        if error == "inspection_busy" { "learning_busy" } else { "learning_unavailable" }
    })?;
    let report=tauri::async_runtime::spawn_blocking(move||{
        let _permit = permit;
        match path{Some(path)=>autoference_storage::historical_learning::analyze_latest_completed(&path,scope),
            None=>Report::unavailable("unsupported")}
    }).await.map_err(|_|"learning_unavailable")?;
    Ok(learning_view(scope,report,false))
}

fn learning_view(scope:autoference_core::historical_learning::Execution,
    report:autoference_core::historical_learning::Report,match_gguf:bool)->Value {
    let evaluation=report.evaluation.as_ref().map(|e|json!({
        "training":e.training,"calibration":e.calibration,"evaluated":e.evaluated,"predicted":e.predicted,
        "kernel_mae_with_fallback":e.kernel_mae_with_fallback,"median_mae":e.median_mae,
        "interval_coverage":e.interval_coverage,"accepted":e.accepted}));
    let hypothesis=report.hypothesis.as_ref().map(|h|json!({"parameter":h.parameter,"value":h.value,
        "prediction":h.prediction,"lower":h.lower,"upper":h.upper}));
    json!({"schema":"essential-local-learning-v1","state":report.state,"scope":scope.id(),
        "model_match_required":match_gguf,
        "source":"latest_completed_local_session","objective":"cold_screen_combined",
        "eligible_rows":report.eligible_rows,"unique_cells":report.unique_cells,"evaluation":evaluation,
        "hypothesis":hypothesis,"compatibility_verified":false,"activation_enabled":false,
        "research_transmission_enabled":false})
}

/// Every research command waits for a database, so none runs on the main thread.
async fn research<T: Send + 'static>(app: tauri::AppHandle,
    call: impl FnOnce(&Arc<ResearchService>) -> Result<T, &'static str> + Send + 'static) -> Result<T, &'static str> {
    let service = app.try_state::<Arc<ResearchService>>().ok_or("research_unavailable")?.inner().clone();
    tauri::async_runtime::spawn_blocking(move || call(&service)).await.map_err(|_| "research_unavailable")?
}

#[tauri::command]
async fn research_state(app: tauri::AppHandle) -> Result<Value, &'static str> {
    research(app, |service| Ok(service.state())).await
}

#[tauri::command]
async fn set_research_membership(app: tauri::AppHandle, joined: bool) -> Result<Value, &'static str> {
    research(app, move |service| service.set_joined(joined)).await
}

#[tauri::command]
async fn allow_research_tests(app: tauri::AppHandle, kinds: Vec<String>, minutes_per_day: u32,
    memory_ceiling_bytes: u64, memory_free_bytes: u64) -> Result<Value, &'static str> {
    research(app, move |service| service.allow_tests(Tests::new(kinds.iter().map(String::as_str),
        minutes_per_day, memory_ceiling_bytes, memory_free_bytes))).await
}

#[tauri::command]
async fn disallow_research_tests(app: tauri::AppHandle) -> Result<Value, &'static str> {
    research(app, |service| service.refuse_tests()).await
}

#[tauri::command]
async fn set_research_sharing(app: tauri::AppHandle, sharing: String) -> Result<Value, &'static str> {
    research(app, move |service| service.set_sharing(&sharing)).await
}

#[tauri::command]
async fn start_research_session(app: tauri::AppHandle) -> Result<Value, &'static str> {
    research(app, |service| service.start()).await
}

#[tauri::command]
async fn stop_research_session(app: tauri::AppHandle) -> Result<Value, &'static str> {
    research(app, |service| Ok(service.stop())).await
}

#[tauri::command]
async fn research_records(app: tauri::AppHandle, limit: u32, before_session: Option<u32>,
    before_number: Option<u32>) -> Result<Value, &'static str> {
    if before_session.is_some() != before_number.is_some() { return Err("choice_invalid"); }
    research(app, move |service| service.records(before_session.zip(before_number), limit)).await
}

#[tauri::command]
async fn export_research_records(app: tauri::AppHandle) -> Result<String, &'static str> {
    research(app, |service| service.export()).await
}

#[tauri::command]
async fn delete_research_records(app: tauri::AppHandle, what: String, session: Option<u32>,
    number: Option<u32>) -> Result<Value, &'static str> {
    let what = research_deletion(&what, session, number).ok_or("choice_invalid")?;
    research(app, move |service| service.delete(what)).await
}

/// A missing or superfluous number is refused, never read as a wider deletion.
fn research_deletion(what: &str, session: Option<u32>, number: Option<u32>) -> Option<Deletion> {
    match (what, session, number) {
        ("attempt", Some(session), Some(number)) => Some(Deletion::Attempt { session, number }),
        ("session", Some(session), None) => Some(Deletion::Session(session)),
        ("everything", None, None) => Some(Deletion::Everything),
        _ => None,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(TaskController::default())
        .setup(|app| {
            let app_data = app.path().app_local_data_dir().ok();
            app.manage(offline_collective::OfflineCache::from_launch(app_data.clone()));
            app.manage(offline_outbox::OfflineOutbox::from_launch(app_data.clone()));
            if let (Ok(config), Some(data)) = (app.path().app_config_dir(), app_data) {
                app.manage(Arc::new(ResearchService::new(config.join("research-choices-v1.sqlite3"),
                    data.join("research-records-v1.sqlite3"))));
            }
            #[cfg(any(target_os = "linux", windows))]
            reference_measurement::manage(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![application_status, local_knowledge_summary, local_runtime_inventory, hardware_inventory, model_cache_inventory, load_requirements, save_requirements, inspect_local_models, inspect_selected_gguf, inspect_selected_location, inspect_selected_service, analyze_local_learning, prepare_runtime_trust, confirm_runtime_trust, revoke_runtime_trust, trusted_runtimes, run_reference_measurement, check_settings, choose_settings, remembered_choice, reference_time_limits, runtime_folder_status, use_temporary_runtime_folder, choose_runtime_folder, reference_measurement_progress, cancel_reference_measurement, research_state, set_research_membership, allow_research_tests, disallow_research_tests, set_research_sharing, start_research_session, stop_research_session, research_records, export_research_records, delete_research_records])
        .build(tauri::generate_context!())
        .expect("Autoference Essential startup failed")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(service) = app.try_state::<Arc<ResearchService>>() { service.shut_down(); }
            }
        });
}


#[cfg(test)]
mod research_command_tests {
    use super::*;

    #[test]
    fn a_path_is_shown_as_a_person_can_paste_it() {
        for (path, shown) in [(r"\\?\C:\App\LICENCE.txt", r"C:\App\LICENCE.txt"),
            (r"\\?\UNC\host\App\LICENCE.txt", r"\\?\UNC\host\App\LICENCE.txt"), ("/usr/lib/App/LICENCE.txt", "/usr/lib/App/LICENCE.txt")] {
            assert_eq!(super::plain_path(std::path::Path::new(path)), shown);
        }
    }

    #[test]
    fn an_incomplete_deletion_is_refused_and_never_widened() {
        assert_eq!(research_deletion("attempt", Some(2), Some(3)), Some(Deletion::Attempt { session: 2, number: 3 }));
        assert_eq!(research_deletion("session", Some(2), None), Some(Deletion::Session(2)));
        assert_eq!(research_deletion("everything", None, None), Some(Deletion::Everything));
        for (what, session, number) in [("attempt", Some(2), None), ("attempt", None, Some(3)),
            ("session", None, None), ("session", Some(2), Some(3)), ("everything", Some(2), None),
            ("everything", None, Some(3)), ("", None, None), ("all", None, None)] {
            assert_eq!(research_deletion(what, session, number), None, "{what} {session:?} {number:?}");
        }
    }
}

#[cfg(test)]
mod local_shortlist_tests {
    use super::*;
    use autoference_core::requirements::Requirements;
    use autoference_storage::preferences::Load;

    fn needs() -> Load {
        Load::Loaded(Requirements::parse(["coding","nl","balanced","text","15","high"]).unwrap())
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn a_model_with_a_short_context_can_still_be_measured() {
        for (declared, minimum) in [(None, 4096), (Some(4095), 4096), (Some(4096), 4096), (Some(8191), 4096), (Some(8192), 8192), (Some(131_072), 8192)] {
            assert_eq!(super::minimum_context(declared), minimum, "{declared:?}");
        }
    }

    #[test]
    fn data_of_a_newer_version_is_noticed() {
        let folder = std::env::temp_dir().canonicalize().unwrap().join(format!("autoference-newer-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let noticed = || super::has_newer_data([folder.join("absent"), folder.clone()].into_iter());
        let database = folder.join("preferences-v1.sqlite3");
        let needs = Requirements::parse(["general", "en", "balanced", "text", "15", "balanced"]).unwrap();
        autoference_storage::preferences::save(&database, &needs).unwrap();
        assert!(!noticed());
        // The last byte of the version number in the file.
        let mut bytes = std::fs::read(&database).unwrap();
        bytes[63] = 2;
        std::fs::write(&database, bytes).unwrap();
        assert!(noticed());
        std::fs::rename(&database, folder.join("preferences.other")).unwrap();
        assert!(!noticed());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn local_shortlist_refuses_missing_preferences_or_metadata() {
        assert_eq!(local_shortlist(&[], Load::Missing), ("preferences_missing", Value::Null));
        assert_eq!(local_shortlist(&[], Load::Unavailable), ("preferences_unavailable", Value::Null));
        assert_eq!(local_shortlist(&[], needs()), ("metadata_unavailable", Value::Null));
    }

    #[test]
    fn local_shortlist_uses_native_unverified_hypotheses_without_storage_or_context_inference() {
        let report = autoference_models::parse_lm_studio(&json!({"models":[
            {"key":"fixture-text","type":"llm","format":"gguf","size_bytes":1024,"max_context_length":4096},
            {"key":"fixture-embedding","type":"embedding"}
        ]})).unwrap();
        let (state, result) = local_shortlist(&[report], needs());
        assert_eq!(state, "available");
        assert!(result["selected"].is_null());
        for key in ["qualified_recommendation","catalogue_exhaustive","download_authorized","execution_authorized"] {
            assert_eq!(result[key], false);
        }
        let entries = result["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        let text = entries.iter().find(|row| row["name"] == "fixture-text").unwrap();
        assert_eq!(text["source"], "lm_studio");
        assert_eq!(text["hypothesis"], "plausible");
        assert_eq!(text["language_fit"], "unknown");
        assert_eq!(text["storage_fit"], "unknown");
        assert_eq!(text["context_fit"], "unknown");
        assert!(text["selected_artifact_bytes_expected"].is_null());
        for entry in entries {
            assert_eq!(entry["compatibility"], "not_verified");
            assert_eq!(entry["license_verified"], false);
            assert_eq!(entry["download_authorized"], false);
            assert_eq!(entry["execution_authorized"], false);
        }
        let embed=entries.iter().find(|row| row["name"] == "fixture-embedding").unwrap();
        assert_eq!(embed["hypothesis"], "reported_incompatible");
    }

    #[test]
    fn local_shortlist_duplicate_identity_abstains() {
        let report=autoference_models::parse_lm_studio(&json!({"models":[{"key":"fixture","type":"llm"}]})).unwrap();
        assert_eq!(local_shortlist(&[report.clone(),report], needs()), ("unavailable",Value::Null));
    }
}

// Internal U02.2 presentation projection, not a registered command.
pub mod model_transfer_presentation;
pub mod transfer_failure_presentation;
