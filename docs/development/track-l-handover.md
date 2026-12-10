# Track L handover — collective application integration

## 2026-12-08 — L01.1, bounded structural snapshot slice

Inspected main `84a16e7fc3a5ada14546d15ae71f579dada076e8`. Prerequisites C01.1 and F02.1 are recorded done; all other current L tasks are dependency-blocked. No prior L pull request found in the initial open PR readback. Main push software/research, Essential native and CodeQL workflows reported success. ADR-005 is proposed in PR #48 and complementary ADR-006 in PR #49; preserve the BaryonOS-exclusive system controller boundary and general-domain research direction. This slice does not change any scope, register, production policy, hosted code, UI or shared dependencies.

- Source: `native/contracts/src/collective_fixture.rs`, `native/contracts/src/collective_fixture/bundle.rs`.
- Bounded existing fixture snapshot wire, exact field allowlists (including evaluation and model nesting), fixture markers, digest linkage, raw signed manifest bytes and signature encoding. The returned type is explicitly unverified; content linkage cannot establish trust. The fixture model is inspected, never executed.
- Software regression vectors added, not run locally: this environment has no Rust toolchain or reachable git remote. CI is the next execution environment. No physical or production evidence.
- Limitations: serde_json Value does not independently reject duplicate known JSON keys; before trust promotion add duplicate-safe typed decoding or an equivalent reviewed constraint. Independent fixture prediction recomputation now implemented; still requires signed trust, actual Workerd vectors and passing CI. The current manifest has no signed issue/expiry time; the existing Workerd export contains the recommendation only, not bundle/key. No network or authorization API.
- Exact next action: coordinate an independently reviewed Ed25519 provider and both lockfiles with F/M (M04.1 PR #52 modifies locks); coordinate fixture bundle/key export, authenticated freshness semantics and staging workflow with C/F (F04.2 PR #51 modifies workflow). Reuse the current signer and local Workerd harness. Implement independent signature verification, trusted time/refusal, duplicate-safe parsing and actual cross-language positive/negative vectors; never equate a locally assigned TTL with a signed publication expiry.
- Keep L01.1 in progress; L01.2/L01.3 depend on accepted L01.1 and other merged prerequisites. L03.1 depends on S01.1. No progress score changes. Central guard owns acceptance.

No physical tests, operational collection, third-party OS-wide policy actuation or new research rights are authorized by this slice.

## Follow-up — draft PR #57

- Initial exact-head software/research verification passed (run [48165038973](https://github.com/BaryonOS/Autoference/actions/runs/48165038973)); the collective staging run [48165039142](https://github.com/BaryonOS/Autoference/actions/runs/48165039142) passed local Workerd and earlier JS checks, but the Rust step failed with E0277 (SHA-256 result lacks LowerHex). Corrected formatter using the existing native bytewise pattern. No new-head test pass claimed yet.
- Added independent bounded fixture kernel recomputation, local request binding, mismatch and out-of-support refusal tests; the type remains explicitly unverified.
- Coordination posted on PRs #59 (C, signed time and actual bundle/key), #51 (F, staging and shared dependencies), #52 (M, locks). Await coordination before shared file edits. No duplicate CI watcher or acceptance actions.

## 2026-12-08 — protected queue and duplicate-key follow-up

- Maintainer clarified that each specialist owns their own protected admission and integration; no central PR guard is assumed. The register remains separately reconciled. The current main at the start of this continuation was `94a92afe446c965d96837b6f5b1f503d53aa5251`; ADR-005 and rubric v2 are integrated; L has six points and eleven tasks, only L01.1 currently eligible.
- Owned [PR #57](https://github.com/BaryonOS/Autoference/pull/57), head `4e339a55f59080c9c94eba5d4805b747f3d44619`: exact-head [software](https://github.com/BaryonOS/Autoference/actions/runs/48165392201), [staging](https://github.com/BaryonOS/Autoference/actions/runs/48165392149), [native](https://github.com/BaryonOS/Autoference/actions/runs/48165391740), [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48165391786) all succeeded. ECC two pass/two neutral; CodeRabbit skipped and Codex review quota exhausted. No unresolved inline threads returned at last inspection. Actual queue admission recorded 21:30:53Z on maintainer account; generated merge group `086f505447f8c0d9eb58df382030e7c98b6ca9d7` with [software](https://github.com/BaryonOS/Autoference/actions/runs/48166099593), [native](https://github.com/BaryonOS/Autoference/actions/runs/48166099701), [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48166099678) all successful. PR was still open at last observation; no merge claimed.
- Owned [draft PR #68](https://github.com/BaryonOS/Autoference/pull/68) began from `f4fb2969469c3d363676a9b7b954b31c0e609091` during queue processing. Initial head `613ca076e24bea3090bbde794a1da1204dbee682`: [staging](https://github.com/BaryonOS/Autoference/actions/runs/48167085587) and [software](https://github.com/BaryonOS/Autoference/actions/runs/48167085572) passed. This follow-up explicitly stacks the exact #57 source while it is queued, applying duplicate-key refusal to recommendation, outer bundle, envelope/manifest and model. Keep draft until #57 is confirmed merged and the branch is updated from actual main; no duplicate queue admission. A deterministic Python design check of 10,000 generated JSON inputs was performed, not Rust evidence. New full-wire Rust regression tests await CI.
- Exact next action: reconcile #57 merge and merge-group evidence, integrate actual main into #68 with a non-force branch merge if needed, verify #68 diff excludes already integrated #57 work, run fresh exact-head checks, inspect reviews, then request protected admission only for the completed slice. No direct merge. For final L01.1 continue coordinated Ed25519 provider + lockfiles, actual Workerd signed bundle/key vectors and authenticated freshness. No eligible separate L task under current merged register (S01.1 still open). No acceptance points, physical or live evidence.

## Protected integration of structural slice

PR #57 merged at `086f505447f8c0d9eb58df382030e7c98b6ca9d7`. All three merge-group workflows succeeded. A compare from that merge commit to main `43e852012086111142ce19077af146b99c81d9e3` showed zero behind; the three owned implementation/handover blobs on main match the #57 head exactly. Actual merge confirmed, not a task acceptance or score update. PR #68 is reconciled with current main using a non-force branch merge; only duplicate-key refusal, regressions and L handover/assessment changes should remain. Recheck exact head and reviews before protected admission. S01.1 PR #61 merged at `292d9323d0ea5fc4c71fef1196e90fc3576fbe5e` with green merge-group workflows, but its task remains open in the register; inspect the source-bound security inventory and assessment before starting L03.1. No physical or live evidence.

## 2026-12-10 — L02.2 closed fixture receipt boundary

Track L, branch `codex/l02-2-fixture-receipt-wire`, based on verified main
`9991ea01d43a61e7b2c9eafbb001246e664e23a4`. Work on the closed fixture
response boundary while L01.2 [#239](https://github.com/BaryonOS/Autoference/pull/239)
runs through the protected queue. The branch does not depend on #239.

- Goal: distinguish a closed fixture lookup reporting no receipt from an
  exact match to the independently expected receipt or a refusal. Require
  the same digest for an original and repeated fixture submit response.
- Invariant: accept only the two bounded response shapes emitted by the
  existing closed fixture service. Response data do not establish peer
  authentication, authorization, admission, deletion or a retry decision.
- Write set: `native/contracts/src/collective_fixture.rs`, the new
  `collective_fixture/receipt.rs` and its public synthetic test vector,
  this handover and one append-only L02.2 assessment. The receipt export
  sits at the start of the module and is disjoint from #239's
  local adapter export. No changes to C's schema, service or training,
  O's eligibility, R's execution or U's presentation.
- Acceptance: exercise actual synthetic service receipt bytes using
  the existing closed fixture client/server test ports. Run the locked
  Rust boundary tests, full native workspace and fixed register check.
  Verify both response shapes, absent lookup, identical replay, wrong
  digest, unknown/duplicate fields, malformed and oversized bytes.
- Evidence limit: the fixture tests prove response parsing and digest
  matching only. L02.1, L01.3 and the reviewed C03.2 contract are still
  required to implement an application outbox, claim binding, durable
  duplicate suppression, restart recovery and withdrawal.

Local Node 26.15.0 produced the checked-in public response vector
through `closedService`, `LocalD1(":memory:")` and `TestQueue`. One
generated row was claimed, looked up before submission, submitted,
replayed, then looked up again. The expected digest was computed
independently by the existing JavaScript contribution/hash contract
before submit. Only synthetic response bodies and the expected digest
are retained. The claim, lease and test bearer credential are omitted.
Both submissions match even though the second response has no queue
wake. The Rust matcher rejects a different digest, does not promote
server-reported eligibility or outcome, and keeps missing separate from
a malformed response.

Local Linux x86_64 evidence: vector generator exited 0; locked
`cargo test --manifest-path native/Cargo.toml -p autoference-contracts --lib collective_fixture`
exited 0 (15 passed); locked native workspace, with the existing actual
local Workerd recommendation vectors, exited 0 (499 passed, eight
ignored). The existing `native/storage/src/runtime_journal.rs:89`
unused-Result warning remains. `python3 tools/run_tests.py` exited 0
under umask 0022 (293 tests, five skipped). Fixed register, repository
verification and whitespace checks exited 0. No local Tauri runtime
check or physical tests. No production service request or transmission.

Next: publish a draft, verify exact-head software, native, CodeQL,
collective staging and unsigned packages, review and submit through the
protected queue. Continue with the durable native outbox and claim
binding only once the shared contribution and claim contracts and
their privacy/withdrawal decisions are ready.

Review correction on [#247](https://github.com/BaryonOS/Autoference/pull/247).
The oversized test originally used whitespace alone, which fails JSON
decoding without exercising the cap. The boundary test now uses the
same valid lookup response at exactly 512 bytes and at 513 bytes.
Recheck all applicable workflows on the corrected head before queue
admission. The earlier exact-head evidence remains historical.
