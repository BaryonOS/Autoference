//! Native Windows handle observation and fixed-child provisioning.
//! Raw pointers and account identities stay within this boundary.
mod provision;
pub use provision::{create_private_folder, create_private_stage, private_folder, provision_private_quarantine, PrivateJournalFiles, QUARANTINE_DIRECTORY};

use crate::policy::{private_acl,sid_at};
use std::{ffi::c_void,fs::File,mem::size_of,os::windows::io::{AsRawHandle,FromRawHandle,OwnedHandle},
    ptr::null_mut,slice};
use windows_sys::Win32::{
    Foundation::{GetLastError,LocalFree,ERROR_NO_TOKEN,HANDLE},
    Security::{GetAce,GetAclInformation,GetSecurityDescriptorControl,GetSecurityDescriptorLength,GetTokenInformation,
        IsValidSecurityDescriptor,TokenUser,TOKEN_QUERY,TOKEN_USER,ACL,DACL_SECURITY_INFORMATION,
        OWNER_SECURITY_INFORMATION,ACL_SIZE_INFORMATION,ACL_REVISION_INFORMATION,AclSizeInformation,AclRevisionInformation},
    Security::Authorization::{GetSecurityInfo,SE_FILE_OBJECT},
    Storage::FileSystem::{GetFileInformationByHandle,GetFileInformationByHandleEx,GetFileType,
        GetFinalPathNameByHandleW,GetDriveTypeW,GetVolumeInformationByHandleW,
        BY_HANDLE_FILE_INFORMATION,FILE_ID_INFO,FileIdInfo,FILE_TYPE_DISK},
    System::Threading::{GetCurrentProcess,GetCurrentThread,OpenProcessToken,OpenThreadToken},
    System::Memory::LocalSize,
};
const MAX_SD:usize=128*1024;
const REPARSE:u32=0x400;
const DIRECTORY:u32=0x10;
const PERSISTENT_ACLS:u32=0x8;
const VOLUME_NAME_GUID:u32=1;
const DRIVE_FIXED:u32=3;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum InspectError {Unavailable,UnsupportedVolume,UnsafeObject,NonPrivate,Impersonation}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ObjectKind {Directory,StageFile}

/// Ephemeral handle observation; no serialized identity or raw device ID.
/// Only equality and observed byte count are exposed. A future acquisition
/// owner must compare directory-entry and opened-handle identities and
/// revalidate under its physical lock before any write.
#[derive(Eq,PartialEq)]
struct ObjectIdentity {
    volume_guid:String,
    volume_serial:u64,
    file_id:[u8;16],
    kind:ObjectKind,
    bytes:u64,
}
impl ObjectIdentity {
    fn same_volume(&self,other:&Self)->bool {
        self.volume_guid==other.volume_guid && self.volume_serial==other.volume_serial
    }
    fn same_object(&self,other:&Self)->bool {
        self.same_volume(other)&&self.file_id==other.file_id&&self.kind==other.kind
    }
}

/// A distinct type: raw object observations can never substitute for the
/// owner/DACL-verified private identity.
#[derive(Eq,PartialEq)]
pub struct PrivateIdentity(ObjectIdentity);
impl PrivateIdentity {
    pub fn same_volume(&self,other:&Self)->bool {self.0.same_volume(&other.0)}
    pub fn same_object(&self,other:&Self)->bool {self.0.same_object(&other.0)}
    pub fn bytes(&self)->u64 {self.0.bytes}
}

/// Ephemeral observation of a literal directory chain. No raw identifiers,
/// path strings, ACL or write authority are returned.
pub struct DirectoryChainEvidence { last:ObjectIdentity, relative:String }
impl DirectoryChainEvidence {
    pub fn matches_private_root(&self,root:&PrivateIdentity)->bool {
        root.0.kind==ObjectKind::Directory&&self.last.same_object(&root.0)
    }
}

struct LocalAllocation(*mut c_void);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: constructed only after successful LocalAlloc-backed APIs;
        // exactly one owner frees the non-null returned allocation.
        if !self.0.is_null() {unsafe {LocalFree(self.0);}}
    }
}
fn offset_of(bytes:&[u8],pointer:*const c_void)->Option<usize> {
    let offset=(pointer as usize).checked_sub(bytes.as_ptr() as usize)?;
    (offset<bytes.len()).then_some(offset)
}

