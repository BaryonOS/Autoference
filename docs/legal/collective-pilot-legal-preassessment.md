# Collective pilot: legal pre-assessment (input to S03.1)

> **Not the S03.1 independent review and not legal advice.** This is an AI-prepared pre-assessment for the independent reviewers named in the [review packet](../architecture/security-participation-independent-review-packet.md). It approves nothing. It does not change the status of any criterion in `docs/progress.json` and does not authorize transmission, activation or collection (ADR-004 §5, CR-001). Qualified counsel must confirm or reject each finding before approval.

Reviewed against `origin/main` at `bc9ce56` on 17 December 2026. Companion to the [privacy notice draft](privacy-notice-draft.md) and the [participant terms draft](participant-terms-draft.md). Two separate fresh-context AI reviews, of the first version and of §3, have been incorporated. They are not professional legal review either.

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
| A3 | Art. 5(3) needs prior consent unless the access is strictly necessary for an information society service explicitly requested by the user. Contributing data to a collective research corpus that serves other participants is unlikely to be "strictly necessary" for the service the contributing user requested. The guideline does not address the exemptions (para. 4). Article 29 Working Party Opinion 04/2012 (WP194) §2.2 requires a positive user action requesting a service with a clearly defined perimeter, and strict necessity; its §4.3 holds that first-party analytics are not exempt. | Art. 5(3) ePD, second sentence, quoted in footnote 4 of the guideline; WP194 §2.2 and §4.3. | Assessment; counsel to confirm |
| A4 | Because A1 applies regardless of personal data, the question whether a contribution is anonymous does not remove the terminal-equipment rule. Art. 5(3) has no one-stop shop: each Member State's transposition, and the UK's PECR, applies to its own users. The Dutch transposition (Telecommunications Act Art. 11.7a) is cited in the notice draft but was not checked here; wetten.overheid.nl refused automated access. | A1. | National texts not checked |
| A5 | Every request reaches the controller's own Worker with the client's IP address in transit, whether or not anything is logged or stored. GDPR Recital 30 names IP addresses as online identifiers. The controller therefore processes IP addresses at least transiently. Provider logging and the provider's own role are separate open questions (notice §5, §7). | Regulation (EU) 2016/679, Recital 30 and Art. 4(1); EUR-Lex refused automated access, so the text was not re-fetched. | Assessment; text not re-fetched |
| A6 | Minimized hardware and outcome fields can single out a rare configuration (GDPR Recital 26; [linkability fixtures](../architecture/security-privacy-linkability-fixtures.md)). No anonymity claim can be made before the projector exists and the release rule in §4 is tested. | GDPR Recital 26; repository fixtures. | Open |
| A7 | Consent under the ePrivacy Directive takes the GDPR meaning, so where consent is the basis for terminal access, it cannot be a condition of use (EDPB Guidelines 05/2020, para. 39), whether or not the payload is personal data. Withdrawal must be as easy as giving consent (Art. 7(3)). | Art. 2(f) ePD read with GDPR Art. 94(2); text not re-fetched. | Assessment; counsel to confirm |
| A8 | Cloudflare's customer DPA (version 6.4, effective 3 April 2026) attaches to an "Enterprise Subscription Agreement, Self-Serve Subscription Agreement or other written or electronic agreement for the Services". It incorporates the 2021/914 SCCs (Modules Two and Three). The Self-Serve Subscription Agreement takes effect on use of the services, defines Free Services (§2.6) and incorporates the DPA by reference (§6.1). The DPA text does not mention Free plans. Coverage of a Free account follows from that chain; this is this assessment's reading. An updated agreement takes effect on 15 January 2027. | cloudflare.com/cloudflare-customer-dpa and cloudflare.com/terms. | Assessment; account's accepted version not checked |
| A9 | CJEU C-413/23 P (*EDPS v SRB*, pseudonymised data at a recipient) could not be retrieved. | — | Not checked |

## 3. Reciprocal participation model: processing operations and legal obstacles

