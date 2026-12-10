//! Metadata-only acquisition beneath an already approved native directory handle.
//! No picker, renderer path authority, execution, content read or installation.

use std::{fs::File, path::Path, time::Instant};

#[cfg(target_os = "linux")]
mod tree;

/// One bounded traversal of an already authorized model directory. Counts
/// directory entries, not distinct files or verified/installed models.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModelTreeHint {
    pub regular_gguf_entries: usize,
    pub visited_entries: usize,
    /// Links, inaccessible entries, changed types or unsupported objects
    /// were excluded. No file contents or names are returned.
    pub incomplete: bool,
    pub truncated: bool,
}

pub struct ModelTreeObservation {
    started_at: Instant,
    hint: ModelTreeHint,
}

impl ModelTreeObservation {
    pub fn current(&self) -> Option<&ModelTreeHint> {
        self.current_at(Instant::now())
    }

    fn current_at(&self, now: Instant) -> Option<&ModelTreeHint> {
        (now.checked_duration_since(self.started_at)? < super::METADATA_MAX_AGE)
            .then_some(&self.hint)
    }
}

/// One-use, in-process correlation token for a nested tree refresh.
/// It neither establishes authorization nor grants filesystem access.
#[must_use]
pub struct ModelTreeRefreshTicket(std::sync::Arc<()>);

/// Native presentation state. Begin synchronously before dispatching a
/// blocking tree scan; never let a cancelled, failed or obsolete scan
/// restore an earlier selected root's metadata.
#[derive(Default)]
pub struct ModelTreeSlot {
    refresh: super::RefreshSlot<ModelTreeObservation>,
}

impl ModelTreeSlot {
    pub fn begin_refresh(&mut self) -> ModelTreeRefreshTicket {
        ModelTreeRefreshTicket(self.refresh.begin())
    }

    /// Keep the actual acquisition timestamp. A current failure leaves the
    /// slot empty and returns that error; an obsolete completion, including
    /// a failed one, returns Ok(false) without changing current state.
    pub fn finish_refresh(
        &mut self, ticket: ModelTreeRefreshTicket,
        result: Result<ModelTreeObservation, PathSelectionError>,
    ) -> Result<bool, PathSelectionError> {
        match result {
            Ok(observation) => Ok(self.refresh.finish(ticket.0, Some(observation))),
            Err(error) => {
                if self.refresh.finish(ticket.0, None) { Err(error) }
                else { Ok(false) }
            }
        }
    }

    pub fn current(&self) -> Option<&ModelTreeHint> {
        self.refresh.observation.as_ref()?.current()
    }

    pub fn invalidate(&mut self) { self.refresh.invalidate(); }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    use std::time::Duration;

    fn observation(started_at: Instant, count: usize) -> ModelTreeObservation {
        ModelTreeObservation {
            started_at,
            hint: ModelTreeHint { regular_gguf_entries: count, visited_entries: count,
                ..Default::default() },
        }
    }

    #[test]
    fn tree_refresh_rejects_late_foreign_and_cancelled_completions() {
        let now = Instant::now();
        let mut a = ModelTreeSlot::default();
        let mut b = ModelTreeSlot::default();
        let old = a.begin_refresh();
        let current = a.begin_refresh();
        let foreign = b.begin_refresh();
        assert_eq!(a.finish_refresh(old, Ok(observation(now, 1))), Ok(false));
        assert_eq!(a.finish_refresh(foreign, Err(PathSelectionError::Unavailable)), Ok(false));
        assert!(a.current().is_none());
        assert_eq!(a.finish_refresh(current, Ok(observation(now, 2))), Ok(true));
        assert_eq!(a.current().unwrap().regular_gguf_entries, 2);
        let cancelled = a.begin_refresh();
        a.invalidate();
        assert_eq!(a.finish_refresh(cancelled, Ok(observation(now, 3))), Ok(false));
        assert!(a.current().is_none());
        assert!(b.current().is_none());
    }

