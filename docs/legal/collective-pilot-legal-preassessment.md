# Collective pilot: legal pre-assessment (input to S03.1)

> **Not the S03.1 independent review and not legal advice.** This is an AI-prepared pre-assessment for the independent reviewers named in the [review packet](../architecture/security-participation-independent-review-packet.md). It approves nothing. It does not change the status of any criterion in `docs/progress.json` and does not authorize transmission, activation or collection (ADR-004 §5, CR-001). Qualified counsel must confirm or reject each finding before approval.

Reviewed against `origin/main` on 17 December 2026. Companion to the [privacy notice draft](privacy-notice-draft.md) and the [participant terms draft](participant-terms-draft.md).

## 1. What the code does today

- The hosted fixture service accepts only `source: "generated_fixture"`. Any other source is refused with HTTP 403 `empirical_ingestion_disabled` (`collective/cloudflare/closed/contracts.mjs`, `normalize`). Its hardware context is three synthetic integers derived from a fixture group number.
- No empirical projector exists. Nothing on `main` produces the bytes that a real installation would send.
- The offline empirical validator accepts exact values: `cores`, `threads`, `memory_mib` and `vram_mib` as integers, and `accelerator_class_sha256` and `link_class_sha256` as digests (`collective/cloudflare/empirical/contract.mjs`). This is a validator, not a minimization decision.

The findings below therefore set requirements for a future projector. They do not assess bytes that are actually sent.

## 2. Applicability findings

| # | Finding | Source | Status |
| --- | --- | --- | --- |
| A1 | Article 5(3) of the ePrivacy Directive (2002/58/EC) covers information in terminal equipment whether or not it is personal data. | EDPB Guidelines 2/2023 on the technical scope of Art. 5(3) ePD, version 2.0, adopted 7 October 2024, paras. 9–10, citing CJEU C-673/17 *Planet49*. | Checked in the guideline text |
| A2 | Software distributed to a terminal that reads stored information and proactively calls an API endpoint is "gaining access" within Art. 5(3). An Autoference client that reads local hardware facts and sends them to the collective service matches this description. | Same guideline, paras. 32–33. | Checked in the guideline text; application to Autoference is this assessment's view |
| A3 | Art. 5(3) needs prior consent unless the access is strictly necessary for an information society service explicitly requested by the user. Contributing data for a collective research corpus that serves other participants is unlikely to be "strictly necessary" for the service the contributing user requested. | Art. 5(3) ePD, second sentence, as quoted in footnote 4 of the guideline. | Assessment; counsel to confirm |
| A4 | Because A1 applies regardless of personal data, the question whether a contribution is anonymous does not remove the terminal-equipment rule. Dutch transposition (Telecommunications Act Art. 11.7a) is cited in the notice draft but was not checked in this pre-assessment. | A1; Dutch act not fetched. | Dutch text not checked |
| A5 | Every request discloses the sender's IP address to the provider. GDPR Recital 30 names IP addresses as online identifiers. Whether IP handling by the provider makes the controller process personal data depends on the provider role and log retention, both open (notice §5, §6). | Regulation (EU) 2016/679, Recital 30 and Art. 4(1); text not re-fetched. | Open |
| A6 | Minimized hardware and outcome fields can single out a rare configuration (GDPR Recital 26; [linkability fixtures](../architecture/security-privacy-linkability-fixtures.md)). No anonymity claim can be made before the projector exists and the release rule in §4 is tested. | GDPR Recital 26; repository fixtures. | Open |
| A7 | Consent under the ePrivacy Directive takes the GDPR meaning, so the conditionality test of GDPR Art. 7(4) applies to mandatory reciprocal participation (ADR-004) whether or not the payload is personal data. | Art. 2(f) ePD read with GDPR Art. 94(2); text not re-fetched. | Assessment; counsel to confirm |
| A8 | Cloudflare's customer DPA (version 6.4, effective 3 April 2026) covers enterprise and self-serve subscription agreements and incorporates the 2021/914 SCCs (Modules Two and Three). Coverage of a Workers Free account is not stated in the DPA text that was checked. | Cloudflare customer DPA web page. | Free-plan coverage open |
| A9 | CJEU C-413/23 P (*EDPS v SRB*, pseudonymised data at a recipient) could not be retrieved from CURIA or EUR-Lex in this slice. | — | Not checked |

**Consequence for ADR-004.** Under A3 and A7, a contribution condition that gates the whole application is the configuration most likely to fail. The narrowest adjustment that keeps the reciprocal model is the one ADR-004 and AGENTS rule 9 already require:
- the contribution condition gates only the collective recommendation service;
- local optimization, local profiles and offline fallback work without contributing;
- consent is a separate, explicit act bound to the exact disclosure, as `native/core/src/participation.rs` models;
- withdrawal is as easy as acceptance.