**Maintainer clarification, 17 December 2026.** ADR-004 stands unchanged. Participation in the collective research program is a condition of using the official application. There is no unconditional non-participating edition. The research database holds only genuinely anonymous research results: hardware capability profiles, randomly generated per-experiment identifiers, synthetic workload definitions, tested parameters, configuration transitions, performance, energy, thermal, stability and failure results, qualified profiles, and confidence and uncertainty. It holds no names, accounts, IP or MAC addresses, serial numbers, persistent device or installation identifiers, usage histories, personal files, identifiable telemetry, or identifiers derived from personal or device data. The participation-variant amendment proposed earlier in this pull request is withdrawn and reverted.

This section evaluates that model operation by operation. It is an AI-prepared assessment, not legal advice.

### 3.1 Processing operations

| # | Operation | Personal data? | Legal frame | Finding |
| --- | --- | --- | --- | --- |
| P1 | Accepting the research terms as a condition of use | No, if no account or identifier is created | Contract and consumer law; ADR-004 §1 | No obstacle found to the condition as such, provided no consent under the GDPR or the ePrivacy Directive is bundled into it (see O1). Calling the application "free" needs clear disclosure of the compute, energy and contribution it requires (ADR-004 §3). Consumer-law texts (Directives 2005/29/EC and (EU) 2019/770) were not checked; EUR-Lex refused automated access. |
| P2 | Running bounded synthetic workloads on the device | No | Local authorization and the independent supervisor (ADR-003) | No obstacle found. This is a function of the application the user installed. |
| P3 | Reading hardware facts and results locally and projecting them (§5) | No, while nothing leaves the device | None | No obstacle while the projection runs on the device. |
| P4 | Sending the projected contribution to the collective service | The payload: no, if O3 holds. The request: yes, see P5. | ePrivacy Directive Art. 5(3). Results of programs executed on the terminal are "stored information" (EDPB Guidelines 2/2023, para. 39). Information produced locally is covered (paras. 52–53), so neither "it is not stored" nor "it is generated on request" removes the rule. The rule applies whether or not the data are personal (paras. 9–12; A1). | **Material obstacle O1** |
| P5 | Network layer: IP address, timing and request metadata at Cloudflare and the Worker | Yes (A5) | GDPR; Cloudflare as processor (A8) | Manageable without consent (O2) |
| P6 | Storage and release in the research database | Not if anonymous (GDPR Recital 26) | Outside the GDPR only if no means reasonably likely to be used can single out or link a contributor | Anonymity not yet demonstrated (O3) |

### 3.2 O1: terminal-equipment access for contributions (P4)

Article 5(3) permits access to stored information only with consent, or under one of two exemptions:

1. access for the sole purpose of carrying out the transmission of a communication;
2. access strictly necessary for an information society service explicitly requested by the user.

**Consent cannot carry the model.** Consent under the ePrivacy Directive has the GDPR meaning (A7). The EDPB's guidance on consent says: "access to services and functionalities must not be made conditional on the consent of a user to the storing of information, or gaining of access to information already stored, in the terminal equipment" (Guidelines 05/2020, version 1.1, para. 39). Para. 39 belongs to the guidelines' conditionality test (GDPR Art. 7(4) and Recital 43), which applies to ePrivacy consent through Art. 2(f) ePD. It therefore governs consent to *terminal access*, not the anonymous payload, and the payload's anonymity does not change it (A4). Under the EDPB reading, consent obtained as a condition of use is presumptively invalid. The guidelines (paras. 35 and 37) and EDPB Opinion 08/2024 leave an exception where an equivalent alternative without consent is offered; ADR-004's single edition rules that out. ePrivacy Recital 25 (conditional acceptance of cookies) was not checked and is listed for counsel.

**The model therefore depends on the second exemption.** It needs two conditions:

