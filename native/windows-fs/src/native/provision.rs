use super::{observe_object, private_descriptor_control, user_sid};
use super::{DirectoryChainEvidence, InspectError, LocalAllocation, ObjectKind};
use std::ffi::c_void;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{
        HANDLE, INVALID_HANDLE_VALUE, NTSTATUS, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
        STATUS_ACCESS_DENIED, STATUS_IO_REPARSE_TAG_NOT_HANDLED, STATUS_NOT_A_DIRECTORY,
        STATUS_REPARSE_POINT_ENCOUNTERED, STATUS_REPARSE_POINT_NOT_RESOLVED,
        STATUS_STOPPED_ON_SYMLINK, STATUS_SUCCESS, UNICODE_STRING,
    },
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        SE_DACL_PROTECTED,
    },
    Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
        FILE_SHARE_WRITE, READ_CONTROL, SYNCHRONIZE,
    },
};

pub const QUARANTINE_DIRECTORY: &str = "model-quarantine-v1";

// Native file-create constants from the Windows SDK's ntifs.h. The pinned
// binding gates NtCreateFile and its layouts on additional WDK features.
const FILE_OPEN_IF: u32 = 3;
const FILE_DIRECTORY_FILE: u32 = 0x0000_0001;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x0000_0020;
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

fn private_creation_descriptor(user: &[u8]) -> Result<LocalAllocation, InspectError> {
    let sid = sid_text(user)?;
    let sddl: Vec<u16> = format!("O:{sid}D:P(A;OICI;FA;;;{sid})")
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
    let descriptor = private_creation_descriptor(&user)?;

    let mut leaf: Vec<u16> = QUARANTINE_DIRECTORY.encode_utf16().collect();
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
        security_descriptor: descriptor.0,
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
            FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE,
            &attributes,
            &mut io_status,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            FILE_OPEN_IF,
            FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT,
            null(),
            0,
        )
    };
    if matches!(
        status,
        STATUS_ACCESS_DENIED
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
    if !matches!(io_status.information, FILE_OPENED | FILE_CREATED) {
        return Err(InspectError::UnsafeObject);
    }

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
