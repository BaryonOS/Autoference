# Research identifier reconciliation

## Authority and provenance

The repository was verified at `5c49ac41e132512e5654d8e79ea8bb8c63878a8d`. PR #2 is merged; the [local registry](../questions/hypotheses.md) and [collective registry](../questions/collective-learning.md) reserve RQ-01–RQ-22/H-01–H-22. The [collective protocol](../protocols/collective-learning-v1.md) remains authoritative. The original independent report described ten additional topics and a proposed RQ-009/HYP-009-style series; exact individual records were inaccessible. The subsequent collective supplement used CLREQ-001–010 and CLHYP-001–010. None are new canonical registry assignments. Existing registry text and open/untested status remain unchanged. The mapping below is an operational crosswalk, not a competing registry.

## Collective reconciliation

| Requirement / hypothesis | Topic | Primary repository pair | Related pairs | Treatment |
|---|---|---|---|---|
| CLREQ-001 / CLHYP-001 | Cold start | RQ-18 / H-18 | RQ-09/H-09 | operational refinement |
| CLREQ-002 / CLHYP-002 | Negative transfer | RQ-11 / H-11 | RQ-21/H-21, RQ-07/H-07 | operational refinement |
| CLREQ-003 / CLHYP-003 | Architecture selection bias | RQ-19 / H-19 | RQ-10/H-10 | subhypothesis |
| CLREQ-004 / CLHYP-004 | Contributor imbalance | RQ-19 / H-19 | — | operational refinement |
| CLREQ-005 / CLHYP-005 | Concept drift | RQ-20 / H-20 | — | operational refinement |
| CLREQ-006 / CLHYP-006 | Uncertainty calibration | RQ-21 / H-21 | RQ-10/H-10 | operational refinement |
| CLREQ-007 / CLHYP-007 | Evidence obsolescence | RQ-20 / H-20 | — | subhypothesis |
| CLREQ-008 / CLHYP-008 | Unseen hardware | RQ-11 / H-11 | RQ-21/H-21, RQ-07/H-07 | operational refinement |
| CLREQ-009 / CLHYP-009 | Equal-budget benefit | RQ-13 / H-13 | RQ-18/H-18, RQ-21/H-21 | operational refinement |
| CLREQ-010 / CLHYP-010 | Cost and energy reduction | RQ-22 / H-22 | — | operational refinement |

The relation to H-07 is retained for warm/cold transfer from the original report; the primary collective mappings follow the completed consolidation and have been compared with the pinned registry. H-21 explicitly addresses negative transfer on unseen hardware and is retained as a related pair for the relevant tests. All refinements are prospective, open and unvalidated. No new top-level RQ or H identifier is assigned. The detailed comparisons and endpoints appear in [collective-architecture-evaluation.md](collective-architecture-evaluation.md) and [identifier-mapping.json](identifier-mapping.json).

## Independent investigation topics

The following are *candidate semantic relationships*, not recovered original IDs or verified replacements. Exact prior wording, ordinal mapping and acceptance criteria cannot be authenticated.

| Narrative topic | Tentative existing relationship |
|---|---|
| Behavior-space diversity | RQ-03/H-03 (tentative) |
| Short-context proxy validity | RQ-05/H-05 (tentative) |
| CPU affinity × GPU offload interaction | RQ-02/H-02 (tentative) |
| Prefix reuse and agent-task latency | Unresolved; related to H-01 performance objectives, but no dedicated canonical question established; no new ID allocated |
| Speculative decoding × bandwidth pressure | RQ-02/H-02 (tentative) |
| NUMA-aware placement | RQ-04/H-04 (tentative) |
| Capability-derived feasible spaces | RQ-04/H-04 (tentative) |
| Telemetry-informed acquisition | RQ-06/H-06 (tentative) |
| Backend numerical differences and downstream generation | RQ-08/H-08 (tentative) |
| Previously negative settings in positive interactions | RQ-02/H-02 (tentative) |

RQ-01–08/H-01–08 were described in the original report as adaptive search, parameter interactions, protected exploration, capability-derived portability, multi-fidelity promotion, bottleneck-guided selection, transfer and quality preservation. This is a narrative synopsis, not a quotation or full reconstruction of the live registry. RQ-09–22/H-09–22 remain reserved in the canonical collective registry; consult the linked text, which is not reproduced here. Do not silently fill missing original independent-research text. New study labels P-A to P-G and catalogue IDs in this package are local document identifiers only. No empirical finding or negative-result identifier is issued without a demonstrably executed experiment.
