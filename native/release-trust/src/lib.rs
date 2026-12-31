//! Checks the ML-DSA-65 signature (FIPS 204) of a release. It only verifies: no key is
//! made, kept or trusted here. See docs/architecture/essential-release-trust.md.
#![forbid(unsafe_code)]
use aws_lc_rs::signature::{UnparsedPublicKey, ML_DSA_65};

pub const PUBLIC_KEY_BYTES: usize = 1952;
pub const SIGNATURE_BYTES: usize = 3309;

/// The signature is not valid for exactly this key, domain and message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

/// Signed are the bytes of `domain`, one NUL and `message`, with an empty context. The domain
/// says what a signature is for, so that one for another purpose is refused.
pub fn verify(public_key: &[u8], domain: &str, message: &[u8], signature: &[u8]) -> Result<(), Refused> {
    verify_bytes(public_key, &signed_bytes(domain, message)?, signature)
}

fn signed_bytes(domain: &str, message: &[u8]) -> Result<Vec<u8>, Refused> {
    // With a NUL in it, another domain and message could give the same bytes.
    if domain.is_empty() || domain.contains('\0') { return Err(Refused); }
    Ok([domain.as_bytes(), b"\0", message].concat())
}

fn verify_bytes(public_key: &[u8], signed: &[u8], signature: &[u8]) -> Result<(), Refused> {
    // The library also takes a key with a header; one form is enough.
    if public_key.len() != PUBLIC_KEY_BYTES || signature.len() != SIGNATURE_BYTES { return Err(Refused); }
    UnparsedPublicKey::new(&ML_DSA_65, public_key).verify(signed, signature).map_err(|_| Refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn bytes(value: &Value) -> Vec<u8> {
        let hex = value.as_str().unwrap();
        assert!(hex.len() % 2 == 0);
        (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
    }

    #[test]
    fn official_vectors_give_the_official_answer() {
        let set: Value = serde_json::from_str(include_str!("../vectors/ml-dsa-65.json")).unwrap();
        let (mut valid, mut invalid, mut context) = (0, 0, 0);
        for case in set["cases"].as_array().unwrap() {
            let answer = verify_bytes(&bytes(&case["public_key"]), &bytes(&case["message"]), &bytes(&case["signature"]));
            // This interface has no context, so a signature made with one is refused, also a valid one.
            let with_context = case["context"] != "";
            let expected = case["valid"] == true && !with_context;
            assert_eq!(answer.is_ok(), expected, "{} {}", case["source"], case["id"]);
            if expected { valid += 1 } else if case["valid"] == true { context += 1 } else { invalid += 1 }
        }
        assert_eq!((valid, invalid, context), (7, 15, 4));
    }

    const DOMAIN: &str = "autoference:essential:release-test:mldsa65:v1";

    fn read(name: &str) -> Value {
        serde_json::from_slice(&std::fs::read(format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/tests/fixtures/{}"), name)).unwrap()).unwrap()
    }

    /// The public key, the signed manifest and its signature, made with another library.
    fn release() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let (own, manifest) = (read("release-test-mldsa65-v1.json"), read("release-test-v1.json"));
        let message = manifest["manifest"].as_str().unwrap().as_bytes().to_vec();
        let key = der(own["public_key_pem"].as_str().unwrap());
        (key[key.len() - PUBLIC_KEY_BYTES..].to_vec(), message, bytes(&own["signature_hex"]))
    }

    /// The key with its header, as other programs write it.
    fn der(pem: &str) -> Vec<u8> {
        const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let (mut held, mut bits, mut der) = (0u32, 0, vec![]);
        for sign in pem.lines().filter(|line| !line.starts_with('-')).flat_map(str::bytes).filter(|sign| *sign != b'=') {
            held = held << 6 | SET.iter().position(|known| *known == sign).unwrap() as u32;
            bits += 6;
            if bits >= 8 { bits -= 8; der.push((held >> bits) as u8); held &= (1 << bits) - 1; }
        }
        der
    }

    #[test]
    fn every_changed_part_of_a_release_is_refused() {
        let (key, message, signature) = release();
        assert_eq!(verify(&key, DOMAIN, &message, &signature), Ok(()));
        let changed = |whole: &[u8], at: usize| { let mut other = whole.to_vec(); other[at] ^= 1; other };
        for at in 0..message.len() { assert_eq!(verify(&key, DOMAIN, &changed(&message, at), &signature), Err(Refused), "message {at}"); }
        for at in 0..SIGNATURE_BYTES { assert_eq!(verify(&key, DOMAIN, &message, &changed(&signature, at)), Err(Refused), "signature {at}"); }
        for at in 0..PUBLIC_KEY_BYTES { assert_eq!(verify(&changed(&key, at), DOMAIN, &message, &signature), Err(Refused), "key {at}"); }
        for domain in ["", "autoference:essential:release-test:v1", "autoference:essential:release-test:mldsa65:v2", "autoference:essential:release-test:mldsa65:v1\0"] {
            assert_eq!(verify(&key, domain, &message, &signature), Err(Refused), "{domain:?}");
        }
    }

    #[test]
    fn one_domain_and_message_give_the_signed_bytes() {
        assert_eq!(signed_bytes("a", b"b\0c"), Ok(b"a\0b\0c".to_vec()));
        assert_eq!(signed_bytes("a\0b", b"c"), Err(Refused));
        assert_eq!(signed_bytes("", b"c"), Err(Refused));
    }

    #[test]
    fn every_other_length_is_refused() {
        let (key, message, signature) = release();
        // The library takes this form of the same key.
        let with_header = der(read("release-test-mldsa65-v1.json")["public_key_pem"].as_str().unwrap());
        assert!(with_header.ends_with(&key) && with_header.len() == PUBLIC_KEY_BYTES + 22);
        assert_eq!(verify(&with_header, DOMAIN, &message, &signature), Err(Refused));
        for (part, whole) in [("key", &key), ("signature", &signature), ("message", &message)] {
            let longer = |by: usize| [&whole[..], &vec![0; by]].concat();
            for other in [vec![], whole[1..].to_vec(), whole[..whole.len() - 1].to_vec(), longer(1), longer(22), whole.repeat(2)] {
                let (key, message, signature) = match part {
                    "key" => (&other, &message, &signature),
                    "signature" => (&key, &message, &other),
                    _ => (&key, &other, &signature),
                };
                assert_eq!(verify(key, DOMAIN, message, signature), Err(Refused), "{part} {}", other.len());
            }
        }
    }
}
