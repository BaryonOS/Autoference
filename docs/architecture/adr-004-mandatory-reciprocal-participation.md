# ADR-004: Free through contribution — official research application

- **Date:** 2026-12-08
- **Status:** maintainer-directed product decision; prospective licensing and operational activation remain gated.
- **Scope:** the future official Autoference research application (including the Essential/Rust/Tauri direction) and its collective service, not a retroactive change to existing software or dataset rights and not a change to the BaryonOS repository.
- **Supersedes:** the two-mode product policy in [ADR-001](adr-001-reciprocal-participation.md) and earlier CR-001 revisions, and the corresponding participation-policy language in ADR-002. Preserves their scientific, privacy, safety, local-authority and open-science requirements.
- **Amended:** 2026-12-17 by maintainer decision: the narrower variant of option B in §3 of the [collective pilot legal pre-assessment](../legal/collective-pilot-legal-preassessment.md), adopted after an independent AI review found the first option B draft not defensible. The official application remains free of monetary charge. Without contributing, users keep local hardware discovery, benchmarking, automatic AI model selection and local inference optimization, and they receive the published collective recommendations and qualified community-derived profiles. Recommendations are matched on the device against a downloaded catalog, so retrieving them sends no hardware data. Contributors receive earlier or live access to new recommendations and profiles, and the functions that technically need their own results: coordinated experiments and qualification of a profile on their own machine. Consent to contribute is asked separately from accepting the terms, per purpose, and can be withdrawn with one action in the same interface. Contributions are minimized results of generated (synthetic) workloads, including multi-domain hardware research and configuration-transition experiments that inform the BaryonOS Settings Autopilot. The amendment adds no paid tier, subscription, permanent device identifier or identifiable telemetry. The complete research mission of ADR-002, ADR-003, ADR-005 and ADR-006 is unchanged. This supersedes the former rule that declining exits the optimization workflow and that no nonparticipating mode exists, including where ADR-005, ADR-006, `ROADMAP.md`, `docs/ROADMAP.md` and `docs/progress.json` repeat it. Reason: under GDPR Art. 7(4) and EDPB Guidelines 05/2020 (paras 26-27, 35-37 and 46-54), access that does not need the user's own data but is made conditional on consent is unlikely to be freely given, while exclusive early access is treated as a permissible incentive. This variant does not by itself establish compliance with the GDPR or the ePrivacy Directive. S03.1 must still verify the participation condition, the data processing, withdrawal behavior and the line between local, published and contributor functions.
- **Related:** [CR-001](reciprocal-research-participation.md), [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md), [AW-P1](../../research/protocols/autonomous-workload-v1.md), [NOTICE](../../NOTICE.md).

**Free through contribution. Learn collectively. Optimize individually.**

## 1. Product decision

The intended official Autoference research application is free of monetary charge because participants contribute scientifically useful hardware and software optimization research to the collective knowledge base. Contribution is never hidden or optional telemetry: it is a knowing, separately consented research contribution, subject to a lawful, reviewed implementation. Everyone receives local optimization and the published collective knowledge; contributors also receive earlier or live access and the functions that need their own results (amendment of 2026-12-17).

The intended future product has one participation model, not separate Private and Community editions. A user who declines to contribute keeps the local functions and the published collective knowledge listed in the amendment above. A participant who consents to contribute also receives the contributor functions; eligible research results are contributed automatically within the disclosed scope, without a new prompt after every experiment where legally permitted.

Keep the official application and research methods publicly inspectable. The intended new application distribution is **source-available**, with a separately reviewed licence and terms appropriate to this product model, rather than describing restrictions on software use as OSI-approved open source. No advertisements, monetary subscription, sale of user data, commercial profiling or unrelated surveillance form part of this model.

This is an adopted product direction, not a determination that the contribution condition is lawful in every jurisdiction. It is not an operative software licence, participant agreement, privacy notice or authorization to activate collection.

