//! Conservative bounded SID/DACL projection of the native security descriptor.
#![forbid(unsafe_code)]
const SYSTEM:&[u8]=&[1,1,0,0,0,0,0,5,18,0,0,0];
const ADMINISTRATORS:&[u8]=&[1,2,0,0,0,0,0,5,32,0,0,0,32,2,0,0];
const MAX_ACES:usize=64;

pub(crate) fn sid_at(bytes:&[u8],start:usize)->Option<&[u8]> {
    let tail=bytes.get(start..)?;
    if tail.first()!=Some(&1) {return None;}
    let n=usize::from(*tail.get(1)?);
    if n==0 || n>15 {return None;}
    tail.get(..8+4*n)
}
fn u16_at(bytes:&[u8],start:usize)->Option<usize> {
    Some(usize::from(u16::from_le_bytes(bytes.get(start..start.checked_add(2)?)?.try_into().ok()?)))
}

/// Fail closed on null/empty, malformed, oversized, conditional/object/deny
/// ACEs and any grant (even inherit-only) to a principal outside the trust
/// boundary. System and local Administrators are privileged like Unix root.
/// Exact owner must match the non-impersonating process user. This does not
/// sandbox privileged or same-user processes.
pub(crate) fn private_acl(acl:&[u8],owner:&[u8],user:&[u8])->bool {
    fn check(acl:&[u8],owner:&[u8],user:&[u8])->Option<bool> {
        if owner!=user || sid_at(user,0)?!=user {return Some(false);}
        let header=acl.get(..8)?;
        if !matches!(header[0],2|4) || header[1]!=0 || header[6..8]!=[0,0] {
            return Some(false);
        }
        let size=u16_at(acl,2)?;
        let count=u16_at(acl,4)?;
        if size<8 || count==0 || count>MAX_ACES {return Some(false);}
        let acl=acl.get(..size)?;
        let mut pos=8usize;
        let mut user_grant=false;
        for _ in 0..count {
            let hdr=acl.get(pos..pos.checked_add(4)?)?;
            let len=u16_at(hdr,2)?;
            if hdr[0]!=0 || hdr[1]&!0x1f!=0 || len<16 || len%4!=0 {return Some(false);}
            let ace=acl.get(pos..pos.checked_add(len)?)?;
            let sid=sid_at(ace,8)?;
            if 8+sid.len()!=ace.len() || (sid!=user&&sid!=SYSTEM&&sid!=ADMINISTRATORS) {
                return Some(false);
            }
            if sid==user && hdr[1]&0x08==0 && ace[4..8]!=[0,0,0,0] {user_grant=true;}
            pos=pos.checked_add(len)?;
        }
        // A Windows ACL may reserve unused space after its declared ACEs.
        Some(user_grant)
    }
    check(acl,owner,user)==Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    const USER:&[u8]=&[1,2,0,0,0,0,0,5,21,0,0,0,7,0,0,0];
    const WORLD:&[u8]=&[1,1,0,0,0,0,0,1,0,0,0,0];
    fn ace(kind:u8,flags:u8,sid:&[u8])->Vec<u8> {
        let mut a=vec![kind,flags];
        a.extend_from_slice(&((sid.len()+8) as u16).to_le_bytes());
        a.extend_from_slice(&0x1f01ffu32.to_le_bytes());
        a.extend_from_slice(sid);
        a
    }
    fn acl(aces:&[Vec<u8>])->Vec<u8> {
        let mut a=vec![2,0];
        let size=8+aces.iter().map(Vec::len).sum::<usize>();
        a.extend_from_slice(&(size as u16).to_le_bytes());
        a.extend_from_slice(&(aces.len() as u16).to_le_bytes());
        a.extend_from_slice(&[0,0]);
        for ace in aces {a.extend_from_slice(ace);}
        a
    }
    #[test]
    fn exact_user_system_and_admin_are_only_supported_grants() {
        let a=acl(&[ace(0,0,USER),ace(0,0,SYSTEM),ace(0,0,ADMINISTRATORS)]);
        assert!(private_acl(&a,USER,USER));
        assert!(!private_acl(&a,SYSTEM,USER));
        assert!(!private_acl(&acl(&[ace(0,0,USER),ace(0,0,WORLD)]),USER,USER));
        assert!(!private_acl(&acl(&[ace(0,0,USER),ace(0,8,WORLD)]),USER,USER));
        assert!(!private_acl(&acl(&[ace(0,8,USER),ace(0,0,SYSTEM)]),USER,USER));
    }
    #[test]
    fn malformed_null_empty_and_unsupported_aces_fail_closed() {
        assert!(!private_acl(&[],USER,USER));
        assert!(!private_acl(&acl(&[]),USER,USER));
        for kind in [1,5,9,10,255] {
            assert!(!private_acl(&acl(&[ace(0,0,USER),ace(kind,0,USER)]),USER,USER));
        }
        let good=acl(&[ace(0,0,USER)]);
        for n in 0..good.len() {assert!(!private_acl(&good[..n],USER,USER));}
        let mut bad=good.clone();bad[10]=0;bad[11]=0;
        assert!(!private_acl(&bad,USER,USER));
        let mut bad=good.clone();bad[17]=255;
        assert!(!private_acl(&bad,USER,USER));
        let mut bad=good.clone();bad[4]=65;
        assert!(!private_acl(&bad,USER,USER));
    }
}

#[cfg(test)]
mod security_tests;
