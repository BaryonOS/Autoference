# Reciprocal research participation and collective learning

**Specification:** CR-001, revision 1.0, 2026-12-07  
**Status:** adopted project principle and proposed future architecture; no operational Community Research Network, telemetry, contribution client, access mechanism or hosted service is implemented or authorized by this specification.  
**Scope:** Autoference, independent of the BaryonOS operating system.

## 1. Purpose and research premise

Autoference shall remain freely available and open-source. Participants who voluntarily contribute scientifically valid, privacy-preserving experimental observations may benefit from the accumulated knowledge of other participants through a shared research infrastructure. The objective is an international research network capable of improving predictive accuracy, configuration selection, hardware-aware optimization, understanding of interactions, cross-environment transfer and experimental coverage while reducing redundant measurements and total optimization cost. Its benefits remain hypotheses, not established findings.

Hardware similarity is not identical hardware identity: different architectures may share useful performance characteristics, while nominally identical products may behave differently under different engines, models, memory hierarchies, drivers or workloads. Collective knowledge must be challengeable by new local experiments. Protected random, novelty and interaction exploration, including apparently unpromising configurations, remains a binding research principle. Historical observations guide candidate selection; they do not establish the boundaries of inquiry.

## 2. Equal local software access and reciprocal hosted participation

The two intended operating modes are equally free of charge; they describe future participation policies, not current CLI switches.

| Capability | Private Mode | Community Research Mode |
| --- | --- | --- |
| Complete local software and open-source licence rights | Unrestricted under applicable licence | Identical |
| Local benchmarking, adaptive and predictive models, safety and quality validation | Complete | Identical |
| Local experiment storage, results and previously obtained configurations | Retained under user control | Identical |
| Research telemetry or remote contributions | None | Explicitly authorized, minimized contributions only |
| Centrally hosted live database, predictive and similarity services, transfer-based recommendations and distributed coordination | No participation entitlement assumed | Additional access may follow a valid voluntary research contribution |
| Local execution, resource budget and veto | User and independent local supervisor | Identical |

Private Mode shall be the default state before affirmative participation authorization. It must not initiate research network communication, require accounts or keys, or degrade performance, model quality, search efficiency or local functionality to encourage participation. The local optimizer must continue operating if the hosted service is unavailable. Participation cannot be required to exercise software or published dataset licence rights.

The reciprocal model concerns access to the operational hosted infrastructure and its continuously updated knowledge, not ownership or licensing of the underlying software or published science. A contribution does not imply a positive result, purchase, minimum throughput or a specific type of device. The criteria for scientific validity, hosted access, renewal, fair treatment of failures and resource-constrained participants, abuse handling and appeals remain unresolved. No minimum contribution size, cadence, compulsory renewal, time-limited entitlement or restrictive access term is adopted. Any such policy requires justification, independent assessment and maintainer approval before implementation. Free local access alone does not establish legal freedom of consent for participation in the hosted service.

Users must be able to stop future participation and retain all local capabilities, results and previously obtained local configurations. No remote revocation, deletion or artificial slowing of those assets is permitted. Future access to continuously updated hosted resources after withdrawal is a separate open governance question; applicable rights and published licence grants must not be restricted.

## 3. Proposed architecture and trust boundaries

All components below are **proposed**. The existing local benchmark path and independent Safety Supervisor remain authoritative and unchanged. Component names specify responsibilities, not selected technologies, APIs or deployments.