## 2. Existing rights and licensing transition

The existing [MIT licence](../../LICENSE), copyright notices, applicable third-party licences and published data/documentation rights remain effective. Previously granted MIT permissions cannot be revoked merely by changing project policy. Existing MIT recipients may continue to use, modify, redistribute and independently operate their copies, including nonparticipating forks, subject to applicable licence terms. The current local development/benchmark software remains usable under its present licence; do not introduce a participation lock or automatic transmission into that code by interpreting this ADR as a licence amendment.

Before distributing the new official product under restrictive terms:

1. Inventory source ownership, contributor rights, inherited MIT material and notices, dependencies, assets, data rights, build outputs and relevant distribution/platform requirements.
2. Identify precisely which new components and distribution artifacts can lawfully be placed under new terms; preserve all upstream and previously granted rights.
3. Obtain a reviewed source-available licence and separately intelligible research participation terms, with accurate scope and licence metadata. Assess enforceability, interoperability, GitHub public-repository terms and applicable statutory rights. Do not restrict existing MIT components or licensed datasets contrary to their grants.
4. Obtain explicit maintainer approval for the final texts and release boundary. Only then change licence files or package metadata where applicable. A public repository alone does not determine the licence.

Do not claim that existing MIT forks can be prohibited, that all public source is restricted, or that BaryonOS has changed licence. The current repository's licence and notices remain authoritative until a rights-cleared transition is approved.

## 3. Participant lifecycle and offline resilience

| State | Required product behavior after lawful activation |
| --- | --- |
| First launch / terms not accepted | Show the purpose, reciprocal terms, exact allowed data schema/examples, resource implications, recipients, rights and withdrawal. No research submission before affirmative, separate consent to contribute and any other legally required authorization. Declining keeps local optimization and the published collective knowledge; only the contributor functions stay closed. |
| Active participant | Run only locally authorized experiments; automatically prepare, validate and contribute eligible minimized results within the approved scope. Display contribution status and inspectable payloads. |
| Network/service unavailable | Preserve the best compatible local profile, safe local operation and bounded local pending contributions. No online kill switch, forced retest or degradation of previously obtained configurations. Retry only while authorization is valid and relevant privacy/retention gates pass. |
| No novel safe experiment available | Reuse eligible known profiles; do not manufacture redundant work, fabricate observations or require an arbitrary contribution quota. Negative scientifically valid outcomes also contribute knowledge. |
| Withdrawal / participation ended | Stop future research transmission, cancel pending sends and revoke any applicable transmission authorization; end the contributor functions (earlier or live access, coordinated experiments, qualification runs); local optimization and the published collective knowledge continue. Keep previously obtained local configurations, user-owned models, results and existing licence rights. Do not disable or slow independently running local AI or delete user assets. |
| Material purpose/schema/terms change | Stop affected transmission until renewed assessment and any required renewed informed authorization. Never silently broaden the allowed contribution. |

Participation acceptance is not permission to run indefinite background compute, change privileged settings or access other software. Research execution always requires separately bounded local authorization and the independent safety/quality supervisor. Do not require per-device accounts, persistent IDs, tracking, upload quotas, positive results, minimum benchmark counts or needless tests as proof of contribution. Fair treatment of resource-limited hardware, rejected contributions, offline participants and legitimate absence of novel work must be defined before release.

## 4. Data and scientific invariants

Only scientifically necessary, approved, minimized hardware/software/model/protocol/parameter and generated-workload descriptions, qualified measurements, coded negative outcomes and nonidentifying scientific provenance are eligible for the collective research corpus. No personal data, observed actual computer usage, foreground applications, documents, real-user input, personal AI prompts/outputs, browsing history, persistent machine/installation identifiers, identifying hardware fingerprints or raw private logs may enter it. Research IP retention is prohibited. Do not use actual user behavior as a workload generator.

