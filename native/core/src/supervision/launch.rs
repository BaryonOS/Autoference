//! R03.2: gated launch of an already-open, verified runtime handle (Linux).
//! The supervisor spawns a launcher whose stdin is the gate and whose stdout
//! slot carries the runtime handle. The launcher waits for one valid
//! start frame, then executes that handle in place, so the runtime keeps the
//! supervisor's direct child PID. The runtime is never reopened by path.
//! EOF, a short frame or an invalid frame exits without exec; bytes after
//! the first frame are discarded with the gate.
//! Limits: the descriptor pins the inode, not its bytes, so a writer can
//! still change them between digest verification and exec; recheck the
//! observed runtime after launch or pass a sealed copy. Dynamic libraries
//! load by path and a `#!` script cannot be executed this way. The
//! supervisor must spawn with a clean descriptor table: the launcher cannot
//! close inherited descriptors above 2 (that needs `unsafe`, forbidden here).
//! The binary's launcher entry closes them first (ADR-008 descriptor rule);
//! this module then verifies: every descriptor above 2 other than its own
//! runtime duplicate must be close-on-exec per `/proc/self/fdinfo`, or it
//! refuses with `LAUNCH_INHERITED_DESCRIPTOR`; an unreadable table also does.
//! A supervisor that re-enables SIGPIPE receives a signal instead of an
//! error from `release`.
//! ADR-008 decisions 2, 3 and 6: the Linux adapter draws the per-run key and
//! port from the kernel CSPRNG; the key reaches the runtime only as
//! `LLAMA_API_KEY` in a closed environment, never on argv. Other platforms
//! have no adapter and refuse.
use super::{GuardBudget, START_FRAME_LEN};
pub use super::{LAUNCH_INHERITED_DESCRIPTOR, LAUNCH_REFUSED};
use crate::runtime::loopback::ApiKey;
use crate::runtime::LaunchArgs;
use rustix::io::Errno;
use rustix::rand::{getrandom, GetRandomFlags};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The kernel refused to execute the verified handle.
pub const EXEC_FAILED: i32 = 5;
/// Fixed `argv[0]` of the runtime; no caller-supplied program name.
pub const RUNTIME_ARG0: &str = "autoference-runtime";
/// ADR-008 decision 2: the runtime reads its key from this name only.
pub const API_KEY_ENV: &str = "LLAMA_API_KEY";
/// ADR-008 decision 3: the closed runtime environment. A run adds
/// `NO_CARD_ENV`, or on a graphics card `CARD_ENV` and `CARD_SELECT_ENV`. Extending it requires an ADR-008 amendment, an entry here and
/// a negative test in which the runtime finds exactly the listed names.
pub const RUNTIME_ENV: [&str; 3] = [API_KEY_ENV, "LANG", "LC_ALL"];
/// ADR-009: the one `LD_*` variable the runtime may receive, exactly the
/// held closure directory as `/proc/<supervisor>/fd/N`.
pub const LIBRARY_ENV: &str = "LD_LIBRARY_PATH";
/// Carries that value to the launcher under a name its own loader ignores,
/// so the launcher (the application) never searches the runtime directory.
pub const LIBRARY_HANDOFF_ENV: &str = "AUTOFERENCE_RUNTIME_LIBRARY_PATH";
/// Without a card no graphics driver is loaded: AI software built for one
/// asks for the drivers even then, and theirs move threads to other processors.
pub const NO_CARD_ENV: (&str, &str) = ("VK_LOADER_DRIVERS_DISABLE", "*");
/// ADR-008, graphics card: only AMD's own driver, no cache of compiled
/// programs in the user's folder, and only the card named in `CARD_SELECT_ENV`.
pub const CARD_ENV: [(&str, &str); 2] = [("MESA_SHADER_CACHE_DISABLE", "true"), ("VK_LOADER_DRIVERS_SELECT", "radeon*")];
pub const CARD_SELECT_ENV: &str = "MESA_VK_DEVICE_SELECT";
/// Carries the card's product number to the launcher, as four hex digits.
pub const CARD_HANDOFF_ENV: &str = "AUTOFERENCE_RUNTIME_CARD";
const LOCALE: &str = "C";
/// ADR-008 decision 1: candidate ports, drawn uniformly, never reserved.
pub const RUNTIME_PORTS: RangeInclusive<u16> = 49152..=65535;
// The range holds exactly 2^14 ports, so a 14-bit mask is uniform.
const PORT_MASK: u16 = 0x3fff;
const _: () = assert!(*RUNTIME_PORTS.end() - *RUNTIME_PORTS.start() == PORT_MASK);
/// Provisional upper bound on a start frame the application's launcher role
/// accepts; the supervisor's own budget stays authoritative. Not owner-set.
pub const LAUNCHER_CEILING: Duration = Duration::from_secs(60 * 60);

