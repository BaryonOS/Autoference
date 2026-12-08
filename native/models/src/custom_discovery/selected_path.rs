//! Metadata-only acquisition beneath an already approved native directory handle.
//! No picker, renderer path authority, execution, content read or installation.

use std::{fs::File, path::Path};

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

    fn valid_relative(path: &Path) -> bool {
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

    fn filesystem(file: &File) -> Result<u32, PathSelectionError> {
        let magic = fstatfs(file).map_err(|_| PathSelectionError::Unavailable)?.f_type as u32;
        if !supported_filesystem(magic) {
            return Err(PathSelectionError::UnsupportedFilesystem);
        }
        Ok(magic)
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
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS |
                ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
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
