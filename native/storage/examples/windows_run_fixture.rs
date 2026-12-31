//! Test fixture for `tests/windows_run.rs`; never shipped. In the supervisor
//! role it is the application on a computer described by the files `power` and
//! `memory` beside it. Otherwise it is the runtime: it notes its port beside the
//! model and answers, or with a file `hang` there never finishes a completion.
#![forbid(unsafe_code)]
#[cfg(windows)]
#[path = "fixture_server/mod.rs"]
mod server;

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use autoference_core::supervision::supervisor_role;
    use autoference_storage::reference_run::{run_supervisor_on, Computer};
    use autoference_windows_fs::readings::{Memory, Processors};
    use std::path::Path;

    fn beside(name: &str) -> String {
        let program = std::env::current_exe().unwrap();
        std::fs::read_to_string(program.with_file_name(name)).unwrap_or_default()
    }
    if supervisor_role(std::env::args_os()).is_some() {
        std::process::exit(run_supervisor_on(&Computer {
            folder: || Some(std::env::current_exe().ok()?.parent()?.parent()?.join("state")),
            on_mains: || match beside("power").as_str() {
                "mains" => Some(true),
                "battery" => Some(false),
                "crash" => std::process::abort(),
                _ => None,
            },
            memory: || Some(match beside("memory").as_str() {
                "low" => Memory { total: 64 << 30, available: 1 << 30 },
                "16" => Memory { total: 16 << 30, available: 12 << 30 },
                "16-low" => Memory { total: 16 << 30, available: (4 << 30) - 1 },
                _ => Memory { total: 64 << 30, available: 40 << 30 },
            }),
            processors: || Some(Processors { allowed: 0xff, cores: vec![0b11, 0b1100, 0b11_0000, 0b1100_0000], caches: vec![0xff] }),
        }));
    }
    let argv: Vec<String> = std::env::args().collect();
    let value = |flag: &str| argv.windows(2).find(|pair| pair[0] == flag).map(|pair| pair[1].clone()).unwrap();
    let model = value("--model");
    let port: u16 = value("--port").parse().unwrap();
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).unwrap();
    std::fs::write(Path::new(&model).with_file_name("port"), port.to_string()).unwrap();
    let hang = Path::new(&model).with_file_name("hang");
    let _ = server::serve(&listener, &std::env::var("LLAMA_API_KEY").unwrap(), || {}, || while hang.exists() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    });
}
