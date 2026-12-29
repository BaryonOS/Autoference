//! Opt-in: the success path, and the ADR-009 recheck refusal, of
//! `ControlledJob::run_linux_cpu_reference` and `run_linux_cpu_phase_for` on a
//! real delegated cgroup v2 parent, with the single-threaded fixture launcher
//! and runtime from `examples/cpu_reference_fixture.rs`. No model is loaded,
//! no llama-server and no GPU. Runs only when `AUTOFERENCE_TEST_CGROUP_PARENT`
//! names an empty, user-owned directory whose `cgroup.subtree_control` holds
//! `cpu memory pids` (see `tools/delegated_scope.py`); otherwise it prints a
//! skip line and returns. Without `cpuset` this is the affinity path.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]
use autoference_core::{
    advisor::preflight::CpuAllocationEstimate,
    inference_measurement::GuardedStreamError,
    local_model::AuthorizedLocalSelection,
    research_selection::{Budget, Cost, ObjectiveScope, fidelity::ColdSample, inference::ScreenCandidate},
    runtime::{
        owned_session::CompletionError,
        import::import_runtime, trust::{ClosureError, RuntimeClosure}, CpuReferenceConfig, KvPrecision, ObservedRuntime, RuntimeError,
        RuntimeObservation, RuntimePin, REFERENCE_CONTEXT,
    },
    supervision::{
        linux_limits::{host_resources::DiskBudget, CgroupBudget, CpuReferenceSafety, Placement},
        ControllerEvent, GuardBudget, StopReason, StopToken,
    },
    task_controller::{DrainReason, JobKind, JobPhase, JobSnapshot, Outcome, TaskController},
    v6_repetition::{Plan, MANIFEST_SCHEMA, MIN_REPETITIONS},
    v6_workload::{required_requests, Phase},
    ResourceAdmission,
};
use serde_json::Value;
use autoference_storage::runtime_journal::{CpuRunError, JobError, JobStart, RecoveryStatus, RuntimeJournal};
use autoference_storage::runtime_trust::{Answer, RuntimeTrustStore, TrustOffer};
use rusqlite::Connection;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const PARENT: &str = "AUTOFERENCE_TEST_CGROUP_PARENT";
/// Generated tokens of two cold, populate and warm triples (64 + 8 + 64 each).
const PLANNED: u32 = 272;

/// The dense GGUF header of the core preflight fixture, declaring the
/// reference context; no tensor data.
fn model() -> Vec<u8> {
    fn string(v: &mut Vec<u8>, s: &str) {
        v.extend((s.len() as u64).to_le_bytes());
        v.extend(s.as_bytes());
    }
    let u32b = |v: &mut Vec<u8>, n: u32| v.extend(n.to_le_bytes());
    let mut v = b"GGUF".to_vec();
    u32b(&mut v, 3);
    v.extend(1u64.to_le_bytes());
    v.extend(6u64.to_le_bytes());
    string(&mut v, "general.architecture");
    u32b(&mut v, 8);
    string(&mut v, "llama");
    for (key, n) in [
        ("llama.context_length", REFERENCE_CONTEXT),
        ("llama.block_count", 1),
        ("llama.attention.head_count", 4),
        ("llama.attention.head_count_kv", 1),
        ("llama.embedding_length", 128),
    ] {
        string(&mut v, key);
        u32b(&mut v, 4);
        u32b(&mut v, n);
    }
    string(&mut v, "a");
    u32b(&mut v, 1);
    v.extend(32u64.to_le_bytes());
    u32b(&mut v, 2);
    v.extend(0u64.to_le_bytes());
    v.resize((v.len() + 31) & !31, 0);
    v.resize(v.len() + 18, 0);
    v
}

/// A test base whose ancestors pass the ADR-009 walk: the per-user runtime
/// directory where set (`/tmp` is world-writable), else beside the test binary.
fn private_base() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir());
    runtime.unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned())
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
enum Evidence {
    Reference(Value),
    Cold(Vec<ColdSample>),
    Quality(Vec<Value>),
}

type Run = Result<(RuntimeObservation, Placement, Evidence), CpuRunError>;

