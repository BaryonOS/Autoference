# Collective pilot: legal pre-assessment (evidence for S03.1)

> **Not legal advice.** This is an AI-prepared assessment from primary law and official guidance, one part of the documented assessment that S03.1 asks for. It approves nothing, does not change the status of any criterion in `docs/progress.json` and does not authorize transmission, activation or collection. Activation needs the conditions in [ADR-011](../architecture/adr-011-reciprocal-research-programme.md) and a separate decision by the maintainer.

Reviewed against `origin/main` at `bc9ce56` on 17 December 2026. Companion to the [privacy notice draft](privacy-notice-draft.md) and the [participant terms draft](participant-terms-draft.md). Two separate fresh-context AI reviews, of the first version and of §3, have been incorporated. They are not professional legal review either. Section 3 was adapted on 22 December 2026 to the participation model of ADR-011; sections 1 and 2 were not checked again.

## 1. What the code does today

- **Hosted fixture service.** It accepts only fixture-shaped bodies with `source: "generated_fixture"` (`collective/cloudflare/closed/contracts.mjs`, `normalize`). A body with empirical fields is refused with HTTP 400 `unknown_or_missing_field`, because the field check runs first. A fixture-shaped body with any other source gets HTTP 403 `empirical_ingestion_disabled`. The hardware context is three synthetic integers derived from a fixture group number.
- **No projector for real hardware.** No projector exists for real hardware. An offline fixture projector exists (`collective/cloudflare/empirical/scalar-cpu-fixture.mjs`, schema `collective-offline-scalar-cpu-fixture-v1`).
- **Offline validators.** The offline empirical validator (`collective/cloudflare/empirical/contract.mjs`, with a Rust twin in `native/contracts/src/collective_empirical.rs`) accepts exact values:
  - `cores`, `threads`, `memory_mib` and `vram_mib` as integers;
  - exact metric values;
  - several digests, including `accelerator_class_sha256`, `link_class_sha256`, `build_sha256` and `affinity.cache_class_sha256`.

  This is a validator, not a minimization decision. Its `identity()` also derives a `context` key: a digest of the exact hardware object, which would be a stable configuration identifier across experiments.
- **Fixture service storage.** It keeps raw result payloads immutable in D1. Raw payloads sit in `staging_results`, which has no time column; `staging_snapshots` and `staging_jobs` carry a second-resolution `created`, and `staging_attempts` and `staging_jobs` carry a lease `expires` (`collective/cloudflare/closed/schema.sql`). Immutability is an application rule and a schema comment, not a database trigger. Its R2 writes are write-once at application level (`onlyIf` etag condition), but objects remain deletable.

The findings below set requirements for a future projector and service. They do not assess bytes that are actually sent.

## 2. Applicability findings

