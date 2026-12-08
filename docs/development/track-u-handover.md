# Track U — presentation handover

Checkpoint: 2026-12-08. Owner: track U. Base inspected: `84a16e7fc3a5ada14546d15ae71f579dada076e8` (protected main; native, software and CodeQL push workflows succeeded). Reconcile live main and current PR heads before resuming.

## U02.1 — guided onboarding (implementation slice, not accepted)

- Reuse the native `essential-requirements-v1` finite-choice load/save contract and existing read-only hardware/runtime/model metadata commands. No new IPC, scientific decision, backend, permission, research submission, model download, or execution path.
- Three ordered steps: goals, review device, optional local-service inspection. Explicit navigation and heading focus; loaded/saved versus dirty/failed states; partial or unavailable hardware is never compatible or absent by inference. The device review flag is session-only and reset by a fresh check. Preferences never start a workload.
- The interface language is the only webview-local setting, stored under a versioned key with two allowed values. Failure is reported as session-only; the existing native AI language and requirement storage remain unchanged.
- Existing development-build boundaries, independent supervisor and qualified incumbents remain unchanged. Preserve ADR-004/CR-001 and the maintainer-directed permanent BaryonOS-exclusive adaptive configuration scope (ADR-005 in open #48; supplementary #49 at inspection).
- `tools/essential_onboarding_probe.py`: optional isolated Chromium/Playwright fixture probe for keyboard focus, semantic roles, required controls, failure/retry, reload, unknown states, allowlisted IPC and 320/768/1440 px screenshots. No new application dependency or CI policy changes. Exact-head tests and actual screenshot review remain to be verified; fixture evidence is not native WebView persistence, assistive-technology human review, physical or production evidence.

## Next action

Verify the exact PR head with locked TypeScript/native CI, run and visually inspect the fixture probe; obtain native WebView keyboard/screen-reader semantics and platform language-persistence checks where possible. Record evidence in a new append-only assessment and handle own review/CI. Do not edit the central score/register.

Only U02.1 is eligible on inspected main (U01.1, H01.1 done). U02.2 requires U02.1, M04.3, M06.1; U02.3 requires U02.2, M06.3; U03.1 requires R03.1 and R04.1; U03.2 requires U03.1, R03.2 and R04.2; U04.1 requires O04.2 and L03.1; U04.2 requires U04.1, U02.3, U03.2, O05.3 and L04.1. Reconcile rubric v2 after protected integration of #48. Do not preempt another owner or fabricate unavailable evidence.

## Follow-up checkpoint — PR #62

- [PR #62](https://github.com/BaryonOS/Autoference/pull/62), branch `essential/u02-1-guided-onboarding`, initial head `539123f271f3818aa5723632d19c5ce26b1178b7`: software/research [48165525339](https://github.com/BaryonOS/Autoference/actions/runs/48165525339) and CodeQL [48165525357](https://github.com/BaryonOS/Autoference/actions/runs/48165525357) succeeded; native [48165525761](https://github.com/BaryonOS/Autoference/actions/runs/48165525761) was still in progress at observation. Do not transfer those results to a later head.
- Reconciled merged rubric v2 and ADR-005/006 on main `94a92afe446c965d96837b6f5b1f503d53aa5251`. U02.1 also explains immediate intended local AI utility, controlled general research, informed reciprocal participation, the inactive development-build collection boundary and BaryonOS-exclusive continuous system adaptation. U04.3 additionally depends on U04.1, W04.3, L04.3; it is not eligible.
- Maintainer clarified that each specialist owns verification, review and protected merge-queue admission for its own PRs. Formal score changes remain separately reconciled; do not edit the shared register. No repository-wide watcher.
- Current environment has Node/TypeScript, Python Playwright and Chromium, but no repository checkout, GitHub CLI or direct GitHub DNS resolution. Exact new-head tests and actual screenshot review remain pending. No physical or production test.