| Component | Proposed responsibility and boundary |
| --- | --- |
| Community Research Network | Voluntary exchange of versioned contributions and recommendations between participants and hosted services; no inbound execution channel. |
| Privacy Engine | Local allowlist projection, minimization, redaction, risk-aware generalization and preview of the exact proposed export. Reject unknown or disallowed fields by default. |
| Consent Manager | Separate, purpose-specific participation and transmission authorization; withdrawal, settings and notice version management. Account-free options remain open. |
| Research Contribution Validator | Schema, software/protocol provenance, consistency, duplicate handling, anomaly and quality checks; quarantine and adjudication. |
| Research Database | Versioned scientific observations, eligibility and uncertainty records, controlled access and correction lineage; separate from identity/access administration. |
| Hardware Similarity Engine | Compare approved capability representations; quantify distance, applicability and uncertainty without relying on persistent machine identifiers. |
| Transfer Learning Engine | Retrieve or adapt relevant evidence to warm-start a locally authorized optimization run; detect negative transfer and abstain. |
| Global Surrogate Model | Estimate feasible performance, cost and uncertainty from eligible observations; version inputs, model and evaluation. |
| Distributed Experiment Coordinator | Suggest complementary experiments using coverage, uncertainty, costs and underrepresented capabilities; never dispatch executable work. |
| Predictive Configuration API | Return typed, declarative, versioned parameter candidates, applicability limits, uncertainty and evidence references; no arbitrary commands or code. |
| Research Data Governance Layer | Define stewardship, purposes, access, retention, privacy review, audit, correction, withdrawal, incident handling and independent oversight. |
| Open Research Dataset Exporter | Produce separately reviewed, versioned, appropriately anonymized public research artifacts and reproducibility metadata where lawful and scientifically justified. |

Conceptual contribution flow: local authorized benchmark and evidence -> locally minimized, schema-validated preview -> specific affirmative transmission decision -> authenticated transport (method not selected) -> validation/quarantine -> eligible research database -> versioned collective analysis and optional public export. A failure at any privacy, authorization or evidence gate blocks transmission or scientific admission. No raw runtime database, manifest, log directory or telemetry stream is a contribution payload.

Conceptual recommendation flow: participant requests an authorized research suggestion -> hosted service supplies a typed configuration with protocol, compatibility predicates, uncertainty, provenance and expiry/version metadata -> local client validates schema, known parameters and provenance -> local user authorizes execution -> unchanged local compatibility, admission, resource, watchdog, deadline and quality checks -> local experiment. A recommendation is a hypothesis, never an executable instruction or evidence of local safety. The exact wire format, trust and signing design, conflict handling and storage backend remain open.

There shall be no arbitrary remote code execution, shell commands, scripts, executable updates delivered as research recommendations, unsolicited remote tasks or privileged control channel. The infrastructure cannot authorize BIOS/firmware, clock/voltage, hardware protection, driver, kernel, security or other critical system changes, or alter the user's resource limits. A local rejection, withdrawal, deadline or safety stop cannot be overridden. Network failure, malformed/unknown data, stale recommendations or untrusted provenance must not impair local operation or permit execution. Server compromise must be included in the future threat model.

## 4. Distributed experiment coordination and collective methods

A future coordinator may prioritize complementary experiments using the reported hardware capabilities, eligible evidence coverage, open hypotheses, underrepresented architectures, unknown interactions, prediction uncertainty, expected information gain, total computational cost and scientific relevance. It may suggest a local confirmation of a well-supported configuration rather than repeat a broad search, or propose a different region of the feasible space. Replication remains necessary; repeated measurements cannot be declared redundant merely because the model expects agreement. Every recommendation must be evaluated under local constraints, with the current independent exploration policy protected. There is no shared scheduler authority over local machines.

Candidate research methods include similarity-based configuration retrieval, hardware embeddings, transfer and multitask learning, meta-learning, hierarchical Bayesian optimization, collaborative optimization, uncertainty-aware prediction, active learning, distributed design of experiments, quality diversity and protected exploration. A cold start remains a valid comparator and fallback. Meta-learning has been evaluated for initialization of hyperparameter search across datasets (Feurer et al., 2015); its relevance to inference hardware is a research question rather than demonstrated transfer. Federated learning offers an alternative to centralized raw-data learning (McMahan et al., 2017), but is not synonymous with anonymity and does not by itself protect against manipulated model contributions (Bagdasaryan et al., 2020). It is an optional method for assessment, not an architectural commitment.

