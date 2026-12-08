# Track R — R01.1 concurrent slice handover

Checkpoint: 2026-12-08, main 84a16e7fc3a5ada14546d15ae71f579dada076e8. R01.1 is ready under the merged register; F02.1, H01.1 and M01.1 are accepted foundations. No pre-existing R01.1 PR was found. R02.1 independent protocol fixture PR #56 is separately owned by this track; keep its changes and handover intact.

Branch: track-r/r01-1-reviewed-runtime-contract. Source paths: native/core/src/runtime.rs, native/core/src/lib.rs and docs/architecture/essential-reviewed-runtime-contract.md. Exact reviewed llama.cpp source revision, trusted manifest digest/selected capability contract, open-file identity rechecks, typed CPU reference flags and existing authorized M-owned model selection. No executable/model path, process launch, network, renderer authority or activation. No new dependencies. Tests authored; no local Rust toolchain or clone; exact-head CI not yet verified.

Next: submit draft R01.1 PR, verify exact-head CI, address review/conflicts and record observed evidence. Reconcile R02.1/#56 and the pending ADR-005/006 rubric with main. R01.2 needs merged R01.1; do not start production execution. H05.1 is currently unaccepted, so R06.1 waits. Track R central handover remains docs/development/track-r-handover.md in #56; use this separate file to avoid parallel add/add conflicts and reconcile after integration. Central guard owns formal acceptance and progress score.

Source implementation commit: 5a62042720883fb61d4aafa5e18c52db6e8ae4d1. Source assessment: docs/progress/assessments/2026-12-08-R01.1-reviewed-runtime-source.json. No current-head CI evidence yet.

## Integration checkpoint

PR #64 merged through protected queue at 21:45:29Z, head f75f88ee9955d7209a248dcbfc47556335e2eadf, merge 13f32268b06a12cd520eb720a4e2e1ef22482520. Earlier exact head native 48166628934/research 48166628935/CodeQL 48166629143 passed; all five named native runtime regressions verified on three platforms. Merge-group native 48167997577/research 48167997887 passed; expanded CodeQL 48167997624 failed Rust SARIF publication after temporary ref deletion. See append-only R01.1 merged-scan-reconciliation assessment. Source identical in main. Full acceptance still pending fresh scan reconciliation; R01.2 fixture slice proceeds under merged specialist workflow. No formal register or score edits.

## Fresh scan reconciliation

#89 merge-group commit d1ec69080d9ef6881e1bba0ca4be854d8ba599a1 passed expanded CodeQL 48172280308, native 48172280256 and research 48172280327. Runtime identity implementation is unchanged from #64 after removing only added module declarations. This reconciles the earlier SARIF upload failure with fresh source-bound verification, not a retrospective successful result. Narrow software-task done proposal recorded separately; no register/gate acceptance or production claim.
