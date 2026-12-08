//! Offline synthetic vectors exercise the existing canonical digest, not a native
//! admission parser or execution authority.
use autoference_contracts::digest;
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
