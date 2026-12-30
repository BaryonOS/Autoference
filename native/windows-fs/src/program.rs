//! What Windows says about an open file and about a program we started.
use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{FileIdInfo, GetFileInformationByHandleEx, GetFinalPathNameByHandleW, FILE_ID_INFO};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::ProcessStatus::{K32EnumProcessModulesEx, K32GetModuleFileNameExW, LIST_MODULES_ALL};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// Calls `fill` with a buffer and its length; it answers the length it wrote.
fn text(fill: impl FnOnce(*mut u16, u32) -> u32) -> io::Result<PathBuf> {
    let mut buffer = [0u16; 4096];
    match fill(buffer.as_mut_ptr(), buffer.len() as u32) as usize {
        0 => Err(io::Error::last_os_error()),
        // As long as the buffer means cut off.
        length if length < buffer.len() => Ok(OsString::from_wide(&buffer[..length]).into()),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// The path of an open file or folder on a drive with a letter, without links,
/// in the form ordinary programs take (`C:\...`). It stays right only while the
/// file is held open without sharing deletion.
pub fn path_of(file: &impl AsRawHandle) -> io::Result<PathBuf> {
    // SAFETY: a live handle and a buffer with its length; zero asks for the drive-letter form.
    let path = text(|buffer, length| unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), buffer, length, 0) })?;
    let plain = path.to_str().and_then(|path| path.strip_prefix(r"\\?\"))
        .filter(|path| path.as_bytes().get(1..3) == Some(&b":\\"[..]));
    plain.map(PathBuf::from).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The folder for this person's data that stays on this computer. Windows says
/// so, not the environment of the program.
pub fn local_data() -> io::Result<PathBuf> {
    let mut path: *mut u16 = null_mut();
    // SAFETY: a known folder of the current user and a live place for the result.
    let result = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT as u32, null_mut(), &mut path) };
    let found = (result >= 0 && !path.is_null()).then(|| {
        // SAFETY: on success a text that ends with a zero.
        let length = (0..).take_while(|&at| unsafe { *path.add(at) } != 0).count();
        // SAFETY: as many characters as were just counted.
        PathBuf::from(OsString::from_wide(unsafe { std::slice::from_raw_parts(path, length) }))
    });
    // SAFETY: Windows allocated it, and asks to free it also after a failure; null is allowed.
    unsafe { CoTaskMemFree(path.cast()) };
    found.ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Whether both handles are of one file, whatever its path is now.
pub fn same_file(one: &impl AsRawHandle, other: &impl AsRawHandle) -> io::Result<bool> {
    let id = |handle: HANDLE| {
        let mut id = FILE_ID_INFO::default();
        // SAFETY: a live handle and a structure of the given size.
        if unsafe { GetFileInformationByHandleEx(handle, FileIdInfo, (&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((id.VolumeSerialNumber, id.FileId.Identifier))
    };
    Ok(id(one.as_raw_handle())? == id(other.as_raw_handle())?)
}

/// Keep the original file ID live without blocking a later delete open.
pub struct RemovalTarget(std::fs::File);

impl RemovalTarget {
    pub fn capture(created: &std::fs::File, path: &Path) -> io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES};
        let marker = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
        if !same_file(created, &marker)? { return Err(io::ErrorKind::InvalidData.into()); }
        Ok(Self(marker))
    }

    /// Mark only the verified object for deletion. Never reopen by name after the check.
    pub fn discard(self, path: &Path) -> io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{SetFileInformationByHandle, FileDispositionInfo,
            DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES};
        let file = std::fs::OpenOptions::new().access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
        if !same_file(&self.0, &file)? { return Err(io::ErrorKind::InvalidData.into()); }
        let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
        // SAFETY: the checked handle and initialized disposition live through the synchronous call.
        if unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo,
            (&raw const info).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Whether the program still runs. Does not take its exit code.
pub fn running(child: &Child) -> bool {
    // SAFETY: the child owns a live process handle; no waiting.
    unsafe { WaitForSingleObject(child.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

/// The folder of Windows itself, not what the environment says it is.
pub fn windows_folder() -> io::Result<PathBuf> {
    system_folder()?.parent().map(Path::to_path_buf).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn system_folder() -> io::Result<PathBuf> {
    // SAFETY: a buffer with its length.
    text(|buffer, length| unsafe { GetSystemDirectoryW(buffer, length) })
}

/// A program started with pipes holds them as inheritable, so its own children
/// would get them too. Call it before starting one.
pub fn keep_own_streams() -> io::Result<()> {
    for stream in [io::stdin().as_raw_handle(), io::stdout().as_raw_handle(), io::stderr().as_raw_handle()] {
        // SAFETY: a standard handle of this program, which it never closes.
        if !stream.is_null() && unsafe { SetHandleInformation(stream, HANDLE_FLAG_INHERIT, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Whether every library in the program is one of `names` in `folder` or from
/// where only administrators can write: Windows' own library folder and its
/// side-by-side folder, and the folders for installed programs, from which
/// security software may add its own. An error means it could not be read.
///
/// shortcut: names the places instead of reading each file's access list.
pub fn libraries_known(child: &Child, folder: &Path, names: &[&str]) -> io::Result<bool> {
    let system = system_folder()?;
    let lower = |path: &Path| path.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase();
    let (folder, system) = (lower(folder), lower(&system));
    let (drive, windows) = (system.get(..2).unwrap_or_default(), system.rsplit_once('\\').map_or("", |parts| parts.0));
    let deep = [format!(r"{windows}\winsxs\"), format!(r"{drive}\program files\"), format!(r"{drive}\program files (x86)\")];
    Ok(libraries(child.as_raw_handle())?.iter().map(|path| lower(path)).all(|path| {
        let (beside, file) = path.rsplit_once('\\').unwrap_or_default();
        beside == folder && names.iter().any(|name| name.to_lowercase() == file) || beside == system || (!path.contains(r"\..") && deep.iter().any(|place| path.starts_with(place)))
    }))
}

/// The program file and every library now loaded in it.
fn libraries(process: HANDLE) -> io::Result<Vec<PathBuf>> {
    let mut modules = vec![std::ptr::null_mut(); 1024];
    let size = (modules.len() * size_of::<HANDLE>()) as u32;
    let mut needed = 0;
    // SAFETY: a live process handle, a buffer with its size in bytes and a live value.
    if unsafe { K32EnumProcessModulesEx(process, modules.as_mut_ptr(), size, &mut needed, LIST_MODULES_ALL) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if needed == 0 || needed > size { return Err(io::ErrorKind::InvalidData.into()); }
    modules.truncate(needed as usize / size_of::<HANDLE>());
    // SAFETY: the same process, a module it just listed, and a buffer with its length.
    modules.into_iter().map(|module| text(|buffer, length| unsafe { K32GetModuleFileNameExW(process, module, buffer, length) })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::{Command, Stdio};

    #[test]
    fn the_local_data_folder_is_a_folder_of_this_person() {
        let folder = local_data().unwrap();
        assert!(folder.is_absolute() && folder.is_dir(), "{folder:?}");
        assert_eq!(folder, PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()));
        // The supervisor asks with this environment, in this folder.
        let windows = windows_folder().unwrap();
        let answer = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "program::tests::local_data_for_a_child", "--ignored", "--nocapture"])
            .env_clear().env("SystemRoot", &windows).current_dir(&windows).output().unwrap();
        let said = String::from_utf8_lossy(&answer.stdout);
        assert!(said.contains(&format!("found {folder:?}")), "{said}");
    }

    #[test]
    #[ignore = "started by the test above"]
    fn local_data_for_a_child() { println!("found {:?}", local_data().unwrap()); }

    #[test]
    fn an_open_file_gives_its_plain_path() {
        let path = std::env::temp_dir().join(format!("autoference-path-{}-é.txt", std::process::id()));
        let file = fs::File::create(&path).unwrap();
        let read = path_of(&file).unwrap();
        assert!(!read.to_str().unwrap().contains('?'));
        assert_eq!(fs::canonicalize(&read).unwrap(), fs::canonicalize(&path).unwrap());
        drop(file);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_program_runs_until_it_ends_and_its_libraries_are_known_by_place() {
        // A copy of a Windows program outside the folders of Windows.
        let folder = std::env::temp_dir().join(format!("autoference-program-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let program = folder.join("copy.exe");
        fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe"), &program).unwrap();
        // Its long name, as in a real start: a temporary folder may have a short one too.
        let program = path_of(&fs::File::open(&program).unwrap()).unwrap();
        let mut child = Command::new(&program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        // Its first output comes after its libraries are loaded.
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut [0]).unwrap();
        assert!(running(&child));
        let own = program.parent().unwrap();
        assert!(libraries_known(&child, own, &["Copy.exe"]).unwrap());
        // In the folder, but not one of the checked files.
        assert!(!libraries_known(&child, own, &["other.exe"]).unwrap());
        // The program itself lies in a folder that was not named.
        assert!(!libraries_known(&child, &own.join("other"), &["copy.exe"]).unwrap());
        assert!(!libraries_known(&child, own.parent().unwrap(), &["copy.exe"]).unwrap());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!running(&child));
        assert!(libraries_known(&child, own, &["copy.exe"]).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
