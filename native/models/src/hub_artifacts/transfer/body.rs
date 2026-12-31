//! Bounded pull-based body adapter. No network request or storage authority.
//! The caller supplies an already validated response and a finite I/O timeout.
use super::BodyExpectation;
use std::io::{self,Read,ErrorKind};
use std::sync::atomic::{AtomicBool,Ordering};
use std::time::Instant;

const MAX_READ:usize=256*1024;
fn error(kind:ErrorKind,message:&'static str)->io::Error {io::Error::new(kind,message)}

/// No prefetch or proportional allocation. The consumer controls read
/// scheduling; the exact length and one-byte terminal probe are enforced.
/// A non-interrupted failure poisons this response; a new request requires a new policy
/// and independently observed locked checkpoint. Neither this adapter nor
/// its public expectation is ownership or download authorization.
/// Underlying blocking I/O must separately be bounded by a native timeout.
pub struct BoundedBody<'a,R> {
    source:R,
    remaining:u64,
    deadline:Instant,
    cancel:&'a AtomicBool,
    failed:bool,
    eof:bool,
}
impl<'a,R:Read> BoundedBody<'a,R> {
    /// Distinguish a poisoned response from a write or journal failure
    /// without carrying the underlying transport error across the boundary.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn failed(&self)->bool { self.failed }

