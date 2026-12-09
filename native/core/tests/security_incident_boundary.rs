//! Offline incident preflight only. No live key, revocation or service authority.
use autoference_contracts::{
    canonical_json, collective_empirical::UnverifiedPreview,
    collective_fixture::{
        check_fixture_wire, check_manifest_signature, FixtureFreshnessCheck,
        FixtureRecommendation, ManifestSignatureCheck, UnverifiedFixtureBundle,
    },
};
use serde_json::{json, Value};

const BUNDLE: &str =
    include_str!("../../contracts/src/collective_fixture/fixtures/ed25519-node-vector.json");
const PIN: &str = "MCowBQYDK2VwAyEAVdYO1ntTGa_1zVjNh5Ibt082m_RXWI1CcHsDQobH-EQ";

fn recommendation() -> Value {
    json!({
        "schema": "collective-hosted-fixture-v1",
        "source": "generated_fixture",
        "production_eligible": false,
        "manifest": "a".repeat(64),
        "artifact": "b".repeat(64),
        "configuration": [4, 30, 15, 2, 0, 1],
        "prediction": 10,
        "lower": 8,
        "upper": 12,
        "distance": 0,
        "requires_local_authorization": true
    })
}

#[test]
fn closed_fixture_and_empirical_preview_remain_separate_under_relabeling() {
    let fixture = recommendation();
    let wire = canonical_json(&fixture).unwrap();
    assert!(FixtureRecommendation::parse(wire.as_bytes()).is_some());
    assert!(UnverifiedPreview::parse(wire.as_bytes()).is_none());

    let mut relabeled = fixture;
    relabeled["source"] = json!("autoference");
    relabeled["production_eligible"] = json!(true);
    let wire = canonical_json(&relabeled).unwrap();
    assert!(FixtureRecommendation::parse(wire.as_bytes()).is_none());
    assert!(UnverifiedPreview::parse(wire.as_bytes()).is_none());

    let vectors: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    assert_eq!(vectors["synthetic_contract_vectors_only"], true);
    let wire = canonical_json(&vectors["vectors"][0]["record"]).unwrap();
    assert!(UnverifiedPreview::parse(wire.as_bytes()).is_some());
    assert!(FixtureRecommendation::parse(wire.as_bytes()).is_none());
}

#[test]
fn historical_fixture_signature_does_not_establish_freshness_or_absent_pin_trust() {
    let bundle = UnverifiedFixtureBundle::parse(BUNDLE.as_bytes()).unwrap();
    let wire = canonical_json(&recommendation()).unwrap();
    let request = [4.0, 30.0, 15.0, 2.0, 0.0, 1.0];
    #[cfg(target_os = "linux")]
    {
        assert_eq!(check_manifest_signature(&bundle, PIN),
            ManifestSignatureCheck::Authenticated);
        assert_eq!(check_fixture_wire(wire.as_bytes(), BUNDLE.as_bytes(), PIN, &request, Some(1)),
            FixtureFreshnessCheck::MissingSignedValidity);
        assert_eq!(check_manifest_signature(&bundle, ""), ManifestSignatureCheck::Refused);
        assert_eq!(check_fixture_wire(wire.as_bytes(), BUNDLE.as_bytes(), "", &request, Some(1)),
            FixtureFreshnessCheck::Untrusted);
    }
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(check_manifest_signature(&bundle, PIN),
            ManifestSignatureCheck::Unsupported);
        assert_eq!(check_fixture_wire(wire.as_bytes(), BUNDLE.as_bytes(), PIN, &request, Some(1)),
            FixtureFreshnessCheck::Unsupported);
    }
}
