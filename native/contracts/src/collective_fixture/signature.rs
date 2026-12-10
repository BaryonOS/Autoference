//! Linux reference authentication of fixture manifest bytes only.
//! Includes a fixture-only signed validity check. No trust provisioning,
//! production eligibility, revocation proof, or execution authority.
use super::{bundle::MAX_SAFE_SECOND, FixtureRecommendation, UnverifiedFixtureBundle};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManifestSignatureCheck {
    Authenticated,
    Refused,
    Unsupported,
}

/// The SPKI must be pinned independently of the untrusted response, for the
/// closed fixture signer only. An authenticated signature is not freshness,
/// compatibility, local authorization, or a verified production recommendation.
pub fn check_manifest_signature(bundle: &UnverifiedFixtureBundle,
    independently_pinned_spki: &str) -> ManifestSignatureCheck {
    #[cfg(target_os = "linux")]
    {
        if reference::verify(bundle.signed_message(), bundle.encoded_signature(), independently_pinned_spki) {
            ManifestSignatureCheck::Authenticated
        } else {
            ManifestSignatureCheck::Refused
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (bundle, independently_pinned_spki);
        ManifestSignatureCheck::Unsupported
    }
}

/// Result of a fixture-only authentication, local request and time check.
/// No result grants execution, local safety/quality qualification, current
/// server eligibility, revocation status, or production trust.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureFreshnessCheck {
    AuthenticatedConsistentWithinWindow,
    Untrusted,
    Unsupported,
    MissingSignedValidity,
    InvalidLocalTime,
    NotYetValid,
    Expired,
    RequestOrPredictionMismatch,
    MalformedRecommendation,
    MalformedBundle,
}

/// Versioned v2 fixture semantics. The time must originate in an independently
/// reliable local clock, never a response, receipt timestamp, or caller's
/// cached old sample. Pass None when no reliable current time is available.
/// Recheck before each use. Cache rollback/revocation is a separate concern.
/// Untimed v1 can authenticate historically but never passes this function.
pub fn check_fresh_fixture_recommendation(
    bundle: &UnverifiedFixtureBundle,
    independently_pinned_spki: &str,
    local_request: &[f64; 6],
    recommendation: &FixtureRecommendation,
    trusted_local_now: Option<u64>,
) -> FixtureFreshnessCheck {
    use FixtureFreshnessCheck::*;
    match check_manifest_signature(bundle, independently_pinned_spki) {
        ManifestSignatureCheck::Refused => return Untrusted,
        ManifestSignatureCheck::Unsupported => return Unsupported,
        ManifestSignatureCheck::Authenticated => {}
    }
    let Some((issued, expires)) = bundle.signed_validity() else {
        return MissingSignedValidity;
    };
    let Some(now) = trusted_local_now.filter(|now| *now <= MAX_SAFE_SECOND) else {
        return InvalidLocalTime;
    };
    if now < issued { return NotYetValid; }
    if now >= expires { return Expired; }
    if !bundle.matches_recommendation_for(local_request, recommendation) {
        return RequestOrPredictionMismatch;
    }
    AuthenticatedConsistentWithinWindow
}

/// Single fail-closed entry point for locally supplied closed-fixture bytes.
/// Both existing bounded parsers must succeed before authentication and time
/// checks. The pin, original request and reliable current time are independent
/// local inputs; neither response controls them. No I/O, network, storage,
/// execution authority or production trust is introduced here.
pub fn check_fixture_wire(
    recommendation_wire: &[u8],
    bundle_wire: &[u8],
    independently_pinned_spki: &str,
    local_request: &[f64; 6],
    trusted_local_now: Option<u64>,
) -> FixtureFreshnessCheck {
    match verify_fixture_wire(
        recommendation_wire,
        bundle_wire,
        independently_pinned_spki,
        local_request,
        trusted_local_now,
    ) {
        Ok(_) => FixtureFreshnessCheck::AuthenticatedConsistentWithinWindow,
        Err(refusal) => refusal,
    }
}

pub(super) fn verify_fixture_wire(
    recommendation_wire: &[u8],
    bundle_wire: &[u8],
    independently_pinned_spki: &str,
    local_request: &[f64; 6],
    trusted_local_now: Option<u64>,
) -> Result<FixtureRecommendation, FixtureFreshnessCheck> {
    let recommendation = FixtureRecommendation::parse(recommendation_wire)
        .ok_or(FixtureFreshnessCheck::MalformedRecommendation)?;
    let bundle = UnverifiedFixtureBundle::parse(bundle_wire)
        .ok_or(FixtureFreshnessCheck::MalformedBundle)?;
    match check_fresh_fixture_recommendation(
        &bundle,
        independently_pinned_spki,
        local_request,
        &recommendation,
        trusted_local_now,
    ) {
        FixtureFreshnessCheck::AuthenticatedConsistentWithinWindow => Ok(recommendation),
        refusal => Err(refusal),
    }
}

