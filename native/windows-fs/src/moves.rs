//! Moves a file or a folder without ever replacing something else.
use std::{io, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

/// Moves within one volume and returns after Windows wrote the change. The caller
/// holds the parent folders, so that nobody can swap them meanwhile. A folder
/// moves only when nothing inside it is open.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |path: &Path| -> io::Result<Vec<u16>> {
        let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
        if !path.is_absolute() || text.contains(&0) { return Err(io::ErrorKind::InvalidInput.into()); }
        text.push(0);
        Ok(text)
    };
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: two strings that end in zero and outlive the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::windows::fs::OpenOptionsExt};

    #[test]
    fn nothing_is_replaced_and_an_open_part_holds_its_folder() {
        let root = std::env::temp_dir().join(format!("autoference-move-{}", std::process::id()));
        let (pending, done) = (root.join("pending"), root.join("done"));
        fs::create_dir_all(&pending).unwrap();
        fs::write(root.join("part"), "new").unwrap();
        fs::write(pending.join("part"), "kept").unwrap();
        assert!(move_new(&root.join("part"), &pending.join("part")).is_err());
        assert_eq!(fs::read_to_string(pending.join("part")).unwrap(), "kept");
        assert_eq!(fs::read_to_string(root.join("part")).unwrap(), "new");
        assert!(move_new(Path::new("part"), &root.join("other")).is_err());

        for share in [0, 7] {
            let open = fs::OpenOptions::new().read(true).share_mode(share).open(pending.join("part")).unwrap();
            assert!(move_new(&pending, &done).is_err(), "moved with share mode {share}");
            drop(open);
        }
        fs::create_dir(&done).unwrap();
        assert!(move_new(&pending, &done).is_err());
        fs::remove_dir(&done).unwrap();
        move_new(&pending, &done).unwrap();
        assert!(!pending.exists());
        assert_eq!(fs::read_to_string(done.join("part")).unwrap(), "kept");
        fs::remove_dir_all(root).unwrap();
    }
}
