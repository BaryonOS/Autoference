//! Test-only interoperability with the existing isolated Workerd harness.
//! A valid v1 fixture signature has no authenticated publication expiry and
//! confers neither freshness nor local execution or production authority.
#![cfg(target_os = "linux")]
use autoference_contracts::collective_fixture::{
    check_fresh_fixture_recommendation, check_manifest_signature, FixtureFreshnessCheck,
    FixtureRecommendation, ManifestSignatureCheck, UnverifiedFixtureBundle,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use openssl::pkey::PKey;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

const MAX_BUNDLE: usize = 4 * 262_144 + 1024;

fn read_fixture(path: &OsStr, suffix: &str, max: usize) -> Vec<u8> {
    let mut name = path.to_os_string();
    name.push(suffix);
    let mut bytes = Vec::new();
    File::open(PathBuf::from(name)).expect("fixture export")
        .take((max + 1) as u64).read_to_end(&mut bytes).expect("fixture read");
    assert!(bytes.len() <= max, "fixture export exceeds its bound");
    bytes
}

fn hash(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(result, "{byte:02x}").unwrap();
    }
    result
}

#[test]
fn collective_fixture_workerd_authenticates_actual_bundle_and_binds_original_request() {
    // When staging CI sets this variable, require every export.
    let Some(path) = std::env::var_os("AUTOFERENCE_FIXTURE_WIRE") else { return; };
    let rec_bytes = read_fixture(&path, "", 4096);
    let bundle_bytes = read_fixture(&path, ".bundle.json", MAX_BUNDLE);
    let pin_bytes = read_fixture(&path, ".spki", 59);
    let request_bytes = read_fixture(&path, ".request.json", 4096);

    let rec = FixtureRecommendation::parse(&rec_bytes).expect("actual recommendation");
    let bundle = UnverifiedFixtureBundle::parse(&bundle_bytes).expect("actual signed snapshot");
    let pin = std::str::from_utf8(&pin_bytes).expect("fixture public pin");
    let local: [f64; 6] = serde_json::from_slice(&request_bytes).expect("original local request");
    assert_eq!(check_manifest_signature(&bundle, pin), ManifestSignatureCheck::Authenticated);
    assert!(bundle.matches_recommendation_for(&local, &rec));
    // The actual v1 publisher does not sign a validity interval. Even an
    // authentic, locally consistent response must abstain for freshness.
    assert_eq!(check_fresh_fixture_recommendation(&bundle, pin, &local, &rec, Some(1000)),
        FixtureFreshnessCheck::MissingSignedValidity);

    let unrelated = PKey::generate_ed25519().expect("unrelated fixture key");
    let wrong = URL_SAFE_NO_PAD.encode(unrelated.public_key_to_der().unwrap());
    assert_eq!(check_manifest_signature(&bundle, &wrong), ManifestSignatureCheck::Refused);

    let mut wrong_request = local;
    wrong_request[0] += 1.0;
    assert!(!bundle.matches_recommendation_for(&wrong_request, &rec));
    let mut altered_rec = rec.clone();
    altered_rec.prediction += 1.0;
    assert!(!bundle.matches_recommendation_for(&local, &altered_rec));

    let mut foreign: Value = serde_json::from_slice(&rec_bytes).unwrap();
    foreign["command"] = json!("disallowed");
    assert!(FixtureRecommendation::parse(&serde_json::to_vec(&foreign).unwrap()).is_none());

    // Modify a signed field without changing the exact number encodings.
    // Recompute the public content digest: integrity alone must not authenticate.
    let mut changed: Value = serde_json::from_slice(&bundle_bytes).unwrap();
    let envelope = changed["envelope"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(envelope).unwrap();
    let old = parsed["manifest"]["dataset"].as_str().unwrap();
    let different = if old == "0".repeat(64) { "1".repeat(64) } else { "0".repeat(64) };
    let field = format!("\"dataset\":\"{old}\"");
    assert!(envelope.contains(&field));
    let envelope = envelope.replacen(&field, &format!("\"dataset\":\"{different}\""), 1);
    changed["manifest_id"] = json!(hash(envelope.as_bytes()));
    changed["envelope"] = json!(envelope);
    let tampered = UnverifiedFixtureBundle::parse(&serde_json::to_vec(&changed).unwrap())
        .expect("tamper remains structurally valid");
    assert_eq!(check_manifest_signature(&tampered, pin), ManifestSignatureCheck::Refused);

    // Reject a new executable field inside the manifest, even with a
    // recomputed outer digest. Legacy v1 remains a structural fixture only.
    let envelope = changed["envelope"].as_str().unwrap()
        .replacen(r#""manifest":{"#, r#""manifest":{"command":"disallowed","#, 1);
    changed["manifest_id"] = json!(hash(envelope.as_bytes()));
    changed["envelope"] = json!(envelope);
    assert!(UnverifiedFixtureBundle::parse(&serde_json::to_vec(&changed).unwrap()).is_none());
}