Whether a condition limited to the collective service is "freely given" remains a question for counsel. This pre-assessment does not settle it.

## 3. Retention and withdrawal requirements (schema-independent)

These are technical acceptance conditions for S01.2 and L-track implementation. They do not set approved periods.

1. **No IP addresses in research storage.** D1 rows, Queue messages and R2 objects must contain no IP address, no request header value and no connection metadata. Add a regression test that fails if a stored record contains a request-derived value.
2. **No operational logging by default.** Keep Worker observability, Logpush and tail consumers disabled (as in `deployment-contract.json`). Any future operational log needs its own retention period and purpose, recorded before it is enabled.
3. **Coarse time only.** Stored records carry at most a calendar-day receipt date. Never store a request timestamp with finer resolution.
4. **Raw contributions are short-lived.** Hold raw contributions in D1 only until they are validated and aggregated, with a fixed maximum period stated in the notice. Do not write raw contributions to R2: its immutability would defeat erasure. R2 holds only release artifacts that already passed the §4 release rule.
5. **Withdrawal stops future sending at once** (already modelled offline). The notice must state plainly that records already aggregated into a published release cannot be recalled.
6. **Erasure without identifiers.** GDPR Art. 11 lets a controller that does not need to identify people refrain from keeping extra data only to comply with rights requests; if relied on, the notice must say so (Art. 11(2)). An optional alternative is a random receipt per contribution, created on the device and shown only to the user, which the user can present to delete that record. A receipt must never be reused across contributions, so it does not become a persistent device identifier. Choosing between these is a decision for the reviewers and the maintainer.
7. **Retention values in one place.** Every retention value lives in a versioned contract file that the notice cites, so the notice and the code cannot drift apart.

## 4. Maximum granularity per field (requirements for the empirical projector)

The projector must send no field more precise than this table allows. A coarser value is always acceptable. "Withhold" means the field is not sent.

| Field | Maximum granularity | Rationale |
| --- | --- | --- |
| CPU model, stepping, microcode, serial | Withhold | Directly singling out; not needed for comparable cells |
| `cpu_isa` | `x86_64`, `aarch64` or `riscv64` | Already enumerated |
| CPU feature tier | At most one coarse tier, such as "AVX2 present" or "AVX-512 present", and only where the protocol needs it | Keep the cell space small |
| `cores`, `threads` | Power-of-two ceiling buckets: 1–2, 3–4, 5–8, 9–16, 17–32, 33–64, above 64 | Exact counts make rare servers unique |
| `memory_mib` | Power-of-two GiB buckets up to 256 GiB, then one "above 256 GiB" bucket | Exact MiB values include firmware reservations and are near-unique |
| GPU model name, PCI IDs, driver build string | Withhold. A digest of a model name counts as the model name, because a small dictionary reverses it | `accelerator_class_sha256` must not encode a model name |
| `accelerator` | `none`, `integrated-gpu` or `discrete-gpu` | Already enumerated |
| GPU backend | One of CPU, CUDA, ROCm/HIP, Vulkan or Metal | Needed for comparability |
| `vram_mib` | Buckets: 0, up to 4, 8, 12, 16, 24, 32 and 48 GiB, then above 48 GiB | Exact VRAM values plus a backend identify rare cards |
| OS | Family only: Linux, Windows or macOS | Versions add linkage without improving comparability |
| Runtime or driver version | Major version only, and only where compatibility needs it | Same |
| Tuned parameters (threads, batch and similar) | As the protocol defines, but never above the bucket ceiling of the hardware field they are bounded by | Otherwise a parameter reveals the exact hardware value, as `integer(p.threads, 1, h.threads)` currently allows |

**Release rule.** No published release may contain a hardware cell (the combination of all hardware fields above) with fewer than *k* contributions; suppress or generalize such cells first. The value of *k* is for the reviewers. Without device identifiers the service counts contributions, not devices, so *k* overstates protection when one device contributes often; the notice must not describe this as an anonymity guarantee.

## 5. Questions for qualified counsel and the maintainer

1. Who performs the S03.1 independent review, and may S03.2 approval precede it? (Maintainer)
2. An operative privacy notice must name its controller. How is that reconciled with keeping the maintainer's identity out of public text? (Maintainer, then counsel)
3. Does the Cloudflare DPA apply to a Workers Free account, or does the pilot need a plan the DPA covers? (Counsel; any paid plan needs maintainer approval)
4. Is a contribution condition limited to the collective service valid consent under Art. 5(3) ePD and GDPR Art. 7(4)? (Counsel)
5. Are the §4 granularity and the release rule sufficient to treat published releases as anonymous? (Independent privacy reviewer)