| # | Finding | Source | Status |
| --- | --- | --- | --- |
| A1 | Article 5(3) of the ePrivacy Directive (2002/58/EC) covers information in terminal equipment whether or not it is personal data. | EDPB Guidelines 2/2023 on the technical scope of Art. 5(3) ePD, version 2.0, adopted 7 October 2024, paras. 9–10, citing CJEU C-673/17 *Planet49*. | Checked in the guideline text |
| A2 | Software distributed to a terminal that reads stored information and proactively calls an API endpoint is "gaining access" within Art. 5(3). An Autoference client that reads local hardware facts and sends them to the collective service matches this description. | Same guideline, paras. 32–33; information produced by local processing is covered (paras. 52–53), and there is no minimum persistence (para. 37). | Checked in the guideline text; application to Autoference is this assessment's view |
| A3 | Art. 5(3) needs prior consent unless the access is strictly necessary for an information society service explicitly requested by the user. Contributing data to a collective research corpus that serves other participants is unlikely to be "strictly necessary" for the service the contributing user requested. The guideline does not address the exemptions (para. 4). Article 29 Working Party Opinion 04/2012 (WP194) §2.2 requires a positive user action requesting a service with a clearly defined perimeter, and strict necessity; its §4.3 holds that first-party analytics are not exempt. | Art. 5(3) ePD, second sentence, quoted in footnote 4 of the guideline; WP194 §2.2 and §4.3. | Assessment; not independently confirmed |
| A4 | Because A1 applies regardless of personal data, the question whether a contribution is anonymous does not remove the terminal-equipment rule. Art. 5(3) has no one-stop shop: each Member State's transposition, and the UK's PECR, applies to its own users. The Dutch transposition, Telecommunications Act Art. 11.7a, was read in the BWB repository (§3.2.1). | A1; Tw Art. 11.7a. | Dutch text checked; other national texts not checked |
| A5 | Every request reaches the controller's own Worker with the client's IP address in transit, whether or not anything is logged or stored. GDPR Recital 30 names IP addresses as online identifiers. The controller therefore processes IP addresses at least transiently. Provider logging and the provider's own role are separate open questions (notice §5, §7). | Regulation (EU) 2016/679, Recital 30 and Art. 4(1); CJEU C-582/14 *Breyer*, ruling point 1 (conditional on legal means to identify; §3.3). | Assessment; GDPR text not re-fetched, *Breyer* checked |
| A6 | Minimized hardware and outcome fields can single out a rare configuration (GDPR Recital 26; [linkability fixtures](../architecture/security-privacy-linkability-fixtures.md)). No anonymity claim can be made before the projector exists and the release rule in §4 is tested. | GDPR Recital 26; repository fixtures. | Open |
| A7 | Consent under the ePrivacy Directive takes the GDPR meaning, so where consent is the basis for terminal access, it cannot be a condition of use (EDPB Guidelines 05/2020, para. 39), whether or not the payload is personal data. Withdrawal must be as easy as giving consent (Art. 7(3)). | Art. 2(f) ePD read with GDPR Art. 94(2); text not re-fetched. | Assessment; not independently confirmed |
| A8 | Cloudflare's customer DPA (version 6.4, effective 3 April 2026) attaches to an "Enterprise Subscription Agreement, Self-Serve Subscription Agreement or other written or electronic agreement for the Services". It incorporates the 2021/914 SCCs (Modules Two and Three). The Self-Serve Subscription Agreement takes effect on use of the services, defines Free Services (§2.6) and incorporates the DPA by reference (§6.1). The DPA text does not mention Free plans. Coverage of a Free account follows from that chain; this is this assessment's reading. An updated agreement takes effect on 15 January 2027. | cloudflare.com/cloudflare-customer-dpa and cloudflare.com/terms. | Assessment; account's accepted version not checked |
| A9 | Identifiability is assessed per person and per controller. Pseudonymised data are not personal data for every person in all cases, but they are personal data for a recipient that may have means reasonably allowing attribution, such as cross-checking with other data at its disposal. | CJEU C-413/23 P *EDPS v SRB*, 4 September 2025, paras. 85–86 (read through CELLAR). | Checked in the judgment text; it concerns pseudonymised data under Regulation 2018/1725, whose definition matches the GDPR, so applying it to public anonymous releases is an analogy |

## 3. Reciprocal participation model: processing operations and legal obstacles

**Model assessed.** [ADR-011](../architecture/adr-011-reciprocal-research-programme.md) replaced ADR-004 on 22 December 2026. The official application is meant for participants in the research programme, and joining is voluntary. Joining, local research and transmission are separate choices. A participant sends automatically within conditions approved beforehand, per contribution, or not at all, and the three choices have the same functions. The research database holds only genuinely anonymous research results: hardware capability profiles, randomly generated per-experiment identifiers, synthetic workload definitions, tested parameters, configuration transitions, performance, energy, thermal, stability and failure results, qualified profiles, and confidence and uncertainty. It holds no names, accounts, IP or MAC addresses, serial numbers, persistent device or installation identifiers, usage histories, personal files, identifiable telemetry, or identifiers derived from personal or device data. The participation-variant amendment proposed earlier in this pull request is withdrawn and reverted.

This section evaluates that model operation by operation. It is an AI-prepared assessment, not legal advice.

### 3.1 Processing operations

