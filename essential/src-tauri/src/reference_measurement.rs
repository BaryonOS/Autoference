//! The application side of one CPU reference measurement
//! (`autoference_storage::reference_run`). The WebView supplies no path and
//! receives none. The model is the single file last inspected in the native
//! picker. The runtime is the imported copy the user last trusted.
use autoference_core::runtime::import::ImportedRuntime;
use autoference_storage::chosen_settings::{ChosenSettings, Displayed};
use autoference_storage::last_choice::{self, LastChoice};
use autoference_storage::reference_compare;
use autoference_storage::reference_run::{Handover, ReferenceInputs, ReferenceSelection};
#[cfg(target_os = "linux")]
use autoference_core::hardware::graphics_card::GraphicsCard;
use autoference_core::supervision::LAUNCHER_CEILING;
use autoference_storage::reference_limit::TimeLimit;
use autoference_storage::research_service::ResearchService;
#[cfg(windows)]
use autoference_storage::run_limits;
use serde_json::{json, Value};
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::Manager;

#[cfg(target_os = "linux")]
mod cold;

// Older choices without an inspected digest must be checked again.
#[derive(Default)]
struct HeldModel(Mutex<Option<(Arc<File>, Option<String>)>>);

impl HeldModel {
    fn for_run(&self) -> Result<(Arc<File>, String), &'static str> {
        self.0.lock().map_err(|_| "unavailable")?.as_ref()
            .and_then(|(file, digest)| Some((Arc::clone(file), digest.clone()?)))
            .ok_or("reference_model_not_selected")
    }
}
#[derive(Default)]
pub(crate) struct HeldRuntime(Mutex<Option<Arc<ImportedRuntime>>>);

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    // The WebView's transient ID keeps a delayed cancel from stopping a later run.
    Measuring([u32; 2]),
    Publishing([u32; 2]),
}

#[derive(Default)]
pub(crate) struct ReferenceRun {
    // Keep progress queries responsive while the picker finishes a deletion.
    start_or_cleanup: Mutex<()>,
    /// When both locks are needed, take the runtime folder switch first.
    phase: Mutex<Phase>,
    wake: Condvar,
    cancel: AtomicBool,
    /// Completed units in the high half, planned units in the low half.
    progress: AtomicU64,
    /// Other programs hold up the next run of a comparison.
    waiting: AtomicBool,
}

/// The last finished comparison. Only a setting it found better can be chosen,
/// so the WebView names a place in it and never a number of threads.
#[derive(Default)]
struct Compared(Mutex<Option<Comparison>>);

// Only the raw comparison is persisted. Each change needs the actual native view
// returned to this window, including the setting observed at that time.
enum Comparison {
    Pending(Value),
    Shown(Displayed, u32),
}

impl Comparison {
    fn result(&self) -> &Value {
        match self {
            Self::Pending(result) => result,
            Self::Shown(displayed, _) => displayed.resume_comparison(),
        }
    }
}
/// What the last single measurement showed. `held` leaves it out for another model or copy.
#[derive(Default)]
struct Speeds(Mutex<Option<Value>>);

fn speeds(result: &Value) -> Value {
    let spread = |key: &str| &result["measurement"]["results"]["cold"]["metrics"][key]["spread"];
    json!({"model_sha256":result["model_sha256"], "runtime_identity":result["runtime_identity"], "context":result["context"],
        "isolation_weaker":result["isolation_weaker"], "generation":spread("gen"), "prefill":spread("prefill")})
}

#[test]
fn kept_speeds_name_the_model_copy_and_context_they_belong_to() {
    let result = json!({"model_sha256":"m", "runtime_identity":"r", "context":4096, "isolation_weaker":true, "measurement":
        {"results":{"cold":{"metrics":{"gen":{"spread":[10.0,12.0]}, "prefill":{"spread":[100.0,110.0]}}}}}});
    let kept = speeds(&result);
    assert_eq!(kept, json!({"model_sha256":"m", "runtime_identity":"r", "context":4096, "isolation_weaker":true,
        "generation":[10.0,12.0], "prefill":[100.0,110.0]}));
    assert!(last_choice::speeds_of(&kept, "m", "r").is_some());
    assert!(last_choice::speeds_of(&kept, "other", "r").is_none());
}

/// The identity under which the held copy was trusted, so trust can be revoked after a restart.
#[derive(Default)]
struct HeldIdentity(Mutex<Option<(super::FolderId, String)>>);

impl HeldIdentity {
    fn identity(&self) -> Option<String> {
        self.0.lock().ok()?.as_ref().map(|(_, id)| id.clone())
    }

    fn matches(&self, folder: &super::FolderId, identity: &str) -> bool {
        self.0.lock().is_ok_and(|held| held.as_ref().is_some_and(|(from, id)| from == folder && id == identity))
    }
}

#[cfg(target_os = "linux")]
#[test]
fn revocation_matches_the_held_store_even_if_the_path_is_unavailable() {
    let choice = HeldIdentity(Mutex::new(Some(((1, 2), "runtime".into()))));
    assert!(!choice.matches(&(1, 3), "runtime"));
    assert!(!choice.matches(&(1, 2), "other"));
    assert!(choice.matches(&(1, 2), "runtime"));
}

// The folder switch serializes these operations. The worker holds the only
// strong reference, so cancellation cannot leave a publishable ticket.
#[derive(Default)]
struct PendingInspection(Mutex<std::sync::Weak<()>>);