/// Supervisor side: the launcher's stdin becomes the gate and its stdout
/// carries the verified runtime handle. Stderr stays the caller's choice.
pub fn gate(launcher: &mut Command, runtime: File) -> &mut Command {
    launcher.stdin(Stdio::piped()).stdout(Stdio::from(runtime))
}

/// Supervisor side: open the gate exactly once, then close it.
pub fn release(child: &mut Child, budget: &GuardBudget) -> io::Result<()> {
    let mut stdin = child.stdin.take().ok_or(io::ErrorKind::NotConnected)?;
    stdin.write_all(&budget.start_frame())
}

/// Carries no argument or key bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpawnError {
    /// An argument starts with `--api-key` or contains the key.
    KeyOnArgv,
    /// Not exactly one `--host 127.0.0.1`.
    Host,
    /// Not exactly one `--port P` with P canonical and in `RUNTIME_PORTS`.
    Port,
    /// The launcher program is not named by an absolute path.
    RelativeProgram,
    /// The library path is not this process's `/proc/<pid>/fd/N`.
    LibraryPath,
    Io(io::ErrorKind),
}

/// Supervisor side, ADR-008 decisions 2 and 3: spawn the gated launcher
/// `program role.. args..` (absolute `program`) with a cleared environment
/// holding only `RUNTIME_ENV` (the key, `LANG=C`, `LC_ALL=C`), in `/`. `args` come
/// from `LaunchHold::launch_args` and are still checked: the plan's
/// `--host 127.0.0.1`, one `--port P`, nothing of the key. Returns the child
/// only: the command, whose `Debug` would show its environment, never leaves
/// this function.
pub fn spawn_launcher(
    program: &Path,
    role: &[&OsStr],
    runtime: File,
    key: &ApiKey,
    args: &LaunchArgs,
    stderr: Stdio,
) -> Result<Child, SpawnError> {
    if !program.is_absolute() {
        return Err(SpawnError::RelativeProgram);
    }
    let library = args.library_path();
    if library.is_some_and(|path| !is_handle_path(path, std::process::id())) {
        return Err(SpawnError::LibraryPath);
    }
    let card = args.card();
    let args = args.as_slice();
    let mut argv = role.iter().copied().chain(args.iter().map(OsString::as_os_str));
    if argv.any(|arg| arg.as_encoded_bytes().starts_with(b"--api-key") || carries_key(arg, key.expose_hex().as_bytes())) {
        return Err(SpawnError::KeyOnArgv);
    }
    if sole_value(args, "--host") != Some(OsStr::new("127.0.0.1")) {
        return Err(SpawnError::Host);
    }
    let text = sole_value(args, "--port").and_then(OsStr::to_str);
    let port = text.and_then(|text| text.parse::<u16>().ok());
    if !port.is_some_and(|port| RUNTIME_PORTS.contains(&port) && Some(port.to_string().as_str()) == text) {
        return Err(SpawnError::Port);
    }
    let mut launcher = Command::new(program);
    // ADR-009: the runtime inherits `/`, not this process's directory, which an
    // empty RUNPATH element would make a library search directory.
    launcher.current_dir("/").args(role).args(args).env_clear().envs(closed_environment(OsStr::new(key.expose_hex()), None)).stderr(stderr);
    if let Some(path) = library {
        launcher.env(LIBRARY_HANDOFF_ENV, path);
    }
    if let Some(product) = card {
        launcher.env(CARD_HANDOFF_ENV, format!("{product:04x}"));
    }
    gate(&mut launcher, runtime).spawn().map_err(|error| SpawnError::Io(error.kind()))
}

/// The value after the only argument starting with `flag`, which must be
/// exactly `flag` (no `--flag=value` spelling).
fn sole_value<'a>(args: &'a [OsString], flag: &str) -> Option<&'a OsStr> {
    let mut hits = args.iter().enumerate().filter(|(_, arg)| arg.as_encoded_bytes().starts_with(flag.as_bytes()));
    match (hits.next(), hits.next()) {
        (Some((at, arg)), None) if arg == flag => args.get(at + 1).map(OsString::as_os_str),
        _ => None,
    }
}

