# Track F — integration and contracts handover

Checkpoint: 2026-12-08. Owner: assigned track F specialist, starting at F04.2. Base inspected: `84a16e7fc3a5ada14546d15ae71f579dada076e8` (merged #47). Reconcile live main, PRs, CI and ownership before each slice. Do not edit the central acceptance register or start another queue controller.

## F04.2 — CI policy consistency

- Scope: trusted merge controller, collective CI path triggers, consistency/regression tests, existing controller documentation. The package workflow already includes the expanded Cargo inputs; retain its existing selected scope. Collective staging consumes learning modules and the Rust contracts workspace, so align those dependency paths; collective learning executes the collective test glob. No runtime, scientific, privacy, authorization or platform-support change.
- Existing evidence at the inspected base: main push verification [software](https://github.com/BaryonOS/Autoference/actions/runs/48159075912), [native](https://github.com/BaryonOS/Autoference/actions/runs/48159075885), and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48159075784) succeeded. The automatic-queue main push run [48159075797](https://github.com/BaryonOS/Autoference/actions/runs/48159075797) was skipped; reason and end-to-end App-token readiness not established. These are base evidence, not tests of this change.
- New branch: `f/f04-2-ci-policy-consistency`. Compare `tools/auto_queue.py` with the actual YAML via verification-only PyYAML. Include old and new rename paths and recursive-manifest regression cases. No new runtime dependency or merge/approval authority.
- Before submission: source inspection only; local GitHub access from the isolated execution container is unavailable. Actual PR-head verification, review and protected merge-group outcomes are required; do not claim a green test before observing it.
- Pending: inspect exact-head CI and any review threads/conflicts for the F04.2 PR, correct owned failures, record observed evidence in an additional append-only assessment. Central guard owns formal acceptance.

## F04.3 — integration/recovery

Not yet eligible for completion: F04.1 and F04.2 must be accepted. Review exact-head evidence, holds, removal/retry semantics and existing trusted-main App-token setup; assess the two Rust lockfiles and versioned contract generation without changing other owners' paths. A read-only authorized dry run and one actual protected enqueue with downstream checks are distinct required evidence. Never create an additional queue controller, expose credentials, bypass protection or activate unrelated production services.

The existing Essential handover remains binding. ADR-005/006 scope clarifications were in separate open #48/#49 at the inspected base. Preserve the maintainer-directed permanent boundary: cross-platform authorized bounded reversible research and local AI optimization only; comprehensive persistent system-wide adaptive configuration is native BaryonOS-exclusive.