impl PendingInspection {
    fn begin(&self) -> Result<Arc<()>, &'static str> {
        let ticket = Arc::new(());
        *self.0.lock().map_err(|_| "unavailable")? = Arc::downgrade(&ticket);
        Ok(ticket)
    }

    fn finish(&self, ticket: Arc<()>) -> Result<(), &'static str> {
        let mut current = self.0.lock().map_err(|_| "unavailable")?;
        if !current.ptr_eq(&Arc::downgrade(&ticket)) { return Err("cancelled"); }
        *current = Default::default();
        Ok(())
    }

    fn clear(&self) {
        if let Ok(mut current) = self.0.lock() { *current = Default::default(); }
    }
}

#[test]
fn forgetting_or_replacing_an_inspection_prevents_late_publication() {
    let pending = PendingInspection::default();
    let first = pending.begin().unwrap();
    pending.clear();
    assert_eq!(pending.finish(first), Err("cancelled"));
    let old = pending.begin().unwrap();
    let current = pending.begin().unwrap();
    assert_eq!(pending.finish(old), Err("cancelled"));
    assert_eq!(pending.finish(current), Ok(()));
}

impl ReferenceRun {
    /// Refuse competing starts immediately. Keep the guard until the run
    /// enters Measuring or cleanup finishes.
    pub(crate) fn reserve_idle(&self) -> Result<std::sync::MutexGuard<'_, ()>, &'static str> {
        let guard = self.start_or_cleanup.try_lock().map_err(|_| "reference_busy")?;
        if *self.phase.lock().map_err(|_| "unavailable")? != Phase::Idle { return Err("reference_busy"); }
        Ok(guard)
    }
}

#[test]
fn cleanup_and_start_are_exclusive_without_blocking_progress() {
    let run = ReferenceRun::default();
    let cleanup = run.reserve_idle().unwrap();
    assert_eq!(run.reserve_idle().unwrap_err(), "reference_busy");
    assert_eq!(run.progress(None)["running"], false);
    drop(cleanup);
    let start = run.reserve_idle().unwrap();
    *run.phase.lock().unwrap() = Phase::Measuring([1, 2]);
    drop(start);
    assert_eq!(run.reserve_idle().unwrap_err(), "reference_busy");
    *run.phase.lock().unwrap() = Phase::Idle;
    assert!(run.reserve_idle().is_ok());
}

/// A new model check releases the earlier model and its result, so a run can
/// never measure another model than the one last checked.
pub(crate) fn release_model(app: &tauri::AppHandle) -> Result<Arc<()>, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    let run = app.state::<ReferenceRun>();
    if *run.phase.lock().map_err(|_| "unavailable")? != Phase::Idle { return Err("reference_busy"); }
    if let Ok(mut model) = app.state::<HeldModel>().0.lock() { *model = None; }
    if let Ok(mut compared) = app.state::<Compared>().0.lock() { *compared = None; }
    remember_locked(app);
    app.state::<PendingInspection>().begin()
}

/// Commit the checked choice and save it under the same folder lock.
pub(crate) fn hold_model(app: &tauri::AppHandle, ticket: Arc<()>, model: File, digest: String)
    -> Result<(), &'static str>
{
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    app.state::<PendingInspection>().finish(ticket)?;
    *app.state::<HeldModel>().0.lock().map_err(|_| "unavailable")? = Some((Arc::new(model), Some(digest)));
    recall(app);
    remember_locked(app);
    Ok(())
}

/// The held result belongs to the model or copy before; replace it by the
/// setting saved for what is held now, if there is one.
fn recall(app: &tauri::AppHandle) {
    let held = app.state::<Compared>();
    let Ok(mut compared) = held.0.lock() else { return };
    let digest = app.state::<HeldModel>().0.lock().ok().and_then(|held| held.as_ref()?.1.clone());
    let runtime = app.state::<HeldIdentity>().identity();
    *compared = digest.zip(runtime).and_then(|(model, runtime)| store(app).ok()?.recalled(&model, &runtime).ok()?).map(Comparison::Pending);
}

pub(crate) fn manage(app: &tauri::AppHandle) {
    app.manage(super::PendingTrust::default());
    app.manage(HeldModel::default());
    app.manage(PendingInspection::default());
    app.manage(HeldRuntime::default());
    app.manage(ReferenceRun::default());
    app.manage(Compared::default());
    app.manage(Speeds::default());
    app.manage(HeldIdentity::default());
}

/// The caller holds RUNTIME_FOLDER_SWITCH from the grant through promotion.
pub(crate) fn settle_copy(app: &tauri::AppHandle, copy: ImportedRuntime, folder: super::FolderId, granted: &str) -> Result<(), &'static str> {
    {
        let runtime = app.state::<HeldRuntime>();
        let identity = app.state::<HeldIdentity>();
        let mut held = runtime.0.lock().map_err(|_| "unavailable")?;
        let mut trusted = identity.0.lock().map_err(|_| "unavailable")?;
        *held = Some(Arc::new(copy));
        *trusted = Some((folder, granted.to_owned()));
    }
    recall(app);
    remember_locked(app);
    Ok(())
}

/// A copy that is no longer trusted is no longer chosen either.
pub(crate) fn revoked(app: &tauri::AppHandle, folder: &super::FolderId, identity: &str) {
    if app.state::<HeldIdentity>().matches(folder, identity) {
        forget(app);
        remember_locked(app);
    }
}

/// Save only under RUNTIME_FOLDER_SWITCH. A failed save means asking again.
fn remember_locked(app: &tauri::AppHandle) {
    let Ok((folder, _)) = super::runtime_folder(app) else { return };
    let _ = last_choice::save(&folder, &held(app));
}

