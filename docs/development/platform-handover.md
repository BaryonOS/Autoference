# Platform and release specialist handover (track P)

Checkpoint: 2026-12-08. Assigned P02.1. Reconciled base main `84a16e7fc3a5ada14546d15ae71f579dada076e8`; P01.1 is recorded done. Main source software/native/CodeQL runs [48159075912](https://github.com/BaryonOS/Autoference/actions/runs/48159075912), [48159075885](https://github.com/BaryonOS/Autoference/actions/runs/48159075885), [48159075784](https://github.com/BaryonOS/Autoference/actions/runs/48159075784) succeeded. These runs precede this slice.

## P02.1 first software slice

Branch `track-p/p02-1-release-manifest`: deterministic unsigned Linux x86-64 development package manifest, SHA-256 checksum output, source commit and locked input digests, exact manifest comparison and software regression fixtures. The existing Debian extracted-window probe remains intact. The package workflow generates and verifies the metadata in the ephemeral runner, without signing, uploading an artifact or publishing a release. The manifest is not authenticated, does not prove a reproducible build and is not an installed-component SBOM. The developer tool is not a consumer runtime dependency. No private paths are stored in the manifest.

The package and regression checks are proposed; no new-head CI result is asserted here. No physical platform evidence, signing credentials or approval for distribution. Preserve the BaryonOS-exclusive persistent system policy boundary (maintainer direction; ADR-005 proposed in #48).

## Remaining P02.1 work

1. Reconcile package-affecting filters with track F (#51); do not change the merge controller independently. Add package source/helper coverage only with corresponding admission policy.
2. Pin toolchains and build environment, generate a scoped dependency SBOM, and demonstrate independent rebuild equivalence or document nondeterminism explicitly.
3. Design reviewed signed metadata and artifact trust, channel/target binding, replay protection, durable update state, recovery and rollback using Rust-first shared contracts. No live updater, private key or production release until authorized. Add negative signature/replay and install/uninstall preservation fixtures.
4. Use actual current-head CI and protected merge-group evidence in a new append-only assessment. P02.1 remains in progress; the central guard owns acceptance.

P02.2/P02.3 remain dependent on the runtime, qualification, UI and security acceptance gates. P03.1/P03.4/P03.7 require R02.1 and R03.1. P04 adapters require R01.1, R02.1 and P02.1. Physical and activation work additionally requires explicit authorization. Reconcile live main and track ownership before further slices. The shared Essential handover remains untouched to avoid concurrent owner conflicts.
