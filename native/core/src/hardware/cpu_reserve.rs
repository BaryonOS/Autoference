//! H03 CPU reserve for the supervised CPU reference run: Python
//! `hardware.topology` (hardware.py:29-57). Whole physical cores of the
//! allowed CPUs stay free for the desktop and the supervisor,
//! `max(1, min(2, cores // 4))` of them, one per L3 cache group when possible;
//! fewer than three allowed physical cores refuse. Local CPU IDs only: nothing
//! here is serialized or belongs in a result.
use std::cmp::Reverse;

/// The job's CPUs and the reserve.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CpuReserve {
    /// `affinity['all']`: every allowed CPU of the usable physical cores.
    pub all: Vec<u32>,
    /// `len(affinity['physical'])`: the usable physical cores.
    pub physical: u32,
    pub reserved: Vec<u32>,
}

// shortcut: Python globs every `index*`; sysfs numbers them from 0, and no
// known CPU has more than a handful. Raise if one does.
const CACHE_INDEXES: u32 = 16;

/// `allowed` CPUs (any order); `read(relative)` is a file below
/// `/sys/devices/system/cpu/`, trimmed, or `None` when absent. Defaults as in
/// Python: package and die `0`, core the CPU number, an L3 list the CPU.
/// `None` below three physical cores or on a cache list Python's `cpulist`
/// cannot parse.
pub fn plan(allowed: &[u32], read: impl Fn(&str) -> Option<String>) -> Option<CpuReserve> {
    let mut allowed = allowed.to_vec();
    allowed.sort_unstable();
    allowed.dedup();
    // Insertion-ordered, as Python dicts are.
    let mut cores: Vec<([String; 3], Vec<u32>)> = Vec::new();
    let mut caches: Vec<(String, Vec<u32>)> = Vec::new();
    for &cpu in &allowed {
        let field = |name: &str, default: String| read(&format!("cpu{cpu}/topology/{name}")).unwrap_or(default);
        let key = [field("physical_package_id", "0".into()), field("die_id", "0".into()), field("core_id", cpu.to_string())];
        match cores.iter_mut().find(|(k, _)| *k == key) {
            Some((_, group)) => group.push(cpu),
            None => cores.push((key, vec![cpu])),
        }
        for index in 0..CACHE_INDEXES {
            let file = |name: &str| read(&format!("cpu{cpu}/cache/index{index}/{name}"));
            if file("level").as_deref() != Some("3") {
                continue;
            }
            let list = file("shared_cpu_list").unwrap_or(cpu.to_string());
            let ranges = cpu_list(&list)?;
            let members = allowed.iter().copied().filter(|c| ranges.iter().any(|(lo, hi)| (lo..=hi).contains(&c))).collect();
            match caches.iter_mut().find(|(k, _)| *k == list) {
                Some(entry) => entry.1 = members,
                None => caches.push((list, members)),
            }
        }
    }
    if cores.len() < 3 {
        return None;
    }
    let keep = (cores.len() / 4).clamp(1, 2);
    // Stable, largest first, as Python's `sorted(..., reverse=True)`.
    caches.sort_by_key(|(_, cpus)| Reverse(cpus.len()));
    let mut reserve: Vec<usize> = Vec::new();
    for (_, cpus) in &caches {
        let inside = |i: &usize| cores[*i].1.iter().all(|c| cpus.contains(c)) && !reserve.contains(i);
        if let Some(group) = (0..cores.len()).rev().find(inside) {
            if reserve.len() < keep {
                reserve.push(group);
            }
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
        let mut cpus: Vec<u32> = (0..cores.len()).filter(|i| reserve.contains(i) == reserved)
            .flat_map(|i| cores[i].1.iter().copied()).collect();
        cpus.sort_unstable();
        cpus
    };
    Some(CpuReserve { all: flatten(false), physical: (cores.len() - reserve.len()) as u32, reserved: flatten(true) })
}

/// Python `cpulist`: comma-separated `n` or `a-b`; an empty or non-numeric
/// part refuses, a reversed range is empty.
fn cpu_list(text: &str) -> Option<Vec<(u32, u32)>> {
    text.split(',').map(|part| {
        let (lo, hi) = part.split_once('-').unwrap_or((part, part));
        Some((lo.trim().parse().ok()?, hi.trim().parse().ok()?))
    }).collect()
}

/// This process's allowed CPUs and the local sysfs topology.
/// The same rule from bit masks of logical processors: those allowed, those of
/// each physical core and those of each level-3 cache (up to 64 processors).
pub fn from_masks(allowed: u64, cores: &[u64], caches: &[u64]) -> Option<CpuReserve> {
    let of = |mask: u64| (0..64u32).filter(move |cpu| mask >> cpu & 1 == 1);
    // A processor of no known core would count as a core of its own.
    if allowed & !cores.iter().fold(0, |all, core| all | core) != 0 { return None; }
    plan(&of(allowed).collect::<Vec<_>>(), |relative| {
        let (cpu, field) = relative.strip_prefix("cpu")?.split_once('/')?;
        let holds = |mask: &&u64| **mask >> cpu.parse::<u32>().unwrap_or(0) & 1 == 1;
        match field {
            "topology/core_id" => Some(cores.iter().find(holds)?.trailing_zeros().to_string()),
            "cache/index0/level" => caches.iter().find(holds).map(|_| "3".into()),
            "cache/index0/shared_cpu_list" => Some(of(*caches.iter().find(holds)?).map(|cpu| cpu.to_string()).collect::<Vec<_>>().join(",")),
            _ => None,
        }
    })
}

#[cfg(target_os = "linux")]
pub fn observe() -> Option<CpuReserve> {
    use std::io::Read;
    let set = rustix::thread::sched_getaffinity(None).ok()?;
    // shortcut: CPU_SETSIZE (1024) CPUs at most; larger hosts refuse to plan
    // beyond it. Upgrade to a dynamic mask if one is supported.
    let allowed: Vec<u32> = (0..rustix::thread::CpuSet::MAX_CPU).filter(|&cpu| set.is_set(cpu))
        .filter_map(|cpu| u32::try_from(cpu).ok()).collect();
    plan(&allowed, |relative| {
        let mut text = String::new();
        let file = std::fs::File::open(format!("/sys/devices/system/cpu/{relative}")).ok()?;
        file.take(4096).read_to_string(&mut text).ok()?;
        Some(text.trim().to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_give_the_same_reserve_as_the_topology_they_describe() {
        // Four cores of two threads, two caches: the last core of the first largest cache is kept free first.
        let found = from_masks(0xff, &[0b11, 0b1100, 0b11_0000, 0b1100_0000], &[0x0f, 0xf0]).unwrap();
        assert_eq!(found, CpuReserve { all: vec![0, 1, 4, 5, 6, 7], physical: 3, reserved: vec![2, 3] });
        // A core of which only one thread is allowed still counts once.
        assert_eq!(from_masks(0b10101, &[0b11, 0b1100, 0b11_0000], &[]).unwrap().physical, 2);
        assert_eq!(from_masks(0xff, &[0b11, 0b1100], &[]), None);
        assert_eq!(from_masks(0b1111, &[0b11, 0b1100], &[0b1111]), None);
    }
    use serde_json::Value;

    #[test]
    fn the_reserve_matches_python_hardware_topology() {
        let vectors: Value = serde_json::from_str(include_str!("../../tests/fixtures/h03-cpu-reserve-vectors.json")).unwrap();
        let cases = vectors["cases"].as_array().unwrap();
        assert!(cases.len() >= 10);
        for case in cases {
            let allowed: Vec<u32> = case["allowed"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            let files = case["files"].as_object().unwrap();
            let actual = plan(&allowed, |relative| files.get(relative).map(|v| v.as_str().unwrap().to_owned()));
            let ids = |v: &Value| v.as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect::<Vec<_>>();
            let expected = case["expected"].as_object().map(|e| CpuReserve {
                all: ids(&e["all"]), physical: e["physical"].as_u64().unwrap() as u32, reserved: ids(&e["reserved"]),
            });
            assert_eq!(actual, expected, "{}", case["name"]);
        }
    }

    #[test]
    fn an_unparsable_cache_list_refuses_like_python() {
        let read = |relative: &str| match relative.rsplit('/').next() {
            Some("level") if relative.contains("index0") => Some("3".to_owned()),
            Some("shared_cpu_list") => Some("0-x".to_owned()),
            _ => None,
        };
        assert_eq!(plan(&[0, 1, 2, 3], read), None);
        assert_eq!(cpu_list("0-3,8"), Some(vec![(0, 3), (8, 8)]));
        assert_eq!(cpu_list(""), None);
    }
}
