//! Offline synthetic vectors exercise the existing canonical digest, not a native
//! admission parser or execution authority.
use autoference_contracts::{canonical_json, digest};
use serde_json::{json, Value};

#[test]
fn collective_empirical_preview_identity_vectors() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    assert_eq!(data["synthetic_contract_vectors_only"], true);
    for vector in data["vectors"].as_array().unwrap() {
        let row = &vector["record"];
        let schema = &row["schema"];
        let context = &row["context"];
        let parameters = &row["parameters"];
        for (key, value) in [
            ("context", json!({"schema": schema, "kind": "context", "context": context})),
            ("cell", json!({"schema": schema, "kind": "cell", "context": context,
                           "parameters": parameters})),
            ("record", json!({"schema": schema, "kind": "record", "record": row})),
        ] {
            assert_eq!(digest(&value).as_deref(), vector["expected"][key].as_str());
        }
    }
}

#[test]
fn existing_native_integer_canonical_rules_distinguish_ambiguous_raw_json() {
    for raw in [r#"{"n":1.0}"#, r#"{"n":1e0}"#] {
        let value: Value = serde_json::from_str(raw).unwrap();
        assert!(canonical_json(&value).is_none());
    }
    for raw in [r#"{"n":1,"n":1}"#, r#" {"n":1}"#] {
        let value: Value = serde_json::from_str(raw).unwrap();
        assert_ne!(canonical_json(&value).as_deref(), Some(raw));
    }
}
