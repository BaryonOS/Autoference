//! The application side of one CPU reference measurement
//! (`autoference_storage::reference_run`). The WebView supplies no path and
//! receives none. The model is the single file last inspected in the native
//! picker. The runtime is the imported copy the user last trusted.
use autoference_core::runtime::import::ImportedRuntime;
use autoference_storage::chosen_settings::ChosenSettings;
use autoference_storage::last_choice::{self, LastChoice};
use autoference_storage::reference_compare;
use autoference_storage::reference_run::{run_supervised, Handover, ReferenceInputs};
use autoference_core::{hardware::graphics_card::GraphicsCard, supervision::LAUNCHER_CEILING, thread_settings::Threads};
use autoference_storage::reference_limit::TimeLimit;
use autoference_storage::research_service::ResearchService;
use serde_json::{json, Value};
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::Manager;

// Both are restored after a restart by `remembered`. The digest of the model is missing after a restart without a result.
#[derive(Default)]
struct HeldModel(Mutex<Option<(File, Option<String>)>>);
#[derive(Default)]
pub(crate) struct HeldRuntime(Mutex<Option<ImportedRuntime>>);
/// The copy imported for the pending trust offer; promoted only on a grant.
#[derive(Default)]
pub(crate) struct PendingCopy(pub(crate) Mutex<Option<ImportedRuntime>>);

#[derive(Default)]
pub(crate) struct ReferenceRun {
    /// Serializes start, cancel and end, so a cancel is never lost or left for the next run.
    gate: Mutex<()>,
    running: AtomicBool,
    cancel: AtomicBool,
    /// Completed units in the high half, planned units in the low half.
    progress: AtomicU64,
}

/// The last finished comparison. Only a setting it found better can be chosen,
/// so the WebView names a place in it and never a number of threads.
#[derive(Default)]
struct Compared(Mutex<Option<Value>>);
/// The identity under which the held copy was trusted, so trust can be revoked after a restart.
#[derive(Default)]
struct HeldIdentity(Mutex<Option<String>>);

/// A new model check releases the earlier model and its result, so a run can
/// never measure another model than the one last checked.
pub(crate) fn release_model(app: &tauri::AppHandle) -> Result<(), &'static str> {
    let run = app.state::<ReferenceRun>();
    let _gate = run.gate.lock().map_err(|_| "unavailable")?;
    if run.running.load(Ordering::Acquire) { return Err("reference_busy"); }
    if let Ok(mut model) = app.state::<HeldModel>().0.lock() { *model = None; }
    if let Ok(mut compared) = app.state::<Compared>().0.lock() { *compared = None; }
    remember(app);
    Ok(())
}

/// The model just checked, with what was saved for it earlier.
pub(crate) fn hold_model(app: &tauri::AppHandle, model: File, digest: String) {
    if let Ok(mut slot) = app.state::<HeldModel>().0.lock() { *slot = Some((model, Some(digest))); }
    recall(app);
}

/// The held result belongs to the model or copy before; replace it by the
/// setting saved for what is held now, if there is one.
fn recall(app: &tauri::AppHandle) {
    let held = app.state::<Compared>();
    let Ok(mut compared) = held.0.lock() else { return };
    let digest = app.state::<HeldModel>().0.lock().ok().and_then(|held| held.as_ref()?.1.clone());
    let runtime = app.state::<HeldIdentity>().0.lock().ok().and_then(|held| held.clone());
    *compared = digest.zip(runtime).and_then(|(model, runtime)| store(app).ok()?.recalled(&model, &runtime).ok()?);
}

pub(crate) fn manage(app: &tauri::AppHandle) {
    app.manage(PendingCopy::default());
    app.manage(HeldModel::default());
    app.manage(HeldRuntime::default());
    app.manage(ReferenceRun::default());
    app.manage(Compared::default());
    app.manage(HeldIdentity::default());
}

