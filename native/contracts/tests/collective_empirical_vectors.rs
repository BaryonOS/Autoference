//! Offline synthetic vectors exercise native structural and canonical parity.
//! They are not verified empirical evidence or execution authority.
use autoference_contracts::{canonical_json, digest, collective_empirical::UnverifiedPreview};
use serde_json::{json, Value};

#[test]
fn collective_empirical_preview_identity_vectors() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    assert_eq!(data["synthetic_contract_vectors_only"], true);
    for vector in data["vectors"].as_array().unwrap() {
        let row = &vector["record"];
        let canonical = canonical_json(row).unwrap();
        let parsed = UnverifiedPreview::parse(canonical.as_bytes()).expect("valid preview shape");
        let ids = parsed.identities().unwrap();
        assert_eq!(ids.context, vector["expected"]["context"].as_str().unwrap());
        assert_eq!(ids.cell, vector["expected"]["cell"].as_str().unwrap());
        assert_eq!(ids.record, vector["expected"]["record"].as_str().unwrap());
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

fn changed_record(row: &mut Value, path: &str, value: Option<&Value>) {
    let (parent, key) = path.rsplit_once('.').unwrap_or(("", path));
    let mut node = row;
    if !parent.is_empty() {
        for part in parent.split('.') {
            node = node.get_mut(part).expect("existing fixture parent");
        }
    }
    let obj = node.as_object_mut().expect("object fixture parent");
    if let Some(value) = value {
        obj.insert(key.to_owned(), value.clone());
    } else {
        assert!(obj.remove(key).is_some());
    }
}

#[test]
fn shared_preview_validation_cases() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    let tests: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/validation-cases.json"
    )).unwrap();
    assert_eq!(tests["kind"], "synthetic-empirical-preview-validation-cases-v1");
    for case in tests["cases"].as_array().unwrap() {
        let mut row = data["vectors"][case["base"].as_u64().unwrap() as usize]["record"].clone();
        for (path, value) in case["set"].as_object().unwrap() {
            changed_record(&mut row, path, Some(value));
        }
        for path in case["remove"].as_array().unwrap() {
            changed_record(&mut row, path.as_str().unwrap(), None);
        }
        // Use the canonical helper explicitly rather than depending on
        // serde_json's object ordering features. Fractional negative cases
        // still exercise the byte parser with their actual lexical form.
        let bytes = canonical_json(&row).map(String::into_bytes)
            .unwrap_or_else(|| serde_json::to_vec(&row).unwrap());
        let parsed = UnverifiedPreview::parse(&bytes);
        let accepted = case["accepted"].as_bool().unwrap();
        assert_eq!(parsed.is_some(), accepted, "{}", case["name"]);
        if let Some(parsed) = parsed {
            let ids = parsed.identities().unwrap();
            let base = &data["vectors"][case["base"].as_u64().unwrap() as usize]["expected"];
            assert_eq!(ids.context == base["context"].as_str().unwrap(),
                case["same_context"].as_bool().unwrap(), "{} context", case["name"]);
            assert_eq!(ids.cell == base["cell"].as_str().unwrap(),
                case["same_cell"].as_bool().unwrap(), "{} cell", case["name"]);
            assert_ne!(ids.record, base["record"].as_str().unwrap(), "{} record", case["name"]);
        }
    }
}

#[test]
fn native_preview_rejects_noncanonical_bytes() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    let raw = canonical_json(&data["vectors"][0]["record"]).unwrap();
    for invalid in [
        raw.replace(r#""workers":4"#, r#""workers":4.0"#),
        raw.replace(r#""workers":4"#, r#""workers":4e0"#),
        raw.replace(r#""workers":4"#, r#""workers":4,"workers":4"#),
        raw.replace(r#""ordinal":0"#, r#""ordinal":-0"#),
        format!(" {raw}"),
        format!("\u{feff}{raw}"),
        format!("{raw}\n"),
    ] {
        assert_ne!(invalid, raw);
        assert!(UnverifiedPreview::parse(invalid.as_bytes()).is_none());
    }
    assert!(UnverifiedPreview::parse(&[0xff]).is_none());
    assert!(UnverifiedPreview::parse(&[b' '; 4097]).is_none());
    assert!(UnverifiedPreview::parse(b"").is_none());
}

#[test]
fn w04_declared_scenario_fixture_reference_is_record_only() {
    let vector: Value = serde_json::from_str(include_str!(
        "../../core/tests/fixtures/w04_1_validated_scenario_content.json"
    )).unwrap();
    let data: Value = serde_json::from_str(include_str!(
        "../../../collective/cloudflare/empirical/vectors.json"
    )).unwrap();
    assert_eq!(vector["kind"], "software-fixture");
    assert_eq!(vector["content"]["seed"], "18446744073709551615");
    assert_eq!(digest(&vector["content"]).as_deref(), vector["sha256"].as_str());
    let mut first = data["vectors"][0]["record"].clone();
    let ids = |row: &Value| {
        let bytes = canonical_json(row).unwrap();
        UnverifiedPreview::parse(bytes.as_bytes()).unwrap().identities().unwrap()
    };
    let initial = ids(&first);
    first["attempt"]["public_scenario_content"] = json!({
        "schema": &vector["content"]["schema"], "sha256": &vector["sha256"]
    });
    let first_ids = ids(&first);
    let mut content = vector["content"].clone();
    content["replicate"] = json!(1);
    let reference = digest(&content).unwrap();
    assert_ne!(reference, vector["sha256"].as_str().unwrap());
    let mut repeat = first.clone();
    repeat["attempt"]["public_scenario_content"]["sha256"] = json!(reference);
    // Isolate the declaration itself before changing purpose or ordinal.
    let reference_only_ids = ids(&repeat);
    assert_eq!(reference_only_ids.context, first_ids.context);
    assert_eq!(reference_only_ids.cell, first_ids.cell);
    assert_ne!(reference_only_ids.record, first_ids.record);
    repeat["attempt"]["purpose"] = json!("confirmatory");
    repeat["attempt"]["ordinal"] = json!(1);
    let repeat_ids = ids(&repeat);
    assert_eq!(first_ids.context, initial.context);
    assert_eq!(first_ids.cell, initial.cell);
    assert_eq!(repeat_ids.context, first_ids.context);
    assert_eq!(repeat_ids.cell, first_ids.cell);
    assert_ne!(first_ids.record, initial.record);
    assert_ne!(repeat_ids.record, first_ids.record);
    repeat["context"]["workload"]["scenario_sha256"] = json!(reference);
    assert_ne!(ids(&repeat).cell, repeat_ids.cell);
}
