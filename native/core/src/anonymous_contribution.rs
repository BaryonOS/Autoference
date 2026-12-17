//! C02 on-device anonymous contribution projection.
//!
//! Exact device values are read only here and leave only as generalized classes.
//! This module has no network, upload, storage or scheduling authority, and no
//! emitted value is derived from device identity. See
//! `docs/architecture/anonymous-contribution-dataflow.md`.

use crate::workload::identity::{metric_id, workload_id};
use crate::workload::{Metric, Workload};
use serde::{Serialize, Serializer};
use serde_json::json;

pub const SCHEMA: &str = "anonymous-contribution-v1";
const MAX_REPETITIONS: usize = 1000;
/// 9999-12-31T23:59:59Z keeps the day label at four year digits.
const MAX_UNIX_SECONDS: u64 = 253_402_300_799;

/// Fallback class for every model string outside a reviewed registry entry.
pub const OTHER: &str = "other";

const GIB: u64 = 1 << 30;

#[derive(Debug, Eq, PartialEq)]
pub enum ProjectionError {
    /// The OS CSPRNG failed; there is deliberately no fallback identifier.
    Entropy,
    InvalidHardware,
    InvalidTuning,
    InvalidMeasurement,
    UnregisteredWorkload,
    InapplicableMetric,
    InvalidTime,
}

/// 128 bits from the OS CSPRNG, generated once per projection. It is never
/// derived from device data, never accepted from a caller and has no `Clone`,
/// `Copy`, `Default` or parsing path, so one value cannot label two experiments.
#[derive(Debug, Eq, PartialEq)]
pub struct ExperimentId([u8; 16]);

impl ExperimentId {
    fn fresh() -> Result<Self, ProjectionError> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| ProjectionError::Entropy)?;
        Ok(Self(bytes))
    }

    #[cfg(test)]
    fn from_test_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }
}

impl Serialize for ExperimentId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&format_args!("{:032x}", u128::from_be_bytes(self.0)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OsFamily {
    Linux,
    Windows,
    Macos,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AcceleratorKind {
    None,
    Integrated,
    Discrete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendFamily {
    Cpu,
    Vulkan,
    Rocm,
    Cuda,
    Metal,
}

// Static labels keep every emitted bucket independent of caller text.
const COUNT_BUCKETS: [&str; 8] = ["1", "2-3", "4-7", "8-15", "16-31", "32-63", "64-127", "≥128"];
const RAM_BUCKETS: [&str; 10] =
    ["<1", "1", "2-3", "4-7", "8-15", "16-31", "32-63", "64-127", "128-255", "≥256"];
const VRAM_TIERS: [(u64, &str); 6] = [(8, "8"), (12, "12"), (16, "16"), (24, "24"), (32, "32"), (48, "48")];

/// Power-of-two bucket `[2^k, 2^(k+1))`, capped at the last label.
fn pow2_label(n: u64, labels: &[&'static str]) -> &'static str {
    let k = 63 - n.leading_zeros() as usize;
    labels[k.min(labels.len() - 1)]
}

/// CPU cores or threads; zero is not a valid observation.
pub fn count_bucket(n: u32) -> Result<&'static str, ProjectionError> {
    if n == 0 { return Err(ProjectionError::InvalidHardware); }
    Ok(pow2_label(u64::from(n), &COUNT_BUCKETS))
}

/// Reported RAM sits slightly below nominal, so bytes round to the nearest GiB first.
pub fn ram_bucket(bytes: u64) -> &'static str {
    let gib = bytes / GIB + u64::from(bytes % GIB >= GIB / 2);
    if gib == 0 { RAM_BUCKETS[0] } else { pow2_label(gib, &RAM_BUCKETS[1..]) }
}

/// Dedicated VRAM, rounded to the nearest GiB and then up to the next tier.
pub fn vram_bucket(bytes: u64) -> &'static str {
    if bytes == 0 { return "0"; }
    let gib = bytes / GIB + u64::from(bytes % GIB >= GIB / 2);
    if gib <= 4 { return "≤4"; }
    VRAM_TIERS.iter().find(|(tier, _)| gib <= *tier).map_or(">48", |(_, label)| label)
}

/// One reviewed registry class. Admission rule: a class names a widely sold
/// hardware tier spanning several retail models, never a single model or a
/// self-built combination. `admission`, `owner` and `evidence` must match the
/// field contract; `evidence` names the kind of public source (for example
/// market-share or shipment data) and is never filled in without that source.
#[derive(Debug)]
pub struct ModelClass {
    pub class: &'static str,
    pub admission: &'static str,
    /// Named reviewer accountable for the class.
    pub owner: &'static str,
    /// Kind of admission evidence; an empty value refuses the class.
    pub evidence: &'static str,
    pub models: &'static [&'static str],
}

impl ModelClass {
    /// Structural part of the admission rule; the tier judgement itself is human review.
    pub fn is_admissible(&self) -> bool {
        let filled = |v: &str| !v.trim().is_empty();
        filled(self.class) && self.class != OTHER && filled(self.admission)
            && filled(self.owner) && filled(self.evidence) && self.models.len() >= 2
    }
}

/// Public, reviewed, const model-class table. Lookup is exact (trimmed,
/// ASCII case-insensitive); every miss and every refused (inadmissible) class
/// maps to [`OTHER`]. No digest of a model name is ever formed.
#[derive(Debug)]
pub struct ModelClassRegistry(&'static [ModelClass]);

impl ModelClassRegistry {
    pub fn classify(&self, model: &str) -> &'static str {
        let model = model.trim();
        self.0.iter()
            .filter(|entry| entry.is_admissible())
            .find(|entry| entry.models.iter().any(|known| known.eq_ignore_ascii_case(model)))
            .map_or(OTHER, |entry| entry.class)
    }

    pub fn entries(&self) -> &'static [ModelClass] {
        self.0
    }
}