/// Called by `confirm_runtime_trust` whatever the answer: the pending copy is
/// held for runs only when the grant succeeded. The pending lock is held until
/// the copy is promoted, in `forget`'s order (pending, then held), so a folder
/// switch cannot clear both in between and leave the old folder's copy held.
pub(crate) fn settle_copy(app: &tauri::AppHandle, granted: Option<&str>) {
    if let Ok(mut pending) = app.state::<PendingCopy>().0.lock() {
        let copy = pending.take();
        if let (true, Some(copy), Ok(mut held)) = (granted.is_some(), copy, app.state::<HeldRuntime>().0.lock()) {
            *held = Some(copy);
            if let Ok(mut identity) = app.state::<HeldIdentity>().0.lock() { *identity = granted.map(str::to_owned); }
        }
    }
    if granted.is_some() {
        recall(app);
        remember(app);
    }
}

/// A copy that is no longer trusted is no longer chosen either.
pub(crate) fn revoked(app: &tauri::AppHandle, identity: &str) {
    if app.state::<HeldIdentity>().0.lock().is_ok_and(|held| held.as_deref() == Some(identity)) {
        forget(app);
        remember(app);
    }
}

/// Keep the held choice for the next start. A failure only means asking again.
/// Under the lock of the folder switch, as in `remembered`, so a save cannot bring back
/// what was just forgotten and nothing comes from the folder used before.
pub(crate) fn remember(app: &tauri::AppHandle) {
    let Ok(_switch) = super::RUNTIME_FOLDER_SWITCH.lock() else { return };
    let Ok((folder, _)) = super::runtime_folder(app) else { return };
    let _ = last_choice::save(&folder, &held(app));
}

fn held(app: &tauri::AppHandle) -> LastChoice {
    LastChoice {
        model: app.state::<HeldModel>().0.lock().ok().and_then(|held| held.as_ref()?.0.try_clone().ok()),
        runtime: app.state::<HeldRuntime>().0.lock().ok().and_then(|held| duplicate(held.as_ref()?)),
        identity: app.state::<HeldIdentity>().0.lock().ok().and_then(|held| held.clone()),
        comparison: compared(app).ok(),
    }
}

/// Fill what is empty from the last start, or with `forget` clear it all.
/// The WebView receives file names only, never a path.
pub fn remembered(app: &tauri::AppHandle, forget: bool) -> Result<Value, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    let folder = super::runtime_folder(app).map(|(folder, _)| folder);
    let found = match (&folder, forget) {
        (Ok(folder), true) => {
            last_choice::clear(folder).map_err(|_| "unavailable")?;
            super::forget_held_runtime(app); // Also an offer that waits for an answer.
            LastChoice::default()
        }
        (Ok(folder), false) => last_choice::load(folder),
        // Nothing can be removed there, so nothing may seem forgotten.
        (Err(code), true) => return Err(*code),
        (Err(_), false) => LastChoice::default(),
    };
    fn fill<T>(slot: &Mutex<Option<T>>, found: Option<T>, forget: bool) -> bool {
        slot.lock().is_ok_and(|mut slot| {
            let empty = forget || slot.is_none();
            if empty { *slot = found; }
            empty
        })
    }
    let digest = found.comparison.as_ref().and_then(|result| result["model_sha256"].as_str().map(str::to_owned));
    let model = fill(&app.state::<HeldModel>().0, found.model.map(|model| (model, digest)), forget);
    let runtime = fill(&app.state::<HeldRuntime>().0, found.runtime, forget);
    if runtime { fill(&app.state::<HeldIdentity>().0, found.identity, true); }
    // A result belongs to its own model and copy, never to one held already.
    if model && runtime { fill(&app.state::<Compared>().0, found.comparison, forget); }
    // Another folder brought its own copy beside the model held already.
    else if runtime { recall(app); }
    let now = held(app);
    let names: Vec<_> = now.model.iter().chain(now.runtime.as_ref().map(|copy| &copy.executable))
        .filter_map(last_choice::name).collect();
    Ok(json!({"schema":"essential-remembered-choice-v1", "names":names, "trusted":now.identity, "settings":settings(app).ok()}))
}

