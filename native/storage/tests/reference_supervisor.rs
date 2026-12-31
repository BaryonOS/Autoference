//! The production chain without the Tauri shell: `run_supervised` starts the
//! fixture binary (`examples/cpu_reference_fixture.rs`) in the supervisor
//! role inside a transient delegated user scope from `systemd-run`. The
//! supervisor proves the scope in Rust, derives the estimate and the CPU
//! reserve itself, has the fixture runtime tokenize the v6 prompt and runs
//! one repeated-prefix `run_linux_cpu_reference` with it. No model is loaded,
//! and there is no llama-server and no GPU.
//!
//! Runs only where `/usr/bin/systemd-run` reaches a user manager; otherwise
//! it prints a skip line and returns. A host whose user manager does not
//! delegate `cpu memory pids` must refuse with the stable code, and it is
//! then skipped as well.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]
mod support;
use support::model;
use autoference_core::hardware::{cpu_reserve, graphics_card::GraphicsCard};
use autoference_core::runtime::{import::ImportedRuntime, REFERENCE_CONTEXT};
use autoference_core::supervision::user_scope::SYSTEMD_RUN;
use autoference_core::thread_settings::{self, Threads};
use autoference_core::v6_workload::{Phase, required_requests};
use autoference_core::research_selection::fidelity::{ColdSample, guard_valid};
use autoference_storage::chosen_settings::ChosenSettings;
use autoference_storage::reference_compare;
use autoference_storage::reference_run::{run_comparison_step, run_supervised, supervised_cpu_launch, Handover, ReferenceInputs, JOURNAL_FILE};
use autoference_storage::runtime_trust::{offer_import, Answer, RuntimeTrustStore, STORE_FILE};
use autoference_storage::runtime_journal::{RecoveryStatus, RuntimeJournal};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trust {
    Granted,
    ChangedModel,
    ChangedRuntime,
    /// Imported but never granted: `Unverified`.
    None,
    /// Granted, then cancelled at the first progress report.
    Cancelled,
    /// Granted, but the trust store's folder can be opened by others.
    ExposedState,
}

#[test]
fn a_changed_desktop_selection_cannot_start_the_runtime() {
    for trust in [Trust::ChangedRuntime, Trust::ChangedModel] {
        let Some((result, _, record)) = supervised(trust) else { continue };
        assert_eq!(result, Err("reference_changed"));
        assert!(record.is_none(), "started a different selection");
    }
}

#[test]
fn an_imported_trusted_runtime_runs_once_in_a_delegated_user_scope_and_is_torn_down() {
    let Some(run) = supervised(Trust::Granted) else { return };
    let Some((value, progress, record)) = successful(run) else { return };
    let shown = format!("{value:?}");
    assert_eq!(value["schema"], "essential-reference-measurement-v3");
    // No cpuset in a user scope here: the weaker placement is reported.
    let weaker = value["placement"] == "affinity";
    assert_eq!(value["isolation_weaker"], weaker);
    // Two repetitions of cold, populate and warm, from the fixture's
    // Python-generated replies; no CPU ID reaches the result.
    let measurement = &value["measurement"];
    assert_eq!(measurement["schema"], "o03.1-repeated-prefix-manifest-v1");
    assert_eq!(measurement["protocol"]["repetitions"], 2, "{measurement}");
    assert!(!shown.contains("cpus") && !shown.contains("reserved"), "a CPU set reached the result");
    let keys: BTreeSet<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["schema", "placement", "isolation_weaker", "runtime_identity", "model_sha256", "measurement",
        "threads", "settings", "context", "card"]));
    assert!(!progress.is_empty() && progress.windows(2).all(|p| p[0].0 <= p[1].0), "{progress:?}");
    assert!(progress.iter().all(|&(done, planned)| planned == 272 && done <= planned), "{progress:?}");
    let (pid, port, key, leaf) = record.expect("the runtime left no record");
    assert_torn_down(&pid, port, &leaf);
    assert_eq!(key.len(), 64);
    assert!(!shown.contains(&key), "the key reached the result");
    assert!(!shown.contains("/home") && !shown.contains("/tmp") && !shown.contains("/run"), "a path reached the result");
}

