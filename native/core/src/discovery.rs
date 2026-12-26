//! Bounded desktop PATH inventory. Presence is not runtime compatibility.
use rocm::Presence;
use std::{ffi::OsStr, io, path::Path};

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
    pub presence: Presence,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeInventory {
    pub scope: &'static str,
    pub truncated: bool,
    pub hints: Vec<RuntimeHint>,
}

/// Never execute a discovered binary, contact a service, scan private data,
/// or change another installation. Mobile platforms do not inspect PATH.
pub fn runtime_inventory() -> RuntimeInventory {
    if cfg!(any(target_os = "linux", target_os = "windows", target_os = "macos")) {
        match std::env::var_os("PATH") {
            Some(path) => inspect_path(&path, executable),
            None => RuntimeInventory { scope: "unavailable", truncated: false, hints: Vec::new() },
        }
    } else {
        RuntimeInventory { scope: "unsupported", truncated: false, hints: Vec::new() }
    }
}

fn inspect_path(path: &OsStr, present: impl Fn(&Path) -> io::Result<bool>) -> RuntimeInventory {
    let mut dirs = std::env::split_paths(path);
    let mut entries = Vec::new();
    let mut skipped = false;
    for dir in dirs.by_ref().take(MAX_PATH_ENTRIES) {
        if dir.is_absolute() { entries.push(dir); } else { skipped = true; }
    }
    let truncated = dirs.next().is_some();
    let hints = RUNTIMES.iter().map(|(runtime, names)| {
        let mut presence = if skipped || truncated { Presence::Unknown } else { Presence::NotObserved };
        for name in *names {
            let filename = if cfg!(windows) { format!("{name}.exe") } else { (*name).to_owned() };
            for dir in &entries {
                match present(&dir.join(&filename)) {
                    Ok(true) => return RuntimeHint { runtime, presence: Presence::Found },
                    Ok(false) => (),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                    Err(_) => presence = Presence::Unknown,
                }
            }
        }
        RuntimeHint { runtime, presence }
    }).collect();
    RuntimeInventory { scope: "desktop_path_only", truncated, hints }
}

fn executable(path: &Path) -> io::Result<bool> {
    let meta = path.metadata()?;
    if !meta.is_file() { return Ok(false); }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Ok(meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    { Ok(true) }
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
            Ok(p == root.join(if cfg!(windows) { "ollama.exe" } else { "ollama" }))
        });
        assert_eq!(found.scope, "desktop_path_only");
        assert!(!found.truncated);
        assert!(found.hints.iter().filter(|h| h.runtime != "ollama").all(|h| h.presence == Presence::Unknown));
        let empty = inspect_path(OsStr::new(""), |_| panic!("never probe the current directory"));
        assert!(empty.hints.iter().all(|h| h.presence == Presence::Unknown));
        assert_eq!(found.hints.iter().filter(|h| h.presence == Presence::Found).count(), 1);
        assert!(found.hints.iter().any(|h| h.runtime == "ollama" && h.presence == Presence::Found));
    }
    #[test]
    fn denied_metadata_only_obscures_unconfirmed_programs() {
        let root = std::env::current_dir().unwrap();
        let paths = std::env::join_paths([root.join("first"), root.join("second")]).unwrap();
        let result = inspect_path(&paths, |p| match p.file_stem().unwrap().to_str().unwrap() {
            "llama-cli" => Ok(true),
            "ollama" if p.parent() == Some(root.join("second").as_path()) => Ok(true),
            "llama-server" | "ollama" | "jan" => Err(io::ErrorKind::PermissionDenied.into()),
            _ => Err(io::ErrorKind::NotFound.into()),
        });
        let state = |name| result.hints.iter().find(|h| h.runtime == name).unwrap().presence;
        assert_eq!(state("llama_cpp"), Presence::Found);
        assert_eq!(state("ollama"), Presence::Found);
        assert_eq!(state("jan"), Presence::Unknown);
        assert_eq!(state("lm_studio"), Presence::NotObserved);
    }
    #[test]
    fn bounds_path_entries_and_reports_incomplete_scope() {
        let root = std::env::current_dir().unwrap();
        let paths = std::env::join_paths(std::iter::repeat(root).take(MAX_PATH_ENTRIES + 1)).unwrap();
        let result = inspect_path(&paths, |_| Ok(false));
        assert!(result.truncated);
        assert!(result.hints.iter().all(|h| h.presence == Presence::Unknown));
    }
}