/// A folder switch releases both the pending and the held copy: each belongs
/// to the previous folder's trust store.
pub(crate) fn forget(app: &tauri::AppHandle) {
    if let Ok(mut copy) = app.state::<PendingCopy>().0.lock() { *copy = None; }
    if let Ok(mut held) = app.state::<HeldRuntime>().0.lock() { *held = None; }
    if let Ok(mut identity) = app.state::<HeldIdentity>().0.lock() { *identity = None; }
    if let Ok(mut compared) = app.state::<Compared>().0.lock() { *compared = None; }
}

fn duplicate(runtime: &ImportedRuntime) -> Option<ImportedRuntime> {
    Some(ImportedRuntime { directory: runtime.directory.try_clone().ok()?, executable: runtime.executable.try_clone().ok()? })
}

/// One measurement of the standard setting, or with `compare` a comparison of
/// every setting within the same single limit.
pub async fn run(app: tauri::AppHandle, limit: String, minutes: Option<u32>, context: u32, compare: bool) -> Result<Value, &'static str> {
    let model = app.state::<HeldModel>().0.lock().ok().and_then(|held| held.as_ref()?.0.try_clone().ok());
    let model = model.ok_or("reference_model_not_selected")?;
    let runtime = app.state::<HeldRuntime>().0.lock().ok().and_then(|held| duplicate(held.as_ref()?));
    let runtime = runtime.ok_or("reference_runtime_not_selected")?;
    let inputs = ReferenceInputs::for_limit(TimeLimit::parse(&limit, minutes).ok_or("reference_limit_invalid")?, context)?;
    // The runtime folder, holding the trust store and run journal; the supervisor checks it again.
    let folder = super::runtime_root(&app)?;
    let program = std::env::current_exe().map_err(|_| "unavailable")?;
    // A research session would disturb the measurement, and the other way round.
    let research = app.try_state::<Arc<ResearchService>>().map(|service| service.measure()).transpose()
        .map_err(|refusal| if refusal == "session_unavailable" { "unavailable" } else { "reference_busy" })?;
    {
        let run = app.state::<ReferenceRun>();
        let _gate = run.gate.lock().map_err(|_| "unavailable")?;
        if run.running.load(Ordering::Acquire) {
            return Err("reference_busy");
        }
        run.cancel.store(false, Ordering::Release);
        run.progress.store(0, Ordering::Release);
        run.running.store(true, Ordering::Release);
    }
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _research = research;
        let run = worker.state::<ReferenceRun>();
        let state = File::open(&folder).map_err(|_| "unavailable")?;
        let handover = || Handover { model: &model, runtime: &runtime, state: &state };
        let show = |done: u32, planned: u32| run.progress.store(u64::from(done) << 32 | u64::from(planned), Ordering::Release);
        if !compare {
            let end = std::time::Instant::now() + inputs.deadline.min(LAUNCHER_CEILING);
            return run_supervised(&program, handover(), &inputs, &run.cancel, show).map_err(|reason| match reference_compare::named(reason, end) {
                "reference_deadline" if inputs.deadline > LAUNCHER_CEILING => "reference_run_too_long",
                named => named,
            });
        }
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let result = reference_compare::compare(inputs.deadline, GraphicsCard::find().is_some(),
            |setting, card, deadline| {
                let start = std::time::Instant::now();
                let busy = reference_compare::others_busy();
                let deadline = deadline.saturating_sub(start.elapsed());
                if deadline.is_zero() { return Err("reference_deadline"); }
                let mut value = run_supervised(&program, handover(), &ReferenceInputs { deadline, setting, context, card }, &run.cancel, |_, _| ())?;
                value["busy"] = json!(busy);
                Ok(value)
            },
            |done, planned| show(count(done), count(planned)))?;
        *worker.state::<Compared>().0.lock().map_err(|_| "unavailable")? = Some(result.clone());
        drop(run);
        remember(&worker);
        // The comparison is done and held, so it is shown even when the saved setting cannot be read.
        settings(&worker).or_else(|_| Ok(json!({"schema":"essential-chosen-settings-v1", "comparison":result,
            "chosen":null, "chosen_card":false, "flags":null, "unreadable":true})))
    })
    .await
    .unwrap_or(Err("unavailable"));
    let run = app.state::<ReferenceRun>();
    let _gate = run.gate.lock();
    run.running.store(false, Ordering::Release);
    result
}