fn held(app: &tauri::AppHandle) -> LastChoice {
    let model = app.state::<HeldModel>().0.lock().ok().and_then(|held| held.as_ref().and_then(|(file, digest)| Some((file.try_clone().ok()?, digest.clone()))));
    let (model, digest) = model.map_or((None, None), |(file, digest)| (Some(file), digest));
    let identity = app.state::<HeldIdentity>().identity();
    let measured = app.state::<Speeds>().0.lock().ok().and_then(|held| held.clone());
    LastChoice {
        speeds: measured.and_then(|value| last_choice::speeds_of(&value, digest.as_deref()?, identity.as_deref()?)),
        model,
        digest,
        runtime: app.state::<HeldRuntime>().0.lock().ok().and_then(|held| duplicate(held.as_ref()?)),
        identity,
        comparison: compared(app).ok(),
    }
}

// Only a measurement is authoritative here. Saved-only context can lag a committed undo.
fn restore_settings(found: &mut LastChoice, open: impl FnOnce() -> Result<ChosenSettings, &'static str>)
    -> Result<(), &'static str>
{
    if found.comparison.as_ref().is_some_and(|value| value["recalled"] != true) { return Ok(()); }
    // last_choice::load retains these identities only for reopened files.
    if let Some((model, runtime)) = found.digest.as_deref().zip(found.identity.as_deref()) {
        found.comparison = open()?.recalled(model, runtime).map_err(|_| "settings_unreadable")?;
    }
    Ok(())
}

#[test]
fn restart_recovers_only_a_matching_saved_choice_without_promoting_it() {
    let [model, runtime, other] = ["a","b","c"].map(|s| s.repeat(64));
    let path = std::env::temp_dir().join(format!("restart-settings-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let open = || Ok(ChosenSettings::open(&path.join("chosen.sqlite3")).unwrap());
    open().unwrap().choose(&model, &runtime, 8192,
        autoference_core::thread_settings::Threads { generation: 4, prompt: 4, card: false }).unwrap();
    let mut found = LastChoice { digest: Some(model), ..LastChoice::default() };
    restore_settings(&mut found, || panic!("no runtime was reopened")).unwrap();
    found.identity = Some(other);
    restore_settings(&mut found, open).unwrap();
    assert!(found.comparison.is_none());
    found.identity = Some(runtime);
    assert_eq!(restore_settings(&mut found, || Err("settings_unreadable")), Err("settings_unreadable"));
    assert!(found.comparison.is_none());
    restore_settings(&mut found, open).unwrap();
    let restored = found.comparison.as_ref().unwrap();
    assert_eq!(restored["recalled"], true);
    assert!(restored["better"].is_null());
    assert_eq!(restored["context"], 8192);
    assert_eq!(open().unwrap().view(restored).unwrap()["chosen"], json!([4,4]));
    open().unwrap().go_back(restored).unwrap();
    restore_settings(&mut found, open).unwrap();
    assert!(found.comparison.is_none());
    let measured = json!({"context":4096,"better":null});
    found.comparison = Some(measured.clone());
    restore_settings(&mut found, || panic!("a measurement takes priority")).unwrap();
    assert_eq!(found.comparison, Some(measured));
    std::fs::remove_dir_all(path).unwrap();
}

/// Fill what is empty from the last start, or with `forget` clear it all.
/// The WebView receives file names only, never a path.
pub fn remembered(app: &tauri::AppHandle, forget: bool) -> Result<Value, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    let folder = super::runtime_folder(app).map(|(folder, _)| folder);
    let (mut found, incomplete) = match (&folder, forget) {
        (Ok(folder), true) => {
            last_choice::clear(folder).map_err(|_| "unavailable")?;
            super::forget_held_runtime(app); // Also an offer that waits for an answer.
            (LastChoice::default(), false)
        }
        (Ok(folder), false) => last_choice::load_with_status(folder),
        // Nothing can be removed there, so nothing may seem forgotten.
        (Err(code), true) => return Err(*code),
        (Err(_), false) => (LastChoice::default(), false),
    };
    // Resolve before filling either slot so a failed read can be retried on refresh.
    if !forget && app.state::<HeldModel>().0.lock().map_err(|_| "unavailable")?.is_none()
        && app.state::<HeldRuntime>().0.lock().map_err(|_| "unavailable")?.is_none()
    {
        restore_settings(&mut found, || store(app))?;
    }
    fn fill<T>(slot: &Mutex<Option<T>>, found: Option<T>, forget: bool) -> bool {
        slot.lock().is_ok_and(|mut slot| {
            let empty = forget || slot.is_none();
            if empty { *slot = found; }
            empty
        })
    }
    let trusted = match (found.identity, &folder) {
        (Some(identity), Ok(dir)) => Some((super::folder_id(dir)?, identity)),
        _ => None,
    };
    let model = fill(&app.state::<HeldModel>().0, found.model.zip(found.digest).map(|(model, digest)| (Arc::new(model), Some(digest))), forget);
    let runtime = fill(&app.state::<HeldRuntime>().0, found.runtime.map(Arc::new), forget);
    if runtime {
        fill(&app.state::<HeldIdentity>().0, trusted, true);
        fill(&app.state::<Speeds>().0, found.speeds, forget);
    }
    // A result belongs to its own model and copy, never to one held already.
    if model && runtime { fill(&app.state::<Compared>().0, found.comparison.map(Comparison::Pending), forget); }
    // Another folder brought its own copy beside the model held already.
    else if runtime { recall(app); }
    let now = held(app);
    let names: Vec<_> = now.model.iter().chain(now.runtime.as_ref().map(|copy| &copy.executable))
        .filter_map(last_choice::name).collect();
    Ok(json!({"schema":"essential-remembered-choice-v1", "names":names, "incomplete":incomplete, "trusted":now.identity, "speeds":now.speeds, "settings":settings(app).ok()}))
}

/// Called under RUNTIME_FOLDER_SWITCH by the folder switch or revocation.
/// Release the held choice without consuming a newer picker offer.
pub(crate) fn forget(app: &tauri::AppHandle) {
    app.state::<PendingInspection>().clear();
    if let Ok(mut held) = app.state::<HeldRuntime>().0.lock() { *held = None; }
    if let Ok(mut identity) = app.state::<HeldIdentity>().0.lock() { *identity = None; }
    if let Ok(mut compared) = app.state::<Compared>().0.lock() { *compared = None; }
    if let Ok(mut speeds) = app.state::<Speeds>().0.lock() { *speeds = None; }
}

fn duplicate(runtime: &ImportedRuntime) -> Option<ImportedRuntime> {
    Some(ImportedRuntime { directory: runtime.directory.try_clone().ok()?, executable: runtime.executable.try_clone().ok()? })
}

// A choice can be forgotten and reopened with identical digests during a run.
// Keep the original handles alive and require the very same selection at publication.
fn check_result(model: &Arc<File>, runtime: &Arc<ImportedRuntime>, result: &Value,
    models: &HeldModel, runtimes: &HeldRuntime, identity: &HeldIdentity) -> Result<(), &'static str>
{
    let same_model = models.0.lock().map_err(|_| "unavailable")?.as_ref().is_some_and(|(file, digest)| {
        Arc::ptr_eq(file, model) && digest.as_ref().is_some_and(|digest| result["model_sha256"] == **digest)
    });
    let same_copy = runtimes.0.lock().map_err(|_| "unavailable")?.as_ref().is_some_and(|copy| Arc::ptr_eq(copy, runtime));
    let trusted = identity.0.lock().map_err(|_| "unavailable")?.as_ref().is_some_and(|(_, id)| result["runtime_identity"] == **id);
    if same_model && same_copy && trusted { Ok(()) } else { Err("reference_changed") }
}

#[test]
fn late_result_requires_the_original_selection_and_measured_identities() {
    let open = || File::open(std::env::current_exe().unwrap()).unwrap();
    let model = Arc::new(open());
    let runtime = Arc::new(ImportedRuntime { directory: open(), executable: open() });
    let models = HeldModel(Mutex::new(Some((model.clone(), Some("model".into())))));
    let runtimes = HeldRuntime(Mutex::new(Some(runtime.clone())));
    let identity = HeldIdentity(Mutex::new(Some((Default::default(), "runtime".into()))));
    assert_eq!(HeldModel::default().for_run().unwrap_err(), "reference_model_not_selected");
    assert_eq!(models.for_run().unwrap().1, "model");
    let check = |digest: &str, id: &str| check_result(&model, &runtime,
        &json!({"model_sha256":digest, "runtime_identity":id}), &models, &runtimes, &identity);
    let changed = Err("reference_changed");
    assert_eq!(check("model", "runtime"), Ok(()));
    assert_eq!(check("other", "runtime"), changed);
    assert_eq!(check("model", "other"), changed);
    *identity.0.lock().unwrap() = None;
    assert_eq!(check("model", "runtime"), changed);
    *identity.0.lock().unwrap() = Some((Default::default(), "runtime".into()));
    *models.0.lock().unwrap() = Some((model.clone(), None)); // Restored without a prior digest.
    assert_eq!(models.for_run().unwrap_err(), "reference_model_not_selected");
    assert_eq!(check("model", "runtime"), changed);
    *models.0.lock().unwrap() = Some((Arc::new(open()), Some("model".into())));
    assert_eq!(check("model", "runtime"), changed);
    *models.0.lock().unwrap() = Some((model.clone(), Some("model".into())));
    *runtimes.0.lock().unwrap() = None;
    assert_eq!(check("model", "runtime"), changed);
    *runtimes.0.lock().unwrap() = Some(Arc::new(duplicate(&runtime).unwrap()));
    assert_eq!(check("model", "runtime"), changed);
}

/// One measurement of the standard setting, or with `compare` a comparison of
/// every setting within the same single limit.
pub async fn run(app: tauri::AppHandle, limit: String, minutes: Option<u32>, context: u32, compare: bool, run_id: [u32; 2], cold: bool) -> Result<Value, &'static str> {
    let inputs = ReferenceInputs::for_limit(TimeLimit::parse(&limit, minutes).ok_or("reference_limit_invalid")?, context)?;
    if cold && (compare || !cfg!(target_os = "linux") || context != autoference_core::runtime::REFERENCE_CONTEXT) {
        return Err("unsupported");
    }
    #[cfg(target_os = "linux")]
    let cold_end = Instant::now() + inputs.deadline;
    let program = std::env::current_exe().map_err(|_| "unavailable")?;
    // A research session would disturb the measurement, and the other way round.
    let research = app.try_state::<Arc<ResearchService>>().map(|service| service.measure()).transpose()
        .map_err(|refusal| if refusal == "session_unavailable" { "unavailable" } else { "reference_busy" })?;
    let (model, runtime, folder, selection) = {
        let run = app.state::<ReferenceRun>();
        let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
        let _start = run.reserve_idle()?;
        let (model, model_sha256) = app.state::<HeldModel>().for_run()?;
        let runtime_identity = app.state::<HeldIdentity>().identity().ok_or("reference_runtime_not_selected")?;
        let selection = ReferenceSelection { model_sha256, runtime_identity };
        let runtime = app.state::<HeldRuntime>().0.lock().map_err(|_| "unavailable")?.clone().ok_or("reference_runtime_not_selected")?;
        let folder = super::runtime_root(&app)?;
        // The switch excludes other starts. Keep progress responsive during folder I/O.
        let mut phase = run.phase.lock().map_err(|_| "unavailable")?;
        run.cancel.store(false, Ordering::Release);
        run.progress.store(0, Ordering::Release);
        run.waiting.store(false, Ordering::Release);
        *phase = Phase::Measuring(run_id);
        (model, runtime, folder, selection)
    };
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _research = research;
        let run = worker.state::<ReferenceRun>();
        #[cfg(target_os = "linux")]
        let state = File::open(&folder).map_err(|_| "unavailable")?;
        let finish = |result: Value, end: Instant| {
            let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
            check_result(&model, &runtime, &result, &worker.state::<HeldModel>(),
                &worker.state::<HeldRuntime>(), &worker.state::<HeldIdentity>())?;
            run.begin_publication(run_id, end)?;
            if !compare {
                *worker.state::<Speeds>().0.lock().map_err(|_| "unavailable")? = Some(speeds(&result));
                remember_locked(&worker);
                return Ok(result);
            }
            *worker.state::<Compared>().0.lock().map_err(|_| "unavailable")? = Some(Comparison::Pending(result.clone()));
            remember_locked(&worker);
            // Show the comparison even if the saved setting cannot be read.
            settings(&worker).or_else(|_| Ok(json!({"schema":"essential-chosen-settings-v1", "comparison":result,
                "chosen":null, "chosen_card":false, "flags":null, "unreadable":true})))
        };
        let handover = || Handover { model: &model, runtime: &runtime, #[cfg(target_os = "linux")] state: &state };
        let show = |done: u32, planned: u32| run.progress.store(u64::from(done) << 32 | u64::from(planned), Ordering::Release);
        #[cfg(target_os = "linux")]
        if cold {
            let home = worker.path().home_dir().map_err(|_| "unavailable")?;
            let validate = || {
                let current = json!({"model_sha256":selection.model_sha256,"runtime_identity":selection.runtime_identity});
                check_result(&model, &runtime, &current, &worker.state::<HeldModel>(),
                    &worker.state::<HeldRuntime>(), &worker.state::<HeldIdentity>())
            };
            let result = cold::measure(&selection, handover(), (&home, &folder, &program),
                run_id, &run, cold_end, || {
                    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
                    validate()
                })?;
            let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
            validate()?;
            run.begin_publication(run_id, cold_end)?;
            return Ok(result);
        }
        if !compare {
            let end = Instant::now() + inputs.deadline.min(LAUNCHER_CEILING);
            let result = selection.measure(&program, handover(), &inputs, false, &run.cancel, show);
            return reference_compare::within_limit(result, end).and_then(|value| finish(value, end)).map_err(|reason| match reason {
                "reference_deadline" if inputs.deadline > LAUNCHER_CEILING => "reference_run_too_long",
                other => other,
            });
        }
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        #[cfg(target_os = "linux")]
        let (limit, card) = (inputs.deadline, GraphicsCard::find().is_some());
        // The total time without a temperature reading may end before the chosen time.
        #[cfg(windows)]
        let (limit, card) = (inputs.deadline.min(run_limits::comparison_time(&folder, autoference_windows_fs::readings::uptime())), false);
        let end = Instant::now() + limit;
        reference_compare::compare_interruptible(limit, card,
            |setting, card, deadline| {
                let end = end.min(Instant::now() + deadline);
                let left = || end.saturating_duration_since(Instant::now());
                reference_compare::cooled_interruptible(|| {
                    let start = Instant::now();
                    if run.cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
                    let busy = reference_compare::checked_others_busy_with(|pause| run.wait(pause, end));
                    if run.cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
                    let busy = busy?;
                    let deadline = left();
                    if deadline.is_zero() { return Err("reference_deadline"); }
                    let mut value = selection.measure(&program, handover(), &ReferenceInputs { deadline, setting, context, card }, true, &run.cancel, |_, _| ())?;
                    value["busy"] = json!(busy);
                    let took = start.elapsed();
                    #[cfg(windows)]
                    let took = took + run_limits::rest_after(took);
                    value["took"] = json!(took.as_secs_f64());
                    Ok(value)
                }, |pause| {
                    if left() <= pause { return Ok(false); }
                    run.wait(pause, end)?;
                    Ok(true)
                })
            },
            |done, planned| {
                run.waiting.store(false, Ordering::Release);
                show(count(done), count(planned));
            },
            |pause| {
                run.waiting.store(true, Ordering::Release);
                run.wait(pause, end)
            })
            .and_then(|value| finish(value, end)).map_err(|reason| match reason {
                "reference_too_slow" | "reference_deadline" if limit < inputs.deadline => "reference_total_used",
                reason => reason,
            })
    })
    .await
    .unwrap_or(Err("unavailable"));
    let run = app.state::<ReferenceRun>();
    *run.phase.lock().map_err(|_| "unavailable")? = Phase::Idle;
    result
}

