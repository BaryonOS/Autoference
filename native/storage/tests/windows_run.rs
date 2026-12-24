//! One supervised run on Windows with a stand-in for llama-server, and for each
//! limit that it really ends the runtime (`reference_run/windows.rs`).
#![cfg(windows)]
#![forbid(unsafe_code)]
mod support;
#[path = "support/loadable.rs"]
mod loadable;
use autoference_core::runtime::{import::{open_fixed, ImportedRuntime}, trust::{private_folder, private_folder_at}, REFERENCE_CONTEXT};
use autoference_storage::reference_run::{run_supervised, Handover, ReferenceInputs};
use autoference_storage::reference_compare::cooled;
use autoference_storage::run_limits::{LEAST_REST, RECORD_FILE, RUN};
use autoference_storage::runtime_trust::{offer_import, Answer, RuntimeTrustStore, STORE_FILE};
use autoference_windows_fs::{program::path_of, readings::uptime};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PROGRAM: &str = "windows_run_fixture.exe";

struct Trial { root: PathBuf, runtime: PathBuf, program: &'static str, cancel: AtomicBool }

impl Trial {
    fn new(name: &str, trusted: bool) -> Self { Self::of(name, trusted, None, &support::model()) }

    /// With `server`, that program is measured instead of the stand-in.
    fn of(name: &str, trusted: bool, server: Option<&Path>, model: &[u8]) -> Self {
        // Built by `cargo test -p autoference-storage`; `--test` alone does not build examples.
        let built = std::env::current_exe().unwrap().ancestors().map(|folder| folder.join("examples").join(PROGRAM))
            .find(|built| built.is_file()).expect("the stand-in program is not built");
        let root = std::env::temp_dir().join(format!("autoference-run-{name}-{}", std::process::id()));
        let (_, root) = private_folder_at(&root).unwrap();
        for folder in ["app", "model"] { fs::create_dir(root.join(folder)).unwrap(); }
        fs::copy(&built, root.join("app").join(PROGRAM)).unwrap();
        fs::write(root.join("model").join("model.gguf"), model).unwrap();
        let (cancel, deadline) = (AtomicBool::new(false), Instant::now() + Duration::from_secs(120));
        let (_, state) = private_folder_at(&root.join("state")).unwrap();
        let (offer, copy) = offer_import(server.unwrap_or(&root.join("app").join(PROGRAM)), &state.join("runtimes"), deadline, &cancel).unwrap();
        let runtime = path_of(&copy.directory).unwrap();
        if trusted {
            // Allowed here: a fixture, never a real runtime.
            let identity = offer.identity().to_owned();
            RuntimeTrustStore::open_at(&state.join(STORE_FILE)).unwrap()
                .grant(Some(offer), Answer { identity: &identity, confirmed: true }).unwrap();
        }
        let program = if server.is_some() { "llama-server.exe" } else { PROGRAM };
        let trial = Self { root, runtime, program, cancel };
        trial.app("power", "mains");
        trial
    }

    fn app(&self, name: &str, text: &str) { fs::write(self.root.join("app").join(name), text).unwrap(); }
    fn hang(&self) { fs::write(self.root.join("model").join("hang"), "").unwrap(); }
    fn port(&self) -> Option<u16> { fs::read_to_string(self.root.join("model").join("port")).ok()?.parse().ok() }

    fn run(&self) -> (Result<Value, &'static str>, Vec<(u32, u32)>) {
        let mut progress = Vec::new();
        let inputs = ReferenceInputs { deadline: Duration::from_secs(60 * 60), setting: 0, context: REFERENCE_CONTEXT, card: false };
        // As the application holds them, and only during the run.
        let model = File::open(self.root.join("model").join("model.gguf")).unwrap();
        let runtime = ImportedRuntime {
            directory: private_folder(&self.runtime).unwrap(), executable: open_fixed(&self.runtime.join(self.program)).unwrap(),
        };
        let state = private_folder(&self.root.join("state")).unwrap();
        let result = run_supervised(&self.root.join("app").join(PROGRAM), Handover { model: &model, runtime: &runtime, state: &state },
            &inputs, &self.cancel, |done, planned| progress.push((done, planned)));
        (result, progress)
    }

