//! H03 CPU reserve for the supervised CPU reference run: Python
//! `hardware.topology` (hardware.py:29-57). Whole physical cores of the
//! allowed CPUs stay free for the desktop and the supervisor,
//! `max(1, min(2, cores // 4))` of them, one per L3 cache group when possible;
//! fewer than three allowed physical cores refuse. Local CPU IDs only: nothing
//! here is serialized or belongs in a result.
pub use autoference_cpu_reserve::{from_masks, load_above_v1, CpuReserve};

// shortcut: Python globs every `index*`; sysfs numbers them from 0, and no
// known CPU has more than a handful. Raise if one does.
const CACHE_INDEXES: u32 = 16;

/// Local topology and reserve from one affinity-filtered sysfs walk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CpuLayout {
    pub reserve: CpuReserve,
    pub cores: Vec<Vec<u32>>,
    pub l3: Vec<(Vec<u32>, String)>,
}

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
    for &cpu in &allowed {
        let field = |name: &str, default: String| read(&format!("cpu{cpu}/topology/{name}")).unwrap_or(default);
        let key = [field("physical_package_id", "0".into()), field("die_id", "0".into()), field("core_id", cpu.to_string())];
        match cores.iter_mut().find(|(k, _)| *k == key) {
            Some((_, group)) => group.push(cpu),
            None => cores.push((key, vec![cpu])),
        }
    }
    with_caches(&allowed, cores.into_iter().map(|(_, members)| members).collect(), read, false).map(|layout| layout.reserve)
}

// Live supervision must not manufacture physical cores from missing core IDs.
#[cfg(any(target_os = "linux", test))]
fn observed_plan(
    allowed: &[u32], read: impl Fn(&str) -> Option<String>, manifest: bool,
) -> Option<CpuLayout> {
    let groups = super::topology::linux::core_groups(
        &|path| read(path.strip_prefix("cpu/")?), &allowed.iter().copied().collect(),
    )?;
    with_caches(allowed, groups.into_iter().map(|group| group.into_iter().collect()).collect(), read, manifest)
}

