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
//! close inherited descriptors above 2. A supervisor that re-enables SIGPIPE
//! receives a signal instead of an error from `release`.
use super::{GuardBudget, START_FRAME_LEN};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The launcher refused before exec (EOF, short or invalid frame, setup).
pub const LAUNCH_REFUSED: i32 = 4;
/// The kernel refused to execute the verified handle.
pub const EXEC_FAILED: i32 = 5;
/// Fixed `argv[0]` of the runtime; no caller-supplied program name.
pub const RUNTIME_ARG0: &str = "autoference-runtime";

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

/// Launcher side: returns only on refusal or exec failure. The runtime gets
/// a cleared environment and exactly `args`.
pub fn run_launcher<I, S>(args: I, ceiling: Duration) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut frame = [0; START_FRAME_LEN];
    if io::stdin().read_exact(&mut frame).is_err() || GuardBudget::decode(&frame, ceiling).is_err() {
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
    let _error = Command::new(format!("/proc/self/fd/{}", runtime.as_raw_fd()))
        .arg0(RUNTIME_ARG0)
        .args(args)
        .env_clear()
        .exec();
    EXEC_FAILED
}
