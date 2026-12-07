# Evidence registry and integrity policy

## Classification

Every substantive research claim must have an identifier, classification, source/commit or dataset, scope and limitations. Use the following mutually distinguishable primary evidence labels; secondary labels may describe negative outcomes or preliminary status.

| Label | Definition |
| --- | --- |
| Direct observation | Recorded artifact, measurement or test execution within the stated environment |
| Reproduced empirical finding | Same result repeated under defined comparable conditions |
| Independently validated finding | Replication by an independent investigator or environment with evidence available |
| Literature-supported claim | Supported by an identified external source within its demonstrated scope |
| Theoretical inference | Reasoned expectation without direct experiment |
| Research hypothesis | Falsifiable proposed relationship |
| Preliminary result | Initial empirical observation awaiting sufficient verification |
| Proposed implementation | Design intention not yet implemented and validated |
| Unverified claim | Report without inspectable evidence; not used as a confirmed finding |
| Negative result | Documented lack of expected effect, failure or adverse outcome; preserve context |

## Initial registry

| Claim ID | Classification | Claim and supporting record | Limitation |
| --- | --- | --- | --- |
| E-001 | Direct observation | Recovered 0.1.0/0.1.1 ZIP archives pass CRC and have recorded SHA-256/member hashes: [inventory](../provenance/release-archives.json). | No original Git history is inferred. |
| E-002 | Reproduced software test finding | Original and repeated v0.1.1 test suites report 32 successes: [verification](../provenance/import-verification.md). | Simulated software tests; no physical GPU or model inference; same development context, not independent scientific replication. |
| E-003 | Direct code observation | Watchdog, cgroup executor, hardware and database files are byte-identical across the two archives. | Does not establish correct behavior for all hardware or all call sites. |
| E-004 | Retired / excluded | The initial record referred to pre-Autoference work; it is excluded from the Autoference evidence registry and default protocol. | No external performance data were acquired or validated. This is a provenance correction, not a negative result. |
| E-005 | Research hypothesis | Interaction-aware adaptive search may improve discovery at equal cost. | [H-01–H-08](../questions/hypotheses.md) remain open. |
| E-006 | Literature-supported claim | TPE, protected random baselines, combinatorial candidate designs, novelty and multi-fidelity methods have established literature. | Their results in other domains do not demonstrate improvement for Autoference; see [references](../literature/references.md). |
| E-007 | Proposed implementation | Public sanitized schema, controlled comparison studies, independent replication and eventual archival DOI. | Runtime exporter does not yet emit the public schema; no archival record exists. |

No physical throughput result, verified new discovery, negative physical performance result or independently validated model-quality result is published at initialization. Do not manufacture empty results as data. Record a future positive, negative, failed or unexpected experiment here with a unique ID, hypothesis IDs, protocol, software commit, raw dataset version, derived outputs, status and limitations. Unexpected observations are preliminary until independently repeated and plausible confounders have been evaluated. An absence of data is not a negative result.

The audit revision introduces no physical performance evidence. Pre-Autoference benchmark measurements must not be published as Autoference datasets or empirical findings; optional local import may extract configuration hypotheses only. Historical source snapshots remain immutable for provenance.

## Collective learning research extension

| Claim ID | Classification | Claim and supporting record | Limitation |
| --- | --- | --- | --- |
| E-008 | Proposed implementation / adopted project principle | [CR-001](../../docs/architecture/reciprocal-research-participation.md) and [ADR-001](../../docs/architecture/adr-001-reciprocal-participation.md) define voluntary reciprocal hosted participation while preserving complete free local operation. | No operational contribution, hosted service, validated legal basis or privacy/security approval. |
| E-009 | Research hypothesis | [H-09–H-22](../questions/collective-learning.md) propose measurable collective-learning, integrity, privacy–utility, cold-start, representation, drift, calibration and cost/energy questions. | Open; no participant dataset, collective physical comparison or confirmed effect. The [prospective evaluation protocol](../protocols/collective-learning-v1.md) requires separately approved evidence. |

The specification is a governance and architecture record, not empirical evidence. Prior external measurements cannot be republished as Autoference results, and synthetic evaluation remains explicitly labeled.
