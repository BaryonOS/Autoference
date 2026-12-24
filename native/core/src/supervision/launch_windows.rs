//! Starting the checked runtime copy on Windows (ADR-008): inside an owned job,
//! held before its first instruction, with a closed environment.
use super::StopToken;
use crate::runtime::{loopback::ApiKey, LaunchArgs};
use autoference_windows_fs::job::{HeldChild, OwnedJob};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// The whole environment: the key, and where Windows is, which its network
/// functions need. Extending it requires an ADR-008 amendment.
pub const RUNTIME_ENV: [&str; 2] = ["LLAMA_API_KEY", "SystemRoot"];

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| io::ErrorKind::Other)?;
    Ok(bytes)
}

impl ApiKey {
    /// 32 bytes from the random source of Windows.
    pub fn generate() -> io::Result<Self> {
        ApiKey::from_bytes(random()?).map_err(|_| io::ErrorKind::InvalidData.into())
    }
}

/// The random value that lets only this supervisor end its own guard.
pub fn stop_token() -> io::Result<StopToken> {
    StopToken::from_bytes(random()?).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// A random one of the same 2^14 ports as on Linux. Windows gives ports of this
/// range to other programs and keeps parts of it for itself, so only one that
/// can be opened now is taken. Not a reservation; ownership is proven after the
/// runtime listens on it.
pub fn draw_port() -> io::Result<u16> {
    for _ in 0..64 {
        let port = 49152 + (u16::from_le_bytes(random()?) & 0x3fff);
        if can_open(port) { return Ok(port); }
    }
    Err(io::ErrorKind::AddrNotAvailable.into())
}

fn can_open(port: u16) -> bool { std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok() }

/// Hold `program` in `job` with `args` from `LaunchHold::launch_args`; it runs
/// nothing until it is released. It gets no input or output, and its working
/// folder is its own: this runtime also looks there for its processor parts.
pub fn hold(job: &OwnedJob, program: &Path, key: &ApiKey, args: &LaunchArgs) -> io::Result<HeldChild> {
    let folder = program.parent().filter(|_| program.is_absolute()).ok_or(io::ErrorKind::InvalidInput)?;
    let windows = autoference_windows_fs::program::windows_folder()?;
    job.launch(Command::new(program).args(args.as_slice()).current_dir(folder)
        .env_clear().env(RUNTIME_ENV[0], key.expose_hex()).env(RUNTIME_ENV[1], windows)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_windows_fs::job::JobLimits;

    #[test]
    fn a_port_that_cannot_be_opened_is_not_drawn() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(!can_open(taken.local_addr().unwrap().port()));
        for _ in 0..64 { assert!(draw_port().unwrap() >= 49152); }
        let refused: Vec<_> = (49152..=65535).filter(|port| !can_open(*port)).collect();
        println!("{} ports of the range cannot be opened here", refused.len());
    }

    #[test]
    fn the_program_gets_only_the_named_environment_and_its_own_folder() {
        let folder = std::env::temp_dir().join(format!("autoference-launch-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let program = folder.join("runtime.exe");
        std::fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe"), &program).unwrap();
        let job = OwnedJob::create(JobLimits {
            job_commit_bytes: 256 << 20, process_commit_bytes: 256 << 20, active_processes: 1, cpu_rate: 9_000,
        }).unwrap();
        let args = LaunchArgs::unreviewed_fixture(["/d", "/c", "set>seen"].map(Into::into).into());
        let key = ApiKey::generate().unwrap();
        let held = hold(&job, &program, &key, &args).unwrap();
        assert!(job.owns(held.child()).unwrap());
        assert!(held.release().unwrap().wait().unwrap().success());
        let seen = std::fs::read_to_string(folder.join("seen")).unwrap();
        let mut names: Vec<_> = seen.lines().filter_map(|line| Some(line.split_once('=')?.0)).collect();
        names.sort();
        // The shell adds the other three itself.
        assert_eq!(names, ["COMSPEC", "LLAMA_API_KEY", "PATHEXT", "PROMPT", "SystemRoot"]);
        assert!(seen.contains(key.expose_hex()));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(hold(&job, Path::new("runtime.exe"), &key, &args).is_err());
        assert!((49152..=65535).contains(&draw_port().unwrap()));
    }
}
