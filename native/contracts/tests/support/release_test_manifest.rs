//! Structural release-test contract, compiled by the integration test only.
//! Unverified metadata and byte matches are not authorization to install.
use crate::canonical_json;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, Read};

pub const DOMAIN: &[u8] = b"autoference:essential:release-test:v1\0";
const MAX_MANIFEST: usize = 4096;
const MAX_ARTIFACT: u64 = 64 * 1024 * 1024;
const MAX_LIFETIME: u64 = 7 * 24 * 60 * 60;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownTime,
    NotYetValid,
    Expired,
    Replay,
}

/// A structurally valid but unauthenticated development-test manifest.
pub struct UnverifiedReleaseManifest {
    canonical: Vec<u8>,
    artifact_sha256: [u8; 32],
    artifact_size_bytes: u64,
    sequence: u64,
    issued_at: u64,
    expires_at: u64,
}

fn lower_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn sha256(value: &str) -> Option<[u8; 32]> {
    if !lower_hex(value, 64) { return None; }
    let mut result = [0; 32];
    for (i, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[2*i..2*i+2], 16).ok()?;
    }
    Some(result)
}

fn version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| {
        !p.is_empty() && p.len() <= 10 && p.bytes().all(|b| b.is_ascii_digit())
            && (p.len() == 1 || !p.starts_with('0')) && p.parse::<u32>().is_ok()
    })
}

fn positive(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| *n > 0 && *n <= i64::MAX as u64)
}

impl UnverifiedReleaseManifest {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_MANIFEST { return None; }
        let value: Value = serde_json::from_slice(bytes).ok()?;
        // Exact canonical input rejects duplicate keys, alternate encodings,
        // whitespace and trailing bytes, even if a generic parser accepts them.
        if canonical_json(&value)?.as_bytes() != bytes { return None; }
        let object = value.as_object()?;
        if object.len() != 11
            || value.get("schema")?.as_str()? != "autoference-essential-release-test-v1"
            || value.get("channel")?.as_str()? != "development-test"
            || value.get("package")?.as_str()? != "autoference-essential"
            || value.get("target")?.as_str()? != "x86_64-unknown-linux-gnu"
            || !version(value.get("version")?.as_str()?)
            || !lower_hex(value.get("source_commit")?.as_str()?, 40)
        { return None; }
        let artifact_sha256 = sha256(value.get("artifact_sha256")?.as_str()?)?;
        let artifact_size_bytes = positive(value.get("artifact_size_bytes")?)?;
        if artifact_size_bytes > MAX_ARTIFACT { return None; }
        let sequence = positive(value.get("sequence")?)?;
        let issued_at = positive(value.get("issued_at")?)?;
        let expires_at = positive(value.get("expires_at")?)?;
        let lifetime = expires_at.checked_sub(issued_at)?;
        if lifetime == 0 || lifetime > MAX_LIFETIME { return None; }
        Some(Self { canonical: bytes.to_vec(), artifact_sha256, artifact_size_bytes,
            sequence, issued_at, expires_at })
    }

    pub fn signing_message(&self) -> Vec<u8> {
        let mut message = DOMAIN.to_vec();
        message.extend_from_slice(&self.canonical);
        message
    }

    /// Structural preflight only. The caller must independently verify a
    /// trusted signature, time and durable high-water mark. No state changes.
    pub fn preflight_unverified(&self, trusted_now: u64, durable_high_water: u64) -> Result<(), Refusal> {
        if trusted_now == 0 { return Err(Refusal::UnknownTime); }
        if trusted_now < self.issued_at { return Err(Refusal::NotYetValid); }
        if trusted_now >= self.expires_at { return Err(Refusal::Expired); }
        if self.sequence <= durable_high_water { return Err(Refusal::Replay); }
        Ok(())
    }

    /// Check exactly the declared number of bytes and SHA-256, consuming at
    /// most one extra byte. Does not authenticate metadata, a path or a handle
    /// beyond this read, and cannot grant installation authority.
    pub fn artifact_matches<R: Read>(&self, reader: R) -> io::Result<bool> {
        let mut bounded = reader.take(self.artifact_size_bytes + 1);
        let mut buffer = [0u8; 16 * 1024];
        let mut digest = Sha256::new();
        let mut count = 0u64;
        loop {
            let n = bounded.read(&mut buffer)?;
            if n == 0 { break; }
            count += n as u64;
            if count > self.artifact_size_bytes { return Ok(false); }
            digest.update(&buffer[..n]);
        }
        Ok(count == self.artifact_size_bytes && digest.finalize()[..] == self.artifact_sha256[..])
    }
}
