# Essential application — persistent development handover

Checkpoint: 2026-12-08. Last observed main: `ea39bf474c53873f085eeda2cf417d98fc9f9885` (includes #41 and #43). Reconcile against current main, branch refs, open PRs, CI and this ledger before starting any slice. This document records observed evidence, not a completion claim.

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

## ROCm development downloads and protected-integration checkpoint (2026-12-11)

- Immutable download source: `0b9dd8301d6c8eed86bce04dbefa8eb33dbf7340`,
  tree `83da71b11208729974bdb167137e56f2a8b7a823`. Manual package run
  [48868506920](https://github.com/BaryonOS/Autoference/actions/runs/48868506920)
  succeeded on Linux, Windows and macOS in 8m55s, including real collection and
  upload. This supersedes the pending collection observation above without
  erasing the earlier failed runs. The current commit adds evidence only;
  downloaded binaries remain bound to the immutable source above.
- Native [48866379663](https://github.com/BaryonOS/Autoference/actions/runs/48866379663)
  and software [48866466775](https://github.com/BaryonOS/Autoference/actions/runs/48866466775)
  passed on consolidated `c7c89a30d609f45dbdb109b6cd67682350189469`.
  A separate source comparison established identical application/native/frontend
  code and workflows between c7 and 0b9; only the Tauri ignore rules changed
  inside those directories. These remain c7 runs, not newly attributed 0b9 tests.
- Downloaded ZIP sizes and SHA-256 digests match GitHub artifact metadata. All
  internal SHA256SUMS entries, receipt artifact hashes/sizes and source files
  match. Actual executable headers identify Linux ELF64 x86-64, Windows PE32+
  x86-64 and macOS Mach-O64 ARM64. The macOS target is aarch64-apple-darwin.
  No downloaded application was installed or executed during artifact inspection.
- Linux package verification includes a visible-window launch of the extracted
  application and isolated unprivileged removal checks, not a complete system
  install/upgrade/uninstall test. Windows/macOS evidence covers build and package
  structure, not installation/startup. All 12 Linux evidence checksums and the
  three immutable-source lockfile hashes match. The repeat package, control tar,
  data tar and executable all differ; reproducibility is not established.
  The first component hashes were recomputed from the downloaded Debian package;
  second-build bytes were not included and were not independently rehashed.
- Outer development ZIPs: Linux artifact `16567691657`, 4804142 bytes,
  `09bc1494cbfb75f82d0dee7955323d22f9a2516cb8789137af053888e917f2d4`;
  Windows artifact `16567016309`, 9672633 bytes,
  `5157a2209008a914a2c579c95322fe3c85869467f9b41d3bc77d1e3d47edc63f`;
  macOS artifact `16566448797`, 4257203 bytes,
  `a2c4a2934264445b07163a26ba0048938ec80f719f41bc39d6485dced80c47ef`.
  Linux evidence artifact `16567566970`, 53067 bytes,
  `d2183ed4f57b06a11d9b3d42d5e951cdf3fb3ab8dd33c11b336676351d66dbc5`.
- PR305 head `0729a5c29a41caa594b19427dd617df4882171d0` resolves the main
  conflict and passed exact-head software `48868942717`, native `48868942706`,
  packaging `48868942661` and CodeQL `48868942874`. The only pending UI check
  was Graphify, queued until pushes stop for 30 minutes. Hosted Monitor
  [48870603376](https://github.com/BaryonOS/Autoference/actions/runs/48870603376)
  reported UNSTABLE/PENDING for that head. Admission/merge is not established.
- PR306 head `b9e2594e274ae5f62042462ce1b37b798806f539` passed exact-head
  software `48867815968`, native `48867815895`, packaging `48867816051` and
  CodeQL `48867816000`. Protected queue admission was observed. Group
  `bbf05d12247df43797090a30292b7e1aa8c16e83` failed Linux native run
  [48869616230](https://github.com/BaryonOS/Autoference/actions/runs/48869616230),
  job `150282236377`: the first onboarding launch found no matching visible
  window within the existing 35-second xdotool deadline. Earlier IPC passed and
  owned IPC markers were present. Windows/macOS native jobs passed. The probe
  does not preserve enough diagnostics to distinguish later process exit from
  unmapped-window or display conditions. No root cause or harmless transient is
  established. No timeout relaxation, manufactured head or unchanged-head
  re-admission follows from this evidence. PR merge remains unverified.
- ROCm support in these files is bounded native file discovery and honest status,
  not GPU inference. The shared production launcher, runtime/model lifetime,
  trusted containment, live safety acquisition, selected-device association and
  real transport remain incomplete. The CPU reference guard still refuses
  accelerators. No physical qualification, release signing, progress points or
  completed H02.2/P02.1 acceptance is claimed. Existing #299/#301 owners remain.
