//! Software-only fixtures for the gated launch in `supervision::launch`.
//! The supervisor passes the verified runtime as an already-open read-only
//! handle in the launcher's stdout slot, never as a path. The launcher waits
//! for one valid start frame, then executes exactly that handle. EOF, a short
//! frame or an invalid frame exits without exec. ADR-008: the runtime sees
//! exactly the closed environment and no key on argv. No real runtime, model,
//! cgroup, privileged setting or network.
#![cfg(target_os = "linux")]
use autoference_core::runtime::loopback::ApiKey;
use autoference_core::runtime::LaunchArgs;
use autoference_core::supervision::launch::{
    draw_port, gate, release, run_launcher, spawn_launcher, API_KEY_ENV, LAUNCH_INHERITED_DESCRIPTOR, LAUNCH_REFUSED, LIBRARY_ENV,
    LIBRARY_HANDOFF_ENV, RUNTIME_ARG0, RUNTIME_ENV, NO_CARD_ENV, CARD_ENV, CARD_HANDOFF_ENV, CARD_SELECT_ENV,
};
use autoference_core::supervision::{GuardBudget, StopToken, LAUNCHER_ROLE, START_FRAME_LEN};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CEILING: Duration = Duration::from_secs(8);
const KEY_BYTES: [u8; 32] = [0xab; 32];
const LEAK: &str = "AUTOFERENCE_TEST_LEAK_FD";
static SEQ: AtomicU64 = AtomicU64::new(0);
static COPY_AND_SPAWN: Mutex<()> = Mutex::new(());

/// Held from copying the runtime until its launcher is spawned. A test that
/// forks while another test's copy is still open for writing hands that
/// writer to its child until the child execs; the launcher's later exec of
/// the copy then fails with ETXTBSY (`EXEC_FAILED`).
fn copy_and_spawn() -> MutexGuard<'static, ()> {
    COPY_AND_SPAWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn token() -> StopToken {
    StopToken::from_bytes([9; 32]).unwrap()
}

/// The runtime records what it observed into the directory after `--`; the
/// launcher role follows `LAUNCHER_ROLE`. Both are harmless test filters.
#[test]
fn fixture_process_entry() {
    let argv: Vec<OsString> = std::env::args_os().collect();
    if argv.first().is_some_and(|arg0| arg0 == RUNTIME_ARG0) {
        let dir = PathBuf::from(&argv[argv.iter().position(|arg| arg == "--").unwrap() + 1]);
        let own = format!("/proc/{}/fd", process::id());
        let fds: Vec<String> = fs::read_dir("/proc/self/fd").unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            // The listing's own descriptor names this directory.
            .filter(|fd| fs::read_link(format!("/proc/self/fd/{fd}")).map_or(true, |link| link != Path::new(&own)))
            .collect();
        fs::write(dir.join("fds"), fds.join(",")).unwrap();
        fs::write(dir.join("image"), fs::read_link("/proc/self/exe").unwrap().as_os_str().as_encoded_bytes()).unwrap();
        fs::write(dir.join("stdin"), fs::read_link("/proc/self/fd/0").unwrap().as_os_str().as_encoded_bytes()).unwrap();
        fs::write(dir.join("environ"), fs::read("/proc/self/environ").unwrap()).unwrap();
        fs::write(dir.join("cmdline"), fs::read("/proc/self/cmdline").unwrap()).unwrap();
        fs::write(dir.join("cwd"), fs::read_link("/proc/self/cwd").unwrap().as_os_str().as_encoded_bytes()).unwrap();
        fs::write(dir.join("pid"), process::id().to_string()).unwrap();
        process::exit(0);
    }
    if let Some(at) = argv.iter().position(|arg| arg == LAUNCHER_ROLE) {
        close_inherited_descriptors();
        // Injected after sanitizing: a descriptor that would survive exec,
        // which the launcher's own check must refuse.
        let _leak = std::env::var_os(LEAK).map(|_| {
            let fd = rustix::io::dup(std::io::stderr()).unwrap();
            rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::empty()).unwrap();
            fd
        });
        process::exit(run_launcher(&argv[at + 1..], CEILING));
    }
}

