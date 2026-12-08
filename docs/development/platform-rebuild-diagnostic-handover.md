# Platform rebuild diagnostic checkpoint (track P)

2026-12-08. P02.1 remains in progress under the current rubric. Observed base main `4219af4db130222be15d75112047614cb745948f`. This companion handover is separate from the primary handover edited by pending #92 and the release-trust checkpoint edited by pending #90.

## Reconciled owned PRs

- #63 merged at `15909370a48d52fc8700a69264aee6ede1e8a7d7`; initial package failure and incorrect integrated manifest source were subsequently corrected by #79. #69 merged at `00b1700eab8bfeb9072b645ca5e191089775372a`; retain the prior handover's failed merge-group Rust CodeQL upload caveat. #79 merged at `2b446fe030f874dcfca6edba284d4151ce264c7c`; its actual Debian package and isolated unprivileged preservation probe passed on head `88e201f7dd4b2dcbf1798ff34d8e6fd9303b0d81`. Current main still contains lifecycle blob `a1da83cb32471ed873ec6ec67632c954a349d46f`. Do not infer formal P02.1 acceptance.
- [#90](https://github.com/BaryonOS/Autoference/pull/90), head `10eaa8d456a3b24eaeef8aaab3a487addb790856`: 11 successful check runs, including software [48171094249](https://github.com/BaryonOS/Autoference/actions/runs/48171094249), native [48171094095](https://github.com/BaryonOS/Autoference/actions/runs/48171094095), CodeQL [48171094112](https://github.com/BaryonOS/Autoference/actions/runs/48171094112) and applicable staging [48171094078](https://github.com/BaryonOS/Autoference/actions/runs/48171094078). Ready-for-review timeline event 38681263923 at 22:13:21Z. No unresolved threads at observation. No queue event, auto-merge or merge observed. No shared native signature provider or durable trust state yet.
- [#92](https://github.com/BaryonOS/Autoference/pull/92), head `be122c6600bf9e2f1941ee8d85b5e1a2513eef3f`: 13 successful check runs including [48171862196](https://github.com/BaryonOS/Autoference/actions/runs/48171862196) (three platform package jobs), [48171861818](https://github.com/BaryonOS/Autoference/actions/runs/48171861818), [48171862014](https://github.com/BaryonOS/Autoference/actions/runs/48171862014) and [48171862200](https://github.com/BaryonOS/Autoference/actions/runs/48171862200). Actual repeat result: package_byte_equal false; package, control tar, data tar and executable digests all differed. Preserve the negative result. Ready-for-review timeline event 38681267814 at 22:13:24Z. No unresolved threads at observation. No queue event, auto-merge or merge observed. Both PRs have owner verification comments recording evidence.
- #94 is S-owned cross-track security coordination; do not edit or enqueue as P.

## Independent diagnostic slice

The Python tool is development-only, not shipped in the Rust application. It compares two already-produced, trusted, uncompressed control or data tar streams. It reuses the existing package layout audit, refuses unsupported types, caps archive and declared content at 128 MiB and members at 1024, hashes exact archive and member bytes, detects order, metadata and content differences, and reports unexplained raw differences without claiming a cause. No extraction to disk, installation, execution, archive normalization, publication or raw extended-header disclosure. It is not a general untrusted archive sandbox.

Local software fixture evidence: Python 3.13.5, seven tests passed (0.014 s), exact local Git blobs d3239d96fb8bb0fa461d8c66ed68722f0987d6fe and ce60a3646894cec8d68bf63d5acca84ff469d890, using lifecycle blob a1da83cb32471ed873ec6ec67632c954a349d46f. Confirm committed blobs and exact-head CI before queue admission. No real rebuilt archive pair was available; no nondeterminism cause proven.

After #92 integrates, preserve both raw build results locally in the ephemeral package job, obtain uncompressed streams using dpkg-deb --ctrl-tarfile and --fsys-tarfile, and run from repository root:

```sh
python3 -m tools.essential_package_rebuild_diff first-control.tar second-control.tar --control
python3 -m tools.essential_package_rebuild_diff first-data.tar second-data.tar
```

Record diagnostics alongside original digests, then address measured causes in a separate reviewed slice. Do not edit the outstanding #92 workflow concurrently or pretend identical bytes were achieved. Coordinate package helper/path parity with F.

## Integration and blockers

Active main ruleset 29033982 requires the nine named native, software and CodeQL contexts, resolved threads and protected squash queue; no bypass actors. Existing automatic controller's observed run 48174418033 was skipped. Direct authenticated head-bound enqueue is not exposed by the current GitHub connector, and local gh is absent. Connector auto-merge lacks an expected-head argument; it is not equivalent to verified admission and is not used to circumvent the checked-in policy. Recheck exact heads, current rules, review, applicable workflow runs, actual queue entry and integration commit when a supported admission path exists. No persistent watcher created. 

Next executable work: verify this independent diagnostic's CI; integrate #90 and #92 through the protected queue when supported; coordinate L/C/M/F shared signature verification and durable replay/rollback contract; diagnose actual rebuild discrepancies after #92, pin remaining inputs, bind final artifact/SBOM, and qualify installation preservation. P03/P04 remain blocked by R01.1/R02.1/R03.1 and/or P02.1; physical P02.2 and official P02.3 remain blocked by their specific runtime, qualification, UI, participation, security and authorization gates. No scoring, physical workloads, production keys, live service or third-party OS-wide policy enforcement.
