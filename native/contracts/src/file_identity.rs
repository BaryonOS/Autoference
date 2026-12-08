//! Content identity of explicitly authorized open regular files.
//! Reproduces gguf.py's ordered SHA-256-of-shard-hex-digests contract.
//! No path traversal, repository trust, model validation or activation authority.
use sha2::{Digest,Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read,Seek,SeekFrom};
use std::sync::atomic::{AtomicBool,Ordering};
use std::time::{Instant,SystemTime};

const MAX_SHARDS: usize=128;
const CHUNK: usize=256*1024;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum IdentityError {
    InvalidInput, Limit, Io, MetadataUnavailable, Changed, Deadline, Cancelled,
}
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct ContentIdentity {
    pub model_sha256: String,
    pub shard_sha256: Vec<String>,
    pub total_bytes: u64,
}
/// Opaque transient ordinary-mutation check; never a persistent identity.
#[derive(Clone,Eq,PartialEq)]
pub struct FileStamp {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    change: (i64,i64),
}
fn stamp(file:&File)->Result<FileStamp,IdentityError>{
    let m=file.metadata().map_err(|_|IdentityError::Io)?;
    if !m.is_file() || m.len()==0 {return Err(IdentityError::InvalidInput);}
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(FileStamp{len:m.len(),modified:m.modified().map_err(|_|IdentityError::MetadataUnavailable)?,
        #[cfg(unix)]
        change:(m.ctime(),m.ctime_nsec())})
}
fn check(deadline:Instant,cancel:&AtomicBool)->Result<(),IdentityError>{
    if cancel.load(Ordering::Acquire) {return Err(IdentityError::Cancelled);}
    if Instant::now()>=deadline {return Err(IdentityError::Deadline);}
    Ok(())
}
fn hex(bytes:impl AsRef<[u8]>)->String{
    let mut out=String::with_capacity(64);
    for b in bytes.as_ref(){write!(&mut out,"{b:02x}").expect("String formatting is infallible");}
    out
}
fn unchanged(file:&File,expected:&FileStamp)->Result<(),IdentityError>{
    if &stamp(file)?!=expected {return Err(IdentityError::Changed);}
    Ok(())
}

impl FileStamp {
    pub fn capture(file: &File) -> Result<Self, IdentityError> { stamp(file) }
    pub fn byte_len(&self) -> u64 { self.len }
    pub fn verify(&self, file: &File) -> Result<(), IdentityError> { unchanged(file, self) }
}

