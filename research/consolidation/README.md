# Autoference — Consolidated Scientific Foundation

**Status:** editorially checked reconstruction, 7 December 2026; prospective research; not independently peer reviewed.

This package reconstructs the documented contents of the previously reported 17-file consolidation from its completed narrative report and two earlier research narratives recovered through file search. The earlier ZIPs and individual source artefacts were not accessible as bytes. This is not a byte-identical recovery. No new literature investigation, inference experiment, runtime modification or data import was performed. Targeted reference verification and repository inspection occurred during editorial preparation. The earlier report's archive digest does not apply to this reconstruction. The actual reconstructed transport archive has SHA-256 `3f52f2f838159e918a3f3039b36385934bdaabf32ac6706fd250e56e5b7c2cec`.

## Contents

| File | Purpose |
|---|---|
| [research-literature-review.md](research-literature-review.md) | Consolidated scientific rationale and APA-style references |
| [research-search-methodology.md](research-search-methodology.md) | Search provenance, claim-dependent levels of evidence, source limitations |
| [identifier-reconciliation.md](identifier-reconciliation.md) | Reconciliation of existing questions and prospective refinements |
| [identifier-mapping.json](identifier-mapping.json) | Machine-readable mappings, unresolved original identifiers and record schema |
| [consolidated-validation-protocols.md](consolidated-validation-protocols.md) | Search, benchmark, proxy, quality and safety protocols |
| [collective-architecture-evaluation.md](collective-architecture-evaluation.md) | Prospective collective architecture and ten operational tests |
| [evidence-register.csv](evidence-register.csv) and [evidence-register.json](evidence-register.json) | Identical claim-level appraisal records in two formats |
| [optimization-catalogue.json](optimization-catalogue.json) | 32 research candidates; not an executable configuration catalogue |
| [optimization-catalogue-notes.md](optimization-catalogue-notes.md) | Taxonomy, capability model, schema and coverage |
| [compatibility-matrix.csv](compatibility-matrix.csv) | Candidate hardware/software coverage, no compatibility certification |
| [priorities-limitations-roadmap.md](priorities-limitations-roadmap.md) | Non-blocking implementation and experiment sequence |
| [references.csl.json](references.csl.json) | Bibliographic records; verification status in notes |
| [publication-manifest.json](publication-manifest.json) | Exact proposed paths, integration preconditions and PR instructions |
| [FINAL-AUDIT.md](FINAL-AUDIT.md) | Validation results, provenance gaps and editorial decisions |
| [reference-verification.csv](reference-verification.csv) | Primary source checks, access limitations and claim appraisal |
| [TRANSPORT-SHA256SUMS.txt](TRANSPORT-SHA256SUMS.txt) | Original, unmodified transport member checksums |
| [SHA256SUMS.txt](SHA256SUMS.txt) | SHA-256 of every other file in the editorial revision |

## Research boundaries

The authoritative repository is BaryonOS/Autoference. The last completed consolidation reported PR #2 merged, with RQ-01–RQ-22 and H-01–H-22 reserved; its last PR-head commit was `254a077f6cfd61d55e28fec36e60fdc3cb3abf14`. The current default branch was inspected at `5c49ac41e132512e5654d8e79ea8bb8c63878a8d`. PR #2 is merged. The [local registry](../questions/hypotheses.md), [collective registry](../questions/collective-learning.md), [evidence policy](../results/evidence.md), [benchmark protocol](../protocols/benchmark-v2.md), [collective protocol](../protocols/collective-learning-v1.md), [CR-001](../../docs/architecture/reciprocal-research-participation.md), [AGENTS.md](../../AGENTS.md), and [ROADMAP.md](../../ROADMAP.md) take precedence. These files are a single non-authoritative supplementary namespace; nothing in this package changes an operational requirement or current memory-admission corrections. No new top-level RQ or H identifiers, empirical finding IDs, or negative-result IDs have been assigned.

Only attributable, comparable Autoference-generated physical experiments may enter its empirical dataset. Predecessor-script measurements, unrelated benchmarks and synthetic fixtures must not enter physical training/evaluation or published Autoference results. Prior external configurations may be considered only as explicitly authorized unscored hypotheses. Private Mode remains the default; the collective track is proposed and non-blocking.

## Integrity

`TRANSPORT-SHA256SUMS.txt` is preserved byte-for-byte from the reconstructed source ZIP; it verifies the source archive members, not these edited files. To verify the integrated package, run `sha256sum -c SHA256SUMS.txt` from this directory. The integrated manifest excludes itself by design. See [FINAL-AUDIT.md](FINAL-AUDIT.md) and [publication-manifest.json](publication-manifest.json). No empirical benchmark dataset, executable catalogue or operational change is included.
