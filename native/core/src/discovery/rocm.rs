//! Bounded ROCm/HIP file observations, not backend qualification or execution.
//! Files are neither loaded nor executed. Paths and device identities stay local.
use std::{collections::HashSet, ffi::{OsStr, OsString}, io, path::{Path, PathBuf}};

use super::MAX_PATH_ENTRIES;
const MAX_VERSION_ENTRIES: usize = 64;
const MAX_LIBRARY_ENTRIES: usize = 128;
const MAX_METADATA_PROBES: usize = 1_024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Presence { Found, NotObserved, Unknown, Unsupported }

impl Presence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Found => "found", Self::NotObserved => "not_observed",
            Self::Unknown => "unknown", Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolHint { pub tool: &'static str, pub presence: Presence }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RocmInventory {
    pub platform: &'static str,
    pub scope: &'static str,
    pub truncated: bool,
    pub hip_runtime: Presence,
    pub tools: Vec<ToolHint>,
    pub llama_hip_backend: Presence,
}

impl RocmInventory {
    fn empty(platform: &'static str, scope: &'static str, state: Presence) -> Self {
        Self { platform, scope, truncated: false, hip_runtime: state,
            tools: ["rocminfo", "hipconfig", "amd_smi"].into_iter()
                .map(|tool| ToolHint { tool, presence: state }).collect(),
            llama_hip_backend: state }
    }

    pub fn unavailable() -> Self {
        Self::empty("unknown", "unavailable", Presence::Unknown)
    }
}

#[derive(Clone, Copy)]
enum Platform { Linux, Windows }

impl Platform {
    fn name(self) -> &'static str {
        match self { Self::Linux => "linux", Self::Windows => "windows" }
    }
    fn names(self) -> [&'static [&'static str]; 5] {
        match self {
            Self::Linux => [
                &["libamdhip64.so", "libamdhip64.so.6", "libamdhip64.so.7"],
                &["rocminfo"], &["hipconfig"], &["amd-smi"], &["libggml-hip.so", "libggml-hip.so.0"],
            ],
            Self::Windows => [
                &["amdhip64.dll", "amdhip64_6.dll", "amdhip64_7.dll"],
                &["rocminfo.exe"], &["hipconfig.exe", "hipconfig.bat"],
                &["amd-smi.exe"], &["ggml-hip.dll"],
            ],
        }
    }
}

struct Inspector {
    found: [bool; 5],
    incomplete: bool,
    hip_incomplete: bool,
    truncated: bool,
    probes: usize,
    directories: HashSet<PathBuf>,
}

impl Inspector {
    fn new() -> Self {
        Self { found: [false; 5], incomplete: false, hip_incomplete: false, truncated: false,
            probes: 0, directories: HashSet::new() }
    }

    fn mark_truncated(&mut self) {
        self.truncated = true;
        self.incomplete = true;
    }

