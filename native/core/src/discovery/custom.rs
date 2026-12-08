//! One-use custom installation hints from already acquired native handles.
//! This is not a trusted picker, content verification, execution, or admission.
use super::RUNTIMES;
use std::{fs::File, time::{Duration, Instant}};

const MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionError {
    NotAuthorized,
    UnsupportedPlatform,
    InvalidSelection,
    Unavailable,
}

/// Local in-memory observation, never persisted. Expiry is a presentation
/// default, not scientific validity or permission to launch. On refresh the
/// caller must replace the old observation (including on failure).
pub struct FreshHint<T> {
    started: Instant,
    hint: T,
}

impl<T> FreshHint<T> {
    pub fn current(&self) -> Option<&T> { self.current_at(Instant::now()) }

    fn current_at(&self, now: Instant) -> Option<&T> {
        (now.checked_duration_since(self.started)? < MAX_AGE).then_some(&self.hint)
    }
}

/// A single in-memory file/directory hint slot. Replacing a selection, including
/// a failed inspection, cannot retain a previous successful observation.
pub struct FreshHintSlot<T> {
    observation: Option<FreshHint<T>>,
}

impl<T> Default for FreshHintSlot<T> {
    fn default() -> Self { Self { observation: None } }
}

impl<T> FreshHintSlot<T> {
    pub fn replace(&mut self, result: Result<FreshHint<T>, SelectionError>) -> Result<(), SelectionError> {
        self.observation = None;
        self.observation = Some(result?);
        Ok(())
    }

    pub fn current(&self) -> Option<&T> {
        self.observation.as_ref()?.current()
    }

    pub fn invalidate(&mut self) {
        self.observation = None;
    }
}

/// A trusted native caller must obtain a fresh affirmative decision and acquire
/// the exact approved directory handle without escaping the selection boundary.
/// The observer never accepts a path or opens child entries.
pub struct AuthorizedModelRoot {
    directory: File,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelRootHint {
    /// Immediate regular GGUF directory entries only; not verified models.
    pub direct_gguf_entries: usize,
    /// Subdirectories, links and unreadable entries were not traversed.
    pub other_entries_uninspected: bool,
    pub truncated: bool,
}

impl AuthorizedModelRoot {
    pub fn from_open_directory(affirmative: bool, directory: File) -> Result<Self, SelectionError> {
        if !affirmative { return Err(SelectionError::NotAuthorized); }
        if !cfg!(target_os = "linux") { return Err(SelectionError::UnsupportedPlatform); }
        if !directory.metadata().map_err(|_| SelectionError::Unavailable)?.is_dir() {
            return Err(SelectionError::InvalidSelection);
        }
        Ok(Self { directory })
    }

    /// Consumes the approval. No recursion, symlink following, file reads,
    /// metadata cache, directory names, user paths or content identities.
    /// The caller must schedule blocking I/O off the presentation thread.
    pub fn inspect(self) -> Result<FreshHint<ModelRootHint>, SelectionError> {
        let started = Instant::now();
        #[cfg(target_os = "linux")]
        {
            let hint = linux::scan(&self.directory, crate::model_cache::MAX_ENTRIES)?;
            Ok(FreshHint { started, hint })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (started, self.directory);
            Err(SelectionError::UnsupportedPlatform)
        }
    }
}

/// Explicitly selected runtime class and already-open regular file.
/// A trusted native caller owns path acquisition and actual locality checks.
pub struct AuthorizedRuntimeFile {
    runtime: &'static str,
    file: File,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeFileHint {
    pub runtime: &'static str,
    /// Unix mode bits, not an actual permission-to-execute decision.
    pub unix_executable_bit_reported: Option<bool>,
}

impl AuthorizedRuntimeFile {
    pub fn from_open_file(affirmative: bool, runtime: &str, file: File) -> Result<Self, SelectionError> {
        if !affirmative { return Err(SelectionError::NotAuthorized); }
        if !cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) {
            return Err(SelectionError::UnsupportedPlatform);
        }
        let runtime = RUNTIMES.iter().find(|(id, _)| *id == runtime)
            .map(|(id, _)| *id).ok_or(SelectionError::InvalidSelection)?;
        if !file.metadata().map_err(|_| SelectionError::Unavailable)?.is_file() {
            return Err(SelectionError::InvalidSelection);
        }
        Ok(Self { runtime, file })
    }

