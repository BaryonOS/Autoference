# ADR-007 — Runtime CPU placement: detected strict cpuset or reported quota and affinity

- **Date:** 2026-12-17.
- **Status:** project-owner decision; implementation pending protected integration. Physical evidence for both paths remains a separate acceptance step.
- **Scope:** R02.2 owned cgroup leaf, R03.2 gated launch, measurement evidence.

## Context

The owner's systemd user session delegates only the `cpu memory pids` controllers to the application slice, not `cpuset`. The R02.2 prepared leaf wrote `cpuset.cpus` and read `cpuset.mems.effective`. That leaf could not be prepared on a stock unprivileged session, so no real runtime launch was possible.

## Decision

Project owner, verbatim:

> Support both approaches through automatic capability detection. Prefer strict cpuset isolation when available. Otherwise use CPU quotas and affinity while preserving hard memory and process limits. Explicitly report the weaker isolation guarantees.
>
> Offer optional, reversible systemd cpuset delegation with explicit user authorization. Never require host modifications for basic Autoference functionality.
>
> Preserve topology-aware optimization, including asymmetric CCDs, cache locality, NUMA and heterogeneous CPU architectures.
>
> Verify both execution paths independently.

## Consequences

- **Mode classification.** The mode is classified once, when the leaf is prepared. All of `cpu cpuset memory pids` means strict cpuset mode. `cpu memory pids` without `cpuset` means affinity mode; other delegated controllers (for example `io`) neither widen nor weaken placement and are ignored, so basic use never requires a host change. A missing `cpu`, `memory` or `pids` controller refuses. A failed cpuset write or readback in strict mode refuses; it never falls back. No caller chooses the mode.
- **Affinity mode.**
  - Every thread of the gated launcher is set to the same `allowed` CPU set while it waits on the gate.
  - The readback must equal that set before the start frame is released.
  - The running check rereads all threads.
  - Quota, memory and pids limits stay hard.
- **Weaker isolation, reported.** Affinity mode is weaker: the runtime can widen its own mask, and memory nodes are not bound. The isolation level travels with measurement evidence, so fallback results never match strict results.
- **Topology.** Both modes receive the same topology-derived `allowed` set, so topology-aware placement is preserved.
- **Optional delegation.** Optional cpuset delegation is shown as user-authorized, reversible steps. Autoference never elevates itself and never changes the host without that authorization (ADR-006 boundary).
- **Verification.** Both paths are verified independently. Affinity runs unprivileged in CI. Strict mode needs a delegated host and belongs to the physical acceptance batch.

The owner also decided that O03.1 is not accepted until warm and repeated workloads exist.
