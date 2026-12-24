//! Portable application boundary with no execution or transmission authority.
#![forbid(unsafe_code)]

/// Windows Job Object observation policy, not execution authority.
pub mod platform_windows;

/// Bounded scientific candidate selection, without execution authority.
pub mod research_selection;

pub mod advisor;
/// On-device anonymous contribution projection, without transmission authority.
pub mod anonymous_contribution;
pub mod collective_cache_clock;
pub mod discovery;
pub mod hardware;
pub mod gguf;
pub mod local_model;
pub mod model_cache;
pub mod requirements;
/// Linux AArch64 runtime target observations, not execution authority.
pub mod platform_linux_arm64;
pub mod participation;
pub mod supervision;
pub mod thread_settings;

pub use autoference_contracts::{canonical_json, collective_fixture, digest, historical_learning};
pub use autoference_contracts::qualification::local_profile_key;
pub use autoference_contracts::qualification::{v6_repetition, v6_workload};

use std::thread::available_parallelism;

/// Generated workload planning; only `workload::executor` runs bounded in-process work.
pub mod workload;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryState {
    NotInspected,
    Partial,
    Complete,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceAdmission {
    Unknown,
    Rejected,
    Admitted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KnowledgeState {
    Unavailable,
    NoEligibleProfile,
    CandidateForLocalValidation,
}

/// Local engine-generated scientific key, not a machine identifier.
/// Do not duplicate engine canonicalization in the UI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalExplorationKey(String);

impl LocalExplorationKey {
    pub fn parse(value: &str) -> Option<Self> {
        let hash = value.strip_prefix("local-exploration-v1:")?;
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Some(Self(value.to_owned()))
        } else {
            None
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Read-only lookup over an explicitly authorized local scope.
/// None means unavailable evidence, not an unexplored cell.
pub trait LocalExplorationLookup {
    type Error;

    fn contains_completed(&self, key: &LocalExplorationKey) -> Result<Option<bool>, Self::Error>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeStatus {
    pub os: &'static str,
    pub architecture: &'static str,
    pub available_parallelism: Option<usize>,
    pub hardware_discovery: DiscoveryState,
    pub local_ai_discovery: DiscoveryState,
    pub admission: ResourceAdmission,
    pub knowledge: KnowledgeState,
    pub development_mode: bool,
    pub research_transmission_enabled: bool,
    pub inference_enabled: bool,
}

/// Whether this build may start a local inference runtime: only a measurement
/// the person starts, with the model and trusted runtime they chose, within
/// their time limit and the memory reserve. Changed only in its own reviewed
/// pull request; the owner authorized starting on 2026-12-23. Sending stays off.
/// Only Linux and Windows have a verified way to start and limit one. On Windows
/// that is without a processor temperature, within the limits the owner set on
/// 2026-12-24: mains power, two minutes a run, as much rest, thirty in all.
pub const INFERENCE_ENABLED: bool = cfg!(any(target_os = "linux", all(windows, target_arch = "x86_64")));

impl NativeStatus {
    pub fn current() -> Self {
        Self {
            os: std::env::consts::OS,
            architecture: std::env::consts::ARCH,
            available_parallelism: available_parallelism().ok().map(|n| n.get()),
            hardware_discovery: DiscoveryState::NotInspected,
            local_ai_discovery: DiscoveryState::NotInspected,
            admission: ResourceAdmission::Unknown,
            knowledge: KnowledgeState::Unavailable,
            development_mode: true,
            research_transmission_enabled: false,
            inference_enabled: INFERENCE_ENABLED,
        }
    }
}

// Read-only runtime planning; no execution authority.
pub mod runtime;

/// Local task lifecycle bookkeeping, never OS scheduling or execution authority.
pub mod task_controller;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_may_measure_locally_but_never_transmits() {
        let status = NativeStatus::current();
        assert!(status.development_mode);
        assert!(!status.research_transmission_enabled);
        let measures = matches!((status.os, status.architecture), ("linux", _) | ("windows", "x86_64"));
        assert_eq!(status.inference_enabled, measures);
        assert_eq!(status.admission, ResourceAdmission::Unknown);
        assert_eq!(status.hardware_discovery, DiscoveryState::NotInspected);
        assert_eq!(status.local_ai_discovery, DiscoveryState::NotInspected);
        assert_eq!(status.knowledge, KnowledgeState::Unavailable);
    }

    #[test]
    fn local_keys_are_versioned_and_strict() {
        let valid = format!("local-exploration-v1:{}", "a".repeat(64));
        assert_eq!(LocalExplorationKey::parse(&valid).unwrap().as_str(), valid);
        for invalid in [
            "local-exploration-v1:short".to_owned(),
            format!("local-exploration-v2:{}", "a".repeat(64)),
            format!("local-exploration-v1:{}", "A".repeat(64)),
            format!("local-exploration-v1:{}", "g".repeat(64)),
            "device-serial".to_owned(),
        ] {
            assert!(LocalExplorationKey::parse(&invalid).is_none());
        }
    }
}

/// Inference-specific scientific measurement adapter, without execution authority.
pub mod inference_measurement;
pub mod inference_repetition;