    /// Observes file presence and, on Unix, the mode bits of this same handle.
    /// Never establishes installation integrity, reachability, runtime identity,
    /// compatibility or authorization to execute; no read, hash or launch.
    pub fn inspect(self) -> Result<FreshHint<RuntimeFileHint>, SelectionError> {
        let started = Instant::now();
        let metadata = self.file.metadata().map_err(|_| SelectionError::Unavailable)?;
        if !metadata.is_file() { return Err(SelectionError::InvalidSelection); }
        #[cfg(unix)]
        let unix_executable_bit_reported = {
            use std::os::unix::fs::PermissionsExt;
            Some(metadata.permissions().mode() & 0o111 != 0)
        };
        #[cfg(not(unix))]
        let unix_executable_bit_reported = None;
        Ok(FreshHint { started, hint: RuntimeFileHint {
            runtime: self.runtime, unix_executable_bit_reported,
        } })
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{fs, os::{fd::AsRawFd, unix::fs::MetadataExt}, path::PathBuf};

    fn same_directory(directory: &File, procfd: &PathBuf) -> Result<(), SelectionError> {
        let expected = directory.metadata().map_err(|_| SelectionError::Unavailable)?;
        let observed = fs::metadata(procfd).map_err(|_| SelectionError::Unavailable)?;
        if !expected.is_dir() || !observed.is_dir() ||
            expected.dev() != observed.dev() || expected.ino() != observed.ino() {
            return Err(SelectionError::Unavailable);
        }
        Ok(())
    }

    pub(super) fn scan(directory: &File, limit: usize) -> Result<ModelRootHint, SelectionError> {
        // Linux procfs refers to our live owned handle, not the original
        // selected pathname. No child is ever opened or used as a path.
        let procfd = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
        same_directory(directory, &procfd)?;
        let entries = fs::read_dir(&procfd).map_err(|_| SelectionError::Unavailable)?;
        let mut hint = ModelRootHint {
            direct_gguf_entries: 0, other_entries_uninspected: false, truncated: false,
        };
        for (index, entry) in entries.enumerate() {
            if index >= limit { hint.truncated = true; break; }
            let Ok(entry) = entry else { hint.other_entries_uninspected = true; continue; };
            let Ok(kind) = entry.file_type() else { hint.other_entries_uninspected = true; continue; };
            // DirEntry::file_type does not follow symlinks. We deliberately
            // skip directory symlinks, file symlinks, and all subdirectories.
            if kind.is_symlink() || kind.is_dir() {
                hint.other_entries_uninspected = true;
            } else if kind.is_file() && std::path::Path::new(&entry.file_name())
                .extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gguf")) {
                hint.direct_gguf_entries += 1;
            }
        }
        same_directory(directory, &procfd)?;
        Ok(hint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}, time::{SystemTime, UNIX_EPOCH}};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("autoference-approved-hint-{}-{}-{}",
                std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn refuses_unauthorized_and_unknown_runtime_selections() {
        let temp = Temp::new();
        let file = temp.0.join("fixture");
        fs::write(&file, b"not a runtime").unwrap();
        assert!(matches!(AuthorizedRuntimeFile::from_open_file(false, "ollama", File::open(&file).unwrap()),
            Err(SelectionError::NotAuthorized)));
        if cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) {
            assert!(matches!(AuthorizedRuntimeFile::from_open_file(true, "arbitrary", File::open(&file).unwrap()),
                Err(SelectionError::InvalidSelection)));
            let observed = AuthorizedRuntimeFile::from_open_file(true, "ollama", File::open(&file).unwrap())
                .unwrap().inspect().unwrap();
            assert_eq!(observed.current().unwrap().runtime, "ollama");
        }
        assert!(matches!(AuthorizedModelRoot::from_open_directory(false, File::open(&file).unwrap()),
            Err(SelectionError::NotAuthorized)));
    }

    #[test]
    fn presentation_hint_expires_without_persistence() {
        let started = Instant::now();
        let observation = FreshHint { started, hint: 7 };
        assert_eq!(observation.current_at(started), Some(&7));
        assert_eq!(observation.current_at(started + MAX_AGE), None);
    }

    #[test]
    fn failed_replacement_and_selection_change_never_reuse_old_success() {
        let mut slot = FreshHintSlot::default();
        slot.replace(Ok(FreshHint { started: Instant::now(), hint: 7 })).unwrap();
        assert_eq!(slot.current(), Some(&7));
        assert_eq!(slot.replace(Err(SelectionError::Unavailable)), Err(SelectionError::Unavailable));
        assert_eq!(slot.current(), None);
        slot.replace(Ok(FreshHint { started: Instant::now(), hint: 8 })).unwrap();
        slot.invalidate();
        assert_eq!(slot.current(), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn opened_directory_remains_anchored_after_path_replacement() {
        use std::os::unix::fs::symlink;
        let temp = Temp::new();
        let chosen = temp.0.join("chosen");
        let outside = temp.0.join("outside");
        fs::create_dir(&chosen).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(chosen.join("one.gguf"), b"fixture").unwrap();
        fs::write(outside.join("two.gguf"), b"fixture").unwrap();
        fs::write(outside.join("three.gguf"), b"fixture").unwrap();
        fs::create_dir(chosen.join("nested")).unwrap();
        fs::write(chosen.join("nested/nested.gguf"), b"fixture").unwrap();
        symlink(outside.join("two.gguf"), chosen.join("link.gguf")).unwrap();
        let selection = AuthorizedModelRoot::from_open_directory(true, File::open(&chosen).unwrap()).unwrap();
        fs::rename(&chosen, temp.0.join("previous")).unwrap();
        symlink(&outside, &chosen).unwrap();
        let observation = selection.inspect().unwrap();
        let hint = observation.current().unwrap();
        assert_eq!(hint.direct_gguf_entries, 1);
        assert!(hint.other_entries_uninspected);
        assert!(!hint.truncated);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn directory_scan_bounds_and_rejects_non_directories() {
        let temp = Temp::new();
        for name in ["a.gguf", "b.gguf"] { fs::write(temp.0.join(name), b"fixture").unwrap(); }
        assert!(matches!(AuthorizedModelRoot::from_open_directory(true, File::open(temp.0.join("a.gguf")).unwrap()),
            Err(SelectionError::InvalidSelection)));
        assert!(matches!(AuthorizedRuntimeFile::from_open_file(true, "ollama", File::open(&temp.0).unwrap()),
            Err(SelectionError::InvalidSelection)));
        let hint = linux::scan(&File::open(&temp.0).unwrap(), 1).unwrap();
        assert_eq!(hint.direct_gguf_entries, 1);
        assert!(hint.truncated);
    }
}