fn user_sid()->Result<Vec<u8>,InspectError> {
    let mut handle:HANDLE=null_mut();
    // SAFETY: pseudohandle comes from the current thread; output is a valid
    // stack HANDLE pointer. Never inspect a thread impersonation context.
    if unsafe {OpenThreadToken(GetCurrentThread(),TOKEN_QUERY,1,&mut handle)}!=0 {
        // SAFETY: successful OpenThreadToken returned an owned live handle.
        drop(unsafe {OwnedHandle::from_raw_handle(handle)});
        return Err(InspectError::Impersonation);
    }
    // SAFETY: this reads the current thread's last Win32 error only.
    if unsafe {GetLastError()}!=ERROR_NO_TOKEN {return Err(InspectError::Unavailable);}
    // SAFETY: current process pseudohandle and initialized stack output.
    if unsafe {OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&mut handle)}==0 {
        return Err(InspectError::Unavailable);
    }
    // SAFETY: successful OpenProcessToken transfers one live handle.
    let token=unsafe {OwnedHandle::from_raw_handle(handle)};
    // TokenUser contains a pointer and a bounded SID. Aligned, initialized
    // fixed storage avoids a caller-controlled allocation or length.
    let mut buffer=[0usize;128];
    let capacity=size_of::<[usize;128]>();
    let mut written=0u32;
    // SAFETY: token remains live, buffer is writable, aligned and exactly
    // capacity bytes long; Windows writes the actual returned length.
    if unsafe {GetTokenInformation(token.as_raw_handle(),TokenUser,buffer.as_mut_ptr().cast(),
        capacity as u32,&mut written)}==0 {return Err(InspectError::Unavailable);}
    let n=written as usize;
    if n<size_of::<TOKEN_USER>()||n>capacity {return Err(InspectError::Unavailable);}
    // SAFETY: initialized aligned buffer, checked minimum/maximum length,
    // successful TokenUser query; the copied structure contains no Rust refs.
    let info=unsafe {buffer.as_ptr().cast::<TOKEN_USER>().read()};
    // SAFETY: slice stays inside initialized buffer, never outlives it.
    let bytes=unsafe {slice::from_raw_parts(buffer.as_ptr().cast::<u8>(),n)};
    let off=offset_of(bytes,info.User.Sid).ok_or(InspectError::Unavailable)?;
    let sid=sid_at(bytes,off).ok_or(InspectError::Unavailable)?;
    Ok(sid.to_vec())
}

// Range checks use byte offsets without dereferencing OS pointers.
fn within(base:*const c_void,len:usize,ptr:*const c_void,n:usize)->Option<usize> {
    let offset=(ptr as usize).checked_sub(base as usize)?;
    (offset.checked_add(n)?<=len).then_some(offset)
}

/// Copy the initialized fields of a SID only, never descriptor padding.
/// SAFETY: sid must point to a SID returned by a successful Win32 query
/// inside the live region described by base/len; its header is initialized.
unsafe fn project_sid(base:*const c_void,len:usize,sid:*const c_void)->Result<Vec<u8>,InspectError> {
    within(base,len,sid,8).ok_or(InspectError::NonPrivate)?;
    // SAFETY: the documented SID header fits inside the live region.
    let header=unsafe {slice::from_raw_parts(sid.cast::<u8>(),8)};
    let count=usize::from(header[1]);
    if header[0]!=1||count==0||count>15 {return Err(InspectError::NonPrivate);}
    let n=8+4*count;
    within(base,len,sid,n).ok_or(InspectError::NonPrivate)?;
    // SAFETY: all SID fields are initialized on successful OS query;
    // SID consists of its 8-byte header and count contiguous u32 values.
    Ok(unsafe {slice::from_raw_parts(sid.cast::<u8>(),n)}.to_vec())
}

