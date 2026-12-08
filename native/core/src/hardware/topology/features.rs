//! Local ISA and memory observations; no physical attestation or admission authority.

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum IsaExtension {
    Sse2, Ssse3, Sse41, Sse42, Avx, Avx2, Fma, Avx512f,
    Neon, Dotprod, Fp16, Sve, Sve2,
}

/// A finite set of standard-library feature checks in this process/build context.
/// A negative check is not proof of absent physical hardware; a positive check
/// can reflect a compile-time target feature. Neither describes every core.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessIsaObservation {
    pub detected: Vec<IsaExtension>,
    pub not_detected: Vec<IsaExtension>,
}

impl ProcessIsaObservation {
    fn from_checks(checks: &[(IsaExtension, bool)]) -> Self {
        let mut result = Self { detected: Vec::new(), not_detected: Vec::new() };
        for &(feature, detected) in checks {
            if detected { result.detected.push(feature); }
            else { result.not_detected.push(feature); }
        }
        result
    }
}

pub(super) fn process_isa() -> Option<ProcessIsaObservation> {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        use IsaExtension::*;
        use std::arch::is_x86_feature_detected as has;
        Some(ProcessIsaObservation::from_checks(&[
            (Sse2, has!("sse2")), (Ssse3, has!("ssse3")),
            (Sse41, has!("sse4.1")), (Sse42, has!("sse4.2")),
            (Avx, has!("avx")), (Avx2, has!("avx2")),
            (Fma, has!("fma")), (Avx512f, has!("avx512f")),
        ]))
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        use IsaExtension::*;
        use std::arch::is_aarch64_feature_detected as has;
        Some(ProcessIsaObservation::from_checks(&[
            (Neon, has!("neon")), (Dotprod, has!("dotprod")),
            (Fp16, has!("fp16")), (Sve, has!("sve")), (Sve2, has!("sve2")),
        ]))
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64",
        all(target_arch = "aarch64", target_os = "linux"))))]
    { None }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct NumaNodeClass {
    pub online_threads: usize,
    /// Kernel-reported node MemTotal (bytes), not installed DIMM capacity.
    pub reported_total_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum MemoryTechnology {
    Ddr3, Ddr4, Ddr5, Lpddr3, Lpddr4, Lpddr5,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ReportedDimmClass {
    pub bytes: u64,
    pub technology: Option<MemoryTechnology>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct EdacControllerClass {
    /// Populated kernel-reported DIMM entries; absent/unsupported is unknown.
    /// The kernel can report ranks instead, which this slice does not count as DIMMs.
    pub populated_dimms: Option<Vec<ReportedDimmClass>>,
    /// Distinct populated channel coordinates under the supported location grammar.
    /// This is not the number of physically present/active memory channels.
    pub reported_populated_channels: Option<usize>,
}

/// Registered EDAC controller instances, not all physical memory controllers.
/// No serial, label, controller name, location ID or raw strings are returned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EdacMemoryObservation {
    pub controllers: Vec<EdacControllerClass>,
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn numa_total_bytes(text: &str, node: u32) -> Option<u64> {
    let mut total = None;
    for line in text.lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        if words.get(2) != Some(&"MemTotal:") { continue; }
        if words.len() != 5 || words[0] != "Node" ||
            words[1].parse::<u32>().ok()? != node || words[4] != "kB" || total.is_some() {
            return None;
        }
        total = Some(words[3].parse::<u64>().ok()?.checked_mul(1024)?);
    }
    total
}

#[cfg(any(target_os = "linux", test))]
mod edac {
    use super::*;
    use std::collections::BTreeSet;

    const MAX_DIMMS: usize = 128;

    fn technology(value: &str) -> Option<MemoryTechnology> {
        use MemoryTechnology::*;
        match value.trim() {
            "DDR3" | "Registered-DDR3" | "Unbuffered-DDR3" => Some(Ddr3),
            "DDR4" | "Registered-DDR4" | "Unbuffered-DDR4" => Some(Ddr4),
            "DDR5" | "Registered-DDR5" | "Unbuffered-DDR5" => Some(Ddr5),
            "LPDDR3" => Some(Lpddr3),
            "LPDDR4" => Some(Lpddr4),
            "LPDDR5" => Some(Lpddr5),
            _ => None,
        }
    }

    fn location(value: &str) -> Option<(Option<u16>, u16, u16)> {
        let words: Vec<_> = value.split_whitespace().collect();
        match words.as_slice() {
            ["channel", channel, "slot", slot] =>
                Some((None, channel.parse().ok()?, slot.parse().ok()?)),
            ["branch", branch, "channel", channel, "slot", slot] =>
                Some((Some(branch.parse().ok()?), channel.parse().ok()?, slot.parse().ok()?)),
            _ => None,
        }
    }

    fn project_dimms(
        entries: &[(Option<String>, Option<String>, Option<String>)],
    ) -> EdacControllerClass {
        let unknown = EdacControllerClass {
            populated_dimms: None, reported_populated_channels: None,
        };
        if entries.is_empty() || entries.len() > MAX_DIMMS { return unknown; }
        let mut dimms = Vec::new();
        let mut locations = BTreeSet::new();
        let mut channels = BTreeSet::new();
        let mut complete_locations = true;
        let mut branch_shape = None;
        for (size, kind, raw_location) in entries {
            let Some(bytes) = size.as_deref().and_then(|v| v.trim().parse::<u64>().ok())
                .and_then(|v| v.checked_mul(1024 * 1024)) else { return unknown; };
            if bytes == 0 { continue; }
            dimms.push(ReportedDimmClass { bytes, technology: kind.as_deref().and_then(technology) });
            if let Some((branch, channel, slot)) = raw_location.as_deref().and_then(location) {
                if branch_shape.is_some_and(|shape| shape != branch.is_some()) ||
                    !locations.insert((branch, channel, slot)) {
                    complete_locations = false;
                }
                branch_shape = Some(branch.is_some());
                channels.insert((branch, channel));
            } else {
                complete_locations = false;
            }
        }
        dimms.sort();
        EdacControllerClass {
            populated_dimms: Some(dimms),
            reported_populated_channels: complete_locations.then_some(channels.len()),
        }
    }

    #[cfg(target_os = "linux")]
    mod sysfs {
        use super::*;
        use std::{fs, io::Read, path::{Path, PathBuf}};
        const MAX_CONTROLLERS: usize = 64;
        const MAX_ENTRIES: usize = 256;
        const MAX_ATTRIBUTE: usize = 128;

        fn numbered(name: &str, prefix: &str) -> bool {
            name.strip_prefix(prefix).is_some_and(|suffix| !suffix.is_empty()
                && suffix.bytes().all(|b| b.is_ascii_digit()) && suffix.parse::<u16>().is_ok())
        }

        fn directories(path: &Path, prefix: &str, max: usize) -> Option<Vec<PathBuf>> {
            let mut found = Vec::new();
            for (index, entry) in fs::read_dir(path).ok()?.enumerate() {
                if index >= MAX_ENTRIES { return None; }
                let entry = entry.ok()?;
                if !entry.file_name().to_str().is_some_and(|name| numbered(name, prefix)) { continue; }
                if !entry.file_type().ok()?.is_dir() || found.len() >= max { return None; }
                found.push(entry.path());
            }
            found.sort();
            Some(found)
        }

        fn attribute(path: &Path, name: &str) -> Option<String> {
            let mut value = String::new();
            fs::File::open(path.join(name)).ok()?
                .take((MAX_ATTRIBUTE + 1) as u64).read_to_string(&mut value).ok()?;
            (value.len() <= MAX_ATTRIBUTE).then_some(value)
        }

        fn controller(path: &Path) -> Option<EdacControllerClass> {
            let dimms = directories(path, "dimm", MAX_DIMMS)?;
            let ranks = directories(path, "rank", MAX_DIMMS)?;
            if !ranks.is_empty() || dimms.is_empty() {
                return Some(EdacControllerClass {
                    populated_dimms: None, reported_populated_channels: None,
                });
            }
            let entries: Vec<_> = dimms.iter().map(|dimm| (
                attribute(dimm, "size"), attribute(dimm, "dimm_mem_type"),
                attribute(dimm, "dimm_location"),
            )).collect();
            // A disappearing/appearing DIMM invalidates this controller's snapshot.
            if directories(path, "dimm", MAX_DIMMS)? != dimms ||
                !directories(path, "rank", MAX_DIMMS)?.is_empty() { return None; }
            Some(project_dimms(&entries))
        }

        pub(super) fn inspect() -> Option<EdacMemoryObservation> {
            let root = Path::new("/sys/devices/system/edac/mc");
            let paths = directories(root, "mc", MAX_CONTROLLERS)?;
            let mut controllers: Vec<_> = paths.iter().map(|path| controller(path))
                .collect::<Option<_>>()?;
            if directories(root, "mc", MAX_CONTROLLERS)? != paths { return None; }
            controllers.sort();
            Some(EdacMemoryObservation { controllers })
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn inspect() -> Option<EdacMemoryObservation> { sysfs::inspect() }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn dimm(size: &str, tech: &str, location: &str) -> (Option<String>, Option<String>, Option<String>) {
            (Some(size.into()), Some(tech.into()), Some(location.into()))
        }

        #[test]
        fn reports_only_populated_channel_coordinates_and_known_technologies() {
            let report = project_dimms(&[
                dimm("8192", "Unbuffered-DDR4", "channel 1 slot 0"),
                dimm("8192", "DDR4", "channel 0 slot 0"),
                dimm("4096", "DDR4", "channel 0 slot 1"),
                dimm("0", "Unknown", "channel 2 slot 0"),
            ]);
            assert_eq!(report.reported_populated_channels, Some(2));
            let dimms = report.populated_dimms.unwrap();
            assert_eq!(dimms.len(), 3);
            assert_eq!(dimms[0].bytes, 4 * 1024 * 1024 * 1024);
            assert_eq!(dimms[0].technology, Some(MemoryTechnology::Ddr4));
        }

        #[test]
        fn branch_coordinates_are_distinct_but_never_returned() {
            let report = project_dimms(&[
                dimm("1", "DDR5", "branch 7 channel 0 slot 0"),
                dimm("1", "DDR5", "branch 8 channel 0 slot 0"),
            ]);
            assert_eq!(report.reported_populated_channels, Some(2));
            assert!(!format!("{report:?}").contains("branch"));
        }

        #[test]
        fn unsupported_or_ambiguous_locations_do_not_guess_channels() {
            for entries in [
                vec![dimm("1", "private label", "csrow 1 channel 0")],
                vec![dimm("1", "DDR5", "channel 0 slot 0"), dimm("1", "DDR5", "channel 0 slot 0")],
                vec![dimm("1", "DDR5", "channel 0 slot 0"), dimm("1", "DDR5", "branch 0 channel 0 slot 0")],
            ] {
                let report = project_dimms(&entries);
                assert!(report.populated_dimms.is_some());
                assert_eq!(report.reported_populated_channels, None);
                assert!(!format!("{report:?}").contains("private label"));
            }
            assert_eq!(project_dimms(&[dimm("18446744073709551615", "DDR5", "channel 0 slot 0")]).populated_dimms, None);
            assert_eq!(project_dimms(&[]).populated_dimms, None);
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn edac_memory() -> Option<EdacMemoryObservation> { edac::inspect() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_projection_keeps_negative_checks_separate() {
        let value = ProcessIsaObservation::from_checks(&[
            (IsaExtension::Avx, true), (IsaExtension::Avx512f, false),
        ]);
        assert_eq!(value.detected, vec![IsaExtension::Avx]);
        assert_eq!(value.not_detected, vec![IsaExtension::Avx512f]);
    }

    #[test]
    fn node_capacity_is_checked_in_bytes_and_does_not_read_other_fields() {
        assert_eq!(numa_total_bytes("Node 2 MemTotal: 1024 kB\nNode 2 MemFree: 1 kB\n", 2), Some(1024 * 1024));
        assert_eq!(numa_total_bytes("Node 0 MemTotal: 0 kB", 0), Some(0));
        for text in ["Node 3 MemTotal: 1 kB", "Node 2 MemTotal: 1 MB",
            "Node 2 MemTotal: 18446744073709551615 kB",
            "Node 2 MemTotal: 1 kB\nNode 2 MemTotal: 2 kB", "Node 2 MemFree: 1 kB"] {
            assert_eq!(numa_total_bytes(text, 2), None);
        }
    }
}
