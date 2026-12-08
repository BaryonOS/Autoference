//! Linux-only metadata traversal confined to a previously approved root.
use super::{linux::{confined_resolve, filesystem, valid_relative}, ModelTreeHint, PathSelectionError};
use rustix::fs::{openat2, Dir, FileType, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::{File, Metadata},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct DirectoryStamp {
    device: u64,
    inode: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl DirectoryStamp {
    fn from_metadata(meta: &Metadata) -> Result<Self, PathSelectionError> {
        if !meta.is_dir() {
            return Err(PathSelectionError::InvalidSelection);
        }
        Ok(Self {
            device: meta.dev(),
            inode: meta.ino(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }

    fn from_file(file: &File) -> Result<Self, PathSelectionError> {
        let meta = file.metadata().map_err(|_| PathSelectionError::Unavailable)?;
        Self::from_metadata(&meta)
    }
}

/// All lookups begin at the original selected directory handle. A queued
/// descendant is never reopened from an absolute path or a movable child
/// directory handle. The empty relative path is used internally for the root.
fn open_confined(
    root: &File, relative: &Path, flags: OFlags, root_filesystem: u32,
) -> Result<File, PathSelectionError> {
    let path = if relative.as_os_str().is_empty() {
        Path::new(".")
    } else {
        if !valid_relative(relative) {
            return Err(PathSelectionError::InvalidSelection);
        }
        relative
    };
    let fd = openat2(root, path, flags | OFlags::CLOEXEC, Mode::empty(),
        confined_resolve()).map_err(|_| PathSelectionError::Unavailable)?;
    let file = File::from(fd);
    if filesystem(&file)? != root_filesystem {
        return Err(PathSelectionError::UnsupportedFilesystem);
    }
    Ok(file)
}

// Cooperative freshness cutoff only: an in-progress kernel I/O operation
// cannot be preempted by this check.
fn check_age(started_at: Instant) -> Result<(), PathSelectionError> {
    if started_at.elapsed() >= super::super::METADATA_MAX_AGE {
        Err(PathSelectionError::Unavailable)
    } else {
        Ok(())
    }
}

pub(super) fn scan(
    root: &File, max_entries: usize, max_depth: usize,
) -> Result<ModelTreeHint, PathSelectionError> {
    if max_entries == 0 || max_entries > 2048 || max_depth > 8 {
        return Err(PathSelectionError::InvalidSelection);
    }
    let started_at = Instant::now();
    let root_stamp = DirectoryStamp::from_file(root)?;
    let root_filesystem = filesystem(root)?;
    let mut pending = vec![(PathBuf::new(), 0usize, root_stamp)];
    let mut inspected = Vec::new();
    let mut hint = ModelTreeHint::default();

    while let Some((relative, depth, expected)) = pending.pop() {
        check_age(started_at)?;
        let file = match open_confined(root, &relative,
            OFlags::RDONLY | OFlags::DIRECTORY, root_filesystem) {
            Ok(file) => file,
            Err(error) if relative.as_os_str().is_empty() => return Err(error),
            Err(_) => {
                hint.incomplete = true;
                continue;
            }
        };
        let observed = DirectoryStamp::from_file(&file)?;
        if observed != expected {
            return Err(PathSelectionError::Unavailable);
        }
        let mut entries = Dir::read_from(&file).map_err(|_| PathSelectionError::Unavailable)?;
        let mut exhausted = false;
        while let Some(entry) = entries.read() {
            check_age(started_at)?;
            let entry = match entry {
                Ok(value) => value,
                Err(_) => {
                    hint.incomplete = true;
                    break;
                }
            };
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            if hint.visited_entries == max_entries {
                hint.truncated = true;
                exhausted = true;
                break;
            }
            hint.visited_entries += 1;

            let name = OsStr::from_bytes(name);
            let gguf = Path::new(name).extension().is_some_and(|ext|
                ext.eq_ignore_ascii_case("gguf"));
            let kind = entry.file_type();
            match kind {
                FileType::Directory if depth == max_depth => {
                    hint.truncated = true;
                    continue;
                }
                FileType::RegularFile if !gguf => continue,
                FileType::RegularFile | FileType::Directory | FileType::Unknown => (),
                _ => {
                    // In particular, do not resolve symbolic links or open
                    // sockets, devices and other special objects.
                    hint.incomplete = true;
                    continue;
                }
            }
            let child = relative.join(name);
            if !valid_relative(&child) {
                hint.truncated = true;
                continue;
            }
            // O_PATH acquires metadata only, even if a directory entry races
            // with replacement by a special file. No model contents are read.
            let handle = match open_confined(root, &child, OFlags::PATH, root_filesystem) {
                Ok(value) => value,
                Err(_) => {
                    hint.incomplete = true;
                    continue;
                }
            };
            let meta = match handle.metadata() {
                Ok(value) => value,
                Err(_) => {
                    hint.incomplete = true;
                    continue;
                }
            };
            if entry.ino() == 0 || meta.ino() != entry.ino() ||
                (kind == FileType::RegularFile && !meta.is_file()) ||
                (kind == FileType::Directory && !meta.is_dir()) {
                hint.incomplete = true;
                continue;
            }
            if meta.is_dir() {
                if depth == max_depth {
                    hint.truncated = true;
                } else {
                    pending.push((child, depth + 1, DirectoryStamp::from_metadata(&meta)?));
                }
            } else if meta.is_file() {
                if gguf {
                    hint.regular_gguf_entries += 1;
                }
            } else {
                hint.incomplete = true;
            }
        }

        // Reading names may update atime; it must not change the directory's
        // identity or its metadata change/modify times. Do not retain counts
        // from an observed changed directory.
        if DirectoryStamp::from_file(&file)? != observed {
            return Err(PathSelectionError::Unavailable);
        }
        inspected.push((relative, observed));
        if exhausted {
            break;
        }
    }

    // Revalidate all visited directories beneath the original root. This
    // catches observed moves/replacements and changes during descendant
    // traversal, not all possible concurrent filesystem races. No atomic
    // inventory, hard I/O timeout or immutable file identity is established.
    for (relative, expected) in inspected {
        check_age(started_at)?;
        let file = open_confined(root, &relative,
            OFlags::PATH | OFlags::DIRECTORY, root_filesystem)?;
        if DirectoryStamp::from_file(&file)? != expected {
            return Err(PathSelectionError::Unavailable);
        }
    }
    check_age(started_at)?;
    Ok(hint)
}