Compare candidate methods on held-out environments, prediction error/calibration, safe validated improvement per total elapsed second, independent discovery probability, coverage, transfer failures, communication/compute overhead, scientific reproducibility, implementation complexity and privacy exposure. Freeze evidence/model versions before each confirmatory comparison and separate the training and evaluation strata. Do not equate exact-signature local resume with cross-device learning. Negative transfer must be observable; support uncertainty-aware abstention, cold-start fallback and independent local confirmation. See the [collective research questions](../../research/questions/collective-learning.md) and [prospective evaluation protocol](../../research/protocols/collective-learning-v1.md).

## 5. Privacy by design, data minimization and governance

The following is a requirements inventory, not an approved collection schema. Each field requires a documented purpose, granularity, privacy risk, retention and access assessment. Exclude fields that do not demonstrably improve scientific interpretation or necessary operation.

| Potential data family | Examples and minimization considerations |
| --- | --- |
| Processor and accelerator capabilities | CPU/GPU architecture and model, cores/threads, cache topology, instruction sets, accelerator capabilities; generalize rare combinations where feasible. |
| Memory and interconnect | RAM/VRAM capacities, memory characteristics and measured bandwidth, interconnect capabilities; no serial numbers or persistent identifiers. |
| Software and model | OS/kernel/driver/engine versions, Autoference version and revision, public model identifiers and quantization, benchmark protocol identifiers; no private model names, private paths or unreviewed full binary/model hashes when linking risk is unnecessary. |
| Experimental design | Allowed configuration values, public workload and protocol IDs, context capacity and actual occupancy, repetitions and relevant seeds; no user prompts, generated content or private source. |
| Measurements and outcomes | Generation/prefill throughput, execution time, relevant thermal/energy observations, quality and safety outcomes, uncertainty and negative/failed attempts; transmit sanitized summaries or coded reasons, not raw logs. |
| Scientific provenance | Random nonpersistent experiment/submission references, schema/version and evidence status, necessary revision/checksum metadata, permitted timing precision; assess linkability and use coarser timestamps when sufficient. |

Never collect or retain IP addresses as research identifiers, MAC addresses, serial numbers, persistent machine identifiers, usernames, hostnames, geographical locations, personal filesystem paths, personal documents, private source code, private prompts, conversation histories, credentials, API keys, unfiltered diagnostic logs or other unnecessary identifying information. Do not sell research data or use them for advertising, commercial profiling, unrelated surveillance or unrelated secondary purposes.

Combinations of capability fields, versions, performance traces and timestamps may permit fingerprinting, singling out, inference or linkage even after removal of direct identifiers. Pseudonymized data may still be personal data; anonymity requires assessing reasonably likely means of re-identification, not simply omitting names (European Parliament & Council of the European Union, 2016, recital 26, arts. 4–5). Treat uncertain classifications conservatively. Assess field ablation, generalization, rare-cohort suppression, aggregation and, when suitable, formal privacy guarantees against explicit threat models. Quantify loss of prediction accuracy and research utility, including performance on rare hardware. Neither hashing nor federated learning automatically establishes anonymity.

Network components may transiently process source IPs as necessary for communication. Design against avoidable retention and research linkage across the client, application servers, reverse proxies, access/error logs, backups, monitoring and external providers. Assess unavoidable operational metadata, narrowly scoped security retention where lawfully justified, separation from research records, access limits and deletion. No assumption of IP-free networking or anonymity is made. Provider contracts, cross-border transfers, retention enforcement and residual exposure require review.

The future governance layer shall maintain purpose and field inventories, roles and responsibilities, access review, encryption and key management requirements, audit/correction and withdrawal procedures, retention schedules and incident response. Distinguish the live research database, consent/access records and public exports. Minimize any authorization tokens and separate them from research payloads; do not introduce persistent device IDs to solve participation or deduplication. Investigate account-free mechanisms, per-contribution receipts and privacy-preserving eligibility proofs; assess replay, revocation, fraud resistance, linkability and whether withdrawal can be implemented without collecting more identifiers. No mechanism is selected.

