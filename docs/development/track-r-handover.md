# Track R — persistent specialist handover

Checkpoint: 2026-12-08. Reconciled base main: 84a16e7fc3a5ada14546d15ae71f579dada076e8. Main push native, research and CodeQL workflows succeeded (48159075885, 48159075912, 48159075784); automatic queue push run skipped. No existing track R open PR was found at reconciliation. Main's formal score is 18/100; this owner does not alter it.

## Ownership and active slice

- R02.1: branch track-r/r02-1-owned-workload-fixtures. Domain-neutral AFG1/STOP protocol, bounded immutable monotonic budget and independent owned-leaf process test fixtures. See native/core/src/supervision.rs, native/core/tests/guard_fixture.rs and docs/architecture/essential-owned-workload-supervision.md.
- ADR-005 in PR #48 and ADR-006 in #49 are proposed, not merged at the base. Main still lists R01.1 as the R02.1 prerequisite. Existing workflow permits independently reviewed fixture/interface work; full acceptance remains blocked on the applicable merged dependency. No shared register or other specialist file changed.
- No local compiler or network checkout was available. CI and review remain to be verified; no empirical, physical or production claim. Independent Python guard unchanged. Actual process fixture tests must run in CI before reporting success.

## Exact next action

Submit and verify the current-head R02.1 fixture PR; address own CI/review/conflict feedback without duplicating central queue monitoring. In parallel start the eligible R01.1 pinned runtime adapter contract; then reconcile merged ADR/dependencies and continue R02.1 supervisor ownership/containment as permitted. Coordinate generic supervisor interface with W and platform owners, and shared contracts with F. Do not enable native inference, arbitrary process execution, third-party OS-wide policy enforcement or physical workloads. Future R02.2 must independently enforce resources and telemetry; no claims from these leaf-process fixtures alone.

Source implementation commit: a3342d21579069f6e52c7a74ac5b101f59466871. Append-only source assessment: docs/progress/assessments/2026-12-08-R02.1-owned-workload-fixture-source.json. No current-head CI evidence yet.

## Verified source checkpoint

PR #56 head c175bf8643058b866e6c9b1c58d45f56395e71ab passed native workflow 48164976765 (Ubuntu job 147827273351, Windows 147827273003, macOS 147827273654; logs explicitly confirm both protocol tests and all five named process cases), research/software 48164976527 (including test_checked_in_views_and_assessments, equivalent checker validation; CLI not separately executed), and CodeQL 48164976726. ECC audit comment reports two passes and two neutral, no failures, with check publication unavailable. No unresolved inline review threads at observation. See the append-only R02.1-owned-workload-fixture-ci assessment. No physical or production claim. R01.1 is now open separately in #64; handover in docs/development/track-r-r01.1-handover.md. Next: verify current docs-only head, submit for scoped review, verify #64 and reconcile merged prerequisites. R01.2/R02.2/R03.1 and R06.1 remain blocked until their own merged prerequisites.

## Protected integration and next task (2026-12-08)

- Main 00b1700eab8bfeb9072b645ca5e191089775372a includes ADR-005/006, decentralized workflow #67, #56 (merge 15ee015e574abef7e589d760f13c18a6f16e8570), and #64 (merge 13f32268b06a12cd520eb720a4e2e1ef22482520). Both exact heads passed all required PR checks, actual timeline queue events and merge confirmed. #56 merge-group native 48167652047, research 48167651894, CodeQL 48167652035 succeeded; narrow R02.1 done proposal recorded, not production isolation. #64 merge-group native 48167997577/research 48167997887 succeeded; expanded CodeQL 48167997624 Rust SARIF upload failed because temporary queue ref no longer existed after merge. Keep R01.1 in progress pending fresh scan reconciliation; no claim of aggregate CodeQL success. Do not change S/F-owned CI policy; coordinate the observed issue.
- R01.2 branch track-r/r01-2-owned-runtime-readiness: fake fixed executable identity observation, private fixed readiness frame, child-held loopback listener, bounded peer proof and discarded log count, owned cleanup. Reuses R01.1 and common fixture OwnedChild; no production launch or inference. Separate reviewed fixture slice permitted by merged workflow; no fabricated completion of dependencies. No local cargo/rustc/gh, GitHub DNS unavailable; CI is required. No other eligible unstarted R task: H03.1 and H05.1 not accepted; R03.1 waits for R01.2. Exact next action: verify and review current-head R01.2 PR, reconcile expanded CodeQL on main/current PR and protected queue, record merged evidence, then separately reconcile task states without changing shared register concurrently. No physical or production claim.

R01.2 source implementation commit: 480f3c9bf28249e15dfdc42c654a248e71b366bd; append-only source assessment: docs/progress/assessments/2026-12-08-R01.2-owned-readiness-source.json. Current-head CI and actual queue admission not yet verified.