fn store(app: &tauri::AppHandle) -> Result<ChosenSettings, &'static str> {
    let folder = app.path().app_config_dir().map_err(|_| "settings_unreadable")?;
    std::fs::create_dir_all(&folder).map_err(|_| "settings_unreadable")?;
    let store = ChosenSettings::open(&folder.join("chosen-settings-v1.sqlite3")).map_err(|_| "settings_unreadable")?;
    #[cfg(target_os = "linux")]
    if let Ok(held) = app.state::<HeldModel>().0.lock() {
        if let Some((file, Some(digest))) = held.as_ref() {
            return Ok(store.with_model(Arc::clone(file), digest.clone()));
        }
    }
    Ok(store)
}

fn compared(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    app.state::<Compared>().0.lock().ok().and_then(|held| Some(held.as_ref()?.result().clone())).ok_or("settings_not_compared")
}

// Keep the comparison locked through the transaction and view replacement.
// Drop that lock before remember_locked reads the comparison again.
impl Compared {
    // Process-local freshness marker only. Never reuse an earlier view after a refresh.
    fn next_id() -> Result<u32, &'static str> {
        static LAST: AtomicU32 = AtomicU32::new(0);
        LAST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map(|id| id + 1).map_err(|_| "settings_unreadable")
    }

    fn response(displayed: &Displayed, id: u32) -> Value {
        let mut view = displayed.view().clone();
        if let Some(preview) = displayed.undo_preview() { view["undo_preview"] = preview; }
        if let Ok(mut contexts) = displayed.saved_contexts() {
            let comparison = displayed.resume_comparison();
            if comparison["recalled"] != true {
                if let Some(context) = comparison["context"].as_u64().and_then(|n| u32::try_from(n).ok()) {
                    view["measured_context"] = json!(context);
                    if !contexts.contains(&context) { contexts.push(context); }
                }
            }
            contexts.sort_unstable();
            view["available_contexts"] = json!(contexts);
        }
        view["view_id"] = json!(id);
        view
    }

    fn present(&self, open: impl FnOnce() -> Result<ChosenSettings, &'static str>) -> Result<Value, &'static str> {
        let mut held = self.0.lock().map_err(|_| "settings_unreadable")?;
        let current = held.as_ref().ok_or("settings_not_compared")?;
        let mut displayed = open()?.present(current.result(), false)?;
        // Refresh the browsing position without replacing the last measurement.
        if let Comparison::Shown(previous, _) = current {
            let visible = &previous.view()["comparison"]["context"];
            if visible != &current.result()["context"] {
                let context = visible.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("reference_changed")?;
                // Optional navigation must not hide a readable measurement.
                // A concurrent replacement still invalidates the displayed revision.
                match displayed.saved_contexts() {
                    Ok(sizes) if sizes.contains(&context) => displayed.show_context(context)?,
                    Err("reference_changed") => return Err("reference_changed"),
                    _ => {}
                }
            }
        }
        let id = Self::next_id()?;
        let view = Self::response(&displayed, id);
        *held = Some(Comparison::Shown(displayed, id));
        Ok(view)
    }

    fn show_context(&self, view_id: u32, context: u32) -> Result<Value, &'static str> {
        let mut held = self.0.lock().map_err(|_| "settings_unreadable")?;
        let Some(Comparison::Shown(displayed, id)) = held.as_mut() else { return Err("reference_changed"); };
        if *id != view_id { return Err("reference_changed"); }
        let next = Self::next_id()?;
        displayed.show_context(context)?;
        *id = next;
        Ok(Self::response(displayed, next))
    }

    fn check(&self) -> Result<Value, &'static str> {
        let held = self.0.lock().map_err(|_| "settings_unreadable")?;
        let Some(Comparison::Shown(displayed, _)) = held.as_ref() else { return Err("reference_changed"); };
        displayed.checked_view()
    }

    fn change(&self, view_id: u32, undo: bool) -> Result<(bool, Value), &'static str> {
        let mut held = self.0.lock().map_err(|_| "settings_unreadable")?;
        let Some(Comparison::Shown(displayed, id)) = held.as_mut() else { return Err("settings_not_compared"); };
        if *id != view_id { return Err("reference_changed"); }
        let next = Self::next_id()?;
        let outcome = if undo { Some(displayed.undo_with_outcome()?) } else { displayed.save()?; None };
        *id = next;
        let mut response = Self::response(displayed, next);
        // Report only this request. The refreshed view remains valid for copy and a new action.
        if outcome.as_ref().is_some_and(|result| !result.removed) {
            response["undo_skipped"] = json!(true);
        }
        Ok((outcome.is_some_and(|result| result.switched), response))
    }
}

