//! Structural, content-addressed fixture snapshot parsing only.
//! A digest is not a signature. Nothing here authorizes execution or transport.
use super::{digest, finite_nonnegative, parse_unique_json, FixtureRecommendation, SCHEMA};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write;

const ARTIFACT_BYTES: usize = 262_144;
pub(super) const WIRE_BYTES: usize = 4 * ARTIFACT_BYTES + 1024;
const MAX_ROWS: usize = 1024;
// C/L-agreed fixture-only manifest revision; the existing outer wire and
// model spec are unchanged. Publisher issuance remains a separate slice.
const TIMED_MANIFEST_SCHEMA: &str = "collective-hosted-fixture-manifest-v2";
pub(super) const MAX_SAFE_SECOND: u64 = 9_007_199_254_740_991;
const MAX_FIXTURE_VALIDITY_SECONDS: u64 = 3600;
const MANIFEST_FIELDS: [&str; 10] = [
    "schema", "spec", "source", "production_eligible", "dataset", "artifact",
    "holdout", "evaluation", "previous", "requires_local_authorization",
];

fn manifest_validity(manifest: &Value) -> Option<Option<(u64, u64)>> {
    match manifest["schema"].as_str()? {
        SCHEMA if exact(manifest, &MANIFEST_FIELDS) => Some(None),
        TIMED_MANIFEST_SCHEMA => {
            let object = manifest.as_object()?;
            if object.len() != MANIFEST_FIELDS.len() + 2
                || !MANIFEST_FIELDS.iter().all(|field| object.contains_key(*field))
            { return None; }
            let issued = manifest["issued_at"].as_u64()?;
            let expires = manifest["expires_at"].as_u64()?;
            let duration = expires.checked_sub(issued)?;
            if expires > MAX_SAFE_SECOND || !(1..=MAX_FIXTURE_VALIDITY_SECONDS).contains(&duration) {
                return None;
            }
            Some(Some((issued, expires)))
        }
        _ => None,
    }
}
const FEATURES: [&str; 6] = [
    "cpu_cores", "memory_bandwidth_index", "accelerator_index",
    "threads", "offload_percent", "batch_index",
];

fn exact(value: &Value, fields: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == fields.len() && fields.iter().all(|field| object.contains_key(*field))
    })
}

fn hash(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        // Same byte-level encoding as the existing native digest contract.
        write!(result, "{byte:02x}").expect("writing to String cannot fail");
    }
    result
}

fn fixture(value: &Value) -> bool {
    value["source"].as_str() == Some("generated_fixture")
        && value["production_eligible"].as_bool() == Some(false)
}

fn bounded(value: &Value) -> Option<f64> {
    finite_nonnegative(value).filter(|number| *number <= 10_000.0)
}

fn vector(value: &Value) -> Option<[f64; 6]> {
    let values = value.as_array()?;
    if values.len() != 6 { return None; }
    let mut result = [0.0; 6];
    for (out, input) in result.iter_mut().zip(values) {
        *out = bounded(input)?;
    }
    Some(result)
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| *n <= MAX_ROWS as u64)
}

fn evaluation(value: &Value) -> Option<()> {
    if !exact(value, &[
        "source", "production_eligible", "outcomes", "evaluation_groups",
        "evaluated", "accepted", "abstained", "median_mae_all",
        "median_mae_accepted", "kernel_mae_accepted",
        "empirical_interval_coverage_accepted", "fallback_mae",
    ]) || !fixture(value) { return None; }
    let evaluated = count(&value["evaluated"])?;
    let accepted = count(&value["accepted"])?;
    let abstained = count(&value["abstained"])?;
    let groups = count(&value["evaluation_groups"])?;
    if accepted == 0 || accepted + abstained != evaluated || groups < 2 || groups > evaluated {
        return None;
    }
    let outcomes = &value["outcomes"];
    if !exact(outcomes, &["train", "calibration", "evaluation"]) { return None; }
    let mut total = 0;
    for split in ["train", "calibration", "evaluation"] {
        let row = &outcomes[split];
        if !exact(row, &["ok", "rejected", "failed", "interrupted"]) { return None; }
        for state in ["ok", "rejected", "failed", "interrupted"] {
            total += count(&row[state])?;
        }
    }
    if total > MAX_ROWS as u64 || count(&outcomes["evaluation"]["ok"])? != evaluated {
        return None;
    }
    let median = bounded(&value["median_mae_all"])?;
    bounded(&value["median_mae_accepted"])?;
    bounded(&value["kernel_mae_accepted"])?;
    let fallback = bounded(&value["fallback_mae"])?;
    let coverage = finite_nonnegative(&value["empirical_interval_coverage_accepted"])?;
    if fallback >= median || !(0.5..=1.0).contains(&coverage) { return None; }
    Some(())
}

