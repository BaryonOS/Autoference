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
//! close inherited descriptors above 2. `spawn_launcher` relies on every
//! descriptor of the supervisor being close-on-exec (std opens them so);
//! closing the rest needs `pre_exec`, which is `unsafe` and forbidden here.
//! A supervisor that re-enables SIGPIPE receives a signal instead of an
//! error from `release`.
//! ADR-008 decisions 2, 3 and 6: the Linux adapter draws the per-run key and
//! port from the kernel CSPRNG; the key reaches the runtime only as
//! `LLAMA_API_KEY` in a closed environment, never on argv. Other platforms
//! have no adapter and refuse.
use super::{GuardBudget, START_FRAME_LEN};
pub use super::LAUNCH_REFUSED;
use crate::runtime::loopback::ApiKey;
use rustix::io::Errno;
use rustix::rand::{getrandom, GetRandomFlags};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::os::fd::AsRawFd;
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
/// ADR-008 decision 3: the closed runtime environment for the CPU-only
/// projection. Extending it requires an ADR-008 amendment, an entry here and
/// a negative test in which the runtime finds exactly the listed names.
pub const RUNTIME_ENV: [&str; 3] = [API_KEY_ENV, "LANG", "LC_ALL"];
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
    Io(io::ErrorKind),
}

/// Supervisor side, ADR-008 decisions 2 and 3: spawn the gated launcher
/// `program role.. args..` with a cleared environment holding only
/// `RUNTIME_ENV` (the key, `LANG=C`, `LC_ALL=C`). `args` are the runtime's
/// arguments; they must carry the plan's `--host 127.0.0.1` and `--port P`
/// and nothing of the key. Returns the child only: the command, whose
/// `Debug` would show its environment, never leaves this function.
pub fn spawn_launcher(
    program: &Path,
    role: &[&OsStr],
    runtime: File,
    key: &ApiKey,
    args: &[OsString],
    stderr: Stdio,
) -> Result<Child, SpawnError> {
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
    launcher.args(role).args(args).env_clear().stderr(stderr);
    for (name, value) in RUNTIME_ENV.into_iter().zip([key.expose_hex(), LOCALE, LOCALE]) {
        launcher.env(name, value);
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

fn carries_key(arg: &OsStr, key: &[u8]) -> bool {
    arg.as_encoded_bytes().windows(key.len()).any(|window| window == key)
}

fn is_key_hex(value: &OsStr) -> bool {
    let bytes = value.as_encoded_bytes();
    bytes.len() == 64 && bytes.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Launcher side: returns only on refusal or exec failure. After a valid
/// start frame, a missing or malformed `LLAMA_API_KEY` (not 64 lowercase hex
/// characters) or an argument carrying the key refuses. The runtime gets a
/// cleared environment holding only the `RUNTIME_ENV` names present here,
/// and exactly `args`. The key is never printed.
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
    let args: Vec<S> = args.into_iter().collect();
    if args.iter().any(|arg| carries_key(arg.as_ref(), key.as_encoded_bytes())) {
        return LAUNCH_REFUSED;
    }
    // Move the handle off fd 1 before stdout is replaced below.
    let Ok(runtime) = rustix::io::fcntl_dupfd_cloexec(io::stdout(), 3) else {
        return LAUNCH_REFUSED;
    };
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
    command.arg0(RUNTIME_ARG0).args(args).env_clear();
    for name in RUNTIME_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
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
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let spawn = |role: &[&OsStr], list: &[&str]| {
            spawn_launcher(Path::new("/nonexistent"), role, File::open("/dev/null").unwrap(), &key, &args(list), Stdio::null())
                .map(|_| ())
        };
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
        // Only a valid argv reaches the spawn itself.
        assert_eq!(spawn(&[], &base), Err(SpawnError::Io(io::ErrorKind::NotFound)));
    }
}