#[test]
fn delegated_cpu_reference_success_path_runs_and_tears_down() {
    let Some((run, torn, units, last, recorded)) = delegated(Mode::Imported, Phase::Reference) else { return };
    let shown = format!("{:?} {torn:?}", run.as_ref().map(|(_, placement, manifest)| (placement, manifest)));
    let (_, placement, Evidence::Reference(manifest)) = run.unwrap() else { panic!("missing reference manifest") };
    assert_eq!(placement, Placement::Affinity);
    assert_eq!(manifest["schema"], MANIFEST_SCHEMA, "{manifest}");
    assert_eq!(torn, Ok(()));
    assert_progress(&units, last, PLANNED);
    assert!(!shown.contains(&recorded.unwrap()), "the key reached Debug output");
}

fn assert_progress(units: &[u32], last: JobSnapshot, planned: u32) {
    assert!(!units.is_empty(), "the watcher saw no active job");
    assert!(units.windows(2).all(|pair| pair[0] <= pair[1]) && units.iter().all(|&u| u <= planned), "{units:?}");
    assert_eq!((last.phase, last.completed_units), (JobPhase::Terminal(Outcome::Completed), planned));
}

#[test]
fn delegated_cpu_cold_phases_measure_in_order_and_tear_down() {
    for phase in [Phase::Screen, Phase::Verify, Phase::Final] {
        let Some((run, torn, units, last, _)) = delegated(Mode::Imported, phase) else { return };
        let (observation, placement, Evidence::Cold(samples)) = run.unwrap() else { panic!("missing cold samples") };
        assert_eq!(placement, Placement::Affinity);
        assert_eq!(torn, Ok(()));
        let expected = required_requests(phase);
        assert_eq!(samples.iter().map(ColdSample::request).collect::<Vec<_>>(), expected);
        assert_progress(&units, last, expected.iter().map(|r| r.generated_tokens()).sum());

        // Reuse the real launch observation. A different selected cell cannot
        // consume it, even with the same model and executable.
        let model = observation.model.identity.model_sha256.clone();
        let binary = observation.binary_sha256.clone();
        let artifacts = autoference_core::historical_learning::compatible::CpuArtifacts {
            model_sha256: &model, binary_sha256: &binary,
            context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0",
        };
        let mismatch = phase == Phase::Verify;
        let config = serde_json::json!({"affinity":"all","threads":if mismatch { 3 } else { 2 },
            "threads_batch":4,"batch":256,"ubatch":128,"gpu_layers":0,"kv_offload":false});
        let mut read = false;
        let result = autoference_storage::screen_record::session::PhaseRun::from_linux(
            &artifacts, &config, (Ok((observation, placement, samples)), torn),
            |outcome| {
                let (observed, actual) = outcome.unwrap();
                assert_eq!(actual, placement);
                assert_eq!(observed.binary_sha256, binary);
                read = true;
                None
            });
        assert_eq!(read, !mismatch);
        assert!(result.cleanup_confirmed && result.report.is_none());
        assert_eq!(result.samples.is_ok(), !mismatch);
    }
}

#[test]
fn delegated_cpu_cold_phase_refuses_reserved_cpu_or_mismatched_cell_before_launch() {
    use autoference_core::supervision::linux_limits::{
        Field, LimitRefusal, scope::{ScopeReadError, prepare::SetupError},
    };
    use autoference_storage::runtime_journal::CpuMonitorError;
    let mismatch = ScopeReadError::Limit(LimitRefusal::Mismatch(Field::EffectiveCpus));
    for (mode, expected) in [
        (Mode::WrongPlacement, CpuRunError::Monitor(CpuMonitorError::Job(
            JobError::Scope(SetupError::Readback(mismatch))))),
        (Mode::WrongModel, CpuRunError::Closure(RuntimeError::InvalidConfiguration)),
        (Mode::WrongThreads, CpuRunError::Closure(RuntimeError::InvalidConfiguration)),
    ] {
        let Some((run, torn, units, last, key)) = delegated(mode, Phase::Screen) else { return };
        assert_eq!(run.err(), Some(expected), "{mode:?}");
        assert!(key.is_none());
        // Refusal can precede the watcher's first snapshot.
        assert!(units.iter().all(|&u| u == 0));
        assert_eq!(last.completed_units, 0);
        assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed));
        assert_eq!(torn, Ok(()));
    }
}