fn settings(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    app.state::<Compared>().present(|| store(app))
}

pub fn show_context(app: &tauri::AppHandle, view_id: u32, context: u32) -> Result<Value, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "settings_unreadable")?;
    app.state::<Compared>().show_context(view_id, context)
}

pub fn check(app: &tauri::AppHandle) -> Result<Value, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "settings_unreadable")?;
    app.state::<Compared>().check()
}

#[test]
fn refreshing_a_browsed_setting_keeps_the_unsaved_comparison_for_resume() {
    use autoference_core::thread_settings::Threads;
    let state = Compared::default();
    let (model, runtime) = ("a".repeat(64), "b".repeat(64));
    let open = || {
        let mut store = ChosenSettings::open(std::path::Path::new("")).unwrap();
        store.choose(&model, &runtime, 4096, Threads { generation: 4, prompt: 8, card: false }).unwrap();
        Ok(store)
    };
    // Only the context and identity matter here. No performance claim or save authority.
    let comparison = json!({"model_sha256":model,"runtime_identity":runtime,
        "context":8192,"settings":[],"better":null});
    *state.0.lock().unwrap() = Some(Comparison::Pending(comparison.clone()));
    let initial = state.present(open).unwrap();
    assert_eq!(initial["available_contexts"], json!([4096,8192]));
    assert_eq!(initial["measured_context"], 8192);
    let id = |view: &Value| view["view_id"].as_u64().unwrap() as u32;
    let saved = state.show_context(id(&initial), 4096).unwrap();
    let refreshed = state.present(open).unwrap();
    assert_ne!(id(&saved), id(&refreshed));
    assert_eq!(refreshed["comparison"]["context"], 4096);
    assert_eq!(refreshed["measured_context"], 8192);
    assert_eq!(state.0.lock().unwrap().as_ref().unwrap().result(), &comparison);
    let back = state.show_context(id(&refreshed), 8192).unwrap();
    assert_eq!(back["comparison"], comparison);
    assert!(back["chosen"].is_null());
    assert_eq!(back["can_save"], false);
    state.show_context(id(&back), 4096).unwrap();
    let fallback = state.present(|| Ok(ChosenSettings::open(std::path::Path::new("")).unwrap())).unwrap();
    assert_eq!(fallback["comparison"], comparison);
    assert_eq!(fallback["available_contexts"], json!([8192]));
}