## 6. Voluntary informed participation and legal/ethical gates

Downloading, installing or running Autoference, accepting its open-source licence or using local inference is not consent to research transmission. Before transmission the interface must provide a clear account of purpose, data categories and exact proposed contribution, intended use, recipients/processors, retention, privacy risks, access and eligibility terms, withdrawal procedures, applicable rights and the distinction between local use and the hosted programme. The user must be able to inspect, decline and, where feasible, omit optional fields without accidental transmission. Material changes of purpose or payload require renewed assessment and any applicable renewed authorization. Withdrawal must be easy and stop future transmission, including queued contributions; explain the treatment of retained records, derived model versions, public releases, backups and any applicable rights and limitations before participation. Do not promise that already lawfully anonymized or openly redistributed records can always be recalled.

Before operational collection, establish applicable jurisdictions and lawful basis, controller/processor roles, notice and rights procedures, data-protection-by-design and default controls, security measures and whether a data protection impact assessment or research-specific safeguards are required (European Parliament & Council of the European Union, 2016, arts. 5–7, 12–22, 25, 28, 32, 35, 44–49, 89). The proposed relationship between valid research contributions and access to hosted services requires particular assessment of conditionality, genuine choice and potential detriment if consent is relied upon (European Data Protection Board, 2020). Do not assume a research exemption, that reciprocity is automatically lawful, or that removing direct identifiers resolves the legal question. Participation authorization and legal basis are distinct questions. Obtain independent privacy, security, legal and ethical review, document findings and mitigations, and obtain maintainer approval before activating any contribution, consent system or hosted service. Retention periods, participation renewal, access rules, eligibility mechanisms, vulnerable-participant safeguards, institutional stewardship and any applicable ethics oversight remain open. This specification is not a legal opinion, ethics approval or compliance certification.

## 7. Scientific integrity and admission of contributions

Only experiments demonstrably executed using Autoference under an identified software revision and benchmark protocol may be classified as Autoference-generated empirical research results. A self-reported version string is not proof of execution. Earlier baryon_ai_benchmark.py and other external results are not Autoference research outcomes; do not automatically import or publish them. The current explicit local opt-in for unscored external configuration hypotheses does not authorize collective ingestion or publication. Synthetic fixtures, simulated tests and external literature must remain distinguishable from measured physical results.

Investigate validation of schema and field semantics, provenance/version and workload identity, context capacity versus occupancy, quality/safety eligibility, counter consistency, units, duplicate/replay submissions, uncertainty, hardware confounders and exploratory versus confirmatory status. Use explicit status classes for accepted observations, negative/failed attempts, rejected submissions and quarantined anomalies; failure does not imply zero throughput. Validate or independently repeat unexpected positive and negative observations; do not reject a valid anomaly solely because it contradicts a predictor. Preserve scientifically valuable negative results and retain correction lineage; suspected poisoning requires bounded quarantine, investigation and review, not automatic promotion. Evaluate validation and poisoning defenses with controlled synthetic/adversarial tests and independent reproduction. No validator can be assumed to prove a physical measurement from a self-report alone.

Separate incoming evidence, eligibility for a particular model/training split, processed features and released conclusions. Record versioned derivations, uncertainty, missingness, exclusions, correction and validation decisions. Do not mix incompatible protocols, models or fidelity levels without an explicit design. Preserve independent scrutiny through reproducible methods, evidence references, uncertainty and appropriately reviewed public artifacts. See the existing [evidence registry](../../research/results/evidence.md) and [data policy](../../datasets/README.md).

## 8. Open science, access and sustainability