    /// Runs with a runtime that never finishes, and does `then` once it
    /// listens. Returns the answer and how long that took afterwards.
    fn run_until(&self, then: impl Fn(&Self) + Sync) -> (Result<Value, &'static str>, Duration) {
        self.hang();
        std::thread::scope(|threads| {
            let changed = threads.spawn(|| {
                let until = Instant::now() + Duration::from_secs(60);
                while self.port().is_none() && Instant::now() < until { std::thread::sleep(Duration::from_millis(20)); }
                assert!(self.port().is_some(), "the runtime did not start");
                // Well into the first completion.
                std::thread::sleep(Duration::from_secs(2));
                then(self);
                Instant::now()
            });
            let (result, _) = self.run();
            let ended = Instant::now();
            (result, ended.saturating_duration_since(changed.join().unwrap()))
        })
    }

    /// Windows does not let anyone delete a running program.
    fn assert_ended(&self) {
        let port = self.port().expect("the runtime did not start");
        let until = Instant::now() + Duration::from_secs(5);
        while fs::remove_file(self.runtime.join(self.program)).is_err() {
            assert!(Instant::now() < until, "the runtime still runs");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok(), "port still held");
    }

    fn record(&self) -> Option<Value> {
        serde_json::from_str(&fs::read_to_string(self.root.join("state").join(RECORD_FILE)).ok()?).ok()
    }
}

impl Drop for Trial {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
}

#[test]
fn a_trusted_copy_is_measured_and_the_next_run_waits_for_its_rest() {
    let trial = Trial::new("whole", true);
    let (result, progress) = trial.run();
    let value = result.unwrap();
    assert_eq!((&value["placement"], &value["isolation_weaker"]), (&json!("rate"), &json!(true)));
    assert_eq!(value["measurement"]["protocol"]["repetitions"], 2);
    assert!(progress.windows(2).all(|p| p[0].0 <= p[1].0) && progress.last() == Some(&(272, 272)), "{progress:?}");
    let shown = value.to_string().to_lowercase();
    assert!(!shown.contains(r":\\") && !shown.contains("temp"), "a path reached the result");
    assert_eq!(trial.run().0, Err("reference_resting"));
    // A comparison waits for that rest and then goes on.
    let start = Instant::now();
    let again = cooled(|| trial.run().0, |pause| { std::thread::sleep(pause); true });
    assert_eq!(again.unwrap()["model_sha256"], value["model_sha256"]);
    assert!(start.elapsed() >= LEAST_REST - Duration::from_secs(5), "{:?}", start.elapsed());
    trial.assert_ended();
}

#[test]
fn two_minutes_end_the_run_however_long_was_asked() {
    let trial = Trial::new("time", true);
    trial.hang();
    let start = Instant::now();
    assert_eq!(trial.run().0, Err("reference_two_minutes"));
    let took = start.elapsed();
    assert!(took >= RUN - Duration::from_secs(1) && took < RUN + Duration::from_secs(5), "{took:?}");
    assert!(trial.record().unwrap()["run_ms"].as_u64().unwrap() >= 115_000);
    assert_eq!(trial.run().0, Err("reference_resting"));
    trial.assert_ended();
}

#[test]
fn losing_mains_power_or_no_longer_knowing_it_ends_the_run() {
    for power in ["battery", "unknown"] {
        let trial = Trial::new(power, true);
        let (result, took) = trial.run_until(|trial| trial.app("power", power));
        assert_eq!(result, Err("reference_not_on_mains"), "{power}");
        assert!(took < Duration::from_secs(5), "{power}: {took:?}");
        trial.assert_ended();
    }
}

#[test]
fn memory_below_the_reserve_ends_the_run() {
    let trial = Trial::new("memory", true);
    let (result, took) = trial.run_until(|trial| trial.app("memory", "low"));
    assert_eq!(result, Err("reference_memory_insufficient"));
    assert!(took < Duration::from_secs(5), "{took:?}");
    trial.assert_ended();
}

#[test]
fn a_cancel_ends_the_run() {
    let trial = Trial::new("cancel", true);
    let (result, took) = trial.run_until(|trial| trial.cancel.store(true, Ordering::Release));
    assert_eq!(result, Err("reference_cancelled"));
    assert!(took < Duration::from_secs(5), "{took:?}");
    // Also while the next run would still rest.
    assert_eq!(trial.run().0, Err("reference_cancelled"));
    trial.assert_ended();
}

#[test]
fn a_second_copy_of_the_application_starts_nothing() {
    let trial = Trial::new("second", true);
    let (result, _) = trial.run_until(|trial| {
        assert_eq!(trial.run().0, Err("reference_busy"));
        trial.cancel.store(true, Ordering::Release);
    });
    assert_eq!(result, Err("reference_cancelled"));
    trial.assert_ended();
}

#[test]
fn a_supervisor_that_breaks_down_takes_the_runtime_with_it_and_counts_in_full() {
    let trial = Trial::new("crash", true);
    let (result, _) = trial.run_until(|trial| trial.app("power", "crash"));
    assert_eq!(result, Err("reference_supervisor_failed"));
    trial.assert_ended();
    assert_eq!(trial.record().unwrap()["run_ms"], json!(RUN.as_millis() as u64));
}

#[test]
fn nothing_starts_without_mains_power_trust_or_time_left() {
    for power in ["battery", "unknown"] {
        let trial = Trial::new(&format!("start-{power}"), true);
        trial.app("power", power);
        assert_eq!(trial.run().0, Err("reference_not_on_mains"));
        assert!(trial.port().is_none() && trial.record().is_none(), "{power}");
    }
    let trial = Trial::new("untrusted", false);
    assert_eq!(trial.run().0, Err("reference_runtime_untrusted"));
    assert!(trial.port().is_none());
    let trial = Trial::new("total", true);
    let ended = (uptime() - Duration::from_secs(40)).as_millis() as u64;
    let used = json!({"ended_ms": ended, "run_ms": 1_000, "total_ms": 29 * 60 * 1_000}).to_string();
    fs::write(Path::new(&trial.root).join("state").join(RECORD_FILE), used).unwrap();
    assert_eq!(trial.run().0, Err("reference_total_used"));
    assert!(trial.port().is_none());
}

#[test]
#[ignore = "needs AUTOFERENCE_OFFICIAL_SERVER, the llama-server.exe of the unpacked official download"]
fn the_official_server_is_measured() {
    let server = PathBuf::from(std::env::var_os("AUTOFERENCE_OFFICIAL_SERVER").expect("set AUTOFERENCE_OFFICIAL_SERVER"));
    let trial = Trial::of("official", true, Some(&server), &loadable::model(REFERENCE_CONTEXT));
    let (result, progress) = trial.run();
    println!("{progress:?} {result:?}");
    println!("DIAG supervisor {:?}", fs::read_to_string(trial.root.join("state").join("diagnose.txt")));
    println!("DIAG args {:?}", fs::read_to_string(trial.root.join("state").join("args.txt")));
    println!("DIAG said {:?}", fs::read_to_string(trial.runtime.parent().unwrap().join("said.txt")));
    if result.is_err() { diagnose(&trial); }
    assert_eq!(result.unwrap()["placement"], json!("rate"));
}

// Temporary: what the server itself says, with and without the options.
fn diagnose(trial: &Trial) {
    let model = trial.root.join("model").join("model.gguf");
    let all = "--ctx-size 524288 --parallel 1 --threads 2 --threads-batch 2 --batch-size 2048 --ubatch-size 512 --device none --cache-type-k f16 --cache-type-v f16 --no-context-shift --no-repack --lazy-mode auto --flash-attn off --cache-ram 0 --fit off --spec-type none --no-webui --gpu-layers 0 --load-mode mmap --no-kv-offload --no-op-offload";
    for (name, options) in [("all", all), ("few", "--ctx-size 4096 --device none")] {
        let log = trial.root.join(format!("{name}.log"));
        let mut child = std::process::Command::new(trial.runtime.join(trial.program)).args(["--host", "127.0.0.1", "--port", "48123", "--model"]).arg(&model)
            .args(options.split(' ')).current_dir(&trial.runtime).env_clear().env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
            .env("LLAMA_API_KEY", "x").stdin(std::process::Stdio::null()).stdout(File::create(&log).unwrap()).stderr(File::create(log.with_extension("err")).unwrap()).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(12));
        println!("DIAG {name}: ended {:?}", child.try_wait().unwrap());
        let _ = child.kill(); let _ = child.wait();
        for file in [log.clone(), log.with_extension("err")] {
            for line in String::from_utf8_lossy(&fs::read(file).unwrap()).lines().rev().take(25).collect::<Vec<_>>().into_iter().rev() { println!("DIAG {name}| {line}"); }
        }
    }
}