#[test]
fn late_undo_only_switches_the_original_choice() {
    use autoference_core::thread_settings::Threads;
    let state = Compared::default();
    let path = std::env::temp_dir().join(format!("late-undo-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let open = || ChosenSettings::open(&path.join("chosen.sqlite3")).unwrap();
    let mut writer = open();
    let (model, runtime) = ("a".repeat(64), "b".repeat(64));
    let choice = Threads { generation: 4, prompt: 8, card: false };
    for context in [4096, 8192] { writer.choose(&model, &runtime, context, choice).unwrap(); }
    let previous = writer.recalled(&model, &runtime).unwrap().unwrap();
    assert_eq!(state.change(1, true), Err("settings_not_compared"));
    assert_eq!(state.check(), Err("reference_changed"));
    assert!(state.present(|| panic!("no comparison to display")).is_err());
    *state.0.lock().unwrap() = Some(Comparison::Pending(previous.clone()));
    assert_eq!(state.change(1, true), Err("settings_not_compared"));
    assert_eq!(state.check(), Err("reference_changed"));
    assert_eq!(state.change(1, false), Err("settings_not_compared"));
    let show = || state.present(|| Ok(open())).unwrap()["view_id"].as_u64().unwrap() as u32;
    let first = state.present(|| Ok(open())).unwrap();
    assert_eq!(first["available_contexts"], json!([4096, 8192]));
    let original = first["view_id"].as_u64().unwrap() as u32;
    assert_eq!(state.show_context(original, 32768), Err("reference_changed"));
    let smaller = state.show_context(original, 4096).unwrap();
    assert_eq!(smaller["comparison"]["context"], 4096);
    assert_eq!(state.show_context(original, 8192), Err("reference_changed"));
    assert_eq!(state.change(original, true), Err("reference_changed"));
    let larger = state.show_context(smaller["view_id"].as_u64().unwrap() as u32, 8192).unwrap();
    assert_eq!(larger["comparison"]["context"], 8192);
    assert_eq!(writer.current(&model, &runtime, 8192), Ok(Some(choice)));
    let stale = show();
    let current = show();
    for id in [0, stale] {
        for undo in [false, true] { assert_eq!(state.change(id, undo), Err("reference_changed")); }
    }
    writer.undo(&model, &runtime, 8192).unwrap();
    writer.choose(&model, &runtime, 8192, choice).unwrap();
    let (moved, refreshed) = state.change(current, true).unwrap();
    assert!(!moved);
    assert_eq!(refreshed["undo_skipped"], true);
    let preview = &refreshed["undo_preview"];
    assert_eq!(*preview, json!({"context":4096,"threads":[4,8],"card":false}));
    assert_eq!(writer.current(&model, &runtime, 8192), Ok(Some(choice)));
    assert_eq!(state.change(current, true), Err("reference_changed"));
    let current = refreshed["view_id"].as_u64().unwrap() as u32;
    let (switched, view) = state.change(current, true).unwrap();
    assert!(view.get("undo_skipped").is_none());
    assert_ne!(view["view_id"], current);
    assert_eq!(state.change(current, true), Err("reference_changed"));
    assert!(switched);
    assert_eq!(view["comparison"]["context"], 4096);
    assert_eq!(preview["context"], view["comparison"]["context"]);
    assert_eq!(preview["threads"], view["chosen"]);
    assert_eq!(preview["card"], view["chosen_card"]);
    assert_eq!(view["undo_preview"], "standard");
    assert_eq!(state.0.lock().unwrap().as_ref().unwrap().result(), &view["comparison"]);
    *state.0.lock().unwrap() = Some(Comparison::Pending(previous));
    assert_eq!(state.change(1, true), Err("settings_not_compared"));
    assert_eq!(writer.current(&model, &runtime, 4096), Ok(Some(choice)));
    drop((state, writer));
    std::fs::remove_dir_all(path).unwrap();
}

pub fn change_settings(app: &tauri::AppHandle, view_id: u32, undo: bool) -> Result<Value, &'static str> {
    let _switch = super::RUNTIME_FOLDER_SWITCH.lock().map_err(|_| "unavailable")?;
    let (switched, view) = app.state::<Compared>().change(view_id, undo)?;
    if switched { remember_locked(app); }
    Ok(view)
}

pub fn progress(app: &tauri::AppHandle, run_id: Option<[u32; 2]>) -> Value {
    app.state::<ReferenceRun>().progress(run_id)
}

/// The supervisor sees its stdin close and tears the run down itself.
pub fn cancel(app: &tauri::AppHandle, run_id: [u32; 2]) -> Value {
    app.state::<ReferenceRun>().request_cancel(run_id)
}

impl ReferenceRun {
    fn progress(&self, run_id: Option<[u32; 2]>) -> Value {
        let phase = self.phase.lock().unwrap_or_else(|e| e.into_inner());
        let packed = self.progress.load(Ordering::Acquire);
        let mut reply = json!({"schema":"essential-reference-progress-v1", "running":*phase != Phase::Idle,
            "completed":packed >> 32, "planned":packed & 0xffff_ffff, "waiting":self.waiting.load(Ordering::Acquire)});
        if let Some(id) = run_id {
            let measuring = *phase == Phase::Measuring(id);
            let requested = measuring && self.cancel.load(Ordering::Acquire);
            reply["matches_run"] = json!(measuring || *phase == Phase::Publishing(id));
            reply["can_stop"] = json!(measuring && !requested);
            reply["cancel_requested"] = json!(requested);
        }
        reply
    }

    // The phase lock pairs the predicate check with notification, including a stop
    // that arrives just before the worker starts waiting.
    fn wait(&self, pause: Duration, end: Instant) -> Result<(), &'static str> {
        let phase = self.phase.lock().map_err(|_| "unavailable")?;
        let left = end.saturating_duration_since(Instant::now());
        let (_phase, _) = self.wake.wait_timeout_while(phase, pause.min(left), |_| {
            !self.cancel.load(Ordering::Acquire)
        }).map_err(|_| "unavailable")?;
        if self.cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
        reference_compare::within_limit(Ok(()), end)
    }

    fn request_cancel(&self, run_id: [u32; 2]) -> Value {
        let phase = self.phase.lock().unwrap_or_else(|e| e.into_inner());
        let requested = *phase == Phase::Measuring(run_id);
        if requested {
            self.cancel.store(true, Ordering::Release);
            self.wake.notify_all();
        }
        json!({"schema":"essential-reference-progress-v1", "running":*phase != Phase::Idle, "cancel_requested":requested})
    }

    fn begin_publication(&self, run_id: [u32; 2], end: Instant) -> Result<(), &'static str> {
        let mut phase = self.phase.lock().map_err(|_| "unavailable")?;
        if *phase != Phase::Measuring(run_id) || self.cancel.load(Ordering::Acquire) {
            return Err("reference_cancelled");
        }
        reference_compare::within_limit(Ok(()), end)?;
        *phase = Phase::Publishing(run_id);
        Ok(())
    }
}