- **(a) Autoference must be an "information society service".** The local application is not provided "at a distance"; the candidate service is the hosted collective service. The definition requires a service normally provided for remuneration (Directive (EU) 2015/1535, Art. 1(1)(b); not re-fetched). Whether an anonymous, non-monetary contribution counts as remuneration is open; CJEU C-291/13 *Papasavvas* and C-484/14 *Mc Fadden* are listed for counsel and were not retrieved. If it is not, the exemption is unavailable and only consent remains.
- **(b) The user must explicitly request the collective research service, and the contribution must be strictly necessary to provide it.**
  - The weak point is that the contribution serves other participants (A3). WP194 reads the service per functionality and does not let the operator's own view of necessity decide (§4.3).
  - Reciprocity makes contributions necessary for the collective service to exist. Whether that makes them necessary to provide the service to this user is not settled in the sources checked.

**Narrowest technically viable solution that keeps the model:**

1. Send only what the collective service strictly needs: the projected result of the experiment the user ran. No diagnostics, crash data, update checks or other telemetry travel with a contribution or through the same channel.
2. Read only the hardware facts the projector needs (§5). Read no MAC address, serial number, file system, installed software or other stored information.
3. Present the collective research service as the application's purpose before installation and at first launch, with the exact payload preview (ADR-004 §3).
4. List every accessed or stored field with its necessity reason in one contract file, including server-issued tokens the client keeps, such as the lease and attempt values in `closed/ledger.mjs`. CI can then verify that the client reads, stores and sends nothing else.
5. Alternatively, make each contribution a user-started action: the user sees the exact payload and submits it. Under ADR-004 this governs when the user contributes, never whether, because participation remains a condition of use. The sending is then itself the requested functionality (compare WP194 §3.7). Risks: a regulator may call this circular, and it may still be seen as coerced while participation is a condition of use.
6. Match received recommendations locally against a downloaded release, so the receiving side needs no access to the terminal beyond the download.

These steps strengthen the exemption claim but do not settle it. Legal certainty needs counsel, which is not authorized, or guidance from the competent supervisory authority. Because Art. 5(3) has no one-stop shop, the question arises in every Member State where the application is used, and in the UK under PECR. Listed for counsel, not verified: Dutch Telecommunications Act Art. 11.7a(3)(b), which appears to exempt measuring the quality or effectiveness of a delivered information society service with little privacy impact; its compatibility with the Directive is uncertain. Asking any authority is an outward step for the maintainer to decide.

If the exemption does not hold, no technical change preserves both the participation condition and valid consent under the EDPB reading. ADR-004 §5 then returns the decision to the maintainer.

### 3.3 O2: network-layer personal data (P5)

Each upload reaches the Worker with the client's IP address. The controller processes it at least transiently (A5).

**Legal basis.** The basis is not consent. Delivering and securing the request rests on GDPR Art. 6(1)(f), and routing falls under the transmission exemption of Art. 5(3). GDPR Art. 7(4) therefore does not arise. This treatment of routing agrees with EDPB Guidelines 2/2023, paras. 54–55. A5's reading of IP addresses as personal data rests on CJEU C-582/14 *Breyer*, not retrieved here.

**Requirements:**

1. The Worker never reads, stores or forwards client-address headers such as `CF-Connecting-IP`.
2. Logpush, observability and tail consumers stay off. The first two are already false in `deployment-contract.json`; the tail-consumer setting must be added explicitly.
3. Contributions are stored without request metadata.
4. Uploads are batched and randomly delayed, so receipt time cannot link a record to a person.
5. Cloudflare acts as processor under the DPA (A8).
6. A documented Art. 6(1)(f) balancing test and an entry in the Art. 30 record of processing.
7. A Chapter V transfer assessment: Workers run at the edge, so a D1 or R2 `jurisdiction: "eu"` setting does not keep transient IP processing inside the EU.
8. A documented way to limit abuse and poisoning without identifiers, because that need will press on the no-identifier rule.

**The notice is still required.** This processing needs a GDPR Art. 13 notice that includes the controller's identity, even when every stored record is anonymous. The operative notice and the controller question therefore remain open.

**Open:** what Cloudflare itself retains on the free plan (edge or security logs), and in which role. Not checked.

### 3.4 O3: anonymity of the research database (P6)

Anonymity must hold against all means reasonably likely to be used by the controller or by another person, including singling out (Recital 26). The Recital 26 text and CJEU C-413/23 P were not re-fetched.