#[cfg(target_os = "linux")]
mod reference {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use openssl::{pkey::{Id, PKey}, sign::Verifier};

    fn verify_inner(message: &[u8], signature: &str, spki: &str) -> Option<bool> {
        // Exact Ed25519 SPKI DER is 44 bytes; signature is 64 bytes.
        // Bound before allocation and refuse noncanonical encodings.
        if message.len() > 262_144 || spki.len() != 59 || signature.len() != 86 {
            return None;
        }
        let der = URL_SAFE_NO_PAD.decode(spki).ok()?;
        let sig = URL_SAFE_NO_PAD.decode(signature).ok()?;
        if der.len() != 44 || sig.len() != 64 || URL_SAFE_NO_PAD.encode(&der) != spki
            || URL_SAFE_NO_PAD.encode(&sig) != signature {
            return None;
        }
        let key = PKey::public_key_from_der(&der).ok()?;
        // Reject other algorithms and DER with trailing or alternate encodings.
        if key.id() != Id::ED25519 || key.public_key_to_der().ok()? != der {
            return None;
        }
        let mut verifier = Verifier::new_without_digest(&key).ok()?;
        verifier.verify_oneshot(&sig, message).ok()
    }

    pub(super) fn verify(message: &[u8], signature: &str, spki: &str) -> bool {
        verify_inner(message, signature, spki).unwrap_or(false)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn hex(s: &str) -> Vec<u8> {
            s.as_bytes().chunks_exact(2).map(|p| {
                u8::from_str_radix(std::str::from_utf8(p).unwrap(),16).unwrap()
            }).collect()
        }

        #[test]
        fn rfc8032_public_known_answer_and_negative_vectors() {
            // RFC 8032 §7.1, TEST 1; public key and signature only.
            let raw = hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
            let signature = hex(concat!(
                "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155",
                "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"));
            let key = PKey::public_key_from_raw_bytes(&raw, Id::ED25519).unwrap();
            let pin = URL_SAFE_NO_PAD.encode(key.public_key_to_der().unwrap());
            let encoded = URL_SAFE_NO_PAD.encode(&signature);
            assert!(verify(b"", &encoded, &pin));
            assert!(!verify(b"altered", &encoded, &pin));
            assert!(!verify(b"", &format!("{encoded}="), &pin));
            assert!(!verify(b"", &encoded, &format!("{pin}=")));
            let other = PKey::generate_ed25519().unwrap();
            assert!(!verify(b"", &encoded, &URL_SAFE_NO_PAD.encode(other.public_key_to_der().unwrap())));
            let mut changed = signature;
            changed[0] ^= 1;
            assert!(!verify(b"", &URL_SAFE_NO_PAD.encode(changed), &pin));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PIN: &str = "MCowBQYDK2VwAyEAVdYO1ntTGa_1zVjNh5Ibt082m_RXWI1CcHsDQobH-EQ";
    // Independently produced by Node v22.16.0's local Ed25519 signer, with
    // an ephemeral private key never retained or committed. Synthetic wire,
    // not the actual Workerd export or a production signing key.
    const WIRE: &str = include_str!("fixtures/ed25519-node-vector.json");

    #[test]
    fn checks_signed_synthetic_bundle_against_separate_pin() {
        let bundle = UnverifiedFixtureBundle::parse(WIRE.as_bytes()).unwrap();
        #[cfg(target_os = "linux")]
        {
            assert_eq!(check_manifest_signature(&bundle, PIN), ManifestSignatureCheck::Authenticated);
            // A separately generated fixture key must not authenticate this bundle.
            use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
            use openssl::pkey::PKey;
            let other = PKey::generate_ed25519().unwrap();
            let wrong = URL_SAFE_NO_PAD.encode(other.public_key_to_der().unwrap());
            assert_eq!(check_manifest_signature(&bundle, &wrong), ManifestSignatureCheck::Refused);
            assert_eq!(check_manifest_signature(&bundle, "bad"), ManifestSignatureCheck::Refused);
        }
        #[cfg(not(target_os = "linux"))]
        assert_eq!(check_manifest_signature(&bundle, PIN), ManifestSignatureCheck::Unsupported);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn recomputed_content_digest_does_not_authenticate_modified_manifest() {
        use serde_json::{json, Value};
        use sha2::{Digest, Sha256};
        use std::fmt::Write;
        let mut wire: Value = serde_json::from_str(WIRE).unwrap();
        let envelope = wire["envelope"].as_str().unwrap()
            .replace(&"b".repeat(64), &"e".repeat(64));
        let mut digest = String::new();
        for byte in Sha256::digest(envelope.as_bytes()) {
            write!(digest, "{byte:02x}").unwrap();
        }
        wire["manifest_id"] = json!(digest);
        wire["envelope"] = json!(envelope);
        let altered = UnverifiedFixtureBundle::parse(wire.to_string().as_bytes()).unwrap();
        assert_eq!(check_manifest_signature(&altered, PIN), ManifestSignatureCheck::Refused);
    }
}