Evaluate linkability, rare hardware combinations and transient transport metadata. Reject or appropriately generalize payloads that cannot satisfy the approved privacy boundary. Do not assert anonymity from removal of direct identifiers alone. Separate unavoidable and separately justified access/transport administration from scientific records. No persistent device identity may be introduced to enforce reciprocity or deduplicate experiments.

All ADR-002 and ADR-003 requirements remain binding: content-based experiment deduplication, protected independent exploration, negative-result retention, qualified incumbent protection, local fallback and rollback, autonomous generated workloads, domain-specific quality/safety/correctness, and independently validated BaryonOS-native policies. Contribution requirements cannot bypass safety, quality or authorization gates. A central recommendation is declarative evidence or a hypothesis, never remote execution authority.

## 5. Mandatory pre-activation review

Before implementing or activating restrictive distribution/operational participation, obtain independent legal, privacy, ethical and security assessment and maintainer approval. Review at least:

- Copyright, contributor and dependency rights, public-repository platform terms and the final source-available licence boundary.
- Applicable privacy and electronic communications law, including GDPR where personal data are processed, lawful basis, freely given consent where relied upon, conditionality and withdrawal (GDPR Article 7(4)), and ePrivacy Directive Article 5(3) and national implementation (including Dutch Telecommunications Act Article 11.7a). Terminal-equipment rules may apply even where the research payload is not personal data. Participation agreement and legal consent are distinct.
- Consumer/digital-service and distribution rules, fairness and transparent disclosure of the nonmonetary exchange, actual resource/energy costs, applicable user rights and accessibility.
- Concrete end-to-end data inventory, data minimization, re-identification threat model, transport and logging behavior, retention/deletion, controller/processor roles, rights and any required impact assessment, and institutional research/ethics requirements where applicable.
- Security, contribution provenance, abuse and replay resistance without persistent device identifiers; independent local authorization, queue cancellation, outage and withdrawal tests.

If the contribution condition for contributor functions cannot lawfully be implemented, block its activation and return the product-policy conflict to the maintainer; do not evade legal requirements by relabeling consent as contractual acceptance. Do not silently restore a different product model or silently impose unlawful restrictions.

The offline knowledge-store, autonomous workload engine and existing MIT local research development continue independently while these decisions are resolved. No network service, automatic data submission, mandatory access enforcement, new licence text or BaryonOS change is authorized by this documentation change.

## 6. Implementation and acceptance criteria

Design participation states and UI offline with synthetic payloads and no network effects. Verify affirmative acceptance and decline, default-deny transmission, schema/allowlist rejection, bounded queues and idempotent retry, service outage, authorization expiry/change and withdrawal cancellation, no personal-data fields, no permanent device IDs, no unrelated process control and no loss of prior incumbents or user assets. Keep licence and research-participation acceptance distinct from physical-execution authorization.

Before any release enabling the new product model, independently verify all approved terms, actual build licence scope, data flow and privacy/security review, safe physical operation, accessibility of disclosure and withdrawal, scientific validity and lawful behavior in the supported jurisdictions. Do not claim production readiness, compliance, empirical benefit or successful testing from this ADR.

## References

- Open Source Initiative. (2024). [The Open Source Definition](https://opensource.org/osd).
- GitHub. (n.d.). [Licensing a repository](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository).
- European Parliament & Council of the European Union. (2016). [Regulation (EU) 2016/679](https://eur-lex.europa.eu/eli/reg/2016/679/oj), Article 7 and Recital 26.
- European Data Protection Board. (2020). [Guidelines 05/2020 on consent under Regulation 2016/679](https://www.edpb.europa.eu/documents/guideline/guidelines-052020-on-consent-under-regulation-2016679_en).
- European Data Protection Board. (2024). [Guidelines 2/2023 on technical scope of Article 5(3) of ePrivacy Directive, version 2.0](https://www.edpb.europa.eu/documents/guideline/guidelines-22023-on-technical-scope-of-art-53-of-eprivacy-directive_en).