/// Copy of the application's launcher-entry sanitizer (`essential/src-tauri/
/// src/main.rs`, ADR-008 descriptor rule): a CI runner may leak non-cloexec
/// descriptors into this test process.
fn close_inherited_descriptors() {
    use std::os::fd::{FromRawFd, OwnedFd, RawFd};
    let Ok(listing) = fs::read_dir("/proc/self/fd") else { return };
    let listed: Vec<RawFd> =
        listing.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect();
    for fd in listed.into_iter().filter(|&fd| fd > 2) {
        if fs::symlink_metadata(format!("/proc/self/fd/{fd}")).is_ok() {
            // SAFETY: this launcher-role process only waits for this test
            // thread (libtest's main thread is blocked joining it), `fd` is
            // listed as open, and no Rust object owns a descriptor above 2:
            // std and libtest open nothing persistent before the test body,
            // and the listing was dropped above. Dropped at once, closed once.
            drop(unsafe { OwnedFd::from_raw_fd(fd) });
        }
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

const ROLE: [&str; 5] = ["--exact", "fixture_process_entry", "--nocapture", "--", LAUNCHER_ROLE];

fn runtime_args(report: &Path, port: u16) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["--exact", "fixture_process_entry", "--"].map(OsString::from).into();
    args.push(report.into());
    args.extend(["--host", "127.0.0.1", "--port", &port.to_string()].map(OsString::from));
    args
}

enum Gate<'a> {
    Release,
    Raw(&'a [u8]),
}

/// What the runtime observed about itself, if it ran.
struct Report {
    pid: u32,
    image: String,
    stdin: String,
    environ: Vec<String>,
    cmdline: Vec<String>,
    fds: String,
    cwd: String,
}

fn nul_separated(bytes: Vec<u8>) -> Vec<String> {
    let mut items: Vec<String> =
        bytes.split(|&b| b == 0).filter(|item| !item.is_empty()).map(|item| String::from_utf8(item.to_vec()).unwrap()).collect();
    items.sort();
    items
}

fn report(dir: &Path) -> Option<Report> {
    let read = |name| fs::read_to_string(dir.join(name)).unwrap();
    let pid = fs::read_to_string(dir.join("pid")).ok()?.parse().unwrap();
    Some(Report {
        pid,
        image: read("image"),
        stdin: read("stdin"),
        environ: nul_separated(fs::read(dir.join("environ")).unwrap()),
        cmdline: fs::read(dir.join("cmdline")).unwrap().split(|&b| b == 0).filter(|a| !a.is_empty())
            .map(|a| String::from_utf8(a.to_vec()).unwrap()).collect(),
        fds: read("fds"),
        cwd: read("cwd"),
    })
}

/// Returns the launcher's exit code, the runtime's report (if it ran) and the
/// PID the supervisor spawned.
fn finish(mut child: Child, input: Gate, scratch: &Scratch) -> (i32, Option<Report>, u32) {
    let pid = child.id();
    match input {
        Gate::Release => release(&mut child, &GuardBudget::new(1000, token(), CEILING).unwrap()).unwrap(),
        Gate::Raw(bytes) => {
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(bytes).unwrap();
        }
    }
    let code = child.wait().unwrap().code().unwrap_or(-1);
    (code, report(&scratch.0), pid)
}

/// Through the supervisor helper: cleared environment, key off argv.
fn launch(input: Gate) -> (i32, Option<Report>, u32) {
    launch_pinned(input, None)
}

/// `launch`, with the runtime's library search pinned to `library`.
fn launch_pinned(input: Gate, library: Option<&File>) -> (i32, Option<Report>, u32) {
    let scratch = Scratch::new();
    let key = ApiKey::from_bytes(KEY_BYTES).unwrap();
    let role = ROLE.map(OsStr::new);
    let mut args = LaunchArgs::unreviewed_fixture(runtime_args(&scratch.0, draw_port().unwrap()));
    if let Some(directory) = library {
        args = args.with_library_directory(directory);
    }
    let serial = copy_and_spawn();
    let child = spawn_launcher(&std::env::current_exe().unwrap(), &role, opened_runtime(&scratch.0), &key, &args, Stdio::null())
        .unwrap();
    drop(serial);
    finish(child, input, &scratch)
}

/// Bypasses the helper to feed the launcher itself an arbitrary environment:
/// the harness's own, without any inherited key, plus `env`.
fn launch_with_env(env: &[(&str, &str)], extra: &[&str]) -> (i32, Option<Report>, u32) {
    let scratch = Scratch::new();
    let mut launcher = Command::new(std::env::current_exe().unwrap());
    launcher.args(ROLE).args(runtime_args(&scratch.0, 50_000)).args(extra).env_remove(API_KEY_ENV).env_remove(LEAK).envs(env.iter().copied()).stderr(Stdio::null());
    let serial = copy_and_spawn();
    let child = gate(&mut launcher, opened_runtime(&scratch.0)).spawn().unwrap();
    drop(serial);
    finish(child, Gate::Release, &scratch)
}

fn hex() -> String {
    ApiKey::from_bytes(KEY_BYTES).unwrap().expose_hex().to_owned()
}

fn closed_environment() -> Vec<String> {
    nul_separated(format!("LANG=C\0LC_ALL=C\0{API_KEY_ENV}={}\0{}={}", hex(), NO_CARD_ENV.0, NO_CARD_ENV.1).into_bytes())
}

#[test]
fn valid_frame_execs_the_unlinked_handle_in_the_same_process() {
    let (code, ran, pid) = launch(Gate::Release);
    assert_eq!(code, 0);
    let ran = ran.unwrap();
    // The runtime replaced the launcher, so it stays the supervisor's child.
    assert_eq!(ran.pid, pid);
    // The unlinked handle, not a path or this executable; stdin off the gate.
    assert!(ran.image.ends_with("/runtime (deleted)"), "{}", ran.image);
    assert_eq!(ran.stdin, "/dev/null");
    // ADR-009: not the supervisor's directory, against which an empty
    // RUNPATH element would resolve.
    assert_eq!(ran.cwd, "/");
}

#[test]
fn runtime_sees_exactly_the_closed_environment_and_no_key_on_argv() {
    let (code, ran, _) = launch(Gate::Release);
    assert_eq!(code, 0);
    let ran = ran.unwrap();
    assert_eq!(ran.environ, closed_environment());
    let names: Vec<&str> = ran.environ.iter().map(|entry| entry.split_once('=').unwrap().0).collect();
    let mut listed = RUNTIME_ENV.to_vec();
    listed.push(NO_CARD_ENV.0);
    listed.sort();
    assert_eq!(names, listed);
    assert_eq!(ran.cmdline[0], RUNTIME_ARG0);
    assert!(ran.cmdline.windows(2).any(|pair| pair[0] == "--host" && pair[1] == "127.0.0.1"));
    assert_eq!(ran.cmdline.iter().filter(|arg| *arg == "--port").count(), 1);
    assert!(!ran.cmdline.iter().any(|arg| arg.contains(&hex()) || arg.starts_with("--api-key")));
    // No descriptor beyond stdio reached the runtime.
    assert_eq!(ran.fds, "0,1,2");
}

/// ADR-009: the held closure directory reaches the runtime as its only
/// `LD_*` variable, exactly `/proc/<supervisor>/fd/N`, and nothing else.
#[test]
fn a_pinned_runtime_sees_only_its_held_directory_as_library_path() {
    let directory = File::open(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (code, ran, _) = launch_pinned(Gate::Release, Some(&directory));
    assert_eq!(code, 0);
    let pinned = format!("{LIBRARY_ENV}=/proc/{}/fd/{}", process::id(), std::os::fd::AsRawFd::as_raw_fd(&directory));
    let mut expected = closed_environment();
    expected.push(pinned);
    expected.sort();
    assert_eq!(ran.unwrap().environ, expected);
}

/// ADR-008, graphics card: exactly the listed names more, and only for four hex digits.
#[test]
fn a_card_adds_only_the_listed_names_and_a_malformed_one_refuses() {
    let (code, ran, _) = launch_with_env(&[(API_KEY_ENV, &hex()), (CARD_HANDOFF_ENV, "7550")], &[]);
    assert_eq!(code, 0);
    let mut expected = closed_environment();
    expected.retain(|entry| !entry.starts_with(NO_CARD_ENV.0));
    expected.extend(CARD_ENV.map(|(name, value)| format!("{name}={value}")));
    expected.push(format!("{CARD_SELECT_ENV}=1002:7550!"));
    expected.sort();
    assert_eq!(ran.unwrap().environ, expected);
    for card in ["", "755", "7550!", "ABCD"] {
        let (code, ran, _) = launch_with_env(&[(API_KEY_ENV, &hex()), (CARD_HANDOFF_ENV, card)], &[]);
        assert_eq!((code, ran.is_none()), (LAUNCH_REFUSED, true), "{card}");
    }
}

/// A handed-off library path that is not the parent's `/proc/<pid>/fd/N`
/// refuses before exec.
#[test]
fn a_foreign_library_path_refuses_before_exec() {
    for path in ["/tmp", "/proc/1/fd/3", "/proc/self/fd/3"] {
        let (code, ran, _) = launch_with_env(&[(API_KEY_ENV, &hex()), (LIBRARY_HANDOFF_ENV, path)], &[]);
        assert_eq!((code, ran.is_none()), (LAUNCH_REFUSED, true), "{path}");
    }
}

#[test]
fn launcher_passes_only_listed_names_from_a_polluted_environment() {
    let key = hex();
    let env = [
        (API_KEY_ENV, key.as_str()),
        // The launcher fixes the locale itself; these must not pass through.
        ("LANG", "de_DE.UTF-8"),
        ("LC_ALL", "en_US.UTF-8"),
        ("HOME", "/nonexistent"),
        ("PATH", "/usr/bin"),
        ("LLAMA_ARG_PORT", "1"),
        ("LLAMA_ARG_API_KEY_FILE", "/nonexistent"),
        ("LD_BIND_NOW", "1"),
    ];
    // The harness's own environment is inherited as well.
    let (code, ran, _) = launch_with_env(&env, &[]);
    assert_eq!(code, 0);
    assert_eq!(ran.unwrap().environ, closed_environment());
}

#[test]
fn missing_malformed_or_exposed_key_refuses_after_a_valid_frame() {
    let upper = hex().to_uppercase();
    let short = &hex()[..62];
    let key = hex();
    for (env, extra) in [
        (vec![("LANG", "C")], vec![]),
        (vec![(API_KEY_ENV, upper.as_str())], vec![]),
        (vec![(API_KEY_ENV, short)], vec![]),
        (vec![(API_KEY_ENV, "")], vec![]),
        (vec![(API_KEY_ENV, key.as_str())], vec![key.as_str()]),
    ] {
        let (code, ran, _) = launch_with_env(&env, &extra);
        assert_eq!((code, ran.is_some()), (LAUNCH_REFUSED, false), "{:?}", env.iter().map(|(n, _)| n).collect::<Vec<_>>());
    }
}

#[test]
fn an_inherited_descriptor_without_close_on_exec_refuses() {
    let key = hex();
    let (code, ran, _) = launch_with_env(&[(API_KEY_ENV, key.as_str()), (LEAK, "1")], &[]);
    assert_eq!((code, ran.is_some()), (LAUNCH_INHERITED_DESCRIPTOR, false));
    // Control: the same launch without the leaked descriptor runs.
    let (code, ran, _) = launch_with_env(&[(API_KEY_ENV, key.as_str())], &[]);
    assert_eq!((code, ran.is_some()), (0, true));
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
        assert_eq!((code, ran.is_some()), (LAUNCH_REFUSED, false), "input {input:?}");
    }
}