#[test]
fn supervised_cold_phases_keep_guard_evidence_and_the_failed_arithmetic_verdict() {
    for phase in [Phase::Screen, Phase::Final] {
        let Some(run) = supervised_phase(Trust::Granted, Some(phase)) else { continue };
        let Some((report, progress, record)) = successful(run) else { continue };
        let (pid, port, _, leaf) = record.expect("the runtime left no record");
        assert_torn_down(&pid, port, &leaf);
        assert!(guard_valid(&report["guard"]));
        assert!(matches!(report["placement"].as_str(), Some("cpuset" | "affinity")));
        assert_eq!(report["isolation_weaker"], report["placement"] == "affinity");
        assert_eq!(report["evidence"]["placement"], report["placement"]);
        assert_eq!(report["evidence"]["isolation_weaker"], report["isolation_weaker"]);
        assert_eq!(report["synthetic"], true);
        assert_eq!(report["physical_execution_started"], false);
        let planned: u32 = required_requests(phase).iter().map(|r| r.generated_tokens()).sum();
        assert!(!progress.is_empty() && progress.windows(2).all(|p| p[0].0 <= p[1].0), "{progress:?}");
        assert!(progress.iter().all(|&(done, total)| total == planned && done <= total), "{progress:?}");
        if phase == Phase::Final {
            let items = report["quality"].as_array().unwrap();
            let names = ["arithmetic", "instruction", "rust", "logic", "refactor", "recall", "tool_use"];
            assert_eq!(items.len(), names.len());
            for (item, name) in items.iter().zip(names) {
                let status = if name == "arithmetic" { "fail" } else { "pass" };
                assert_eq!(*item, serde_json::json!({"name": name, "status": status}));
            }
        }
    }
}

#[test]
fn a_state_folder_others_can_open_is_refused_before_launch() {
    let Some((result, _, record)) = supervised(Trust::ExposedState) else { return };
    assert_eq!(result, Err("runtime-not-private"));
    assert!(record.is_none(), "a runtime started beside an exposed trust store");
}

#[test]
fn an_imported_runtime_without_a_trust_decision_is_refused_before_launch() {
    let Some((result, _, record)) = supervised(Trust::None) else { return };
    assert_eq!(result, Err("reference_runtime_untrusted"));
    assert!(record.is_none(), "an untrusted runtime started");
}

#[test]
fn a_cancel_during_the_run_tears_it_down() {
    let Some((result, _, record)) = supervised(Trust::Cancelled) else { return };
    assert_eq!(result, Err("reference_cancelled"));
    if let Some((pid, port, _, leaf)) = record {
        assert_torn_down(&pid, port, &leaf);
    }
}

fn assert_torn_down(pid: &str, port: u16, leaf: &str) {
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "runtime not reaped");
    assert!(std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok(), "port still held");
    let leaf = Path::new("/sys/fs/cgroup").join(leaf.trim_start_matches('/'));
    assert!(leaf.parent().unwrap().ends_with("work"), "{}", leaf.display());
    assert!(!leaf.exists(), "the runtime's leaf remains");
    // systemd collects the transient scope once its last process exits.
    let scope = leaf.parent().unwrap().parent().unwrap().to_owned();
    let until = Instant::now() + Duration::from_secs(10);
    while scope.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!scope.exists(), "the transient scope remains");
}

type Record = (String, u16, String, String);
type Outcome<T = Result<Value, &'static str>> = (T, Vec<(u32, u32)>, Option<Record>);

fn successful((result, progress, record): Outcome) -> Option<Outcome<Value>> {
    // A host whose free memory above the reserve cannot hold the fixture's
    // ceiling must refuse.
    if result == Err("reference_memory_insufficient") {
        if let Some((pid, port, _, leaf)) = record {
            assert_torn_down(&pid, port, &leaf);
        }
        skip("free memory above the reserve is below the fixture's ceiling; the success path did not run");
        return None;
    }
    Some((result.expect("the supervised run refused"), progress, record))
}