| Threat | Requirement |
| --- | --- |
| Rare hardware combinations | The primary protection is on the device: generalize to coarse classes from a public registry (§5), and map anything outside the registry to an "other" bucket. A class enters the registry only if it describes a widely sold hardware tier, never a single model or a self-built combination. The server then quarantines a contribution, without request metadata, until its cell reaches k experiments; otherwise it is discarded after a short fixed period. Without a contributor identifier, k counts experiments, not devices: one machine can fill a cell alone. The quarantine is therefore only a second line of defence, not k-anonymity, and a device count would require a forbidden identifier. Residual risk: a rare cell filled by one device. The registry admission rule is what keeps that risk low. The "other" bucket combined with backend, VRAM bucket, platform and model can itself be a rare marker, so the release rule applies to "other" cells too. The registry needs a named owner and recorded admission evidence, such as market-share or shipment sources. A quarantined rare record may be personal data and falls under O2's notice and legal basis. |
| Hardware fingerprinting | Send no serials, MAC addresses, exact firmware or microcode versions, exact clock rates or sensor offsets. Round measurements (§5); the rounding must exceed device-specific measurement noise such as clock skew. |
| Cross-experiment linkage | Generate a fresh random identifier per experiment from the operating system's CSPRNG. Never derive it from device data, never reuse it, and keep it only until the receipt window closes. Send no stable digest of device-specific data. `context` and `cell` keys may be computed only over bucketed §5 fields, with a test; today's `identity()` digests the exact hardware object. Each configuration transition belongs to one experiment, never to a chain across experiments. |
| Timestamp correlation | Use day-granularity dates and store no server receipt time. This conflicts with the fixture schema's second-resolution `created` and `expires` (§4). |
| Network metadata and Cloudflare logging | O2. |
| Auxiliary datasets and indirect identification | Public benchmark databases publish hardware profiles with dates. Generalization and day dates must prevent matching a contribution to such an entry. Apply the release rule in §5. |
| Inference (attribute disclosure) | A cell whose records share one outcome, such as "failed", discloses that outcome for every member (WP29 Opinion 05/2014, WP216: singling out, linkability, inference). Require outcome diversity or suppression per cell, and test differencing between successive releases. |
| Change over time | Reassess before each release. Anonymity is a property of the dataset in its context, not of a single record. |

**Consequences for rights.** Anonymous records cannot be erased per contributor, because no link to the contributor exists. The notice must state this. Ending participation stops future contributions.

### 3.5 Distinctions

| Element | Legal character |
| --- | --- |
| Participation as a condition of use | Contract term. No obstacle found if it bundles no consent (P1). |
| Authorization to run bounded synthetic workloads | Local authorization under ADR-003, not GDPR consent. |
| Contribution of anonymous results | Outside the GDPR if O3 holds; GDPR Art. 7(4) is not applied to it. Within ePrivacy Art. 5(3) (O1). |
| GDPR consent | Not relied on. Not suitable as a condition of use. |
| Network-layer personal data | Art. 6(1)(f), notice and processor contract (O2). |
| ePrivacy and terminal equipment | Applies regardless of anonymity. This is the decisive question (O1). |

**Conclusion.** One material legal obstacle remains: O1, the contribution transmission under Art. 5(3). O2 and O3 are engineering against the stated requirements. Activation stays blocked until O1 is resolved and O3 is demonstrated on the implemented projector.

## 4. Lifecycle and processing requirements (schema-independent)

These are technical acceptance conditions for S01.2 and L-track implementation. They do not set approved periods.

