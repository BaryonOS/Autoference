use super::{check_private, observe_object, stage_name, private_descriptor_control, user_sid};
use super::{DirectoryChainEvidence, InspectError, LocalAllocation, ObjectIdentity, ObjectKind};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{
        HANDLE, INVALID_HANDLE_VALUE, NTSTATUS, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
        STATUS_ACCESS_DENIED, STATUS_FILE_IS_A_DIRECTORY, STATUS_IO_REPARSE_TAG_NOT_HANDLED,
        STATUS_NOT_A_DIRECTORY, STATUS_OBJECT_NAME_NOT_FOUND, STATUS_REPARSE_POINT_ENCOUNTERED,
        STATUS_REPARSE_POINT_NOT_RESOLVED, STATUS_STOPPED_ON_SYMLINK, STATUS_SUCCESS,
        UNICODE_STRING,
    },
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        SE_DACL_PROTECTED,
    },
    Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_READ_DATA,
        FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL, SYNCHRONIZE,
    },
};

pub const QUARANTINE_DIRECTORY: &str = "model-quarantine-v1";

// Native file-create constants from the Windows SDK's ntifs.h. The pinned
// binding gates NtCreateFile and its layouts on additional WDK features.
const FILE_OPEN: u32 = 1;
const FILE_CREATE: u32 = 2;
const FILE_OPEN_IF: u32 = 3;
const FILE_DIRECTORY_FILE: u32 = 0x0000_0001;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x0000_0020;
const FILE_NON_DIRECTORY_FILE: u32 = 0x0000_0040;
const FILE_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_OPENED: usize = 1;
const FILE_CREATED: usize = 2;

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: HANDLE,
    object_name: *const UNICODE_STRING,
    attributes: u32,
    security_descriptor: *const c_void,
    security_quality_of_service: *const c_void,
}

#[repr(C)]
struct IoStatusBlock {
    // The SDK union is NTSTATUS or PVOID and is never read by this adapter.
    status_or_pointer: *mut c_void,
    information: usize,
}

#[link(name = "ntdll")]
extern "system" {
    #[link_name = "NtCreateFile"]
    fn nt_create_file(
        file_handle: *mut HANDLE,
        desired_access: u32,
        object_attributes: *const ObjectAttributes,
        io_status: *mut IoStatusBlock,
        allocation_size: *const i64,
        file_attributes: u32,
        share_access: u32,
        create_disposition: u32,
        create_options: u32,
        ea_buffer: *const c_void,
        ea_length: u32,
    ) -> NTSTATUS;
}

pub(super) fn sid_text(user: &[u8]) -> Result<String, InspectError> {
    // user_sid has already validated the SID header and exact byte length.
    // Emit only numeric SID components into the SDDL.
    let authority = user[2..8]
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
    let authority = u32::try_from(authority).map_err(|_| InspectError::Unavailable)?;
    let mut sid = format!("S-1-{authority}");
    for subauthority in user[8..].chunks_exact(4) {
        let value = u32::from_le_bytes(subauthority.try_into().expect("four-byte subauthority"));
        use std::fmt::Write as _;
        write!(&mut sid, "-{value}").expect("writing to a String is infallible");
    }

    Ok(sid)
}

/// `inherit` is OICI for a folder and empty for a file.
fn private_creation_descriptor(user: &[u8], inherit: &str) -> Result<LocalAllocation, InspectError> {
    let sid = sid_text(user)?;
    let sddl: Vec<u16> = format!("O:{sid}D:P(A;{inherit};FA;;;{sid})")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor = null_mut();
    // SAFETY: NUL-terminated SDDL, valid output pointer and documented
    // revision. Success transfers a LocalFree-owned allocation.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
        || descriptor.is_null()
    {
        return Err(InspectError::Unavailable);
    }
    Ok(LocalAllocation(descriptor))
}

fn check_protected_directory(file: &File, user: &[u8]) -> Result<(), InspectError> {
    if private_descriptor_control(file.as_raw_handle(), user)? & SE_DACL_PROTECTED == 0 {
        return Err(InspectError::NonPrivate);
    }
    Ok(())
}