#[derive(Debug)]
struct FixtureModel {
    ranges: [(f64, f64); 6],
    training: Vec<([f64; 6], f64)>,
    radius: f64,
    max_distance: f64,
}

impl FixtureModel {
    // Match the existing Workerd kernel fixture predictor, not the empirical
    // optimizer. Distances and scores are recomputed from bounded typed data.
    fn prediction(&self, x: &[f64; 6]) -> Option<[f64; 4]> {
        if !x.iter().all(|v| v.is_finite() && (0.0..=10_000.0).contains(v)) {
            return None;
        }
        let mut neighbors: Vec<(f64, f64)> = self.training.iter().map(|(row, y)| {
            let squared: f64 = x.iter().zip(row).zip(self.ranges)
                .map(|((a, b), (lo, hi))| ((a - b) / (hi - lo).max(1.0)).powi(2))
                .sum();
            ((squared / 6.0).sqrt(), *y)
        }).collect();
        neighbors.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let nearest = neighbors.first()?.0;
        if nearest > self.max_distance { return None; }
        let (mut weighted, mut weight) = (0.0, 0.0);
        for (distance, y) in neighbors.into_iter().take(8) {
            let w = (-(distance - nearest) / 0.23).exp();
            weighted += w * y;
            weight += w;
        }
        let score = weighted / weight;
        let result = [score, (score - self.radius).max(0.0), score + self.radius, nearest];
        result.iter().all(|v| v.is_finite()).then_some(result)
    }
}

fn model(value: &Value, report: &Value) -> Option<FixtureModel> {
    if !exact(value, &[
        "schema", "source", "production_eligible", "features", "scale", "k",
        "training", "training_sha256", "median_baseline", "calibration",
    ]) || value["schema"].as_str() != Some("collective-fixture-kernel-v1")
        || !fixture(value) || value["k"].as_u64() != Some(8) { return None; }
    let features = value["features"].as_array()?;
    if features.len() != FEATURES.len() ||
        !features.iter().zip(FEATURES).all(|(item, expected)| item.as_str() == Some(expected)) {
        return None;
    }
    digest(&value["training_sha256"])?;
    if bounded(&value["median_baseline"])? == 0.0 { return None; }
    let scale = value["scale"].as_array()?;
    if scale.len() != 6 { return None; }
    let mut ranges = [(0.0, 0.0); 6];
    for (pair, range) in scale.iter().zip(&mut ranges) {
        let pair = pair.as_array()?;
        if pair.len() != 2 { return None; }
        let lo = bounded(&pair[0])?;
        let hi = bounded(&pair[1])?;
        if lo > hi { return None; }
        *range = (lo, hi);
    }
    let training = value["training"].as_array()?;
    if !(8..=MAX_ROWS).contains(&training.len())
        || count(&report["outcomes"]["train"]["ok"])? != training.len() as u64 { return None; }
    let mut rows = Vec::with_capacity(training.len());
    for row in training {
        if !exact(row, &["x", "y"]) { return None; }
        let target = bounded(&row["y"])?;
        if target == 0.0 { return None; }
        let features = vector(&row["x"])?;
        if !features.iter().zip(ranges).all(|(x, (lo, hi))| *x >= lo && *x <= hi) {
            return None;
        }
        rows.push((features, target));
    }
    let calibration = &value["calibration"];
    if !exact(calibration, &["n", "groups", "absolute_error_radius", "max_nearest_distance", "method"])
        || calibration["method"].as_str() != Some("held-out-fixture-empirical-90-percentile") {
        return None;
    }
    let n = count(&calibration["n"])?;
    let groups = count(&calibration["groups"])?;
    if n < 8 || groups < 2 || groups > n
        || count(&report["outcomes"]["calibration"]["ok"])? != n { return None; }
    Some(FixtureModel {
        ranges, training: rows,
        radius: bounded(&calibration["absolute_error_radius"])?,
        max_distance: bounded(&calibration["max_nearest_distance"])?,
    })
}

