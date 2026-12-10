//! Test-only interoperability with the existing isolated Workerd harness.
//! A valid v1 fixture signature has no authenticated publication expiry and
//! confers neither freshness nor local execution or production authority.
#![cfg(target_os = "linux")]
use autoference_contracts::collective_fixture::{
    check_fixture_wire, check_local_fixture_files, check_manifest_signature, lookup_cached_fixture,
    FixtureCacheMiss, FixtureFreshnessCheck, FixtureRecommendation, LocalFixtureInputError,
    ManifestSignatureCheck, UnverifiedFixtureBundle,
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

fn open_fixture(path: &OsStr, suffix: &str) -> File {
    let mut name = path.to_os_string();
    name.push(suffix);
    File::open(PathBuf::from(name)).expect("fixture export")
}

fn read_fixture(path: &OsStr, suffix: &str, max: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    open_fixture(path, suffix).take((max + 1) as u64)
        .read_to_end(&mut bytes).expect("fixture read");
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
    assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, pin, &local, Some(1000)),
        FixtureFreshnessCheck::MissingSignedValidity);
    assert_eq!(check_local_fixture_files(&mut open_fixture(&path, ""),
        &mut open_fixture(&path, ".bundle.json"), pin, &local, Some(1000)),
        Ok(FixtureFreshnessCheck::MissingSignedValidity));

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


