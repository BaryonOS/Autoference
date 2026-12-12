# Durable local qualified profiles — first P0 storage implementation

This module implements a local-only, versioned reference store over the existing SQLite database. It is not a collective export schema or a second corpus. The engine's original experiment and run tables remain authoritative; an explicit call indexes an existing completed run's candidate and primary reference IDs. It reuses the actual v6 qualification functions and refuses incomplete, incompatible, invalid or explicitly synthetic records. Tests use disposable fixture databases; no production evidence is ingested in CI.

## Scope and comparison

The scope is the existing v6 multi-context smoke protocol (seven named tests, 512/2048/8192-token occupied workloads, verified capacity and runtime evidence), not proof of general model quality. Scope, stable measurement identity, actual CPU/GPU execution class and link, and objective version determine the comparison context. CPU and hybrid profiles remain separate; transient admission is not a stable identity. Lookup uses the existing runtime compatibility and configuration projection and returns only candidates for fresh guarded activation.

For generation, prefill, and a new explicitly scoped absolute geometric-mean objective, store the weighted observed min/max range across the protocol workloads. A replacement must have a strictly greater lower bound than the incumbent's upper bound. These are descriptive observed ranges, not confidence intervals or proof of a statistically significant improvement; the long workload may only have one sample. This conservative first rule requires scientific review before automatic production activation. No automatic reuse, new protocol, change to local resume, or modification to the existing search or guard is introduced.

## Persistence and failure behavior

The reference store compares the current pointer with the latest transition
in the same context. Only an explicit quarantine may record no successor.
Before comparing observed ranges it requalifies the incumbent and recomputes
its evidence, bounds and local key. A failed check rolls back admission.
Reusing a candidate also requires its index row to match the source.
Quarantine skips stale or inconsistent earlier entries when looking for
a prior promoted profile. A malformed current source requires explicit
quarantine before a new comparison. If the history and pointer disagree,
the requested profile is still quarantined. No successor is inferred and
the context remains blocked. Original experiments and their negative
results remain intact.

The desktop inventory checks the pointer against history, recomputes the
local key from context and evidence, checks the range and verifies that both
final rows still belong to the same completed run with matching signatures.
It reads no measurement payloads for this count. A damaged index reports
unavailable. This check cannot authenticate the database or requalify a
measurement, and the renderer receives only the existing unverified totals.

On explicit local analysis or CPU reuse, the native reader checks the
requested experiment IDs in the same SQLite snapshot, including only the
authorized inherited IDs. A quarantined or unknown profile state linked
to a requested candidate or reference blocks analysis of that selection.
This avoids silently learning from invalidated evidence or filtering out
attempts. There is no fallback to another session. Older databases without
the optional extension remain readable. An incomplete extension or unknown
version requires abstention. Passing this exclusion check does not qualify
the source or bypass the existing per-row checks.

The local_profile tables are an explicitly initialized extension of the authoritative SQLite connection, with an independent schema version. Original data are not rewritten. Admission and history are transactional; poorer or unqualified candidates cannot replace the incumbent, and quarantining a profile restores an earlier promoted eligible profile or abstains. Readback revalidates the original source evidence and the current environment; a stale source is not returned for activation. The evidence digest is a local integrity check, not remote authentication or a privacy-approved export identifier.

No raw record import, historical automatic backfill, collection, network access, user-device identifier, or hosted promotion is implemented. No physical benchmark is required by CI. The current explicit API is an integration point for the engine and Essential; automatic scheduling, review of uncertainty rules, distributed schema and signed published profiles remain separate work under [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md) and [ADR-004](adr-004-mandatory-reciprocal-participation.md).