/// Parsed but explicitly **unverified** Workerd fixture snapshot.
/// Exposes exact signed bytes, content identifiers and untrusted model shape.
/// Any parsed validity interval is untrusted until signature verification.
#[derive(Debug)]
pub struct UnverifiedFixtureBundle {
    manifest_id: String,
    artifact: String,
    message: String,
    signature: String,
    validity: Option<(u64, u64)>,
    model: FixtureModel,
}

impl UnverifiedFixtureBundle {
    pub fn parse(wire: &[u8]) -> Option<Self> {
        if wire.len() > WIRE_BYTES { return None; }
        let bundle = parse_unique_json(wire)?;
        if !exact(&bundle, &["schema", "manifest_id", "envelope", "model"])
            || bundle["schema"].as_str() != Some(SCHEMA) { return None; }
        let manifest_id = digest(&bundle["manifest_id"])?;
        let envelope = bundle["envelope"].as_str()?;
        let artifact_bytes = bundle["model"].as_str()?;
        if envelope.len() > ARTIFACT_BYTES || artifact_bytes.len() > ARTIFACT_BYTES
            || hash(envelope.as_bytes()) != manifest_id { return None; }

        // The existing publisher uses canonical({"manifest": m, "signature": s}).
        // Keep its exact signed manifest bytes: round-tripping floating-point
        // JSON through Rust can change their spelling. Refuse other envelopes.
        let parsed_envelope = parse_unique_json(envelope.as_bytes())?;
        if !exact(&parsed_envelope, &["manifest", "signature"]) { return None; }
        let (message, encoded) = envelope.strip_prefix("{\"manifest\":")?
            .strip_suffix('}')?.rsplit_once(",\"signature\":")?;
        let signature = encoded.strip_prefix('"')?.strip_suffix('"')?;
        // 64-byte Ed25519 signature, unpadded canonical base64url spelling.
        if parsed_envelope["signature"].as_str() != Some(signature)
            || signature.len() != 86
            || !signature.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || !matches!(signature.as_bytes().last(), Some(b'A' | b'Q' | b'g' | b'w')) {
            return None;
        }
        let manifest = &parsed_envelope["manifest"];
        let validity = manifest_validity(manifest)?;
        if manifest["spec"].as_str() != Some("kernel-fixture-v1") || !fixture(manifest)
            || manifest["requires_local_authorization"].as_bool() != Some(true) { return None; }
        digest(&manifest["dataset"])?;
        digest(&manifest["holdout"])?;
        if !manifest["previous"].is_null() { digest(&manifest["previous"])?; }
        let artifact = digest(&manifest["artifact"])?;
        if hash(artifact_bytes.as_bytes()) != artifact { return None; }
        let report = &manifest["evaluation"];
        evaluation(report)?;
        let model_value = parse_unique_json(artifact_bytes.as_bytes())?;
        let model = model(&model_value, report)?;
        Some(Self { manifest_id, artifact, message: message.to_owned(), signature: signature.to_owned(), validity, model })
    }

    pub fn signed_message(&self) -> &[u8] { self.message.as_bytes() }
    pub fn encoded_signature(&self) -> &str { &self.signature }
    pub(super) fn signed_validity(&self) -> Option<(u64, u64)> { self.validity }

    /// Content linkage only. A matching recommendation is still untrusted.
    pub fn matches_identifiers(&self, rec: &FixtureRecommendation) -> bool {
        rec.manifest == self.manifest_id && rec.artifact == self.artifact
    }

