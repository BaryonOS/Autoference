# Track L — bounded local fixture wire client

2026-12-08. L01.1 follow-up; inspected main `13234fea0ca55cc8ca8ec3d02c0587a541b20882`. Draft explicitly stacked on exact owned #126 head `4f89d8aad4047bfac0bd9d5de1e2fe0f74c0423a`; #126 is not treated as merged. Reconcile actual main and #126 protected integration before readiness.

- Compose the existing recommendation and bundle parsers with the C/L-agreed signed freshness checker in one public local-fixture byte entry point. Return typed refusal for malformed recommendation/bundle; retain the existing authenticated/consistent/time result and all documented limits. No new parser, signer, network, storage, execution, IPC, cache or production authority. Trust pin, clock and original request remain independent local inputs.
- Extend the existing synthetic signed-v2 regression with raw-wire positive/negative, bounded input, executable-field, stale, wrong-key, unavailable-clock and request-mismatch checks; the actual legacy Workerd regression now calls the same raw gate and refuses missing signed validity. Tests authored, not locally executed. Fresh exact-head staging, native, software and CodeQL evidence required.
- #126 previous exact-head staging 48181071584 passed 11 unit + 1 actual legacy Workerd integration test, software 48181071549/native 48181071437 passed; CodeQL 48181071551 was still running at last inspection. #136 evidence-only head d45edcc5e7dd4770c3c144e1439f2aee33ff7d51 software 48181460766/native 48181460818 passed, CodeQL 48181460805 pending. #136 auto-merge was enabled but no actual admission had been observed. #106/#116 merged, with recorded green protected group evidence.
- C agreed fixture-only signed interval semantics in #123 comment 7533777110. Actual C-owned timed publication and export remain pending coordination request 7533916157 (proposed separate timed export and independently chosen clock). Do not change hosted issuer or claim actual timed Workerd evidence until that output exists. After #126 integrates, reconcile this draft, verify exact head, add the actual timed regression after agreement and separately review/queue the scoped slice. No register or score edits; L03.1 prerequisite reconciliation #125 remains separately owned.

## Cross-track integration failure and timed export consumer

#126 and #136 passed all exact-head workflows and actually entered the protected queue, but their merge-group software runs 48182614088 and 48182780992 failed at the S-owned `test_all_structurally_valid_synthetic_fields_are_classified`: C #123 adds nine prospective paired-rate paths missing from S #134's inventory. #126 group 10ad7832997eb09f1b8fab065c031e2c8acb952c; #136 group 614e5a63e4d53c0dcf2a72da727484816ca00cee. Coordination posted on S #134, C #143 and both owned PRs. Do not retry stale failing integration evidence, alter S-owned classification, or relax its test. Wait for protected correction and reconcile actual queue removal/main before fresh verification.

Initial #142 exact head `b86bd7df9643125884c5a5b37c7b83f013391a59` collective staging 48182811293 and software 48182811302 passed; native 48182811194 and CodeQL 48182811036 were incomplete at last observation. C-owned draft #143 head `eb29ee31c0c65c69f68460855478fff576eb4d19` matches agreed timed export: base prefix + .timed, same four files plus .clock.json with independently selected issued_at/expires_at. Added native-only timed integration test to the existing test module. It requires the five exports whenever existing staging CI supplies AUTOFERENCE_FIXTURE_WIRE; missing files fail, not skip or fabricate timed evidence. Wrong key, expired/future, missing clock, raw executable field, changed query, signed validity tamper with recomputed digest and issue/expiry boundaries checked. New tests authored, not executed. Until actual #143 integration, staging can fail due to unavailable export; retain draft and no queue admission. #126 is an additional unmerged dependency. Do not overlay C files or create a competing publisher. After both merge, reconcile current main with only L-owned diff, rerun staging and all required checks, record actual timed test and protected integration. No production trust or task/score acceptance.

## Draft-only combined interoperability verification