1. **No IP addresses in research storage.** D1 rows, Queue messages and R2 objects must contain no IP address, request header value or connection metadata. Add a regression test that fails if a stored record contains a request-derived value.
2. **No operational logging by default.** Keep `logpush` and `observability_enabled` false (`deployment-contract.json`). Add an explicit setting that keeps tail consumers disabled; the contract has none today. Any future operational log needs its own recorded purpose and retention before it is enabled.
3. **Coarse time only.** Stored research records carry at most a calendar-day date. *Conflict:* the fixture schema stores second-resolution `created` and `expires`. Change this before any empirical ingestion, or document why that resolution is needed and for how long.
4. **Raw contributions are short-lived and erasable.** *Conflict:* the fixture schema keeps raw payloads immutable and snapshot members reference raw receipts. Before empirical ingestion, raw records need a fixed maximum period, after which they are deleted or irreversibly aggregated. They must also be deletable on request where Art. 17 applies. R2 holds only release artifacts that passed the §5 release rule.
5. **Withdrawal stops future sending at once** (Art. 7(3); already modelled offline). For records already inside a published release there are only two ways to refuse recall: show that the release is anonymous, or rely on Art. 17(3)(d) with Art. 89(1) safeguards. Either must be decided and documented. A statement in the notice alone does not displace erasure rights.
6. **Erasure without identifiers.** GDPR Art. 11 lets a controller that does not need to identify people refrain from keeping extra data only to comply with rights requests. If relied on, the notice must say so (Art. 11(2)). An optional alternative is a random receipt per contribution, created on the device and shown only to the user, which the user can present to delete that record. A receipt must never be reused across contributions, so it does not become a persistent device identifier. The reviewers and the maintainer choose.
7. **Retention values in one place.** Every retention value lives in a versioned contract file that the notice cites. The notice draft's §7 cites a Queue `message_retention_seconds` that the current `deployment-contract.json` on `main` does not contain; reconcile that.
8. **Transparency timing.** The Art. 13 information is shown before the first transmission, together with the example payload. The ePrivacy duty of "clear and comprehensive information" applies on the consent route; under an exemption, showing it anyway is good practice. `native/core/src/participation.rs` models an explicit acknowledgement bound to the disclosure digests. It states that it is not a legal consent record, and an operative consent record is still required.
9. **Impact assessment, security and design.** Before activation, record either a data protection impact assessment (Art. 35) or a documented screening decision that none is required; ADR-004 §5 and the review packet require this assessment. Document the security measures (Art. 32) and data protection by design and by default (Art. 25).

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
| `context_capacity` | Protocol-defined values only | — |
| Tuned parameters bounded by hardware (`threads`, `threads_batch`, `draft_threads`, `workers`, `moe_cache`, `working_set_kib`) | Send as a ratio band of the bucketed hardware field, not as an absolute value | An optimal absolute value often equals the exact hardware value. Validator checks such as `integer(p.threads, 1, h.threads)` must change with the bucketing |
| Metric values, uncertainty, sample counts, `ordinal` | Rounded to the precision the scientific comparison needs, which the protocol defines | Exact values and repeated releases enable linking and differencing |

**Release rule.** No published release may contain a cell with fewer than *k* contributions, where a cell combines all hardware fields above with environment and model fields. Suppress or generalize such cells first. Account for differencing between successive releases. *k* is set by the reviewers. Without device identifiers, the service counts contributions, not devices. One device that sweeps parameters can reach *k* on its own. The rule is therefore a risk reduction, and the notice must not describe it as an anonymity guarantee.

## 6. Open questions

Status of each question:

1. **S03.1 and S03.2 order.** The owner decided on 17 December 2026 that S03.2 design and implementation may continue before S03.1. This does not waive S03.1, establish compliance or authorize production processing. The review packet's requirement that S03.2 approval needs resolved S03.1 conditions still governs final approval.
2. **Controller identification.** The owner decided that the operative privacy notice, including the legally required controller identification, is prepared outside this repository and linked from here. Production processing stays disabled until it is published.
3. **Cloudflare account.** The owner decided that no paid plan is used. A8 explains why none appears to be needed. The maintainer confirms which agreement version the account accepted.
4. **O1 in §3.** Does the strictly-necessary exemption of Art. 5(3) cover contributions, and is Autoference an information society service? This needs counsel or supervisory-authority guidance. Both are maintainer decisions, because of the cost or the outward contact.
5. **Granularity and release rule.** Are §5 and the release rule sufficient to treat published releases as anonymous? For the independent privacy reviewer.