/// Project only the initialized access-allowed ACE fields into an owned,
/// initialized ACL buffer. Free space reported by Windows is never read.
/// SAFETY: acl must be a live OS-validated ACL in the supplied region.
unsafe fn project_acl(base:*const c_void,len:usize,acl:*const ACL)->Result<Vec<u8>,InspectError> {
    let offset=within(base,len,acl.cast(),size_of::<ACL>()).ok_or(InspectError::NonPrivate)?;
    let mut sizes=ACL_SIZE_INFORMATION::default();
    let mut revision=ACL_REVISION_INFORMATION::default();
    // SAFETY: validated ACL header in the region and exact initialized
    // output structs; both Win32 calls report success before use.
    if unsafe {GetAclInformation(acl,(&mut sizes as *mut ACL_SIZE_INFORMATION).cast(),
        size_of::<ACL_SIZE_INFORMATION>() as u32,AclSizeInformation)}==0 ||
        unsafe {GetAclInformation(acl,(&mut revision as *mut ACL_REVISION_INFORMATION).cast(),
        size_of::<ACL_REVISION_INFORMATION>() as u32,AclRevisionInformation)}==0 {
        return Err(InspectError::NonPrivate);
    }
    let used=sizes.AclBytesInUse as usize;
    let total=used.checked_add(sizes.AclBytesFree as usize).ok_or(InspectError::NonPrivate)?;
    if !(1..=64).contains(&sizes.AceCount)||!matches!(revision.AclRevision,2|4) ||
        used<8||total>u16::MAX as usize||total>len-offset {
        return Err(InspectError::NonPrivate);
    }
    let mut projected=vec![revision.AclRevision as u8,0];
    projected.extend_from_slice(&(used as u16).to_le_bytes());
    projected.extend_from_slice(&(sizes.AceCount as u16).to_le_bytes());
    projected.extend_from_slice(&[0,0]);
    for index in 0..sizes.AceCount {
        let mut ace:*mut c_void=null_mut();
        // SAFETY: validated ACL and index below the returned count.
        if unsafe {GetAce(acl,index,&mut ace)}==0 {return Err(InspectError::NonPrivate);}
        let start=within(acl.cast(),used,ace,8).ok_or(InspectError::NonPrivate)?;
        if start!=projected.len() {return Err(InspectError::NonPrivate);}
        // SAFETY: initialized ACE_HEADER returned by GetAce; read no
        // variable data or free bytes before validating type and size.
        let header=unsafe {slice::from_raw_parts(ace.cast::<u8>(),4)};
        let size=usize::from(u16::from_le_bytes([header[2],header[3]]));
        if header[0]!=0||size<16||size%4!=0 {return Err(InspectError::NonPrivate);}
        within(acl.cast(),used,ace,size).ok_or(InspectError::NonPrivate)?;
        // SAFETY: ACCESS_ALLOWED_ACE starts with initialized header and
        // mask, followed by its SID. Bounds and type were checked above.
        let prefix=unsafe {slice::from_raw_parts(ace.cast::<u8>(),8)};
        let sid=unsafe {project_sid(ace,size,ace.cast::<u8>().add(8).cast())}?;
        if 8+sid.len()!=size {return Err(InspectError::NonPrivate);}
        projected.extend_from_slice(prefix);
        projected.extend_from_slice(&sid);
    }
    if projected.len()!=used {return Err(InspectError::NonPrivate);}
    Ok(projected)
}

fn check_private(handle:HANDLE,user:&[u8])->Result<(),InspectError> {
    // Stage observation checks effective access. Provisioning additionally
    // requires an inheritance-protected DACL on both directory handles.
    private_descriptor_control(handle, user).map(|_| ())
}

fn private_descriptor_control(handle: HANDLE, user: &[u8]) -> Result<u16, InspectError> {
    let mut owner:*mut c_void=null_mut();
    let mut acl:*mut ACL=null_mut();
    let mut descriptor:*mut c_void=null_mut();
    // SAFETY: borrowed live File handle; valid out-pointers and null for
    // unused group/SACL. On success Win32 owns a single returned LocalAlloc
    // buffer containing owner and DACL, and caller must free it.
    let code=unsafe {GetSecurityInfo(handle,SE_FILE_OBJECT,
        OWNER_SECURITY_INFORMATION|DACL_SECURITY_INFORMATION,
        &mut owner,null_mut(),&mut acl,null_mut(),&mut descriptor)};
    if code!=0 || descriptor.is_null() {return Err(InspectError::Unavailable);}
    let allocation=LocalAllocation(descriptor);
    if owner.is_null()||acl.is_null() {return Err(InspectError::NonPrivate);}
    let mut control=0u16;
    let mut revision=0u32;
    // SAFETY: descriptor is the live OS-returned allocation. Validate
    // descriptor and self-relative form before viewing it as contiguous bytes.
    if unsafe {IsValidSecurityDescriptor(allocation.0)}==0 ||
        unsafe {GetSecurityDescriptorControl(allocation.0,&mut control,&mut revision)}==0 ||
        control&0x8000==0 || control&0x0004==0 || revision!=1 {
        return Err(InspectError::NonPrivate);
    }
    // SAFETY: OS-validated self-relative security descriptor, still owned.
    let len=unsafe {GetSecurityDescriptorLength(allocation.0)} as usize;
    // SAFETY: GetSecurityInfo returned an allocation compatible with
    // LocalFree; LocalSize independently bounds the contiguous allocation.
    let capacity=unsafe {LocalSize(allocation.0)};
    if !(20..=MAX_SD).contains(&len)||len>capacity {return Err(InspectError::NonPrivate);}
    // A validated security descriptor can still contain unused ACL space
    // and padding. Do not construct a byte slice of its entire allocation.
    // SAFETY: both pointers come from this live, validated descriptor;
    // projection bounds each documented SID and ACE before copying.
    let owner=unsafe {project_sid(allocation.0,len,owner)}?;
    let acl=unsafe {project_acl(allocation.0,len,acl)}?;
    if !private_acl(&acl,&owner,user) {return Err(InspectError::NonPrivate);}
    Ok(control)
}