/// Open or create exactly one private quarantine child relative to the verified
/// parent handle. The caller retains the no-delete-sharing directory chain and
/// supplies a trusted native app-data parent with a protected private DACL.
pub fn provision_private_quarantine(
    chain: &DirectoryChainEvidence,
    parent: &File,
) -> Result<File, InspectError> {
    let (parent_before, relative) = observe_object(parent, ObjectKind::Directory)?;
    if !chain.last.same_object(&parent_before) || relative != chain.relative {
        return Err(InspectError::UnsafeObject);
    }
    let user = user_sid()?;
    check_protected_directory(parent, &user)?;
    let descriptor = private_creation_descriptor(&user, "OICI")?;

    let (child, _) = open_relative(
        parent,
        QUARANTINE_DIRECTORY,
        RelativeOpen::PrivateDirectory(&descriptor),
    )?
    .ok_or(InspectError::Unavailable)?;

    let (parent_after, observed_parent) = observe_object(parent, ObjectKind::Directory)?;
    let (child_id, observed_child) = observe_object(&child, ObjectKind::Directory)?;
    if !parent_before.same_object(&parent_after)
        || observed_parent != relative
        || !child_id.same_volume(&parent_after)
        || observed_child != format!("{relative}\\{QUARANTINE_DIRECTORY}")
        || user_sid()? != user
    {
        return Err(InspectError::UnsafeObject);
    }
    check_protected_directory(parent, &user)?;
    check_protected_directory(&child, &user)?;
    Ok(child)
}

/// Create one empty digest-named stage in the private folder, readable and
/// writable for this user only. An existing name is refused, never opened.
pub fn create_private_stage(
    chain: &DirectoryChainEvidence,
    root: &File,
    leaf: &str,
) -> Result<File, InspectError> {
    if !stage_name(leaf) {
        return Err(InspectError::UnsafeObject);
    }
    let descriptor = private_creation_descriptor(&user_sid()?, "")?;
    let (file, _) = open_relative(root, leaf, RelativeOpen::NewStage(&descriptor))?
        .ok_or(InspectError::Unavailable)?;
    super::inspect_private_stage_child(chain, root, &file, leaf)?;
    Ok(file)
}

/// Open or create Autoference's own folder at `path`, whose parent exists.
/// Only this user, the system and administrators may have any access, and
/// nothing is inherited from the parent; an existing folder that is more open
/// or inherits its access is refused, never changed. A link in the folder's own
/// place is refused.
///
/// While the returned handle is open Windows refuses to rename or delete the
/// folder or anything above it. The returned path is read back from the handle,
/// so it holds no link either. Use it only while the handle is open.
///
/// Others cannot make a folder this user owns, but where they may delete things
/// in the parent they can move this folder away between two uses and later put
/// it back, with an older decision in it. So give only a parent that others
/// cannot change, such as the local application data folder; this is not checked.
pub fn private_folder(path: &Path) -> Result<(File, PathBuf), InspectError> {
    private_folder_impl(path, false, check_protected_directory)
}

/// Like `private_folder`, but refuse an existing directory even if it is private.
pub fn create_private_folder(path: &Path) -> Result<(File, PathBuf), InspectError> {
    private_folder_impl(path, true, check_protected_directory)
}

fn private_folder_impl(
    path: &Path,
    require_new: bool,
    check: impl FnOnce(&File, &[u8]) -> Result<(), InspectError>,
) -> Result<(File, PathBuf), InspectError> {
    let name = path.file_name().and_then(|name| name.to_str()).ok_or(InspectError::UnsafeObject)?;
    if !path.is_absolute()
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| c.is_control() || r#"<>:"/|?*"#.contains(c))
    {
        return Err(InspectError::UnsafeObject);
    }
    let parent = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path.parent().ok_or(InspectError::UnsafeObject)?)
        .map_err(|_| InspectError::Unavailable)?;
    // A local NTFS folder, before anything is created in it.
    let (parent_id, parent_relative) = observe_object(&parent, ObjectKind::Directory)?;
    let user = user_sid()?;
    let descriptor = private_creation_descriptor(&user, "OICI")?;
    let (folder, created) = open_relative(&parent, name, RelativeOpen::PrivateDirectory(&descriptor))?
        .ok_or(InspectError::Unavailable)?;
    if require_new && !created {
        return Err(InspectError::UnsafeObject);
    }
    let verified = observe_object(&folder, ObjectKind::Directory)
        .and_then(|identity| check(&folder, &user).map(|()| identity));
    let (own, relative) = match verified {
        Ok(identity) => identity,
        Err(error) => {
            drop(folder);
            if created {
                // The parent remains pinned. Remove only an empty directory created by this call.
                let base = PathBuf::from(format!(r"\\?\Volume{{{}}}\{parent_relative}", parent_id.volume_guid));
                let _ = std::fs::remove_dir(base.join(name));
            }
            return Err(error);
        }
    };
    Ok((folder, format!(r"\\?\Volume{{{}}}\{relative}", own.volume_guid).into()))
}

