//! Closed synthetic recommendation wire parser; not a collective identity,
//! signature verifier, or permission to apply a configuration.
use serde_json::Value;

mod receipt;
pub use receipt::{check_fixture_receipt_lookup, check_fixture_submit_receipt, FixtureReceiptLookup};

mod bundle;
pub use bundle::UnverifiedFixtureBundle;

mod signature;
pub use signature::{
    check_fixture_wire, check_fresh_fixture_recommendation, check_manifest_signature, FixtureFreshnessCheck,
    ManifestSignatureCheck,
};

mod local;
pub use local::{
    check_local_fixture_files, lookup_cached_fixture, CachedFixtureAdvice, FixtureCacheMiss,
    LocalFixtureInputError, FixtureCacheScope, MAX_FIXTURE_PAIR_BYTES,
};

pub const SCHEMA: &str = "collective-hosted-fixture-v1";
const RECOMMENDATION_BYTES: usize = 4096;
const FIELDS: [&str; 11] = [
    "schema", "source", "production_eligible", "manifest", "artifact",
    "configuration", "prediction", "lower", "upper", "distance",
    "requires_local_authorization",
];

#[derive(Debug, Clone, PartialEq)]
pub struct FixtureRecommendation {
    pub manifest: String,
    pub artifact: String,
    pub configuration: [f64; 6],
    pub prediction: f64,
    pub lower: f64,
    pub upper: f64,
    pub distance: f64,
}
fn digest(value: &Value) -> Option<String> {
    let text=value.as_str()?;
    (text.len()==64 && text.bytes().all(|c| c.is_ascii_digit()||(b'a'..=b'f').contains(&c)))
        .then(||text.to_owned())
}
fn finite_nonnegative(value: &Value) -> Option<f64> {
    let x=value.as_f64()?;
    (x.is_finite() && x>=0.0).then_some(x)
}
// serde_json validates the complete JSON grammar, but Value silently
// collapses duplicate object keys. On valid JSON every colon outside a
// string is exactly one object member. The parsed tree contains one member
// per distinct decoded key. Equality therefore rejects duplicates at any
// depth, including escape-equivalent keys and overwritten subtrees.
// Call only after the existing wire-size bound; serde_json retains its
// standard nesting limit. This does not reimplement JSON decoding.
pub(crate) fn parse_unique_json(bytes: &[u8]) -> Option<Value> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let (mut inside, mut escaped, mut separators) = (false, false, 0usize);
    for &byte in bytes {
        if inside {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                inside = false;
            }
        } else if byte == b'"' {
            inside = true;
        } else if byte == b':' {
            separators += 1;
        }
    }

    fn members(value: &Value) -> usize {
        match value {
            Value::Object(object) => object.len() + object.values().map(members).sum::<usize>(),
            Value::Array(array) => array.iter().map(members).sum(),
            _ => 0,
        }
    }
    (separators == members(&value)).then_some(value)
}

impl FixtureRecommendation {
    /// Structural fixture-only parsing. Signed bundle verification and fresh
    /// local safety/quality checks are separate prerequisites; this type never
    /// grants execution authority.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len()>RECOMMENDATION_BYTES { return None; }
        let value = parse_unique_json(bytes)?;
        let obj=value.as_object()?;
        if obj.len()!=FIELDS.len()||!FIELDS.iter().all(|k|obj.contains_key(*k))
            || value["schema"].as_str()!=Some(SCHEMA)
            || value["source"].as_str()!=Some("generated_fixture")
            || value["production_eligible"].as_bool()!=Some(false)
            || value["requires_local_authorization"].as_bool()!=Some(true) { return None; }
        let features=value["configuration"].as_array()?;
        if features.len()!=6 { return None; }
        let mut configuration=[0.0;6];
        for (index,v) in features.iter().enumerate() {
            let x=finite_nonnegative(v)?;
            if x>10000.0 {return None;}
            configuration[index]=x;
        }
        let prediction=finite_nonnegative(&value["prediction"])?;
        let lower=finite_nonnegative(&value["lower"])?;
        let upper=finite_nonnegative(&value["upper"])?;
        let distance=finite_nonnegative(&value["distance"])?;
        if lower>prediction||prediction>upper {return None;}
        Some(Self {manifest:digest(&value["manifest"])?,artifact:digest(&value["artifact"])?,
            configuration,prediction,lower,upper,distance})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rejects_nonfixture_and_executable_or_malformed_fields() {
        let good=json!({"schema":SCHEMA,"source":"generated_fixture","production_eligible":false,
          "manifest":"a".repeat(64),"artifact":"b".repeat(64),"configuration":[4,30,15,2,0,1],
          "prediction":10.0,"lower":8.0,"upper":12.0,"distance":0.2,"requires_local_authorization":true});
        assert!(FixtureRecommendation::parse(&serde_json::to_vec(&good).unwrap()).is_some());
        for (field,bad) in [("production_eligible",json!(true)),("requires_local_authorization",json!(false)),
          ("source",json!("empirical")),("command",json!("disallowed")),("manifest",json!("bad")),("lower",json!(11))] {
            let mut altered=good.clone(); altered[field]=bad;
            assert!(FixtureRecommendation::parse(&serde_json::to_vec(&altered).unwrap()).is_none());
        }
    }
    #[test]
    fn rejects_duplicate_keys_without_rejecting_escaped_strings() {
        for valid in [
            r#"{"a":1,"nested":[{"a":2},{"a":3}]}"#,
            r#"{"key:":"value: \" \\","b":{"\u0061":1}}"#,
            r#"[{"a":0},{"a":1}]"#,
        ] {
            assert!(parse_unique_json(valid.as_bytes()).is_some(), "{valid}");
        }
        for invalid in [
            r#"{"a":1,"a":1}"#,
            r#"{"a":{"hidden":1},"a":0}"#,
            r#"{"a":0,"\u0061":1}"#,
            r#"{"nested":[{"a":0,"a":1}]}"#,
            r#"{"a":"unterminated}"#,
            r#"{"a":1} {"b":2}"#,
        ] {
            assert!(parse_unique_json(invalid.as_bytes()).is_none(), "{invalid}");
        }
        let good = json!({"schema":SCHEMA,"source":"generated_fixture","production_eligible":false,
          "manifest":"a".repeat(64),"artifact":"b".repeat(64),"configuration":[4,30,15,2,0,1],
          "prediction":10.0,"lower":8.0,"upper":12.0,"distance":0.2,"requires_local_authorization":true});
        let raw = good.to_string();
        let duplicate = format!(r#"{{"production_eligible":true,{}"#, &raw[1..]);
        assert!(FixtureRecommendation::parse(raw.as_bytes()).is_some());
        assert!(FixtureRecommendation::parse(duplicate.as_bytes()).is_none());
    }
    #[test]
    fn consume_workerd_generated_wire_when_requested() {
        if let Some(path)=std::env::var_os("AUTOFERENCE_FIXTURE_WIRE") {
            let mut file = std::fs::File::open(path).expect("fixture wire output");
            let bytes = local::read_bounded_local_file(&mut file, RECOMMENDATION_BYTES)
                .expect("bounded regular fixture wire output");
            let parsed=FixtureRecommendation::parse(&bytes).expect("valid generated workerd recommendation");
            assert!(parsed.upper>=parsed.prediction);
            assert_eq!(parsed.configuration.len(),6);
        }
    }
}