#[test]
fn progress_only_confirms_the_requested_live_run_without_disclosing_its_id() {
    let run = ReferenceRun::default();
    let first = [4, 5];
    let next = [4, 6];
    run.progress.store(2_u64 << 32 | 7, Ordering::Release);
    let check = |id, running: bool, matches: bool, can_stop: bool, requested: bool| {
        let mut expected = json!({"schema":"essential-reference-progress-v1", "running":running,
            "completed":2, "planned":7, "waiting":false});
        assert_eq!(run.progress(None), expected);
        expected["matches_run"] = json!(matches);
        expected["can_stop"] = json!(can_stop);
        expected["cancel_requested"] = json!(requested);
        assert_eq!(run.progress(Some(id)), expected);
    };
    check(first, false, false, false, false);
    *run.phase.lock().unwrap() = Phase::Measuring(first);
    check(next, true, false, false, false);
    check(first, true, true, true, false);
    assert!(!run.cancel.load(Ordering::Acquire));
    run.begin_publication(first, Instant::now() + std::time::Duration::from_secs(60)).unwrap();
    check(first, true, true, false, false);
    check(next, true, false, false, false);
    *run.phase.lock().unwrap() = Phase::Idle;
    check(first, false, false, false, false);
    *run.phase.lock().unwrap() = Phase::Measuring(next);
    check(first, true, false, false, false);
    check(next, true, true, true, false);
    run.request_cancel(next);
    check(next, true, true, false, true);
    check(first, true, false, false, false);
}