/// The whole runtime environment: the key, the fixed locale and, if the
/// closure has a directory, `LD_LIBRARY_PATH` naming only that directory.
fn closed_environment<'a>(key: &'a OsStr, library: Option<&'a OsStr>) -> Vec<(&'static str, &'a OsStr)> {
    let [api_key, lang, lc_all] = RUNTIME_ENV;
    let mut environment = vec![(api_key, key), (lang, OsStr::new(LOCALE)), (lc_all, OsStr::new(LOCALE))];
    environment.extend(library.map(|path| (LIBRARY_ENV, path)));
    environment
}

/// The graphics library shows only the AMD card with this product number. It
/// shows every card when none matches; the mapping check then refuses.
fn card_select(product: &str) -> Option<String> {
    let hex = product.len() == 4 && product.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| format!("1002:{product}!"))
}

/// Exactly `/proc/<pid>/fd/<descriptor>`.
fn is_handle_path(path: &OsStr, pid: u32) -> bool {
    let fd = path.as_encoded_bytes().strip_prefix(format!("/proc/{pid}/fd/").as_bytes());
    fd.is_some_and(|fd| (1..=10).contains(&fd.len()) && fd.iter().all(u8::is_ascii_digit))
}

/// True only if every listed descriptor above 2, except `runtime`, carries
/// O_CLOEXEC in its fdinfo `flags:` (octal). Any read or parse error is false.
/// Checked while the listing is open, so its own (close-on-exec) descriptor
/// is checked too.
fn inherits_only_cloexec(runtime: RawFd) -> bool {
    const O_CLOEXEC: u32 = 0o2_000_000;
    let Ok(listing) = std::fs::read_dir("/proc/self/fd") else { return false };
    for entry in listing {
        let Some(fd) = entry.ok().and_then(|entry| entry.file_name().to_str()?.parse::<RawFd>().ok()) else {
            return false;
        };
        if (0..=2).contains(&fd) || fd == runtime {
            continue;
        }
        let flags = std::fs::read_to_string(format!("/proc/self/fdinfo/{fd}")).ok().and_then(|info| {
            info.lines().find_map(|line| line.strip_prefix("flags:")).and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        });
        if !flags.is_some_and(|flags| flags & O_CLOEXEC != 0) {
            return false;
        }
    }
    true
}

fn carries_key(arg: &OsStr, key: &[u8]) -> bool {
    arg.as_encoded_bytes().windows(key.len()).any(|window| window == key)
}

fn is_key_hex(value: &OsStr) -> bool {
    let bytes = value.as_encoded_bytes();
    bytes.len() == 64 && bytes.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Launcher side: returns only on refusal or exec failure. After a valid
/// start frame, a missing or malformed `LLAMA_API_KEY` (not 64 lowercase hex
/// characters), a `LIBRARY_HANDOFF_ENV` other than `/proc/<parent>/fd/N`,
/// an argument carrying the key, or an inherited descriptor above 2 without
/// close-on-exec refuses. The runtime gets a cleared environment with only
/// this `LLAMA_API_KEY`, the fixed `LANG=C`, `LC_ALL=C`, the handed-off
/// value as `LD_LIBRARY_PATH` if any, `CARD_ENV` and `CARD_SELECT_ENV` with a
/// valid `CARD_HANDOFF_ENV`, and exactly `args`. The key is never
/// printed.
pub fn run_launcher<I, S>(args: I, ceiling: Duration) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut frame = [0; START_FRAME_LEN];
    if io::stdin().read_exact(&mut frame).is_err() || GuardBudget::decode(&frame, ceiling).is_err() {
        return LAUNCH_REFUSED;
    }
    let Some(key) = std::env::var_os(API_KEY_ENV).filter(|key| is_key_hex(key)) else {
        return LAUNCH_REFUSED;
    };
    let library = std::env::var_os(LIBRARY_HANDOFF_ENV);
    let parent = rustix::process::Pid::as_raw(rustix::process::getppid()).unsigned_abs();
    if library.as_ref().is_some_and(|path| !is_handle_path(path, parent)) {
        return LAUNCH_REFUSED;
    }
    let card = match std::env::var_os(CARD_HANDOFF_ENV) {
        None => None,
        Some(value) => match value.to_str().and_then(card_select) {
            Some(select) => Some(select),
            None => return LAUNCH_REFUSED,
        },
    };
    let args: Vec<S> = args.into_iter().collect();
    if args.iter().any(|arg| carries_key(arg.as_ref(), key.as_encoded_bytes())) {
        return LAUNCH_REFUSED;
    }
    // Move the handle off fd 1 before stdout is replaced below.
    let Ok(runtime) = rustix::io::fcntl_dupfd_cloexec(io::stdout(), 3) else {
        return LAUNCH_REFUSED;
    };
    if !inherits_only_cloexec(runtime.as_raw_fd()) {
        return LAUNCH_INHERITED_DESCRIPTOR;
    }
    let Ok(null) = File::options().read(true).write(true).open("/dev/null") else {
        return LAUNCH_REFUSED;
    };
    // The runtime keeps neither the gate pipe nor the handle slot.
    if rustix::stdio::dup2_stdin(&null).is_err() || rustix::stdio::dup2_stdout(&null).is_err() {
        return LAUNCH_REFUSED;
    }
    // A close-on-exec target works for ELF images: the kernel opens it
    // before closing descriptors.
    let mut command = Command::new(format!("/proc/self/fd/{}", runtime.as_raw_fd()));
    command.arg0(RUNTIME_ARG0).args(args).env_clear().envs(closed_environment(&key, library.as_deref()));
    match card {
        Some(select) => command.envs(CARD_ENV).env(CARD_SELECT_ENV, select),
        None => command.env(NO_CARD_ENV.0, NO_CARD_ENV.1),
    };
    let _error = command.exec();
    EXEC_FAILED
}

