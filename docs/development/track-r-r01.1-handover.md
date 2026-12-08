# Track R — R01.1 concurrent slice handover

Checkpoint: 2026-12-08, main 84a16e7fc3a5ada14546d15ae71f579dada076e8. R01.1 is ready under the merged register; F02.1, H01.1 and M01.1 are accepted foundations. No pre-existing R01.1 PR was found. R02.1 independent protocol fixture PR #56 is separately owned by this track; keep its changes and handover intact.

Branch: track-r/r01-1-reviewed-runtime-contract. Source paths: native/core/src/runtime.rs, native/core/src/lib.rs and docs/architecture/essential-reviewed-runtime-contract.md. Exact reviewed llama.cpp source revision, trusted manifest digest/selected capability contract, open-file identity rechecks, typed CPU reference flags and existing authorized M-owned model selection. No executable/model path, process launch, network, renderer authority or activation. No new dependencies. Tests authored; no local Rust toolchain or clone; exact-head CI not yet verified.

Next: submit draft R01.1 PR, verify exact-head CI, address review/conflicts and record observed evidence. Reconcile R02.1/#56 and the pending ADR-005/006 rubric with main. R01.2 needs merged R01.1; do not start production execution. H05.1 is currently unaccepted, so R06.1 waits. Track R central handover remains docs/development/track-r-handover.md in #56; use this separate file to avoid parallel add/add conflicts and reconcile after integration. Central guard owns formal acceptance and progress score.

Source implementation commit: 5a62042720883fb61d4aafa5e18c52db6e8ae4d1. Source assessment: docs/progress/assessments/2026-12-08-R01.1-reviewed-runtime-source.json. No current-head CI evidence yet.
