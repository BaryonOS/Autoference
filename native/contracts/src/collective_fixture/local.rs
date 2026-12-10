//! Read-only, caller-opened local fixture inputs. No path selection, network,
//! storage writes, trust provisioning or production authorization.
use super::{bundle::WIRE_BYTES, check_fixture_wire, FixtureFreshnessCheck, RECOMMENDATION_BYTES};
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
    let recommendation = read_bounded_local_file(recommendation, RECOMMENDATION_BYTES)
        .ok_or(LocalFixtureInputError::RecommendationFile)?;
    let bundle = read_bounded_local_file(bundle, WIRE_BYTES)
        .ok_or(LocalFixtureInputError::BundleFile)?;
    Ok(check_fixture_wire(&recommendation, &bundle,
        independently_pinned_spki, local_request, trusted_local_now))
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
