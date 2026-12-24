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
//!   GGUF magic, then serves `/health`, `/props`, `/tokenize` (fixed IDs, only
//!   for the v6 prompt text with special tokens) and `/completion` (the
//!   Python-generated cold, populate or warm prefix reply of
//!   `o03_1_repetition_vectors.json`, only for the first 2048 of those IDs)
//!   on `127.0.0.1:--port`, keyed by `LLAMA_API_KEY`, until it is killed. It writes `<pid> <port> <key> <cgroup>` to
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
    use autoference_core::supervision::{launch::{run_launcher, API_KEY_ENV, RUNTIME_ARG0}, LAUNCHER_CEILING};
    use autoference_core::supervision::{launcher_role, supervisor_role};
    use autoference_core::v6_workload::prompt_text;
    use serde_json::{json, Value};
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
            // Test fixture only: never shipped, so it runs the chain with launch switched on.
            exit(autoference_storage::reference_run::run_supervisor(args, true));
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
        let tokens: Vec<i64> = (0..2100).map(|i| 3 * i + 1).collect();
        let vectors: Value = serde_json::from_str(VECTORS).map_err(drop)?;
        for peer in listener.incoming() {
            let Ok(mut peer) = peer else { continue };
            let (head, body) = read_request(&mut peer);
            let head = head.to_ascii_lowercase();
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            let keyed = head.lines().any(|line| line.trim() == bearer);
            let response = match head.lines().next().unwrap_or_default() {
                line if line.starts_with("get /health ") => reply("200 OK", "{}"),
                line if line.starts_with("get /props ") && keyed => {
                    tamper();
                    reply("200 OK", "{}")
                }
                line if line.starts_with("post /tokenize ") && keyed => {
                    if body == json!({"content": prompt_text(2048), "add_special": true}) {
                        reply("200 OK", &json!({"tokens": tokens}).to_string())
                    } else {
                        reply("400 Bad Request", "{}")
                    }
                }
                line if line.starts_with("post /completion ") && keyed => {
                    map_foreign(supervisor);
                    match (body["prompt"] == json!(tokens[..2048]), body["n_predict"].as_u64(), body["cache_prompt"].as_bool()) {
                        (true, Some(8), Some(true)) => reply("200 OK", &step(&vectors, "populate")),
                        (true, Some(64), Some(true)) => reply("200 OK", &step(&vectors, "warm")),
                        (true, Some(64), Some(false)) => reply("200 OK", &step(&vectors, "cold")),
                        _ => reply("400 Bad Request", "{}"),
                    }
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

    /// The head, lowercased by the caller, and the body.
    fn read_request(peer: &mut TcpStream) -> (String, Vec<u8>) {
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
        let mut body = Vec::new();
        let _ = peer.take(length.min(1 << 20) as u64).read_to_end(&mut body);
        (head, body)
    }

    fn reply(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    const VECTORS: &str = include_str!("../../contracts/tests/fixtures/o03_1_repetition_vectors.json");

    /// The first repetition's Python-generated SSE body for `phase`.
    fn step(vectors: &Value, phase: &str) -> String {
        let steps = vectors["steps"].as_array().into_iter().flatten();
        steps.filter(|s| s["phase"] == phase).find_map(|s| s["body"].as_str()).unwrap_or_default().to_owned()
    }
}
