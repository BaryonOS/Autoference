# Consolidation and source-verification methodology

## Provenance and scope

The transport package was reconstructed from completed research. This revision is a bounded editorial verification of that package, not a new literature investigation. The earlier completed independent narrative (19-file package reported), collective-learning narrative (supplement archive reported), and consolidated narrative (17-file archive reported) were inspected. The two earlier narrative files were recovered through indexed file access; raw-byte materialization was unavailable. The current consolidation narrative was available in the completed research report. The original 17-file archive and its members were not available in the working directory or returned by the targeted library search. No earlier archive is represented as byte-recovered.

The reported digests are retained only as historical provenance: collective supplement `56f26fc96aea2ced6f409b8e8a34a2b6fa5f330af2b728d8ca9fe5eec1a64810`; consolidation `56866822fa42c0c253e05add62d6bccb76fcf6b8b1f7708019a3954cf96c0cd9`. Their bytes were not recovered and these hashes could not be reproduced. The reconstructed transport archive has SHA-256 `3f52f2f838159e918a3f3039b36385934bdaabf32ac6706fd250e56e5b7c2cec`; all 16 original member hashes and its ZIP CRC were verified before editing. The [transport manifest](TRANSPORT-SHA256SUMS.txt) remains unchanged; the [integrated manifest](SHA256SUMS.txt) identifies the revised bytes.

## Earlier search record

The completed reports described targeted reviews of inference systems, hardware/backend capabilities, adaptive search, experimental methodology, transfer, domain shift, calibration and cost. The consolidation recorded primary proceedings sources from JMLR, PMLR, NeurIPS and CVF, alongside repository documents and technical source investigation. Its report supplied source URLs for eight core publications. This is a targeted synthesis, not a systematic review. Complete historical query logs, screening counts, inaccessible studies, and exact screening times could not be recovered; none are invented.

Inclusion: a source supports a mechanism, experimental method, claim or material limitation. Exclusion: marketing performance, unsupported cross-platform extrapolation, or irrelevant citation volume. Technical documentation can establish availability at a pinned version, not improvement. Publication bias, underreported failed optimizations and indirectness to consumer inference constrain conclusions.

## Claim-specific classification

| Level | Definition |
|---|---|
| E1 | Multiple independent, methodologically robust investigations or a valid synthesis supporting the same specific empirical claim |
| E2 | Controlled empirical research with transparent methods, baselines, measurements and adequate validation |
| E3 | Methodologically documented preliminary or engineering research with material limitations |
| E4 | Single-system, insufficiently controlled, or limited-reproducibility observations |
| E5 | Untested hypothesis, proposed mechanism or exploratory observation without adequate empirical confirmation |
| T-FORMAL | Formal mathematical/theoretical result within stated assumptions; not an empirical rank |
| T-TECH | Primary technical specification/source at a verified revision; does not establish speedup |
| T-POLICY | Explicit project requirement or reported governance; not empirical evidence |

Directness is independent of evidence strength. Appraise research design, control, validity, sample/repetition count, replication, uncertainty, reporting bias, conflicts, versions, hardware, models, workload and applicability. E1 is not assigned in this package because independent replication for the precise retained claims was not established. All 21 retained references were subjected to targeted source checks on 7 December 2026. Access was generally limited to primary abstracts, publication metadata and selected original excerpts; full methodological assessment, independent replication and comprehensive correction/retraction checking were not established. Therefore empirical claims are provisionally E3, rather than E2 solely because a controlled design or peer-reviewed venue is reported. Formal claims are marked T-FORMAL within their assumptions; project requirements T-POLICY. These supplemental tiers refine, not replace, the [canonical evidence classification](../results/evidence.md): external claims remain literature-supported, original hypotheses remain research hypotheses, proposed mechanisms remain proposals and policy is not evidence of performance. No claim has been attributed a numerical Autoference effect.

## Reference reconciliation

The eight core source IDs are `ben-david-2010`, `bergstra-2012`, `dao-2022`, `falkner-2018`, `lee-h-2021`, `li-2018`, `park-2020`, and `wang-2019`. Their original URLs and metadata derive from the completed consolidation; the editorial source checks are recorded in [reference-verification.csv](reference-verification.csv). Additional records retained from the earlier narratives are `chen-2023`, `kwon-2023`, `sheng-2023`, `song-2024` (supersedes `song-2023`), `zheng-2024` (supersedes `zheng-2023`), `georges-2007`, `kalibera-2013`, `russo-2016`, `lehman-2011`, `mouret-2015`, `henderson-2020`, `perrone-2018`, and `lee-e-2021`. They are retained because their associated mechanisms are described in the original reports; two preprints were replaced with definitive publications supporting the same claims.

Earlier cited works not necessary for this reconstructed claim set include Akiba et al. (Optuna), Bergstra et al. (TPE), Lindauer et al. (SMAC3), Bach and Maloof (concept drift), Ram (warm-start optimization), and Smejkal et al. (energy accounting). These are not rejected or claimed erroneous; their full records and current publication status were not reverified. They may be reconsidered from the earlier narratives if the integrator expands claims. Technical source assertions lacking recovered commit/file/line provenance are retained only as candidate mechanisms; executable support remains unverified.

The revised bibliography uses APA 7 author–date structure and alphabetical ordering. Lee first-author initials disambiguate the two 2021 works. Hyperband uses the JMLR publication year 2018. Ben-David and Pál follow the published first-page spelling; publisher metadata supplies the author sequence. The final PowerInfer and SGLang publications replace their earlier preprints. The author-affiliated record for Kalibera and Jones identifies a corrected manuscript; IEEE and CVF pagination for Wang et al. differs. DOI and persistent URL evidence, scope of primary access and remaining uncertainties are documented per reference. These are editorial checks rather than a systematic review or complete full-text verification.

## Source precedence

1. User's binding research mandates and exclusions.
2. Actual repository governance at integration time.
3. Completed consolidation narrative for reconciled identifiers and core-source provenance.
4. Independent and collective narratives for scientific content omitted from shorter consolidation reporting.
5. Newly structured operational proposals in this reconstruction, explicitly prospective and subject to review.

The repository default branch was inspected at `5c49ac41e132512e5654d8e79ea8bb8c63878a8d`; PR #2 is merged and RQ-01–RQ-22/H-01–H-22 remain canonical. AGENTS.md, contribution and licensing rules, safety and data policy, current local and collective protocols, registries and roadmap were inspected. No canonical documentation is replaced. This supplement does not modify the current memory-admission corrections or physical benchmark validation.
