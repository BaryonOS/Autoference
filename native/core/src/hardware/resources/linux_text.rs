//! Pure parsers for reviewed Linux aggregate telemetry text, without acquisition.
//! The caller owns source/target association and observation timestamps. These
//! values are not safety decisions, independent measurements or admission.

use super::{BasisPoints, ByteCapacity, SwapTraffic};

const MAX_MEMINFO_BYTES: usize = 64 * 1024;
const MAX_VMSTAT_BYTES: usize = 64 * 1024;
const MAX_PSI_BYTES: usize = 4096;

fn decimal_u64(value: &str) -> Option<u64> {
    if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn once<T>(slot: &mut Option<T>, value: T) -> Option<()> {
    if slot.is_some() {
        return None;
    }
    *slot = Some(value);
    Some(())
}

fn kib_bytes(value: &str) -> Option<u64> {
    let mut fields = value.split_ascii_whitespace();
    let number = decimal_u64(fields.next()?)?;
    if fields.next()? != "kB" || fields.next().is_some() {
        return None;
    }
    number.checked_mul(1024)
}

/// Project only the two exact /proc/meminfo fields. Linux's kB unit here is
/// 1024 bytes. Do not substitute MemFree or zero for missing MemAvailable.
pub fn parse_meminfo(input: &str) -> Option<ByteCapacity> {
    if input.len() > MAX_MEMINFO_BYTES {
        return None;
    }
    let mut total = None;
    let mut available = None;
    for line in input.lines() {
        let Some((key, value)) = line.split_once(':') else {
            if matches!(line.split_ascii_whitespace().next(), Some("MemTotal" | "MemAvailable")) {
                return None;
            }
            continue;
        };
        match key.trim() {
            "MemTotal" => once(&mut total, kib_bytes(value)?)?,
            "MemAvailable" => once(&mut available, kib_bytes(value)?)?,
            _ => (),
        }
    }
    let total_bytes = total?;
    let available_bytes = available?;
    (total_bytes > 0 && available_bytes <= total_bytes).then_some(ByteCapacity {
        total_bytes, available_bytes,
    })
}

/// The kernel reports avg10 as a percentage with two decimal digits. Parse
/// without floating-point rounding; unsupported/malformed values abstain.
fn percent_hundredths(value: &str) -> Option<BasisPoints> {
    let (whole, fraction) = value.split_once('.')?;
    if whole.len() > 3 || fraction.len() != 2 {
        return None;
    }
    let whole = decimal_u64(whole)?;
    let fraction = decimal_u64(fraction)?;
    let hundredths = whole.checked_mul(100)?.checked_add(fraction)?;
    BasisPoints::new(u16::try_from(hundredths).ok()?)
}

/// One Linux PSI file's reported ten-second rolling averages. Some and full
/// remain individually optional; a missing field is never interpreted as zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PsiAvg10 {
    pub some: Option<BasisPoints>,
    pub full: Option<BasisPoints>,
}

pub fn parse_psi_avg10(input: &str) -> Option<PsiAvg10> {
    if input.len() > MAX_PSI_BYTES {
        return None;
    }
    let mut result = PsiAvg10::default();
    for line in input.lines() {
        let mut fields = line.split_ascii_whitespace();
        let slot = match fields.next() {
            Some("some") => &mut result.some,
            Some("full") => &mut result.full,
            _ => continue,
        };
        let mut avg10 = None;
        for token in fields {
            if let Some(value) = token.strip_prefix("avg10=") {
                once(&mut avg10, percent_hundredths(value)?)?;
            }
        }
        once(slot, avg10?)?;
    }
    if result.some.is_none() && result.full.is_none() {
        return None;
    }
    if let (Some(some), Some(full)) = (result.some, result.full) {
        if full.get() > some.get() {
            return None;
        }
    }
    Some(result)
}

