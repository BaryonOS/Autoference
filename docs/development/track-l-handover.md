# Track L handover — collective application integration

## 2026-12-08 — L01.1, bounded structural snapshot slice

Inspected main `84a16e7fc3a5ada14546d15ae71f579dada076e8`. Prerequisites C01.1 and F02.1 are recorded done; all other current L tasks are dependency-blocked. No prior L pull request found in the initial open PR readback. Main push software/research, Essential native and CodeQL workflows reported success. ADR-005 is proposed in PR #48 and complementary ADR-006 in PR #49; preserve the BaryonOS-exclusive system controller boundary and general-domain research direction. This slice does not change any scope, register, production policy, hosted code, UI or shared dependencies.

- Source: `native/contracts/src/collective_fixture.rs`, `native/contracts/src/collective_fixture/bundle.rs`.
- Bounded existing fixture snapshot wire, exact field allowlists (including evaluation and model nesting), fixture markers, digest linkage, raw signed manifest bytes and signature encoding. The returned type is explicitly unverified; content linkage cannot establish trust. The fixture model is inspected, never executed.
- Software regression vectors added, not run locally: this environment has no Rust toolchain or reachable git remote. CI is the next execution environment. No physical or production evidence.
- Limitations: serde_json Value does not independently reject duplicate known JSON keys; before trust promotion add duplicate-safe typed decoding or an equivalent reviewed constraint. The recommendation has not yet been recomputed from the signed model. The current manifest has no signed issue/expiry time; the existing Workerd export contains the recommendation only, not bundle/key. No network or authorization API.
- Exact next action: coordinate an independently reviewed Ed25519 provider and both lockfiles with F/M (M04.1 PR #52 modifies locks); coordinate fixture bundle/key export, authenticated freshness semantics and staging workflow with C/F (F04.2 PR #51 modifies workflow). Reuse the current signer and local Workerd harness. Implement independent signature verification, trusted time/refusal, exact recommendation recomputation, duplicate-safe parsing and actual cross-language positive/negative vectors; never equate a locally assigned TTL with a signed publication expiry.
- Keep L01.1 in progress; L01.2/L01.3 depend on accepted L01.1 and other merged prerequisites. L03.1 depends on S01.1. No progress score changes. Central guard owns acceptance.

No physical tests, operational collection, third-party OS-wide policy actuation or new research rights are authorized by this slice.