| # | Operation | Personal data? | Legal frame | Finding |
| --- | --- | --- | --- | --- |
| P1 | Joining the programme by accepting its terms | No, if no account or identifier is created | Contract and consumer law; ADR-011 §1 and §2 | No obstacle found to joining as such, provided no consent under the GDPR or the ePrivacy Directive is bundled into it (see O1). Calling the application "free" needs clear disclosure of the compute, energy and contribution it requires (ADR-011). Directive (EU) 2019/770, Art. 3(1), covers payment of a price or provision of personal data; anonymous contributions fall under neither (§3.2.1). Directive 2005/29/EC was not checked. |
| P2 | Running bounded synthetic workloads on the device | No | Local authorization and the independent supervisor (ADR-003) | No obstacle found. This is a function of the application the user installed. |
| P3 | Reading hardware facts and results locally and projecting them (§5) | Possibly: exact hardware facts can identify a device wherever they are stored | Whether the project is a controller for processing that stays on the person's own device and that it cannot access was not assessed | No obstacle found while the projection runs on the device and the project receives nothing. |
| P4 | Sending the projected contribution to the collective service | The payload: no, if O3 holds. The request: yes, see P5. | ePrivacy Directive Art. 5(3). Results of programs executed on the terminal are "stored information" (EDPB Guidelines 2/2023, para. 39). Information produced locally is covered (paras. 52–53), so neither "it is not stored" nor "it is generated on request" removes the rule. The rule applies whether or not the data are personal (paras. 9–12; A1). | Consent, separate from joining and without loss of functions (O1) |
| P5 | Network layer: IP address, timing and request metadata at Cloudflare and the Worker | Yes (A5) | GDPR; Cloudflare as processor (A8) | Manageable without consent (O2) |
| P6 | Storage and release in the research database | Not if anonymous (GDPR Recital 26) | Outside the GDPR only if no means reasonably likely to be used can single out or link a contributor | Anonymity not yet demonstrated (O3) |

### 3.2 O1: terminal-equipment access for contributions (P4)

Article 5(3) permits access to stored information only with consent, or under one of two exemptions:

1. access for the sole purpose of carrying out the transmission of a communication;
2. access strictly necessary for an information society service explicitly requested by the user.

**Consent is the basis.** Consent under the ePrivacy Directive has the GDPR meaning (A7). The EDPB's guidance on consent says: "access to services and functionalities must not be made conditional on the consent of a user to the storing of information, or gaining of access to information already stored, in the terminal equipment" (Guidelines 05/2020, version 1.1, para. 39). Under ADR-004 participation, and with it transmission, was a condition of use, so valid consent was not available. Under ADR-011 it can be: a participant who does not send, or who withdraws, keeps the same functions. One point stays open. The official application is meant for participants in the research programme. Its functions work without joining, which supports a free choice, but no ruling on such a programme was found (ADR-011 §6). The payload's anonymity does not remove the need for this consent (A4).

What the design must show for this consent to be valid:

1. It is asked separately from joining and from local research, before anything is sent, with nothing preselected.
2. It names purpose, recipient, exact fields and retention, and shows an example of the exact message.
3. Refusing and withdrawing are as easy as accepting, at any time, and change no function and no result already obtained.
4. It is bound to the version of the terms and the message format. A material change needs a new choice.
5. The choices are presented without pressure. Showing the value of a contribution is fine; guilt, artificial limits and repeated prompts after a refusal are not.
6. A choice per contribution covers exactly that contribution.

`native/core/src/participation.rs` models these states offline. It is not a legal consent record.

**The exemption is not relied on.** Whether contributions could be "strictly necessary" for an explicitly requested information society service was examined on 17 December 2026 and remained open. That analysis is in the history of this file (commit `94f53b0e`). It is only needed again if transmission without consent were ever proposed.

**Technical requirements that stay, whatever the basis:**

1. Send only what the collective service needs: the projected result of an experiment. No diagnostics, crash data, update checks or other telemetry travel with a contribution or through the same channel.
2. Read only the hardware facts the projector needs (§5). Read no MAC address, serial number, file system, installed software or other stored information.
3. List every accessed or stored field with its reason in one contract file, including tokens issued by the service that the client keeps. CI can then verify that the client reads, stores and sends nothing else.
4. Match received recommendations locally against a downloaded release, so the receiving side needs no access to the terminal beyond the download.

Art. 5(3) has no one-stop shop, so national transpositions apply in every Member State where the application is used, and PECR in the UK. In the Netherlands the ACM supervises Tw Art. 11.7a, and the AP supervises the GDPR, which covers the network-layer data in O2.

### 3.3 O2: network-layer personal data (P5)

Each upload reaches the Worker with the client's IP address. The controller processes it at least transiently (A5).