fn store(app: &tauri::AppHandle) -> Result<ChosenSettings, &'static str> {
    let folder = app.path().app_config_dir().map_err(|_| "settings_unreadable")?;
    std::fs::create_dir_all(&folder).map_err(|_| "settings_unreadable")?;
    ChosenSettings::open(&folder.join("chosen-settings-v1.sqlite3")).map_err(|_| "settings_unreadable")
}

fn compared(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    app.state::<Compared>().0.lock().ok().and_then(|held| held.clone()).ok_or("settings_not_compared")
}

fn identity(comparison: &Value) -> Result<(&str, &str, u32), &'static str> {
    Ok((comparison["model_sha256"].as_str().ok_or("settings_unreadable")?,
        comparison["runtime_identity"].as_str().ok_or("settings_unreadable")?,
        comparison["context"].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("settings_unreadable")?))
}

/// The comparison, and the setting now in use for its model and AI software.
/// `flags` are the arguments for the same setting in llama.cpp's own server.
fn settings(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    let comparison = compared(app)?;
    let (model, runtime, context) = identity(&comparison)?;
    let chosen = store(app)?.current(model, runtime, context).map_err(|_| "settings_unreadable")?;
    // All that was measured with, so the options do the same in llama.cpp itself.
    let flags = chosen.map(|t| format!("--ctx-size {context} --threads {} --threads-batch {} --batch-size 256 --ubatch-size 64 \
        --cache-type-k q8_0 --cache-type-v q8_0 --flash-attn on {}", t.generation, t.prompt,
        if t.card { "--device Vulkan0 --gpu-layers 9999" } else { "--device none --no-kv-offload" }));
    Ok(json!({"schema":"essential-chosen-settings-v1", "comparison":comparison,
        "chosen":chosen.map(|t| [t.generation, t.prompt]), "chosen_card":chosen.is_some_and(|t| t.card), "flags":flags, "unreadable":false}))
}

pub fn use_better(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    let comparison = compared(app)?;
    let (model, runtime, context) = identity(&comparison)?;
    let place = comparison["better"]["setting"].as_u64().and_then(|n| usize::try_from(n).ok()).ok_or("settings_none_better")?;
    let count = |i: usize| comparison["settings"][place]["threads"][i].as_u64().and_then(|n| u32::try_from(n).ok());
    let threads = Threads { generation: count(0).ok_or("settings_unreadable")?, prompt: count(1).ok_or("settings_unreadable")?,
        card: comparison["settings"][place]["card"] == true };
    store(app)?.choose(model, runtime, context, threads).map_err(|_| "settings_not_saved")?;
    settings(app)
}

pub fn undo(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    let comparison = compared(app)?;
    let (model, runtime, context) = identity(&comparison)?;
    let mut store = store(app)?;
    let left = store.undo(model, runtime, context).map_err(|_| "settings_unreadable")?;
    // The next one saved may be for another context.
    if let (None, true, Ok(Some(next))) = (left, comparison["recalled"] == true, store.recalled(model, runtime)) {
        *app.state::<Compared>().0.lock().map_err(|_| "settings_unreadable")? = Some(next);
        remember(app);
    }
    drop(store);
    settings(app)
}

pub fn progress(app: &tauri::AppHandle) -> Value {
    let run = app.state::<ReferenceRun>();
    let packed = run.progress.load(Ordering::Acquire);
    json!({"schema":"essential-reference-progress-v1", "running":run.running.load(Ordering::Acquire),
        "completed":packed >> 32, "planned":packed & 0xffff_ffff})
}

/// The supervisor sees its stdin close and tears the run down itself.
pub fn cancel(app: &tauri::AppHandle) -> Value {
    let run = app.state::<ReferenceRun>();
    let _gate = run.gate.lock();
    let running = run.running.load(Ordering::Acquire);
    if running {
        run.cancel.store(true, Ordering::Release);
    }
    json!({"schema":"essential-reference-progress-v1", "running":running, "cancel_requested":running})
}
