//! Focused security regression vectors for the exact ACL allowlist.
use super::{private_acl,sid_at};
const USER:&[u8]=&[1,2,0,0,0,0,0,5,21,0,0,0,7,0,0,0];
const OTHER_AUTHORITY:&[u8]=&[1,2,0,0,0,0,0,9,21,0,0,0,7,0,0,0];
const WORLD:&[u8]=&[1,1,0,0,0,0,0,1,0,0,0,0];

fn acl(aces:&[(u8,u8,u32,&[u8])])->Vec<u8> {
    let size=8+aces.iter().map(|a|8+a.3.len()).sum::<usize>();
    let mut result=vec![2,0];
    result.extend_from_slice(&(size as u16).to_le_bytes());
    result.extend_from_slice(&(aces.len() as u16).to_le_bytes());
    result.extend_from_slice(&[0,0]);
    for &(kind,flags,mask,sid) in aces {
        result.extend_from_slice(&[kind,flags]);
        result.extend_from_slice(&((sid.len()+8) as u16).to_le_bytes());
        result.extend_from_slice(&mask.to_le_bytes());
        result.extend_from_slice(sid);
    }
    result
}
#[test]
fn rejects_principal_aliases_inherited_world_and_missing_effective_owner_grant() {
    let grant=(0,0,0x1f01ff,USER);
    assert!(private_acl(&acl(&[grant]),USER,USER));
    for other in [OTHER_AUTHORITY,WORLD] {
        for flags in [0,1,2,3,8,16,19,24] {
            assert!(!private_acl(&acl(&[grant,(0,flags,0x1f01ff,other)]),USER,USER));
        }
    }
    assert!(!private_acl(&acl(&[(0,8,0x1f01ff,USER)]),USER,USER));
    assert!(!private_acl(&acl(&[(0,0,0,USER)]),USER,USER));
    assert!(!private_acl(&acl(&[grant]),OTHER_AUTHORITY,USER));
}
#[test]
fn malformed_descriptor_slices_and_ace_lengths_do_not_overread_or_admit() {
    let good=acl(&[(0,0,0x1f01ff,USER)]);
    for n in 0..good.len() {assert!(!private_acl(&good[..n],USER,USER));}
    for size in [0u16,4,8,12,15,17,65535] {
        let mut bad=good.clone();
        bad[10..12].copy_from_slice(&size.to_le_bytes());
        assert!(!private_acl(&bad,USER,USER));
    }
    for flags in [0x20,0x40,0x80,0xff] {
        let mut bad=good.clone();bad[9]=flags;
        assert!(!private_acl(&bad,USER,USER));
    }
    for start in [USER.len(),USER.len()+1,usize::MAX] {
        assert!(sid_at(USER,start).is_none());
    }
    for count in [0,16,255] {
        let mut bad=good.clone();bad[17]=count;
        assert!(!private_acl(&bad,USER,USER));
    }
}