**Legal basis.** The basis is not consent. Delivering and securing the request rests on GDPR Art. 6(1)(f), and routing falls under the transmission exemption of Art. 5(3). GDPR Art. 7(4) therefore does not arise. That Art. 5(3) applies to such routing is consistent with EDPB Guidelines 2/2023, paras. 54–55; that the transmission exemption covers it is this assessment's reading, because the guidelines do not analyse the exemptions (paras. 40, 56). CJEU C-582/14 *Breyer* (ruling, point 1) holds that a dynamic IP address is personal data for a website operator where that operator has legal means to identify the person with the internet provider's additional data. This assessment treats IP addresses as personal data conservatively.

**Requirements:**

1. The Worker never reads, stores or forwards client-address headers such as `CF-Connecting-IP`.
2. Logpush, observability and tail consumers stay off. The first two are already false in `deployment-contract.json`; the tail-consumer setting must be added explicitly.
3. Contributions are stored without request metadata.
4. Uploads are batched and randomly delayed, so receipt time cannot link a record to a person.
5. Cloudflare acts as processor under the DPA (A8).
6. A documented Art. 6(1)(f) balancing test and an entry in the Art. 30 record of processing.
7. A Chapter V transfer assessment: Workers run at the edge, so a D1 or R2 `jurisdiction: "eu"` setting does not keep transient IP processing inside the EU.
8. A documented way to limit abuse and poisoning without identifiers, because that need will press on the no-identifier rule.

**Legitimate-interest assessment (draft, not established).** Art. 6(1)(f) has three cumulative conditions: a legitimate interest, necessity of the processing for it, and no overriding interests or rights of the person (CJEU C-621/22 *KNLTB*, para. 37, citing C-252/21, para. 106; verified text). The controller must document each before activation:

1. *Interest.* Receiving and protecting contributions to the collective research service, and keeping the service secure against abuse. Controller: [maintainer decision].
2. *Necessity.* An IP address is processed only because a network request cannot be delivered without it. Nothing beyond transient delivery is needed: no reading of client-address headers, no storage, no logging (requirements 1–4). Abuse control must work without identifiers (requirement 8). If it cannot, this condition fails for that processing.
3. *Balancing.* The processing is transient and is not used to identify, profile or link anyone. People expect network delivery. Retention by Cloudflare itself is open and must be included once known. GDPR Recitals 47 and 49 bear on this balancing and were not re-read.

**The notice is still required.** This processing needs a GDPR Art. 13 notice that includes the controller's identity, even when every stored record is anonymous. The operative notice and the controller question therefore remain open.

**Open:** what Cloudflare itself retains on the free plan (edge or security logs), and in which role. Not checked.

### 3.4 O3: anonymity of the research database (P6)

Anonymity must hold against all means reasonably likely to be used by the controller or by another person, including singling out (Recital 26). Releases are public, so every recipient's means count, including cross-checking with other datasets (A9). The Recital 26 text was not re-fetched.

| Threat | Requirement |
| --- | --- |
| Rare hardware combinations | The primary protection is on the device: generalize to coarse classes from a public registry (§5), and map anything outside the registry to an "other" bucket. A class enters the registry only if it describes a widely sold hardware tier, never a single model or a self-built combination. A per-device threshold is not used: counting devices would need a persistent identifier or a device attestation, both excluded, and a distinct experiment identifier is not a distinct physical device. A rare-hardware record that has not been shown to be non-traceable stays on the device and is not sent (ADR-011 §1 and §5). The release rule (§5) controls what is published. Residual risk: a rare cell filled by one device. The registry admission rule is what keeps that risk low. The "other" bucket combined with backend, VRAM bucket, platform and model can itself be a rare marker, so the release rule applies to "other" cells too. The registry needs a named owner and recorded admission evidence, such as market-share or shipment sources. If a stored record later turns out to be rare enough to be personal data, it is removed from the store, not only from publication. |
| Hardware fingerprinting | Send no serials, MAC addresses, exact firmware or microcode versions, exact clock rates or sensor offsets. Round measurements (§5); the rounding must exceed device-specific measurement noise such as clock skew. |
| Cross-experiment linkage | Generate a fresh random identifier per experiment from the operating system's CSPRNG. Never derive it from device data, never reuse it, and keep it only until the receipt window closes. Send no stable digest of device-specific data. `context` and `cell` keys may be computed only over bucketed §5 fields, with a test; today's `identity()` digests the exact hardware object. Each configuration transition belongs to one experiment, never to a chain across experiments. |
| Timestamp correlation | Use day-granularity dates and store no server receipt time. This conflicts with the fixture schema's second-resolution `created` and `expires` (§4). |
| Network metadata and Cloudflare logging | O2. |
| Auxiliary datasets and indirect identification | Public benchmark databases publish hardware profiles with dates. Generalization and day dates must prevent matching a contribution to such an entry. Apply the release rule in §5. |
| Inference (attribute disclosure) | A cell whose records share one outcome, such as "failed", discloses that outcome for every member (WP29 Opinion 05/2014, WP216: singling out, linkability, inference). Apply the single-outcome rule of §5 per cell, and test differencing between successive releases. |
| Change over time | Reassess before each release. Anonymity is a property of the dataset in its context, not of a single record. |