Current main `7beb79b97baf9007f100fccf814d5bc89291a5b3`. Both L #126 and L #136 retained their queue admission; GitHub regenerated the groups after removal of the preceding S inventory mismatch. #126 group 7bc2a0f1a16b01d21d656ce72a4c3899c7f8a029: software 48183718625 and native 48183718695 passed, CodeQL 48183718874 incomplete. #136 group 4b54eb7b0985b842f27296825b3760cb9e738ea0: software 48183727712 and native 48183727624 passed, CodeQL 48183727755 incomplete. No merge inferred. #142 previous exact head `15bf27544b91e7c388fe69024b91e35457e65152` native 48183527001/software 48183526809 passed; staging 48183526779 failed only on missing timed export, 11 unit and legacy Workerd tests passed; CodeQL 48183526830 incomplete. S01.1 now done in main; L03.1 evidence includes one actual engine-created generation incumbent, read-only adapter and unchanged bytes. Separate register reconciliation only after #136 integrated; no gate or score change.

To test the actual C/L interoperability before final integration, this draft combines the *exact existing* C #143 head `eb29ee31c0c65c69f68460855478fff576eb4d19` (all four PR workflows passed: staging 48182954901, software 48182954915, native 48182954914, CodeQL 48182954903) and existing L head `15bf27544b91e7c388fe69024b91e35457e65152` with actual main as parents. All changed paths were verified disjoint, and the respective merge-base blobs matched current main; the C-owned blobs are retained verbatim, not a competing implementation. This is a draft-only test stack; #126 and #143 remain unmerged prerequisites, and this PR must not be admitted until both actually integrate and the visible diff is reconciled to L-only changes. No authorization to change the hosted issuer, deployment, production trust or research transmission. New combined exact-head CI required; if actual timed tests fail, diagnose before any admission. Preserve negative results and prior queue-group history.

## Native freshness protected integration and combined actual timed test

#126 merged through the protected queue at `7bc2a0f1a16b01d21d656ce72a4c3899c7f8a029` (timeline 2026-12-08 23:16:11Z). Exact-head staging 48181071584, software 48181071549, native 48181071437 and CodeQL 48181071551 passed. Its initial group 10ad7832997eb09f1b8fab065c031e2c8acb952c failed on the cross-track inventory mismatch, preserved above. GitHub regenerated the group after removing the failing predecessor; new group software 48183718625, native 48183718695, CodeQL 48183718874 all passed; ancestry verified. The current main `af5c70f99ea12ac6a00169c2beef5efdd832cc93` contains the exact #126 owned source blobs. Non-force reconciliation of #142 with actual main preserves all unrelated main paths and the tested L raw-client diff. C #143 remains an unmerged exact draft-test dependency; its source is retained verbatim, not a competing implementation. Keep draft until separately merged and diff L-only.

Actual combined prior head `e16bc3bc11a9ae1922f7d4f119910a34bc8da3cf` collective staging 48184821319 / job 147896950291 passed both real local Workerd runs and all 13 Rust fixture tests (11 unit + legacy and actual timed signed-wire integration). The timed test used independently supplied clock, request and SPKI, including future/expiry, wrong key, tamper and executable field refusal. Software 48184820816 passed; native 48184820753 and CodeQL 48184820661 were incomplete at last inspection. These are actual combined pre-integration software results, not final-head evidence or acceptance. Fresh verification after this merge and final reconciliation with C's protected integration required. No operational authority or score change.


## Protected wire integration and local-file input closure

2026-12-09. #142 merged at `11f365e58f3a92950eeea54c13e283b6076286c9` (timeline 2026-12-08 23:54:38Z); verified ancestor of main 86c2e98d9abe150c8f49360a75f2b245c62c02bc. Follow-up base `041446bdf003a23662ded703234091c89d4ad681` advanced only O-owned handover/assessment paths. Admission observed 23:33:57Z. Seven C-owned files from the original combined stack match already integrated main exactly; actual regenerated group diff against 6a6085dac59801318250c9a41ba43b7d08834bd5 contains nine L-only paths. Historical exact head d566dac353584bf8a8d378471ea53aa03f5767ff staging 48185317647 job 147898691495 passed both real Workerd runs and 13 Rust tests; software 48185317623/native 48185317547/CodeQL 48185317605 all jobs passed. Earlier group 6758b536330627d19f0be81368cf28d33340391a software 48188847973 failed on three unclassified scenario content paths, preserved. GitHub regenerated the group, whose software 48189873561/native 48189873679/CodeQL 48189873686 all nine required jobs passed. Branch update was rejected by GitHub while queued; prepared reconciliation object 7a0bb208e73d70dd11e50d6854b0b59c4a3f9f96 was never pushed or substituted for the actual head. See PR #142 comment 7535133442. Old head predates current expanded packaging paths, so no current-policy package proof is claimed.

