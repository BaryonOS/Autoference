# ADR-011: Reciprocal research programme, participation states and proportionate review

- **Date:** 2026-12-22
- **Status:** product model and review policy decided by the maintainer; external research transmission remains disabled.
- **Supersedes:** [ADR-004](adr-004-mandatory-reciprocal-participation.md) in full. Provisions carried forward are restated below. ADR-002, ADR-003, ADR-005 and ADR-006 remain in force; read their references to ADR-004 and to external or independent legal approval as references to this ADR.
- **Related:** [CR-001](reciprocal-research-participation.md), [participant terms draft](../legal/participant-terms-draft.md), [privacy notice draft](../legal/privacy-notice-draft.md).

**Free through contribution. Learn collectively. Optimize individually.**

## 1. Product model

1. The official Autoference research application is meant for participants in the research programme. There is no separate official consumer edition without research participation.
2. Joining the programme is voluntary. Reciprocity applies within the programme.
3. Autoference autonomously runs additional synthetic experiments within research budgets the participant has authorized. Participants control hardware, energy use and budgets.
4. Only scientifically necessary research data that have been demonstrated to be non-traceable are contributed.
5. Participation can end without loss of local optimizations already obtained.
6. Reciprocity is the founding principle and is not a technical access lock. Autoference remains primarily a distributed scientific research programme.
7. Autonomous synthetic experiments are a core function: the engine keeps investigating by itself which configurations work best under different simulated conditions.
8. Results are kept locally, where the participant can inspect, export and delete them.
9. The application is offered free of charge and non-commercially, without advertising, sale of data, commercial profiling or unrelated surveillance. It states clearly that experiments use computing time and energy.

## 2. Two separate acts

**Joining** and **authorizing transmission** are distinct, separately recorded acts. Joining is not consent to transmission. Neither is installation, a licence or the use of local features.

- *Joining* accepts the programme terms and makes it possible to choose how results are shared. It starts no experiment and shares nothing. Local experiments are a separate choice: they run only for the categories and within the limits the person allows on the device, and also without joining. Neither choice is permission for unbounded background compute, privileged system changes or access to other software.
- *Authorizing transmission* is a prior, affirmative choice made after showing the purpose, exact fields, recipient, retention and an example payload. Nothing is preselected.
- One authorization may cover many future contributions while purpose, data categories, recipient and conditions remain unchanged. It is bound to a policy and schema version. A material change suspends automatic transmission until the participant chooses again.

These six decisions stay separate: programme participation; local resource use; experiment categories; the legal basis for any personal data; external transmission; access conditions of a collective service.

## 3. Participation states

This is the target behaviour. Today `native/core/src/participation.rs` models joining, the transmission choices and withdrawal offline, without a product screen or a transmission path. The maintainer approved the design with three separate choices (join, allow tests, share results) on 22 December 2026.

| State | Behaviour |
| --- | --- |
| Not joined | Explain the programme. No research transmission. Local experiments and optimization run if the person allows them. |
| Participant, automatic | Contributions within the authorized version are validated locally and sent without a new prompt. |
| Participant, per contribution | Each contribution is prepared and shown; the participant sends or withholds it. All local functions and published collective knowledge remain available. |
| Participant, no transmission | Nothing is prepared for sending or sent. Results stay local. All local functions and published collective knowledge remain available. |
| Participation ended | Transmission ends and pending items are deleted. Nothing else changes: experiments, results, configurations and updates stay as they were. |

- The three transmission choices have the same functions and can be changed at any time. Without a choice nothing is sent.
- Withdrawing automatic transmission leads to **per contribution**, or to **no transmission** if the participant chooses that, never to loss of access or of optimizations already obtained. Withdrawal is as easy as authorization and takes effect before the next send.
- Ending participation is a separate action. It ends sharing and nothing else.
- Automatic transmission covers results from the moment it is chosen. Earlier results wait for a separate choice.
- Limited hardware, a rejected contribution or a negative result has no penalty. Withholding a contribution has no technical penalty. Reciprocity is a programme commitment, not a lock. Do not use quotas, minimum benchmark counts, accounts, persistent device or installation identifiers, or server-side tracking to enforce it.
- An outage or offline use never degrades obtained configurations. Pending contributions stay bounded and are retried only while the authorization is valid.
- Make contributing simple, transparent and attractive without manipulation, guilt, dark patterns or artificial limits.
- Participants can see their own experiments, their contribution to new knowledge, the hardware and software combinations examined, optimizations found, research questions answered, configurations still insufficiently examined and collective progress. The personal part comes from local data only. No permanent device identifiers and no public individual rankings.
- State before joining that openly published aggregates cannot be recalled.

