//! The only production unsafe code in this crate is the OS observation
//! boundary. Every pointer is obtained from a documented Win32 output;
//! no raw pointers, SIDs, paths or mutation authority are exposed.
use crate::policy::{private_acl,sid_at};
use std::{ffi::c_void,fs::File,mem::size_of,os::windows::io::{AsRawHandle,FromRawHandle,OwnedHandle},
    ptr::null_mut,slice};
use windows_sys::Win32::{
    Foundation::{GetLastError,LocalFree,ERROR_NO_TOKEN,HANDLE},
    Security::{GetSecurityDescriptorControl,GetSecurityDescriptorLength,GetTokenInformation,
        IsValidSecurityDescriptor,TokenUser,TOKEN_QUERY,TOKEN_USER,ACL,DACL_SECURITY_INFORMATION,
        OWNER_SECURITY_INFORMATION},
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
pub struct PrivateIdentity {
    volume_guid:String,
    volume_serial:u64,
    file_id:[u8;16],
    kind:ObjectKind,
    bytes:u64,
}
impl PrivateIdentity {
    pub fn same_volume(&self,other:&Self)->bool {
        self.volume_guid==other.volume_guid && self.volume_serial==other.volume_serial
    }
    pub fn same_object(&self,other:&Self)->bool {
        self.same_volume(other)&&self.file_id==other.file_id&&self.kind==other.kind
    }
    pub fn bytes(&self)->u64 {self.bytes}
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

fn check_private(handle:HANDLE,user:&[u8])->Result<(),InspectError> {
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
    // SAFETY: OS-validated self-relative descriptor, length independently
    // bounded by its live allocation. The slice cannot outlive allocation.
    let bytes=unsafe {slice::from_raw_parts(allocation.0.cast::<u8>(),len)};
    let owner_off=offset_of(bytes,owner).ok_or(InspectError::NonPrivate)?;
    let acl_off=offset_of(bytes,acl.cast()).ok_or(InspectError::NonPrivate)?;
    let owner=sid_at(bytes,owner_off).ok_or(InspectError::NonPrivate)?;
    let acl=bytes.get(acl_off..).ok_or(InspectError::NonPrivate)?;
    if !private_acl(acl,owner,user) {return Err(InspectError::NonPrivate);}
    Ok(())
}

fn volume(handle:HANDLE)->Result<String,InspectError> {
    let mut name=[0u16;4096];
    // SAFETY: borrowed live handle, initialized writable buffer of
    // declared capacity. The returned length must fit, including NUL.
    let n=unsafe {GetFinalPathNameByHandleW(handle,name.as_mut_ptr(),name.len() as u32,VOLUME_NAME_GUID)} as usize;
    if n==0||n>=name.len()||name[n]!=0 {return Err(InspectError::UnsupportedVolume);}
    let text=String::from_utf16(&name[..n]).map_err(|_|InspectError::UnsupportedVolume)?;
    let tail=text.strip_prefix(r"\\?\Volume{").ok_or(InspectError::UnsupportedVolume)?;
    let (guid,_)=tail.split_once("}\\").ok_or(InspectError::UnsupportedVolume)?;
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
    Ok(guid.to_ascii_lowercase())
}

/// Observe an already opened file/directory. The caller must open without
/// following reparse points, retain ancestor handles and independently
/// enforce sharing; this function cannot establish how a handle was opened.
/// No change to a file, token, security descriptor or filesystem is made.
pub fn inspect_private(file:&File,kind:ObjectKind)->Result<PrivateIdentity,InspectError> {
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
    let volume_guid=volume(handle)?;
    let mut id=FILE_ID_INFO::default();
    // SAFETY: exact initialized repr(C) output and its byte size; no
    // fallback to pathname, timestamps or unstable file indexes.
    if unsafe {GetFileInformationByHandleEx(handle,FileIdInfo,(&mut id as *mut FILE_ID_INFO).cast(),
        size_of::<FILE_ID_INFO>() as u32)}==0 {return Err(InspectError::Unavailable);}
    let user=user_sid()?;
    check_private(handle,&user)?;
    let bytes=if kind==ObjectKind::StageFile {
        (u64::from(info.nFileSizeHigh)<<32)|u64::from(info.nFileSizeLow)
    } else {0};
    Ok(PrivateIdentity{volume_guid,volume_serial:id.VolumeSerialNumber,file_id:id.FileId.Identifier,kind,bytes})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs,io::Write,os::windows::fs::{OpenOptionsExt,symlink_file},path::{Path,PathBuf},
        time::{SystemTime,UNIX_EPOCH}};
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl,GetSecurityDescriptorOwner,
        PROTECTED_DACL_SECURITY_INFORMATION};
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW,SetSecurityInfo};
    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self {
            let p=std::env::temp_dir().join(format!("autoference-win-fs-{}-{}",
                std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
            fs::create_dir(&p).unwrap();Self(p)
        }
    }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn sid_text(bytes:&[u8])->String {
        let mut authority=0u64;
        for b in &bytes[2..8] {authority=(authority<<8)|u64::from(*b);}
        let mut s=format!("S-1-{authority}");
        for v in bytes[8..].chunks_exact(4) {
            s.push_str(&format!("-{}",u32::from_le_bytes(v.try_into().unwrap())));
        }
        s
    }
    // Test only: apply a private or intentionally broad ACL solely to the
    // already-opened disposable fixture. Never use this in production.
    fn fixture_acl(file:&File,broad:bool) {
        let sid=sid_text(&user_sid().unwrap());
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
        assert_eq!(unsafe {SetSecurityInfo(file.as_raw_handle(),SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION|DACL_SECURITY_INFORMATION|PROTECTED_DACL_SECURITY_INFORMATION,
            owner,null_mut(),acl,null_mut())},0);
    }
    fn fixture_file(path:&Path)->File {
        // GENERIC_READ|GENERIC_WRITE|WRITE_DAC|WRITE_OWNER
        let mut f=fs::OpenOptions::new().access_mode(0xc00c0000).create_new(true).write(true)
            .open(path).unwrap();
        f.write_all(b"fixture").unwrap();f.sync_all().unwrap();fixture_acl(&f,false);f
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