    #[test]
    fn tree_refresh_failure_clears_previous_result_and_consumes_ticket() {
        let now = Instant::now();
        let mut slot = ModelTreeSlot::default();
        let first = slot.begin_refresh();
        assert_eq!(slot.finish_refresh(first, Ok(observation(now, 2))), Ok(true));
        let next = slot.begin_refresh();
        assert!(slot.current().is_none());
        assert_eq!(slot.finish_refresh(next, Err(PathSelectionError::Unavailable)),
            Err(PathSelectionError::Unavailable));
        assert!(slot.current().is_none());
    }

    #[test]
    fn tree_refresh_does_not_restamp_expired_observations() {
        let now = Instant::now();
        let mut slot = ModelTreeSlot::default();
        let ticket = slot.begin_refresh();
        let expired = now.checked_sub(Duration::from_secs(31)).unwrap_or(now);
        assert_eq!(slot.finish_refresh(ticket, Ok(observation(expired, 1))), Ok(true));
        let retained = slot.refresh.observation.as_ref().unwrap();
        assert_eq!(retained.started_at, expired);
        assert!(retained.current_at(expired + super::super::METADATA_MAX_AGE).is_none());
    }
}

/// A separate explicit approval must cover inspecting the selected directory
/// and its descendants. The trusted native caller owns initial acquisition
/// and must not supply a broad private root or a remote filesystem.
/// Never execute/open model contents, follow links, cross mounts, or persist
/// names. Unsupported platforms abstain. Blocking I/O belongs off the UI thread.
pub fn inspect_model_tree(
    affirmative: bool,
    directory: File,
) -> Result<ModelTreeObservation, PathSelectionError> {
    if !affirmative {
        return Err(PathSelectionError::NotAuthorized);
    }
    let started_at = Instant::now();
    #[cfg(target_os = "linux")]
    {
        let hint = tree::scan(&directory, 2048, 8)?;
        let observation = ModelTreeObservation { started_at, hint };
        if observation.current().is_none() {
            return Err(PathSelectionError::Unavailable);
        }
        Ok(observation)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (directory, started_at);
        Err(PathSelectionError::UnsupportedPlatform)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionKind {
    ModelDirectory,
    RuntimeFile,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathSelectionError {
    NotAuthorized,
    InvalidSelection,
    UnsupportedPlatform,
    UnsupportedFilesystem,
    Unavailable,
}

/// Consumes the approval and anchor to acquire precisely the selected object.
/// The trusted native caller must obtain a fresh affirmative decision covering
/// the exact relative selection and an already acquired, narrowly scoped local
/// directory handle. Never supply an unrestricted root or renderer-chosen path.
///
/// Linux resolves the path atomically beneath the anchor, without symlink,
/// magic-link or mount traversal. It returns an O_PATH metadata-only handle;
/// this is not a readable executable/model handle. The existing core discovery
/// observers may consume it, but verification and execution require separate
/// authority. Filesystem type is only a conservative reported classification,
/// not proof of physical locality. No fallback to ordinary path reopening.
pub fn acquire_selected_handle(
    affirmative: bool,
    anchor: File,
    relative: &Path,
    kind: SelectionKind,
) -> Result<File, PathSelectionError> {
    if !affirmative {
        return Err(PathSelectionError::NotAuthorized);
    }
    #[cfg(target_os = "linux")]
    {
        linux::acquire(anchor, relative, kind)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (anchor, relative, kind);
        Err(PathSelectionError::UnsupportedPlatform)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags};
    use std::os::unix::ffi::OsStrExt;

    const MAX_PATH_BYTES: usize = 4096;
    const MAX_COMPONENTS: usize = 16;
    const MAX_COMPONENT_BYTES: usize = 255;

    pub(super) fn valid_relative(path: &Path) -> bool {
        // Validate the actual Unix bytes before Path can normalize components.
        let bytes = path.as_os_str().as_bytes();
        !bytes.is_empty() && bytes.len() <= MAX_PATH_BYTES
            && !bytes.contains(&0)
            && bytes.split(|&b| b == b'/').count() <= MAX_COMPONENTS
            && bytes.split(|&b| b == b'/').all(|part|
                !part.is_empty() && part.len() <= MAX_COMPONENT_BYTES
                && part != b"." && part != b"..")
    }

    fn supported_filesystem(magic: u32) -> bool {
        // Linux UAPI include/uapi/linux/magic.h. A small explicit supported
        // list, not a general test of physical locality. Overlay, FUSE,
        // automount, network and unknown types abstain.
        matches!(magic,
            0x0000_EF53 | // ext2/ext3/ext4
            0x5846_5342 | // XFS
            0x9123_683E | // Btrfs
            0x0102_1994 | // tmpfs
            0xF2F5_2010   // F2FS
        )
    }

    pub(super) fn filesystem(file: &File) -> Result<u32, PathSelectionError> {
        let magic = fstatfs(file).map_err(|_| PathSelectionError::Unavailable)?.f_type as u32;
        if !supported_filesystem(magic) {
            return Err(PathSelectionError::UnsupportedFilesystem);
        }
        Ok(magic)
    }

    pub(super) fn confined_resolve() -> ResolveFlags {
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS |
            ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV
    }

    pub(super) fn acquire(
        anchor: File, relative: &Path, kind: SelectionKind,
    ) -> Result<File, PathSelectionError> {
        if !valid_relative(relative) {
            return Err(PathSelectionError::InvalidSelection);
        }
        if !anchor.metadata().map_err(|_| PathSelectionError::Unavailable)?.is_dir() {
            return Err(PathSelectionError::InvalidSelection);
        }
        // This is a second check of the trusted caller's already acquired
        // local root, not a network-filesystem detection or path scanner.
        let filesystem_type = filesystem(&anchor)?;
        let mut flags = OFlags::PATH | OFlags::CLOEXEC;
        if kind == SelectionKind::ModelDirectory {
            flags |= OFlags::DIRECTORY;
        }
        let fd = openat2(
            &anchor, relative, flags, Mode::empty(),
            confined_resolve(),
        ).map_err(|_| PathSelectionError::Unavailable)?;
        let file = File::from(fd);
        let meta = file.metadata().map_err(|_| PathSelectionError::Unavailable)?;
        let expected = match kind {
            SelectionKind::ModelDirectory => meta.is_dir(),
            SelectionKind::RuntimeFile => meta.is_file(),
        };
        if !expected {
            return Err(PathSelectionError::InvalidSelection);
        }
        if filesystem(&file)? != filesystem_type {
            return Err(PathSelectionError::UnsupportedFilesystem);
        }
        Ok(file)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{fs, io::Read, os::unix::{fs::symlink, net::UnixListener},
            path::PathBuf, sync::atomic::{AtomicU64, Ordering},
            time::{SystemTime, UNIX_EPOCH}};

        static SEQ: AtomicU64 = AtomicU64::new(0);
        struct Temp(PathBuf);
        impl Temp {
            fn new() -> Self {
                // Use a supported local filesystem in CI, with tmpfs as a
                // fallback if the ordinary temporary root is an overlay.
                let base = std::env::temp_dir();
                let base = if File::open(&base).ok().is_some_and(|f| filesystem(&f).is_ok()) {
                    base
                } else {
                    PathBuf::from("/dev/shm")
                };
                let path = base.join(format!("autoference-selected-handle-{}-{}-{}",
                    std::process::id(),
                    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                    SEQ.fetch_add(1, Ordering::Relaxed)));
                fs::create_dir(&path).unwrap();
                Self(path)
            }
            fn anchor(&self) -> File { File::open(&self.0).unwrap() }
        }
        impl Drop for Temp {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }

        #[test]
        fn rejects_ambiguous_or_unbounded_relative_selections_before_lookup() {
            let fixture = Temp::new();
            for path in ["", "/", "/tmp", ".", "..", "a/../b", "a/./b", "a//b",
                "a/", "a\0b"] {
                assert!(matches!(acquire_selected_handle(true, fixture.anchor(), Path::new(path),
                    SelectionKind::RuntimeFile), Err(PathSelectionError::InvalidSelection)));
            }
            let long = "x".repeat(MAX_COMPONENT_BYTES + 1);
            let deep = vec!["x"; MAX_COMPONENTS + 1].join("/");
            assert!(!valid_relative(Path::new(&long)));
            assert!(!valid_relative(Path::new(&deep)));
            assert!(matches!(acquire_selected_handle(false, fixture.anchor(),
                Path::new("not-opened"), SelectionKind::RuntimeFile),
                Err(PathSelectionError::NotAuthorized)));
        }

        #[test]
        fn opens_only_metadata_handles_of_the_approved_kind() {
            let fixture = Temp::new();
            fs::create_dir(fixture.0.join("models")).unwrap();
            fs::write(fixture.0.join("models/runtime"), b"fixture").unwrap();
            let dir = acquire_selected_handle(true, fixture.anchor(), Path::new("models"),
                SelectionKind::ModelDirectory).unwrap();
            assert!(dir.metadata().unwrap().is_dir());
            let mut file = acquire_selected_handle(true, fixture.anchor(), Path::new("models/runtime"),
                SelectionKind::RuntimeFile).unwrap();
            assert!(file.metadata().unwrap().is_file());
            assert!(file.read(&mut [0u8; 1]).is_err());
            assert!(acquire_selected_handle(true, fixture.anchor(), Path::new("models/runtime"),
                SelectionKind::ModelDirectory).is_err());
            assert!(acquire_selected_handle(true, fixture.anchor(), Path::new("models"),
                SelectionKind::RuntimeFile).is_err());
        }

        #[test]
        fn refuses_parent_and_leaf_symlinks_and_special_objects() {
            let fixture = Temp::new();
            fs::create_dir(fixture.0.join("actual")).unwrap();
            fs::write(fixture.0.join("actual/model.gguf"), b"fixture").unwrap();
            symlink(fixture.0.join("actual"), fixture.0.join("alias")).unwrap();
            symlink("actual/model.gguf", fixture.0.join("alias.gguf")).unwrap();
            let _socket = UnixListener::bind(fixture.0.join("socket")).unwrap();
            for path in ["alias/model.gguf", "alias.gguf", "socket", "missing"] {
                assert!(acquire_selected_handle(true, fixture.anchor(), Path::new(path),
                    SelectionKind::RuntimeFile).is_err());
            }
            assert!(acquire_selected_handle(true, fixture.anchor(), Path::new("alias"),
                SelectionKind::ModelDirectory).is_err());
        }

        #[test]
        fn renamed_anchor_is_not_reopened_by_its_original_path() {
            let fixture = Temp::new();
            let selected = fixture.0.join("selected");
            let previous = fixture.0.join("previous");
            fs::create_dir(&selected).unwrap();
            fs::write(selected.join("runtime"), b"original").unwrap();
            let anchor = File::open(&selected).unwrap();
            fs::rename(&selected, &previous).unwrap();
            fs::create_dir(&selected).unwrap();
            fs::write(selected.join("runtime"), b"replacement").unwrap();
            let observed = acquire_selected_handle(true, anchor, Path::new("runtime"),
                SelectionKind::RuntimeFile).unwrap();
            assert_eq!(observed.metadata().unwrap().len(), 8);
        }

        #[test]
        fn nested_walk_counts_only_confined_regular_model_entries() {
            let fixture = Temp::new();
            fs::create_dir(fixture.0.join("chosen")).unwrap();
            fs::create_dir(fixture.0.join("chosen/nested")).unwrap();
            fs::create_dir(fixture.0.join("other")).unwrap();
            fs::write(fixture.0.join("chosen/direct.gguf"), b"fixture").unwrap();
            fs::write(fixture.0.join("chosen/nested/nested.GGUF"), b"fixture").unwrap();
            fs::write(fixture.0.join("other/private.gguf"), b"fixture").unwrap();
            fs::write(fixture.0.join("chosen/ordinary.txt"), b"ignored").unwrap();
            symlink("../other", fixture.0.join("chosen/escape")).unwrap();
            symlink("../other/private.gguf", fixture.0.join("chosen/alias.gguf")).unwrap();
            let _socket = UnixListener::bind(fixture.0.join("chosen/special.gguf")).unwrap();
            let selected = acquire_selected_handle(true, fixture.anchor(), Path::new("chosen"),
                SelectionKind::ModelDirectory).unwrap();
            let observation = inspect_model_tree(true, selected).unwrap();
            let hint = observation.current().unwrap();
            assert_eq!(hint.regular_gguf_entries, 2);
            assert_eq!(hint.visited_entries, 7);
            assert!(hint.incomplete);
            assert!(!hint.truncated);
            let debug = format!("{hint:?}");
            for name in ["chosen", "private.gguf", "nested.GGUF", "escape"] {
                assert!(!debug.contains(name));
            }
        }

        #[test]
        fn tree_bounds_are_global_and_depth_is_explicit() {
            let fixture = Temp::new();
            fs::create_dir(fixture.0.join("a")).unwrap();
            fs::create_dir(fixture.0.join("a/b")).unwrap();
            fs::write(fixture.0.join("a/b/hidden.gguf"), b"fixture").unwrap();
            fs::write(fixture.0.join("a/visible.gguf"), b"fixture").unwrap();
            let result = super::super::tree::scan(&fixture.anchor(), 2048, 1).unwrap();
            assert_eq!(result.regular_gguf_entries, 1);
            assert!(result.truncated);
            let result = super::super::tree::scan(&fixture.anchor(), 2, 8).unwrap();
            assert_eq!(result.visited_entries, 2);
            assert!(result.truncated);
            assert!(result.regular_gguf_entries <= 1);
        }

        #[test]
        fn tree_observation_expires_at_the_shared_metadata_freshness_boundary() {
            let started_at = Instant::now();
            let observation = ModelTreeObservation {
                started_at,
                hint: ModelTreeHint::default(),
            };
            assert!(observation.current_at(started_at).is_some());
            assert!(observation.current_at(started_at +
                super::super::super::METADATA_MAX_AGE).is_none());
        }

        #[test]
        fn tree_authorization_and_selected_handle_survive_root_rename() {
            let fixture = Temp::new();
            fs::create_dir(fixture.0.join("chosen")).unwrap();
            fs::write(fixture.0.join("chosen/original.gguf"), b"fixture").unwrap();
            let selected = acquire_selected_handle(true, fixture.anchor(), Path::new("chosen"),
                SelectionKind::ModelDirectory).unwrap();
            assert!(matches!(inspect_model_tree(false, fixture.anchor()),
                Err(PathSelectionError::NotAuthorized)));
            fs::rename(fixture.0.join("chosen"), fixture.0.join("old")).unwrap();
            fs::create_dir(fixture.0.join("chosen")).unwrap();
            fs::write(fixture.0.join("chosen/replacement-one.gguf"), b"fixture").unwrap();
            fs::write(fixture.0.join("chosen/replacement-two.gguf"), b"fixture").unwrap();
            let observation = inspect_model_tree(true, selected).unwrap();
            assert_eq!(observation.current().unwrap().regular_gguf_entries, 1);
            let invalid = File::open(fixture.0.join("old/original.gguf")).unwrap();
            assert!(matches!(inspect_model_tree(true, invalid), Err(PathSelectionError::InvalidSelection)));
        }

        #[test]
        fn filesystem_classification_abstains_on_network_overlay_and_unknown() {
            for supported in [0xEF53, 0x58465342, 0x9123683E, 0x01021994, 0xF2F52010] {
                assert!(supported_filesystem(supported));
            }
            // NFS, CIFS, FUSE, overlayfs, autofs and unknown.
            for unsupported in [0x6969, 0xFF534D42, 0x65735546, 0x794C7630, 0x0187, 0] {
                assert!(!supported_filesystem(unsupported));
            }
        }
    }
}
