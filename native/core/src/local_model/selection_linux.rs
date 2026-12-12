//! Local file acquisition for a native picker. No renderer path or launch authority.
use super::{AuthorizedLocalSelection, FileStamp, ObservationError};
use rustix::fs::{fstatfs, openat2, Mode, OFlags, ResolveFlags, CWD};
use std::fs::File;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path};

/// Hold the exact object while the native user checks the size and confirms the read.
pub struct SelectedGguf(File, FileStamp);

fn checked_filesystem(file: &File) -> bool {
    // Linux magic.h: ext2/3/4, XFS, Btrfs, tmpfs. Refuse network and unknown types.
    fstatfs(file).is_ok_and(|fs| {
        matches!(
            fs.f_type as u32,
            0xef53 | 0x58465342 | 0x9123683e | 0x01021994
        )
    })
}

/// Retain a path-only handle. Callers must check the object type before use.
pub(crate) fn picker_handle(path: &Path) -> Result<File, ObservationError> {
    let invalid = ObservationError::InvalidSelection;
    if !path.is_absolute()
        || !path
            .to_str()
            .is_some_and(|s| s.len() < 4096 && !s.chars().any(char::is_control))
        || path.components().any(|part| part == Component::ParentDir)
    {
        return Err(invalid);
    }
    // On a cache miss, permit disk I/O only beneath a checked local root
    // without crossing a mount. Never open devices or FIFOs for reading.
    let flags = OFlags::PATH | OFlags::CLOEXEC;
    let resolve = ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    let fd = match openat2(
        CWD,
        path,
        flags,
        Mode::empty(),
        resolve | ResolveFlags::CACHED,
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::AGAIN) => {
            let root = File::open("/").map_err(|_| invalid)?;
            if !checked_filesystem(&root) {
                return Err(invalid);
            }
            let relative = path.strip_prefix("/").map_err(|_| invalid)?;
            openat2(
                &root,
                relative,
                flags,
                Mode::empty(),
                resolve | ResolveFlags::BENEATH | ResolveFlags::NO_XDEV,
            )
            .map_err(|_| invalid)?
        }
        Err(_) => return Err(invalid),
    };
    let file = File::from(fd);
    if !checked_filesystem(&file) {
        return Err(invalid);
    }
    Ok(file)
}

impl SelectedGguf {
    pub fn from_picker(path: &Path) -> Result<Self, ObservationError> {
        let invalid = ObservationError::InvalidSelection;
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
        {
            return Err(invalid);
        }
        let file = picker_handle(path)?;
        let meta = file.metadata().map_err(|_| invalid)?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() == 0 {
            return Err(invalid);
        }
        let stamp = FileStamp::capture(&file)?;
        Ok(Self(file, stamp))
    }

    pub fn bytes(&self) -> u64 {
        self.1.byte_len()
    }

    pub fn authorize(
        self,
        affirmative: bool,
    ) -> Result<AuthorizedLocalSelection, ObservationError> {
        if !affirmative {
            return Err(ObservationError::NotAuthorized);
        }
        let invalid = ObservationError::InvalidSelection;
        let expected = self.0.metadata().map_err(|_| invalid)?;
        // Reopen only our held descriptor, never the picker pathname.
        let file =
            File::open(format!("/proc/self/fd/{}", self.0.as_raw_fd())).map_err(|_| invalid)?;
        let actual = file.metadata().map_err(|_| invalid)?;
        if !actual.is_file()
            || actual.nlink() != 1
            || actual.dev() != expected.dev()
            || actual.ino() != expected.ino()
        {
            return Err(invalid);
        }
        self.1.verify(&file)?;
        AuthorizedLocalSelection::from_open_files(true, vec![file], self.bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn no_read_authority_on_refusal_or_mutation_during_confirmation() {
        let dir = std::env::temp_dir().join(format!("gguf-change-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("x.gguf");
        fs::write(&path, b"synthetic").unwrap();
        let hold = || {
            let file = File::open(&path).unwrap();
            let stamp = FileStamp::capture(&file).unwrap();
            SelectedGguf(file, stamp)
        };
        assert!(matches!(
            hold().authorize(false),
            Err(ObservationError::NotAuthorized)
        ));
        assert!(hold().authorize(true).is_ok());
        let selected = hold();
        fs::write(&path, b"changed length").unwrap();
        assert!(selected.authorize(true).is_err());
        let selected = hold();
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"new file").unwrap();
        assert!(selected.authorize(true).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_aliases_devices_directories_and_relative_paths() {
        let dir = std::env::temp_dir().join(format!("gguf-links-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("x.gguf");
        fs::write(&file, b"synthetic").unwrap();
        symlink(&file, dir.join("alias.gguf")).unwrap();
        symlink(&dir, dir.join("alias")).unwrap();
        fs::create_dir(dir.join("directory.gguf")).unwrap();
        fs::write(dir.join("empty.gguf"), b"").unwrap();
        rustix::fs::mkfifoat(CWD, dir.join("pipe.gguf"), Mode::RUSR).unwrap();
        for path in [
            "alias.gguf",
            "alias/x.gguf",
            "directory.gguf",
            "empty.gguf",
            "pipe.gguf",
        ] {
            assert!(SelectedGguf::from_picker(&dir.join(path)).is_err());
        }
        assert!(SelectedGguf::from_picker(Path::new("x.gguf")).is_err());
        fs::hard_link(&file, dir.join("hard.gguf")).unwrap();
        assert!(SelectedGguf::from_picker(&file).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