/// Hash ordered, already opened regular files with bounded memory and a caller
/// supplied aggregate byte budget. The caller must independently verify shard
/// topology, ownership, approval and stable snapshot/immutability. A metadata
/// recheck detects ordinary concurrent changes, not all hostile mutation.
/// The deadline and cancellation are cooperative between blocking I/O calls.
/// This consumes the file cursor to EOF and never reopens a path.
/// The result is a content identity, not proof of authenticity or suitability.
pub fn digest_ordered_shards(
    files:&mut [File], max_bytes:u64, deadline:Instant, cancel:&AtomicBool
)->Result<ContentIdentity,IdentityError>{
    check(deadline,cancel)?;
    if files.is_empty() || files.len()>MAX_SHARDS || max_bytes==0 {
        return Err(IdentityError::InvalidInput);
    }
    let mut stamps=Vec::with_capacity(files.len());
    let mut total_bytes=0u64;
    for file in files.iter(){
        check(deadline,cancel)?;
        let s=stamp(file)?;
        total_bytes=total_bytes.checked_add(s.len).ok_or(IdentityError::Limit)?;
        if total_bytes>max_bytes{return Err(IdentityError::Limit);}
        stamps.push(s);
    }
    let mut buffer=vec![0u8;CHUNK];
    let mut shard_sha256=Vec::with_capacity(files.len());
    let mut model=Sha256::new();
    for (file,expected) in files.iter_mut().zip(stamps.iter()){
        check(deadline,cancel)?;
        unchanged(file,expected)?;
        if file.seek(SeekFrom::Start(0)).map_err(|_|IdentityError::Io)?!=0 {
            return Err(IdentityError::Io);
        }
        let mut remaining=expected.len;
        let mut shard=Sha256::new();
        while remaining>0 {
            check(deadline,cancel)?;
            let n=remaining.min(CHUNK as u64) as usize;
            file.read_exact(&mut buffer[..n]).map_err(|e|if e.kind()==std::io::ErrorKind::UnexpectedEof{
                IdentityError::Changed
            }else{IdentityError::Io})?;
            shard.update(&buffer[..n]);
            remaining-=n as u64;
        }
        check(deadline,cancel)?;
        unchanged(file,expected)?;
        let hash=hex(shard.finalize());
        model.update(hash.as_bytes());
        shard_sha256.push(hash);
    }
    // Recheck earlier shards after all later reads; a hostile writer can still
    // race this check. Never substitute this for immutable snapshot handling.
    for (file,expected) in files.iter().zip(stamps.iter()){
        check(deadline,cancel)?;
        unchanged(file,expected)?;
    }
    check(deadline,cancel)?;
    Ok(ContentIdentity{model_sha256:hex(model.finalize()),shard_sha256,total_bytes})
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::fs::{self,OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;
    static SEQ:AtomicU64=AtomicU64::new(0);
    struct Fixture{dir:PathBuf,files:Vec<File>}
    impl Fixture{
        fn new(parts:&[&[u8]])->Self{
            let dir=std::env::temp_dir().join(format!("autoference-content-{}-{}-{}",
                std::process::id(),SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&dir).unwrap();
            let mut fixture=Self{dir,files:Vec::new()};
            for (i,part) in parts.iter().enumerate(){
                let mut file=OpenOptions::new().create_new(true).read(true).write(true)
                    .open(fixture.dir.join(i.to_string())).unwrap();
                file.write_all(part).unwrap();
                file.sync_all().unwrap();
                fixture.files.push(file);
            }
            fixture
        }
        fn digest(&mut self,limit:u64)->Result<ContentIdentity,IdentityError>{
            digest_ordered_shards(&mut self.files,limit,Instant::now()+Duration::from_secs(10),&AtomicBool::new(false))
        }
    }
    impl Drop for Fixture{
        fn drop(&mut self){self.files.clear();let _=fs::remove_dir_all(&self.dir);}
    }
    #[test]
    fn matches_independent_python_single_shard_vector(){
        let mut f=Fixture::new(&[b"fixture-alpha"]);
        let identity=f.digest(1024).unwrap();
        assert_eq!(identity.total_bytes,13);
        assert_eq!(identity.shard_sha256,vec!["9dd3627dc5c1830ccc670b6152e6ea8ef63a2dbd869d97038378794465799b6e".to_owned()]);
        assert_eq!(identity.model_sha256,"41fb3227616f4ed5fef95ab4a2b496c0e00be9f63448ad0b0957ab163e83eb73");
    }
    #[test]
    fn matches_ordered_python_vectors_and_distinguishes_shard_order(){
        let mut f=Fixture::new(&[b"fixture-alpha",b"fixture-beta"]);
        let identity=f.digest(1024).unwrap();
        assert_eq!(identity.model_sha256,"9c18ad5398d48998f03be192a1f9a348f92d4a0da9fa2aba6f3ebe160285e108");
        f.files.reverse();
        assert_eq!(f.digest(1024).unwrap().model_sha256,"cf6b202818d5fa9b94eb6e26936f5c54588dc102fa64d7fe363e13d74c970180");
    }
    #[test]
    fn equal_length_is_not_equal_content(){
        let mut a=Fixture::new(&[b"one"]);
        let mut b=Fixture::new(&[b"two"]);
        assert_ne!(a.digest(1024).unwrap().model_sha256,b.digest(1024).unwrap().model_sha256);
    }
    #[test]
    fn rejects_budget_empty_and_cancellation_before_hashing(){
        let mut f=Fixture::new(&[b"fixture-alpha"]);
        assert_eq!(f.digest(12),Err(IdentityError::Limit));
        let mut empty=Fixture::new(&[b""]);
        assert_eq!(empty.digest(100),Err(IdentityError::InvalidInput));
        let mut missing=Fixture::new(&[]);
        assert_eq!(missing.digest(100),Err(IdentityError::InvalidInput));
        assert_eq!(digest_ordered_shards(&mut f.files,1024,Instant::now()+Duration::from_secs(2),&AtomicBool::new(true)),Err(IdentityError::Cancelled));
        assert_eq!(digest_ordered_shards(&mut f.files,1024,Instant::now(),&AtomicBool::new(false)),Err(IdentityError::Deadline));
    }
}
