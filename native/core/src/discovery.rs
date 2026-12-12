//! Bounded desktop PATH inventory. Presence is not runtime compatibility.
use std::path::Path;
use std::ffi::OsStr;

pub mod custom;
pub mod rocm;
pub mod compute;

const RUNTIMES: &[(&str, &[&str])] = &[
    ("llama_cpp", &["llama-server", "llama-cli"]),
    ("ollama", &["ollama"]),
    ("lm_studio", &["lms"]),
    ("jan", &["jan"]),
    ("gpt4all", &["gpt4all"]),
    ("open_webui", &["open-webui"]),
];
const MAX_PATH_ENTRIES: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeHint {
    pub runtime: &'static str,
    pub binary_found: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeInventory {
    pub scope: &'static str,
    pub truncated: bool,
    pub hints: Vec<RuntimeHint>,
    pub rocm: rocm::RocmInventory,
    pub compute: compute::ComputeFiles,
}

/// Never execute a discovered binary, contact a service, scan private data,
/// or change another installation. Mobile platforms do not inspect PATH.
pub fn runtime_inventory() -> RuntimeInventory {
    let mut result = if cfg!(any(target_os = "linux", target_os = "windows", target_os = "macos")) {
        match std::env::var_os("PATH") {
            Some(path) => inspect_path(&path, executable),
            None => RuntimeInventory { scope: "unavailable", truncated: false, hints: Vec::new(),
                compute: compute::ComputeFiles::unavailable(),
                rocm: rocm::RocmInventory::unavailable() },
        }
    } else {
        RuntimeInventory { scope: "unsupported", truncated: false, hints: Vec::new(),
            compute: compute::ComputeFiles::unavailable(),
            rocm: rocm::RocmInventory::unavailable() }
    };
    result.rocm = rocm::inspect();
    result.compute = compute::inspect();
    result
}

fn inspect_path(path: &OsStr, present: impl Fn(&Path) -> bool) -> RuntimeInventory {
    let mut dirs = std::env::split_paths(path);
    let entries: Vec<_> = dirs.by_ref().take(MAX_PATH_ENTRIES).filter(|p| p.is_absolute()).collect();
    let truncated = dirs.next().is_some();
    let hints = RUNTIMES.iter().map(|(runtime, names)| RuntimeHint {
        runtime,
        binary_found: entries.iter().any(|dir| names.iter().any(|name| {
            let filename = if cfg!(windows) { format!("{name}.exe") } else { (*name).to_owned() };
            present(&dir.join(filename))
        })),
    }).collect();
    RuntimeInventory { scope: "desktop_path_only", truncated, hints,
        compute: compute::ComputeFiles::unavailable(),
        rocm: rocm::RocmInventory::unavailable() }
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else { return false; };
    if !meta.is_file() { return false; }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    { true }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presence_is_read_only_and_relative_entries_are_ignored() {
        let root = std::env::current_dir().unwrap();
        let paths = std::env::join_paths([root.clone(), std::path::PathBuf::from("relative")]).unwrap();
        let found = inspect_path(&paths, |p| {
            assert!(p.is_absolute());
            p == root.join(if cfg!(windows) { "ollama.exe" } else { "ollama" })
        });
        assert_eq!(found.scope, "desktop_path_only");
        assert_eq!(found.hints.iter().filter(|h| h.binary_found).count(), 1);
        assert!(found.hints.iter().any(|h| h.runtime == "ollama" && h.binary_found));
    }
    #[test]
    fn bounds_path_entries_and_reports_incomplete_scope() {
        let root = std::env::current_dir().unwrap();
        let paths = std::env::join_paths(std::iter::repeat(root).take(MAX_PATH_ENTRIES + 1)).unwrap();
        let result = inspect_path(&paths, |_| false);
        assert!(result.truncated);
        assert!(result.hints.iter().all(|h| !h.binary_found));
    }
}
