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
use autoference_core::hardware::{cpu_reserve, graphics_card::GraphicsCard};
use autoference_core::runtime::{import::ImportedRuntime, REFERENCE_CONTEXT};
use autoference_core::supervision::user_scope::SYSTEMD_RUN;
use autoference_core::thread_settings::Threads;
use autoference_storage::chosen_settings::ChosenSettings;
use autoference_storage::reference_compare;
use autoference_storage::reference_run::{run_supervised, Handover, ReferenceInputs, JOURNAL_FILE};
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
    /// Imported but never granted: `Unverified`.
    None,
    /// Granted, then cancelled at the first progress report.
    Cancelled,
    /// Granted, but the trust store's folder can be opened by others.
    ExposedState,
}

#[test]
fn an_imported_trusted_runtime_runs_once_in_a_delegated_user_scope_and_is_torn_down() {
    let Some(run) = supervised(Trust::Granted) else { return };
    let (result, progress, record) = run;
    let shown = format!("{result:?}");
    // A host whose free memory above the reserve (max(8 GiB, 15%)) cannot hold
    // the fixture's ceiling, such as a 16 GiB hosted runner, must refuse.
    if result == Err("reference_memory_insufficient") {
        // Checked independently, so a regression that refuses every host fails.
        let free = free_above_reserve();
        assert!(free < 8 << 30, "refused for memory with {free} bytes free above the reserve");
        if let Some((pid, port, _, leaf)) = record {
            assert_torn_down(&pid, port, &leaf);
        }
        skip("free memory above the reserve is below the fixture's ceiling; the success path did not run");
        return;
    }
    let value = result.expect("the supervised run refused");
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
type Outcome = (Result<Value, &'static str>, Vec<(u32, u32)>, Option<Record>);

fn user_manager() -> bool {
    Path::new(SYSTEMD_RUN).is_file()
        && Command::new(SYSTEMD_RUN)
            .args(["--user", "--scope", "--quiet", "--collect", "--", "/bin/true"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .status().is_ok_and(|status| status.success())
}

/// MemAvailable minus max(8 GiB, 15% of MemTotal), read here and not
/// through the code under test.
fn free_above_reserve() -> u64 {
    let info = fs::read_to_string("/proc/meminfo").unwrap();
    let kib = |key: &str| -> u64 {
        let line = info.lines().find(|l| l.starts_with(key)).unwrap();
        line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() * 1024
    };
    let reserve = (8u64 << 30).max((kib("MemTotal:") * 15).div_ceil(100));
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

/// The dense GGUF header of `cpu_reference_delegated.rs`; no tensor data.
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
    if !user_manager() {
        skip(&format!("{SYSTEMD_RUN} cannot reach a user manager"));
        return None;
    }
    // Built by `cargo test -p autoference-storage`; `--test` alone does not build examples.
    let fixture = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap()
        .join(if cfg!(debug_assertions) { "debug" } else { "release" }).join("examples/cpu_reference_fixture");
    assert!(fixture.is_file(), "build {} first", fixture.display());
    // ADR-009 ancestors: the per-user runtime directory, as the existing test does.
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir())
        .unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned());
    let dir = private_dir(base.join(format!("autoference-reference-supervisor-{}-{trust:?}", std::process::id())));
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
    let result = run_supervised(
        &fixture,
        Handover { model: &model, runtime: &held, state: &state_folder },
        &inputs(),
        &cancel,
        |done, planned| {
            progress.push((done, planned));
            if trust == Trust::Cancelled {
                cancel.store(true, Ordering::Release);
            }
        },
    );
    if result == Err("reference_scope_not_delegated") {
        skip("the user manager does not delegate cpu, memory and pids");
        return None;
    }
    let new: Vec<PathBuf> = records().difference(&before).cloned().collect();
    // Below three physical cores the Python reserve rule refuses before the
    // journal opens or a runtime starts (a hosted runner may have two cores
    // with two threads each).
    if matches!(trust, Trust::Granted | Trust::Cancelled) && cpu_reserve::observe().is_none() {
        assert_eq!(result, Err("reference_cpu_reserve_unavailable"));
        assert!(new.is_empty() && !state.0.join(JOURNAL_FILE).exists(), "work started without a CPU reserve");
        let cores = physical_cores();
        assert!(cores < 3, "refused a CPU reserve with {cores} allowed physical cores");
        skip("fewer than three allowed physical cores");
        return None;
    }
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
    let journal = state.0.join(JOURNAL_FILE);
    assert_eq!(journal.is_file(), matches!(trust, Trust::Granted | Trust::Cancelled), "journal");
    if journal.is_file() {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = rusqlite::Connection::open_with_flags(&journal, flags).unwrap();
        let status = RuntimeJournal::open_existing(connection).unwrap().status();
        assert!(matches!(status, Ok(RecoveryStatus::Clean { .. })), "{status:?}");
    }
    Some((result, progress, record))
}

fn trial_program() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap()
        .join(if cfg!(debug_assertions) { "debug" } else { "release" }).join("examples/cpu_reference_fixture")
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
        run_supervised(&fixture, handover, &ReferenceInputs { deadline, setting, context, card }, &cancel, |_, _| ())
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