fn with_caches(
    allowed: &[u32], cores: Vec<Vec<u32>>, read: impl Fn(&str) -> Option<String>, manifest: bool,
) -> Option<CpuLayout> {
    let mut l3 = Vec::new();
    let mut reports = 0;
    for &cpu in allowed {
        let mut reported = false;
        for index in 0..CACHE_INDEXES {
            let file = |name: &str| read(&format!("cpu{cpu}/cache/index{index}/{name}"));
            if file("level").as_deref() != Some("3") {
                continue;
            }
            let list = file("shared_cpu_list");
            let list = if manifest { list? } else { list.unwrap_or_else(|| cpu.to_string()) };
            let ranges = cpu_list(&list)?;
            let members: Vec<_> = allowed.iter().copied()
                .filter(|c| ranges.iter().any(|(lo, hi)| (lo..=hi).contains(&c))).collect();
            let mut size = String::new();
            if manifest {
                if reported || !members.contains(&cpu) || ranges.iter().any(|(lo, hi)| lo > hi) {
                    return None;
                }
                reported = true;
                reports += 1;
                size = file("size")?;
                let count = size.strip_suffix(['K', 'M', 'G'])?;
                if !count.bytes().all(|b| b.is_ascii_digit()) || count.parse::<u64>().ok()? == 0 {
                    return None;
                }
            }
            let group = (members, size);
            if !l3.contains(&group) {
                l3.push(group);
            }
        }
    }
    // A reported L3 must partition the allowed CPUs into whole cores.
    // Different sizes for the same members would count those CPUs twice.
    if manifest && !l3.is_empty() && (reports != allowed.len()
        || l3.iter().map(|(members, _)| members.len()).sum::<usize>() != allowed.len()
        || cores.iter().any(|core| !l3.iter().any(|(members, _)| core.iter().all(|c| members.contains(c)))))
    {
        return None;
    }
    let reserve = autoference_cpu_reserve::plan(allowed, cores.clone(),
        l3.iter().map(|(members, _)| members.clone()).collect())?;
    Some(CpuLayout { reserve, cores, l3 })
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
#[cfg(target_os = "linux")]
pub fn observe() -> Option<CpuReserve> {
    observe_linux(false).map(|layout| layout.reserve)
}

/// Require complete, consistent L3 reports when L3 is present.
#[cfg(target_os = "linux")]
pub fn observe_layout() -> Option<CpuLayout> {
    observe_linux(true)
}

#[cfg(target_os = "linux")]
fn observe_linux(manifest: bool) -> Option<CpuLayout> {
    let set = rustix::thread::sched_getaffinity(None).ok()?;
    // shortcut: CPU_SETSIZE (1024) CPUs at most; larger hosts refuse to plan
    // beyond it. Upgrade to a dynamic mask if one is supported.
    let allowed: Vec<u32> = (0..rustix::thread::CpuSet::MAX_CPU).filter(|&cpu| set.is_set(cpu))
        .filter_map(|cpu| u32::try_from(cpu).ok()).collect();
    observed_plan(&allowed, |relative| {
        Some(super::topology::linux::read_attribute(&format!("cpu/{relative}"))?.trim().to_owned())
    }, manifest)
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

    #[test]
    fn ambiguous_physical_cores_cannot_form_a_reserve() {
        // Logical CPU 1 cannot belong to both the reserved and a usable core.
        assert_eq!(from_masks(0b1111, &[0b0011, 0b0100, 0b1010], &[]), None);
    }

    #[test]
    fn mask_order_and_inaccessible_processors_do_not_change_the_reserve() {
        let expected = CpuReserve { all: vec![0, 1, 4, 5, 6, 7], physical: 3, reserved: vec![2, 3] };
        assert_eq!(from_masks(255, &[192, 48, 12, 3, 256], &[496, 15]), Some(expected));
    }

    #[test]
    fn both_adapters_agree_for_every_affinity_on_four_smt_cores() {
        for mask in 0..=255u64 {
            let allowed: Vec<u32> = (0..8).filter(|cpu| mask >> cpu & 1 != 0).collect();
            let read = |path: &str| {
                let (cpu, field) = path.strip_prefix("cpu")?.split_once('/')?;
                let cpu = cpu.parse::<u32>().ok()?;
                match field {
                    "topology/physical_package_id" => Some("0".into()),
                    "topology/core_cpus_list" => Some(format!("{}-{}", cpu & !1, cpu | 1)),
                    "topology/core_id" => Some((cpu / 2).to_string()),
                    "cache/index2/level" => Some("3".into()),
                    "cache/index2/shared_cpu_list" => Some(if cpu < 4 { "0-3" } else { "4-7" }.into()),
                    _ => None,
                }
            };
            let sysfs = plan(&allowed, read);
            assert_eq!(observed_plan(&allowed, read, false).map(|layout| layout.reserve), sysfs, "{mask:#x}");
            assert_eq!(from_masks(mask, &[48, 3, 192, 12], &[240, 15]), sysfs, "{mask:#x}");
        }
    }

    #[test]
    fn supervised_reserve_needs_consistent_siblings_even_without_core_ids() {
        let observe = |first: Option<&str>, package: &str| observed_plan(&[0, 1, 2, 3], |path| {
            let value = match path {
                "cpu0/topology/physical_package_id" => package,
                name if name.ends_with("/physical_package_id") => "0",
                "cpu0/topology/thread_siblings_list" => first?,
                "cpu1/topology/thread_siblings_list" => "0-1",
                "cpu2/topology/thread_siblings_list" => "2",
                "cpu3/topology/thread_siblings_list" => "3",
                _ => return None,
            };
            Some(value.to_owned())
        }, false).map(|layout| layout.reserve);
        assert_eq!(observe(Some("0-1"), "0"), from_masks(15, &[3, 4, 8], &[]));
        for first in [None, Some("bad"), Some("0"), Some("0-2")] {
            assert_eq!(observe(first, "0"), None);
        }
        assert_eq!(observe(Some("0-1"), "-1"), None);
        assert_eq!(observe(Some("0-1"), "1"), None);
    }

    #[test]
    fn manifest_uses_one_filtered_walk_and_requires_consistent_l3() {
        let layout = |first: Option<&str>, size: Option<&str>, second: &str, manifest| {
            let seen = std::cell::RefCell::new(std::collections::BTreeSet::new());
            observed_plan(&[0, 1, 2, 3], |path| {
                assert!(seen.borrow_mut().insert(path.to_owned()));
                Some(match path {
                    p if p.ends_with("/physical_package_id") => "0",
                    "cpu0/topology/core_cpus_list" | "cpu1/topology/core_cpus_list" => "0-1,8",
                    "cpu2/topology/core_cpus_list" => "2",
                    "cpu3/topology/core_cpus_list" => "3",
                    p if p.ends_with("index3/level") => "3",
                    "cpu0/cache/index3/shared_cpu_list" => first?,
                    "cpu1/cache/index3/shared_cpu_list" => second,
                    p if p.ends_with("/shared_cpu_list") => "2-3,9",
                    "cpu0/cache/index3/size" => size?,
                    p if p.ends_with("/size") => "8192K",
                    _ => return None,
                }.to_owned())
            }, manifest)
        };
        let found = layout(Some("0-1,8"), Some("8192K"), "0-1,8", true).unwrap();
        assert_eq!(found.cores, vec![vec![0, 1], vec![2], vec![3]]);
        assert_eq!(found.l3, vec![(vec![0, 1], "8192K".into()), (vec![2, 3], "8192K".into())]);
        assert_eq!(found.reserve, layout(Some("0-1,8"), None, "0-1,8", false).unwrap().reserve);
        for size in [None, Some("?"), Some("0K"), Some("8192K extra"), Some("4096K")] {
            assert!(layout(Some("0-1"), size, "0-1", true).is_none());
        }
        for (first, second) in [(None, "0-1"), (Some("0"), "1"), (Some("0-2"), "0-1")] {
            assert!(layout(first, Some("8192K"), second, true).is_none());
        }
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
