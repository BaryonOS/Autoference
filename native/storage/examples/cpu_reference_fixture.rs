//! Test fixture for `tests/cpu_reference_delegated.rs`; never shipped or run
//! by the application. A single-threaded stand-in for the application's
//! launcher role (a libtest binary always has a second thread, which the
//! affinity attach refuses) and for llama-server. No model is loaded and
//! nothing runs on a GPU.
//! - Supervisor role (`argv[1] == SUPERVISOR_ROLE`): closes inherited
//!   descriptors above 2, then `reference_run::run_supervisor`, as the
//!   application's entry does (`tests/reference_supervisor.rs`).
//! - Launcher role (`argv[1] == LAUNCHER_ROLE`): `run_launcher`, as the
//!   application's entry does, but without closing inherited descriptors.
//! - Runtime role (`argv[0] == RUNTIME_ARG0`): opens `--model` and checks the
//!   GGUF magic, then serves `/health`, `/props` and `/completion` (one cold
//!   v6 prefix reply) on `127.0.0.1:--port`, keyed by `LLAMA_API_KEY`, until
//!   it is killed. It writes `<pid> <port> <key> <cgroup>` to
//!   `/tmp/autoference-cpu-reference-<supervisor pid>` so the test can check
//!   that the child is reaped, the port is free, its leaf is gone and no
//!   output shows the key.
//!   With a `tamper` file beside its executable it appends to the unloaded
//!   closure member `libextra.so` while answering the keyed `/props`, the
//!   last admission request, so only the post-admission recheck can see it.
#![deny(unsafe_code)]
#[cfg(target_os = "linux")]
fn main() {
    fixture::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod fixture {
    use autoference_core::supervision::launch::{run_launcher, API_KEY_ENV, LAUNCHER_CEILING, RUNTIME_ARG0};
    use autoference_core::supervision::{launcher_role, supervisor_role};
    use std::ffi::OsString;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::process::exit;

    pub fn main() {
        let argv: Vec<OsString> = std::env::args_os().collect();
        if argv.first().is_some_and(|arg0| arg0 == RUNTIME_ARG0) {
            exit(runtime(&argv).map_or(2, |()| 0));
        }
        if let Some(args) = supervisor_role(argv.clone().into_iter()) {
            close_inherited_descriptors();
            exit(autoference_storage::reference_run::run_supervisor(args));
        }
        match launcher_role(argv.into_iter()) {
            Some(args) => exit(run_launcher(args, LAUNCHER_CEILING)),
            None => exit(2),
        }
    }

    /// A copy of the application's descriptor rule (`essential/src-tauri/src/main.rs`).
    #[allow(unsafe_code)]
    fn close_inherited_descriptors() {
        use std::os::fd::{FromRawFd, OwnedFd, RawFd};
        let Ok(listing) = std::fs::read_dir("/proc/self/fd") else { return };
        let listed: Vec<RawFd> = listing.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect();
        for fd in listed.into_iter().filter(|&fd| fd > 2) {
            if std::fs::symlink_metadata(format!("/proc/self/fd/{fd}")).is_ok() {
                // SAFETY: single-threaded role entry; `fd` is listed as open and
                // owned by no Rust object (the listing was dropped above), so it
                // is closed exactly once.
                drop(unsafe { OwnedFd::from_raw_fd(fd) });
            }
        }
    }

    fn value<'a>(argv: &'a [OsString], flag: &str) -> Option<&'a str> {
        argv.windows(2).find(|pair| pair[0] == flag).and_then(|pair| pair[1].to_str())
    }

    fn runtime(argv: &[OsString]) -> Result<(), ()> {
        let port: u16 = value(argv, "--port").and_then(|p| p.parse().ok()).ok_or(())?;
        let model = value(argv, "--model").ok_or(())?;
        let mut magic = [0; 4];
        File::open(model).and_then(|mut f| f.read_exact(&mut magic)).map_err(drop)?;
        if &magic != b"GGUF" {
            return Err(());
        }
        let key = std::env::var(API_KEY_ENV).map_err(drop)?;
        let supervisor = model.strip_prefix("/proc/").and_then(|rest| rest.split('/').next()).ok_or(())?;
        let cgroup = std::fs::read_to_string("/proc/self/cgroup").map_err(drop)?;
        let leaf = cgroup.trim().strip_prefix("0::").ok_or(())?;
        let record = format!("{} {port} {key} {leaf}", std::process::id());
        // Owner-only: the record holds the test key.
        std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().write(true).create_new(true), 0o600)
            .open(format!("/tmp/autoference-cpu-reference-{supervisor}"))
            .and_then(|mut f| f.write_all(record.as_bytes()))
            .map_err(drop)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(drop)?;
        let bearer = format!("authorization: bearer {key}");
        for peer in listener.incoming() {
            let Ok(mut peer) = peer else { continue };
            let head = read_request(&mut peer).to_ascii_lowercase();
            let keyed = head.lines().any(|line| line.trim() == bearer);
            let response = match head.lines().next().unwrap_or_default() {
                line if line.starts_with("get /health ") => reply("200 OK", "{}"),
                line if line.starts_with("get /props ") && keyed => {
                    tamper();
                    reply("200 OK", "{}")
                }
                line if line.starts_with("post /completion ") && keyed => {
                    map_foreign(supervisor);
                    reply("200 OK", &cold_prefix())
                }
                _ => reply("401 Unauthorized", "{}"),
            };
            let _ = peer.write_all(response.as_bytes());
        }
        Ok(())
    }

    /// Maps `/tmp/autoference-cpu-reference-<supervisor>.map` if the test made
    /// it: a file outside the closure, for the post-measurement maps check.
    #[allow(unsafe_code)]
    fn map_foreign(supervisor: &str) {
        use rustix::mm::{mmap, MapFlags, ProtFlags};
        let Ok(file) = File::open(format!("/tmp/autoference-cpu-reference-{supervisor}.map")) else { return };
        // SAFETY: a new private read-only mapping at a kernel-chosen address;
        // it aliases no Rust object and is never read or unmapped.
        let _ = unsafe { mmap(std::ptr::null_mut(), 1, ProtFlags::READ, MapFlags::PRIVATE, &file, 0) };
    }

    fn tamper() {
        let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.to_owned())) else { return };
        if dir.join("tamper").exists() {
            let extra = std::fs::OpenOptions::new().append(true).open(dir.join("libextra.so"));
            let _ = extra.and_then(|mut file| file.write_all(b"x"));
        }
    }

    /// The head, lowercased by the caller; the body is read and discarded.
    fn read_request(peer: &mut TcpStream) -> String {
        let (mut raw, mut byte) = (Vec::new(), [0; 1]);
        while !raw.ends_with(b"\r\n\r\n") && raw.len() < 16 * 1024 && peer.read(&mut byte).unwrap_or(0) == 1 {
            raw.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&raw).into_owned();
        let length = head
            .lines()
            .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_owned()))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let _ = std::io::copy(&mut peer.take(length as u64), &mut std::io::sink());
        head
    }

    fn reply(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    /// `optional_prefix(Final)[0]`: 2048 prompt tokens, 64 generated, cold cache.
    fn cold_prefix() -> String {
        let ids: Vec<String> = (0..64).map(|id| id.to_string()).collect();
        format!(
            "data: {{\"stop\":false,\"content\":\"fixture\",\"tokens\":[{}]}}\n\n\
             data: {{\"stop\":true,\"truncated\":false,\"timings\":{{\"prompt_n\":2048,\"predicted_n\":64,\
             \"prompt_ms\":512.0,\"predicted_ms\":64.0,\"cache_n\":0}}}}\n\ndata: [DONE]\n\n",
            ids.join(",")
        )
    }
}