fn user_manager() -> bool {
    Path::new(SYSTEMD_RUN).is_file()
        && Command::new(SYSTEMD_RUN)
            .args(["--user", "--scope", "--quiet", "--collect", "--", "/bin/true"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .status().is_ok_and(|status| status.success())
}

/// MemAvailable minus the larger of 15% of MemTotal and 8 GiB or a quarter of a smaller MemTotal, read here and not
/// through the code under test.
fn free_above_reserve() -> u64 {
    let info = fs::read_to_string("/proc/meminfo").unwrap();
    let kib = |key: &str| -> u64 {
        let line = info.lines().find(|l| l.starts_with(key)).unwrap();
        line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() * 1024
    };
    let reserve = (8u64 << 30).min(kib("MemTotal:").div_ceil(4)).max((kib("MemTotal:") * 15).div_ceil(100));
    kib("MemAvailable:").saturating_sub(reserve)
}

/// Distinct (package, die, core) among this process's allowed CPUs.
fn physical_cores() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let list = status.lines().find_map(|l| l.strip_prefix("Cpus_allowed_list:")).unwrap().trim().to_owned();
    let mut cores = BTreeSet::new();
    for part in list.split(',') {
        let (lo, hi) = part.split_once('-').unwrap_or((part, part));
        for cpu in lo.parse::<u32>().unwrap()..=hi.parse::<u32>().unwrap() {
            let read = |name: &str| fs::read_to_string(format!("/sys/devices/system/cpu/cpu{cpu}/topology/{name}"))
                .map(|s| s.trim().to_owned()).unwrap_or_default();
            cores.insert((read("physical_package_id"), read("die_id"), read("core_id")));
        }
    }
    cores.len()
}

fn skip(reason: &str) {
    // Written past libtest's capture, so a passing skip is visible as one.
    let _ = writeln!(std::io::stderr(), "skip: {reason}");
}

/// Only the deadline crosses the request; the supervisor derives the rest.
fn inputs() -> ReferenceInputs {
    ReferenceInputs { deadline: Duration::from_secs(60), setting: 0, context: REFERENCE_CONTEXT, card: false }
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn private_dir(path: PathBuf) -> Dir {
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&path).unwrap();
    Dir(path)
}

fn records() -> BTreeSet<PathBuf> {
    fs::read_dir("/tmp").unwrap().filter_map(|entry| {
        let path = entry.ok()?.path();
        let name = path.file_name()?.to_str()?;
        (name.starts_with("autoference-cpu-reference-") && !name.ends_with(".map")).then_some(path)
    }).collect()
}

fn supervised(trust: Trust) -> Option<Outcome> {
    supervised_phase(trust, None)
}

#[test]
#[ignore = "requires a delegated Linux user manager and sufficient resources for a synthetic screen"]
fn cancelled_baseline_is_unscored_and_can_be_started_again() {
    let (result, _, record) = supervised_phase(Trust::Cancelled, Some(Phase::Screen))
        .expect("the fixture must run");
    let (pid, port, _, leaf) = record.expect("the baseline runtime must start");
    assert_torn_down(&pid, port, &leaf);
    let data = result.unwrap();
    assert_eq!(data["reason"], "aborted");
    assert!(data.get("score").is_none());
}

fn cancelled_plan(plan: &autoference_storage::screen_record::session::linux::CpuPlan<'_>,
    previous: &autoference_storage::screen_record::session::linux::CpuPlan<'_>,
    home: &Path, state: &Path, fixture: &Path, deadline: Instant, during_screen: bool) -> Option<Value>
{
    use autoference_core::research_selection::{Budget, Cost, Direction, Metric, ObjectiveScope};
    use autoference_storage::screen_record::open_cpu_ledger;

    let scope = ObjectiveScope { domain: "inference".into(),
        workload: "v6-cold-screen-512-64".into(),
        protocol: "native-sse-cold512-gen64-v6-evidence-log4-q8_0".into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] };
    let funds = Budget { unit: "ms".into(), total: 200_000, protected: 150_000, max_choices: 3 };
    let cancel = AtomicBool::new(false);
    let mut db = previous.open_for_comparison(home, state, deadline, &cancel).unwrap();
    let mut previous_session = previous.start(&mut db, home, scope.clone(), &funds, 201_000, 1_000).unwrap();
    let cost = Cost { unit: "ms".into(), upper: 40_000 };
    if during_screen {
        use autoference_core::research_selection::fidelity::Outcome;
        let before = records();
        let stop = AtomicBool::new(false);
        std::thread::scope(|group| {
            group.spawn(|| {
                let until = Instant::now() + Duration::from_secs(10);
                while Instant::now() < until {
                    if records().difference(&before).any(|p| fs::metadata(p).is_ok_and(|m| m.len() > 0)) {
                        stop.store(true, Ordering::Release);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                panic!("no runtime record appeared");
            });
            let baseline = &previous.configurations()[0];
            let result = previous.screen_setting(&mut previous_session, fixture, baseline, &cost, &stop);
            assert!(stop.load(Ordering::Acquire));
            assert_eq!(result, Ok(Some(Outcome::Aborted)));
        });
    }
    // Exit without finishing the session, either before launch or after a confirmed stop.
    drop(previous_session);
    drop(db);
    assert!(plan.open_for_comparison(home, home, deadline, &cancel).is_err());
    assert!(plan.open_for_comparison(home, state, deadline, &AtomicBool::new(true)).is_err());
    assert!(!home.join("cold-cpu.sqlite3").exists());
    let mut db = plan.open_for_comparison(home, state, deadline, &cancel).unwrap();
    let prior: String = db.query_row("SELECT status FROM runs WHERE id='cpu-0000000000000001'",
        [], |row| row.get(0)).unwrap();
    assert_eq!(prior, "abandoned");
    if during_screen {
        let data: String = db.query_row("SELECT data FROM experiments
            WHERE run_id='cpu-0000000000000001' AND phase='screen' AND status='interrupted'",
            [], |row| row.get(0)).unwrap();
        plan.start(&mut db, home, scope, &funds, 201_000, 1_000).unwrap().finish().unwrap();
        return Some(serde_json::from_str(&data).unwrap());
    }
    let mut session = plan.start(&mut db, home, scope, &funds, 201_000, 1_000).unwrap();
    let before = records();
    assert!(plan.screen(&mut session, fixture, &cost, 123, &AtomicBool::new(true)).is_err());
    assert_eq!(session.progress().unwrap().screens, 0);
    assert_eq!(records(), before);
    session.finish().unwrap();
    drop(db);
    let db = open_cpu_ledger(state).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='cpu-0000000000000002' AND ended IS NOT NULL", [], |row| row.get(0)).unwrap();
    assert_eq!(status, "not_run");
    let count: i64 = db.query_row("SELECT count(*) FROM experiments", [], |row| row.get(0)).unwrap();
    assert_eq!(count, 0);
    None
}

fn supervised_phase(trust: Trust, phase: Option<Phase>) -> Option<Outcome> {
    if !user_manager() {
        skip(&format!("{SYSTEMD_RUN} cannot reach a user manager"));
        return None;
    }
    // Built by `cargo test -p autoference-storage`; `--test` alone does not build examples.
    let fixture = trial_program();
    assert!(fixture.is_file(), "build {} first", fixture.display());
    // ADR-009 ancestors: the per-user runtime directory, as the existing test does.
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir())
        .unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned());
    let dir = private_dir(base.join(format!("autoference-reference-supervisor-{}-{trust:?}-{phase:?}", std::process::id())));
    let state = private_dir(dir.0.join("state"));
    fs::write(dir.0.join("model"), model()).unwrap();
    // One run at a time: they share the record directory.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _serial = SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cancel = AtomicBool::new(false);
    let deadline = Instant::now() + Duration::from_secs(60);

    // Imported from the shared cargo output directory, as the application does.
    let (offer, held) = offer_import(&fixture, &dir.0.join("runtimes"), deadline, &cancel).unwrap();
    let identity = offer.identity().to_owned();
    if trust != Trust::None {
        // Allowed here: a fixture closure, never a real runtime.
        let store = RuntimeTrustStore::open_at(&state.0.join(STORE_FILE)).unwrap();
        store.grant(Some(offer), Answer { identity: &identity, confirmed: true }).unwrap();
    }
    if trust == Trust::ExposedState {
        std::fs::set_permissions(&state.0, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let before = records();
    let model = File::open(dir.0.join("model")).unwrap();
    let state_folder = File::open(&state.0).unwrap();
    let mut progress = Vec::new();
    let handover = Handover { model: &model, runtime: &held, state: &state_folder };
    let update = |done, planned| {
        progress.push((done, planned));
        if trust == Trust::Cancelled {
            cancel.store(true, Ordering::Release);
        }
    };
    let result = if let Some(phase) = phase {
        use autoference_core::historical_learning::compatible::CpuArtifacts;
        use autoference_core::local_model::AuthorizedLocalSelection;
        use autoference_core::runtime::trust::RuntimeClosure;
        use autoference_storage::runtime_trust::MAX_RUNTIME_BYTES;

        let Some(cpus) = cpu_reserve::observe() else {
            assert!(physical_cores() < 3);
            skip("fewer than three allowed physical cores for a cold cell");
            return None;
        };
        let threads = thread_settings::candidates(cpus.physical, cpus.all.len().try_into().unwrap())[0];
        let config = serde_json::json!({"affinity":"all","threads":threads.generation,
            "threads_batch":threads.prompt,"batch":256,"ubatch":64,"gpu_layers":0,"kv_offload":false});
        let closure = RuntimeClosure::inspect(held.directory.try_clone().unwrap(), &held.executable,
            MAX_RUNTIME_BYTES, deadline, &cancel).unwrap();
        let selection = AuthorizedLocalSelection::from_open_files(true,
            vec![File::open(dir.0.join("model")).unwrap()], 1024).unwrap();
        let digest = selection.observe(deadline, &cancel).unwrap().identity.model_sha256;
        if phase == Phase::Screen {
            use autoference_storage::{reference_run::ReferenceSelection, screen_record::session::linux::CpuPlan};
            let mut selected = ReferenceSelection { model_sha256: digest.clone(), runtime_identity: identity };
            assert!(CpuPlan::observe(&selected, Handover { ..handover }, "held", deadline, &cancel).is_err());
            let plan = CpuPlan::observe(&selected, Handover { ..handover },
                "cpu-0000000000000002", deadline, &cancel).unwrap();
            assert_eq!(plan.configurations().first(), Some(&config));
            let previous = CpuPlan::observe(&selected, Handover { ..handover },
                "cpu-0000000000000001", deadline, &cancel).unwrap();
            if let Some(data) = cancelled_plan(&plan, &previous, &dir.0, &state.0, &fixture,
                deadline, trust == Trust::Cancelled)
            {
                let new = records().difference(&before).cloned().collect();
                return Some(finish_fixture(trust, state.0.join(JOURNAL_FILE), new, Ok(data), progress));
            }
            selected.runtime_identity = "a".repeat(64);
            assert!(CpuPlan::observe(&selected, Handover { ..handover }, "cpu-0000000000000003", deadline, &cancel).is_err());
        }
        let expected = CpuArtifacts {
            model_sha256: &digest, binary_sha256: closure.executable_sha256(),
            context_capacity: REFERENCE_CONTEXT.into(), kv_precision: "q8_0",
        };
        let mut refusal = None;
        let limits = inputs();
        let launch = supervised_cpu_launch(&fixture, handover, &limits, &expected, &cancel, update, &mut refusal);
        let run = launch(&config, &cpus.all, phase, deadline);
        if let Some(reason) = refusal {
            assert!(!run.cleanup_confirmed && run.report.is_none() && run.samples.is_err());
            Err(reason)
        } else {
            assert!(run.cleanup_confirmed);
            let samples = run.samples.unwrap();
            assert_eq!(samples.iter().map(ColdSample::request).collect::<Vec<_>>(), required_requests(phase));
            Ok(run.report.expect("missing terminal guard report"))
        }
    } else if matches!(trust, Trust::ChangedModel | Trust::ChangedRuntime | Trust::Granted) {
        use autoference_core::local_model::AuthorizedLocalSelection;
        let selection = AuthorizedLocalSelection::from_open_files(true,
            vec![File::open(dir.0.join("model")).unwrap()], 1024).unwrap();
        let mut selected = autoference_storage::reference_run::ReferenceSelection {
            model_sha256: selection.observe(deadline, &cancel).unwrap().identity.model_sha256,
            runtime_identity: identity,
        };
        if trust == Trust::ChangedModel { selected.model_sha256 = "a".repeat(64); }
        if trust == Trust::ChangedRuntime { selected.runtime_identity = "b".repeat(64); }
        selected.measure(&fixture, handover, &inputs(), false, &cancel, update)
    } else {
        run_supervised(&fixture, handover, &inputs(), &cancel, update)
    };
    if result == Err("reference_scope_not_delegated") {
        skip("the user manager does not delegate cpu, memory and pids");
        return None;
    }
    let new: Vec<PathBuf> = records().difference(&before).cloned().collect();
    // prepare() can reject the estimate before checking the CPU reserve, opening the journal or
    // starting a runtime. Verify that path independently of a later stop.
    let journal = state.0.join(JOURNAL_FILE);
    if matches!(trust, Trust::Granted | Trust::Cancelled | Trust::ChangedModel)
        && result == Err("reference_memory_insufficient")
    {
        // One layer, one 32-value Q8_0 block each for keys and values.
        let cache = u64::from(REFERENCE_CONTEXT) * 2 * 34;
        let required = (5 << 30) + (model.metadata().unwrap().len() + cache) * 112 / 100;
        assert!(free_above_reserve() * 91 / 100 < required, "unexpected memory refusal");
        if !journal.try_exists().unwrap() {
            assert!(new.is_empty() && progress.is_empty(), "work started after a preflight refusal");
            skip("insufficient memory before launch; runtime and cancellation were not exercised");
            return None;
        }
        // A later refusal must still leave a clean journal and no live runtime.
    }
    // Below three physical cores the Python reserve rule refuses before the
    // journal opens or a runtime starts (a hosted runner may have two cores
    // with two threads each).
    if matches!(trust, Trust::Granted | Trust::Cancelled | Trust::ChangedModel) && cpu_reserve::observe().is_none() {
        assert_eq!(result, Err("reference_cpu_reserve_unavailable"));
        assert!(new.is_empty() && !journal.try_exists().unwrap() && progress.is_empty(), "work started without a CPU reserve");
        let cores = physical_cores();
        assert!(cores < 3, "refused a CPU reserve with {cores} allowed physical cores");
        skip("fewer than three allowed physical cores");
        return None;
    }
    Some(finish_fixture(trust, journal, new, result, progress))
}

fn finish_fixture(trust: Trust, journal: PathBuf, new: Vec<PathBuf>,
    result: Result<Value, &'static str>, progress: Vec<(u32, u32)>) -> Outcome
{
    let record = match &new[..] {
        [] => None,
        [path] => {
            let text = fs::read_to_string(path).unwrap();
            let _ = fs::remove_file(path);
            let [pid, port, key, leaf] = text.split(' ').collect::<Vec<_>>()[..] else { panic!("bad record") };
            Some((pid.to_owned(), port.parse().unwrap(), key.to_owned(), leaf.to_owned()))
        }
        _ => panic!("more than one new runtime record: {new:?}"),
    };
    // The journal was created on first use and left clean, also after a
    // cancel, so a later run is not blocked on recovery.
    assert_eq!(journal.is_file(), matches!(trust, Trust::Granted | Trust::Cancelled | Trust::ChangedModel), "journal (refusal: {:?})", result.as_ref().err());
    if journal.is_file() {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = rusqlite::Connection::open_with_flags(&journal, flags).unwrap();
        let status = RuntimeJournal::open_existing(connection).unwrap().status();
        assert!(matches!(status, Ok(RecoveryStatus::Clean { .. })), "{status:?}");
    }
    (result, progress, record)
}

fn trial_program() -> PathBuf {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let release = std::env::current_exe().unwrap().starts_with(target.join("release"));
    target.join(if release { "release" } else { "debug" }).join("examples/cpu_reference_fixture")
}

/// The model and a trusted copy of the server named in the environment.
fn trial(name: &str) -> (Dir, File, ImportedRuntime, File) {
    let path = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("set {name}")));
    let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
    let dir = private_dir(base.join(format!("autoference-trial-{name}-{}", std::process::id())));
    let state = dir.0.join("state");
    std::mem::forget(private_dir(state.clone()));
    let (offer, held) = offer_import(&path("AUTOFERENCE_TRIAL_SERVER"), &dir.0.join("runtimes"),
        Instant::now() + Duration::from_secs(60), &AtomicBool::new(false)).unwrap();
    let identity = offer.identity().to_owned();
    RuntimeTrustStore::open_at(&state.join(STORE_FILE)).unwrap()
        .grant(Some(offer), Answer { identity: &identity, confirmed: true }).unwrap();
    (dir, File::open(path("AUTOFERENCE_TRIAL_MODEL")).unwrap(), held, File::open(state).unwrap())
}

/// One run on the graphics card of this computer, by hand as the comparison below.
#[test]
#[ignore = "needs an AMD card, a llama-server of the reviewed revision with Vulkan, and a model"]
fn the_graphics_card_runs_a_model() {
    let (_dir, model, runtime, state) = trial("card");
    let inputs = ReferenceInputs { deadline: Duration::from_secs(300), setting: 0, context: 4_096, card: true };
    let handover = Handover { model: &model, runtime: &runtime, state: &state };
    let result = run_supervised(&trial_program(), handover, &inputs, &AtomicBool::new(false), |_, _| ()).unwrap();
    assert_eq!(result["card"], true);
    eprintln!("{}", result["measurement"]["results"]);
}

/// A whole comparison with a real llama-server and model, run by hand:
/// `AUTOFERENCE_TRIAL_SERVER=… AUTOFERENCE_TRIAL_MODEL=… cargo test -p
/// autoference-storage --test reference_supervisor real_ -- --ignored --nocapture`.
/// It grants trust to that server in a temporary folder only.
#[test]
#[ignore = "needs a llama-server of the reviewed revision and a model"]
fn a_real_server_and_model_are_compared_saved_and_undone() {
    let (dir, model, held, state_folder) = trial("compared");
    let (fixture, cancel, context) = (trial_program(), AtomicBool::new(false), 4_096);
    let result = reference_compare::compare(Duration::from_secs(3600), GraphicsCard::find().is_some(), |setting, card, deadline| {
        let handover = Handover { model: &model, runtime: &held, state: &state_folder };
        run_comparison_step(&fixture, handover, &ReferenceInputs { deadline, setting, context, card }, &cancel, |_, _| ())
    }, |done, planned| eprintln!("{done}/{planned}")).unwrap();
    eprintln!("{result:#}");
    assert_eq!((result["schema"].as_str(), result["context"].as_u64()), (Some(reference_compare::SCHEMA), Some(context.into())));
    let mut store = ChosenSettings::open(&dir.0.join("chosen.sqlite3")).unwrap();
    let (model, runtime) = (result["model_sha256"].as_str().unwrap(), result["runtime_identity"].as_str().unwrap());
    let threads = Threads { generation: 1, prompt: 1, card: true };
    store.choose(model, runtime, context, threads).unwrap();
    assert_eq!(store.current(model, runtime, context), Ok(Some(threads)));
    assert_eq!(store.undo(model, runtime, context), Ok(None));
}
