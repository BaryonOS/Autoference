# H03.2 — normalized allocation-evidence reconciliation

Source checkpoint: `fa56b33f3862e30b5da7693c64e04bcc50dc1082`. This is an independent fixture-only slice while H03.1 and runtime ownership/association are incomplete, not acceptance of H03.2.

- `native/core/src/hardware/allocation_evidence.rs` reconciles normalized Qwen4Exp initialization allocation records against expected target/draft regular and K-only indexer cache geometry, precision, context, marker and ordering; separates recurrent allocation and compute buffer maxima. Exact rational arithmetic retains hundredths-MiB reporting, the 0.025 MiB tolerance and 12% conservative cache envelope; ambiguous or contradictory records fail closed. Selected-device attribution is a fixture declaration, not a discovered or authenticated association.
- Eight shared positive and negative vectors and six Rust tests plus one Python test exercise the normalized records and unchanged Python reference. Remote compilation and tests remain pending at this source checkpoint.
- No raw log decoder, model/runtime trust, verified backend association, real ownership, PLE lazy-mapping proof, physical observation, integrated allocation approval, calibration or admission. The R/M/O-owned actual evidence and H03.1 gate remain required; no score change.
- Related slices: #213 (revision-bound persistent geometry), #216 (weight/workspace), #218 (QSA/PLE engineering bounds). Keep independent CI and protected integration evidence separate; do not treat any fixture as actual workload results.