#[test]
fn failed_private_check_removes_only_a_fresh_folder() {
    let path = std::env::temp_dir().join(format!("autoference-private-check-{}", std::process::id()));
    let reject = |_: &File, _: &[u8]| Err(InspectError::NonPrivate);
    for require_new in [false, true] {
        assert_eq!(private_folder_impl(&path, require_new, reject).err(), Some(InspectError::NonPrivate));
        assert!(!path.try_exists().unwrap());
    }
    let (folder, _) = create_private_folder(&path).unwrap();
    drop(folder);
    assert_eq!(create_private_folder(&path).err(), Some(InspectError::UnsafeObject));
    assert_eq!(private_folder_impl(&path, false, reject).err(), Some(InspectError::NonPrivate));
    std::fs::remove_dir(path).unwrap();
}

enum RelativeOpen<'a> {
    PrivateDirectory(&'a LocalAllocation),
    JournalMember,
    NewStage(&'a LocalAllocation),
}

/// The second return value reports creation by this call, including open-or-create.
fn open_relative(
    parent: &File,
    name: &str,
    operation: RelativeOpen<'_>,
) -> Result<Option<(File, bool)>, InspectError> {
    // Callers supply one checked name without a separator. Journal member handles
    // request data-read access to participate in sharing, but read no bytes.
    // They deny write and delete sharing for the observation's lifetime.
    let (access, sharing, disposition, kind, security_descriptor) = match operation {
        RelativeOpen::PrivateDirectory(descriptor) => (
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            FILE_OPEN_IF,
            FILE_DIRECTORY_FILE,
            descriptor.0.cast_const(),
        ),
        RelativeOpen::JournalMember => (
            FILE_READ_DATA,
            FILE_SHARE_READ,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
            null(),
        ),
        // Nobody else can open the content while this handle lives.
        RelativeOpen::NewStage(descriptor) => (
            FILE_GENERIC_READ | FILE_GENERIC_WRITE,
            0,
            FILE_CREATE,
            FILE_NON_DIRECTORY_FILE,
            descriptor.0.cast_const(),
        ),
    };
    let mut leaf: Vec<u16> = name.encode_utf16().collect();
    let leaf_bytes =
        u16::try_from(leaf.len() * size_of::<u16>()).map_err(|_| InspectError::UnsafeObject)?;
    let name = UNICODE_STRING {
        Length: leaf_bytes,
        MaximumLength: leaf_bytes,
        Buffer: leaf.as_mut_ptr(),
    };
    let attributes = ObjectAttributes {
        length: size_of::<ObjectAttributes>() as u32,
        root_directory: parent.as_raw_handle(),
        object_name: &name,
        attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        security_descriptor,
        security_quality_of_service: null(),
    };
    let mut handle = null_mut();
    let mut io_status = IoStatusBlock {
        status_or_pointer: null_mut(),
        information: 0,
    };
    // SAFETY: the retained parent, literal name and creation descriptor stay
    // live. The call is synchronous with valid initialized outputs. The
    // one-component lookup forbids reparses and has no path-based fallback.
    let status = unsafe {
        nt_create_file(
            &mut handle,
            access | FILE_READ_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE,
            &attributes,
            &mut io_status,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            sharing,
            disposition,
            kind | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT,
            null(),
            0,
        )
    };
    if disposition == FILE_OPEN && status == STATUS_OBJECT_NAME_NOT_FOUND {
        return Ok(None);
    }
    if matches!(
        status,
        STATUS_ACCESS_DENIED
            | STATUS_FILE_IS_A_DIRECTORY
            | STATUS_NOT_A_DIRECTORY
            | STATUS_IO_REPARSE_TAG_NOT_HANDLED
            | STATUS_REPARSE_POINT_ENCOUNTERED
            | STATUS_REPARSE_POINT_NOT_RESOLVED
            | STATUS_STOPPED_ON_SYMLINK
    ) {
        return Err(InspectError::UnsafeObject);
    }
    if status != STATUS_SUCCESS || handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(InspectError::Unavailable);
    }
    // SAFETY: successful NtCreateFile returned a new owned handle.
    let child = File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
    let created = match io_status.information {
        FILE_OPENED => false,
        FILE_CREATED if disposition != FILE_OPEN => true,
        _ => return Err(InspectError::UnsafeObject),
    };
    Ok(Some((child, created)))
}

