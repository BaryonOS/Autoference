//! Read-only, caller-opened local fixture inputs. No path selection, network,
//! storage writes, trust provisioning or production authorization.
use super::{
    bundle::WIRE_BYTES, check_fixture_wire, signature::verify_fixture_wire, FixtureFreshnessCheck,
    FixtureRecommendation, RECOMMENDATION_BYTES,
};
use std::fs::File;
use std::io::{Read, Seek};

/// A local input was unavailable, non-regular, oversized or not at offset zero.
/// Malformed bytes from an otherwise admissible input retain the wire verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalFixtureInputError {
    RecommendationFile,
    BundleFile,
}

/// Read at most the wire limit plus a single overflow-detection byte.
/// Require a regular file at offset zero; a metadata check alone cannot
/// enforce the limit if another writer grows the file during the read.
pub(super) fn read_bounded_local_file(file: &mut File, limit: usize) -> Option<Vec<u8>> {
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > limit as u64
        || file.stream_position().ok()? != 0
    {
        return None;
    }
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

/// Compose bounded read-only local file input with the existing raw fixture
/// gate. The caller opens the two fixture files and supplies an independent
/// pin, original request and reliable time. This function consumes each
/// file's current stream from offset zero and does not reopen paths or grant
/// execution, compatibility, cache, revocation or production authority.
pub fn check_local_fixture_files(
    recommendation: &mut File,
    bundle: &mut File,
    independently_pinned_spki: &str,
    local_request: &[f64; 6],
    trusted_local_now: Option<u64>,
) -> Result<FixtureFreshnessCheck, LocalFixtureInputError> {
    let (recommendation, bundle) = read_fixture_pair(recommendation, bundle)?;
    Ok(check_fixture_wire(&recommendation, &bundle,
        independently_pinned_spki, local_request, trusted_local_now))
}

fn read_fixture_pair(
    recommendation: &mut File,
    bundle: &mut File,
) -> Result<(Vec<u8>, Vec<u8>), LocalFixtureInputError> {
    let recommendation = read_bounded_local_file(recommendation, RECOMMENDATION_BYTES)
        .ok_or(LocalFixtureInputError::RecommendationFile)?;
    let bundle = read_bounded_local_file(bundle, WIRE_BYTES)
        .ok_or(LocalFixtureInputError::BundleFile)?;
    Ok((recommendation, bundle))
}

#[derive(Debug, PartialEq)]
pub struct CachedFixtureAdvice(FixtureRecommendation);

impl CachedFixtureAdvice {
    /// Synthetic prediction for the checked request. Valid only for this lookup.
    pub fn recommendation(&self) -> &FixtureRecommendation {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureCacheMiss {
    Unavailable,
    NoAllowedManifest,
    ManifestChanged,
    LocalInput(LocalFixtureInputError),
    Refused(FixtureFreshnessCheck),
}

/// Revalidate one persisted fixture entry from newly opened files. The native
/// caller supplies the currently allowed manifest independently of the cache;
/// clearing it invalidates a prior entry even while its signature is fresh.
/// Missing files or any refusal leave the caller on its local search path.
/// This lookup never writes or grants compatibility, qualification or authority.
pub fn lookup_cached_fixture(
    files: Option<(&mut File, &mut File)>,
    allowed_manifest: Option<&str>,
    independently_pinned_spki: &str,
    local_request: &[f64; 6],
    trusted_local_now: Option<u64>,
) -> Result<CachedFixtureAdvice, FixtureCacheMiss> {
    let allowed_manifest = allowed_manifest.ok_or(FixtureCacheMiss::NoAllowedManifest)?;
    let (recommendation, bundle) = files.ok_or(FixtureCacheMiss::Unavailable)?;
    let (recommendation, bundle) =
        read_fixture_pair(recommendation, bundle).map_err(FixtureCacheMiss::LocalInput)?;
    FixtureCacheScope {
        allowed_manifest,
        independently_pinned_spki,
        local_request,
        trusted_local_now,
    }
    .verify(&recommendation, &bundle)
}

/// Independent native policy for a closed fixture cache lookup or publication.
pub struct FixtureCacheScope<'a> {
    pub allowed_manifest: &'a str,
    pub independently_pinned_spki: &'a str,
    pub local_request: &'a [f64; 6],
    pub trusted_local_now: Option<u64>,
}

/// Byte limits in recommendation, bundle order.
pub const MAX_FIXTURE_PAIR_BYTES: (usize, usize) = (RECOMMENDATION_BYTES, WIRE_BYTES);

impl FixtureCacheScope<'_> {
    /// Verify a bounded pair loaded from caller-owned storage.
    pub fn verify(
        &self,
        recommendation: &[u8],
        bundle: &[u8],
    ) -> Result<CachedFixtureAdvice, FixtureCacheMiss> {
        let advice = verify_fixture_wire(
            recommendation,
            bundle,
            self.independently_pinned_spki,
            self.local_request,
            self.trusted_local_now,
        )
        .map_err(FixtureCacheMiss::Refused)?;
        if advice.manifest != self.allowed_manifest {
            return Err(FixtureCacheMiss::ManifestChanged);
        }
        Ok(CachedFixtureAdvice(advice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::io::SeekFrom;

    fn vector() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("src/collective_fixture/fixtures/ed25519-node-vector.json")
    }

    #[test]
    fn lookup_without_cached_inputs_or_manifest_falls_back() {
        assert_eq!(
            lookup_cached_fixture(None, Some(&"0".repeat(64)), "", &[0.0; 6], Some(0)),
            Err(FixtureCacheMiss::Unavailable)
        );
        let mut recommendation = File::open(vector()).unwrap();
        let mut bundle = File::open(vector()).unwrap();
        assert_eq!(
            lookup_cached_fixture(
                Some((&mut recommendation, &mut bundle)),
                None,
                "",
                &[0.0; 6],
                Some(0),
            ),
            Err(FixtureCacheMiss::NoAllowedManifest)
        );
        assert_eq!(recommendation.stream_position().unwrap(), 0);
        assert_eq!(bundle.stream_position().unwrap(), 0);
    }

    #[test]
    fn bounded_regular_file_refuses_oversize_and_noninitial_position() {
        let path = vector();
        let mut file = File::open(&path).unwrap();
        let len = usize::try_from(file.metadata().unwrap().len()).unwrap();
        assert!(len > 0);
        let expected = include_bytes!("fixtures/ed25519-node-vector.json");
        assert_eq!(read_bounded_local_file(&mut file, len).unwrap().as_slice(), expected.as_slice());
        assert!(read_bounded_local_file(&mut file, len).is_none());
        file.seek(SeekFrom::Start(0)).unwrap();
        assert!(read_bounded_local_file(&mut file, len - 1).is_none());
        assert_eq!(file.stream_position().unwrap(), 0);
        file.seek(SeekFrom::Start(1)).unwrap();
        assert!(read_bounded_local_file(&mut file, len).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn nonregular_file_is_refused_before_read() {
        let path = vector();
        let mut directory = File::open(path.parent().unwrap()).unwrap();
        assert!(read_bounded_local_file(&mut directory, WIRE_BYTES).is_none());
    }
}
