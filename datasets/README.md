# Research data and publication policy

**Status:** no real physical benchmark data have been published. The initial repository contains software test transcripts and a prospective schema. The [synthetic example](examples/synthetic-experiment.json) is a validation fixture, not an empirical observation.

## Collection and provenance

Private runtime output includes a SQLite database, JSONL, CSV, per-session manifest, command and server logs, and telemetry. Preserve original evidence locally before conversion; checksum files, record collection version, UTC conversion, experiment ID, Git revisions, model hash, sampling configuration, actual context occupancy and status. Retain attempts that failed, timed out, were rejected by constraints or were unsafe. The v0.1.1 raw exporter is not a public data sanitizer and does not implement the prospective schema directly.

Publish a curated, versioned dataset only after privacy and rights review. Each record must follow [experiment schema v1](schemas/experiment-v1.schema.json). A dataset manifest should identify the immutable raw snapshot checksums (or controlled access procedure), schema version, source software/protocol, transformation script revision, exclusions, missing-value handling, license and derived artifacts. Do not edit published raw snapshots in place; publish corrections as new versions with reasons and linkage. Separate sanitized raw measurements from processed tables and scientific interpretation. Large artifacts may be archived externally only after explicit approval and license review.

## Missingness and measurement errors

Use JSON null for unavailable numeric or metadata fields, never fabricated zero. Keep actual zero only when observed (e.g. accepted drafts). Represent aborted/unsafe/timeout/invalid/skipped outcomes explicitly and preserve sanitized reasons. Do not rank those as valid measurements. Identify truncation, missing counters, incompatible logs, insufficient repeats, thermal drift and failed quality gates; record exclusion rules before analysis. Distinguish hardware-estimated and measured values. Never mix protocols, model checksums, precision, hardware strata or workload occupancy without an explicit analysis design.

## Privacy and licensing

Remove usernames, hostnames, home paths, IPs, transient API keys, process arguments, serial numbers, private prompts, proprietary files and unnecessary hardware identifiers. Do not publish raw diagnostic logs, model weights or personal data. Where reproducing a command, replace sensitive model paths with documented placeholders and use a guarded replay configuration. Review filenames and metadata as well as file contents. Retain a private mapping only if necessary and authorized. No real data are under CC0 yet; CC0 is proposed for original, lawfully publishable future data. Third-party rights remain intact. See [NOTICE](../NOTICE.md).

## Reproduction and derived summaries

Store JSON Lines records that conform to the public schema. From a checkout, use `python3 tools/summarize_dataset.py path/to/sanitized.jsonl` for descriptive counts and medians grouped by protocol, hardware/model/engine identities and workload occupancy; synthetic records are excluded unless explicitly requested. It is not a significance test, nor does it combine incompatible protocols or certify quality. Retain dataset version and exact script commit with published output.

## Proposed collective participation and publication boundary

The [CR-001 specification](../docs/architecture/reciprocal-research-participation.md) is authoritative for future collection, consent, data minimization, privacy risk, governance, eligibility and hosted access. No external contribution or telemetry is operational. Private runtime output and the existing prospective public schema are not approved network payloads. Only demonstrably Autoference-executed experiments may become Autoference empirical records; external benchmark results and synthetic fixtures remain excluded from empirical claims. Predecessor and unrelated benchmark measurements are ineligible for the initial Autoference research corpus, collective predictive training/evaluation datasets and published Autoference results. Synthetic fixtures may be used for separately labeled simulation only. Preserve versioned provenance, eligibility decisions, cohort limitations and drift-related exclusions; distinguish stale historical evidence from current admissible training data. A future contribution must be locally minimized, inspectable and affirmatively authorized, then validated with provenance and quality/safety status. Record negative outcomes and quarantine anomalous submissions for review rather than suppress them solely for contradicting a model.

Do not collect persistent device identifiers, use source IPs as research identifiers, or assume that hardware feature combinations are anonymous. No raw private logs or profiles may be transmitted. A separate approved field inventory, retention, withdrawal, rights, re-identification assessment and licensing review are required before collection or publication. Publicly released artifacts retain their licence rights regardless of participation; hosted access eligibility is separate. No collection scheme, legal basis, retention or contribution requirement is adopted.