struct VolumeObservation { guid:String, relative:String }
fn volume(handle:HANDLE)->Result<VolumeObservation,InspectError> {
    let mut name=[0u16;4096];
    // SAFETY: borrowed live handle, initialized writable buffer of
    // declared capacity. The returned length must fit, including NUL.
    let n=unsafe {GetFinalPathNameByHandleW(handle,name.as_mut_ptr(),name.len() as u32,VOLUME_NAME_GUID)} as usize;
    if n==0||n>=name.len()||name[n]!=0 {return Err(InspectError::UnsupportedVolume);}
    let text=String::from_utf16(&name[..n]).map_err(|_|InspectError::UnsupportedVolume)?;
    let tail=text.strip_prefix(r"\\?\Volume{").ok_or(InspectError::UnsupportedVolume)?;
    let (guid,relative)=tail.split_once("}\\").ok_or(InspectError::UnsupportedVolume)?;
    if guid.len()!=36 || !guid.bytes().enumerate().all(|(i,b)| {
        if matches!(i,8|13|18|23) {b==b'-'} else {b.is_ascii_hexdigit()}
    }) {return Err(InspectError::UnsupportedVolume);}
    let root:Vec<u16>=format!(r"\\?\Volume{{{guid}}}\").encode_utf16().chain([0]).collect();
    // SAFETY: root is a checked, NUL-terminated volume-GUID path.
    if unsafe {GetDriveTypeW(root.as_ptr())}!=DRIVE_FIXED {return Err(InspectError::UnsupportedVolume);}
    let mut flags=0u32;
    let mut filesystem=[0u16;32];
    // SAFETY: borrowed handle, bounded initialized filesystem buffer and
    // valid flags output; unused optional fields are null.
    if unsafe {GetVolumeInformationByHandleW(handle,null_mut(),0,null_mut(),null_mut(),&mut flags,
        filesystem.as_mut_ptr(),filesystem.len() as u32)}==0 {
        return Err(InspectError::UnsupportedVolume);
    }
    let end=filesystem.iter().position(|v|*v==0).ok_or(InspectError::UnsupportedVolume)?;
    if flags&PERSISTENT_ACLS==0 || filesystem[..end]!=[78,84,70,83] {
        return Err(InspectError::UnsupportedVolume);
    }
    Ok(VolumeObservation{guid:guid.to_ascii_lowercase(),relative:relative.to_owned()})
}

/// Caller-available bytes and allocation granularity for a verified private
/// directory. This is a transient observation, never a disk reservation.
/// No volume identifier, path, account or quota metadata is exposed.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct PrivateVolumeCapacity { available:u64, allocation_unit:u64 }
impl PrivateVolumeCapacity {
    pub fn available_bytes(&self)->u64 {self.available}
    /// Independently round remaining content and approved reserve upward,
    /// then compare allocation units without multiplication overflow.
    pub fn covers(&self,remaining:u64,reserve:u64)->bool {
        if self.allocation_unit==0 {return false;}
        remaining.div_ceil(self.allocation_unit).checked_add(reserve.div_ceil(self.allocation_unit))
            .is_some_and(|need|need<=self.available/self.allocation_unit)
    }
}

/// Query current per-user available storage on the exact retained private
/// directory's local NTFS volume. Use an internally derived volume-GUID
/// path, never a renderer path or current/drive-letter disk. Caller must
/// retain and revalidate the no-delete-sharing directory chain. This is not
/// an exclusive reservation; metadata/SQLite and competing allocations can
/// still fail, and a future writer must recheck before mutation.
pub fn private_volume_capacity(chain:&DirectoryChainEvidence,root:&File)
    ->Result<PrivateVolumeCapacity,InspectError> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW,GetDiskFreeSpaceW};
    let (before,relative)=observe_object(root,ObjectKind::Directory)?;
    if !chain.last.same_object(&before) || relative != chain.relative {
        return Err(InspectError::UnsafeObject);
    }
    let user=user_sid()?;
    check_private(root.as_raw_handle(),&user)?;
    let volume=format!(r"\\?\Volume{{{}}}\",before.volume_guid);
    let directory=format!("{volume}{relative}");
    let directory:Vec<u16>=directory.encode_utf16().chain([0]).collect();
    let volume:Vec<u16>=volume.encode_utf16().chain([0]).collect();
    if directory.len()>4096 {return Err(InspectError::UnsupportedVolume);}
    let mut available=0u64;
    let mut total=0u64;
    // SAFETY: internally derived checked local volume path is NUL
    // terminated; both output pointers reference initialized u64 values.
    // Request caller-available bytes, not total physical free space.
    if unsafe {GetDiskFreeSpaceExW(directory.as_ptr(),&mut available,&mut total,null_mut())}==0||
        available>total {return Err(InspectError::Unavailable);}
    let (mut sectors,mut bytes,mut free,mut clusters)=(0u32,0u32,0u32,0u32);
    // SAFETY: checked, NUL-terminated volume root and valid u32 output
    // pointers. Use only allocation geometry, not 32-bit capacity counts.
    if unsafe {GetDiskFreeSpaceW(volume.as_ptr(),&mut sectors,&mut bytes,&mut free,&mut clusters)}==0 {
        return Err(InspectError::Unavailable);
    }
    let allocation_unit=u64::from(sectors).checked_mul(u64::from(bytes))
        .filter(|value|*value!=0).ok_or(InspectError::Unavailable)?;
    let (after,after_relative)=observe_object(root,ObjectKind::Directory)?;
    if !before.same_object(&after)||relative!=after_relative||user_sid()?!=user {
        return Err(InspectError::UnsafeObject);
    }
    check_private(root.as_raw_handle(),&user)?;
    Ok(PrivateVolumeCapacity{available,allocation_unit})
}