    pub fn new(source:R,expectation:BodyExpectation,deadline:Instant,cancel:&'a AtomicBool)->io::Result<Self> {
        if expectation.remaining_bytes==0 ||
            expectation.offset.checked_add(expectation.remaining_bytes)!=Some(expectation.total_bytes) {
            return Err(error(ErrorKind::InvalidInput,"invalid artifact body expectation"));
        }
        let body=Self{source,remaining:expectation.remaining_bytes,deadline,cancel,failed:false,eof:false};
        body.check()?;
        Ok(body)
    }
    fn check(&self)->io::Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(error(ErrorKind::Other,"artifact response cancelled"));
        }
        if Instant::now()>=self.deadline {
            return Err(error(ErrorKind::TimedOut,"artifact response deadline"));
        }
        Ok(())
    }
    fn read_once(&mut self,out:&mut [u8])->io::Result<usize> {
        self.check()?;
        if self.eof {return Ok(0);}
        let want=if self.remaining==0 {1} else {
            self.remaining.min(out.len().min(MAX_READ) as u64) as usize
        };
        // The Read contract guarantees no bytes were read on an error.
        // Preserve only Interrupted as retryable; never retain source error
        // text (which can include signed URLs). Recheck cancellation and
        // deadline even when the underlying read returned an error.
        let result=self.source.read(&mut out[..want]);
        self.check()?;
        let n=result.map_err(|e| {
            let kind=match e.kind() {
                ErrorKind::Interrupted=>ErrorKind::Interrupted,
                ErrorKind::TimedOut=>ErrorKind::TimedOut,
                _=>ErrorKind::Other,
            };
            error(kind,"artifact response read failed")
        })?;
        if n>want {return Err(error(ErrorKind::InvalidData,"invalid response read size"));}
        if self.remaining==0 {
            if n!=0 {return Err(error(ErrorKind::InvalidData,"artifact response exceeds expected bytes"));}
            self.eof=true;
            return Ok(0);
        }
        if n==0 {return Err(error(ErrorKind::UnexpectedEof,"artifact response ended early"));}
        self.remaining-=n as u64;
        Ok(n)
    }
}
impl<R:Read> Read for BoundedBody<'_,R> {
    fn read(&mut self,out:&mut [u8])->io::Result<usize> {
        if out.is_empty() {return Ok(0);}
        if self.failed {return Err(error(ErrorKind::Other,"artifact response already failed"));}
        let result=self.read_once(out);
        if result.as_ref().is_err_and(|e|e.kind()!=ErrorKind::Interrupted) {self.failed=true;}
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor,time::Duration};
    fn expectation(n:u64)->BodyExpectation {BodyExpectation{offset:2,total_bytes:2+n,remaining_bytes:n}}
    fn deadline()->Instant {Instant::now()+Duration::from_secs(5)}
    #[test]
    fn exact_length_and_terminal_probe_are_enforced() {
        let c=AtomicBool::new(false);
        for (src,ok) in [(b"abc".as_slice(),true),(b"ab".as_slice(),false),(b"abcd".as_slice(),false)] {
            let mut reader=BoundedBody::new(Cursor::new(src),expectation(3),deadline(),&c).unwrap();
            let mut bytes=Vec::new();
            assert_eq!(reader.read_to_end(&mut bytes).is_ok(),ok);
            assert!(bytes.len()<=3);
            if !ok {assert!(reader.read(&mut [0]).is_err());}
        }
    }
    #[test]
    fn backpressure_bounds_each_read_without_prefetch() {
        struct Count<'a>(&'a std::cell::Cell<usize>);
        impl Read for Count<'_> {
            fn read(&mut self,b:&mut [u8])->io::Result<usize>{
                self.0.set(self.0.get()+b.len());
                b.fill(7);
                Ok(b.len())
            }
        }
        let count=std::cell::Cell::new(0);
        let c=AtomicBool::new(false);
        let mut reader=BoundedBody::new(Count(&count),expectation(1024*1024),deadline(),&c).unwrap();
        assert_eq!(count.get(),0);
        assert_eq!(reader.read(&mut [0;16]).unwrap(),16);
        assert_eq!(count.get(),16);
        assert_eq!(reader.read(&mut vec![0;2*MAX_READ]).unwrap(),MAX_READ);
        assert_eq!(count.get(),16+MAX_READ);
    }
    #[test]
    fn cancelled_expired_or_invalid_expectations_never_read() {
        let c=AtomicBool::new(true);
        assert!(BoundedBody::new(Cursor::new(b"abc"),expectation(3),deadline(),&c).is_err());
        let c=AtomicBool::new(false);
        assert!(BoundedBody::new(Cursor::new(b"abc"),expectation(3),Instant::now(),&c).is_err());
        let wrong=BodyExpectation{offset:u64::MAX,total_bytes:1,remaining_bytes:2};
        assert!(BoundedBody::new(Cursor::new(b"abc"),wrong,deadline(),&c).is_err());
        let mut reader=BoundedBody::new(Cursor::new(b"abc"),expectation(3),deadline(),&c).unwrap();
        c.store(true,Ordering::Release);
        assert!(reader.read(&mut [0;2]).is_err());
        c.store(false,Ordering::Release);
        assert!(reader.read(&mut [0;2]).is_err());
    }
    #[test]
    fn source_error_is_redacted_and_poisoned() {
        struct Fails;
        impl Read for Fails {
            fn read(&mut self,_:&mut [u8])->io::Result<usize>{
                Err(io::Error::new(ErrorKind::ConnectionReset,"https://fixture.invalid/?secret=synthetic"))
            }
        }
        let c=AtomicBool::new(false);
        let mut r=BoundedBody::new(Fails,expectation(3),deadline(),&c).unwrap();
        let e=r.read(&mut [0]).unwrap_err();
        assert!(!e.to_string().contains("secret"));
        assert_ne!(e.kind(),ErrorKind::Interrupted);
        assert!(r.read(&mut [0]).is_err());
    }

    #[test]
    fn interrupted_data_and_terminal_reads_retry_without_consuming_budget() {
        struct Interleaved {source:Cursor<&'static [u8]>,interrupt:bool}
        impl Read for Interleaved {
            fn read(&mut self,out:&mut [u8])->io::Result<usize>{
                if self.interrupt {
                    self.interrupt=false;
                    return Err(io::Error::new(ErrorKind::Interrupted,"synthetic private URL"));
                }
                self.interrupt=true;
                self.source.read(out)
            }
        }
        let c=AtomicBool::new(false);
        let source=Interleaved{source:Cursor::new(b"abc"),interrupt:true};
        let mut reader=BoundedBody::new(source,expectation(3),deadline(),&c).unwrap();
        let err=reader.read(&mut [0;3]).unwrap_err();
        assert_eq!(err.kind(),ErrorKind::Interrupted);
        assert!(!err.to_string().contains("private URL"));
        assert_eq!(reader.remaining,3);
        let mut bytes=[0;3];
        assert_eq!(reader.read(&mut bytes).unwrap(),3);
        assert_eq!(&bytes,b"abc");
        assert_eq!(reader.read(&mut [0]).unwrap_err().kind(),ErrorKind::Interrupted);
        assert_eq!(reader.read(&mut [0]).unwrap(),0);
    }
    #[test]
    fn interruption_does_not_override_cancellation_or_expiry() {
        struct Stops<'a>(&'a AtomicBool);
        impl Read for Stops<'_> {
            fn read(&mut self,_:&mut [u8])->io::Result<usize>{
                self.0.store(true,Ordering::Release);
                Err(io::Error::from(ErrorKind::Interrupted))
            }
        }
        let c=AtomicBool::new(false);
        let mut reader=BoundedBody::new(Stops(&c),expectation(3),deadline(),&c).unwrap();
        assert_ne!(reader.read(&mut [0]).unwrap_err().kind(),ErrorKind::Interrupted);
        c.store(false,Ordering::Release);
        assert!(reader.read(&mut [0]).is_err());
        let mut reader=BoundedBody::new(Cursor::new(b"abc"),expectation(3),deadline(),&c).unwrap();
        reader.deadline=Instant::now();
        assert_eq!(reader.read(&mut [0]).unwrap_err().kind(),ErrorKind::TimedOut);
    }
}