impl ApiKey {
    /// ADR-008 decision 2, Linux adapter: 32 bytes from the kernel CSPRNG.
    pub fn generate() -> io::Result<Self> {
        key_from(|bytes| getrandom(bytes, GetRandomFlags::NONBLOCK))
    }
}

/// ADR-008 decision 1, Linux adapter: a uniform candidate from `RUNTIME_PORTS`.
/// A draw, not a reservation; ownership is proven after the runtime binds.
pub fn draw_port() -> io::Result<u16> {
    port_from(|bytes| getrandom(bytes, GetRandomFlags::NONBLOCK))
}

/// ADR-008 decision 4(a), Linux adapter: whether this process's direct child
/// `pid` is still running. Never reaps (`WNOWAIT`), so the child's sole waiter
/// keeps its status. An exited but unreaped child (a zombie), a PID that is
/// not our child and any error read as not running; never a `/proc` check.
pub fn child_running(pid: u32) -> bool {
    use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return false;
    };
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    matches!(waitid(WaitId::Pid(pid), options), Ok(None))
}

// An unavailable or unseeded source, or a short read, fails closed without
// fallback or retry (as `prepare::name_from_entropy`).
fn fill<const N: usize>(source: impl FnOnce(&mut [u8]) -> Result<usize, Errno>) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    match source(&mut bytes) {
        Ok(count) if count == N => Ok(bytes),
        _ => Err(io::ErrorKind::Other.into()),
    }
}