#[test]
fn delegated_cpu_cold_phase_refuses_wrong_context_before_progress() {
    let Some((run, torn, units, last, _)) = delegated(Mode::WrongContext, Phase::Screen) else { return };
    assert_eq!(run.err(), Some(CpuRunError::Completion(CompletionError::Http(autoference_core::runtime::loopback::HttpError::Malformed))));
    assert!(!units.is_empty() && units.iter().all(|&u| u == 0));
    assert_eq!(last.completed_units, 0);
    assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed));
    assert_eq!(torn, Ok(()));
}

#[test]
fn delegated_cpu_cold_phase_refuses_missing_or_incompatible_runtime_evidence_before_progress() {
    for (mode, reason) in [
        (Mode::WrongBatch, RuntimeError::InvalidConfiguration),
        (Mode::MissingUbatch, RuntimeError::InvalidConfiguration),
        (Mode::MissingKv, RuntimeError::InvalidConfiguration),
        (Mode::WrongV, RuntimeError::UnsupportedPrecision),
        (Mode::ForeignKv, RuntimeError::InvalidConfiguration),
    ] {
        let Some((run, torn, units, last, _)) = delegated(mode, Phase::Screen) else { return };
        assert_eq!(run.err(), Some(CpuRunError::Closure(reason)), "{mode:?}");
        assert!(!units.is_empty() && units.iter().all(|&u| u == 0));
        assert_eq!(last.completed_units, 0);
        assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed));
        assert_eq!(torn, Ok(()));
    }
}

#[test]
fn delegated_cpu_incomplete_terminal_cache_record_faults_even_after_full_progress() {
    let Some((run, torn, _, last, _)) = delegated(Mode::PartialKv, Phase::Screen) else { return };
    assert_eq!(run.err(), Some(CpuRunError::Closure(RuntimeError::InvalidConfiguration)));
    assert_eq!(last.completed_units, last.planned_units);
    assert_eq!(last.phase, JobPhase::Terminal(Outcome::Failed));
    assert_eq!(torn, Ok(()));
}

#[test]
fn delegated_final_keeps_only_the_seven_verdicts_and_honors_the_remaining_budget() {
    let Some((run, torn, units, last, _)) = delegated(Mode::CheckedFinal, Phase::Final) else { return };
    assert_eq!(torn, Ok(()));
    assert_progress(&units, last, required_requests(Phase::Final).iter().map(|r| r.generated_tokens()).sum());
    let (_, _, Evidence::Quality(items)) = run.unwrap() else { panic!("missing quality") };
    let names = ["arithmetic", "instruction", "rust", "logic", "refactor", "recall", "tool_use"];
    assert_eq!(items.len(), names.len());
    for (item, name) in items.iter().zip(names) {
        let status = if name == "arithmetic" { "fail" } else { "pass" };
        assert_eq!(*item, serde_json::json!({"name": name, "status": status}));
    }

    let (run, torn, _, last, _) = delegated(Mode::ShortFinal, Phase::Final).unwrap();
    assert_eq!(torn, Ok(()));
    assert_eq!(last.completed_units, last.planned_units, "deadline before full cold progress");
    assert_eq!(run.err(), Some(CpuRunError::Completion(CompletionError::Stream(
        GuardedStreamError::Stopped(StopReason::Deadline)
    ))));
    assert_ne!(last.phase, JobPhase::Terminal(Outcome::Completed));
}

#[test]
fn delegated_cpu_cancellation_during_cleanup_commit_discards_all_samples() {
    for (mode, phase) in [(Mode::CancelOnCleanup, Phase::Screen), (Mode::StopFlagOnCleanup, Phase::Reference)] {
        let Some((run, torn, _, last, _)) = delegated(mode, phase) else { return };
        assert_eq!(last.completed_units, last.planned_units);
        assert_eq!(last.phase, JobPhase::Terminal(Outcome::Cancelled));
        assert_eq!(torn, Ok(()));
        assert_eq!(run.err(), Some(CpuRunError::CANCELLED));
    }
}

