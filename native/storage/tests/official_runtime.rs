//! The official llama.cpp download, from Autoference's own copy. The package
//! workflow fetches it, checks its digest and runs this on a clean Ubuntu.
#![cfg(target_os = "linux")]
#[path = "support/loadable.rs"]
mod loadable;
use autoference_storage::runtime_trust::offer_import;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
#[ignore = "needs AUTOFERENCE_OFFICIAL_SERVER, the llama-server of the unpacked official download"]
fn the_official_download_starts_from_the_imported_copy() {
    let server = PathBuf::from(std::env::var_os("AUTOFERENCE_OFFICIAL_SERVER").expect("set AUTOFERENCE_OFFICIAL_SERVER"));
    let base = std::env::var_os("XDG_RUNTIME_DIR").or(std::env::var_os("HOME")).unwrap();
    let folder = PathBuf::from(base).join(format!("autoference-official-{}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
    let runtimes = folder.join("runtimes");
    offer_import(&server, &runtimes, Instant::now() + Duration::from_secs(60), &Default::default()).unwrap();
    let copy = std::fs::read_dir(&runtimes).unwrap().next().unwrap().unwrap().path();
    let model = folder.join("tiny.gguf");
    std::fs::write(&model, loadable::model(64)).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = Command::new(copy.join("llama-server")).arg("--model").arg(&model)
        .args(["--device", "none", "--host", "127.0.0.1", "--port", &port.to_string(), "--no-webui", "--ctx-size", "64"])
        .env_clear().current_dir("/").stdin(Stdio::null()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    // Healthy only after the model is loaded, which needs a processor backend.
    let healthy = loop {
        if child.try_wait().unwrap().is_some() || Instant::now() > end {
            break false;
        }
        let mut answer = String::new();
        if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            let _ = stream.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let _ = stream.read_to_string(&mut answer);
        }
        if answer.starts_with("HTTP/1.1 200") {
            break true;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = child.kill();
    let _ = child.wait();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(healthy, "the copy did not load a model");
}