Follow-up: the raw byte gate already bounds parsing but one legacy smoke test used unbounded filesystem read, and only the harness had a bounded file reader. Add a narrow Rust adapter for caller-opened regular files at offset zero: preflight size, bounded read with overflow byte, typed local input refusal, reuse the exact existing parser/signature/request/time gate. The adapter opens no paths, performs no writes/network or cache/IPC, introduces no dependencies and cannot grant production trust or execution. Actual legacy and timed Workerd exported file tests cover authenticated/stale/future/wrong-pin/request refusal plus consumed file offsets and invalid clock/query. Portable bounded-input tests reuse the checked-in public vector. Existing raw negative vectors remain. Tests authored, not locally executed; require fresh current-head Actions including the expanded package matrix. No task acceptance before protected integration. L03.1 task-only #171 separately open; no shared register edits in this implementation.

## 2026-12-10 — L01.2 offline fixture cache read boundary

Track L, branch `codex/l01-2-offline-fixture-cache`, based on main
`fa9483fd19b2682c902393b720bde67347c290b1`. No open L PR or conflicting
writer identified for this write set. L01.1's local fixture input (#184) is
integrated at `9d85d4ba7d61364dc9a6426c7161f2a2f83f83bf`. Its
[staging](https://github.com/BaryonOS/Autoference/actions/runs/48191573788)
and protected [software](https://github.com/BaryonOS/Autoference/actions/runs/48193171392),
[native](https://github.com/BaryonOS/Autoference/actions/runs/48193171347)
and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48193171472)
passed. L03.1 is recorded done. O02.2 has merged CPU evidence slices and
protected integration work in #167, but its full compatibility and reuse
acceptance remains open. Work here is an independent fixture interface
slice under the parallel delivery workflow.

- Goal: read one caller-opened persisted fixture pair and either return
  revalidated synthetic advice for the current request or fall back.
- Invariant: the pin, allowed manifest, current request and reliable time
  are independent native inputs on each read. No influence on qualified
  incumbents, local authorization, resource limits or execution.
- Write set: `native/contracts/src/collective_fixture.rs`, its
  `collective_fixture/{signature,local}.rs` submodules, the Workerd Rust
  test, this handover and one append-only L01.2 assessment. Existing wire
  schema, raw and local check signatures, locks and workflows retained.
- Acceptance: locked Rust collective fixture tests, the actual locally
  generated legacy/timed Workerd vectors through staging, the locked
  native workspace, `python3 tools/progress.py --check` and all applicable
  protected workflows. Cover cold start, reopened files, exact request,
  changed allowed manifest, invalid/missing local time and stale refusal.
- Evidence limit: a persistent read across fresh handles proves fixture
  reload only. App-owned publication, real compatibility and profile
  selection, production revocation, IPC, physical and live acceptance
  require separate work. R #188 and U #226 own active changes to the shared
  Tauri root; no write to their command or presentation surfaces.

Implementation and Linux x86_64 fixture evidence: `lookup_cached_fixture`
reuses the existing wire and file intake. It rereads one signed pair
through opened regular-file handles at offset zero. A missing or
changed allowlist selection, incomplete inputs, exact request mismatch,
bad pin or unavailable/failing time check returns a typed cache miss.
The caller must source the allowed manifest from trusted local policy,
separately from these files. The cached result is a synthetic prediction
for the exact fixture request. It cannot participate as a qualified
profile. Freshness and invalidation are checked per lookup and do not
establish a production rotation or revocation policy.

Local verification with Rust 1.100.1, OpenSSL 3.5.5 and Node 26.15.0:
`npm ci --prefix collective/cloudflare/closed --ignore-scripts --no-audit --no-fund`
0, `node --test collective/cloudflare/closed/workerd.test.mjs` 0 (3 tests),
`cargo test --locked --manifest-path native/Cargo.toml -p autoference-contracts --lib collective_fixture`
0 (14 tests), and `cargo test --locked --manifest-path native/Cargo.toml`
0 (497 passed, eight ignored) with both real local Workerd vectors.
The workspace emitted the existing unused `Result` warning in
`native/storage/src/runtime_journal.rs:89`.
`python3 tools/run_tests.py` initially exited 1 under umask 0002 due to
three Debian package fixture file-mode failures. With umask 0022 it
exited 0 (293 tests, five skipped). Register validation and diff whitespace
check exited 0. No local Tauri runtime test (GTK/WebKitGTK development
packages and Xvfb unavailable). No physical tests, production service
request, data transmission, or separate coverage report.

Next: publish this owned slice as a draft, verify exact-head software,
native, CodeQL, staging and unsigned packages, then use the protected
queue if eligible. Before closing L01.2, reconcile O02.2, a private app
cache writer with restart-safe publication and the actual native
consumer. Shared Tauri registration is held by active R/U work.

## 2026-12-10 — L01.2 protected integration

Track L evidence-only follow-up on branch
`codex/l01-2-protected-evidence`, based on main
`8f85b7b6a239b296b420ee862a6536a7ba283f41`. This follow-up records
the verified status of the cache read boundary in this handover and the
append-only L01.2 assessment. The implementation and acceptance
register are preserved. Evidence checks are main ancestry, exact
source comparison, completed GitHub runs, fixed register validation
and repository verification. They establish integrated software
fixture behavior within the earlier scope.

[PR #239](https://github.com/BaryonOS/Autoference/pull/239) exact head
`5b45096c1a8b57d1670b790e0117c3126deb2dd1` passed
[software](https://github.com/BaryonOS/Autoference/actions/runs/48534851247),
[native](https://github.com/BaryonOS/Autoference/actions/runs/48534851262),
[CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48534851075),
[staging](https://github.com/BaryonOS/Autoference/actions/runs/48534851085)
and [unsigned packages](https://github.com/BaryonOS/Autoference/actions/runs/48534851031).
The [staging log](https://github.com/BaryonOS/Autoference/actions/runs/48534851085/job/149111381489)
confirms 14 Rust fixture unit tests and both actual local Workerd wire
integrations. Automated reviews from Graphify and Codex reported no
findings on that head. ECC returned two passes and two neutral results.
CodeRabbit skipped review.

GitHub recorded protected queue admission at 2026-12-10T11:32:48Z
and merge at 11:55:04Z as
`cb146e26a5a48d409cae9825c10a35c554bbed71`. The actual protected
group had base `90e5589988e141bea783ea3c8c92d1fe7cb1be83`.
Its [software](https://github.com/BaryonOS/Autoference/actions/runs/48537870628),
[native](https://github.com/BaryonOS/Autoference/actions/runs/48537870627)
and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48537870591)
workflows passed. The protected group changed the six scoped files.
The integration is an ancestor of inspected main and the four cache
implementation/test blobs match the exact PR head. Both Git checks
exited 0. No local Tauri runtime, physical evaluation or operational
activation was run.

Next: keep L01.2 in progress. Bind the read path to an app-owned,
restart-safe cache publication and the trusted current compatibility
scope when O02.2 is ready, then coordinate the shared Essential
entrypoint with U. PR #226 still has an overlapping Tauri write set.
Separate L01.1 task-only reconciliation remains serialized behind the
open shared-register change in #238. Neither task acceptance nor
progress score is changed by this closeout.

## 2026-12-10 — L01.2 Essential-owned offline fixture cache

Track L, branch `codex/l01-2-essential-offline-cache`, based on protected
main `f56bb2e961c2c7c16d2e8b86324c08d2b1f90c4f`. The prior R/U
entrypoint edits are integrated. Current O02.2 compatibility and C05.1
production trust remain incomplete.

- Goal: retain one authenticated fixture pair in Essential's app data
  directory and observe its revalidated availability through the
  existing Rust `local_knowledge_summary` command.
- Invariant: app-owned storage is separate from the engine database.
  Pin, allowed manifest and request come from the native development
  launcher, independently of cached bytes. Ordinary development uses
  current local time. The explicit startup probe can supply virtual time.
  Release
  builds have no fixture provider. Cache state grants no execution,
  qualification, research transmission or profile replacement.
- Write set: `native/contracts/src/collective_fixture.rs` and
  `collective_fixture/local.rs`, `native/core/src/lib.rs`,
  `native/storage/src/{lib,collective_cache}.rs`,
  `essential/src-tauri/src/{lib,offline_collective}.rs`,
  `tools/essential_startup_probe.py`, its timed public fixture vector,
  this handover and one append-only L01.2 assessment. No new dependency,
  command registration, workflow, frontend or register file.
- Acceptance: locked workspace and storage fixture tests, fixed
  register and repository verification, and the existing Linux
  WebView probe exercising actual publication, restart without input
  and expiry with the same local incumbent. Apply exact-head native,
  staging, software, code scanning and unsigned-package gates.
- Evidence limit: closed fixture publication and lookup cannot prove
  physical compatibility, loss-of-power behavior, production trust,
  native optimization or supported release platforms.

Implementation: the native development launcher can supply a closed
fixture policy and an optional complete pair at startup. Essential
publishes the verified pair transactionally in
`collective-fixture-v1.sqlite3` under its app local data directory.
`local_knowledge_summary` revalidates the slot and reports fixture
availability separately from incumbent inventory. An unconfigured
launch makes no cache access. Refusals leave prior committed bytes
available to future eligible lookups. Release builds have no fixture
launch provider. The WebView probe provisions the signed public Workerd
vector with separate launcher policy and checks cold start, publication,
reopen and expiry through the same command invoked by the application.

Local Linux checks: locked native workspace with two actual Workerd
wire exports exited 0 (519 passed, eight ignored). The isolated Rust
adapter probe ran with fresh processes and exited 0 for unconfigured
debug, fixture publication, offline reopen, expiry and disabled release
provider. The first unlocked scratch probe could not resolve the yanked
Serde pin (101); seeding its disposable resolution from the existing
native lock preserved the reviewed version. `python3 tools/run_tests.py`
under umask 0022 exited 0 (294 tests, five skipped). Local locked Tauri
check exited 101 during system dependency discovery (D-Bus development
metadata unavailable, with GTK/WebKitGTK and Xvfb also absent). The
actual WebView probe requires hosted native CI. No local Tauri runtime
execution, physical validation, approved production profile or research
transmission was exercised.

Review follow-up on #273: the probe reports an exit after complete IPC
markers separately from an exit before those markers, while still
failing an unexpected exit. Both cleanup signals ignore an already
exited owned process group. A deterministic Python regression covers
the final log read and cleanup race. The first exact-head Linux
WebView run (48551233338, job 149168500342) passed publication,
restart, expiry and unchanged incumbent checks. Repeat the actual
probe and all admission checks on the reviewed head.
The corrected adapter probe also verifies that an ordinary development
launch does not use a virtual clock supplied without the startup probe
switch and that a release launch leaves an existing fixture database
unchanged. Both outcomes were verified in isolated processes.

## 2026-12-10 — L01.2 offline cache clock revalidation

Track L, branch `codex/l01-2-essential-cache-clock` at
`683338faced73465f46db6ddf4a9e17c05fe3f89`. The app-owned cache
and durable outbox are integrated. O02.2, C05.1 and production
authorization remain separate gates.

Ordinary Essential development launch refreshes wall time for each
fixture verification. The process uses the later of current wall time
and the launch-time wall anchor plus elapsed time. This covers
suspend-like gaps where wall time advances and elapsed time does not,
and preserves a lower bound when wall time advances slowly. A backward
observation refuses until both clocks catch up. The time guard samples
under a lock for concurrent lookups and keeps observation state in
memory only. The existing explicit debug startup probe retains its
virtual clock. Release builds have no fixture provider.

The write set is `native/core/src/{collective_cache_clock,lib}.rs`,
`essential/src-tauri/src/offline_collective.rs`, the native handovers
and one append-only assessment. The SQLite schema, renderer fields,
existing local inventory and operational permissions are unchanged.
The signed fixture regression models suspension by moving wall time
to the signed expiry while elapsed time remains fixed. It also checks
refusal after a backward adjustment. The existing Linux application
probe verifies actual fixture startup, restart, expiry and unchanged
incumbent, alongside outbox recovery. These checks do not establish
physical suspend behavior or a durable trusted clock across restart.
