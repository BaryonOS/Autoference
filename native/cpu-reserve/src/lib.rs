//! CPU load assessment and whole-core planning for a bounded workload. No discovery, scheduling or execution authority.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
use alloc::vec::Vec;
use core::cmp::Reverse;

/// Whether active time strictly exceeded the threshold in parts per thousand.
/// Each sample is (total, idle) in cumulative ticks over the same processors.
/// Total includes idle. The caller checks source, freshness and comparability.
/// Invalid or stagnant counters give no decision.
pub fn load_above_v1(
    before: (u64, u64),
    after: (u64, u64),
    threshold_permille: u16,
) -> Option<bool> {
    let (total, idle) = before;
    let (new_total, new_idle) = after;
    if threshold_permille > 1000 || idle > total || new_idle > new_total {
        return None;
    }
    let elapsed = new_total.checked_sub(total).filter(|n| *n > 0)?;
    let active = elapsed.checked_sub(new_idle.checked_sub(idle)?)?;
    Some(u128::from(active) * 1000 > u128::from(elapsed) * u128::from(threshold_permille))
}

/// The job's CPUs and the reserve.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CpuReserve {
    /// `affinity['all']`: every allowed CPU of the usable physical cores.
    pub all: Vec<u32>,
    /// `len(affinity['physical'])`: the usable physical cores.
    pub physical: u32,
    pub reserved: Vec<u32>,
}

/// Each allowed logical processor must belong to exactly one physical core.
/// Pass only allowed members of each group. Cache groups are optional hints.
/// Keep one or two whole cores free, preferring distinct large L3 groups.
pub fn plan(
    allowed: &[u32],
    mut cores: Vec<Vec<u32>>,
    mut caches: Vec<Vec<u32>>,
) -> Option<CpuReserve> {
    let mut ids = allowed.to_vec();
    ids.sort_unstable();
    if ids.windows(2).any(|p| p[0] == p[1]) || cores.iter().any(Vec::is_empty) {
        return None;
    }
    let mut members: Vec<_> = cores.iter().flatten().copied().collect();
    members.sort_unstable();
    if members != ids {
        return None;
    }
    // Discovery order varies. Visit cores in order of the first allowed CPU.
    cores.sort_unstable_by_key(|group| group.iter().min().copied());
    for cache in &mut caches {
        cache.retain(|cpu| ids.binary_search(cpu).is_ok());
        cache.sort_unstable();
        cache.dedup();
    }
    if cores.len() < 3 {
        return None;
    }
    let keep = (cores.len() / 4).clamp(1, 2);
    // Match the topology walk: the first allowed CPU breaks equal-size ties.
    // Different reports can describe the same cache after affinity filtering.
    caches.sort_unstable();
    caches.dedup();
    caches.sort_by_key(|cpus| Reverse(cpus.len()));
    let mut reserve: Vec<usize> = Vec::new();
    for cpus in &caches {
        if reserve.len() == keep {
            break;
        }
        let inside = |i: &usize| {
            cores[*i].iter().all(|c| cpus.binary_search(c).is_ok()) && !reserve.contains(i)
        };
        if let Some(group) = (0..cores.len()).rev().find(inside) {
            reserve.push(group);
        }
    }
    for group in (0..cores.len()).rev() {
        if reserve.len() >= keep {
            break;
        }
        if !reserve.contains(&group) {
            reserve.push(group);
        }
    }
    let flatten = |reserved: bool| {
        let mut cpus: Vec<u32> = (0..cores.len())
            .filter(|i| reserve.contains(i) == reserved)
            .flat_map(|i| cores[i].iter().copied())
            .collect();
        cpus.sort_unstable();
        cpus
    };
    Some(CpuReserve {
        all: flatten(false),
        physical: (cores.len() - reserve.len()).try_into().ok()?,
        reserved: flatten(true),
    })
}

/// Project single-group affinity masks directly, without emulating filesystem paths.
pub fn from_masks(allowed: u64, cores: &[u64], caches: &[u64]) -> Option<CpuReserve> {
    let ids = |mask: u64| {
        (0..64u32)
            .filter(|cpu| mask >> cpu & 1 == 1)
            .collect::<Vec<_>>()
    };
    let groups = |masks: &[u64]| {
        masks
            .iter()
            .map(|mask| mask & allowed)
            .filter(|mask| *mask != 0)
            .map(ids)
            .collect::<Vec<_>>()
    };
    plan(&ids(allowed), groups(cores), groups(caches))
}

#[cfg(test)]
mod tests {
    use super::load_above_v1;

    #[test]
    fn load_requires_consistent_advancing_counters() {
        for pair in [
            ((10, 11), (20, 15)),
            ((10, 5), (10, 5)),
            ((10, 5), (9, 6)),
            ((10, 5), (11, 4)),
            ((10, 5), (11, 7)),
            ((10, 5), (11, 12)),
        ] {
            assert_eq!(load_above_v1(pair.0, pair.1, 100), None);
        }
        assert_eq!(load_above_v1((0, 0), (1, 0), 1001), None);
    }

    #[test]
    fn one_tick_decides_even_above_float_precision() {
        let scale = u64::MAX / 10;
        let before = (u64::MAX % 10, 0);
        let idle = 9 * scale;
        assert_eq!(
            load_above_v1(before, (u64::MAX, idle + 1), 100),
            Some(false)
        );
        assert_eq!(load_above_v1(before, (u64::MAX, idle), 100), Some(false));
        assert_eq!(load_above_v1(before, (u64::MAX, idle - 1), 100), Some(true));
        assert_eq!(load_above_v1((0, 0), (1, 0), 1000), Some(false));
        assert_eq!(load_above_v1((0, 0), (1, 1), 0), Some(false));
    }
}
