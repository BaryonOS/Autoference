//! C02 on-device anonymous contribution projection.
//!
//! Exact device values are read only here and leave only as generalized classes.
//! This module has no network, upload, storage or scheduling authority, and no
//! emitted value is derived from device identity. See
//! `docs/architecture/anonymous-contribution-dataflow.md`.

use serde::{Serialize, Serializer};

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
}