// Fixed AUMJ database and SQLite sidecar names shared with Unix quarantine.
const JOURNAL_MEMBERS: [&str; 4] = [
    "model-stage.sqlite3",
    "model-stage.sqlite3-journal",
    "model-stage.sqlite3-wal",
    "model-stage.sqlite3-shm",
];

/// Retained read-only identity evidence for the existing journal and its
/// observed sidecars. No journal contents or mutation authority are exposed.
pub struct PrivateJournalFiles {
    root: ObjectIdentity,
    members: [Option<(File, ObjectIdentity)>; JOURNAL_MEMBERS.len()],
}

impl PrivateJournalFiles {
    /// Observe the fixed journal under an already retained private quarantine
    /// chain. A missing database or an unsafe member prevents acquisition.
    pub fn capture(chain: &DirectoryChainEvidence, root: &File) -> Result<Self, InspectError> {
        let user = user_sid()?;
        let root_id = check_journal_root(chain, root, &user)?;
        let mut members = std::array::from_fn(|_| None);
        for (slot, leaf) in members.iter_mut().zip(JOURNAL_MEMBERS) {
            *slot = open_journal_member(chain, root, &root_id, &user, leaf)?;
        }
        if members[0].is_none() {
            return Err(InspectError::UnsafeObject);
        }
        let binding = Self {
            root: root_id,
            members,
        };
        binding.revalidate(chain, root)?;
        Ok(binding)
    }

    /// Check the exact directory and member set, including names absent when
    /// captured. This snapshot cannot authorize SQLite opens or mutations.
    pub fn revalidate(
        &self,
        chain: &DirectoryChainEvidence,
        root: &File,
    ) -> Result<(), InspectError> {
        let user = user_sid()?;
        if !self
            .root
            .same_object(&check_journal_root(chain, root, &user)?)
        {
            return Err(InspectError::UnsafeObject);
        }
        for (held, leaf) in self.members.iter().zip(JOURNAL_MEMBERS) {
            match (
                held,
                open_journal_member(chain, root, &self.root, &user, leaf)?,
            ) {
                (Some((_handle, previous)), Some((_current, identity)))
                    if previous.same_object(&identity) => {}
                (None, None) => {}
                _ => return Err(InspectError::UnsafeObject),
            }
        }
        if !self
            .root
            .same_object(&check_journal_root(chain, root, &user)?)
            || user_sid()? != user
        {
            return Err(InspectError::UnsafeObject);
        }
        Ok(())
    }
}

fn check_journal_root(
    chain: &DirectoryChainEvidence,
    root: &File,
    user: &[u8],
) -> Result<ObjectIdentity, InspectError> {
    let (identity, relative) = observe_object(root, ObjectKind::Directory)?;
    if !chain.last.same_object(&identity)
        || relative != chain.relative
        || relative.rsplit('\\').next() != Some(QUARANTINE_DIRECTORY)
    {
        return Err(InspectError::UnsafeObject);
    }
    check_protected_directory(root, user)?;
    Ok(identity)
}

fn open_journal_member(
    chain: &DirectoryChainEvidence,
    root: &File,
    root_id: &ObjectIdentity,
    user: &[u8],
    leaf: &str,
) -> Result<Option<(File, ObjectIdentity)>, InspectError> {
    let Some((file, _)) = open_relative(root, leaf, RelativeOpen::JournalMember)? else {
        return Ok(None);
    };
    let (identity, relative) = observe_object(&file, ObjectKind::StageFile)?;
    if !root_id.same_volume(&identity) || relative != format!("{}\\{leaf}", chain.relative) {
        return Err(InspectError::UnsafeObject);
    }
    check_private(file.as_raw_handle(), user)?;
    Ok(Some((file, identity)))
}
