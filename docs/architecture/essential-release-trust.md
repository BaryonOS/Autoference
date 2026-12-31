# Essential release trust: development-test contract

P02.1, software-only, 2026-12-08. This is a proposed fixture contract, not a production update format, trusted key, signed release, installer or privileged executor. The native structural checker is compiled by the integration test only. It reuses the shared integer-only canonical JSON and SHA-256 implementation; no dependency or lockfile change and no independently implemented Ed25519 provider.

## Test envelope and limits

Exactly eleven canonical JSON fields: schema, channel, package, target, version, source_commit, artifact_sha256, artifact_size_bytes, sequence, issued_at, expires_at. Require the exact canonical byte representation (reject duplicate keys, floats and alternative encodings); fixed development-test channel, Essential package and Linux x86-64 target. Bounds: 4096 manifest bytes, 64 MiB fixture artifact, positive sequence and timestamps up to signed 64-bit max, expiry after issue and at most seven days later. These are deliberately narrow fixture limits, not product policy. Version is three non-leading-zero unsigned 32-bit components. Sequence, not version, determines replay eligibility.

Detached Ed25519 signs the exact bytes prefixed by ASCII autoference:essential:release-test:v1 followed by one NUL byte. The public fixture key is never a trust root and no production verifier may accept this schema or channel. The independent Python/OpenSSL test checks known canonical bytes and digest, positive signature, altered signature, changed manifest sequence, wrong domain and missing domain. The test private key was generated temporarily and discarded; no credentials were committed.

The Rust preflight only checks structural validity, independently supplied time, an independently supplied high-water mark and bounded streaming artifact bytes. It cannot verify signatures, establish a trusted clock, authenticate durable state, bind a file handle to installation, activate, schedule or grant authority. Unknown or invalid time, expired or future metadata, non-increasing sequence, wrong scope, size/hash mismatch and read failure refuse or error.

## Future integration gates