    /// Check local request binding and independently recompute the fixture
    /// prediction. This is consistency only: the bundle remains unverified.
    pub fn matches_recommendation_for(&self, local: &[f64; 6], rec: &FixtureRecommendation) -> bool {
        if !self.matches_identifiers(rec) || rec.configuration != *local { return false; }
        let Some(expected) = self.model.prediction(local) else { return false; };
        expected.iter().zip([rec.prediction, rec.lower, rec.upper, rec.distance])
            .all(|(a, b)| b.is_finite() && b >= 0.0 && (a - b).abs() <= 1e-10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture_values() -> (Value, Value) {
        let model = json!({
            "schema":"collective-fixture-kernel-v1","source":"generated_fixture",
            "production_eligible":false,"features":FEATURES,"scale":vec![[0,10]; 6],
            "k":8,"training":(0..8).map(|i|json!({"x":[i,1,1,1,1,1],"y":5})).collect::<Vec<_>>(),
            "training_sha256":"a".repeat(64),"median_baseline":5,
            "calibration":{"n":8,"groups":2,"absolute_error_radius":1,
                "max_nearest_distance":1,"method":"held-out-fixture-empirical-90-percentile"}
        });
        let outcomes = |n| json!({"ok":n,"rejected":0,"failed":0,"interrupted":0});
        let manifest = json!({
            "schema":SCHEMA,"spec":"kernel-fixture-v1","source":"generated_fixture",
            "production_eligible":false,"dataset":"b".repeat(64),"artifact":"c".repeat(64),
            "holdout":"d".repeat(64),"previous":null,"requires_local_authorization":true,
            "evaluation":{"source":"generated_fixture","production_eligible":false,
                "outcomes":{"train":outcomes(8),"calibration":outcomes(8),"evaluation":outcomes(2)},
                "evaluation_groups":2,"evaluated":2,"accepted":2,"abstained":0,
                "median_mae_all":2,"median_mae_accepted":2,"kernel_mae_accepted":1,
                "empirical_interval_coverage_accepted":0.5,"fallback_mae":1}
        });
        (manifest, model)
    }

    fn wire(mut manifest: Value, model: Value) -> (Value, String) {
        let model = model.to_string();
        manifest["artifact"] = json!(hash(model.as_bytes()));
        let message = manifest.to_string();
        // Encoding-shaped dummy, intentionally not a valid signature. Parsing
        // must never be treated as cryptographic acceptance.
        let envelope = format!("{{\"manifest\":{message},\"signature\":\"{}\"}}", "A".repeat(86));
        (json!({"schema":SCHEMA,"manifest_id":hash(envelope.as_bytes()),
            "envelope":envelope,"model":model}), message)
    }

    #[test]
    fn structural_parse_preserves_exact_message_and_links_identifiers() {
        let (manifest, model) = fixture_values();
        let (wire, message) = wire(manifest, model);
        let parsed = UnverifiedFixtureBundle::parse(wire.to_string().as_bytes()).unwrap();
        assert_eq!(parsed.signed_message(), message.as_bytes());
        assert_eq!(parsed.encoded_signature(), "A".repeat(86));
        let manifest: Value = serde_json::from_str(&message).unwrap();
        let mut rec = FixtureRecommendation {
            manifest: wire["manifest_id"].as_str().unwrap().to_owned(),
            artifact: manifest["artifact"].as_str().unwrap().to_owned(),
            configuration: [1.0; 6], prediction: 5.0, lower: 4.0, upper: 6.0, distance: 0.0,
        };
        assert!(parsed.matches_identifiers(&rec));
        assert!(parsed.matches_recommendation_for(&[1.0; 6], &rec));
        rec.prediction = 5.01;
        assert!(!parsed.matches_recommendation_for(&[1.0; 6], &rec));
        rec.prediction = 5.0;
        assert!(!parsed.matches_recommendation_for(&[2.0; 6], &rec));
        rec.configuration = [10_000.0; 6];
        assert!(!parsed.matches_recommendation_for(&[10_000.0; 6], &rec));
        rec.artifact = "f".repeat(64);
        assert!(!parsed.matches_identifiers(&rec));
    }

    #[test]
    fn rejects_tampering_and_unknown_nested_fields() {
        let (manifest, model) = fixture_values();
        let (valid, _) = wire(manifest.clone(), model.clone());
        for (field, changed) in [
            ("manifest_id", json!("0".repeat(64))),
            ("model", json!("{}")),
            ("envelope", json!("{}")),
            ("command", json!("never")),
        ] {
            let mut altered = valid.clone();
            altered[field] = changed;
            assert!(UnverifiedFixtureBundle::parse(altered.to_string().as_bytes()).is_none());
        }
        let mut bad = model.clone();
        bad["training"][0]["command"] = json!("never");
        assert!(UnverifiedFixtureBundle::parse(wire(manifest.clone(), bad).0.to_string().as_bytes()).is_none());
        let mut bad = manifest;
        bad["evaluation"]["command"] = json!("never");
        assert!(UnverifiedFixtureBundle::parse(wire(bad, model).0.to_string().as_bytes()).is_none());
        assert!(UnverifiedFixtureBundle::parse(&vec![b' '; WIRE_BYTES + 1]).is_none());
    }

    #[test]
    fn rejects_duplicate_fields_even_when_content_digests_are_recomputed() {
        let (manifest, model) = fixture_values();
        let (valid, _) = wire(manifest.clone(), model.clone());
        let raw = valid.to_string();
        let outer = format!(r#"{{"schema":"foreign",{}"#, &raw[1..]);
        assert!(UnverifiedFixtureBundle::parse(outer.as_bytes()).is_none());

        let mut changed = valid.clone();
        let envelope = changed["envelope"].as_str().unwrap()
            .replacen(r#""manifest":{"#, r#""manifest":{"\u0070roduction_eligible":true,"#, 1);
        changed["manifest_id"] = json!(hash(envelope.as_bytes()));
        changed["envelope"] = json!(envelope);
        assert!(UnverifiedFixtureBundle::parse(changed.to_string().as_bytes()).is_none());

        let mut changed = manifest;
        let model = model.to_string().replacen(r#""calibration":{"#, r#""calibration":{"n":0,"#, 1);
        changed["artifact"] = json!(hash(model.as_bytes()));
        let envelope = format!("{{\"manifest\":{changed},\"signature\":\"{}\"}}", "A".repeat(86));
        let changed = json!({"schema":SCHEMA,"manifest_id":hash(envelope.as_bytes()),
            "envelope":envelope,"model":model});
        assert!(UnverifiedFixtureBundle::parse(changed.to_string().as_bytes()).is_none());
    }

    #[test]
    fn timed_manifest_requires_bounded_integer_interval_and_exact_fields() {
        let (mut manifest, model) = fixture_values();
        manifest["schema"] = json!(TIMED_MANIFEST_SCHEMA);
        manifest["issued_at"] = json!(100);
        manifest["expires_at"] = json!(3700);
        let (valid, _) = wire(manifest.clone(), model.clone());
        assert_eq!(
            UnverifiedFixtureBundle::parse(valid.to_string().as_bytes()).unwrap().signed_validity(),
            Some((100, 3700))
        );
        for (field, value) in [
            ("issued_at", json!(-1)),
            ("issued_at", json!(100.0)),
            ("expires_at", json!(99)),
            ("expires_at", json!(100)),
            ("expires_at", json!(3701)),
            ("expires_at", json!(MAX_SAFE_SECOND + 1)),
            ("command", json!("never")),
            ("schema", json!(SCHEMA)),
        ] {
            let mut altered = manifest.clone();
            altered[field] = value;
            let (wire, _) = wire(altered, model.clone());
            assert!(UnverifiedFixtureBundle::parse(wire.to_string().as_bytes()).is_none(), "{field}");
        }
        manifest.as_object_mut().unwrap().remove("expires_at");
        let (missing, _) = wire(manifest, model);
        assert!(UnverifiedFixtureBundle::parse(missing.to_string().as_bytes()).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn signed_fixture_validity_refuses_stale_future_legacy_wrong_key_and_tamper() {
        use super::super::{check_fixture_wire, check_fresh_fixture_recommendation, FixtureFreshnessCheck::*};
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        use openssl::{pkey::PKey, sign::Signer};

        let key = PKey::generate_ed25519().unwrap();
        let pin = URL_SAFE_NO_PAD.encode(key.public_key_to_der().unwrap());
        let signed_wire = |manifest: Value, model: Value| {
            let (mut raw, message) = wire(manifest, model);
            let mut signer = Signer::new_without_digest(&key).unwrap();
            let signature = URL_SAFE_NO_PAD.encode(signer.sign_oneshot_to_vec(message.as_bytes()).unwrap());
            let envelope = format!("{{\"manifest\":{message},\"signature\":\"{signature}\"}}");
            raw["manifest_id"] = json!(hash(envelope.as_bytes()));
            raw["envelope"] = json!(envelope);
            raw
        };
        let (legacy, model) = fixture_values();
        let old = signed_wire(legacy.clone(), model.clone());
        let old = UnverifiedFixtureBundle::parse(old.to_string().as_bytes()).unwrap();
        let mut timed = legacy;
        timed["schema"] = json!(TIMED_MANIFEST_SCHEMA);
        timed["issued_at"] = json!(100);
        timed["expires_at"] = json!(160);
        let raw = signed_wire(timed, model);
        let bundle = UnverifiedFixtureBundle::parse(raw.to_string().as_bytes()).unwrap();
        let local = [1.0; 6];
        let rec = FixtureRecommendation {
            manifest: bundle.manifest_id.clone(), artifact: bundle.artifact.clone(),
            configuration: local, prediction: 5.0, lower: 4.0, upper: 6.0, distance: 0.0,
        };
        let check = |now| check_fresh_fixture_recommendation(&bundle, &pin, &local, &rec, now);
        assert_eq!(check(None), InvalidLocalTime);
        assert_eq!(check(Some(MAX_SAFE_SECOND + 1)), InvalidLocalTime);
        assert_eq!(check(Some(99)), NotYetValid);
        assert_eq!(check(Some(100)), AuthenticatedConsistentWithinWindow);
        assert_eq!(check(Some(159)), AuthenticatedConsistentWithinWindow);
        assert_eq!(check(Some(160)), Expired);
        assert_eq!(check(Some(10_000)), Expired);
        assert_eq!(check_fresh_fixture_recommendation(&old, &pin, &local, &rec, Some(120)), MissingSignedValidity);
        let wrong = URL_SAFE_NO_PAD.encode(PKey::generate_ed25519().unwrap().public_key_to_der().unwrap());
        assert_eq!(check_fresh_fixture_recommendation(&bundle, &wrong, &local, &rec, Some(120)), Untrusted);
        assert_eq!(check_fresh_fixture_recommendation(&bundle, &pin, &[2.0; 6], &rec, Some(120)), RequestOrPredictionMismatch);


        // The raw client entry point is the same parser/authentication/time
        // path, not a bypass based on manually constructed Rust values.
        let rec_wire = json!({
            "schema":SCHEMA, "source":"generated_fixture", "production_eligible":false,
            "manifest":rec.manifest, "artifact":rec.artifact, "configuration":local,
            "prediction":rec.prediction, "lower":rec.lower, "upper":rec.upper,
            "distance":rec.distance, "requires_local_authorization":true
        });
        let rec_bytes = serde_json::to_vec(&rec_wire).unwrap();
        let bundle_bytes = serde_json::to_vec(&raw).unwrap();
        assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &pin, &local, Some(120)),
            AuthenticatedConsistentWithinWindow);
        assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &pin, &local, Some(160)), Expired);
        assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &wrong, &local, Some(120)), Untrusted);
        assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &pin, &local, None), InvalidLocalTime);
        assert_eq!(check_fixture_wire(&rec_bytes, &bundle_bytes, &pin, &[2.0; 6], Some(120)),
            RequestOrPredictionMismatch);
        assert_eq!(check_fixture_wire(&rec_bytes, b"{}", &pin, &local, Some(120)), MalformedBundle);
        assert_eq!(check_fixture_wire(&rec_bytes, &vec![b' '; WIRE_BYTES + 1], &pin, &local, Some(120)),
            MalformedBundle);
        assert_eq!(check_fixture_wire(&vec![b' '; 4097], &bundle_bytes, &pin, &local, Some(120)),
            MalformedRecommendation);
        let mut executable = rec_wire;
        executable["command"] = json!("disallowed");
        assert_eq!(check_fixture_wire(&serde_json::to_vec(&executable).unwrap(), &bundle_bytes,
            &pin, &local, Some(120)), MalformedRecommendation);

        let mut changed = raw;
        let envelope = changed["envelope"].as_str().unwrap()
            .replacen(r#""expires_at":160"#, r#""expires_at":260"#, 1);
        assert_ne!(changed["envelope"].as_str().unwrap(), envelope);
        changed["manifest_id"] = json!(hash(envelope.as_bytes()));
        changed["envelope"] = json!(envelope);
        let tampered = UnverifiedFixtureBundle::parse(changed.to_string().as_bytes()).unwrap();
        assert_eq!(check_fresh_fixture_recommendation(&tampered, &pin, &local, &rec, Some(200)), Untrusted);
    }
}