/// Project cumulative /proc/vmstat swap page counters into bytes using the
/// explicitly supplied observed base page size. No default, delta, wrap,
/// activity or safety threshold is inferred.
pub fn parse_swap_traffic(input: &str, page_size_bytes: u64) -> Option<SwapTraffic> {
    if input.len() > MAX_VMSTAT_BYTES || !(1024..=1024 * 1024).contains(&page_size_bytes)
        || !page_size_bytes.is_power_of_two() {
        return None;
    }
    let mut input_pages = None;
    let mut output_pages = None;
    for line in input.lines() {
        let mut fields = line.split_ascii_whitespace();
        let slot = match fields.next() {
            Some("pswpin") => &mut input_pages,
            Some("pswpout") => &mut output_pages,
            _ => continue,
        };
        let pages = decimal_u64(fields.next()?)?;
        if fields.next().is_some() {
            return None;
        }
        once(slot, pages)?;
    }
    Some(SwapTraffic {
        input_bytes: input_pages?.checked_mul(page_size_bytes)?,
        output_bytes: output_pages?.checked_mul(page_size_bytes)?,
    })
}

/// Parse a single hwmon temperature input already known to use millidegrees
/// Celsius. No sensor label, target association, plausible range or policy
/// decision is inferred. Negative reported temperatures are representable.
pub fn parse_millidegrees_celsius(input: &str) -> Option<i32> {
    if input.len() > 64 {
        return None;
    }
    let value = input.trim();
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Borrowed aggregate source observations from a single explicitly associated
/// Linux host scope. Timestamps must be the beginning of each acquisition,
/// not parsing or publication time. This interface performs no acquisition.
#[derive(Default)]
pub struct HostTextSamples<'a> {
    pub meminfo: Option<super::Timed<&'a str>>,
    pub memory_pressure: Option<super::Timed<&'a str>>,
    pub io_pressure: Option<super::Timed<&'a str>>,
    pub vmstat: Option<super::Timed<&'a str>>,
    pub page_size_bytes: Option<super::Timed<u64>>,
}