    fn observe_file(&mut self, path: &Path) -> bool {
        if self.probes == MAX_METADATA_PROBES {
            self.mark_truncated();
            return false;
        }
        self.probes += 1;
        match path.metadata() {
            Ok(metadata) => metadata.is_file(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(_) => { self.incomplete = true; false }
        }
    }

    fn directory(&mut self, directory: &Path, platform: Platform) {
        if !directory.is_absolute() {
            self.incomplete = true;
            return;
        }
        if self.directories.len() >= MAX_METADATA_PROBES {
            self.mark_truncated();
            return;
        }
        if !self.directories.insert(directory.to_owned()) { return; }
        for (index, names) in platform.names().into_iter().enumerate() {
            for name in names {
                if self.observe_file(&directory.join(name)) { self.found[index] = true; }
            }
        }
        self.hip_library_variants(directory, platform);
    }

    fn hip_library_variants(&mut self, directory: &Path, platform: Platform) {
        // Common sonames above are cheap direct observations. ABI numbers do
        // not identify a ROCm release: inspect other numeric sonames as well.
        let complete = |found: &[bool; 5]| found[0] && (matches!(platform, Platform::Windows) || found[4]);
        if complete(&self.found) { return; }
        if self.probes == MAX_METADATA_PROBES {
            self.hip_incomplete = true;
            self.truncated = true;
            return;
        }
        let entries = match directory.read_dir() {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(_) => { self.hip_incomplete = true; return; }
        };
        for (index, entry) in entries.enumerate() {
            if index == MAX_LIBRARY_ENTRIES {
                self.hip_incomplete = true;
                self.truncated = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => { self.hip_incomplete = true; continue; },
            };
            let name = entry.file_name();
            let Some(slot) = name.to_str().and_then(|name| hip_library_slot(name, platform)) else { continue; };
            if !self.found[slot] && self.observe_file(&entry.path()) {
                self.found[slot] = true;
                if complete(&self.found) { break; }
            }
        }
    }

    fn installation(&mut self, root: &Path, platform: Platform) {
        if !root.is_absolute() { self.incomplete = true; return; }
        for relative in ["", "bin", "lib", "lib64"] {
            self.directory(&root.join(relative), platform);
        }
    }

    fn versions(&mut self, parent: &Path, platform: Platform) {
        if !parent.is_absolute() { self.incomplete = true; return; }
        let entries = match parent.read_dir() {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(_) => { self.incomplete = true; return; }
        };
        // Bound all entries, including unrelated installations, before filtering.
        for (index, entry) in entries.enumerate() {
            if index == MAX_VERSION_ENTRIES { self.mark_truncated(); break; }
            let entry = match entry { Ok(entry) => entry, Err(_) => { self.incomplete = true; continue; } };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue; };
            let version = match platform {
                Platform::Linux => name.strip_prefix("rocm-"),
                Platform::Windows => Some(name),
            };
            if version.is_some_and(version_directory) {
                self.installation(&entry.path(), platform);
            }
        }
    }

    fn finish(self, platform: Platform) -> RocmInventory {
        let versioned = |index| index == 0 || index == 4 && matches!(platform, Platform::Linux);
        let state = |index| if self.found[index] { Presence::Found }
            else if self.incomplete || versioned(index) && self.hip_incomplete { Presence::Unknown }
            else { Presence::NotObserved };
        RocmInventory { platform: platform.name(), scope: "bounded_desktop_locations",
            truncated: self.truncated, hip_runtime: state(0),
            tools: ["rocminfo", "hipconfig", "amd_smi"].into_iter().enumerate()
                .map(|(index, tool)| ToolHint { tool, presence: state(index + 1) }).collect(),
            llama_hip_backend: state(4) }
    }
}

fn version_directory(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.split('.').count() <= 4
        && value.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Index in `Platform::names` for libraries with numeric ABI variants.
fn hip_library_slot(name: &str, platform: Platform) -> Option<usize> {
    if name.len() > 96 || !name.is_ascii() { return None; }
    match platform {
        Platform::Linux => {
            let (slot, suffix) = if let Some(rest) = name.strip_prefix("libamdhip64.so") {
                (0, rest)
            } else {
                (4, name.strip_prefix("libggml-hip.so")?)
            };
            (suffix.is_empty() || suffix.strip_prefix('.').is_some_and(|version|
                version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))))
                .then_some(slot)
        }
        Platform::Windows => {
            let lower = name.to_ascii_lowercase();
            let base = lower.strip_suffix(".dll")?;
            (base == "amdhip64" || base.strip_prefix("amdhip64_").is_some_and(|abi|
                !abi.is_empty() && abi.bytes().all(|byte| byte.is_ascii_digit()))).then_some(0)
        }
    }
}