#[test]
fn delegated_cpu_controller_loss_after_warmup_or_last_sample_discards_the_phase() {
    for mode in [Mode::Lost, Mode::LostAtEnd] {
        let Some((run, torn, _, last, _)) = delegated(mode, Phase::Screen) else { return };
        let error = run.err().expect("controller loss must discard all samples");
        assert_eq!(error, CpuRunError::Completion(CompletionError::Stream(
            GuardedStreamError::Stopped(StopReason::ControllerLost)
        )));
        assert_eq!(torn, Ok(()));
        assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed));
        let artifacts = autoference_core::historical_learning::compatible::CpuArtifacts {
            model_sha256: "", binary_sha256: "",
            context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0",
        };
        let report = serde_json::json!({"reason":"controller_lost"});
        let result = autoference_storage::screen_record::session::PhaseRun::from_linux(
            &artifacts, &Value::Null, (Err(error), torn), |outcome| {
                assert_eq!(outcome.err(), Some(error));
                Some(report.clone())
            });
        assert!(result.cleanup_confirmed);
        assert_eq!(result.report, Some(report));
        assert_eq!(result.samples, Err(autoference_core::research_selection::fidelity::RequestFailure::Aborted));
    }
}

/// ADR-009: a closure member altered during keyed admission refuses at the
/// post-admission recheck, and the runtime, its leaf and its port are gone.
#[test]
fn delegated_cpu_reference_refuses_a_closure_changed_during_admission() {
    let Some((run, torn, _, last, _)) = delegated(Mode::Tamper, Phase::Reference) else { return };
    // The appended byte moves the member's stamp before its digest is reread.
    let refused = format!("{:?}", run.as_ref().err());
    assert!(matches!(run, Err(CpuRunError::Closure(RuntimeError::Identity(_)))), "{refused}");
    assert_eq!(refused, "Some(Closure(Identity(Changed)))");
    assert_eq!(torn, Ok(()));
    assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed), "{last:?}");
}

