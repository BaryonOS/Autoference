#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use autoference_core::supervision::{launcher_role, supervisor_role};

fn main() {
    // ADR-008 launcher role, selected only by argv[1] (no IPC or renderer
    // command reaches it). Dispatched before any Tauri, plugin or thread
    // initialisation, so the gated launcher stays single-threaded until exec.
    if let Some(args) = launcher_role(std::env::args_os()) {
        std::process::exit(launch(args));
    }
    // The reference supervisor, started by this application through
    // `systemd-run --user --scope`; it opens the handed-over descriptors itself.
    if let Some(args) = supervisor_role(std::env::args_os()) {
        std::process::exit(supervise(args));
    }
    autoference_essential_lib::run();
}

#[cfg(target_os = "linux")]
fn supervise(args: Vec<std::ffi::OsString>) -> i32 {
    close_inherited_descriptors();
    autoference_storage::reference_run::run_supervisor(args, autoference_core::INFERENCE_ENABLED)
}

#[cfg(not(target_os = "linux"))]
fn supervise(_: Vec<std::ffi::OsString>) -> i32 {
    1
}

#[cfg(target_os = "linux")]
fn launch(args: Vec<std::ffi::OsString>) -> i32 {
    use autoference_core::supervision::{launch::run_launcher, LAUNCHER_CEILING};
    close_inherited_descriptors();
    run_launcher(args, LAUNCHER_CEILING)
}

/// ADR-008 descriptor rule: close every inherited descriptor above 2 so none
/// reaches the runtime; `run_launcher` then verifies the table. A copy lives
/// in core's `tests/gated_launch.rs` fixture entry.
#[cfg(target_os = "linux")]
fn close_inherited_descriptors() {
    use std::os::fd::{FromRawFd, OwnedFd, RawFd};
    // Collecting drops the listing, so its own descriptor is closed below.
    let Ok(listing) = std::fs::read_dir("/proc/self/fd") else { return };
    let listed: Vec<RawFd> =
        listing.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect();
    for fd in listed.into_iter().filter(|&fd| fd > 2) {
        // lstat opens nothing, so no number is reused between check and close.
        if std::fs::symlink_metadata(format!("/proc/self/fd/{fd}")).is_ok() {
            // SAFETY: the process is single-threaded here (the launcher role is
            // dispatched before any initialisation), `fd` is listed as open,
            // and no Rust object owns it: std opens nothing persistent before
            // `main` and this path opened nothing that is still open. The
            // `OwnedFd` is dropped at once, closing the descriptor exactly once.
            drop(unsafe { OwnedFd::from_raw_fd(fd) });
        }
    }
}

/// No verified launch adapter on this platform (ADR-008 decision 6).
#[cfg(not(target_os = "linux"))]
fn launch(_args: Vec<std::ffi::OsString>) -> i32 {
    autoference_core::supervision::LAUNCH_REFUSED
}