/// Empty until a class passes review under the admission rule.
pub const CPU_MODEL_CLASSES: ModelClassRegistry = ModelClassRegistry(&[]);
/// Empty until a class passes review under the admission rule.
pub const GPU_MODEL_CLASSES: ModelClassRegistry = ModelClassRegistry(&[]);

/// Everything the projector reads on the device. Each field is listed with its
/// necessity in `native/core/anonymous-contribution-fields.json`; the model
/// strings are used only for registry lookup and never leave this module.
#[derive(Clone, Debug)]
pub struct ExperimentInput {
    pub os_family: OsFamily,
    pub physical_cores: u32,
    pub logical_threads: u32,
    pub ram_bytes: u64,
    pub accelerator_kind: AcceleratorKind,
    pub backend_family: BackendFamily,
    pub vram_bytes: u64,
    pub cpu_model: String,
    pub gpu_model: Option<String>,
    pub workload: Workload,
    pub worker_threads: u32,
    pub memory_budget_bytes: Option<u64>,
    pub measurements: Vec<MeasurementInput>,
    pub completed_at_unix_seconds: u64,
}

#[derive(Clone, Debug)]
pub struct MeasurementInput {
    pub metric: Metric,
    pub samples: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// One projected record per experiment: a single transition with no parent,
/// previous or chain reference. Every field except `experiment_id` and `day`
/// is a static label or a coarsened number.
#[derive(Debug, Serialize)]
pub struct ContributionRecord {
    schema: &'static str,
    experiment_id: ExperimentId,
    day: String,
    workload: WorkloadReference,
    hardware: HardwareClass,
    configuration: ConfigurationBands,
    measurements: Vec<ProjectedMeasurement>,
    confidence: Confidence,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
struct WorkloadReference {
    id: &'static str,
    generator_version: u16,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
struct HardwareClass {
    os_family: OsFamily,
    cpu_cores: &'static str,
    cpu_threads: &'static str,
    ram_gib: &'static str,
    vram_gib: &'static str,
    accelerator_kind: AcceleratorKind,
    backend_family: BackendFamily,
    cpu_class: &'static str,
    gpu_class: &'static str,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
struct ConfigurationBands {
    threads_ratio: &'static str,
    memory_budget_ratio: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct ProjectedMeasurement {
    metric: &'static str,
    unit: &'static str,
    median: f64,
    spread: &'static str,
    repetitions: &'static str,
}

impl ContributionRecord {
    /// Comparison context, computed only from the bucketed hardware class.
    pub fn context_key(&self) -> Option<String> {
        autoference_contracts::digest(&json!({"schema": SCHEMA, "kind": "context",
            "context": serde_json::to_value(&self.hardware).ok()?}))
    }