## 4. Existing rights and licence

The [MIT licence](../../LICENSE), notices, third-party licences and rights in published data and documentation remain effective. Recipients may use, modify and redistribute the code, including without participating. Programme terms govern the programme and its collective service, not the licensed code, and must not claim otherwise.

The source-available licensing intention of ADR-004 is neither adopted nor withdrawn here; the maintainer has not decided it again. Any more restrictive licence for new components needs a separate maintainer decision and a rights inventory.

## 5. Data and scientific invariants

The restrictions of ADR-004 §4 are carried forward. No personal data, observed computer use, documents, prompts, model output, browsing history, account names, host names, paths, serial or hardware addresses, persistent machine or installation identifiers, or raw private logs may enter the research corpus. Real user behaviour is not a workload source. Research records hold no IP address.

- Use a closed field allowlist with local validation and rejection of everything else. Record the scientific need for each field.
- Generalize exact hardware counts, versions and times. Assess digests as potential linking keys.
- Test singling out, linkage and inference on payloads, stored records and releases against a threshold set beforehand. Withhold rare groups. Do not claim anonymity from the removal of direct identifiers alone.
- Contribution never bypasses safety, quality or local authorization. Central recommendations are declarative hypotheses, never execution authority. Negative results are retained.

## 6. Proportionate, documented assessment

External legal approval is not a standard precondition for development, integration, verification or release. It is replaced by a proportionate, documented assessment of applicable law, privacy risk, licence rights and actual data processing, based on primary legislation, official guidelines and publications of competent authorities. The assessment records its sources, certainty and open risks and is not a compliance certificate.

- Update it when purpose, fields, recipients, terms or data flow change materially, not for every change.
- A specific statutory obligation or a material unresolved risk is reported with the affected function and the reason. It holds only that function.
- Technical, privacy, security and scientific tests are unchanged.

Known open question: no ruling was found on whether consent under ePrivacy Directive Article 5(3) is freely given where an application is meant for participants in a research programme. That its functions depend neither on joining nor on sending mitigates this; it does not remove the uncertainty. Do not rely on the "strictly necessary" exemption for background contributions.

## 7. Activation of external transmission

External collection and transmission stay disabled until all of the following are recorded:

1. The actual end-to-end data flow, including transport metadata, logs and retention, is verified.
2. The re-identification test passes its predefined threshold.
3. All states and transitions in section 3 pass tests, including a withdrawal during a send.
4. An independent security review of the client, the service and the release path is complete and its findings are resolved.
5. The privacy notice and terms match actual behaviour and name the controller, contact route, legal basis, recipients, retention and rights.
6. The balancing test, processor terms, processing record and impact-assessment screening are documented where applicable.
7. The assessment in section 6 covers the final version.
8. The maintainer explicitly approves activation and its scope, on one bundled proposal with the actual data flows, privacy safeguards, remaining risks and test results.

Autonomous synthetic experiments, simulated usage states, local processing and optimization, the collective knowledge architecture, machine learning, research planning, minimization, anonymity validation and transfer preparation with synthetic test data continue without waiting for this list.

## 8. Consequences

Update references to ADR-004 and to mandatory external review in `AGENTS.md`, `ROADMAP.md`, `docs/ROADMAP.md`, CR-001 §6, ADR-002, ADR-005, ADR-006, `docs/legal/`, the participation review packet and register items S03.1 to S03.3. Keep historical records intact. Do not change register weights or award points through this decision.

## References

- Court of Justice of the European Union. (2019). *Planet49*, C-673/17, paras. 58–59, 64, 69–71.
- European Data Protection Board. (2020). [Guidelines 05/2020 on consent under Regulation 2016/679](https://www.edpb.europa.eu/system/files/documents/files/file1/edpb_guidelines_202005_consent_en.pdf), paras. 32, 37–41, 46–54, 110–119.
- European Data Protection Board. (2024). [Guidelines 2/2023 on technical scope of Article 5(3) of ePrivacy Directive](https://www.edpb.europa.eu/system/files/documents/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf), paras. 31–33, 52–53, 56.
- European Parliament & Council of the European Union. (2002). [Directive 2002/58/EC](https://eur-lex.europa.eu/eli/dir/2002/58/oj), Article 5(3) and Recitals 24–25.
- European Parliament & Council of the European Union. (2016). [Regulation (EU) 2016/679](https://eur-lex.europa.eu/eli/reg/2016/679/oj), Articles 5–7, 11, 13, 25 and Recitals 26, 32, 33, 42, 43.
- Netherlands. [Telecommunicatiewet](https://wetten.overheid.nl/BWBR0009950), Article 11.7a.
