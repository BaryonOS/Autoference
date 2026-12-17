//! Software-only fixtures for the gated launch in `supervision::launch`.
//! The supervisor passes the verified runtime as an already-open read-only
//! handle in the launcher's stdout slot, never as a path. The launcher waits
//! for one valid start frame, then executes exactly that handle. EOF, a short
//! frame or an invalid frame exits without exec. No real runtime, model,
//! cgroup, privileged setting or network.
#![cfg(target_os = "linux")]
use autoference_core::supervision::launch::{gate, release, run_launcher, LAUNCH_REFUSED, RUNTIME_ARG0};
use autoference_core::supervision::{GuardBudget, StopToken, START_FRAME_LEN};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ROLE: &str = "AUTOFERENCE_TEST_LAUNCH_ROLE";
const MARKER: &str = "AUTOFERENCE_TEST_LAUNCH_MARKER";
const CEILING: Duration = Duration::from_secs(8);
static SEQ: AtomicU64 = AtomicU64::new(0);

fn token() -> StopToken {
    StopToken::from_bytes([9; 32]).unwrap()
}

#[test]
fn fixture_process_entry() {
    let mut args = std::env::args();
    if args.next().as_deref() == Some(RUNTIME_ARG0) {
        // Prove this is the unlinked handle, not a path or this executable,
        // with an empty environment and stdin detached from the gate.
        let image = fs::read_link("/proc/self/exe").unwrap();
        let stdin = fs::read_link("/proc/self/fd/0").unwrap();
        if !image.to_string_lossy().ends_with("/runtime (deleted)")
            || std::env::vars_os().next().is_some()
            || stdin != Path::new("/dev/null")
        {
            process::exit(6);
        }
        // The marker path is the last (harmless, never matching) test filter.
        fs::write(args.next_back().unwrap(), process::id().to_string()).unwrap();
        process::exit(0);
    }
    if std::env::var_os(ROLE).is_some() {
        let marker = std::env::var_os(MARKER).unwrap();
        let args = [OsString::from("--exact"), "fixture_process_entry".into(), marker];
        process::exit(run_launcher(args, CEILING));
    }
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        // Cargo's per-target directory, since a system temp dir may be noexec.
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "autoference-gated-launch-{}-{}-{}",
            process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Copy this test executable as the stand-in runtime, open it read-only, then
/// unlink the path so only the open handle can name it.
fn opened_runtime(dir: &Path) -> File {
    let path = dir.join("runtime");
    fs::copy(std::env::current_exe().unwrap(), &path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o500)).unwrap();
    let file = File::open(&path).unwrap();
    fs::remove_file(&path).unwrap();
    file
}

/// Returns the launcher's exit code, the PID the runtime recorded (if it ran)
/// and the PID the supervisor spawned.
enum Gate<'a> {
    Release,
    Raw(&'a [u8]),
}

fn launch(input: Gate) -> (i32, Option<u32>, u32) {
    let scratch = Scratch::new();
    let marker = scratch.0.join("ran");
    let mut launcher = Command::new(std::env::current_exe().unwrap());
    launcher
        .args(["--exact", "fixture_process_entry", "--nocapture"])
        .env(ROLE, "launcher")
        .env(MARKER, &marker)
        .stderr(Stdio::null());
    let mut child = gate(&mut launcher, opened_runtime(&scratch.0)).spawn().unwrap();
    let pid = child.id();
    match input {
        Gate::Release => release(&mut child, &GuardBudget::new(1000, token(), CEILING).unwrap()).unwrap(),
        Gate::Raw(bytes) => {
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(bytes).unwrap();
        }
    }
    let code = child.wait().unwrap().code().unwrap_or(-1);
    let ran = fs::read_to_string(&marker).ok().map(|pid| pid.parse().unwrap());
    (code, ran, pid)
}

#[test]
fn valid_frame_execs_the_unlinked_handle_in_the_same_process() {
    let (code, ran, pid) = launch(Gate::Release);
    assert_eq!(code, 0);
    // The runtime replaced the launcher, so it stays the supervisor's child.
    assert_eq!(ran, Some(pid));
}

#[test]
fn eof_short_and_invalid_frames_never_exec() {
    let frame = GuardBudget::new(1000, token(), CEILING).unwrap().start_frame();
    let mut corrupt = frame;
    corrupt[0] ^= 0xff;
    // Valid under a longer ceiling, refused under the launcher's.
    let over = GuardBudget::new(20_000, token(), Duration::from_secs(30)).unwrap().start_frame();
    for input in [&[][..], &frame[..START_FRAME_LEN - 1], &corrupt[..], &over[..]] {
        let (code, ran, _) = launch(Gate::Raw(input));
        assert_eq!((code, ran), (LAUNCH_REFUSED, None), "input {input:?}");
    }
}
