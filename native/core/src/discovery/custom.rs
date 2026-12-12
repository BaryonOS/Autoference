//! One-use custom installation hints from already acquired native handles.
//! A match against a supplied checksum cannot establish origin, execution or admission.
use super::RUNTIMES;
use std::{fs::File, sync::Arc, time::{Duration, Instant}};

const MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionError {
    NotAuthorized,
    UnsupportedPlatform,
    InvalidSelection,
    Unavailable,
    ChecksumMismatch,
    TooLarge,
    Expired,
    Cancelled,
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

/// A one-use, process-local refresh token. It is not a user authorization,
/// stable identifier, renderer input, serializable credential or execution
/// capability. Holding it does not permit any filesystem or network access.
#[must_use = "a refresh ticket must accompany its specific native job"]
pub struct RefreshTicket(Arc<()>);

/// Native presentation state for observations produced off the UI thread.
/// Each start discards prior observations, and only the currently pending
/// ticket from this exact slot can publish a completion. A failed, cancelled
/// or superseded selection must never resurrect old results.
///
/// T should be an existing expiring observation type. The caller must still
/// check its freshness (e.g. FreshHint::current or MetadataObservation::current)
/// and preserve the separate trusted selection/authorization boundary.
pub struct SelectionRefresh<T> {
    pending: Option<Arc<()>>,
    observation: Option<T>,
}

impl<T> Default for SelectionRefresh<T> {
    fn default() -> Self { Self { pending: None, observation: None } }
}

impl<T> SelectionRefresh<T> {
    /// Call synchronously when the native selection/refresh starts, before
    /// dispatching blocking work. Move the ticket with that particular job.
    pub fn begin(&mut self) -> RefreshTicket {
        self.invalidate();
        let identity = Arc::new(());
        self.pending = Some(Arc::clone(&identity));
        RefreshTicket(identity)
    }

    /// Consume the ticket and result. Ok(false) means the completion belongs
    /// to another or invalidated refresh; even its error is discarded.
    /// No superseded completion changes the active selection's state.
    pub fn finish<E>(&mut self, ticket: RefreshTicket, result: Result<T, E>)
        -> Result<bool, E>
    {
        if !self.pending.as_ref().is_some_and(|p| Arc::ptr_eq(p, &ticket.0)) {
            return Ok(false);
        }
        self.invalidate();
        self.observation = Some(result?);
        Ok(true)
    }

    /// This does not evaluate the observation's own age or compatibility.
    pub fn observation(&self) -> Option<&T> { self.observation.as_ref() }

    pub fn invalidate(&mut self) {
        self.pending = None;
        self.observation = None;
    }
}

/// A single in-memory file/directory hint slot. Asynchronous callers must
/// begin before dispatching work and finish with the returned one-use ticket.
pub struct FreshHintSlot<T> {
    refresh: SelectionRefresh<FreshHint<T>>,
}

impl<T> Default for FreshHintSlot<T> {
    fn default() -> Self { Self { refresh: SelectionRefresh::default() } }
}

impl<T> FreshHintSlot<T> {
    /// Synchronous replacement only. Do not use for late worker results.
    pub fn replace(&mut self, result: Result<FreshHint<T>, SelectionError>) -> Result<(), SelectionError> {
        let ticket = self.begin_refresh();
        self.finish_refresh(ticket, result).map(|_| ())
    }

    pub fn begin_refresh(&mut self) -> RefreshTicket { self.refresh.begin() }

    pub fn finish_refresh(&mut self, ticket: RefreshTicket, result: Result<FreshHint<T>, SelectionError>)
        -> Result<bool, SelectionError>
    {
        self.refresh.finish(ticket, result)
    }

    pub fn current(&self) -> Option<&T> {
        self.refresh.observation()?.current()
    }

    pub fn invalidate(&mut self) { self.refresh.invalidate(); }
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
    #[cfg(target_os = "linux")]
    pub fn from_picker(affirmative: bool, path: &std::path::Path) -> Result<Self, SelectionError> {
        if !affirmative { return Err(SelectionError::NotAuthorized); }
        if path.file_name().is_none() { return Err(SelectionError::InvalidSelection); }
        let directory = crate::local_model::selection_linux::picker_handle(path)
            .map_err(|_| SelectionError::InvalidSelection)?;
        Self::from_open_directory(true, directory)
    }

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
    /// One locally requested comparison only. The expected digest is not a trusted runtime pin.
    #[cfg(target_os = "linux")]
    pub fn compare_picker_sha256(
        affirmative: bool, path: &std::path::Path, expected: &str,
        deadline: Instant, cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<FreshHint<RuntimeFileHint>, SelectionError> {
        use autoference_contracts::file_identity::{digest_ordered_shards, FileStamp, IdentityError};
        const LIMIT: u64 = 1 << 30;
        if !affirmative { return Err(SelectionError::NotAuthorized); }
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(SelectionError::InvalidSelection);
        }
        let started = Instant::now();
        let deadline = deadline.min(started + MAX_AGE);
        let check = || {
            if cancel.load(std::sync::atomic::Ordering::Acquire) { return Err(SelectionError::Cancelled); }
            if Instant::now() >= deadline { return Err(SelectionError::Expired); }
            Ok(())
        };
        check()?;
        let selected = Self::from_picker(true, path)?;
        let stamp = FileStamp::capture(&selected.file).map_err(|_| SelectionError::Unavailable)?;
        if stamp.byte_len() > LIMIT { return Err(SelectionError::TooLarge); }
        check()?;
        let file = crate::local_model::selection_linux::reopen_selected(&selected.file, &stamp)
            .map_err(|_| SelectionError::Unavailable)?;
        let observation = digest_ordered_shards(&mut [file], LIMIT, deadline, cancel)
            .map_err(|error| match error {
                IdentityError::Cancelled => SelectionError::Cancelled,
                IdentityError::Deadline => SelectionError::Expired,
                _ => SelectionError::Unavailable,
            })?;
        let hint = selected.metadata_hint()?;
        stamp.verify(&selected.file).map_err(|_| SelectionError::Unavailable)?;
        check()?;
        if !observation.shard_sha256[0].eq_ignore_ascii_case(expected) {
            return Err(SelectionError::ChecksumMismatch);
        }
        Ok(FreshHint { started, hint })
    }

    /// Only match a known basename and inspect mode bits on a path-only handle.
    #[cfg(target_os = "linux")]
    pub fn from_picker(affirmative: bool, path: &std::path::Path) -> Result<Self, SelectionError> {
        use std::os::unix::fs::MetadataExt;
        if !affirmative { return Err(SelectionError::NotAuthorized); }
        let name = path.file_name().and_then(|n| n.to_str()).ok_or(SelectionError::InvalidSelection)?;
        let (runtime, _) = RUNTIMES.iter().find(|(_, names)| names.contains(&name))
            .ok_or(SelectionError::InvalidSelection)?;
        let file = crate::local_model::selection_linux::picker_handle(path)
            .map_err(|_| SelectionError::InvalidSelection)?;
        let meta = file.metadata().map_err(|_| SelectionError::Unavailable)?;
        if meta.nlink() != 1 || meta.len() == 0 { return Err(SelectionError::InvalidSelection); }
        Self::from_open_file(true, runtime, file)
    }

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
        Ok(FreshHint { started: Instant::now(), hint: self.metadata_hint()? })
    }

    fn metadata_hint(&self) -> Result<RuntimeFileHint, SelectionError> {
        let metadata = self.file.metadata().map_err(|_| SelectionError::Unavailable)?;
        if !metadata.is_file() { return Err(SelectionError::InvalidSelection); }
        #[cfg(unix)]
        let unix_executable_bit_reported = {
            use std::os::unix::fs::PermissionsExt;
            Some(metadata.permissions().mode() & 0o111 != 0)
        };
        #[cfg(not(unix))]
        let unix_executable_bit_reported = None;
        Ok(RuntimeFileHint {
            runtime: self.runtime, unix_executable_bit_reported,
        })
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
    #[cfg(target_os = "linux")]
    fn runtime_checksum_requires_consent_and_the_exact_file_digest() {
        use std::sync::atomic::AtomicBool;
        const HASH: &str = "12b3ebb9ca1cbbe2ab870ab43766a3521c2a7503c983812816d2a7a7881005a1";
        let temp = Temp::new();
        let runtime = temp.0.join("llama-server");
        fs::write(&runtime, b"synthetic runtime hint").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let compare = |approved, expected: &str, until, cancel|
            AuthorizedRuntimeFile::compare_picker_sha256(approved, &runtime, expected, until, &AtomicBool::new(cancel))
                .map(|report| report.current().unwrap().runtime);
        assert_eq!(compare(false, HASH, deadline, false), Err(SelectionError::NotAuthorized));
        assert_eq!(compare(true, &HASH[1..], deadline, false), Err(SelectionError::InvalidSelection));
        assert_eq!(compare(true, HASH, Instant::now(), false), Err(SelectionError::Expired));
        assert_eq!(compare(true, HASH, deadline, true), Err(SelectionError::Cancelled));
        assert_eq!(compare(true, &HASH.to_uppercase(), deadline, false), Ok("llama_cpp"));
        fs::write(&runtime, b"synthetic runtime test").unwrap();
        assert_eq!(compare(true, HASH, deadline, false), Err(SelectionError::ChecksumMismatch));
        File::options().write(true).open(&runtime).unwrap().set_len((1 << 30) + 1).unwrap();
        assert_eq!(compare(true, HASH, deadline, false), Err(SelectionError::TooLarge));
        assert!(AuthorizedRuntimeFile::from_picker(true, &runtime).unwrap().inspect().is_ok());
        fs::hard_link(&runtime, temp.0.join("alias")).unwrap();
        assert_eq!(compare(true, HASH, deadline, false), Err(SelectionError::InvalidSelection));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn picker_inspects_only_approved_immediate_entries_or_known_runtime_metadata() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let temp = Temp::new();
        let folder = &temp.0;
        fs::write(folder.join("fiction.GGUF"), b"not inspected").unwrap();
        fs::create_dir(folder.join("private")).unwrap();
        fs::write(folder.join("private/nested.gguf"), b"not inspected").unwrap();
        symlink(folder.join("private"), folder.join("linked")).unwrap();
        let runtime = folder.join("llama-server");
        fs::write(&runtime, b"inert fixture").unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o100)).unwrap();
        assert!(AuthorizedRuntimeFile::from_picker(false, &runtime).is_err());
        assert!(AuthorizedModelRoot::from_picker(false, folder).is_err());
        assert!(AuthorizedModelRoot::from_picker(true, "/".as_ref()).is_err());
        assert!(AuthorizedModelRoot::from_picker(true, &runtime).is_err());
        assert!(AuthorizedModelRoot::from_picker(true, &folder.join("linked")).is_err());
        let root = AuthorizedModelRoot::from_picker(true, folder).unwrap().inspect().unwrap();
        assert_eq!(root.current().unwrap().direct_gguf_entries, 1);
        assert!(root.current().unwrap().other_entries_uninspected);
        let hint = AuthorizedRuntimeFile::from_picker(true, &runtime).unwrap().inspect().unwrap();
        assert_eq!(hint.current().unwrap().runtime, "llama_cpp");
        assert_eq!(hint.current().unwrap().unix_executable_bit_reported, Some(true));
        symlink(&runtime, folder.join("ollama")).unwrap();
        fs::write(folder.join("other"), b"unknown").unwrap();
        fs::create_dir(folder.join("jan")).unwrap();
        for name in ["ollama", "other", "jan", "linked/../llama-server"] {
            assert!(AuthorizedRuntimeFile::from_picker(true, &folder.join(name)).is_err());
        }
        fs::hard_link(&runtime, folder.join("lms")).unwrap();
        assert!(AuthorizedRuntimeFile::from_picker(true, &runtime).is_err());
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

    fn hint(value: u32) -> FreshHint<u32> {
        FreshHint { started: Instant::now(), hint: value }
    }

    #[test]
    fn late_success_and_failure_cannot_replace_newer_selection() {
        let mut slot = FreshHintSlot::default();
        slot.replace(Ok(hint(1))).unwrap();
        let old_success = slot.begin_refresh();
        assert_eq!(slot.current(), None);
        let old_failure = slot.begin_refresh();
        let newest = slot.begin_refresh();
        assert_eq!(slot.finish_refresh(newest, Ok(hint(4))), Ok(true));
        assert_eq!(slot.finish_refresh(old_success, Ok(hint(2))), Ok(false));
        assert_eq!(slot.finish_refresh(old_failure, Err(SelectionError::Unavailable)), Ok(false));
        assert_eq!(slot.current(), Some(&4));
    }

    #[test]
    fn invalidation_discards_in_flight_completion_and_new_failure_clears_state() {
        let mut slot = FreshHintSlot::default();
        let pending = slot.begin_refresh();
        slot.invalidate();
        assert_eq!(slot.finish_refresh(pending, Ok(hint(1))), Ok(false));
        assert_eq!(slot.current(), None);
        let old = slot.begin_refresh();
        let next = slot.begin_refresh();
        assert_eq!(slot.finish_refresh(next, Err(SelectionError::Unavailable)), Err(SelectionError::Unavailable));
        assert_eq!(slot.finish_refresh(old, Ok(hint(2))), Ok(false));
        assert_eq!(slot.current(), None);
    }

    #[test]
    fn a_foreign_ticket_cannot_modify_another_slot() {
        let mut a = SelectionRefresh::<u32>::default();
        let mut b = SelectionRefresh::<u32>::default();
        let foreign = a.begin();
        let own = b.begin();
        assert_eq!(b.finish(foreign, Ok::<_, SelectionError>(99)), Ok(false));
        assert_eq!(b.observation(), None);
        assert_eq!(b.finish(own, Ok::<_, SelectionError>(7)), Ok(true));
        assert_eq!(b.observation(), Some(&7));
        assert_eq!(a.observation(), None);
    }

    #[test]
    fn completing_a_refresh_never_restamps_an_expired_hint() {
        let mut slot = FreshHintSlot::default();
        let ticket = slot.begin_refresh();
        let started = Instant::now();
        let observation = FreshHint { started, hint: 9 };
        assert_eq!(slot.finish_refresh(ticket, Ok(observation)), Ok(true));
        let retained = slot.refresh.observation().unwrap();
        assert_eq!(retained.started, started);
        assert_eq!(retained.current_at(started + MAX_AGE), None);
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