**Anonymity verification (acceptance criteria, no claim made).** Before any release, the following runs on the implemented projector and the candidate release, and its result is recorded:

1. A test proves that the emitted payload contains only fields in the field-access contract, at §5 granularity.
2. A singling-out test checks, for every published cell, that it meets the release rule in §5.
3. A linkability test fails if any identifier, digest or `context`/`cell` key recurs across experiments in a way derived from device data.
4. A differencing test compares the candidate release with every earlier release and fails if a cell's change discloses a single experiment.
5. A matching test tries to link records to a public benchmark dataset with hardware and date fields and fails above a match-rate threshold that the independent reviewer sets and records in advance.
6. A stored-record test inspects the server's stored records and fails on any receipt time, request metadata, coordination token kept past its receipt, or field outside the field-access contract.
7. An independent privacy reviewer assesses the results. Passing tests do not establish anonymity by themselves.

**Consequences for rights.** Anonymous records cannot be erased per contributor, because no link to the contributor exists. The notice must state this. Ending participation stops future contributions.

### 3.5 Distinctions

| Element | Legal character |
| --- | --- |
| Joining the programme | Contract term. No obstacle found, because it bundles no consent (P1). |
| Authorization to run bounded synthetic workloads | Local authorization under ADR-003, not GDPR consent. |
| Contribution of anonymous results | Outside the GDPR if O3 holds; GDPR Art. 7(4) is not applied to it. Within ePrivacy Art. 5(3) (O1). |
| Consent to transmission | Basis under ePrivacy Art. 5(3), with the GDPR standard for consent (O1). Never a condition of use. |
| Network-layer personal data | Art. 6(1)(f), notice and processor contract (O2). |
| ePrivacy and terminal equipment | Applies regardless of anonymity (O1). |

**Conclusion.** No legal obstacle that rules out the model was found in this assessment; the open point on freely given consent in O1 remains. Three things must be demonstrated on the implemented product before activation: that the consent flow meets O1, that network-layer data is handled as in O2, and that contributions are anonymous (O3).

## 4. Lifecycle and processing requirements (schema-independent)

These are technical acceptance conditions for S01.2 and L-track implementation. They do not set approved periods.