fn inspect_locations(platform: Platform, path: Option<&OsStr>, configured: &[OsString],
                     system_parent: &Path, library_dirs: &[PathBuf]) -> RocmInventory {
    let mut inspector = Inspector::new();
    match path {
        Some(path) => {
            for (index, entry) in std::env::split_paths(path).enumerate() {
                if index == MAX_PATH_ENTRIES { inspector.mark_truncated(); break; }
                if entry.is_absolute() { inspector.directory(&entry, platform); }
            }
        },
        None => inspector.incomplete = true,
    }
    for root in configured.iter().filter(|root| !root.is_empty()) {
        inspector.installation(Path::new(root), platform);
    }
    match platform {
        Platform::Linux => inspector.installation(&system_parent.join("rocm"), platform),
        Platform::Windows => inspector.installation(system_parent, platform),
    }
    inspector.versions(system_parent, platform);
    for directory in library_dirs { inspector.directory(directory, platform); }
    inspector.finish(platform)
}

/// Observe only known filenames at bounded desktop locations. A found file is
/// not loaded, authenticated, associated with a GPU or used to select a runtime.
pub fn inspect() -> RocmInventory {
    if cfg!(target_os = "linux") || cfg!(target_os = "windows") {
        let platform = if cfg!(target_os = "windows") { Platform::Windows } else { Platform::Linux };
        let path = std::env::var_os("PATH");
        let configured: Vec<_> = ["HIP_PATH", "ROCM_PATH"].into_iter()
            .filter_map(std::env::var_os).collect();
        let (system_parent, libraries) = match platform {
            Platform::Linux => (PathBuf::from("/opt"), vec![PathBuf::from("/usr/lib"),
                PathBuf::from("/usr/lib64"), PathBuf::from("/usr/lib/x86_64-linux-gnu"),
                PathBuf::from("/usr/lib/aarch64-linux-gnu"), PathBuf::from("/usr/local/lib")]),
            Platform::Windows => (std::env::var_os("ProgramFiles")
                .map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
                .join("AMD/ROCm"), Vec::new()),
        };
        inspect_locations(platform, path.as_deref(), &configured, &system_parent, &libraries)
    } else {
        RocmInventory::empty("unsupported", "unsupported", Presence::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::atomic::{AtomicU64, Ordering}};
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("autoference-rocm-observation-{}-{}",
                std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap(); Self(path)
        }
        fn file(&self, path: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap(); fs::write(path, b"synthetic metadata fixture").unwrap();
        }
        fn inspect(&self, platform: Platform) -> RocmInventory {
            let path = std::env::join_paths([self.0.join("bin")]).unwrap();
            inspect_locations(platform, Some(&path), &[], &self.0.join("system"), &[])
        }
    }
    impl Drop for Fixture { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    #[test]
    fn no_files_means_not_observed_in_scope_not_proven_absence() {
        let fixture = Fixture::new();
        let result = fixture.inspect(Platform::Linux);
        assert_eq!(result.scope, "bounded_desktop_locations");
        assert_eq!(result.hip_runtime, Presence::NotObserved);
        assert_eq!(result.llama_hip_backend, Presence::NotObserved);
        assert!(result.tools.iter().all(|tool| tool.presence == Presence::NotObserved));
        assert!(!result.truncated);
    }

    #[test]
    fn out_of_scope_path_entries_are_ignored_but_consume_the_scan_budget() {
        let fixture = Fixture::new();
        fixture.file("bin/rocminfo");
        fixture.file("bin/rocminfo.exe");
        let bin = fixture.0.join("bin");
        let mixed = std::env::join_paths([Path::new("relative"), &bin, Path::new("")]).unwrap();
        let over = std::env::join_paths(std::iter::repeat(Path::new(""))
            .take(MAX_PATH_ENTRIES).chain([bin.as_path()])).unwrap();
        for platform in [Platform::Linux, Platform::Windows] {
            let inspect = |path: &OsStr| inspect_locations(platform, Some(path), &[],
                &fixture.0.join("system"), &[]);
            let result = inspect(&mixed);
            assert_eq!(result, fixture.inspect(platform));
            assert_eq!(result.tools[0].presence, Presence::Found);
            assert_eq!(result.hip_runtime, Presence::NotObserved);
            let limited = inspect(&over);
            assert!(limited.truncated);
            assert_eq!(limited.tools[0].presence, Presence::Unknown);
        }
    }

    #[test]
    fn empty_configured_roots_are_unset_and_relative_roots_remain_unknown() {
        let fixture = Fixture::new();
        let path = std::env::join_paths([fixture.0.join("bin")]).unwrap();
        for platform in [Platform::Linux, Platform::Windows] {
            let result = inspect_locations(platform, Some(&path),
                &[OsString::new(), OsString::new()], &fixture.0.join("system"), &[]);
            assert_eq!(result, fixture.inspect(platform));
            assert_eq!(result.hip_runtime, Presence::NotObserved);
            for configured in [[OsString::new(), OsString::from("relative")],
                [OsString::from("relative"), OsString::new()]] {
                let result = inspect_locations(platform, Some(&path), &configured,
                    &fixture.0.join("system"), &[]);
                assert_eq!(result.hip_runtime, Presence::Unknown);
                assert_eq!(result.llama_hip_backend, Presence::Unknown);
                assert!(result.tools.iter().all(|tool| tool.presence == Presence::Unknown));
                assert!(!result.truncated);
            }
        }
    }

    #[test]
    fn linux_tool_runtime_and_llama_backend_are_independent_hints() {
        let fixture = Fixture::new();
        fixture.file("bin/rocminfo");
        let result = fixture.inspect(Platform::Linux);
        assert_eq!(result.tools[0].presence, Presence::Found);
        assert_eq!(result.hip_runtime, Presence::NotObserved);
        assert_eq!(result.llama_hip_backend, Presence::NotObserved);
        fixture.file("system/rocm/lib/libamdhip64.so.7");
        fixture.file("bin/libggml-hip.so");
        let result = fixture.inspect(Platform::Linux);
        assert_eq!(result.hip_runtime, Presence::Found);
        assert_eq!(result.llama_hip_backend, Presence::Found);
    }

    #[test]
    fn versioned_installations_and_absolute_configured_root_are_observed() {
        let fixture = Fixture::new();
        fixture.file("system/rocm-7.2.1/bin/hipconfig");
        fixture.file("custom/lib64/libamdhip64.so");
        let path = std::env::join_paths([fixture.0.join("bin")]).unwrap();
        let result = inspect_locations(Platform::Linux, Some(&path),
            &[fixture.0.join("custom").into_os_string()], &fixture.0.join("system"), &[]);
        assert_eq!(result.hip_runtime, Presence::Found);
        assert_eq!(result.tools[1].presence, Presence::Found);
        assert!(!result.truncated);
        for value in ["", ".1", "1.", "1..2", "1/2", "v7.2", "1.2.3.4.5", "secret"] {
            assert!(!version_directory(value));
        }
    }

    #[test]
    fn windows_dll_and_tool_names_do_not_match_linux() {
        let fixture = Fixture::new();
        fixture.file("system/7.2/bin/amdhip64_7.dll");
        fixture.file("bin/hipconfig.bat");
        fixture.file("bin/amd-smi.exe");
        fixture.file("bin/ggml-hip.dll");
        let result = fixture.inspect(Platform::Windows);
        assert_eq!(result.platform, "windows");
        assert_eq!(result.hip_runtime, Presence::Found);
        assert_eq!(result.tools[1].presence, Presence::Found);
        assert_eq!(result.tools[2].presence, Presence::Found);
        assert_eq!(result.llama_hip_backend, Presence::Found);
        let linux = fixture.inspect(Platform::Linux);
        assert_eq!(linux.hip_runtime, Presence::NotObserved);
        assert_eq!(linux.llama_hip_backend, Presence::NotObserved);
    }

    #[test]
    fn numeric_abi_sonames_are_not_limited_to_known_rocm_releases() {
        let linux = Fixture::new();
        linux.file("system/rocm/lib/libamdhip64.so.12.3.40000");
        assert_eq!(linux.inspect(Platform::Linux).hip_runtime, Presence::Found);
        let windows = Fixture::new();
        windows.file("system/10.2/bin/AMDhip64_12.DLL");
        assert_eq!(windows.inspect(Platform::Windows).hip_runtime, Presence::Found);
        for name in ["libamdhip64.so.", "libamdhip64.so.7..1", "libamdhip64.so.7.old",
            "libamdhip64.so.7x", "libamdhip64.so.backup", "other-libamdhip64.so.12"] {
            assert!(hip_library_slot(name, Platform::Linux).is_none(), "{name}");
        }
        for name in ["amdhip64_.dll", "amdhip64_7.1.dll", "amdhip64_7.dll.bak",
            "amdhip64_7x.dll", "other-amdhip64_12.dll", "amdhip64.dll.old"] {
            assert!(hip_library_slot(name, Platform::Windows).is_none(), "{name}");
        }
    }

    #[test]
    fn versioned_backend_and_runtime_are_independent_linux_hints() {
        for runtime in [None, Some("libamdhip64.so.7"), Some("libamdhip64.so.12.3")] {
            let fixture = Fixture::new();
            if let Some(name) = runtime { fixture.file(&format!("bin/{name}")); }
            fixture.file("bin/libggml-hip.so.0.9.4");
            let result = fixture.inspect(Platform::Linux);
            assert_eq!(result.llama_hip_backend, Presence::Found);
            assert_eq!(result.hip_runtime, if runtime.is_some() { Presence::Found } else { Presence::NotObserved });
            assert_eq!(fixture.inspect(Platform::Windows).llama_hip_backend, Presence::NotObserved);
        }
        for suffix in [".", ".0.", ".0..4", ".0rc", ".0.old", ".0.９"] {
            assert_eq!(hip_library_slot(&format!("libggml-hip.so{suffix}"), Platform::Linux), None);
        }
    }

    #[test]
    fn incomplete_abi_scan_does_not_invalidate_complete_fixed_tool_observations() {
        let fixture = Fixture::new();
        for index in 0..=MAX_LIBRARY_ENTRIES { fixture.file(&format!("bin/unrelated-{index}")); }
        let result = fixture.inspect(Platform::Linux);
        assert!(result.truncated);
        assert_eq!(result.hip_runtime, Presence::Unknown);
        assert_eq!(result.llama_hip_backend, Presence::Unknown);
        assert!(result.tools.iter().all(|tool| tool.presence == Presence::NotObserved));
        assert_eq!(fixture.inspect(Platform::Windows).llama_hip_backend, Presence::NotObserved);
        fixture.file("bin/libamdhip64.so");
        let runtime_only = fixture.inspect(Platform::Linux);
        assert_eq!(runtime_only.hip_runtime, Presence::Found);
        assert_eq!(runtime_only.llama_hip_backend, Presence::Unknown);
        fixture.file("bin/libggml-hip.so.0");
        let both = fixture.inspect(Platform::Linux);
        assert_eq!(both.llama_hip_backend, Presence::Found);
        assert!(!both.truncated);
    }

    #[test]
    fn relative_configuration_missing_path_and_probe_errors_remain_unknown() {
        let fixture = Fixture::new();
        fixture.file("bin/rocminfo");
        let path = std::env::join_paths([fixture.0.join("bin")]).unwrap();
        let result = inspect_locations(Platform::Linux, Some(&path), &[OsString::from("relative")],
            &fixture.0.join("system"), &[]);
        assert_eq!(result.tools[0].presence, Presence::Found);
        assert_eq!(result.hip_runtime, Presence::Unknown);
        let result = inspect_locations(Platform::Linux, None, &[], &fixture.0.join("system"), &[]);
        assert_eq!(result.hip_runtime, Presence::Unknown);
        // A non-directory system parent is an actual metadata error, not absence.
        fixture.file("not-a-directory");
        let result = inspect_locations(Platform::Linux, Some(&path), &[], &fixture.0.join("not-a-directory"), &[]);
        assert_eq!(result.hip_runtime, Presence::Unknown);
    }

    #[test]
    fn scans_are_bounded_and_positive_hints_survive_truncation() {
        let fixture = Fixture::new();
        fixture.file("bin/rocminfo");
        let paths = std::env::join_paths(std::iter::repeat(fixture.0.join("bin")).take(MAX_PATH_ENTRIES + 1)).unwrap();
        let result = inspect_locations(Platform::Linux, Some(&paths), &[], &fixture.0.join("system"), &[]);
        assert!(result.truncated);
        assert_eq!(result.tools[0].presence, Presence::Found);
        assert_eq!(result.hip_runtime, Presence::Unknown);
        for index in 0..=MAX_VERSION_ENTRIES { fixture.file(&format!("system/unrelated-{index}/file")); }
        assert!(fixture.inspect(Platform::Linux).truncated);
        let mut inspector = Inspector::new();
        for index in 0..=MAX_METADATA_PROBES { inspector.observe_file(&fixture.0.join(index.to_string())); }
        assert_eq!(inspector.probes, MAX_METADATA_PROBES);
        assert!(inspector.truncated);
        let mut exact_limit = Inspector::new();
        for index in 0..MAX_METADATA_PROBES { exact_limit.observe_file(&fixture.0.join(index.to_string())); }
        assert!(!exact_limit.truncated);
        exact_limit.hip_library_variants(&fixture.0, Platform::Linux);
        assert!(exact_limit.truncated);
        assert_eq!(exact_limit.finish(Platform::Linux).hip_runtime, Presence::Unknown);
    }

    #[cfg(unix)]
    #[test]
    fn canonical_rocm_symlink_is_presence_only_and_directories_are_not_files() {
        let fixture = Fixture::new();
        fixture.file("system/rocm-7.2/lib/libamdhip64.so");
        std::os::unix::fs::symlink("rocm-7.2", fixture.0.join("system/rocm")).unwrap();
        fs::create_dir_all(fixture.0.join("bin/libggml-hip.so")).unwrap();
        let result = fixture.inspect(Platform::Linux);
        assert_eq!(result.hip_runtime, Presence::Found);
        assert_eq!(result.llama_hip_backend, Presence::NotObserved);
    }

    #[cfg(unix)]
    #[test]
    fn denied_system_directory_is_unknown_when_permissions_are_enforced() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new();
        let parent = fixture.0.join("system");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o000)).unwrap();
        let denied = matches!(parent.read_dir(), Err(error) if error.kind() == io::ErrorKind::PermissionDenied);
        let result = fixture.inspect(Platform::Linux);
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        if denied {
            assert_eq!(result.hip_runtime, Presence::Unknown);
            assert!(result.tools.iter().all(|tool| tool.presence == Presence::Unknown));
        } else {
            // Privileged test environments cannot establish this negative case.
            eprintln!("Permission-denied observation not exercised by this account");
        }
    }

    #[test]
    fn unsupported_platform_and_unavailable_states_are_explicit() {
        let unsupported = RocmInventory::empty("unsupported", "unsupported", Presence::Unsupported);
        assert!(unsupported.tools.iter().all(|tool| tool.presence == Presence::Unsupported));
        assert_eq!(RocmInventory::unavailable().hip_runtime, Presence::Unknown);
        for (state, expected) in [(Presence::Found,"found"), (Presence::NotObserved,"not_observed"),
            (Presence::Unknown,"unknown"), (Presence::Unsupported,"unsupported")] {
            assert_eq!(state.as_str(), expected);
        }
    }
}
