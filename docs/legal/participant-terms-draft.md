# Research participation terms (draft)

> **DRAFT — not operative.** Not a licence, agreement or privacy notice until the project maintainer records explicit approval (S03.2). Independent legal, privacy and ethical review (S03.1) has not taken place. ADR-004 and CR-001 make that review a precondition of approval; approval stays blocked on it unless the project maintainer records a decision otherwise.

Unnumbered draft (the local disclosure binding rejects revision 0; a number is assigned on approval). These terms describe the intended behaviour of the future official Autoference research application under [ADR-004](../architecture/adr-004-mandatory-reciprocal-participation.md) and [CR-001](../architecture/reciprocal-research-participation.md). Items marked **OPEN** are unresolved. Items marked **UNVERIFIED** could not be confirmed in the repository. The privacy notice is a separate document: [privacy-notice-draft.md](privacy-notice-draft.md).

## 1. Purpose

Participants contribute scientific results about hardware and software configurations to a shared knowledge base. Everyone gets local optimization and the published collective knowledge; contributors also get earlier or live access and the functions that need their own results. The research aims to improve configuration prediction and reduce redundant measurement. These benefits are hypotheses, not established findings (CR-001 §1).

## 2. Reciprocal model

- Contribution is the condition for contributor functions only: earlier or live access to new recommendations and profiles, coordinated experiments and qualification on the participant's own machine. Local optimization and the published collective recommendations work without contributing (ADR-004 §1, amended 17 December 2026).
- Consent to contribute is asked separately from accepting these terms, per purpose. Recommendations are matched on the device against a downloaded catalog.
- Nothing is transmitted before the participant gives separate, explicit consent to contribute and any other legally required authorization (ADR-004 §3).
- Consenting to contribute enables automatic contribution of eligible, minimized results within the approved scope, without a new prompt after every experiment where the law permits (ADR-004 §1).
- Declining to contribute closes only the contributor functions. Declining does not restrict the existing MIT-licensed software (§9).
- There are no contribution quotas, minimum benchmark counts, accounts, persistent device identifiers or tracking (ADR-004 §3).
- The service has no online kill switch that degrades configurations already obtained (ADR-004 §3).

Participation status today: the local participation code is an offline fixture. It hard-codes research transmission as disabled (`native/core/src/participation.rs`). The deployed Worker source rejects every request; the staging record reports this as of 2026-12-14 (`collective/cloudflare/worker.mjs`; [staging record](../architecture/cloudflare-staging.md)).

## 3. What would be contributed

Each contribution is one record in the offline preview schema `collective-empirical-preview-v1`. That schema is enforced by an offline validator (`collective/cloudflare/empirical/contract.mjs`, mirrored in `native/contracts/src/collective_empirical.rs`). No field is approved for export yet. The field review inventory sets `transmission_authorized: false` ([inventory](../architecture/security-empirical-preview-inventory.json)). The list below is therefore the maximum candidate content, not an approved payload.

| Part | Fields | Plain meaning |
| --- | --- | --- |
| Envelope | `schema`, `source` | Schema version; source is always `autoference`. |
| Domain | `context.domain` | `cpu-compute`, `ai-inference` or `policy-transition`. |
| Hardware | `cpu_isa`, `cores`, `threads`, `memory_mib`, `accelerator`, `vram_mib` | Processor family, exact core and thread counts, exact RAM and VRAM in MiB, accelerator class. |
| Environment | `platform`, `runtime`, `execution_class`, `build_sha256`, `compatibility_sha256` | Operating-system family, engine, bare metal or virtual machine, and digests of the build and compatibility definition. |
| Workload | `scenario_sha256`, `protocol_sha256`, `objective` | Digests of the generated test scenario and protocol, and the measured objective. |
| AI inference (AI domain only) | `schema`, `public_model_sha256`, `context_capacity`, `prompt_tokens`, `generated_tokens`, `kv_precision`; screening records add `execution` (`kind`, `accelerator_class_sha256`, `link_class_sha256`), `parameter_set_sha256`, `parameter_fields` | Digest of a public model, planned context size, token counts, cache precision, and execution class. |
| Parameters | AI: `threads`, `batch`, `ubatch`, `gpu_layers`, `kv_offload`; screening adds `affinity` (`scope`, `cache_class_sha256`), `threads_batch`, `flash`, `repack`, `load_mode` and optional `poll`, `poll_batch`, `cpu_moe`, `n_cpu_moe`, `moe_cache`, `host_buffer`, `op_offload`, `lazy_mode`, `speculative`, `draft_max`, `draft_ubatch`, `draft_threads`. CPU: `workers`, `working_set_kib`. Policy: `policy` (`scope`, `mode`, `definition_sha256`), `sample_interval_ms`, `min_residence_ms`, `hysteresis_milli` | The tested configuration values. |
| Outcome | `purpose`, `ordinal`, `status`, `reason`, `safety`, `quality`, `release_commit`, `evidence_sha256`; `metric` (`unit`, `value`, `samples`, `uncertainty`, or for screening `kind`, `samples`, `decode` and `prefill`, each with `unit`, `value`, `uncertainty`); `occupancy` (`prompt_tokens`, `generated_tokens`; screening adds `total_prompt_tokens`, `cached_tokens`, `stream_token_count`); optional `public_scenario_content` (`schema`, `sha256`) | Experiment type and repetition, coded result, measured rates with sample count and uncertainty, actual token use, Autoference source commit, digest of a minimized evidence record. |