fn key_from(source: impl FnOnce(&mut [u8]) -> Result<usize, Errno>) -> io::Result<ApiKey> {
    ApiKey::from_bytes(fill(source)?).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn port_from(source: impl FnOnce(&mut [u8]) -> Result<usize, Errno>) -> io::Result<u16> {
    Ok(*RUNTIME_PORTS.start() + (u16::from_le_bytes(fill(source)?) & PORT_MASK))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exited_unreaped_child_is_not_running_and_stays_unreaped() {
        let mut child = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let pid = child.id();
        assert!(child_running(pid));
        drop(child.stdin.take());
        let zombie = || {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .is_ok_and(|stat| stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z')))
        };
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !zombie() {
            assert!(std::time::Instant::now() < end, "child did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!child_running(pid));
        assert!(zombie(), "the probe must not reap");
        assert!(child.try_wait().unwrap().is_some());
        // Reaped: no longer our child.
        assert!(!child_running(pid));
        assert!(!child_running(0));
    }

    fn bytes(value: &'static [u8]) -> impl FnOnce(&mut [u8]) -> Result<usize, Errno> {
        move |out| {
            let count = value.len().min(out.len());
            out[..count].copy_from_slice(&value[..count]);
            Ok(count)
        }
    }

    #[test]
    fn port_draw_covers_exactly_the_dynamic_range() {
        assert_eq!(port_from(bytes(&[0, 0])).unwrap(), 49152);
        assert_eq!(port_from(bytes(&[0xff, 0xff])).unwrap(), 65535);
        assert_eq!(port_from(bytes(&[0xff, 0x3f])).unwrap(), 65535);
        assert_eq!(port_from(bytes(&[0, 0x40])).unwrap(), 49152);
        assert!(port_from(bytes(&[1])).is_err());
        assert!(port_from(|_| Err(Errno::AGAIN)).is_err());
        for _ in 0..1000 {
            assert!(RUNTIME_PORTS.contains(&draw_port().unwrap()));
        }
    }

    #[test]
    fn generated_keys_are_64_lowercase_hex_and_fail_closed() {
        let key = ApiKey::generate().unwrap();
        assert!(is_key_hex(OsStr::new(key.expose_hex())));
        assert_ne!(key.expose_hex(), ApiKey::generate().unwrap().expose_hex());
        assert!(key_from(bytes(&[7; 31])).is_err());
        assert!(key_from(bytes(&[0; 32])).is_err());
        assert!(key_from(|_| Err(Errno::AGAIN)).is_err());
        assert_eq!(key_from(bytes(&[0xab; 32])).unwrap().expose_hex(), "ab".repeat(32));
    }

    #[test]
    fn key_shape_is_exactly_64_lowercase_hex() {
        assert!(is_key_hex(OsStr::new(&"0a".repeat(32))));
        for bad in ["0A".repeat(32), "0a".repeat(31), "0a".repeat(33), format!("{}g", "0".repeat(63)), String::new()] {
            assert!(!is_key_hex(OsStr::new(&bad)), "{bad}");
        }
    }

    #[test]
    fn spawn_refuses_key_host_and_port_violations_before_any_process() {
        let key = ApiKey::from_bytes([0xab; 32]).unwrap();
        let hex = "ab".repeat(32);
        let args = |list: &[&str]| LaunchArgs::unreviewed_fixture(list.iter().map(OsString::from).collect());
        let spawn_at = |program: &str, role: &[&OsStr], list: &[&str]| {
            spawn_launcher(Path::new(program), role, File::open("/dev/null").unwrap(), &key, &args(list), Stdio::null())
                .map(|_| ())
        };
        let spawn = |role: &[&OsStr], list: &[&str]| spawn_at("/nonexistent", role, list);
        let base = ["--host", "127.0.0.1", "--port", "50000"];
        let with = |extra: &[&'static str]| [&base[..], extra].concat();
        let embedded = format!("x{hex}");
        for extra in [&["--api-key", "x"][..], &["--api-key-file"], &[embedded.as_str()]] {
            let mut list = base.to_vec();
            list.extend_from_slice(extra);
            assert_eq!(spawn(&[], &list), Err(SpawnError::KeyOnArgv));
        }
        assert_eq!(spawn(&[OsStr::new(&hex)], &base), Err(SpawnError::KeyOnArgv));
        assert_eq!(spawn(&[], &["--port", "50000"]), Err(SpawnError::Host));
        assert_eq!(spawn(&[], &["--host", "0.0.0.0", "--port", "50000"]), Err(SpawnError::Host));
        assert_eq!(spawn(&[], &["--host=127.0.0.1", "--port", "50000"]), Err(SpawnError::Host));
        assert_eq!(spawn(&[], &with(&["--host", "127.0.0.1"])), Err(SpawnError::Host));
        for port in ["49151", "0", "65536", "+50000", "050000", ""] {
            assert_eq!(spawn(&[], &["--host", "127.0.0.1", "--port", port]), Err(SpawnError::Port), "{port}");
        }
        assert_eq!(spawn(&[], &["--host", "127.0.0.1"]), Err(SpawnError::Port));
        assert_eq!(spawn(&[], &with(&["--port", "50001"])), Err(SpawnError::Port));
        // A program found through PATH or the working directory is refused.
        for program in ["nonexistent", "./nonexistent", ""] {
            assert_eq!(spawn_at(program, &[], &base), Err(SpawnError::RelativeProgram), "{program}");
        }
        // Only a valid argv reaches the spawn itself.
        assert_eq!(spawn(&[], &base), Err(SpawnError::Io(io::ErrorKind::NotFound)));
    }

    #[test]
    fn the_card_is_named_by_four_hex_digits_only() {
        assert_eq!(card_select("7550").as_deref(), Some("1002:7550!"));
        for wrong in ["", "755", "75500", "755G", "75A0", "0x75", "75!\0"] {
            assert_eq!(card_select(wrong), None, "{wrong}");
        }
    }
}
