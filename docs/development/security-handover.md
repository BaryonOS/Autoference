# Track S — persistent handover

Checkpoint: 2026-12-08. Owner: assigned track S specialist. Reconcile live main, PR heads, CI and assessments before every slice. Preserve AGENTS.md, ADR-002/003/004, CR-001 and the maintainer's BaryonOS-exclusive persistent system policy boundary; ADR-005 is pending protected integration at this checkpoint.

## Observed baseline

Main `84a16e7fc3a5ada14546d15ae71f579dada076e8`; F02.1 (#31), C01.1 (#33) and F03.1 (#30) are merged and marked done. Main push checks: software [48159075912](https://github.com/BaryonOS/Autoference/actions/runs/48159075912), native [48159075885](https://github.com/BaryonOS/Autoference/actions/runs/48159075885), CodeQL [48159075784](https://github.com/BaryonOS/Autoference/actions/runs/48159075784) succeeded. Open #48/#49 concern scope; #51 owns queue/CI path-filter consistency. No existing S01.1 PR/branch found at inspection. No direct main edits or formal score changes.

## S01.1

Source-bound [threat and data-purpose inventory](../architecture/security-threat-and-data-inventory.md) records trust boundaries, threats, source links, data-purpose classification, residual risks and owners. This is a documentation slice for protected review, not independent review or a field-level approved schema. Branch: `security/s01-1-threat-inventory`. Read back its PR and exact-head checks before asserting completion; merge-group/acceptance belong to central guard. No local full checkout available; local software/physical/live tests not run. The existing progress check is required; report actual results only.

## Next eligible work

S02.1 (F03.1 done): inspect actual CodeQL and workflow policy, coordinate any overlap with #51, implement language/dependency controls and bounded fuzz strategy without replacing protected checks; submit separate small PR. S01.2 awaits merged/verified S01.1 and C02.1. S02.2 awaits S02.1/R05.2/M04.3/C05.2/L04.1 and independent review. S03.1 awaits S01.2 and independent legal/privacy/ethical/rights review; S03.2 additionally depends on S02.2/L03.1. S04.1 awaits S01.2/C05.1/S02.1; S04.2 awaits S04.1/S03.2/C06.3/P02.2 and authorized incident exercise. Reconcile any revised task graph from #48 before starting the next task. No production, external service, legal, signing or physical-test authorization inferred.