fn observe_object(file:&File,kind:ObjectKind)->Result<(ObjectIdentity,String),InspectError> {
    let handle=file.as_raw_handle();
    // SAFETY: File borrow keeps a valid handle alive during this call.
    if unsafe {GetFileType(handle)}!=FILE_TYPE_DISK {return Err(InspectError::UnsafeObject);}
    let mut info=BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: valid borrowed file handle and initialized output structure.
    if unsafe {GetFileInformationByHandle(handle,&mut info)}==0 {return Err(InspectError::Unavailable);}
    if info.dwFileAttributes&REPARSE!=0 ||
        (info.dwFileAttributes&DIRECTORY!=0)!=(kind==ObjectKind::Directory) ||
        (kind==ObjectKind::StageFile && info.nNumberOfLinks!=1) {
        return Err(InspectError::UnsafeObject);
    }
    let volume=volume(handle)?;
    let mut id=FILE_ID_INFO::default();
    // SAFETY: exact initialized repr(C) output and its byte size; no
    // fallback to pathname, timestamps or unstable file indexes.
    if unsafe {GetFileInformationByHandleEx(handle,FileIdInfo,(&mut id as *mut FILE_ID_INFO).cast(),
        size_of::<FILE_ID_INFO>() as u32)}==0 {return Err(InspectError::Unavailable);}
    let bytes=if kind==ObjectKind::StageFile {
        (u64::from(info.nFileSizeHigh)<<32)|u64::from(info.nFileSizeLow)
    } else {0};
    Ok((ObjectIdentity{volume_guid:volume.guid,volume_serial:id.VolumeSerialNumber,
        file_id:id.FileId.Identifier,kind,bytes},volume.relative))
}

/// Observe an already opened file/directory. The caller must open without
/// following reparse points, retain ancestor handles and independently
/// enforce sharing; this function cannot establish how a handle was opened.
/// No change to a file, token, security descriptor or filesystem is made.
pub fn inspect_private(file:&File,kind:ObjectKind)->Result<PrivateIdentity,InspectError> {
    let (observed,_)=observe_object(file,kind)?;
    let user=user_sid()?;
    check_private(file.as_raw_handle(),&user)?;
    Ok(PrivateIdentity(observed))
}