Coordinate one reviewed portable signature verifier and locked dependencies with L/C/M/F (see #68 and #51); avoid a parallel crypto provider. Production trust roots, revocation/rotation, authenticated metadata, channel/target-specific durable monotonic state, crash-safe staged install and recovery require a separate reviewed contract and negative tests. The durable state and the high-water mark in this section and the one above belong to this fixture and to an updater that works by itself. For checking a download by hand, the [proposed rules](essential-release-contract.md) of 31 December 2026 use neither, and say why. Explicit authorized rollback to a previously qualified installed version must never decrease the replay high-water mark. Do not equate replay preflight with rollback implementation. Bind actual build provenance and SBOM to signed production artifacts only after approval. No network, updater, autostart, daemon, host policy or activation in this slice. ADR-005/006 and qualified-incumbent constraints remain unchanged.

### Production signatures need ML-DSA

On 30 December 2026 [NIST and NSA](https://www.nist.gov/news-events/news/2026/12/usg-follow-joint-statement-post-quantum-cryptography) asked to replace Ed25519 and P-256 quickly. [NIST](https://csrc.nist.gov/projects/crypto-transitions/timelines) disallows new signatures with Ed25519 alone after 31 December 2027. Therefore:

- A production release, update or result bundle must carry an ML-DSA-65 signature. Ed25519 may stand beside it; then both must verify. No verifier accepts Ed25519 alone or falls back to it.
- The Ed25519 fixtures here and in the [collective closed loop](collective-closed-loop.md) stay test-only and never become a trust root.
- The signatures that Windows and macOS require on installers follow those platforms, and build attestations follow their service. They come on top of this rule and do not replace it.

No production format or key existed on 31 December 2026, so nothing needs migration. `native/release-trust` verifies ML-DSA-65; the app does not use it yet, because no release is signed.

A test vector exists: `release-test-mldsa65-v1.json` signs the manifest of the Ed25519 vector with ML-DSA-65 under its own domain, `autoference:essential:release-test:mldsa65:v1` and one NUL byte. The private key was made in memory and thrown away. The Python test accepts it and refuses a changed or shortened signature, a changed manifest, the Ed25519 domain, another key, and an Ed25519 signature or key in its place. It needs OpenSSL 3.5 or newer and is skipped without it. The hosted Ubuntu 24.04 check skips it and proves only the sizes; the refusals ran locally with OpenSSL 4.1.1.

#### Verifier

`verify` in `native/release-trust/src/lib.rs` takes a raw public key of 1,952 bytes, a domain, a message and a signature of 3,309 bytes. It checks the signature over the domain, one NUL byte and the message. It holds no key and decides nothing about trust, time, version or installation. It uses `aws-lc-rs` 1.20.0, locked to that version. This crate and its C part `aws-lc-sys` 0.48.0 were chosen over:

| Library | Why not |
|---|---|
| `ml-dsa` 0.1.3 | its authors say it was never audited |
| `libcrux-ml-dsa` 0.0.13 | early version, interface may change |
| system OpenSSL | not present on Windows and macOS; Ubuntu 24.04 has 3.0, without ML-DSA |

What is established about `aws-lc-rs` 1.20.0, from its source and [documentation](https://docs.rs/aws-lc-rs/1.20.0/aws_lc_rs/signature/constant.ML_DSA_65.html):

- `signature::ML_DSA_65` is in the stable interface. The copy under `unstable` has been marked as old since 1.18.0.
- The call that takes an ML-DSA *context* (`PqdsaVerifier::verify_with_context`) still needs the feature `unstable`. It is not used. The domain in front of the message separates purposes instead, and a signature that was made with a context is refused.
- This build uses the ordinary library, not the FIPS module. **It is not covered by a FIPS validation**, and none is claimed. The separate FIPS package needs CMake and Go to build.
- `.cargo/config.toml` lets the build take the locked source, also when another AWS-LC is installed. It works for a build that starts inside this repository.
- It needs a C compiler, as the bundled SQLite already does. On Windows for x86-64 it uses the assembler NASM when it finds one, as on the hosted computers that build our packages (2.16.01, part of Strawberry Perl on 31 December 2026). Without it, the build takes the 26 assembled object files in the package. The makers say that their checks rebuild and compare those files; we did not repeat that.
- Cost, measured on 31 December 2026: a build from nothing takes 35 to 78 seconds longer on the hosted computers. The app does not contain the library yet. In a trial package that did, the Windows package grew from 6.4 to 7.0 MB, the Linux package from 6.8 to 7.8 MB and the macOS archive from 4.9 to 5.8 MB.
- It is a second cryptographic library. The catalogue and model downloads use the TLS of the system (OpenSSL on Linux, Schannel on Windows, Security framework on macOS). It does not replace that, and the Ed25519 fixtures keep using OpenSSL on Linux.

Before the app or an update uses this check:

1. The key signs releases only, and nothing without a domain in front. Otherwise a signature over other bytes could count as one over a release.
2. Look again at the [RustSec list](https://rustsec.org/packages/aws-lc-sys.html) for `aws-lc-sys` and `aws-lc-rs`, and at newer versions. On 31 December 2026 it had five entries for `aws-lc-sys`, none about ML-DSA.
3. Which key to trust, how to replace or withdraw it, the version, the time, and going back to an older release are not decided here. Each needs its own design and its own independent reading.

`tests/test_essential_release_verifier.py` refuses the features `unstable` and `fips`, another file that uses the library, and any name for making keys or signing.

## Evidence

Local OpenSSL 3.5.5 and Python unittest: four fixture tests passed for source blobs 7b6bb6f466a56d2f16e602b74cfc2b97551bedc4 (test) and d9c4ea18358b5316be0c8e4b788e1f3a1deb52ed (vector). No local Rust toolchain; six proposed native integration tests require actual current-head CI. Independent verification, physical and production evidence remain absent.