1. **No IP addresses in research storage.** D1 rows, Queue messages and R2 objects must contain no IP address, request header value or connection metadata. Add a regression test that fails if a stored record contains a request header value or connection metadata; the validated contract fields of the contribution are the only part that may be stored.
2. **No operational logging by default.** Keep `logpush` and `observability_enabled` false (`deployment-contract.json`). Add an explicit setting that keeps tail consumers disabled; the contract has none today. Any future operational log needs its own recorded purpose and retention before it is enabled.
3. **Coarse time only.** Stored research records carry at most a calendar-day date. *Conflict:* the fixture schema stores second-resolution `created` and `expires`. Change this before any empirical ingestion, or document why that resolution is needed and for how long.
4. **Transport data is short-lived; projected records are kept.** The received request, its metadata and the coordination tokens are deleted once the receipt is read. The projected record, which carries only contract fields, is the scientific record and is kept, including negative, inconclusive and rare-hardware results; no fixed deletion applies to it while it is anonymous, because the GDPR does not concern anonymous information (Recital 26). Its anonymity is re-assessed with the §3.4 tests whenever the class registry changes or a new public dataset could enable matching. Should a record prove to be personal data, the GDPR allows longer storage solely for scientific research or statistical purposes with Art. 89(1) safeguards (Art. 5(1)(e)), and a controller that cannot identify the person need not acquire data to do so; Arts. 15–20 then apply only if the person supplies identifying information (Art. 11). *Conflict:* the fixture schema keeps raw receipts that snapshot members reference; receipts must not outlive their transport purpose. R2 holds only release artifacts that passed the §5 release rule.
5. **Withdrawal stops future sending at once** (Art. 7(3); already modelled offline). For records already inside a published release there are only two ways to refuse recall: show that the release is anonymous, or rely on Art. 17(3)(d) with Art. 89(1) safeguards. Either must be decided and documented. A statement in the notice alone does not displace erasure rights.
6. **Erasure without identifiers.** GDPR Art. 11 lets a controller that does not need to identify people refrain from keeping extra data only to comply with rights requests. If relied on, the notice must say so (Art. 11(2)). An optional alternative is a random receipt per contribution, created on the device and shown only to the user, which the user can present to delete that record. A receipt must never be reused across contributions, so it does not become a persistent device identifier. The reviewers and the maintainer choose.
7. **Retention values in one place.** Every retention value lives in a versioned contract file that the notice cites.
8. **Transparency timing.** The Art. 13 information is shown before the first transmission, together with the example payload. The ePrivacy duty of "clear and comprehensive information" applies, because consent is the basis. `native/core/src/participation.rs` models an explicit acknowledgement bound to the disclosure digests. It states that it is not a legal consent record, and an operative consent record is still required.
9. **Impact assessment, security and design.** Before activation, record either a data protection impact assessment (Art. 35) or a documented screening decision that none is required; ADR-011 and the review packet require this assessment. Document the security measures (Art. 32) and data protection by design and by default (Art. 25).

## 5. Field granularity (requirements for the empirical projector)

No field may be sent unless it appears in this table or in a later approved revision; this is an allowlist. A coarser value is always acceptable. "Withhold" means the field is not sent.

| Field | Maximum granularity | Note |
| --- | --- | --- |
| CPU model, stepping, microcode, serial | Withhold | Directly singling out |
| `cpu_isa` | `x86_64`, `aarch64` or `riscv64` | Already enumerated |
| CPU class (new field) | Coarse public class from a reviewed registry, such as vendor and microarchitecture generation, admitted only after the release rule passes | Throughput depends on microarchitecture; buckets alone mix hardware that differs several-fold |
| `cores`, `threads` | Power-of-two ceiling buckets: 1–2, 3–4, 5–8, 9–16, 17–32, 33–64, above 64 | Open-ended top bucket is rare by construction; covered by the release rule |
| `memory_mib` | Power-of-two GiB buckets up to 256 GiB, then above 256 GiB | Exact MiB values are near-unique |
| GPU model name, PCI IDs, driver build string | Withhold | A digest of a name counts as the name, because a small dictionary reverses it |
| `accelerator` | `none`, `integrated-gpu` or `discrete-gpu` | Already enumerated |
| `accelerator_class_sha256`, `link_class_sha256`, `affinity.cache_class_sha256` | Only digests of entries in a reviewed public coarse class registry, never of a device or model string | The validator requires these for GPU runs |
| GPU backend (new field) | CPU, CUDA, ROCm/HIP, Vulkan or Metal | Needed for comparability |
| `vram_mib` | Buckets: 0, up to 4, 8, 12, 16, 24, 32 and 48 GiB, then above 48 GiB | Exact VRAM plus backend identifies rare cards |
| `platform` | Linux, Windows, macOS or `baryonos` | Versions withheld |
| `execution_class` | Bare metal or virtual machine | Already enumerated |
| `build_sha256`, `compatibility_sha256`, `public_model_sha256`, protocol and scenario digests | Only digests of public, released artifacts | A digest of a local build or private model is an identifier |
| `evidence_sha256` | Only a digest of a separately minimized evidence projection | As the field inventory requires |
| Runtime or driver version | Major version only, and only where compatibility needs it | — |
| `status`, `reason`, `safety`, `quality` | Only the fixed values of the contract, never free text | Keeps failed, aborted and negative results distinguishable |
| `context_capacity` | Protocol-defined values only | — |
| Tuned parameters bounded by hardware (`threads`, `threads_batch`, `draft_threads`, `workers`, `moe_cache`, `working_set_kib`) | Send as a ratio band of the bucketed hardware field, not as an absolute value | An optimal absolute value often equals the exact hardware value. Validator checks such as `integer(p.threads, 1, h.threads)` must change with the bucketing |
| Metric values, uncertainty, sample counts, `ordinal` | Rounded to the precision the scientific comparison needs, which the protocol defines | Exact values and repeated releases enable linking and differencing |