/// Verify that every retained directory is the exact normalized descendant
/// expected by the native literal-path acquisition, starting at an actual
/// fixed local NTFS volume root. A substituted drive pointing inside a
/// volume, a jump between siblings, an unexpected alias, a reparse point
/// or different volume fails closed. Case/spelling differences are refused
/// rather than silently canonicalizing a caller's selection. This cannot
/// establish the opening flags or exclusive physical ownership: the caller
/// must retain all no-delete-sharing directory handles, compare its private
/// root to the last observed object, and revalidate before mutations.
/// No pathname is opened, no ACL is changed and no identity is persisted.
pub fn inspect_directory_chain(handles:&[File],components:&[&str])->Result<DirectoryChainEvidence,InspectError> {
    if components.is_empty()||components.len()>64||handles.len()!=components.len()+1 {
        return Err(InspectError::UnsafeObject);
    }
    let (root,relative)=observe_object(&handles[0],ObjectKind::Directory)?;
    if !relative.is_empty() {return Err(InspectError::UnsafeObject);}
    let mut previous=root;
    let mut expected=String::new();
    for (file,component) in handles[1..].iter().zip(components) {
        if component.is_empty()||*component=="."||*component==".."||
            component.encode_utf16().count()>255||
            component.chars().any(|c|c.is_control()||matches!(c,'/'|'\\'|':')) {
            return Err(InspectError::UnsafeObject);
        }
        if !expected.is_empty(){expected.push('\\');}
        expected.push_str(component);
        if expected.encode_utf16().count()>4096 {return Err(InspectError::UnsafeObject);}
        let (current,relative)=observe_object(file,ObjectKind::Directory)?;
        if relative!=expected||!previous.same_volume(&current)||previous.same_object(&current) {
            return Err(InspectError::UnsafeObject);
        }
        previous=current;
    }
    Ok(DirectoryChainEvidence{last:previous,relative:expected})
}

fn stage_name(leaf:&str)->bool {
    let digest=|value:&str| value.len()==64&&value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b));
    leaf.strip_suffix(".stage").and_then(|name|name.split_once('.')).is_some_and(|(plan,part)|digest(plan)&&digest(part))
}