fn project_text<T>(
    sample: Option<super::Timed<&str>>, now: std::time::Instant,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Option<super::Timed<T>> {
    let sample = sample?;
    if sample.observed_at > now { return None; }
    Some(super::Timed { observed_at: sample.observed_at, value: parse(sample.value)? })
}

/// Pure projection of supplied source text into the existing timed contract.
/// A composite sample uses the oldest contributing timestamp; a future
/// input cannot be concealed by combining it with an older one. Missing or
/// malformed sources remain unavailable. The caller must establish source
/// scope and freshness policy independently. No device, disk or thread
/// association, safety decision, admission, live acquisition or export.
pub fn project_host_text(
    samples: HostTextSamples<'_>, now: std::time::Instant,
) -> super::ResourceSnapshot {
    use super::{PressureObservation, ResourceSnapshot, Timed};
    let host_memory = project_text(samples.meminfo, now, parse_meminfo);
    let memory = project_text(samples.memory_pressure, now, parse_psi_avg10);
    let io = project_text(samples.io_pressure, now, |text| parse_psi_avg10(text)?.full);
    let pressure = match (memory, io) {
        (None, None) => None,
        (memory, io) => {
            let observed_at = match (&memory, &io) {
                (Some(a), Some(b)) => a.observed_at.min(b.observed_at),
                (Some(a), None) => a.observed_at,
                (None, Some(b)) => b.observed_at,
                (None, None) => unreachable!(),
            };
            Some(Timed {
                observed_at,
                value: PressureObservation {
                    memory_some: memory.as_ref().and_then(|v| v.value.some),
                    memory_full: memory.as_ref().and_then(|v| v.value.full),
                    io_full: io.map(|v| v.value),
                },
            })
        }
    };
    let swap_traffic = samples.page_size_bytes
        .filter(|page| page.observed_at <= now)
        .and_then(|page| {
            let mut traffic = project_text(samples.vmstat, now, |text| {
                parse_swap_traffic(text, page.value)
            })?;
            traffic.observed_at = traffic.observed_at.min(page.observed_at);
            Some(traffic)
        });
    ResourceSnapshot { host_memory, pressure, swap_traffic, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timed<T>(value: T, observed_at: std::time::Instant) -> super::super::Timed<T> {
        super::super::Timed { value, observed_at }
    }

    #[test]
    fn host_projection_retains_independent_and_oldest_composite_times() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let later = start + Duration::from_secs(2);
        let snapshot = project_host_text(HostTextSamples {
            meminfo: Some(timed("MemTotal: 10 kB\nMemAvailable: 4 kB", later)),
            memory_pressure: Some(timed("some avg10=1.00\nfull avg10=0.25", start)),
            io_pressure: Some(timed("full avg10=0.50", later)),
            vmstat: Some(timed("pswpin 2\npswpout 3", later)),
            page_size_bytes: Some(timed(4096, start)),
        }, later);
        assert_eq!(snapshot.host_memory.as_ref().unwrap().observed_at, later);
        let pressure = snapshot.pressure.unwrap();
        assert_eq!(pressure.observed_at, start);
        assert_eq!(pressure.value.memory_some.unwrap().get(), 100);
        assert_eq!(pressure.value.io_full.unwrap().get(), 50);
        assert!(pressure.fresh(later, Duration::from_secs(2)).is_none());
        let swap = snapshot.swap_traffic.unwrap();
        assert_eq!(swap.observed_at, start);
        assert_eq!(swap.value.input_bytes, 8192);
        assert!(snapshot.selected_accelerator_memory.is_none());
        assert!(snapshot.disk.is_none());
        assert!(snapshot.eligible_logical_threads.is_none());
        assert!(snapshot.thermal.is_none());
        assert!(snapshot.power.is_none());
    }

    #[test]
    fn future_sources_cannot_be_hidden_by_an_older_composite_timestamp() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let future = now + Duration::from_secs(1);
        let snapshot = project_host_text(HostTextSamples {
            meminfo: Some(timed("MemTotal: 10 kB\nMemAvailable: 4 kB", future)),
            memory_pressure: Some(timed("some avg10=1.00", future)),
            io_pressure: Some(timed("full avg10=0.50", now)),
            vmstat: Some(timed("pswpin 0\npswpout 0", now)),
            page_size_bytes: Some(timed(4096, future)),
        }, now);
        assert!(snapshot.host_memory.is_none());
        assert!(snapshot.swap_traffic.is_none());
        let pressure = snapshot.pressure.unwrap();
        assert_eq!(pressure.observed_at, now);
        assert!(pressure.value.memory_some.is_none());
        assert_eq!(pressure.value.io_full.unwrap().get(), 50);
        let snapshot = project_host_text(HostTextSamples {
            memory_pressure: Some(timed("full avg10=0.25", now)),
            io_pressure: Some(timed("full avg10=0.50", future)),
            vmstat: Some(timed("pswpin 0\npswpout 0", future)),
            page_size_bytes: Some(timed(4096, now)),
            ..Default::default()
        }, now);
        assert!(snapshot.swap_traffic.is_none());
        assert!(snapshot.pressure.unwrap().value.io_full.is_none());
    }

    #[test]
    fn missing_malformed_or_unprojectable_sources_do_not_create_zero_samples() {
        let now = std::time::Instant::now();
        assert_eq!(project_host_text(HostTextSamples::default(), now),
            super::super::ResourceSnapshot::default());
        let snapshot = project_host_text(HostTextSamples {
            meminfo: Some(timed("MemFree: 1 kB", now)),
            memory_pressure: Some(timed("some avg10=NaN", now)),
            io_pressure: Some(timed("some avg10=1.00", now)),
            vmstat: Some(timed("pswpin 0\npswpout 0", now)),
            ..Default::default()
        }, now);
        assert_eq!(snapshot, super::super::ResourceSnapshot::default());
    }

    #[test]
    fn memory_uses_exact_binary_units_and_preserves_zero_available() {
        assert_eq!(parse_meminfo("MemTotal: 1048576 kB\nMemFree: 3 kB\nMemAvailable: 524288 kB\n"),
            Some(ByteCapacity { total_bytes: 1_073_741_824, available_bytes: 536_870_912 }));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\nMemAvailable: 0 kB"),
            Some(ByteCapacity { total_bytes: 1024, available_bytes: 0 }));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\nMemFree: 1 kB"), None);
    }

    #[test]
    fn memory_refuses_duplicate_invalid_overflow_and_contradictory_values() {
        for input in [
            "MemTotal: 0 kB\nMemAvailable: 0 kB",
            "MemTotal: 1 kB\nMemAvailable: 2 kB",
            "MemTotal: 1 MB\nMemAvailable: 0 kB",
            "MemTotal: 1 kB extra\nMemAvailable: 0 kB",
            "MemTotal: 18446744073709551615 kB\nMemAvailable: 0 kB",
            "MemTotal: 1 kB\nMemAvailable: -1 kB",
            "MemTotal: 1 kB\nMemAvailable: 0 kB\nMemTotal: 1 kB",
            "MemTotal 1 kB\nMemTotal: 1 kB\nMemAvailable: 0 kB",
        ] {
            assert_eq!(parse_meminfo(input), None);
        }
    }

    #[test]
    fn psi_uses_exact_avg10_and_missing_fields_are_not_zero() {
        let parsed = parse_psi_avg10("some avg10=5.01 avg60=2.00 avg300=0.01 total=10\nfull avg10=0.50 avg60=0.01 avg300=0.00 total=4").unwrap();
        assert_eq!(parsed.some.unwrap().get(), 501);
        assert_eq!(parsed.full.unwrap().get(), 50);
        let partial = parse_psi_avg10("some avg10=100.00 avg60=1.00 total=0").unwrap();
        assert_eq!(partial.some.unwrap().get(), 10_000);
        assert_eq!(partial.full, None);
        assert_eq!(parse_psi_avg10("full avg10=0.00").unwrap().full.unwrap().get(), 0);
    }

    #[test]
    fn psi_refuses_duplicates_malformed_precision_and_inconsistent_pressure() {
        for input in [
            "", "some avg60=0.00", "some avg10=100.01", "some avg10=1.001",
            "some avg10=NaN", "some avg10=-0.01", "some avg10=1e2",
            "some avg10=1.00 avg10=1.00",
            "some avg10=1.00\nsome avg10=1.00",
            "some avg10=0.50\nfull avg10=0.51",
        ] {
            assert_eq!(parse_psi_avg10(input), None);
        }
    }

    #[test]
    fn swap_counters_use_observed_page_size_without_defaulting_missing_values() {
        let raw = "nr_free_pages 1\npswpin 2\npswpout 3\npgmajfault 8";
        assert_eq!(parse_swap_traffic(raw, 4096), Some(SwapTraffic {
            input_bytes: 8192, output_bytes: 12_288,
        }));
        assert_eq!(parse_swap_traffic(raw, 65_536), Some(SwapTraffic {
            input_bytes: 131_072, output_bytes: 196_608,
        }));
        assert_eq!(parse_swap_traffic("pswpin 0\npswpout 0", 4096), Some(SwapTraffic {
            input_bytes: 0, output_bytes: 0,
        }));
        for size in [0, 3, 3000, 2 * 1024 * 1024] {
            assert_eq!(parse_swap_traffic(raw, size), None);
        }
        for input in ["pswpin 1", "pswpin 1\npswpout -1", "pswpin 1\npswpout 2 extra",
            "pswpin 1\npswpout 2\npswpout 2", "pswpin 18446744073709551615\npswpout 0"] {
            assert_eq!(parse_swap_traffic(input, 4096), None);
        }
    }

    #[test]
    fn temperature_is_signed_reported_millidegrees_not_a_safety_threshold() {
        assert_eq!(parse_millidegrees_celsius("85000\n"), Some(85_000));
        assert_eq!(parse_millidegrees_celsius("-2000"), Some(-2000));
        assert_eq!(parse_millidegrees_celsius("0"), Some(0));
        for input in ["", "+1", "85.0", "85 C", "2147483648", "-2147483649", "-"] {
            assert_eq!(parse_millidegrees_celsius(input), None);
        }
    }

    #[test]
    fn oversized_telemetry_is_rejected_before_projection() {
        assert_eq!(parse_meminfo(&"x".repeat(MAX_MEMINFO_BYTES + 1)), None);
        assert_eq!(parse_swap_traffic(&"x".repeat(MAX_VMSTAT_BYTES + 1), 4096), None);
        assert_eq!(parse_psi_avg10(&"x".repeat(MAX_PSI_BYTES + 1)), None);
        assert_eq!(parse_millidegrees_celsius(&" ".repeat(65)), None);
    }
}
