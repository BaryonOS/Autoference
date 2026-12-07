# Changelog

## Repository initialization — 2026-12-07

The Autoference name is adopted within the BaryonOS organization. The delivered InferenceAutotuner v0.1.1 source, test suite, catalog, test record and MIT license are imported unchanged. The English documentation replaces the historical Dutch README; repository governance, research registries, data schemas, package metadata and lightweight verification are additions, not changes to inference behavior. Both archives and per-file hashes are recorded in [provenance](research/provenance/release-archives.json). No prior Git commits are reconstructed.

## InferenceAutotuner 0.1.1 — archive dated 2026-12-07

- Q8_0 primary KV reference, separate F16 protocol, conditional KV and operation offload.
- Tensor-aware routed-expert allocation estimates and corrected GPU repeating/output layer evidence.
- Conditional bundled MTP with real draft and accepted-token counters; expanded memory-loading and MoE choices.
- Optional multivariate/grouped Optuna TPE and categorical kernel-regression fallback; cost-aware and protected exploration, pair-coverage/fractional proposals and crossover/mutation.
- Legacy configurations as rebenchmarkable hypotheses, and weighted multi-context final selection.
- 32 tests in the original transcript; 32 passed in a fresh software-only execution. Guard, checked executor, hardware and database files are byte-identical to 0.1.0. Physical inference remains unvalidated.

## InferenceAutotuner 0.1.0 — archive dated 2026-12-07

Initial Linux/llama.cpp implementation with F16 reference, dynamic capabilities, conservative resource admission, watchdog/cgroup isolation, adaptive heuristics, SQLite and reporting. The archive is recovered and hashed; the historical transcript reports 20 tests. Limitations included forced no-KV-offload, conservative full-layer allocation and short-screen-biased ranking. No earlier physical benchmark data or Git history was recovered.
