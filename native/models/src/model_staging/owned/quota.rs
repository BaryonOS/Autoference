//! Live filesystem free-space checks on the already owned Unix descriptor.
//! This is an observation, not an exclusive physical disk reservation.
use super::{File,StageError};

fn check_blocks(fragment:u64,blocks:u64,free:u64,available:u64,remaining:u64,reserve:u64)
    -> Result<(),StageError> {
    if fragment==0||available>free||free>blocks {return Err(StageError::StorageUnknown);}
    // Round both the remaining content and the independent reserve upward.
    // Compare block counts, avoiding multiplication overflow and subtraction
    // of an unverified offset. Metadata/journal costs and concurrent external
    // consumers can still cause failure; the filesystem is authoritative.
    let need=remaining.div_ceil(fragment).checked_add(reserve.div_ceil(fragment))
        .ok_or(StageError::InsufficientStorage)?;
    if available<need {return Err(StageError::InsufficientStorage);}
    Ok(())
}

pub(super) fn check_capacity(file:&File,remaining:u64,reserve:u64)->Result<(),StageError> {
    let v=rustix::fs::fstatvfs(file).map_err(|_|StageError::StorageUnknown)?;
    check_blocks(v.f_frsize,v.f_blocks,v.f_bfree,v.f_bavail,remaining,reserve)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_unprivileged_blocks_and_rounds_both_independent_requirements() {
        assert_eq!(check_blocks(4096,100,90,4,4097,4097),Ok(()));
        assert_eq!(check_blocks(4096,100,90,3,4097,4097),Err(StageError::InsufficientStorage));
        assert_eq!(check_blocks(4096,100,90,1,1,1),Err(StageError::InsufficientStorage));
        assert_eq!(check_blocks(4096,100,90,0,1,0),Err(StageError::InsufficientStorage));
        assert_eq!(check_blocks(4096,100,90,1,0,4096),Ok(()));
    }
    #[test]
    fn impossible_observations_and_overflow_fail_closed() {
        for (f,b,free,available) in [(0,100,90,80),(4096,100,101,80),(4096,100,90,91)] {
            assert_eq!(check_blocks(f,b,free,available,0,0),Err(StageError::StorageUnknown));
        }
        assert_eq!(check_blocks(1,u64::MAX,u64::MAX,u64::MAX,u64::MAX,1),Err(StageError::InsufficientStorage));
        assert_eq!(check_blocks(u64::MAX,2,2,2,u64::MAX,u64::MAX),Ok(()));
    }
}
