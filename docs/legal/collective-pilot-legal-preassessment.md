# Collective pilot: legal pre-assessment (input to S03.1)

> **Not the S03.1 independent review and not legal advice.** This is an AI-prepared pre-assessment for the independent reviewers named in the [review packet](../architecture/security-participation-independent-review-packet.md). It approves nothing. It does not change the status of any criterion in `docs/progress.json` and does not authorize transmission, activation or collection (ADR-004 §5, CR-001). Qualified counsel must confirm or reject each finding before approval.

Reviewed against `origin/main` at `bc9ce56` on 17 December 2026. Companion to the [privacy notice draft](privacy-notice-draft.md) and the [participant terms draft](participant-terms-draft.md). A separate fresh-context AI review of the first version has been incorporated. That review is also not professional legal review.

## 1. What the code does today

- **Hosted fixture service.** It accepts only fixture-shaped bodies with `source: "generated_fixture"` (`collective/cloudflare/closed/contracts.mjs`, `normalize`). A body with empirical fields is refused with HTTP 400 `unknown_or_missing_field`, because the field check runs first. A fixture-shaped body with any other source gets HTTP 403 `empirical_ingestion_disabled`. The hardware context is three synthetic integers derived from a fixture group number.
- **No projector for real hardware.** No projector exists for real hardware. An offline fixture projector exists (`collective/cloudflare/empirical/scalar-cpu-fixture.mjs`, schema `collective-offline-scalar-cpu-fixture-v1`).
- **Offline validators.** The offline empirical validator (`collective/cloudflare/empirical/contract.mjs`, with a Rust twin in `native/contracts/src/collective_empirical.rs`) accepts exact values:
  - `cores`, `threads`, `memory_mib` and `vram_mib` as integers;
  - exact metric values;
  - several digests, including `accelerator_class_sha256`, `link_class_sha256`, `build_sha256` and `affinity.cache_class_sha256`.

  This is a validator, not a minimization decision.
- **Fixture service storage.** It keeps raw result payloads immutable in D1. Rows carry second-resolution `created` and `expires` integers (`collective/cloudflare/closed/schema.sql`). Its R2 writes are write-once at application level (`onlyIf` etag condition), but objects remain deletable.

The findings below set requirements for a future projector and service. They do not assess bytes that are actually sent.

## 2. Applicability findings

| # | Finding | Source | Status |
| --- | --- | --- | --- |
| A1 | Article 5(3) of the ePrivacy Directive (2002/58/EC) covers information in terminal equipment whether or not it is personal data. | EDPB Guidelines 2/2023 on the technical scope of Art. 5(3) ePD, version 2.0, adopted 7 October 2024, paras. 9–10, citing CJEU C-673/17 *Planet49*. | Checked in the guideline text |
| A2 | Software distributed to a terminal that reads stored information and proactively calls an API endpoint is "gaining access" within Art. 5(3). An Autoference client that reads local hardware facts and sends them to the collective service matches this description. | Same guideline, paras. 32–33. | Checked in the guideline text; application to Autoference is this assessment's view |
| A3 | Art. 5(3) needs prior consent unless the access is strictly necessary for an information society service explicitly requested by the user. Contributing data to a collective research corpus that serves other participants is unlikely to be "strictly necessary" for the service the contributing user requested. The guideline does not address the exemptions (para. 4); this conclusion is this assessment's own. | Art. 5(3) ePD, second sentence, quoted in footnote 4 of the guideline. | Assessment; counsel to confirm |
| A4 | Because A1 applies regardless of personal data, the question whether a contribution is anonymous does not remove the terminal-equipment rule. Dutch transposition (Telecommunications Act Art. 11.7a) is cited in the notice draft but was not checked here; wetten.overheid.nl refused automated access. | A1. | Dutch text not checked |
| A5 | Every request reaches the controller's own Worker with the client's IP address in transit, whether or not anything is logged or stored. GDPR Recital 30 names IP addresses as online identifiers. The controller therefore processes IP addresses at least transiently. Provider logging and the provider's own role are separate open questions (notice §5, §7). | Regulation (EU) 2016/679, Recital 30 and Art. 4(1); EUR-Lex refused automated access, so the text was not re-fetched. | Assessment; text not re-fetched |
| A6 | Minimized hardware and outcome fields can single out a rare configuration (GDPR Recital 26; [linkability fixtures](../architecture/security-privacy-linkability-fixtures.md)). No anonymity claim can be made before the projector exists and the release rule in §4 is tested. | GDPR Recital 26; repository fixtures. | Open |
| A7 | Consent under the ePrivacy Directive takes the GDPR meaning, so the conditionality test of GDPR Art. 7(4) applies to mandatory reciprocal participation (ADR-004) whether or not the payload is personal data. Withdrawal must be as easy as giving consent (Art. 7(3)). | Art. 2(f) ePD read with GDPR Art. 94(2); text not re-fetched. | Assessment; counsel to confirm |
| A8 | Cloudflare's customer DPA (version 6.4, effective 3 April 2026) attaches to an "Enterprise Subscription Agreement, Self-Serve Subscription Agreement or other written or electronic agreement for the Services". It incorporates the 2021/914 SCCs (Modules Two and Three). The Self-Serve Subscription Agreement takes effect on use of the services, defines Free Services (§2.6) and incorporates the DPA by reference (§6.1). The DPA text does not mention Free plans. Coverage of a Free account follows from that chain; this is this assessment's reading. An updated agreement takes effect on 15 January 2027. | cloudflare.com/cloudflare-customer-dpa and cloudflare.com/terms. | Assessment; account's accepted version not checked |
| A9 | CJEU C-413/23 P (*EDPS v SRB*, pseudonymised data at a recipient) could not be retrieved. | — | Not checked |