#[test]
fn a_delayed_cancel_cannot_stop_a_later_measurement() {
    let run = ReferenceRun::default();
    let current = [2, 4];
    *run.phase.lock().unwrap() = Phase::Measuring(current);
    for stale in [[1, 4], [2, 3]] {
        let reply = run.request_cancel(stale);
        assert_eq!(reply["running"], true);
        assert_eq!(reply["cancel_requested"], false);
        assert!(!run.cancel.load(Ordering::Acquire));
    }
    assert_eq!(run.request_cancel(current)["cancel_requested"], true);
    assert!(run.cancel.load(Ordering::Acquire));
}

#[test]
fn cancellation_and_publication_are_mutually_exclusive() {
    let run_id = [1, 3];
    let run = ReferenceRun::default();
    let end = Instant::now() + std::time::Duration::from_secs(60);
    assert_eq!(run.request_cancel(run_id)["cancel_requested"], false);
    *run.phase.lock().unwrap() = Phase::Measuring(run_id);
    assert_eq!(run.request_cancel(run_id)["cancel_requested"], true);
    assert_eq!(run.begin_publication(run_id, end), Err("reference_cancelled"));

    let run = ReferenceRun::default();
    *run.phase.lock().unwrap() = Phase::Measuring(run_id);
    assert_eq!(run.begin_publication(run_id, Instant::now()), Err("reference_deadline"));
    assert_eq!(run.begin_publication(run_id, end), Ok(()));
    let late = run.request_cancel(run_id);
    assert_eq!(late["running"], true);
    assert_eq!(late["cancel_requested"], false);
    assert!(!run.cancel.load(Ordering::Acquire));
}

#[test]
fn comparison_waits_wake_on_stop_and_respect_the_deadline() {
    let run = ReferenceRun::default();
    let id = [1, 2];
    *run.phase.lock().unwrap() = Phase::Measuring(id);
    let pause = Duration::from_secs(5);
    assert_eq!(run.wait(pause, Instant::now()), Err("reference_deadline"));
    let end = Instant::now() + Duration::from_secs(30);
    assert_eq!(run.wait(Duration::ZERO, end), Ok(()));
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| run.wait(pause, end));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(run.request_cancel(id)["cancel_requested"], true);
        let stopped = Instant::now();
        assert_eq!(waiting.join().unwrap(), Err("reference_cancelled"));
        assert_eq!(run.wait(pause, end), Err("reference_cancelled"));
        assert!(stopped.elapsed() < pause / 2);
    });
}
