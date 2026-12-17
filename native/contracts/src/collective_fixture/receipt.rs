//! Bounded response matching for the closed synthetic fixture service.
use super::{digest, parse_unique_json};
use serde_json::Value;

const RECEIPT_RESPONSE_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureReceiptLookup {
    Missing,
    MatchesExpected,
}

fn parse_response(wire: &[u8]) -> Option<Value> {
    if wire.len() > RECEIPT_RESPONSE_BYTES {
        return None;
    }
    parse_unique_json(wire)
}

fn matches_receipt(value: &Value, expected: &str) -> bool {
    value.as_str() == Some(expected) && digest(value).is_some()
}

fn fixture_eligibility(value: &Value) -> bool {
    matches!(value.as_str(), Some("fixture" | "repeat" | "review"))
}

/// Match a successful closed fixture submit response against the expected
/// local digest. The wake flag reports a scheduling side effect only.
/// Callers still own transport trust, participation and durable reconciliation.
pub fn check_fixture_submit_receipt(wire: &[u8], expected: &str) -> bool {
    let Some(value) = parse_response(wire) else {
        return false;
    };
    value.as_object().is_some_and(|object| object.len() == 4)
        && matches_receipt(&value["receipt"], expected)
        && fixture_eligibility(&value["eligibility"])
        && value["production_eligible"].as_bool() == Some(false)
        && value["wake"].is_boolean()
}

/// Match a successful closed fixture receipt lookup using the locally
/// expected digest. Missing is an observation, and does not permit a retry.
/// No response in this fixture protocol authenticates a server or a deletion.
pub fn check_fixture_receipt_lookup(wire: &[u8], expected: &str) -> Option<FixtureReceiptLookup> {
    let value = parse_response(wire)?;
    let object = value.as_object()?;
    if object.len() != 1 {
        return None;
    }
    let entry = object.get("receipt")?;
    if entry.is_null() {
        return Some(FixtureReceiptLookup::Missing);
    }
    let entry = entry.as_object()?;
    (entry.len() == 3
        && matches_receipt(entry.get("receipt")?, expected)
        && fixture_eligibility(entry.get("eligibility")?)
        && matches!(
            entry.get("outcome")?.as_str(),
            Some("ok" | "rejected" | "failed" | "interrupted")
        ))
    .then_some(FixtureReceiptLookup::MatchesExpected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collective_fixture_receipts_match_generated_submit_replay_and_lookup() {
        // Captured from closedService using LocalD1 (no queue; wake is false) with one
        // generated row. The expected digest was computed from the request
        // by the JS contract before submission. No claim token is exported.
        let vector: Value =
            serde_json::from_str(include_str!("fixtures/closed-receipt-vector.json")).unwrap();
        let expected = vector["expected"].as_str().unwrap();
        let wire = |field: &str| vector[field].as_str().unwrap().as_bytes();
        assert!(check_fixture_submit_receipt(wire("submit"), expected));
        assert!(check_fixture_submit_receipt(wire("replay"), expected));
        assert_eq!(
            check_fixture_receipt_lookup(wire("lookup"), expected),
            Some(FixtureReceiptLookup::MatchesExpected)
        );
        assert_eq!(
            check_fixture_receipt_lookup(wire("missing"), expected),
            Some(FixtureReceiptLookup::Missing)
        );
        assert!(!check_fixture_submit_receipt(
            wire("submit"),
            &"0".repeat(64)
        ));
        assert_eq!(
            check_fixture_receipt_lookup(wire("lookup"), &"0".repeat(64)),
            None
        );
        assert!(!check_fixture_submit_receipt(wire("lookup"), expected));
        assert_eq!(check_fixture_receipt_lookup(wire("submit"), expected), None);
    }

    #[test]
    fn collective_fixture_receipts_bound_valid_json_at_the_size_limit() {
        let expected = "a".repeat(64);
        let mut wire = br#"{"receipt":null}"#.to_vec();
        wire.resize(RECEIPT_RESPONSE_BYTES, b' ');
        assert_eq!(
            check_fixture_receipt_lookup(&wire, &expected),
            Some(FixtureReceiptLookup::Missing)
        );
        wire.push(b' ');
        assert_eq!(check_fixture_receipt_lookup(&wire, &expected), None);
    }

    #[test]
    fn collective_fixture_receipts_refuse_invalid_response_shapes() {
        let expected = "a".repeat(64);
        let mut submit = json!({
            "receipt": expected, "eligibility": "fixture",
            "production_eligible": true, "wake": false
        });
        assert!(!check_fixture_submit_receipt(
            submit.to_string().as_bytes(),
            &expected
        ));
        submit["production_eligible"] = json!(false);
        submit["command"] = json!("unexpected");
        assert!(!check_fixture_submit_receipt(
            submit.to_string().as_bytes(),
            &expected
        ));
        let unknown_outcome = json!({
            "receipt": {"receipt": expected, "eligibility": "fixture", "outcome": "unknown"}
        });
        assert_eq!(
            check_fixture_receipt_lookup(unknown_outcome.to_string().as_bytes(), &expected),
            None
        );
        for wire in [
            br#"{"receipt":null,"receipt":null}"#.as_slice(),
            br#"{"receipt":{"receipt":"value","receipt":"value","eligibility":"repeat","outcome":"ok"}}"#,
            br#"{"receipt":null,"unexpected":true}"#,
            br#"{"receipt":null"#,
        ] {
            assert_eq!(check_fixture_receipt_lookup(wire, &expected), None);
            assert!(!check_fixture_submit_receipt(wire, &expected));
        }
    }
}