## 3. Conflict with ADR-004 (decided: option B)

ADR-004 adopts one participation model. A user who declines the research terms "does not enter the official research application's optimization workflow". There is no permanent nonparticipating mode. Only configurations already obtained, user assets and existing MIT software are protected (ADR-004 lines 13, 15, 38, 42).

Under A3 and A7, making the whole optimization workflow conditional on terminal access and contribution is the configuration most likely to fail the "freely given" test. ADR-004 §5 directs that such a conflict blocks activation and goes back to the maintainer. It must not be silently replaced by another model. This pre-assessment therefore proposes a change for the maintainer to decide; it does not record one:

- **Option A (keep ADR-004 unchanged).** Ask qualified counsel whether the workflow condition can be lawful, for example because the optimization service is itself the counter-performance. Activation stays blocked until that is answered.
- **Option B (narrowest change).** The contribution condition gates only collective recommendations. Local optimization works without contributing. This changes the approved product model and needs an ADR-004 amendment.

**Maintainer decision, 17 December 2026: option B, narrower variant.** An independent AI review of the first option B draft found that gating collective recommendations on consent is likely tying (GDPR Art. 7(4)). The maintainer then adopted its narrower variant: published collective knowledge for everyone, earlier or live access and functions that need the user's own results for contributors, separate consent per purpose, and on-device matching. ADR-004 is amended accordingly. Whether the narrower condition yields freely given consent remains open for S03.1.

## 4. Lifecycle and processing requirements (schema-independent)

These are technical acceptance conditions for S01.2 and L-track implementation. They do not set approved periods.

1. **No IP addresses in research storage.** D1 rows, Queue messages and R2 objects must contain no IP address, request header value or connection metadata. Add a regression test that fails if a stored record contains a request-derived value.
2. **No operational logging by default.** Keep `logpush` and `observability_enabled` false (`deployment-contract.json`). Add an explicit setting that keeps tail consumers disabled; the contract has none today. Any future operational log needs its own recorded purpose and retention before it is enabled.
3. **Coarse time only.** Stored research records carry at most a calendar-day date. *Conflict:* the fixture schema stores second-resolution `created` and `expires`. Change this before any empirical ingestion, or document why that resolution is needed and for how long.
4. **Raw contributions are short-lived and erasable.** *Conflict:* the fixture schema keeps raw payloads immutable and snapshot members reference raw receipts. Before empirical ingestion, raw records need a fixed maximum period, after which they are deleted or irreversibly aggregated. They must also be deletable on request where Art. 17 applies. R2 holds only release artifacts that passed the §5 release rule.
5. **Withdrawal stops future sending at once** (Art. 7(3); already modelled offline). For records already inside a published release there are only two ways to refuse recall: show that the release is anonymous, or rely on Art. 17(3)(d) with Art. 89(1) safeguards. Either must be decided and documented. A statement in the notice alone does not displace erasure rights.
6. **Erasure without identifiers.** GDPR Art. 11 lets a controller that does not need to identify people refrain from keeping extra data only to comply with rights requests. If relied on, the notice must say so (Art. 11(2)). An optional alternative is a random receipt per contribution, created on the device and shown only to the user, which the user can present to delete that record. A receipt must never be reused across contributions, so it does not become a persistent device identifier. The reviewers and the maintainer choose.
7. **Retention values in one place.** Every retention value lives in a versioned contract file that the notice cites. The notice draft's §7 cites a Queue `message_retention_seconds` that the current `deployment-contract.json` on `main` does not contain; reconcile that.
8. **Transparency timing.** The Art. 13 information and the "clear and comprehensive information" that Art. 5(3) ePD requires are shown before the first access and transmission, together with the example payload. `native/core/src/participation.rs` models an explicit acknowledgement bound to the disclosure digests. It states that it is not a legal consent record, and an operative consent record is still required.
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
4. **Conflict in §3.** Decided by the maintainer: option B, narrower variant. Lawfulness remains for S03.1.
5. **Granularity and release rule.** Are §5 and the release rule sufficient to treat published releases as anonymous? For the independent privacy reviewer.
