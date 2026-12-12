# Essential application — persistent development handover

## Unified recovery checkpoint · 2026-12-12

Protected main `eca19cdbeb2fc51e9a402d54d186c74839748b56` includes
[#301](https://github.com/BaryonOS/Autoference/commit/e16df26336e3a3916fc0995159e8fefb9e55cc3d)
and [#299](https://github.com/BaryonOS/Autoference/commit/eca19cdbeb2fc51e9a402d54d186c74839748b56).
One owner integrates all eleven tracks. Treat older assignments and next actions
below as history. Keep every acceptance clause in the [register](../progress.json)
and [roadmap](../ROADMAP.md). No score change.

- Integration branch `codex/unified-essential` at
  [5cd25c5](https://github.com/BaryonOS/Autoference/commit/5cd25c5046630ab0bca8dfd95817c2b8c66be07c).
  Recovered quality case-ID binding and deterministic stream timing from
  `f56bb22` while retaining a real stalled-stream case. #299 had a failed
  [earlier group](https://github.com/BaryonOS/Autoference/actions/runs/48962894534).
  Five fresh PR workflows passed after removal. Protected group
  [software](https://github.com/BaryonOS/Autoference/actions/runs/48966719708),
  [native](https://github.com/BaryonOS/Autoference/actions/runs/48966719749)
  and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48966719643)
  passed all nine jobs.
- [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48970816655)
  on protected main recorded #306 `072e13c` and #305 `cfc78e5`.
  #306 handles delayed Openbox and diagnostic failures. Eight focused tests
  and native onboarding passed. #305 preserves Rust API and limits stale,
  unsupported and ambiguous evidence. Resolved nine review threads after
  fixes or regression checks. #305 and #307 `77375d4` require merged #306.
  Latest owner check at 11:56 UTC found Graphify pending on #305 and #306.
  The
  [AutoQueue dry run](https://github.com/BaryonOS/Autoference/actions/runs/48966550679)
  classified all five together as external/untrusted or draft despite same-repo
  member evidence in the owner view. No credentials, permissions or automation
  changes. Use protected owner admission only after all published checks.
- #305 integrates bounded Linux interface reports and the compute file matrix.
  Local AI drops old or late service metadata on refresh. H05.1 `d720a2b`
  adds the Linux [selected GGUF flow](../architecture/essential-local-model-observation.md#local-ai-ordered-file-inspection-on-linux).
  Replaced a browser that started volume discovery with a native path entry.
  Fixed lingering dialog focus. Synthetic keyboard selection, explicit read,
  declared context, escape, default decline, invalid content and focus return
  passed on the real Linux WebView. No user weights or hardware qualification.
- R04.1 `adf6f71` serializes service metadata, GGUF and historical analysis.
  On Ubuntu 26.04, Rust 1.100.1, Node 22.23.5 and npm 10.9.9, locked
  `cargo test --manifest-path native/Cargo.toml --locked` (572 passed, nine
  ignored), 14 Tauri tests, TypeScript, eight Node tests, sandboxed browser
  contention, Xvfb onboarding and IPC restart, expiry and SIGKILL recovery,
  `python3 tools/run_tests.py` (382 run, five skipped),
  `python3 tools/progress.py --check`, `python3 tools/verify_repository.py`
  and `git diff --check` exited 0.
- #307's [fixed-path command](../architecture/essential-reproducible-build-evidence.md#local-double-build-development-package)
  on `b59371f` produced two identical normalized packages with SHA-256
  `b5987f3f875755f19b7ce0f8bde6b67dc36334cfe29c4c97edcb3f8007ecbd96`.
  Verified manifest, SBOM generation, isolated dpkg with host GTK/WebKit
  records, installed native GGUF flow and same-version replacement, reversion,
  removal and purge with synthetic preferences. Unsigned and path-constrained.
  At `8fee1f5`, raw disjoint-path Debian SHA-256 values were
  `6e5e1c648b94c61146ff5ddf265cc47cfc0edf1b1d111c04d451693f55345d1e`
  and `c000ce647647d8356352035e7e26fcb2b41be91edcf912145057862829aa2f0a`.
  ELF bytes differed. No host install, signing or cross-builder claim.
- H02.2 `9b6d509` shows bounded GC and PCIe data on Device. Extended the
  exact JSON test after a workspace failure (101). The locked Rust rerun
  (573 passed, nine ignored), Tauri tests (14), TypeScript, Node (nine),
  five browser probes, native keyboard flow and the Python gates above
  exited 0. Two local kernel reports reached the Linux WebView. No device
  execution or physical acceptance.
- H05.1 `a37f007` shares the runtime's context declaration check with Linux
  GGUF inspection. The browser test failed before implementation, then
  passed alongside native threshold and below-threshold keyboard cases.
  Locked workspace (574 passed, nine ignored), 14 Tauri tests, TypeScript,
  Node (nine), five browser probes and software gates above exited 0.
- H05.1 `b59371f` connects one-level model folder and known runtime file
  inspection. Fixed an ES2020 compile error, focus overlap at 320 pixels
  and expiry handling. Locked workspace (575 passed, nine ignored),
  Tauri, Node, browser, software, manifest and installed keyboard checks
  exited 0.
- H05.1 `9e4fc15` binds explicit native loopback approval to one metadata
  inspection. The fixture lacked required object types and was rejected.
  Corrected it and verified one approved GET and none on decline. Provider
  execution locality remains unknown.
- After [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48969660247),
  [#305](https://github.com/BaryonOS/Autoference/pull/305) `cfc78e5` restored
  the public PATH contract, isolated accelerator worker failure and fixed
  focus and accessibility assertions. [#306](https://github.com/BaryonOS/Autoference/pull/306)
  `072e13c` preserves the primary failure if diagnostic capture fails. Resolved
  ten review threads. Require fresh checks on both heads. [#307](https://github.com/BaryonOS/Autoference/pull/307)
  and #305 still require merged #306.
- Combined `bb8e7d7` passed the locked workspace (576 passed, nine ignored),
  Tauri (16), TypeScript, Node (nine), Python (386 run, five skipped), progress,
  repository, diff, five browser fixtures, startup recovery and native keyboard
  tests above with exit 0. Repeated the fixed-path pair, manifest, isolated
  installation, installed WebView and lifecycle checks with exit 0. Normalized
  unsigned Debian SHA-256 `ef9e4f23486a79defd85df692c08193cac94866351bb89d966794989c52773e7`.
- H02.1 `bff1d8c` exposes process features and Linux CPU groups. The new
  browser assertion failed before implementation, then passed. Same gates
  above except startup recovery, with 17 Tauri tests. Verified the CPU check
  and NUMA count in the installed app. Normalized unsigned Debian SHA-256
  `4f6f412f9a5aca253d109268d64aa8a27fddd94fc8dd9f2f41e33b4eae708f8b`.
  [Monitor](https://github.com/BaryonOS/Autoference/actions/runs/48970816655)
  found #305 and #306 pending. #306 owner gate awaited [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48970360829).
- H02.2 `c884f85` shows KFD, DRM render and accel permission checks. The
  first Linux test failed (101) because rustix rejected AT_EMPTY_PATH.
  Checking the verified procfs descriptor fixed the regression. Locked
  workspace (579 passed, nine ignored), 17 Tauri, 11 Node, TypeScript, five
  browser probes, startup recovery, Python (386 run, five skipped), progress,
  repository, diff, installed keyboard inspection and lifecycle passed (0).
  Normalized pair SHA-256 `f0506b324e38670e11b8c4146b70fb055782e4f39ccae9da378c92962a5769f9`.
  The installed app showed KFD and render permissions and no accel node.
  No accelerator execution.
- H05.1 `5cd25c5` now binds all ordered GGUF parts through explicit native
  confirmation. A changed part and upstream-shaped split metadata each
  exposed a separate failure (101). After fixes Python and Rust agreed on
  484 synthetic bytes and ordered SHA-256. Locked workspace (581 passed,
  nine ignored), Tauri (17), TypeScript, Node (11), browser (five),
  Python (387 run, five skipped), progress, repository, diff, Xvfb native
  onboarding and offline kill/recovery all passed (0). The normalized
  fixed-path Debian pair matched SHA-256
  `fb98a7450d72cdcbbcdd52619437f5c75c68a01f7c134621831d7a7573a19065`.
  Manifest, isolated install, installed keyboard inspection, refusal,
  reversed, duplicate and incomplete sets and lifecycle passed (0).
  No physical run, model trust, signing or cross-path reproducibility.
  Next connect H02.2 placement and sensor interface reports and recheck
  #306 for protected admission. After #305 and #306 integrate, apply
  `d720a2b`, `adf6f71`, `9b6d509`, `a37f007`, `b59371f`, `9e4fc15`,
  `bff1d8c`, `c884f85` and `5cd25c5` to fresh main for one protected desktop
  change. Never submit the combined branch as a competing PR.

### Integrated delivery order

| Dependency | Canonical implementation and remaining acceptance |
| --- | --- |
| F01–04, P01–02, U01–02 | Keep the locked Tauri build, real WebView and package gates green. Verify reproducibility and isolated installation, upgrades and removal. |
| H01–05, M01–06, R01–02 | Bind core hardware and runtime discovery to current resource evidence, model storage, verified GGUF acquisition, independent enforcement and restoration. Verify CPU and each [compute path](https://github.com/BaryonOS/Autoference/blob/caa7111511ed7b82c46091a66c80d53c7619e661/docs/architecture/essential-rocm-discovery.md) separately, including provider selection, translation, model formats, accelerator placement and fallback. |
| R03–06, U03–04 after admission | Connect the managed controller, owned transport, cancellation and restart to native chat, then verify physical reference and adapter behavior. |
| O01–07 with H/R/M, W01–08 in parallel | Preserve Python protocol and Rust contract parity. Connect guarded generated workloads, reference quality, comparable search, incumbent storage and rollback, then test performance, transfer and portable policy evidence. |
| C01–07, L01–04, S01–04 | Join the closed Cloudflare fixtures to the native cache, outbox, preview and withdrawal. Require privacy, rights and security review and explicit approvals before live participation or empirical trials. |
| P02–04 after target gates | Verify signed, source-bound artifacts and platform-specific lifecycle, accessibility, safety and physical acceptance. Keep native BaryonOS actuation separate. |

## Objective and binding decisions

Deliver a nontechnical-user install → onboarding → existing AI discovery → evidence-based model recommendation → reuse/install → qualified configuration retrieval → supervised optimization → local AI workflow → approved collective participation. Rust portable backend, Tauri 2 native application, TypeScript/HTML/CSS presentation only, canonical Orbitaal styling/branding. No permanent Python runtime; the independent Python scientific engine, watchdog, CLI and schema remain intact. Share SQLite, scientific identity, compatibility and qualification contracts; never activate from unverified metadata. Retain qualified incumbents, negative results, protected exploration, content-based deduplication and rollback. Preserve existing MIT rights.

Essential owns application UX, discovery, model management, native supervision/optimization, local chat, application-side collective integration and packages. Hosted infrastructure, Cloudflare D1/R2/Queues, collective training/publication and the BaryonOS operating system are separate tracks. Follow [AGENTS.md](../../AGENTS.md), [native architecture](../architecture/essential-native-foundation.md), [ADR-002](../architecture/adr-002-collective-adaptive-optimization.md), [ADR-003](../architecture/adr-003-autonomous-workload-research.md), [ADR-004](../architecture/adr-004-mandatory-reciprocal-participation.md) and [CR-001](../architecture/reciprocal-research-participation.md).

## Merged application slices

| PR | Integration commit | Implemented and bounded |
| --- | --- | --- |
| [#16](https://github.com/BaryonOS/Autoference/pull/16) | `9895b03c61100ceb7ca887fd5f551278c27644ca` | Portable Rust/Tauri foundation and local status. |
| [#25](https://github.com/BaryonOS/Autoference/pull/25) | `1c2461614f43d0f6994cb782366090623ea5d6bb` | Includes #22; read-only SQLite inventory, bilingual presentation, hardware/resource distinction, bounded cache hints, local preferences, Linux startup/IPC. #22 is closed and must not be separately merged. |
| [#31](https://github.com/BaryonOS/Autoference/pull/31) | `534fb476c28c984cf567e536b249365d60b125dd` | Native scientific identity/projection, qualification and Python-generated comparison tests; not an activation path. |
| [#32](https://github.com/BaryonOS/Autoference/pull/32) | `ed94d21a450850650c18d63f63086bf1d757008e` | Bounded fixed-loopback Ollama, LM Studio and OpenAI-compatible metadata inspection; offline Hub metadata parser. No verified recommendation or execution. |
| [#34](https://github.com/BaryonOS/Autoference/pull/34) | `3cded962fdc596395b4a3589d4a29cc17d03a935` | Locked unsigned Debian, MSI, macOS app development packages, release binary settings, Linux extracted-package window smoke and overhead probe. |
| [#37](https://github.com/BaryonOS/Autoference/pull/37) | `cb887d3b1e250df7bd22bf30beda3f61b810cd6b` | Evidence-gated Rust advisor policy; six regression tests; all eight current-head CI checks passed. Not yet connected to runtime/UI or verified model acquisition. |
| [#38](https://github.com/BaryonOS/Autoference/pull/38) | `f4e7e13787d9da6d274eddae73d8fd47bbee044c` | Bounded local provider-reported characteristics and bilingual Orbitaal inventory. Two regression tests; eight current-head CI checks passed. Not qualified compatibility evidence. |
| [#39](https://github.com/BaryonOS/Autoference/pull/39) | `2c60378628616925e07f0ec0c806e8c4b68181af` | Bounded native GGUF inspection and ordered content identity; eight checks passed on final PR head `7437eaeef5f74effc429ea8bdebf83d038a42126`, CodeRabbit skipped. Not admission or immutable snapshot proof. |
| [#40](https://github.com/BaryonOS/Autoference/pull/40) | `289ef78e89edc32fed185b43ba9a7c4bc9e70b00` | Public Hub request preview and explicit one-use authorization marker, bounded offline metadata projection; initial head had eight successful checks. No transport, TLS or recommendation. |
| [#41](https://github.com/BaryonOS/Autoference/pull/41) | `fb8a36f71ae02bbd378a725225b3925edf74e116` | Approved ordered local GGUF handles, bounded topology checks and scientific digest observation. Final head `ee70444af31f6b254de19278c54bfb57919a6b92` passed eight checks and all three merge-group workflows; no immutable snapshot or activation proof. |
| [#43](https://github.com/BaryonOS/Autoference/pull/43) | `ea39bf474c53873f085eeda2cf417d98fc9f9885` | Authorized bounded desktop public catalogue TLS; isolated fixture evidence; eight final-head checks and three merge-group workflows succeeded. No production network activation. |

Separate track: [#33](https://github.com/BaryonOS/Autoference/pull/33), merged at `64f53d586afb8fc80df0cd45c83f69f960d97b89`, provides a closed fixture-only collective lifecycle and Rust wire interoperability; [contract ledger](../architecture/collective-closed-loop.md). Do not duplicate its backend or mistake synthetic fixtures for actual participant data.

## Latest verified package and CI evidence

PR #34 head `7c0afbe3c6aca3b76d4b0629d40dca65af59142c` integrated the preceding main. All 11 listed check runs succeeded: three native, three package, two Python verification, two CodeQL analysis jobs and aggregate CodeQL. All four workflow runs succeeded. Seven required contexts from the active Protect main ruleset and CodeQL were satisfied; no unresolved review threads; regular protected squash merge succeeded. Evidence: [package workflow 48126373692](https://github.com/BaryonOS/Autoference/actions/runs/48126373692), [native 48126373620](https://github.com/BaryonOS/Autoference/actions/runs/48126373620), [research verification 48126373441](https://github.com/BaryonOS/Autoference/actions/runs/48126373441), [CodeQL 48126373552](https://github.com/BaryonOS/Autoference/actions/runs/48126373552).

Latest packaging log measurements (not the older b0436ef checkpoint):
- Linux amd64 Debian 4,536,252 bytes; release executable 11,282,296 bytes. Extracted package window visible after 1.458 s; three observed processes, RSS 539,344 KiB, PSS 362,560 KiB, CPU 3.49% of one core over 2.008 s shortly after startup. RSS may double-count shared pages. CPU sample is not a settled idle benchmark.
- Windows x64 MSI 4,702,208 bytes; executable 12,982,272 bytes. Package structure only, no installation/startup test.
- macOS app 10,120 KiB on disk, executable 10,351,200 bytes; valid Info.plist and executable. Architecture-specific launch and installation not established.
- No release signing, distribution, physical inference, optimization or physical safety established by these jobs. No production research transport. Linux real WebView IPC exercised by native CI, distinct from release package window mapping.

## Work in progress and ownership

#26–29 and #35 are separate merged dependency updates. C5 #41 initially failed locked Tauri checks because its local contracts package entry was absent; the corrected head passed, as did the protected merge group. C6 #43's read-only temporary resolver run [48147267994](https://github.com/BaryonOS/Autoference/actions/runs/48147267994) generated the two lockfiles and passed isolated TLS fixtures; its temporary workflow was removed before integration. C6 reconciled head `d033185331656cbd8825b26e75cfb3d1a6287133` passed eight checks and all merge-group workflows ([native 48150666091](https://github.com/BaryonOS/Autoference/actions/runs/48150666091), [research 48150666034](https://github.com/BaryonOS/Autoference/actions/runs/48150666034), [CodeQL 48150666109](https://github.com/BaryonOS/Autoference/actions/runs/48150666109)). This does not establish a live provider request or package support.

- [#44 C7](https://github.com/BaryonOS/Autoference/pull/44), `essential/c7-pinned-model-staging`: pinned manifest, storage/authorization checks, one-use artifact staging and readback verification. Original head `8d031fad6d22778dc0760b388d6bac94d57c89b9` passed eight checks. Later refinements bind a versioned domain-separated complete-plan digest (independent Python vector), select exact public revision GGUF metadata requiring matching LFS and file sizes and SHA-256, and emit synchronized incrementally read-back verified prefix checkpoints. This reconciliation preserves C5/C6 locks and adds only the existing pinned sha2 edge, extends the C6 TLS transport to separately approved public revision metadata (1 MiB cap; selected names stay local), extends the isolated TLS fixture, and makes changed dependency manifests/locks trigger existing package verification. Actual new-head checks and package results are required. No live provider request, path acquisition, artifact download, journal binding or installation.
- [#45 C8](https://github.com/BaryonOS/Autoference/pull/45), `essential/c8-model-staging-journal`: app-owned SQLite checkpoint journal with generation-checked resume and non-destructive discard. Reconciled head `9b494db097525109576bfdf5082e7145289626db` CI was in progress at last observation; reconcile after C6/C7. No research database modifications or file deletion.
- #42 is separately owned CI automation; do not duplicate or modify that track.

## Remaining implementation, in dependency order

1. **Model Advisor:** native evidence model and conservative ranking/abstention, use declared requirements plus hardware and transient resources; normalize actual model task/language/modality, representation, storage, runtime and qualified performance/uncertainty. Prefer a compatible installed model. Extend public Hugging Face and Ollama catalogue access with explicit, minimal, bounded, documented requests and verified transport; do not send local inventory, hardware, preferences, prompts or user identifiers. No recommendation based on unverified names or sizes alone.
2. **Model management:** explicit download authorization, pinned revisions and verified digests, storage checks, bounded progress/cancel/resume, deduplication, safe installation and non-destructive removal. No repository code execution or silent system installation.
3. **Runtime and independent safety:** reviewed native adapters and independent owned-process enforcement; reserve, thermal/pressure telemetry, identity, deadlines, cancellation, fail-closed missing evidence. Linux cgroup-equivalent evidence and separate Windows/macOS/mobile guarantees. No physical tests without authorization.
4. **Optimization:** source-lineage evidence re-verification, current compatibility, reference, exploratory deduplication, bounded adaptive search, mandatory quality/safety, incumbent preservation and transactional promotion, reversible activation and recovery.
5. **Local AI:** selection, streaming/cancellation, privacy, resource and execution-location status, controlled shutdown and actionable errors; no terminal required.
6. **Collective application client:** versioned compatible lookup, verified snapshots, complementary suggestions, contribution preparation/validation, participation/withdrawal, bounded pending data and offline recovery. Closed synthetic staging only until reviewed approval; no production transmission or enforcement.
7. **Platform completion:** explicit architecture evidence for Linux and Windows x86-64/ARM64, macOS Intel/Apple Silicon, Android/iOS/iPadOS, ChromeOS supported environments and future native BaryonOS. Verify native lifecycle, permissions, thermal/memory/storage and installation separately. No store publication or developer memberships without authorization.

**Exact next action:** verify the reconciled #44 head including new TLS fixtures and unsigned packaging, and #45 current-head checks; integrate through protected review and merge queue without dropping either change. Bind the staging prefix callback to the local journal, implement trusted private file ownership/acquisition, pinned artifact transfer and installation recovery; then connect actual compatibility evidence and the advisor UI. Preserve all remaining implementation and release gates.

**R04.1 checkpoint, 2026-12-10:** [#188](https://github.com/BaryonOS/Autoference/pull/188) merged through the protected queue as `6292448419cc77ee84d9daf0ac5525b28592934c`. Essential now registers one process-lifetime native task controller. The bounded status projection is available to native Rust callers. The reviewed renderer permissions remain at the existing baseline. See the [R04.1 handover](track-r-r04.1-managed-status-handover.md) for exact-head and merge-group evidence and the remaining renderer review and guard-backed lifecycle work.

## Verification and release gates

Run the locked native workspace tests, locked Tauri build/check, TypeScript compilation, engine-generated cross-language fixtures and real Linux startup probe using [native CI](../../.github/workflows/essential-verify.yml); verify required contexts on the actual PR head. Use the existing packaging workflow for package-affecting changes; distinguish generated package, startup, inference, optimization and safety. Keep routine CI software-only. No branch protection bypass, force push or concurrent duplicate PR. Continue independent work while checks are pending, record actual results, and update this ledger.

No ordinary code implementation requires new maintainer authorization. Genuine gates: physical testing on authorized hardware; production licensing/rights, legal/privacy/ethical/security and scientific review; separately approved research transmission/restrictions; signing and paid store accounts if required. Current desktop aggregate hardware/provider data and short package probes do not establish native safety. Local compile tools were unavailable in the takeover chat (no Rust toolchain, GitHub DNS unavailable in its isolated shell); GitHub connector read/write and Actions evidence were available. Treat this as session-specific, not a repository defect.

Do not collect actual app usage, personal content, prompts, device identifiers or identifying fingerprints. Do not claim unattended work after the execution session ends.

## C8 staging journal checkpoint (2026-12-08)

- Observed main `fb8a36f71ae02bbd378a725225b3925edf74e116`: C5 #41 is merged after all eight current-head checks and all three merge-group workflows succeeded. #28 is merged separately.
- [#43 C6](https://github.com/BaryonOS/Autoference/pull/43) at `d033185331656cbd8825b26e75cfb3d1a6287133`: reconciled TLS lock graph; eight checks passed, merge-group native workflow [48150666091](https://github.com/BaryonOS/Autoference/actions/runs/48150666091) in progress at observation.
- [#44 C7](https://github.com/BaryonOS/Autoference/pull/44) at `5ed68dfbfca27f48dcd7598083d1e4364090a5fb`: original head passed eight checks; newer complete-plan identity, exact pinned Hub metadata and synchronized readback-prefix checkpoint additions are not yet verified. Resolve shared lock/manifest/handover changes against merged C6; current branch conflict prevents PR workflows from starting. No live transfer or installation.
- [#45 C8](https://github.com/BaryonOS/Autoference/pull/45), `essential/c8-model-staging-journal`: separate local AUMJ SQLite v1 schema, approved begin/resume, CAS generations, strictly increasing exact durable-prefix checkpoint, verified-bytes completion and non-destructive discard. Six synthetic tests; this branch is reconciled with merged C5, no current-head CI evidence yet. The future trusted caller must provide an app-owned private path, exclusive file ownership, complete-plan digest and independently verified readback. The journal stores no file paths, user/device IDs or research data; it cannot authorize runtime, delete files or assert immutable provenance.
- Exact next action: verify #45 independently, integrate #43/#45 through protected checks and queue in a conflict-free order, reconcile and test #44, then bind the staging callback to the journal and establish trusted private file acquisition and pinned download transport. Do not duplicate #42 CI automation or external research service work.


**L02.2 offline outbox checkpoint, 2026-12-10.** Essential's native
startup now owns a one-slot SQLite outbox for an explicit closed
debug fixture. The existing local knowledge command exposes status.
See the [Track L participation handover](track-l-participation-handover.md)
for the scope, restart and withdrawal checks, and operational gates.

**L01.2 offline cache clock.** The fixture cache refreshes local wall
time on each verification, bounds it with elapsed time, and falls
back when a clock moves backward. See the [Track L cache handover](track-l-fixture-client-handover.md)
for the signed regression and remaining production trust limits.

## ROCm / HIP discovery continuation (2026-12-11)

- Reconciled source base `b7961c62977b331c0b89522b49a3a0d1fe23ed7a` and
  [hosted Monitor #466](https://github.com/BaryonOS/Autoference/actions/runs/48861823772).
  Open #299, #301 and #304 retain their ownership; none supplies ROCm discovery.
  Work is isolated on `codex/essential-rocm-discovery-20261211`.
- Added bounded native Linux/Windows HIP runtime, ROCm tool and llama.cpp HIP
  backend file observations, an additive projection through the existing runtime
  inventory command, and English/Dutch presentation in Local AI. No paths or
  device IDs leave discovery; no binary is loaded or executed. The existing nine
  renderer commands and CPU-only admission policy are unchanged.
- Local software verification: 22 discovery tests, two tests of the actual JSON
  projection, TypeScript compilation and four frontend contract/status tests
  passed. A separate read-only review found one misleading completeness label
  for unknown observations; the corrected label has a regression test. These
  checks do not establish physical support, GPU execution or protected merge.
- See the [ROCm inventory contract](../architecture/essential-rocm-discovery.md)
  for count bounds, unknown/absent distinctions and the remaining R/H/F runtime
  requirements. Do not describe this as an operational ROCm inference backend.
- Exact next action: verify this head using native/software/CodeQL and applicable
  package jobs, address actual review findings, and use the protected queue when
  eligible. Include this change in the isolated consolidated development build;
  record its exact source and actual package results. Production ROCm launch,
  selected-device verification, GPU safety and physical validation remain open.

### ROCm review follow-up (2026-12-11)

Initial source `0f61f78bff8ed31b5e8f51efe5250033205e77a8` passed all four
applicable PR workflows: [software](https://github.com/BaryonOS/Autoference/actions/runs/48863540890),
[native](https://github.com/BaryonOS/Autoference/actions/runs/48863540973),
[packages](https://github.com/BaryonOS/Autoference/actions/runs/48863540962) and
[CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48863540974).
Review identified an empty configured ROCm root being treated as a relative
location and outdated PATH-only section wording. The follow-up treats empty
roots as unset, retains unknown for nonempty relative roots and corrects both
languages plus the fallback HTML. The suggested removal or increase of the
library-enumeration limit is not adopted: uncommon filenames beyond it remain
unknown, with existing truncation regression coverage. No false absence or
compatibility claim is introduced. Fresh exact-head checks and protected
integration remain required for this follow-up; prior checks are not relabeled.
The focused local discovery run passed 23 tests, including the new Linux/Windows
empty-root regression; TypeScript compilation and the progress check passed.

### H02.2 PATH and WebView follow-up · 2026-12-12

On #305 from `0729a5c`, relative and empty PATH entries now consume the same
bounded slots as in desktop discovery without affecting results for absolute
locations. Explicit relative HIP roots still prevent negative observations.
Ubuntu 26.04 x86-64 locked Rust workspace (560 passed, nine ignored),
Tauri debug build, TypeScript build and four Node ROCm presentation tests
exited 0. The isolated Xvfb onboarding probe verified the synthetic HIP file
status in English and Dutch through the native WebView and the disabled GPU
execution notice. No runtime was loaded. Recheck protected CI and integrate
with the other recovered changes before building the next package.

### H02.2 compute files · 2026-12-12

From #305 `518fb3e`, Local AI displays the [desktop file matrix](../architecture/essential-rocm-discovery.md#additional-local-compute-files)
and separates GGML modules, NPU components and translation layers. Local Linux
locked Rust workspace (561 passed, nine ignored), TypeScript, seven Node tests,
locked Tauri build and isolated native onboarding exited 0. Keyboard checks
matched synthetic HIP, Vulkan GGML, libtpu, ONNX Runtime and QNN HTP observations
to their labels, switched to Dutch and reopened SQLite choices. Windows and
macOS file layouts were simulated. No hardware support was qualified. Rebuild
the integrated package with the #306 X11 fix, then bind reviewed executables
and actual devices to independent supervision before testing inference.

### H02.2 Linux device observations · 2026-12-12

From #305 `750f025`, Device now displays the existing bounded Linux interface
snapshot without correlating independent inventories by position. Local locked
workspace tests (563 passed, nine ignored), 14 Tauri tests, TypeScript, eight
Node tests, native build and Xvfb onboarding exited 0. An extra local AT-SPI
check observed the kernel driver and pool labels in a real row. No identifiers,
runtime selection or accelerator use. Next verify packaging and independent
resource and runtime bindings. Keep the CPU reference isolated.

### H05.1 service inventory refresh · 2026-12-12

From #305 `caa7111`, reproduced three stale service cards after device
refresh. The renderer now invalidates outstanding replies and checks the
[metadata contract](../architecture/essential-model-shortlist.md#refresh-and-service-metadata-integrity).
Five sandboxed Chrome fixture suites, eight Node tests, TypeScript, locked
Tauri build and isolated Linux WebView onboarding and restart exited 0.
No live provider, model inference or physical validation. Rebuild the
combined Debian package and verify the installed executable. Keep #306
as a prerequisite for protected integration.

## 2026-12-11 — Consolidated executable development snapshot

The requested application snapshot starts from observed main
`b7961c62977b331c0b89522b49a3a0d1fe23ed7a` and includes the exact open
development heads #299 (`4af44a1e318e612011fbaaeab1a9f0ff0eb7dc13`) and #301
(`6a5bfd4feab1732bfd249539047655b1c3793c45`) through ordinary merges on
`codex/essential-consolidated-app-20261211`. This is a separate build source;
it does not claim that either original PR has completed protected integration.
Older diagnostic branches and historical squash-integrated work are not merged
again. The snapshot also corrects the case-label fixture coupling and the
guarded-runtime fixture's startup/deadline timing race, without expanding
production runtime or renderer authority.

The existing package verification workflow now retains explicitly requested
manual development downloads after its platform checks succeed. The
[development build guide](essential-development-build.md) describes the exact
package selection, source/target receipts, checksums and remaining limitations.
The app's reviewed nine-command boundary is unchanged. Current usable functions
include bilingual onboarding, preferences, hardware/runtime/cache inventory,
explicit local-provider metadata discovery and model hypotheses, local research
inventory, and historical learning. Inference, automatic optimization, model
installation, profile activation and production research transport remain
unfinished application workflows.

Initial local verification compiled the locked TypeScript presentation and
passed the four renderer-boundary tests. Local full software checks exposed
environment limitations in isolated dpkg ownership changes; native workspace
execution exposed unavailable Unix-domain socket binding in two existing model
discovery fixtures. These are recorded negative local observations, not waived
checks. The final consolidated source must complete the existing hosted software,
native and package workflows before an executable download is described as
verified. No physical model execution or production service activation is part
of this snapshot.

## 2026-12-11 — Verified snapshot downloads and packaging review follow-up

The immutable consolidated build source
`96f2448519dd9d936b46aa3e11b44639e90756b1` completed the hosted
[package workflow 48778034514](https://github.com/BaryonOS/Autoference/actions/runs/48778034514)
on Linux, Windows and macOS, the
[native workflow 48778204649](https://github.com/BaryonOS/Autoference/actions/runs/48778204649)
on all three platforms, and the
[software workflow 48778454043](https://github.com/BaryonOS/Autoference/actions/runs/48778454043)
with fallback and Optuna. These results belong to that snapshot, not to the
subsequent packaging-only PR #304 head. The original #299/#301 integration status
and required protected PR/merge-group checks remain separate.

The concrete downloaded platform archives were checked against their workflow
artifact digests and their contained checksum lists. ELF, PE and Mach-O headers
confirmed the reported Linux x86-64, Windows x86-64 and macOS ARM64 architectures.
The delivered archive digests are:

| Archive | SHA-256 |
| --- | --- |
| `Autoference-Essential-0.1.0-Linux-x64-20261211.zip` | `97f221aa4343e02e525b203ac3d8054ec2f933845fd4f6246620e9373f7f81d2` |
| `Autoference-Essential-0.1.0-Windows-x64-20261211.zip` | `c1786931425165ca98f1926950e2fec8cb2f11392de05eb1a56ba50655ba54d4` |
| `Autoference-Essential-0.1.0-macOS-arm64-20261211.zip` | `bdcd529cbaadfa332ad26a13049ef45aaf12d062dc053bb91e4503c5ad397585` |

The Linux release executable extracted from the Debian package displayed its
window under the Ubuntu 24.04 runner's virtual display. Separate native Linux
checks passed actual webview IPC, onboarding and preference recovery. The
isolated package lifecycle preserved synthetic user assets. Windows/macOS
evidence establishes builds and package structure; installer execution and
application startup on those platforms remain unverified. The Linux repeat
build produced unequal package and executable bytes; bit-identical
reproducibility remains unestablished. The Linux evidence archive preserves that
negative result and the manifest, build-input SBOM and test-signature evidence.
No production signing, physical inference or complete optimization workflow is
claimed.

The packaging review follow-up requires a clean Git index and working tree,
including nonignored untracked inputs, before collection and before emitting a
receipt. The current TypeScript-generated JavaScript filenames are explicitly
ignored as build outputs. Regression tests cover unstaged, staged, offsetting
index/worktree edits, untracked source and a source change during copying.
Source cleanliness cannot prove that a stale binary came from HEAD; the fresh
hosted checkout and build steps provide that context. This follow-up does not
relabel or replace the already-built snapshot and downloads. Its own current-head
verification, review resolution and protected integration remain required.


### Packaging review follow-up (2026-12-11, second pass)

On PR #304, a missing required package directory or executable now raises a
consistent validation error; other I/O failures remain distinct. All 16 local
synthetic collector tests passed, including Windows executable and macOS app
executable refusal with incomplete-output cleanup. A collector source check
intentionally excludes ignored build outputs: rejecting all such outputs would
reject every valid build. The existing receipt/README limitation remains
explicit: source cleanliness does not authenticate preexisting binaries. The
fresh hosted checkout, build and verification steps provide that context. This
is the reasoned disposition of the ignored-output review finding, not a new
provenance guarantee. Exact-new-head CI and protected integration remain pending.

## Generated Tauri output collection recovery (2026-12-11)

- PR #304 merged at `4f6e5024a7d9dd581e04bcdbd91f4cc646dc196a`.
  The separately dispatched consolidated source
  `32fbbad0e2a67ef7d580dbfbfe8d445663a945e8` failed collection on all three
  platforms in [manual package run 48864468669](https://github.com/BaryonOS/Autoference/actions/runs/48864468669),
  after platform build/verification steps succeeded. Its generic collector
  error did not expose a cause; preserve that negative observation.
- Source review of pinned [tauri-build 2.8.0](https://docs.rs/crate/tauri-build/latest/source/src/acl.rs)
  and [tauri-utils 2.11.0](https://docs.rs/crate/tauri-utils/latest/source/src/acl/build.rs)
  established a concrete mismatch: the reviewed nine AppManifest commands
  generate nine `permissions/autogenerated/<command>.toml` files in the source
  tree. They were neither tracked nor ignored, so the clean-source check refused
  normal generated output. These nine exact filenames are now ignored; no whole
  permission directory or unknown command is exempted.
- The collector retains both clean-source checks and emits the closed diagnostic
  `source_checkout_dirty` for this failure, without exposing local paths or
  filenames. Other errors retain the previous generic diagnostic. This does not
  authenticate preexisting binaries or weaken the documented fresh-build
  provenance requirement.
- All 18 local synthetic collector tests passed. New regressions use the actual
  ignore rules, allow the nine generated files, refuse unknown/manual permission
  files and check the actual CLI's path-free failure. Progress and whitespace
  checks passed. A fresh exact-source manual three-platform package run is still
  required to verify the real collector and downloads; routine PR packaging
  alone does not execute this manual-only step. No physical GPU execution.