/// Bind an already opened digest-named stage to the exact private directory
/// observed through the retained literal chain. No path or identifiers
/// leave the helper. Neither opening flags, sharing, entry identity nor
/// app-level selection are proven by this function: native acquisition must
/// independently retain the lock and compare a no-follow entry observation.
pub fn inspect_private_stage_child(chain:&DirectoryChainEvidence,root:&File,file:&File,leaf:&str)
    ->Result<PrivateIdentity,InspectError> {
    if !stage_name(leaf) {return Err(InspectError::UnsafeObject);}
    let (parent,relative)=observe_object(root,ObjectKind::Directory)?;
    if !parent.same_object(&chain.last)||relative!=chain.relative {return Err(InspectError::UnsafeObject);}
    let user=user_sid()?;
    check_private(root.as_raw_handle(),&user)?;
    let (stage,relative)=observe_object(file,ObjectKind::StageFile)?;
    if !stage.same_volume(&parent)||relative!=format!("{}\\{}",chain.relative,leaf) {
        return Err(InspectError::UnsafeObject);
    }
    check_private(file.as_raw_handle(),&user)?;
    Ok(PrivateIdentity(stage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs,io::Write,os::windows::fs::{OpenOptionsExt,symlink_file},path::{Path,PathBuf},
        time::{SystemTime,UNIX_EPOCH}};
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl,GetSecurityDescriptorOwner,
        PROTECTED_DACL_SECURITY_INFORMATION,SE_DACL_PROTECTED,UNPROTECTED_DACL_SECURITY_INFORMATION};
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW,SetSecurityInfo};
    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self { Self::at(SystemTime::now()) }
        fn at(time: SystemTime)->Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p=std::env::temp_dir().join(format!("autoference-win-fs-{}-{}-{}",
                std::process::id(),time.duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&p).unwrap();Self(p)
        }
    }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    #[test]
    fn same_clock_tick_keeps_fixture_directories_independent() {
        let tick = SystemTime::now();
        let first = Fixture::at(tick);
        let second = Fixture::at(tick);
        assert_ne!(first.0, second.0);
        drop(first);
        assert!(second.0.is_dir());
    }
    // Test only: apply a private or intentionally broad ACL solely to the
    // already-opened disposable fixture. Never use this in production.
    fn fixture_acl(file:&File,broad:bool) {
        set_fixture_acl(file, broad, true);
    }
    fn set_fixture_acl(file: &File, broad: bool, protected: bool) {
        let sid=provision::sid_text(&user_sid().unwrap()).unwrap();
        let extra=if broad {"(A;;FA;;;WD)"} else {""};
        let text=format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)(A;;FA;;;BA){extra}");
        let wide:Vec<u16>=text.encode_utf16().chain([0]).collect();
        let mut sd:*mut c_void=null_mut();
        // SAFETY: NUL-terminated SDDL, valid output, revision 1. Success
        // returns an owned LocalAlloc buffer, scoped to this test.
        assert_ne!(unsafe {ConvertStringSecurityDescriptorToSecurityDescriptorW(wide.as_ptr(),1,&mut sd,null_mut())},0);
        let alloc=LocalAllocation(sd);
        let mut owner:*mut c_void=null_mut();
        let mut acl:*mut ACL=null_mut();
        let mut present=0;
        let mut defaulted=0;
        // SAFETY: valid descriptor owned by alloc, valid out parameters.
        assert_ne!(unsafe {GetSecurityDescriptorOwner(alloc.0,&mut owner,&mut defaulted)},0);
        assert_ne!(unsafe {GetSecurityDescriptorDacl(alloc.0,&mut present,&mut acl,&mut defaulted)},0);
        assert_ne!(present,0);
        assert!(!owner.is_null()&&!acl.is_null());
        // SAFETY: both pointers are inside the live descriptor; handle is
        // the fixture with WRITE_DAC/WRITE_OWNER. No external path involved.
        let inheritance = if protected {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        assert_eq!(unsafe {SetSecurityInfo(file.as_raw_handle(),SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION|DACL_SECURITY_INFORMATION|inheritance,
            owner,null_mut(),acl,null_mut())},0);
    }
    fn fixture_file(path:&Path)->File {
        // GENERIC_READ|GENERIC_WRITE|WRITE_DAC|WRITE_OWNER
        let mut f=fs::OpenOptions::new().access_mode(0xc00c0000).create_new(true).write(true)
            .open(path).unwrap();
        f.write_all(b"fixture").unwrap();f.sync_all().unwrap();fixture_acl(&f,false);f
    }
    #[test]
    fn native_acl_projection_excludes_unused_space() {
        use windows_sys::Win32::Security::{InitializeAcl,AddAccessAllowedAce};
        let user=user_sid().unwrap();
        let mut memory=[0xababababu32;128];
        let acl=memory.as_mut_ptr().cast::<ACL>();
        let len=size_of::<[u32;128]>();
        // SAFETY: aligned, initialized test buffer of len bytes; Win32
        // creates a valid ACL and copies the live user SID into one ACE.
        assert_ne!(unsafe {InitializeAcl(acl,len as u32,2)},0);
        assert_ne!(unsafe {AddAccessAllowedAce(acl,2,0x1f01ff,user.as_ptr().cast_mut().cast())},0);
        // SAFETY: initialized, valid ACL in the live test buffer.
        let projected=unsafe {project_acl(memory.as_ptr().cast(),len,acl)}.unwrap();
        assert_eq!(projected.len(),16+user.len());
        assert!(projected.len()<len);
        assert!(private_acl(&projected,&user,&user));
    }

    #[test]
    fn caller_available_capacity_rounds_both_requirements_and_refuses_overflow() {
        let c=PrivateVolumeCapacity{available:16_384,allocation_unit:4096};
        assert_eq!(c.available_bytes(),16_384);
        assert!(c.covers(4097,4097));
        assert!(!c.covers(12_289,1));
        assert!(!PrivateVolumeCapacity{available:4095,allocation_unit:4096}.covers(1,0));
        assert!(!PrivateVolumeCapacity{available:u64::MAX,allocation_unit:1}.covers(u64::MAX,1));
        assert!(!PrivateVolumeCapacity{available:100,allocation_unit:0}.covers(0,0));
    }

    #[test]
    fn retained_literal_chain_requires_actual_volume_root_and_exact_descendants() {
        use std::path::Component;
        let f=Fixture::new();
        let canonical=fs::canonicalize(&f.0).unwrap();
        let names=canonical.components().filter_map(|part|match part {
            Component::Normal(name)=>Some(name.to_str().unwrap()),_=>None,
        }).collect::<Vec<_>>();
        let mut paths=canonical.ancestors().filter(|path|path.is_absolute()).collect::<Vec<_>>();
        paths.reverse();
        assert_eq!(paths.len(),names.len()+1);
        let mut handles=Vec::new();
        for path in &paths {
            handles.push(fs::OpenOptions::new().access_mode(0x81).share_mode(3)
                .custom_flags(0x00200000|0x02000000).open(path).unwrap());
        }
        let chain=inspect_directory_chain(&handles,&names).unwrap();
        // Test-only ACL on the same newly-created disposable directory.
        let private=fs::OpenOptions::new().access_mode(0x000e0085).share_mode(3)
            .custom_flags(0x00200000|0x02000000).open(&canonical).unwrap();
        fixture_acl(&private,false);
        assert!(chain.matches_private_root(&inspect_private(&private,ObjectKind::Directory).unwrap()));
        let capacity=private_volume_capacity(&chain,&private).unwrap();
        assert!(capacity.covers(0,0));
        assert!(!capacity.covers(u64::MAX,u64::MAX));
        let outside_child = canonical.join(QUARANTINE_DIRECTORY);
        fixture_acl(&private, true);
        assert!(matches!(
            provision_private_quarantine(&chain, &private),
            Err(InspectError::NonPrivate)
        ));
        assert!(!outside_child.exists());
        fixture_acl(&private, false);

        let unprotected_path = canonical.join("unprotected-parent");
        fs::create_dir(&unprotected_path).unwrap();
        let unprotected = fs::OpenOptions::new().access_mode(0x000e0085).share_mode(3)
            .custom_flags(0x00200000 | 0x02000000).open(&unprotected_path).unwrap();
        set_fixture_acl(&unprotected, false, false);
        assert_eq!(
            private_descriptor_control(unprotected.as_raw_handle(), &user_sid().unwrap()).unwrap()
                & SE_DACL_PROTECTED,
            0
        );
        let mut nested_names = names.clone();
        nested_names.push("unprotected-parent");
        handles.push(unprotected.try_clone().unwrap());
        let nested = inspect_directory_chain(&handles, &nested_names).unwrap();
        drop(handles.pop());
        assert!(matches!(
            provision_private_quarantine(&nested, &unprotected),
            Err(InspectError::NonPrivate)
        ));
        assert!(!unprotected_path.join(QUARANTINE_DIRECTORY).exists());

        fs::create_dir(&outside_child).unwrap();
        let existing = fs::OpenOptions::new().access_mode(0x000e0081).share_mode(3)
            .custom_flags(0x00200000 | 0x02000000).open(&outside_child).unwrap();
        fixture_acl(&existing, true);
        assert!(matches!(
            provision_private_quarantine(&chain, &private),
            Err(InspectError::NonPrivate)
        ));
        assert!(matches!(
            inspect_private(&existing, ObjectKind::Directory),
            Err(InspectError::NonPrivate)
        ));
        assert!(inspect_directory_chain(&handles[1..],&names[1..]).is_err());
        let mut wrong=names.clone();*wrong.last_mut().unwrap()="not-the-opened-directory";
        assert!(inspect_directory_chain(&handles,&wrong).is_err());
        let unrelated=Fixture::new();
        let other=fs::OpenOptions::new().access_mode(0x000e0081).share_mode(3)
            .custom_flags(0x00200000|0x02000000).open(&unrelated.0).unwrap();
        fixture_acl(&other,false);
        assert!(!chain.matches_private_root(&inspect_private(&other,ObjectKind::Directory).unwrap()));
        assert!(matches!(private_volume_capacity(&chain,&other),Err(InspectError::UnsafeObject)));
        assert!(matches!(
            provision_private_quarantine(&chain, &other),
            Err(InspectError::UnsafeObject)
        ));
        assert!(!unrelated.0.join(QUARANTINE_DIRECTORY).exists());
        let mut stale_chain = chain;
        stale_chain.relative.push_str("-renamed");
        assert!(matches!(
            private_volume_capacity(&stale_chain, &private),
            Err(InspectError::UnsafeObject)
        ));
        drop(other);drop(private);drop(handles);
    }
    #[test]
    fn real_private_handle_identity_and_broad_acl_refusal() {
        let f=Fixture::new();
        let a=fixture_file(&f.0.join("a"));
        let b=fixture_file(&f.0.join("b"));
        let x=inspect_private(&a,ObjectKind::StageFile).unwrap();
        let y=inspect_private(&b,ObjectKind::StageFile).unwrap();
        assert_eq!(x.bytes(),7);
        assert!(x.same_object(&inspect_private(&a,ObjectKind::StageFile).unwrap()));
        assert!(x.same_volume(&y));
        assert!(!x.same_object(&y));
        fixture_acl(&a,true);
        assert!(matches!(inspect_private(&a,ObjectKind::StageFile),Err(InspectError::NonPrivate)));
        fixture_acl(&a,false);
        assert!(inspect_private(&a,ObjectKind::StageFile).is_ok());
    }
    #[test]
    fn hardlink_and_nofollow_reparse_are_refused() {
        let f=Fixture::new();
        let path=f.0.join("a");
        let a=fixture_file(&path);
        let alias=f.0.join("hard");
        fs::hard_link(&path,&alias).unwrap();
        assert!(matches!(inspect_private(&a,ObjectKind::StageFile),Err(InspectError::UnsafeObject)));
        fs::remove_file(alias).unwrap();
        let link=f.0.join("sym");
        symlink_file(&path,&link).unwrap();
        let handle=fs::OpenOptions::new().read(true).custom_flags(0x00200000|0x02000000).open(&link).unwrap();
        assert!(matches!(inspect_private(&handle,ObjectKind::StageFile),Err(InspectError::UnsafeObject)));
        drop(handle);
        fs::remove_file(link).unwrap();
        assert!(inspect_private(&a,ObjectKind::StageFile).is_ok());
    }
}
