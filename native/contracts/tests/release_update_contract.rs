//! Independent, offline development-test contract. No production trust root.
#![forbid(unsafe_code)]
pub use autoference_contracts::canonical_json;
#[path = "support/release_test_manifest.rs"]
mod release_test_manifest;
use release_test_manifest::{Refusal, UnverifiedReleaseManifest};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{self, Read};

fn vector() -> Value {
    serde_json::from_str(include_str!("fixtures/release-test-v1.json")).unwrap()
}

fn manifest() -> Value {
    serde_json::from_str(vector()["manifest"].as_str().unwrap()).unwrap()
}

fn parse(value: &Value) -> Option<UnverifiedReleaseManifest> {
    UnverifiedReleaseManifest::parse(canonical_json(value)?.as_bytes())
}

fn artifact() -> Vec<u8> {
    let v = vector();
    let hex = v["artifact_hex"].as_str().unwrap();
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i+2],16).unwrap()).collect()
}

#[test]
fn exact_signing_message_and_artifact_match_independent_fixture() {
    let v = vector();
    let m = UnverifiedReleaseManifest::parse(v["manifest"].as_str().unwrap().as_bytes()).unwrap();
    let actual: String = Sha256::digest(m.signing_message()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(actual, v["signing_message_sha256"].as_str().unwrap());
    assert!(m.artifact_matches(artifact().as_slice()).unwrap());
}

#[test]
fn noncanonical_duplicate_and_oversized_manifests_are_refused() {
    let v = vector();
    let original = v["manifest"].as_str().unwrap();
    assert!(UnverifiedReleaseManifest::parse(format!("{original}\n").as_bytes()).is_none());
    let duplicate = original.replacen("\"sequence\":2", "\"sequence\":2,\"sequence\":2", 1);
    assert_ne!(duplicate, original);
    assert!(UnverifiedReleaseManifest::parse(duplicate.as_bytes()).is_none());
    assert!(UnverifiedReleaseManifest::parse(&vec![b' '; 4097]).is_none());
    assert!(UnverifiedReleaseManifest::parse(b"").is_none());
}

#[test]
fn unknown_fields_wrong_scope_and_invalid_bounds_are_refused() {
    for (key, bad) in [
        ("extra", json!(true)), ("schema", json!("release-v1")),
        ("channel", json!("production")), ("target", json!("aarch64-unknown-linux-gnu")),
        ("package", json!("other")), ("version", json!("01.1.0")),
        ("version", json!("0.1.4294967296")), ("version", json!("0.1")),
        ("source_commit", json!("A".repeat(40))), ("artifact_sha256", json!("g".repeat(64))),
        ("artifact_size_bytes", json!(0)), ("artifact_size_bytes", json!(67108865)),
        ("sequence", json!(0)), ("sequence", json!(2.5)),
        ("issued_at", json!(0)), ("expires_at", json!(1000)),
        ("expires_at", json!(999)), ("expires_at", json!(605801)),
    ] {
        let mut m = manifest();
        m[key] = bad;
        assert!(parse(&m).is_none(), "{key}");
    }
    let mut missing = manifest();
    missing.as_object_mut().unwrap().remove("sequence");
    assert!(parse(&missing).is_none());
}

#[test]
fn unverified_preflight_checks_freshness_and_replay_boundaries() {
    let m = parse(&manifest()).unwrap();
    assert_eq!(m.preflight_unverified(0,0), Err(Refusal::UnknownTime));
    assert_eq!(m.preflight_unverified(999,0), Err(Refusal::NotYetValid));
    assert_eq!(m.preflight_unverified(1000,1), Ok(()));
    assert_eq!(m.preflight_unverified(1999,0), Ok(()));
    assert_eq!(m.preflight_unverified(2000,0), Err(Refusal::Expired));
    assert_eq!(m.preflight_unverified(1500,2), Err(Refusal::Replay));
    assert_eq!(m.preflight_unverified(1500,3), Err(Refusal::Replay));
}

#[test]
fn corrupt_truncated_and_extended_artifact_bytes_are_refused() {
    let m = parse(&manifest()).unwrap();
    let mut a = artifact();
    a[0] ^= 1;
    assert!(!m.artifact_matches(a.as_slice()).unwrap());
    let mut a = artifact();
    a.pop();
    assert!(!m.artifact_matches(a.as_slice()).unwrap());
    let mut a = artifact();
    a.push(0);
    assert!(!m.artifact_matches(a.as_slice()).unwrap());
}

#[test]
fn streaming_check_stops_at_one_extra_byte_and_propagates_read_errors() {
    let m = parse(&manifest()).unwrap();
    let mut input = io::repeat(0);
    // A genuinely endless source still returns after the declared size + 1.
    assert!(!m.artifact_matches(&mut input).unwrap());
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::Other, "fixture read failure"))
        }
    }
    assert!(m.artifact_matches(Broken).is_err());
}
