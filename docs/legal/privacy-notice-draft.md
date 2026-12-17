# Research participation privacy notice (draft)

> **DRAFT — not operative.** Not a licence, agreement or privacy notice until the project maintainer records explicit approval (S03.2). Independent legal, privacy and ethical review (S03.1) has not taken place. ADR-004 and CR-001 make that review a precondition of approval; approval stays blocked on it unless the project maintainer records a decision otherwise.

Unnumbered draft. This notice describes how the future collective research service would process contributed data. It accompanies the [participant terms draft](participant-terms-draft.md). Items marked **OPEN** are unresolved. Items marked **UNVERIFIED** could not be confirmed in the repository. No participant data are collected today: the Worker source returns HTTP 503 for every request without reading it, as recorded in the staging record of 2026-12-14 (`collective/cloudflare/worker.mjs`), and `research_collection_enabled` is `false` (`collective/cloudflare/deployment-contract.json`).

## 1. Controller

The intended controller is the project maintainer, who is not named in this document. Contact is through the repository channels in §10. OPEN: the formal controller and processor roles, the jurisdiction, and whether a representative is required (CR-001 §6, §9).

The operative privacy notice, including the legally required controller identification, is prepared outside this repository for maintainer review and will be linked here when published. This repository keeps generic documentation only. Production processing stays disabled until the operative notice is published.

## 2. Data categories