#[test]
fn collective_fixture_workerd_timed_wire_refuses_stale_and_untrusted_responses() {
    // When staging CI supplies the base fixture prefix, require every timed
    // export as well. A missing C-owned timed export is a test failure, not
    // a silent skip or a substitute synthetic vector.
    let Some(mut prefix) = std::env::var_os("AUTOFERENCE_FIXTURE_WIRE") else { return; };
    prefix.push(".timed");
    let rec_bytes = read_fixture(&prefix, "", 4096);
    let bundle_bytes = read_fixture(&prefix, ".bundle.json", MAX_BUNDLE);
    let pin_bytes = read_fixture(&prefix, ".spki", 59);
    let request_bytes = read_fixture(&prefix, ".request.json", 4096);
    let clock_bytes = read_fixture(&prefix, ".clock.json", 256);
    let pin = std::str::from_utf8(&pin_bytes).expect("independent fixture public pin");
    let local: [f64; 6] = serde_json::from_slice(&request_bytes).expect("original local request");
    // This clock vector is produced separately by the local issuer harness
    // before publication. Never derive expected boundary times from the bundle.
    let clock: Value = serde_json::from_slice(&clock_bytes).expect("independent fixture clock");
    assert_eq!(clock.as_object().expect("clock object").len(), 2);
    let issued = clock["issued_at"].as_u64().expect("independent issue second");
    let expiry = clock["expires_at"].as_u64().expect("independent expiry second");
    assert!(issued > 0 && expiry > issued && expiry - issued <= 3600);
    assert!(expiry <= 9_007_199_254_740_991);

    use FixtureFreshnessCheck::*;
    let check = |now| check_fixture_wire(&rec_bytes, &bundle_bytes, pin, &local, now);
    assert_eq!(check(None), InvalidLocalTime);
    assert_eq!(check(Some(issued - 1)), NotYetValid);
    assert_eq!(check(Some(issued)), AuthenticatedConsistentWithinWindow);
    assert_eq!(check(Some(expiry - 1)), AuthenticatedConsistentWithinWindow);
    assert_eq!(check(Some(expiry)), Expired);
    assert_eq!(check(Some(9_007_199_254_740_992)), InvalidLocalTime);

    // Exercise the same bounded local-file entry point using actual exports.
    let check_files = |key: &str, request: &[f64; 6], now| {
        check_local_fixture_files(&mut open_fixture(&prefix, ""),
            &mut open_fixture(&prefix, ".bundle.json"), key, request, now)
    };
    assert_eq!(check_files(pin, &local, None), Ok(InvalidLocalTime));
    assert_eq!(check_files(pin, &local, Some(issued - 1)), Ok(NotYetValid));
    assert_eq!(check_files(pin, &local, Some(issued)), Ok(AuthenticatedConsistentWithinWindow));
    assert_eq!(check_files(pin, &local, Some(expiry)), Ok(Expired));
    let mut rec_file = open_fixture(&prefix, "");
    let mut bundle_file = open_fixture(&prefix, ".bundle.json");
    assert_eq!(check_local_fixture_files(&mut rec_file, &mut bundle_file, pin, &local, Some(issued)),
        Ok(AuthenticatedConsistentWithinWindow));
    assert_eq!(check_local_fixture_files(&mut rec_file, &mut bundle_file, pin, &local, Some(issued)),
        Err(LocalFixtureInputError::RecommendationFile));
    assert_eq!(check_local_fixture_files(&mut open_fixture(&prefix, ""), &mut bundle_file,
        pin, &local, Some(issued)), Err(LocalFixtureInputError::BundleFile));

    let wrong = URL_SAFE_NO_PAD.encode(
        PKey::generate_ed25519().expect("unrelated fixture key").public_key_to_der().unwrap(),
    );
    assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &wrong, &local, Some(issued)), Untrusted);
    assert_eq!(check_files(&wrong, &local, Some(issued)), Ok(Untrusted));

    // Select the publication from the trusted test harness before reopening
    // the cached inputs. Real native callers must supply their own policy.
    let published_bundle: Value = serde_json::from_slice(&bundle_bytes).unwrap();
    let allowed = published_bundle["manifest_id"].as_str().unwrap();
    let reload = |manifest: Option<&str>, key: &str, request: &[f64; 6], now| {
        let mut recommendation = open_fixture(&prefix, "");
        let mut bundle = open_fixture(&prefix, ".bundle.json");
        lookup_cached_fixture(Some((&mut recommendation, &mut bundle)), manifest, key, request, now)
    };
    let expected = FixtureRecommendation::parse(&rec_bytes).unwrap();
    for now in [issued, expiry - 1] {
        assert_eq!(reload(Some(allowed), pin, &local, Some(now)).unwrap().recommendation(), &expected);
    }
    assert_eq!(reload(Some(allowed), pin, &local, Some(expiry)),
        Err(FixtureCacheMiss::Refused(Expired)));
    assert_eq!(reload(Some(allowed), pin, &local, None),
        Err(FixtureCacheMiss::Refused(InvalidLocalTime)));
    assert_eq!(reload(Some(allowed), &wrong, &local, Some(issued)),
        Err(FixtureCacheMiss::Refused(Untrusted)));
    assert_eq!(reload(Some(&"0".repeat(64)), pin, &local, Some(issued)),
        Err(FixtureCacheMiss::ManifestChanged));
    assert_eq!(reload(None, pin, &local, Some(issued)), Err(FixtureCacheMiss::NoAllowedManifest));

    let mut unmatched_bundle = open_fixture(&prefix, "");
    assert_eq!(lookup_cached_fixture(Some((&mut open_fixture(&prefix, ""), &mut unmatched_bundle)),
        Some(allowed), pin, &local, Some(issued)), Err(FixtureCacheMiss::Refused(MalformedBundle)));
    let mut different_query = local;
    different_query[0] += 1.0;
    assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, pin, &different_query, Some(issued)),
        RequestOrPredictionMismatch);
    assert_eq!(check_files(pin, &different_query, Some(issued)), Ok(RequestOrPredictionMismatch));
    assert_eq!(reload(Some(allowed), pin, &different_query, Some(issued)),
        Err(FixtureCacheMiss::Refused(RequestOrPredictionMismatch)));
    let mut invalid_query = local;
    invalid_query[0] = f64::NAN;
    assert_eq!(check_files(pin, &invalid_query, Some(issued)), Ok(RequestOrPredictionMismatch));

    let mut foreign: Value = serde_json::from_slice(&rec_bytes).expect("actual recommendation");
    foreign["command"] = json!("disallowed");
    assert_eq!(check_fixture_wire(&serde_json::to_vec(&foreign).unwrap(), &bundle_bytes,
        pin, &local, Some(issued)), MalformedRecommendation);

    // Change one signed time to another structurally admissible value and
    // recompute the public outer digest; a fresh-looking interval must not
    // authenticate. Keep the original signature and exact other JSON bytes.
    let mut changed: Value = serde_json::from_slice(&bundle_bytes).expect("actual signed bundle");
    let envelope = changed["envelope"].as_str().expect("signed envelope");
    let (before, after) = if expiry - issued > 1 {
        (format!("\"expires_at\":{expiry}"), format!("\"expires_at\":{}", expiry - 1))
    } else {
        (format!("\"issued_at\":{issued}"), format!("\"issued_at\":{}", issued - 1))
    };
    assert!(envelope.contains(&before));
    let envelope = envelope.replacen(&before, &after, 1);
    changed["manifest_id"] = json!(hash(envelope.as_bytes()));
    changed["envelope"] = json!(envelope);
    assert_eq!(check_fixture_wire(&rec_bytes, &serde_json::to_vec(&changed).unwrap(),
        pin, &local, Some(issued)), Untrusted);
}
