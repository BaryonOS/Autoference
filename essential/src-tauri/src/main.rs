#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use autoference_core::supervision::launcher_role;

fn main() {
    // ADR-008 launcher role, selected only by argv[1] (no IPC or renderer
    // command reaches it). Dispatched before any Tauri, plugin or thread
    // initialisation, so the gated launcher stays single-threaded until exec.
    if let Some(args) = launcher_role(std::env::args_os()) {
        std::process::exit(launch(args));
    }
    autoference_essential_lib::run();
}

#[cfg(target_os = "linux")]
fn launch(args: Vec<std::ffi::OsString>) -> i32 {
    use autoference_core::supervision::launch::{run_launcher, LAUNCHER_CEILING};
    run_launcher(args, LAUNCHER_CEILING)
}

/// No verified launch adapter on this platform (ADR-008 decision 6).
#[cfg(not(target_os = "linux"))]
fn launch(_args: Vec<std::ffi::OsString>) -> i32 {
    autoference_core::supervision::LAUNCH_REFUSED
}
