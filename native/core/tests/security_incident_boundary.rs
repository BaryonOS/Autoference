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
