//! Reads the variable-length processor list of 64-bit Windows.
#![forbid(unsafe_code)]

const CORE: u32 = 0;
const CACHE: u32 = 2;

/// The masks of the physical cores and of the level-3 caches. `None` for a
/// malformed list, a second processor group, or no core.
pub(crate) fn project(mut list: &[u8]) -> Option<(Vec<u64>, Vec<u64>)> {
    let (mut cores, mut caches) = (Vec::new(), Vec::new());
    let mut seen = 0u64;
    while !list.is_empty() {
        let word = |at: usize| Some(u32::from_le_bytes(list.get(at..at + 4)?.try_into().ok()?));
        let size = word(4)? as usize;
        if size < 8 { return None; }
        let record = list.get(..size)?;
        let half = |at: usize| Some(u16::from_le_bytes(record.get(at..at + 2)?.try_into().ok()?));
        // One group, the first; older systems leave a cache's group count at zero.
        let mask = |count: usize, at: usize| {
            let one = half(count)? <= 1 && half(at + 8)? == 0;
            let mask = u64::from_le_bytes(record.get(at..at + 8)?.try_into().ok()?);
            (one && mask != 0).then_some(mask)
        };
        match word(0)? {
            CORE => {
                let core = mask(30, 32)?;
                if half(30)? != 1 || seen & core != 0 { return None; }
                seen |= core;
                cores.push(core);
            }
            CACHE if *record.get(8)? == 3 => caches.push(mask(38, 40)?),
            _ => {}
        }
        list = &list[size..];
    }
    (!cores.is_empty()).then_some((cores, caches))
}

/// The system mask covers the entire group, even for a restricted process.
pub(crate) fn snapshot(list: &[u8], allowed: u64, system: u64) -> Option<(Vec<u64>, Vec<u64>)> {
    let (cores, caches) = project(list)?;
    let online = cores.iter().fold(0, |all, mask| all | mask);
    (allowed != 0 && allowed & !system == 0 && online == system).then_some((cores, caches))
}

#[cfg(test)]
mod tests {
    use super::project;

    fn record(kind: u32, level: u8, groups: u16, mask: u64, group: u16) -> Vec<u8> {
        let mut record = vec![0u8; if kind == 0 { 48 } else { 56 }];
        let (size, count, at) = (record.len() as u32, if kind == 0 { 30 } else { 38 }, if kind == 0 { 32 } else { 40 });
        record[..4].copy_from_slice(&kind.to_le_bytes());
        record[4..8].copy_from_slice(&size.to_le_bytes());
        record[8] = level;
        record[count..count + 2].copy_from_slice(&groups.to_le_bytes());
        record[at..at + 8].copy_from_slice(&mask.to_le_bytes());
        record[at + 8..at + 10].copy_from_slice(&group.to_le_bytes());
        record
    }

    #[test]
    fn cores_and_level_three_caches_are_read_and_the_rest_is_skipped() {
        let list = [record(0, 1, 1, 0b0011, 0), record(2, 1, 1, 0b0011, 0), record(0, 1, 1, 0b1100, 0),
            record(2, 3, 0, 0b1111, 0), record(4, 0, 1, 1, 0)].concat();
        assert_eq!(project(&list), Some((vec![0b0011, 0b1100], vec![0b1111])));
        for end in 0..list.len() {
            // A cut between two records leaves a shorter valid list.
            let whole = [48, 104, 152, 208].contains(&end);
            assert_eq!(project(&list[..end]).is_some(), whole, "{end}");
        }
    }

    #[test]
    fn ambiguous_and_missing_core_groups_are_rejected() {
        let overlapping = [record(0, 0, 1, 3, 0), record(0, 0, 1, 6, 0)].concat();
        assert_eq!(project(&overlapping), None);
        assert_eq!(project(&record(0, 0, 0, 1, 0)), None);
    }

    #[test]
    fn a_restricted_process_still_observes_the_system_partition() {
        let list = [record(0, 0, 1, 0b0011, 0), record(0, 0, 1, 0b1000, 0)].concat();
        for allowed in 0..16 {
            let result = super::snapshot(&list, allowed, 0b1011);
            let valid = allowed != 0 && allowed & 0b0100 == 0;
            assert_eq!(result.map(|(cores, _)| cores), valid.then_some(vec![3, 8]));
        }
        assert!(super::snapshot(&list, 1, 0b1111).is_none());
        assert!(super::snapshot(&list, 1, 0b0011).is_none());
    }

    #[test]
    fn a_second_group_an_empty_mask_and_a_size_of_zero_are_refused() {
        assert_eq!(project(&record(0, 0, 2, 1, 0)), None);
        assert_eq!(project(&record(0, 0, 1, 1, 1)), None);
        assert_eq!(project(&record(0, 0, 1, 0, 0)), None);
        assert_eq!(project(&[0; 48]), None);
    }
}
