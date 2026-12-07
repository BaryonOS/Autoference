# Research priorities, implementation gates and limitations

This research roadmap supplements rather than replaces the [canonical roadmap](../../ROADMAP.md). Initial release and local validation are not contingent upon collective learning, richer instrumentation or these documents. A separate authorized development agent owns operational changes. No physical experiment was performed during reconstruction.

| Priority | Prerequisite category | Study / implementation gate | Acceptance evidence |
|---|---|---|---|
| 0 | Existing implementation, subject to live verification | Conservative physical reference inference, P-A | Attributable Autoference execution, correct model/context/token identity and safe termination |
| 1 | Existing implementation or limited instrumentation | Measurement reliability and phase timing | Repeated randomized/blocked reference observations, variance/drift, units and telemetry gaps reported |
| 2 | Existing implementation or limited instrumentation | Matched-budget hybrid vs random/OFAT/manual comparison, P-B | Frozen utility, equal declared resources, complete failure/overhead accounting, independent confirmation |
| 3 | Limited instrumentation/adapter support | Thread/affinity/offload interaction, P-C | Feasible factorial contrast, uncertainty and alias structure; retain negative outcomes |
| 4 | Limited instrumentation | Short/long-context and workload proxy study, P-D | Rank correlation, recall, false elimination, reversals, cost; disable aggressive elimination if insufficient |
| 5 | Limited instrumentation and held-out tasks | Confirm quality and stability, P-E–G | Predefined margins, paired confirmation, safe recovery and attributable records |
| 6 | Limited or substantial adapter work | Prefix reuse, exact speculative decoding, NUMA and additional backends | Verified support/pins, correct cache/token accounting, end-to-end effects; no assumed equivalence |
| 7 | Substantial research architecture | Capability registry, versioned envelopes, compatibility rules, calibration and dedup | Offline/synthetic tests of schema, provenance, fail-closed eligibility and split logic; no physical evidence claim |
| 8 | Collective infrastructure and explicit separate authorization | Opt-in pilot with multiple independently recruited environments | Consent/privacy review, zero/sparse history fallback, subgroup representation, leakage-resistant pilot, no release gate |
| 9 | Additional hardware/participants | Frozen independent collective-vs-local evaluation | Unseen hardware/version/participant holdouts, calibrated uncertainty, harmful-transfer rate, matched budgets |
| 10 | Collective infrastructure and energy instrumentation | Equal validated target and programme accounting | Measured local/central energy and costs with boundaries, censoring and allocation sensitivity; no savings without data |

## Modular implementation recommendations

Use a small versioned capability and adapter interface; a compatibility/constraint solver filters before proposal; a profiler reports scoped measurements; the adaptive optimizer and protected exploration component share a budget but cannot alter independent safety policy. A benchmark orchestrator freezes effective configuration and provenance; a quality engine gates promotion; a persistent append-only/transactional experiment store supports resume and report generation. Watchdog and safety supervisor are outside optimizer control. Add a dedicated collective compatibility responsibility only after local validity and explicit governance approval. Prefer incremental integration with the existing architecture over duplicative frameworks.

Acceptance criteria: verified adapter support and fail-closed unsupported configuration handling; exact origin/version/lineage records; complete accounting for failed trials and confirmation; deterministic deduplication semantics without removing independent repetitions; private default and explicit opt-in; no remote executable authority; local-only fallback with no loss of local functionality; no benchmark or legacy data contamination. Use synthetic fixtures only for functional checks. Current implementation status must be established through live repository inspection rather than inferred from these proposals.

## Minimum scientific experiment set

Reference feasibility and reliability; equal-budget search comparison; interaction contrast; low/high-fidelity validation; frozen independent confirmation including model quality and stability. Begin with a short conservative consumer-compatible session only when authorized; a screening session is not publication-grade evidence. Expand repetitions and independent environments based on pilot variance, practical margins, availability and budget. Never interpret a failed safety gate as a valid performance measurement or a missing measurement as zero.

## Unresolved limitations

- Original 19-file package, collective supplement ZIP and prior 17-file consolidation ZIP were not recovered as bytes. Exact original files, schemas, record identifiers and complete reference metadata remain missing. This reconstruction preserves report-level content but cannot prove record-by-record equivalence.
- The editorial pass inspected `main` at `5c49ac41e132512e5654d8e79ea8bb8c63878a8d`, including current governance and the canonical registry; PR #2 was verified merged. The base is a snapshot, not an assurance of future branch state. This supplement does not alter current software development or physical validation.
- All 21 retained sources received targeted editorial checks. Several full texts were inaccessible or not fully appraised; correction/retraction status, some metadata details, technical source pins and historical query logs remain incomplete. The [verification register](reference-verification.csv) documents source-specific limitations.
- No physical Autoference observations, external benchmark imports, synthetic empirical claims, independent replication, actual collective energy savings or universal hardware support are asserted. Current physical validation status may have changed since the previous report; verify before publishing.
- External evidence is often indirect: serving workloads, NAS, generic HPO, Java benchmarks or vendor-specific devices may not represent local inference. Interactions, runtime support, quality margins, proxy thresholds and transfer benefit remain empirical questions.
- Participant/hardware selection bias, correlated records, drift, obsolescence, calibration error, inaccessible telemetry and publication bias may limit inference. Privacy-preserving design does not establish legal anonymity or legal approval.
- No absolute guarantee against hardware/driver/kernel failure is possible. Safety boundaries are non-negotiable and no unsafe test is authorized.

The purpose is prospective discovery and reproducibility, not confirmation of a presumed speedup. Negative and unexpected results are scientifically valuable when they arise from valid executed experiments. No empirical finding IDs have been created.