Public source code, local algorithms, research methodology, questions and hypotheses, experimental protocols, scientific publications and validated conclusions, limitations and negative findings remain publicly accessible. Release appropriately anonymized research datasets when scientifically, legally and ethically justified, under their stated licences; no restriction may contradict those grants. Controlled access to the live database, continuous prediction, recommendation and coordination services may be limited to participants subject to approved reciprocal terms. Hosted restrictions must not prevent independent assessment of public conclusions: publish enough reproducible evidence, metadata and methods, with independently reviewable access arrangements if needed, or explicitly limit the claim when evidence cannot be scrutinized.

Investigate noncommercial stewardship, transparent infrastructure costs, community governance, conflict-of-interest management, independent review, reproducibility access, abuse appeals and continuity of public assets if hosted services cease. No monetization, advertising, data sale or commercial service is authorized. Hosting, funding, operator identity and service-level commitments remain unspecified.

## 9. Development gates and unresolved decisions

1. Continue current local software development and physical validation independently. This specification is not a release dependency and changes no benchmark execution.
2. Define privacy threat model, minimization and contribution provenance requirements using synthetic/offline fixtures; investigate legal basis, ethical oversight, governance and reciprocal access conditions. Do not collect participant data.
3. Compare offline collective prediction and hardware-representation methods using approved, appropriately governed evidence only. Evaluate validity, uncertainty, negative transfer, fairness, privacy utility and full experimental costs.
4. After independent review and separate authorization, design and test a disabled-by-default local preview/consent boundary, contribution validation, data lifecycle and security controls. Do not enable transmission without approval.
5. A separately authorized limited pilot may assess research participation and declarative coordination only after verified privacy, security, safety and governance gates, including withdrawal tests, abuse resistance and independent oversight. Expansion requires prospective evidence, not expected gains.

Open choices include data schema/granularity and retention, lawful basis/jurisdiction, controller and host, participation/access and renewal terms, account-free authorization and fraud resistance, proof of execution and deduplication without device identifiers, storage and model design, privacy–utility thresholds, public release and correction/withdrawal procedures, coordinated scheduling policies, sustainable governance and evaluation thresholds. These are decision gates, not silently adopted policies.

No telemetry, registration, authentication, external transmission, database or API deployment, remote execution, data collection, commercial service or modification of current inference code is authorized by this document.

## References

Bagdasaryan, E., Veit, A., Hua, Y., Estrin, D., & Shmatikov, V. (2020). How to backdoor federated learning. In S. Chiappa & R. Calandra (Eds.), *Proceedings of the twenty-third international conference on artificial intelligence and statistics* (Vol. 108, pp. 2938–2948). PMLR. https://proceedings.mlr.press/v108/bagdasaryan20a.html

European Data Protection Board. (2020, May 4). *Guidelines 05/2020 on consent under Regulation 2016/679* (Version 1.1). https://www.edpb.europa.eu/documents/guideline/guidelines-052020-on-consent-under-regulation-2016679_en

European Parliament & Council of the European Union. (2016). Regulation (EU) 2016/679 of the European Parliament and of the Council of 27 April 2016 on the protection of natural persons with regard to the processing of personal data and on the free movement of such data, and repealing Directive 95/46/EC (General Data Protection Regulation). *Official Journal of the European Union, L 119*, 1–88. https://eur-lex.europa.eu/eli/reg/2016/679/oj

Feurer, M., Springenberg, J. T., & Hutter, F. (2015). Initializing Bayesian hyperparameter optimization via meta-learning. *Proceedings of the AAAI Conference on Artificial Intelligence, 29*(1), 1128–1135. https://doi.org/10.1609/aaai.v29i1.9354

McMahan, H. B., Moore, E., Ramage, D., Hampson, S., & Agüera y Arcas, B. (2017). Communication-efficient learning of deep networks from decentralized data. In A. Singh & J. Zhu (Eds.), *Proceedings of the 20th international conference on artificial intelligence and statistics* (Vol. 54, pp. 1273–1282). PMLR. https://proceedings.mlr.press/v54/mcmahan17a