    /// Result cell, computed only from bucketed context, workload reference and
    /// configuration bands; never from raw input, measurements, day or identifier.
    pub fn cell_key(&self) -> Option<String> {
        autoference_contracts::digest(&json!({"schema": SCHEMA, "kind": "cell",
            "context": serde_json::to_value(&self.hardware).ok()?,
            "workload": serde_json::to_value(&self.workload).ok()?,
            "configuration": serde_json::to_value(&self.configuration).ok()?}))
    }
}

const QUARTERS: [&str; 4] = ["≤25%", "≤50%", "≤75%", "≤100%"];
const SPREAD_BANDS: [(f64, &str); 3] = [(0.01, "<1%"), (0.05, "1-5%"), (0.20, "5-20%")];

/// Share of the device's own capacity in quarters, so no absolute count leaves.
fn quarter_band(part: u64, whole: u64) -> Option<&'static str> {
    if part == 0 || part > whole { return None; }
    Some(QUARTERS[((u128::from(part) * 4).div_ceil(u128::from(whole)) - 1) as usize])
}

/// Two significant figures, coarser than run-to-run noise. Decimal rounding via
/// `LowerExp` avoids binary tails such as 0.012000000000000002.
pub fn two_significant(value: f64) -> Option<f64> {
    // Rounding up near f64::MAX overflows to infinity, which is refused.
    format!("{value:.1e}").parse().ok().filter(|v: &f64| v.is_finite())
}

const REPETITION_BANDS: [(usize, &str); 3] = [(1, "1"), (4, "2-4"), (9, "5-9")];

/// Repetition count in bands, so an exact count cannot link records.
fn repetition_band(n: usize) -> &'static str {
    REPETITION_BANDS.iter().find(|(max, _)| n <= *max).map_or("10+", |(_, label)| label)
}

fn project_measurement(input: &MeasurementInput) -> Result<(ProjectedMeasurement, Confidence), ProjectionError> {
    let n = input.samples.len();
    if n == 0 || n > MAX_REPETITIONS || input.samples.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(ProjectionError::InvalidMeasurement);
    }
    let mut sorted = input.samples.clone();
    sorted.sort_by(f64::total_cmp);
    let median = if n % 2 == 1 { sorted[n / 2] } else { sorted[n / 2 - 1] / 2.0 + sorted[n / 2] / 2.0 };
    let range = sorted[n - 1] - sorted[0];
    let relative = if median > 0.0 { range / median } else if range == 0.0 { 0.0 } else { f64::INFINITY };
    let spread = SPREAD_BANDS.iter().find(|(limit, _)| relative < *limit).map_or(">20%", |(_, label)| label);
    let confidence = match (n, relative) {
        (5.., r) if r < 0.05 => Confidence::High,
        (3.., r) if r < 0.20 => Confidence::Medium,
        _ => Confidence::Low,
    };
    let (metric, unit) = metric_id(input.metric).ok_or(ProjectionError::InapplicableMetric)?;
    let median = two_significant(median).ok_or(ProjectionError::InvalidMeasurement)?;
    Ok((ProjectedMeasurement { metric, unit, median, spread, repetitions: repetition_band(n) }, confidence))
}

/// UTC calendar day (proleptic Gregorian, civil-from-days); time of day is dropped.
fn utc_day(unix_seconds: u64) -> Result<String, ProjectionError> {
    if unix_seconds > MAX_UNIX_SECONDS { return Err(ProjectionError::InvalidTime); }
    let z = (unix_seconds / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}

/// Projects one finished experiment into one anonymous record with a fresh
/// identifier. Invalid or inapplicable input is refused rather than clamped.
pub fn project(input: &ExperimentInput) -> Result<ContributionRecord, ProjectionError> {
    let definition = input.workload.definition();
    let workload = WorkloadReference {
        id: workload_id(input.workload).ok_or(ProjectionError::UnregisteredWorkload)?,
        generator_version: definition.generator_version,
    };
    if input.logical_threads < input.physical_cores { return Err(ProjectionError::InvalidHardware); }
    let hardware = HardwareClass {
        os_family: input.os_family,
        cpu_cores: count_bucket(input.physical_cores)?,
        cpu_threads: count_bucket(input.logical_threads)?,
        ram_gib: ram_bucket(input.ram_bytes),
        vram_gib: vram_bucket(input.vram_bytes),
        accelerator_kind: input.accelerator_kind,
        backend_family: input.backend_family,
        cpu_class: CPU_MODEL_CLASSES.classify(&input.cpu_model),
        gpu_class: input.gpu_model.as_deref().map_or("none", |m| GPU_MODEL_CLASSES.classify(m)),
    };
    let configuration = ConfigurationBands {
        threads_ratio: quarter_band(input.worker_threads.into(), input.logical_threads.into())
            .ok_or(ProjectionError::InvalidTuning)?,
        memory_budget_ratio: match input.memory_budget_bytes {
            None => None,
            Some(b) => Some(quarter_band(b, input.ram_bytes).ok_or(ProjectionError::InvalidTuning)?),
        },
    };
    if input.measurements.is_empty() { return Err(ProjectionError::InvalidMeasurement); }
    let mut measurements = Vec::with_capacity(input.measurements.len());
    let mut confidence = Confidence::High;
    for (i, m) in input.measurements.iter().enumerate() {
        if !definition.metrics.contains(&m.metric) { return Err(ProjectionError::InapplicableMetric); }
        if input.measurements[..i].iter().any(|earlier| earlier.metric == m.metric) {
            return Err(ProjectionError::InvalidMeasurement);
        }
        let (projected, c) = project_measurement(m)?;
        measurements.push(projected);
        confidence = confidence.min(c);
    }
    Ok(ContributionRecord {
        schema: SCHEMA,
        experiment_id: ExperimentId::fresh()?,
        day: utc_day(input.completed_at_unix_seconds)?,
        workload, hardware, configuration, measurements, confidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experiment_id_is_128_bit_hex_and_fresh() {
        let a = serde_json::to_value(ExperimentId::fresh().unwrap()).unwrap();
        let b = serde_json::to_value(ExperimentId::fresh().unwrap()).unwrap();
        assert_eq!(a.as_str().unwrap().len(), 32);
        assert_ne!(a, b);
        let fixed = serde_json::to_value(ExperimentId::from_test_bytes([0xab; 16])).unwrap();
        assert_eq!(fixed, "ab".repeat(16));
    }

    #[test]
    fn bucket_edges() {
        assert_eq!(count_bucket(0), Err(ProjectionError::InvalidHardware));
        for (n, label) in [(1, "1"), (2, "2-3"), (3, "2-3"), (4, "4-7"), (7, "4-7"), (8, "8-15"),
            (15, "8-15"), (16, "16-31"), (127, "64-127"), (128, "≥128"), (u32::MAX, "≥128")] {
            assert_eq!(count_bucket(n), Ok(label), "{n}");
        }
        let mib = GIB / 1024;
        for (bytes, label) in [(0, "<1"), (GIB / 2 - 1, "<1"), (GIB / 2, "1"), (15 * GIB + 600 * mib, "16-31"),
            (16 * GIB, "16-31"), (15 * GIB, "8-15"), (31 * GIB, "16-31"), (32 * GIB, "32-63"),
            (255 * GIB, "128-255"), (256 * GIB, "≥256"), (u64::MAX, "≥256")] {
            assert_eq!(ram_bucket(bytes), label, "{bytes}");
        }
        for (gib, label) in [(4, "≤4"), (5, "8"), (6, "8"), (8, "8"), (9, "12"), (10, "12"),
            (11, "12"), (12, "12"), (13, "16"), (20, "24"), (24, "24"), (25, "32"), (47, "48"),
            (48, "48"), (49, ">48")] {
            assert_eq!(vram_bucket(gib * GIB), label, "{gib}");
        }
        assert_eq!(vram_bucket(0), "0");
        assert_eq!(vram_bucket(1), "≤4");
        assert_eq!(vram_bucket(8 * GIB - 200 * mib), "8");
        assert_eq!(vram_bucket(u64::MAX), ">48");
    }

    const TEST_REGISTRY: ModelClassRegistry = ModelClassRegistry(&[ModelClass {
        class: "test-tier", admission: "test-only tier", owner: "test reviewer",
        evidence: "test-only source kind", models: &["Test Model A", "Test Model B"],
    }, ModelClass {
        class: "unevidenced-tier", admission: "test-only tier", owner: "test reviewer",
        evidence: " ", models: &["Test Model C", "Test Model D"],
    }, ModelClass {
        class: "single-model", admission: "test-only", owner: "test reviewer",
        evidence: "test-only source kind", models: &["Test Model E"],
    }]);

    #[test]
    fn unknown_model_maps_to_other() {
        assert_eq!(CPU_MODEL_CLASSES.classify("Any CPU 9000X"), OTHER);
        assert_eq!(GPU_MODEL_CLASSES.classify("Any GPU 9000"), OTHER);
        assert_eq!(TEST_REGISTRY.classify("Unlisted Model"), OTHER);
        assert_eq!(TEST_REGISTRY.classify("Test Model"), OTHER);
        assert_eq!(TEST_REGISTRY.classify(""), OTHER);
        assert_eq!(TEST_REGISTRY.classify(" test model b "), "test-tier");
    }

    #[test]
    fn class_without_evidence_or_with_one_model_is_refused() {
        assert_eq!(TEST_REGISTRY.classify("Test Model C"), OTHER);
        assert_eq!(TEST_REGISTRY.classify("Test Model E"), OTHER);
        assert!(CPU_MODEL_CLASSES.entries().iter().chain(GPU_MODEL_CLASSES.entries())
            .all(ModelClass::is_admissible));
    }

    const CPU_SENTINEL: &str = "Sentinel CPU Model 7Q9X-UNIQUE";
    const GPU_SENTINEL: &str = "Sentinel GPU Board ZZ-UNIQUE";

    fn sample() -> ExperimentInput {
        ExperimentInput {
            os_family: OsFamily::Linux, physical_cores: 8, logical_threads: 16,
            ram_bytes: 31 * GIB + GIB / 4, accelerator_kind: AcceleratorKind::Discrete,
            backend_family: BackendFamily::Vulkan, vram_bytes: 11 * GIB,
            cpu_model: CPU_SENTINEL.into(), gpu_model: Some(GPU_SENTINEL.into()),
            workload: Workload::CpuInteger, worker_threads: 6, memory_budget_bytes: Some(4 * GIB),
            measurements: vec![
                MeasurementInput { metric: Metric::CorrectWorkPerSecond,
                    samples: vec![12_345.0, 12_100.0, 12_400.0, 12_250.0, 12_300.0] },
                MeasurementInput { metric: Metric::ElapsedNs, samples: vec![1.0e9, 1.1e9, 0.95e9] },
            ],
            completed_at_unix_seconds: 1_734_393_599,
        }
    }

    fn without_id(record: &ContributionRecord) -> serde_json::Value {
        let mut value = serde_json::to_value(record).unwrap();
        value.as_object_mut().unwrap().remove("experiment_id");
        value
    }

    fn strings(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
            serde_json::Value::Object(map) => map.iter().for_each(|(k, v)| { out.push(k.clone()); strings(v, out) }),
            _ => {}
        }
    }

    #[test]
    fn same_input_projects_to_unlinked_records() {
        let input = sample();
        let (a, b) = (project(&input).unwrap(), project(&input).unwrap());
        assert_ne!(a.experiment_id, b.experiment_id);
        assert_ne!(serde_json::to_value(&a).unwrap()["experiment_id"],
            serde_json::to_value(&b).unwrap()["experiment_id"]);
        assert_eq!(without_id(&a), without_id(&b));
    }

    #[test]
    fn emitted_strings_contain_no_input_free_text() {
        let value = serde_json::to_value(project(&sample()).unwrap()).unwrap();
        let mut emitted = Vec::new();
        strings(&value, &mut emitted);
        for text in [CPU_SENTINEL, GPU_SENTINEL, "7Q9X", "UNIQUE", "Sentinel"] {
            assert!(emitted.iter().all(|s| !s.contains(text)), "{text} leaked");
        }
        assert_eq!(value["hardware"]["cpu_class"], OTHER);
        assert_eq!(value["hardware"]["gpu_class"], OTHER);
    }

    #[test]
    fn projection_is_coarse_and_complete() {
        let value = serde_json::to_value(project(&sample()).unwrap()).unwrap();
        assert_eq!(value["schema"], SCHEMA);
        assert_eq!(value["day"], "2024-12-16");
        assert_eq!(value["workload"], json!({"id": "cpu-integer", "generator_version": 1}));
        assert_eq!(value["hardware"], json!({"os_family": "linux", "cpu_cores": "8-15",
            "cpu_threads": "16-31", "ram_gib": "16-31", "vram_gib": "12",
            "accelerator_kind": "discrete", "backend_family": "vulkan",
            "cpu_class": "other", "gpu_class": "other"}));
        assert_eq!(value["configuration"], json!({"threads_ratio": "≤50%", "memory_budget_ratio": "≤25%"}));
        assert_eq!(value["measurements"][0], json!({"metric": "correct-work-rate",
            "unit": "work_units_per_second", "median": 12_000.0, "spread": "1-5%", "repetitions": "5-9"}));
        assert_eq!(value["measurements"][1]["median"], 1.0e9);
        assert_eq!(value["measurements"][1]["spread"], "5-20%");
        assert_eq!(value["confidence"], "medium");
    }

    #[test]
    fn median_rounding() {
        for (raw, rounded) in [(12_345.0, 12_000.0), (0.012_345, 0.012), (99.6, 100.0), (1.0, 1.0),
            (0.0, 0.0), (987_654_321.0, 990_000_000.0), (1.04, 1.0), (1.06, 1.1)] {
            assert_eq!(two_significant(raw), Some(rounded), "{raw}");
        }
        assert_eq!(serde_json::to_string(&two_significant(0.012_345).unwrap()).unwrap(), "0.012");
        assert_eq!(two_significant(f64::MAX), None);
        assert_eq!([1, 2, 4, 5, 9, 10, 64].map(repetition_band), ["1", "2-4", "2-4", "5-9", "5-9", "10+", "10+"]);
        let median = |samples: Vec<f64>| project_measurement(&MeasurementInput {
            metric: Metric::ElapsedNs, samples }).map(|(m, _)| m.median);
        assert_eq!(median(vec![3.0, 1.0, 2.0]), Ok(2.0));
        assert_eq!(median(vec![4.0, 1.0, 3.0, 2.0]), Ok(2.5));
        assert_eq!(median(vec![0.0, 0.0]), Ok(0.0));
        for bad in [vec![], vec![f64::NAN], vec![f64::INFINITY], vec![-1.0], vec![1.0; MAX_REPETITIONS + 1]] {
            assert_eq!(median(bad), Err(ProjectionError::InvalidMeasurement));
        }
    }

    #[test]
    fn day_is_utc_date_only() {
        for (seconds, day) in [(0, "1970-01-01"), (86_399, "1970-01-01"), (86_400, "1970-01-02"),
            (951_782_400, "2000-02-29"), (951_868_799, "2000-02-29"), (951_868_800, "2000-03-01"),
            (1_734_393_599, "2024-12-16"), (1_734_393_600, "2024-12-17"),
            (MAX_UNIX_SECONDS, "9999-12-31")] {
            assert_eq!(utc_day(seconds).as_deref(), Ok(day), "{seconds}");
        }
        assert_eq!(utc_day(MAX_UNIX_SECONDS + 1), Err(ProjectionError::InvalidTime));
    }

    #[test]
    fn invalid_or_inapplicable_input_is_refused() {
        let refused = |edit: fn(&mut ExperimentInput)| { let mut i = sample(); edit(&mut i); project(&i).unwrap_err() };
        assert_eq!(refused(|i| i.measurements[0].metric = Metric::RoundTripNs), ProjectionError::InapplicableMetric);
        assert_eq!(refused(|i| i.measurements[1].metric = Metric::CorrectWorkPerSecond), ProjectionError::InvalidMeasurement);
        assert_eq!(refused(|i| i.measurements.clear()), ProjectionError::InvalidMeasurement);
        assert_eq!(refused(|i| i.worker_threads = 17), ProjectionError::InvalidTuning);
        assert_eq!(refused(|i| i.worker_threads = 0), ProjectionError::InvalidTuning);
        assert_eq!(refused(|i| i.memory_budget_bytes = Some(64 * GIB)), ProjectionError::InvalidTuning);
        assert_eq!(refused(|i| i.physical_cores = 0), ProjectionError::InvalidHardware);
        assert_eq!(refused(|i| i.logical_threads = 4), ProjectionError::InvalidHardware);
    }

    #[test]
    fn keys_depend_only_on_buckets() {
        let base = project(&sample()).unwrap();
        let (context, cell) = (base.context_key().unwrap(), base.cell_key().unwrap());
        let same_bucket: [fn(&mut ExperimentInput); 10] = [
            |i| i.physical_cores = 15,
            |i| i.logical_threads = 20,
            |i| i.ram_bytes = 17 * GIB,
            |i| i.vram_bytes = 10 * GIB,
            |i| i.cpu_model = "Another Unlisted CPU".into(),
            |i| i.gpu_model = Some("Another Unlisted GPU".into()),
            |i| i.worker_threads = 7,
            |i| i.memory_budget_bytes = Some(5 * GIB),
            |i| i.completed_at_unix_seconds = 0,
            |i| i.measurements[0].samples = vec![1.0, 9.0],
        ];
        for edit in same_bucket {
            let mut input = sample();
            edit(&mut input);
            let record = project(&input).unwrap();
            assert_eq!(record.context_key().unwrap(), context);
            assert_eq!(record.cell_key().unwrap(), cell);
        }
        let mut other_bucket = sample();
        other_bucket.ram_bytes = 64 * GIB;
        let record = project(&other_bucket).unwrap();
        assert_ne!(record.context_key().unwrap(), context);
        assert_ne!(record.cell_key().unwrap(), cell);
        let mut other_config = sample();
        other_config.worker_threads = 16;
        let record = project(&other_config).unwrap();
        assert_eq!(record.context_key().unwrap(), context);
        assert_ne!(record.cell_key().unwrap(), cell);
    }

    const CONTRACT: &str = include_str!("../anonymous-contribution-fields.json");

    fn contract() -> serde_json::Value {
        serde_json::from_str(CONTRACT).unwrap()
    }

    fn contract_fields(list: &str) -> Vec<String> {
        let mut fields: Vec<String> = contract()[list].as_array().unwrap().iter().map(|entry| {
            assert!(!entry["reason"].as_str().unwrap().trim().is_empty(), "{entry}");
            entry["field"].as_str().unwrap().to_owned()
        }).collect();
        fields.sort();
        fields
    }

    fn paths(value: &serde_json::Value, prefix: &str, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => for (key, v) in map {
                paths(v, &if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") }, out);
            },
            serde_json::Value::Array(items) => {
                let mut nested = Vec::new();
                items.iter().for_each(|v| paths(v, &format!("{prefix}[]"), &mut nested));
                nested.sort();
                nested.dedup();
                out.extend(nested);
            }
            _ => out.push(prefix.to_owned()),
        }
    }

    #[test]
    fn emitted_keys_equal_contract() {
        let mut emitted = Vec::new();
        paths(&serde_json::to_value(project(&sample()).unwrap()).unwrap(), "", &mut emitted);
        emitted.sort();
        assert_eq!(emitted, contract_fields("emitted"));
    }

    /// Exhaustive destructuring without `..`: adding an input field fails to
    /// compile until it is named here, and the names are compared with the contract.
    macro_rules! field_names {
        ($value:expr, $ty:ident { $($field:ident),* $(,)? }) => {{
            let $ty { $($field: _),* } = $value;
            vec![$(stringify!($field)),*]
        }};
    }

    #[test]
    fn input_fields_equal_contract_read_list() {
        let top = field_names!(sample(), ExperimentInput { os_family, physical_cores, logical_threads,
            ram_bytes, accelerator_kind, backend_family, vram_bytes, cpu_model, gpu_model, workload,
            worker_threads, memory_budget_bytes, measurements, completed_at_unix_seconds });
        let nested = field_names!(sample().measurements.remove(0), MeasurementInput { metric, samples });
        let mut read: Vec<String> = top.into_iter().filter(|f| *f != "measurements").map(str::to_owned)
            .chain(nested.into_iter().map(|f| format!("measurements[].{f}"))).collect();
        read.sort();
        assert_eq!(read, contract_fields("read"));
    }

    #[test]
    fn registry_classes_equal_contract_with_admission() {
        let contract = contract();
        assert!(!contract["model_class_admission_rule"].as_str().unwrap().trim().is_empty());
        for (kind, registry) in [("cpu", &CPU_MODEL_CLASSES), ("gpu", &GPU_MODEL_CLASSES)] {
            let listed: Vec<serde_json::Value> = registry.entries().iter().map(|e| {
                assert!(e.is_admissible(), "{}", e.class);
                json!({"class": e.class, "owner": e.owner, "admission": e.admission, "evidence": e.evidence})
            }).collect();
            assert_eq!(contract["model_classes"][kind], json!(listed), "{kind}");
        }
    }

    #[test]
    fn client_held_server_tokens_are_documented_and_never_emitted() {
        let tokens = contract()["client_held_server_tokens"].as_array().unwrap().clone();
        let names: Vec<&str> = tokens.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["attempt", "lease"]);
        let emitted = contract_fields("emitted");
        for token in &tokens {
            for key in ["source", "what", "why", "lifetime"] {
                assert!(!token[key].as_str().unwrap().trim().is_empty(), "{token}");
            }
            assert_eq!(token["never_in_contribution"], true);
            let name = token["name"].as_str().unwrap();
            assert!(emitted.iter().all(|f| !f.split(['.', '[']).any(|part| part == name)));
        }
    }
}