**Research record.** Each record uses the offline preview schema `collective-empirical-preview-v1`. The full field list is in [participant terms §3](participant-terms-draft.md#3-what-would-be-contributed). In summary:

- hardware capability: processor family, exact core and thread counts, exact RAM and VRAM, accelerator class;
- software environment: OS family, engine, bare metal or virtual machine, build and compatibility digests;
- workload and model: digests of the generated scenario, protocol and public model, token counts, context capacity, cache precision;
- tested configuration parameters;
- outcome: coded status and reason, safety and quality state, measured rates with sample count and uncertainty, token occupancy, Autoference source commit, evidence digest.

No field is approved for export. The field inventory sets `transmission_authorized: false` ([inventory](../architecture/security-empirical-preview-inventory.json)).

**Transport metadata.** Any network request exposes the participant's IP address and connection metadata to the provider. IP addresses are not research fields or identifiers and are not retained for research (CR-001 §5). Platform-level processing by the provider is not asserted absent ([staging record](../architecture/cloudflare-staging.md)).

**Local records.** The application keeps a local disclosure binding (terms revision, schema revision, notice and example digests) and a one-slot outbox state. These stay on the device (`native/storage/src/collective_outbox.rs`).

**Not collected:** names, accounts, persistent device or installation identifiers, hostnames, serial numbers, hardware addresses, paths, prompts, conversations, files, credentials, model content, actual usage or browsing history, raw logs (ADR-004 §4).

## 3. Lawful basis

OPEN. No lawful basis is asserted here. S03.1 must determine it. Questions include whether the data are personal data, whether consent is relied on and whether it can be freely given when contribution is the condition for contributor functions (GDPR Article 7(4)), and how terminal-equipment rules apply (ePrivacy Directive Article 5(3); Dutch Telecommunications Act Article 11.7a) even if the payload is not personal data (ADR-004 §5). Accepting the participation terms is not the same as legal consent.

Input for S03.1, not a decision: the [legal pre-assessment](collective-pilot-legal-preassessment.md) records which of these questions were checked against primary sources, the retention and withdrawal requirements and the maximum field granularity for the empirical projector.

## 4. Purposes

- Build a collective knowledge base of hardware and software configuration results.
- Train and evaluate predictors that propose configurations to participants.
- Coordinate experiments to avoid redundant measurement.
- Publish validated scientific conclusions, methods and negative findings.

Data are not sold or used for advertising, commercial profiling or unrelated surveillance (ADR-004 §1). OPEN: whether general-domain research (`cpu-compute`, `policy-transition`) is in scope for the first pilot (S03.3).

## 5. Recipients and processors

The intended processor is Cloudflare. The configured development resources are a Worker, a D1 database, a Queue and an R2 bucket, all named `autoference-collective-dev` (`collective/cloudflare/deployment-contract.json`). OPEN: provider terms, a data processing agreement, and any sub-processors ([review packet](../architecture/security-participation-independent-review-packet.md), provider row). Public research releases would reach the public. OPEN: release criteria and licence.

## 6. International transfer

As configured: D1, the Queue and R2 are bound with EU jurisdiction; D1 read replication is disabled. A 2026-12-14 readback reported the R2 bucket in EU jurisdiction with the EEUR location. EU binding jurisdiction does not establish that Worker execution or network metadata stay in the EU ([staging record](../architecture/cloudflare-staging.md)). UNVERIFIED: the location of Worker execution and platform logs. OPEN: transfer mechanism, if one is required.

## 7. Retention

Defined values:

- Queue messages: 3,600 seconds (`deployment-contract.json`, `message_retention_seconds`). This is a staging setting, not an approved policy.
- R2: incomplete multipart uploads are aborted after seven days ([staging record](../architecture/cloudflare-staging.md)).

OPEN: to be fixed before approval. This applies to D1 research records, R2 archive objects, backups, derived models, public releases and provider operational logs. No retention period is approved ([preview policy](../architecture/security-empirical-preview-policy.md)). R2 is reserved for immutable archives, which limits later deletion.

## 8. Linkability limits

Minimization is not proof of anonymity. Ordinary fields can jointly single out a rare machine. Digests do not anonymize: identical inputs give identical digests, and a unique record stays unique. Overlapping releases can reveal single values by subtraction ([linkability fixtures](../architecture/security-privacy-linkability-fixtures.md)). The derived context, cell and record keys are deterministic content references, not participant identifiers, but they can link records. The validator cannot prove that a digest refers to public content. No cohort threshold, differential privacy mechanism or anonymity guarantee has been selected.

## 9. Your rights and withdrawal

As implemented in offline fixtures only:

- Nothing is sent before an explicit acceptance bound to the exact notice and example payload. A changed terms or schema revision invalidates acceptance (`native/core/src/participation.rs`).
- Withdrawal invalidates pending requests in the current session. The local outbox records a `withdrawn` state; a failed write keeps the session closed (`native/storage/src/collective_outbox.rs`).
- A late matching server receipt cannot restore sending after withdrawal ([preview policy](../architecture/security-empirical-preview-policy.md)).
- Local profiles, models and results are kept.
- Intended behaviour (ADR-004 amendment of 17 December 2026): withdrawal takes one action in the same interface and ends only the contributor functions; local optimization and the published collective recommendations continue.

OPEN: access, rectification, erasure, restriction and objection for server records. No server-side deletion exists. Without accounts or persistent identifiers, the service cannot currently locate one participant's records; a mechanism must not add identifiers (CR-001 §5). OPEN: the right to complain to a supervisory authority and which authority applies.

## 10. Contact

Use only the repository's channels: GitHub private vulnerability reporting, if enabled, for privacy or security matters ([SECURITY.md](../../SECURITY.md)). Do not put personal data in public issues. UNVERIFIED: whether private reporting is enabled. OPEN: a dedicated private channel for data-protection requests.

## 11. Security measures actually implemented

- Deployed Worker rejects all requests with HTTP 503 and `no-store`, without reading input or using bindings (`worker.mjs`).
- `workers.dev`, previews, routes, custom domains, schedules, Logpush and Worker observability are disabled (`deployment-contract.json`).
- R2 public access is disabled and no CORS rule exists ([staging record](../architecture/cloudflare-staging.md)).
- Offline validators reject unknown fields, non-canonical JSON and records over 4,096 bytes (`empirical/contract.mjs`; `native/contracts/src/collective_empirical.rs`).
- The closed fixture service (not deployed) uses a shared staging credential with constant-time comparison, a global request budget not keyed to any client, and pause controls for ingestion, training and publication (`collective/cloudflare/closed/service.mjs`, `ledger.mjs`).
- Git publication checks scan for private paths, device identifiers and credentials ([SECURITY.md](../../SECURITY.md)).

Not implemented: production authentication, key management, an incident procedure and an operational kill switch (S04.1 open).

## 12. OPEN items before approval

1. Independent legal, privacy, ethical and rights review (S03.1). S03.2 depends on S03.1 (`docs/progress.json`); approval without it conflicts with ADR-004 §5.
2. Controller and processor roles; jurisdiction; representative.
3. Lawful basis; consent conditionality; ePrivacy Article 5(3).
4. Approved field projection and generalization of rare hardware.
5. Pilot domain scope (S03.3).
6. Retention for records, archives, backups, derived models, releases and logs.
7. Server-side withdrawal, erasure and correction without identifiers.
8. Provider terms, processing agreement, sub-processors and transfer mechanism.
9. Worker execution and log location.
10. Billing plan and free-allowance hard stop (UNVERIFIED).
11. Kill switch and incident procedure (S04.1).
12. Private contact channel for data-protection requests.
13. Public release licence and anonymization criteria.
14. Whether a data protection impact assessment or ethics oversight is required.
15. Account-free authorization and abuse resistance; today only a shared staging credential exists (CR-001 §9).
16. Disclosure of resource and energy cost; fair treatment of limited hardware and rejected contributions (ADR-004 §3).
