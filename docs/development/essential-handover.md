# Essential application — persistent development handover

Checkpoint: 2026-12-08. Last verified main: `3cded962fdc596395b4a3589d4a29cc17d03a935` (PR #34 squash merge). Reconcile against current main, branch refs, open PRs, CI and this ledger before starting any slice. This document records observed evidence, not a completion claim.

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

Separate track: [#33](https://github.com/BaryonOS/Autoference/pull/33), merged at `64f53d586afb8fc80df0cd45c83f69f960d97b89`, provides a closed fixture-only collective lifecycle and Rust wire interoperability; [contract ledger](../architecture/collective-closed-loop.md). Do not duplicate its backend or mistake synthetic fixtures for actual participant data.

## Latest verified package and CI evidence

PR #34 head `7c0afbe3c6aca3b76d4b0629d40dca65af59142c` integrated the preceding main. All 11 listed check runs succeeded: three native, three package, two Python verification, two CodeQL analysis jobs and aggregate CodeQL. All four workflow runs succeeded. Seven required contexts from the active Protect main ruleset and CodeQL were satisfied; no unresolved review threads; regular protected squash merge succeeded. Evidence: [package workflow 48126373692](https://github.com/BaryonOS/Autoference/actions/runs/48126373692), [native 48126373620](https://github.com/BaryonOS/Autoference/actions/runs/48126373620), [research verification 48126373441](https://github.com/BaryonOS/Autoference/actions/runs/48126373441), [CodeQL 48126373552](https://github.com/BaryonOS/Autoference/actions/runs/48126373552).

Latest packaging log measurements (not the older b0436ef checkpoint):
- Linux amd64 Debian 4,536,252 bytes; release executable 11,282,296 bytes. Extracted package window visible after 1.458 s; three observed processes, RSS 539,344 KiB, PSS 362,560 KiB, CPU 3.49% of one core over 2.008 s shortly after startup. RSS may double-count shared pages. CPU sample is not a settled idle benchmark.
- Windows x64 MSI 4,702,208 bytes; executable 12,982,272 bytes. Package structure only, no installation/startup test.
- macOS app 10,120 KiB on disk, executable 10,351,200 bytes; valid Info.plist and executable. Architecture-specific launch and installation not established.
- No release signing, distribution, physical inference, optimization or physical safety established by these jobs. No production research transport. Linux real WebView IPC exercised by native CI, distinct from release package window mapping.

## Work in progress and ownership

At the checkpoint there were no open application implementation PRs after #34. Open #26–29 are independent Dependabot updates, not application slices. Handover branch: `essential/persistent-development-handover`, based on the verified main above; its own current PR and head are determined from GitHub rather than embedding a self-referential commit hash. Do not start duplicate work on an active Essential branch. Reconcile this section after each slice and before context exhaustion.

## Remaining implementation, in dependency order

1. **Model Advisor:** native evidence model and conservative ranking/abstention, use declared requirements plus hardware and transient resources; normalize actual model task/language/modality, representation, storage, runtime and qualified performance/uncertainty. Prefer a compatible installed model. Extend public Hugging Face and Ollama catalogue access with explicit, minimal, bounded, documented requests and verified transport; do not send local inventory, hardware, preferences, prompts or user identifiers. No recommendation based on unverified names or sizes alone.
2. **Model management:** explicit download authorization, pinned revisions and verified digests, storage checks, bounded progress/cancel/resume, deduplication, safe installation and non-destructive removal. No repository code execution or silent system installation.
3. **Runtime and independent safety:** reviewed native adapters and independent owned-process enforcement; reserve, thermal/pressure telemetry, identity, deadlines, cancellation, fail-closed missing evidence. Linux cgroup-equivalent evidence and separate Windows/macOS/mobile guarantees. No physical tests without authorization.
4. **Optimization:** source-lineage evidence re-verification, current compatibility, reference, exploratory deduplication, bounded adaptive search, mandatory quality/safety, incumbent preservation and transactional promotion, reversible activation and recovery.
5. **Local AI:** selection, streaming/cancellation, privacy, resource and execution-location status, controlled shutdown and actionable errors; no terminal required.
6. **Collective application client:** versioned compatible lookup, verified snapshots, complementary suggestions, contribution preparation/validation, participation/withdrawal, bounded pending data and offline recovery. Closed synthetic staging only until reviewed approval; no production transmission or enforcement.
7. **Platform completion:** explicit architecture evidence for Linux and Windows x86-64/ARM64, macOS Intel/Apple Silicon, Android/iOS/iPadOS, ChromeOS supported environments and future native BaryonOS. Verify native lifecycle, permissions, thermal/memory/storage and installation separately. No store publication or developer memberships without authorization.

**Exact next action:** inspect `native/models/src/lib.rs`, `native/core/src/requirements.rs`, `native/core/src/hardware.rs`, `native/storage/src/lib.rs`, and the Tauri IPC/presentation. Add a dependency-minimal, pure Rust advisor eligibility/ranking contract with explicit evidence provenance and uncertainty, tests for absent/contradictory evidence, and no authority to admit, execute or install. Then connect verified metadata acquisition, native recommendations and the UI in tested reviewable slices. The existing `ModelHint` records are not sufficient to assert model suitability; preserve that limitation rather than assigning unsupported scores.

## Verification and release gates

Run the locked native workspace tests, locked Tauri build/check, TypeScript compilation, engine-generated cross-language fixtures and real Linux startup probe using [native CI](../../.github/workflows/essential-verify.yml); verify required contexts on the actual PR head. Use the existing packaging workflow for package-affecting changes; distinguish generated package, startup, inference, optimization and safety. Keep routine CI software-only. No branch protection bypass, force push or concurrent duplicate PR. Continue independent work while checks are pending, record actual results, and update this ledger.

No ordinary code implementation requires new maintainer authorization. Genuine gates: physical testing on authorized hardware; production licensing/rights, legal/privacy/ethical/security and scientific review; separately approved research transmission/restrictions; signing and paid store accounts if required. Current desktop aggregate hardware/provider data and short package probes do not establish native safety. Local compile tools were unavailable in the takeover chat (no Rust toolchain, GitHub DNS unavailable in its isolated shell); GitHub connector read/write and Actions evidence were available. Treat this as session-specific, not a repository defect.

Do not collect actual app usage, personal content, prompts, device identifiers or identifying fingerprints. Do not claim unattended work after the execution session ends.