The validator rejects any other field. Strings must be fixed enumeration values, 64-character digests or a 40-character commit. A record is limited to 4,096 bytes of canonical JSON. The record has no timestamp field.

**Never sent:** prompts, conversations or generated text; files or documents; usernames or account identifiers; hostnames; serial numbers or hardware addresses; filesystem paths; credentials or keys; model weights or other model content; actual application usage or browsing history; raw logs (ADR-004 §4; CR-001 §5).

**Limits of enforcement.** The validator checks field names and value formats. It cannot check that a digest refers to public content. A digest of a private descriptor passes validation ([preview policy](../architecture/security-empirical-preview-policy.md), cross-boundary regression). Exact hardware counts are not generalized. OPEN: the approved field projection, generalization of rare hardware, pilot domain scope (S03.3), disclosure of resource and energy cost, and fair treatment of limited hardware and rejected contributions (ADR-004 §3, §5).

## 4. Local execution limits

- Acceptance is not permission for background compute, privileged system changes or access to other software (ADR-004 §3).
- Each experiment needs a separate, bounded local authorization and passes the independent safety and quality supervisor.
- Autoference changes supported settings only within authorized, temporary, reversible experiments with verified restoration. It is not a general operating-system optimizer ([AGENTS.md](../../AGENTS.md) rule 15).
- Central recommendations are declarative hypotheses. They are not remote execution commands (ADR-004 §4).

## 5. Results and open-science use

Contributions may build the knowledge base, train predictors and support publications. Methods, protocols, validated conclusions and negative findings stay public (CR-001 §8). Research data are not sold or used for advertising, commercial profiling or unrelated surveillance (ADR-004 §1). OPEN: dataset release licence, derived-model handling and anonymization criteria for any public release.

## 6. Withdrawal

- Withdrawal stops future transmission and cancels pending sends (ADR-004 §3).
- Withdrawal takes one action in the same interface where consent was given. It ends the contributor functions; local optimization and the published collective recommendations continue.
- The participant keeps local profiles, user-owned models, results and existing licence rights. Withdrawal does not disable or slow local AI or delete user assets.
- As implemented in offline fixtures: withdrawal invalidates pending requests; a durable local outbox records a `withdrawn` state, and a late server receipt cannot restore sending (`native/core/src/participation.rs`, `native/storage/src/collective_outbox.rs`).
- OPEN: no server-side deletion exists. Treatment of records already received, backups, derived models and public releases is undefined. Records that have been lawfully anonymized or redistributed may not be recallable (CR-001 §6).

## 7. Service availability

The hosted service would be a pilot. It may stop at any time, and stopping it does not stop local operation or remove local profiles (ADR-004 §3). The intended provider is Cloudflare. Paid upgrades are not authorized (`collective/cloudflare/deployment-contract.json`). UNVERIFIED: the account plan, the free-allowance hard stop and billing, because billing readback was refused ([staging record](../architecture/cloudflare-staging.md)). OPEN: an administrative kill switch for server collection is a requirement (S04.1), not an implemented control.

## 8. No warranty

Autoference is early-stage research software provided without warranty (see [LICENSE](../../LICENSE); [SECURITY.md](../../SECURITY.md)). There is no guaranteed availability, support or remediation schedule. Collective recommendations may be wrong for a given machine.

## 9. Licence relationship

These terms do not amend the MIT licence. Existing MIT permissions, copyright notices, dataset and documentation rights remain in force. MIT recipients may use, modify, redistribute and run their copies, including non-participating forks ([NOTICE.md](../../NOTICE.md); ADR-004 §2). OPEN: the future source-available licence for the official application.

## 10. Changes

A material change of purpose, data schema or terms stops affected transmission until renewed assessment and any required renewed acceptance. The contribution scope is never broadened silently (ADR-004 §3). The local disclosure binding includes the terms revision, schema revision and digests of the notice and example payload; a change invalidates the earlier acceptance (`native/core/src/participation.rs`).

## 11. Contact

Use only the repository's channels. General questions: a public GitHub issue that contains no personal data. Security or privacy matters: GitHub private vulnerability reporting, if enabled for the repository ([SECURITY.md](../../SECURITY.md)). UNVERIFIED: whether private reporting is enabled. OPEN: a private channel for data-protection requests.