/// ADR-009: a runtime imported by `import_runtime` (launched with its pinned
/// library path) that maps a file outside its closure after admission refuses
/// at the post-measurement maps check, and is torn down like any refusal.
#[test]
fn delegated_cpu_reference_refuses_a_foreign_mapping_after_measurement() {
    for phase in [Phase::Reference, Phase::Final] {
        let Some((run, torn, _, last, _)) = delegated(Mode::Foreign, phase) else { return };
        let refused = format!("{:?}", run.as_ref().err());
        assert_eq!(refused, "Some(Closure(Closure(UnmappedLibrary)))");
        assert!(matches!(run, Err(CpuRunError::Closure(RuntimeError::Closure(ClosureError::UnmappedLibrary)))));
        assert_eq!(torn, Ok(()));
        assert!(matches!(last.phase, JobPhase::Terminal(outcome) if outcome != Outcome::Completed), "{last:?}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// Lose the controller after the first eight warm-up tokens.
    Lost,
    LostAtEnd,
    CheckedFinal,
    ShortFinal,
    CancelOnCleanup,
    StopFlagOnCleanup,
    /// Imported through `import_runtime`; runs to completion.
    Imported,
    Session,
    /// A hand-made closure whose member changes during admission.
    Tamper,
    WrongPlacement,
    WrongModel,
    WrongThreads,
    WrongContext,
    WrongBatch,
    MissingUbatch,
    MissingKv,
    WrongV,
    ForeignKv,
    PartialKv,
    /// Imported; the fixture maps a non-member file after measurement.
    Foreign,
}

#[test]
fn delegated_session_refuses_unverified_screen_after_a_successful_launch() {
    let Some((run, torn, units, last, key)) = exercise(Mode::Session, Phase::Screen) else { return };
    assert!(run.is_none(), "the session must consume the observation");
    assert_eq!(torn, Ok(()));
    assert!(key.is_some());
    assert_progress(&units, last, required_requests(Phase::Screen).iter().map(|r| r.generated_tokens()).sum());
}

fn session_fixture(home: &Path, artifacts: &autoference_core::historical_learning::compatible::CpuArtifacts<'_>)
    -> (Connection, Value, ObjectiveScope, Budget)
{
    use autoference_core::research_selection::{Direction, Metric, fidelity::measurement_identity};
    use serde_json::json;

    let db = Connection::open(home.join("engine.sqlite")).unwrap();
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE INDEX IF NOT EXISTS exp_signature ON experiments(signature,status,phase,config_key);
        CREATE INDEX IF NOT EXISTS exp_run_status ON experiments(run_id,status,id);
        PRAGMA user_version=1;").unwrap();
    db.execute_batch("CREATE TABLE research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL);
        CREATE TABLE campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL);
        CREATE INDEX campaign_members ON campaign_sessions(campaign_id,run_id);").unwrap();
    let mut meta = json!({
        "version":"0.1.9","signature":"d".repeat(64),"session_id":"fixture",
        "mode":"adaptive","protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
        "kv_cache":"q8_0","context":524288,"server_sha256":artifacts.binary_sha256,
        "server_version":"fixture-engine","model":{"sha256":artifacts.model_sha256},
        "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
            "affinity":{"all":[1,2,3,4]},"cores":[[1],[2],[3],[4]],"l3":[]},
        "platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},
        "initial_telemetry":{"mem_total":68719476736u64,"gpus":[]},
        "safe_gpu":null,"runtime_evidence_logging":{"level":4},
        "search_space":{"affinity":["all"],"threads":[2],"threads_batch":[4],
            "batch":[256],"ubatch":[128],"gpu_layers":[0],"kv_offload":[false]},
        "numeric_bounds":{}
    });
    meta["measurement_identity"] = measurement_identity(&meta, false).unwrap();
    let scope = ObjectiveScope { domain: "inference".into(),
        workload: "v6-cold-screen-512-64".into(),
        protocol: meta["protocol"].as_str().unwrap().into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] };
    let funds = Budget { unit: "ms".into(), total: 200_000, protected: 150_000, max_choices: 3 };
    (db, meta, scope, funds)
}

/// One run on the delegated parent in `mode`; `Tamper` makes the fixture alter its
/// closure during admission. Checks the teardown evidence common to both
/// outcomes (journal clean, no leaf, runtime reaped, port free) and returns
/// the run, the teardown, the observed progress, the last terminal job and
/// the recorded key if the runtime launched.
#[allow(clippy::type_complexity)]
fn delegated(mode: Mode, phase: Phase) -> Option<(Run, Result<(), JobError>, Vec<u32>, JobSnapshot, Option<String>)> {
    let (run, torn, units, last, key) = exercise(mode, phase)?;
    Some((run.unwrap(), torn, units, last, key))
}

#[allow(clippy::type_complexity)]
fn exercise(mode: Mode, phase: Phase) -> Option<(Option<Run>, Result<(), JobError>, Vec<u32>, JobSnapshot, Option<String>)> {
    let Some(parent) = std::env::var_os(PARENT).map(PathBuf::from) else {
        // Written past libtest's capture, so a passing skip is visible as one.
        let _ = writeln!(std::io::stderr(), "skip: {PARENT} is not set; run through tools/delegated_scope.py");
        return None;
    };
    // Built by `cargo test -p autoference-storage`; `--test` alone does not build examples.
    let fixture = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap().join("debug/examples/cpu_reference_fixture");
    assert!(fixture.is_file(), "build {} first", fixture.display());
    let dir = Dir(private_base().join(format!("autoference-cpu-reference-test-{}-{mode:?}-{phase:?}", std::process::id())));
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&dir.0).unwrap();
    fs::write(dir.0.join("model"), model()).unwrap();
    let record = PathBuf::from(format!("/tmp/autoference-cpu-reference-{}", std::process::id()));
    // All runs share the record path and the delegated parent.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _serial = SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + Duration::from_secs(60);
    let cleanup = deadline + Duration::from_secs(10);

    let foreign = PathBuf::from(format!("/tmp/autoference-cpu-reference-{}.map", std::process::id()));
    let marker = match mode {
        Mode::Tamper => Some("tamper"),
        Mode::WrongContext => Some("wrong-context"),
        Mode::WrongBatch => Some("wrong-batch"),
        Mode::MissingUbatch => Some("missing-ubatch"),
        Mode::MissingKv => Some("missing-kv"),
        Mode::WrongV => Some("wrong-v"),
        Mode::ForeignKv => Some("foreign-kv"),
        Mode::PartialKv => Some("partial-kv"),
        _ => None,
    };
    let closure = if let Some(marker) = marker {
        // ADR-009: the runtime closure is a private copy of the fixture alone; the
        // cargo output directory is shared and may be group-writable.
        let closure_dir = dir.0.join("runtime");
        std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&closure_dir).unwrap();
        let runtime_copy = closure_dir.join("cpu_reference_fixture");
        fs::copy(&fixture, &runtime_copy).unwrap();
        fs::set_permissions(&runtime_copy, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        fs::write(closure_dir.join("libextra.so"), b"unloaded").unwrap();
        fs::set_permissions(closure_dir.join("libextra.so"), std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        fs::write(closure_dir.join(marker), b"").unwrap();
        let size = fs::metadata(&runtime_copy).unwrap().len() + 64;
        RuntimeClosure::inspect(
            File::open(&closure_dir).unwrap(), &File::open(&runtime_copy).unwrap(), size, deadline, &cancel,
        ).unwrap()
    } else {
        // Imported from the shared cargo output directory, as the app does.
        if mode == Mode::Foreign {
            fs::write(&foreign, b"not a closure member").unwrap();
        }
        let size = fs::metadata(&fixture).unwrap().len() + 64;
        let source = File::open(fixture.parent().unwrap()).unwrap();
        let imported = import_runtime(&source, "cpu_reference_fixture", &File::open(&dir.0).unwrap(), size, &cancel).unwrap();
        RuntimeClosure::inspect(imported.directory, &imported.executable, size, deadline, &cancel).unwrap()
    };
    let binary = closure.executable_sha256().to_owned();
    let runtime_identity = closure.identity().to_owned();
    let trust = RuntimeTrustStore::open(Connection::open(dir.0.join("trust.sqlite")).unwrap()).unwrap();
    trust.grant(Some(TrustOffer::new(&closure)), Answer { identity: &runtime_identity, confirmed: true }).unwrap();
    let pin = RuntimePin::reviewed_reference().unwrap();
    let runtime = ObservedRuntime::inspect(closure.trust(&trust).unwrap(), pin, deadline, &cancel).unwrap();
    let open_model = || {
        AuthorizedLocalSelection::from_open_files(true, vec![File::open(dir.0.join("model")).unwrap()], 1024).unwrap()
    };
    let identity = open_model().observe(deadline, &cancel).unwrap().identity.model_sha256;
    let config = CpuReferenceConfig { threads: 2, threads_batch: 4, batch: 256, ubatch: 128, precision: KvPrecision::Q8_0, context: autoference_core::runtime::REFERENCE_CONTEXT, card: None };
    let plan = runtime.plan_cpu(open_model(), config, 8).unwrap();
    let required = 6_000_000_000u64;
    // The budget is the kernel-normalized readback: page-rounded (linux_limits.rs CgroupBudget).
    // shortcut: assumes 4 KiB pages, use the real page size if this runs on 16/64 KiB-page hosts.
    let estimate = CpuAllocationEstimate {
        model_sha256: Some(identity.clone()), runtime_sha256: runtime_identity, config, required_host_bytes: required,
    };
    let limits = CgroupBudget::new((required * 100).div_ceil(91).next_multiple_of(4096), 100_000, 100_000, 16, &[1, 2, 3, 4], &[0]).unwrap();

    let db = dir.0.join("intent.sqlite");
    let mut conn = Connection::open(&db).unwrap();
    let controller = std::sync::Arc::new(TaskController::default());
    if matches!(mode, Mode::CancelOnCleanup | Mode::StopFlagOnCleanup) {
        let stop = cancel.clone();
        // WorkComplete also commits an immediate transaction. Only the
        // cleanup transaction updates the intent while draining completion.
        let updated = std::sync::Arc::new(AtomicBool::new(false));
        let mark = updated.clone();
        conn.update_hook(Some(move |action, _: &str, table: &str, _: i64| {
            if action == rusqlite::hooks::Action::SQLITE_UPDATE && table == "runtime_intent" {
                mark.store(true, Ordering::Release);
            }
        })).unwrap();
        let control = controller.clone();
        conn.commit_hook(Some(move || {
            if !updated.swap(false, Ordering::AcqRel) { return false; }
            if let Some(active) = control.snapshot().ok().and_then(|state| state.active)
                .filter(|job| job.phase == JobPhase::Draining(DrainReason::Complete))
            {
                if mode == Mode::CancelOnCleanup {
                    let _ = control.cancel(active.id);
                } else {
                    stop.store(true, Ordering::Release);
                }
            }
            false
        })).unwrap();
    }
    let mut journal = RuntimeJournal::initialize_new(conn, true).unwrap();
    let planned = if phase == Phase::Reference { PLANNED } else {
        required_requests(phase).iter().map(|r| r.generated_tokens()).sum()
    };
    let mut job = journal
        .begin_job(&controller, JobStart::New(JobKind::InferenceBenchmark, planned), ResourceAdmission::Admitted, true, [5; 32])
        .unwrap();
    job.prepare_linux_scope(File::open(&parent).unwrap(), true, &limits, deadline, cleanup, &cancel).unwrap();

    let token = || StopToken::from_bytes([7; 32]).unwrap();
    let launch = GuardBudget::new(30_000, token(), Duration::from_secs(60)).unwrap();
    let guard = GuardBudget::new(if mode == Mode::ShortFinal { 11_000 } else { 30_000 }, token(), Duration::from_secs(60)).unwrap().begin(Instant::now()).unwrap();
    let policy = CpuReferenceSafety::new(0, Duration::from_secs(2)).unwrap();
    let disk = DiskBudget { minimum_reserve_bytes: 0, additional_scratch_bytes: 0 };
    let scratch = File::open(&dir.0).unwrap();
    let (units, (run, torn)) = std::thread::scope(|scope| {
        // Every observed progress value, from the controller's own snapshot.
        // Disconnect on unwind too. Otherwise a failed assertion leaves the
        // scope waiting forever for its progress observer.
        let (watch, end) = std::sync::mpsc::channel::<()>();
        let watched = &controller;
        let watcher = scope.spawn(move || {
            let mut seen = Vec::new();
            while end.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                if let Some(active) = watched.snapshot().unwrap().active {
                    seen.push(active.completed_units);
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            seen
        });
        let outcome = if phase == Phase::Reference {
            let (run, torn) = job.run_linux_cpu_reference(
                plan, &estimate, policy, &scratch, disk, &fixture, Stdio::inherit(), &launch, &guard,
                Plan::new(MIN_REPETITIONS, "q8_0").unwrap(), || (Instant::now(), None), deadline, cleanup, &cancel,
            );
            (Some(run.map(|(o, p, m)| (o, p, Evidence::Reference(m)))), torn)
        } else {
            let poll = || {
                let lost = matches!(mode, Mode::Lost | Mode::LostAtEnd)
                    && controller.snapshot().unwrap().active.is_some_and(|job| {
                        job.completed_units >= if mode == Mode::Lost { 8 } else { planned }
                    });
                (Instant::now(), lost.then_some(ControllerEvent::ControllerLost))
            };
            let selected: &[_] = if mode == Mode::WrongPlacement { &[0, 3, 2, 1] } else { &[4, 3, 2, 1] };
            let artifacts = autoference_core::historical_learning::compatible::CpuArtifacts {
                model_sha256: if mode == Mode::WrongModel { &binary } else { &identity },
                binary_sha256: &binary, context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0",
            };
            let cell_config = serde_json::json!({"affinity":"all","threads":if mode == Mode::WrongThreads { 3 } else { 2 },
                "threads_batch":4,"batch":256,"ubatch":128,"gpu_layers":0,"kv_offload":false});
            if matches!(mode, Mode::CheckedFinal | Mode::ShortFinal) {
                let cell = autoference_storage::screen_record::session::CpuCell {
                    expected: &artifacts, config: &cell_config, selected,
                };
                let (run, torn) = job.run_linux_cpu_final(plan, &estimate, policy, &scratch, disk,
                    &fixture, cell, &launch, &guard, poll, deadline, cleanup, &cancel);
                (Some(run.map(|(o, p, checked)| (o, p, Evidence::Quality(checked.quality().to_vec())))), torn)
            } else {
                let launch_cell = |cell: autoference_storage::screen_record::session::CpuCell<'_>,
                                   phase, end: Instant, cancel: &AtomicBool| {
                    // Keep the original slice-based API exercised by an actual launch.
                    if phase == Phase::Verify {
                        return job.run_linux_cpu_phase_for(
                            plan, &estimate, policy, &scratch, disk, &fixture, cell.selected, &launch, &guard,
                            phase, poll, deadline.min(end), cleanup, cancel,
                        );
                    }
                    job.run_linux_cpu_cell(
                        plan, &estimate, policy, &scratch, disk, &fixture, cell, &launch, &guard,
                        phase, poll, deadline.min(end), cleanup, cancel,
                    )
                };
                if mode == Mode::Session {
                    use autoference_storage::{screen_record::session::Session, workload_measurement::StoreError};
                    let (mut db, meta, scope, funds) = session_fixture(&dir.0, &artifacts);
                    let mut session = Session::start(&mut db, &dir.0, meta, &artifacts, scope, &funds, 201_000, 1_000).unwrap();
                    let candidate = ScreenCandidate { configuration: cell_config,
                        cost: Some(Cost { unit: "ms".into(), upper: 50_000 }) };
                    let mut teardown = None;
                    let mut observed = false;
                    let outcome = session.next_linux_phase(&artifacts, &[candidate], 1, &cancel,
                        |cell, stage, end, stop| {
                            assert_eq!(stage, phase);
                            assert_eq!(cell.selected, &[1, 2, 3, 4]);
                            let result = launch_cell(cell, stage, end, stop);
                            teardown = Some(result.1);
                            result
                        },
                        |result| {
                            assert!(result.is_ok(), "session observation failed: {:?}", result.err());
                            observed = true;
                            None
                        });
                    assert!(observed);
                    assert_eq!(outcome, Err(StoreError::InvalidRecord));
                    drop(session);
                    let status: String = db.query_row("SELECT group_concat(status) FROM experiments", [], |row| row.get(0)).unwrap();
                    assert_eq!(status, "unsafe");
                    (None, teardown.unwrap())
                } else {
                    let cell = autoference_storage::screen_record::session::CpuCell {
                        expected: &artifacts, config: &cell_config, selected,
                    };
                    let (run, torn) = launch_cell(cell, phase, deadline, &cancel);
                    (Some(run.map(|(o, p, samples)| (o, p, Evidence::Cold(samples)))), torn)
                }
            }
        };
        drop(watch);
        (watcher.join().unwrap(), outcome)
    });

    let _ = fs::remove_file(&foreign);
    let recorded = fs::read_to_string(&record);
    let _ = fs::remove_file(&record);

    let last = controller.snapshot().unwrap().last_terminal.unwrap();
    assert!(matches!(journal.status(), Ok(RecoveryStatus::Clean { .. })));
    let leaves = fs::read_dir(&parent).unwrap().filter(|e| e.as_ref().unwrap().file_type().unwrap().is_dir()).count();
    assert_eq!(leaves, 0, "a child leaf remains under the parent");
    // The removed leaf may still be dying; the next run's preparation refuses
    // a parent with dying descendants, so wait (bounded) for the kernel.
    let released = || fs::read_to_string(parent.join("cgroup.stat")).unwrap().lines().any(|l| l == "nr_dying_descendants 0");
    let until = Instant::now() + Duration::from_secs(10);
    while !released() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(released(), "a removed leaf is still dying");
    if matches!(mode, Mode::WrongPlacement | Mode::WrongThreads | Mode::WrongModel) {
        assert!(matches!(recorded, Err(e) if e.kind() == std::io::ErrorKind::NotFound), "a refused cell launched the runtime");
        return Some((run, torn, units, last, None));
    }
    let recorded = recorded.unwrap_or_default();
    let [pid, port, key, ..] = recorded.split(' ').collect::<Vec<_>>()[..] else { panic!("the runtime left no record, run error {:?}", run.as_ref().and_then(|r| r.as_ref().err())) };
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "runtime not reaped");
    let port: u16 = port.parse().unwrap();
    assert!(std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok(), "port still held");
    assert_eq!(key.len(), 64);
    Some((run, torn, units, last, Some(key.to_owned())))
}