**Data tiers.** Three tiers are kept apart. *Coordination:* experiment, attempt, lease and receipt identifiers; short-lived, never published, never linked to a device or across experiments. *Internal knowledge:* all projected records, used for deduplication, search and qualification; access limited to that use, no record-level export, never joined with transport data. *Public release:* aggregates only.

**Release rule.** A published cell needs at least *k* experiment records, where a cell combines all hardware fields above with environment and model fields; *k* counts experiments, never devices, and the notice must not describe it as an anonymity guarantee. A cell that fails is first generalized into its parent class, ending at "other", which is subject to the same rule; only then is it suppressed or reduced to a class-level effect estimate. Suppressed cells stay in the internal store and are re-evaluated when the cell grows through normal research; experiments are never scheduled to reach *k*, and qualified cells are not repeated for that purpose (ADR-006). Releases coarsen the date to at least an ISO week and are checked for differencing against every earlier release. Single-outcome rule: a cell whose records share one outcome passes when its hardware key is a registered class, because the outcome describes widely sold hardware, not a person; an "other" cell with one outcome fails. *k* and the date coarsening are set and recorded in the documented privacy assessment.

### 5.1 Proposed rows for `workload-contribution-v1`

**Proposed, not approved.** These rows are not part of the allowlist above, so none of these fields may be sent yet. They describe what [the local preview](../architecture/anonymous-contribution-dataflow.md#results-of-the-local-experiment-record-workload-contribution-v1) shows today and belong to the activation proposal.

| Field | Maximum granularity | Condition before it may be sent |
| --- | --- | --- |
| `schema` | The one fixed format name | None |
| `engine` | Version of a public, official release | The version does not yet tell a development build from a release build. A build that is not an official release must be refused, because it can single out one person |
| `question` | Digest of a public scenario on the reviewed list of that release | None beyond the list itself; any other work is already refused |
| `outcome` | `complete`, `failed`, `wrong-output` or `over-time` | No cause is sent. `wrong-output` is rare and `over-time` points to a slow or busy computer, so the release rule must also cover cells with these outcomes |
| `phases[].metric` | `correct-work-rate` or `byte-rate` | None |
| `phases[].median` | Steps of at most 10 percent | A very fast or slow computer stays recognisable after rounding, so the highest and lowest values need an open-ended band or suppression at release |
| `phases[].spread` | Within or above 12 percent | None beyond the release rule |

The contribution holds no hardware field. A release cell for it is therefore the combination of question, engine version and metric, and the single-outcome rule above cannot be met through a registered hardware class: a cell with one outcome fails.

Contributions that arrive together form a profile, whatever the fields hold. Sending them separately, with a random delay, and keeping transport data apart are conditions of the channel, not of this table.

## 6. Open questions

Status of each question:

1. **Freely given consent.** Is consent to sending freely given when the application is meant for participants in a research programme, although neither joining nor sending changes its functions? No ruling was found. Report it again when transmission is proposed for activation.
2. **S03.1 and S03.2 order.** The owner decided on 17 December 2026 that S03.2 design and implementation may continue before S03.1. This does not waive S03.1, establish compliance or authorize production processing. The review packet's requirement that S03.2 approval needs resolved S03.1 conditions still governs final approval.
3. **Controller identification.** The owner decided that the operative privacy notice, including the legally required controller identification, is prepared outside this repository and linked from here. Production processing stays disabled until it is published.
4. **Cloudflare account.** The owner decided that no paid plan is used. A8 explains why none appears to be needed. The maintainer confirms which agreement version the account accepted.
5. **Consent flow.** Does the implemented flow meet the six points in §3.2, tested with people who did not design it? Paid counsel is not a standing condition (ADR-011).
6. **Granularity and release rule.** Are §5 and the release rule sufficient to treat published releases as anonymous? To be shown by the tests in §3.4.
