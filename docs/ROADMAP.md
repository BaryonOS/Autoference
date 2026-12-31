# Autoference — execution roadmap

Generated from [progress.json](progress.json). Do not edit this view directly. See [PROGRESS.md](PROGRESS.md) and [specialist workflow](roadmap/WORKFLOW.md). The existing [research roadmap](../ROADMAP.md), [AGENTS.md](../AGENTS.md), ADRs and Essential handover remain binding.

Fixed 100 weighted acceptance points for Autoference as the general-purpose autonomous distributed hardware/software optimization research platform, its immediately useful native Essential AI application, collective empirical knowledge lifecycle, multi-domain workload and adaptive-policy research, and a verified portable BaryonOS consumer interface/reference harness. Actual native BaryonOS integration, OS policy enforcement and per-device OS validation belong to the separate BaryonOS project and are explicitly not claimed by 100/100 here. No elapsed-effort percentage, universal hardware guarantee or security score. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.

## Chronological dependency waves

Wave numbers are the longest prerequisite chain, not dates, effort or an obligation to finish the entire previous wave. A task may start when its own prerequisites are merged and verified; independent work may proceed in parallel. Review, physical and activation tasks require the applicable independent evidence/authorization.

| Wave | Task IDs |
|---:|---|
| 0 | F01.1, F02.1, F03.1, H01.1, M01.1, M02.1, M03.1, O01.1, C01.1, U01.1, P01.1 |
| 1 | F04.1, F04.2, H02.1, H02.2, H05.1, M04.1, M06.1, R01.1, R02.1, O02.1, O03.2, O07.1, C02.1, L01.1, U02.1, S01.1, S02.1, P02.1, W01.1 |
| 2 | F04.3, H03.1, M04.2, R01.2, R06.1, O02.2, C02.2, C03.1, C04.1, L03.1, S01.2, S01.3, P04.1, P04.3, P04.6, W04.1, W05.1, W05.2, W05.3, W07.1 |
| 3 | H03.2, H04.1, M04.3, R02.2, R03.1, O07.2, O07.3, C02.3, C03.2, C04.2, L01.2, S03.1, W03.1, W06.1 |
| 4 | M05.1, M06.2, R02.3, R02.4, R04.1, O03.1, O05.1, C04.3, C05.1, C07.1, U02.2, P03.1, P03.4, P03.7, W03.3, W04.2 |
| 5 | H04.2, R03.2, R04.2, O04.1, C05.2, C07.2, L01.3, L02.1, U03.1, S04.1, W02.1, W03.2, W04.3 |
| 6 | R05.1, O04.2, O05.2, C04.4, C07.3, L02.2, L02.3, U03.2, W01.2, W06.2, W07.2, W08.1 |
| 7 | M06.3, R05.2, O03.3, O04.3, C05.3, L04.3, U04.1, P03.2, P03.3, P03.5, P03.6, P03.8, P04.2, P04.4, P04.5, P04.7, W05.4, W06.3 |
| 8 | R06.2, O05.3, L04.1, U02.3, U04.3, S02.3, W02.2 |
| 9 | O06.1, U04.2, S02.2, P02.2, W06.4 |
| 10 | O06.2, S03.2, W07.3 |
| 11 | C06.1, L03.2, S03.3, W08.2 |
| 12 | C06.2, C06.4 |
| 13 | C06.3, C06.5, L04.2 |
| 14 | S04.2 |
| 15 | P02.3 |

## Specialist work packages

Each task is a bounded delivery assignment. A gate earns its full points only after every task and its required evidence are accepted through the separate evidence-based reconciliation procedure. One owner per task; do not duplicate open PRs.

## F — Foundation, contracts and integration (6 points)

Ownership: Portable contract boundaries, shared schemas, integration policy and CI; coordinate shared files with their current owner; do not implement another track's runtime.

### F01 — Portable native application foundation (2 points; accepted)

#### F01.1 — Rust/Tauri scaffold and native IPC

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Preserve Rust portable core and Tauri presentation adapter; keep Python research engine independent.
- Accept when: Locked native builds on Linux, Windows and macOS; actual Linux WebView IPC; no execution or transmission by default.
- Evidence: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### F02 — Versioned scientific contract parity foundation (2 points; accepted)

#### F02.1 — Identity, projection and qualification fixtures

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Preserve existing v6 scientific identities and cross-language contract fixtures.
- Accept when: Rust matches Python-generated identity and qualification fixtures for the implemented scope; unsupported evidence abstains.
- Evidence: https://github.com/BaryonOS/Autoference/pull/31 https://github.com/BaryonOS/Autoference/actions/runs/48154113585 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/native/contracts/src/qualification.rs

### F03 — Protected baseline verification (1 points; accepted)

#### F03.1 — Required CI and merge-group checks

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Preserve locked native, Python and CodeQL baseline verification and merge-group support.
- Accept when: Actual protected integration has successful native, software and CodeQL merge-group checks; this does not establish automatic enqueue or comprehensive security coverage.
- Evidence: https://github.com/BaryonOS/Autoference/pull/30 https://github.com/BaryonOS/Autoference/actions/runs/48153249370 https://github.com/BaryonOS/Autoference/actions/runs/48153249520 https://github.com/BaryonOS/Autoference/actions/runs/48153249603

### F04 — Parallel delivery and reproducible integration (1 points; accepted)

#### F04.1 — Acceptance register and specialist coordination

- State: done; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Integrate the fixed rubric, task DAG, generated views and per-task assessments; define central acceptance ownership and preserve handover files.
- Accept when: Progress checker verifies IDs, weights, dependencies, evidence references, generated views and assessment format; no accepted points for partial work.
- Evidence: https://github.com/BaryonOS/Autoference/pull/47 https://github.com/BaryonOS/Autoference/actions/runs/48157458222 https://github.com/BaryonOS/Autoference/actions/runs/48158251951 https://github.com/BaryonOS/Autoference/actions/runs/48159075912

#### F04.2 — Remove CI policy drift

- State: done; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Reconcile packaging and collective path filters with automatic merge admission, including renamed files; maintain one authoritative policy or consistency tests.
- Accept when: Tests catch workflow/controller filter and required-job divergence; actual current-head and merge-group checks still enforce protection.
- Evidence: https://github.com/BaryonOS/Autoference/pull/51 https://github.com/BaryonOS/Autoference/commit/f687843888b2d4648276c1a510179a6aba9a59d8 https://github.com/BaryonOS/Autoference/actions/runs/48163611640 https://github.com/BaryonOS/Autoference/actions/runs/48163611543 https://github.com/BaryonOS/Autoference/actions/runs/48163611533 https://github.com/BaryonOS/Autoference/actions/runs/48163611546 https://github.com/BaryonOS/Autoference/actions/runs/48163611452 https://github.com/BaryonOS/Autoference/actions/runs/48165202915 https://github.com/BaryonOS/Autoference/actions/runs/48165202928 https://github.com/BaryonOS/Autoference/actions/runs/48165202920

#### F04.3 — Repository integration and recovery workflow

- State: done; mode: review; wave: 2; prerequisites: F04.1, F04.2.
- Deliver: Document and test exact-head checks, queue holds, retries, conflict handling and trusted-main queue-token scope; review dual Rust lockfile and contract generation options without sacrificing portability.
- Accept when: Authorized dry run and one real protected enqueue with downstream checks; demonstrate no bypass and no duplicate controller; record remaining manual gates.
- Evidence: https://github.com/BaryonOS/Autoference/pull/72 https://github.com/BaryonOS/Autoference/commit/3c4097e55d5e9b5301bc1879b92e6049823ee79c https://github.com/BaryonOS/Autoference/actions/runs/48167257743 https://github.com/BaryonOS/Autoference/actions/runs/48167257739 https://github.com/BaryonOS/Autoference/actions/runs/48167258021 https://github.com/BaryonOS/Autoference/actions/runs/48169525897 https://github.com/BaryonOS/Autoference/pull/51 https://github.com/BaryonOS/Autoference/actions/runs/48165202915 https://github.com/BaryonOS/Autoference/actions/runs/48165202928 https://github.com/BaryonOS/Autoference/actions/runs/48165202920 https://github.com/BaryonOS/Autoference/pull/86 https://github.com/BaryonOS/Autoference/commit/06e9bb3aa56f60947c30d8d192ea51c184aacc64 https://github.com/BaryonOS/Autoference/actions/runs/48170858772 https://github.com/BaryonOS/Autoference/actions/runs/48170858721 https://github.com/BaryonOS/Autoference/actions/runs/48170858768 https://github.com/BaryonOS/Autoference/actions/runs/48172114386 https://github.com/BaryonOS/Autoference/actions/runs/48172114312 https://github.com/BaryonOS/Autoference/actions/runs/48172114621 https://github.com/BaryonOS/Autoference/blob/06e9bb3aa56f60947c30d8d192ea51c184aacc64/docs/progress/assessments/2026-12-08-F04.3-live-dry-run-and-integration.json

## H — Hardware and resource characterization (10 points)

Ownership: Portable hardware capabilities, component/topology representation, resource envelopes and physical characterization; share versioned minimized features with W/O/C, never infer authority to change hardware.

### H01 — Bounded desktop inventory (2 points; accepted)

#### H01.1 — CPU, RAM and GPU inventory

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain aggregate native inventory and separation of static capabilities from transient resources.
- Accept when: Bounded desktop inventory and unavailable states tested; no device identifier or admission claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/actions/runs/48154113585 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/native/core/src/hardware.rs

### H02 — Execution topology and backend mapping (3 points; open)

#### H02.1 — CPU and memory topology

- State: done; mode: code; wave: 1; prerequisites: H01.1.
- Deliver: Add CPU ISA, physical/core/cache/NUMA/CCD or heterogeneous-core topology and supported memory information; report unknown rather than guess. Normalize CPU/cache/memory-controller/channel topology and component feature units for conditional effects; distinguish measured, reported and unknown characteristics.
- Accept when: Fixtures for homogeneous, heterogeneous and NUMA CPUs; physical evidence distinguishes observed topology from inference; privacy projection excludes serials.
- Evidence: https://github.com/BaryonOS/Autoference/pull/379 https://github.com/BaryonOS/Autoference/pull/471 https://github.com/BaryonOS/Autoference/pull/488 docs/progress/assessments/2026-12-17-H02.1-physical-reported-vs-unknown.json docs/progress/assessments/2026-12-17-H02.1-fixtures-identifier-exclusion.json https://github.com/BaryonOS/Autoference/actions/runs/52938378344

#### H02.2 — Accelerator topology and runtime capability mapping

- State: in progress; mode: code; wave: 1; prerequisites: H01.1.
- Deliver: Map GPU/iGPU/NPU vendor and architecture, dedicated/unified memory, supported backends, driver/runtime versions, PCIe/link characteristics and multi-device placement constraints. Include storage/I/O topology, accelerators, interconnect and relevant firmware/driver version classes, supported power/thermal capabilities and uncertainty.
- Accept when: Test missing/duplicate devices, shared memory, unsupported backends and transient probe loss; stable scientific identity stays unchanged on admission fluctuation.

### H03 — Resource admission and calibration (2 points; open)

#### H03.1 — Resource envelope

- State: waiting; mode: code; wave: 2; prerequisites: H01.1, H02.2.
- Deliver: Implement current host/device memory, disk, CPU reserve, pressure, thermal and power/availability snapshots with timestamps and unknown states.
- Accept when: Deterministic tests cover reservations, insufficient resources, stale/missing telemetry, integrated memory and CPU-only fallback.

#### H03.2 — Allocation estimates and calibration

- State: waiting; mode: code; wave: 3; prerequisites: H03.1, M01.1.
- Deliver: Port reviewed GGUF/KV/MoE allocation geometry and runtime-specific evidence reconciliation; retain current Python protocol and model revision restrictions.
- Accept when: Cross-language vectors, boundary and overflow tests; no admission on unverified estimates; calibration consumes only authorized owned-test telemetry.

### H04 — Measured component characterization (2 points; open)

#### H04.1 — Bounded generated microbenchmarks

- State: waiting; mode: code; wave: 3; prerequisites: H02.1, H03.1, R02.1.
- Deliver: Implement versioned CPU/cache/memory and device-transfer microbenchmark definitions, limits and capability-aware execution contracts.
- Accept when: Deterministic workload identity, cancellation, interference and resource-limit tests; no actual user activity collected.

#### H04.2 — Physical characterization and privacy projection

- State: waiting; mode: physical; wave: 5; prerequisites: H04.1, W04.2, R02.4.
- Deliver: Measure component bandwidth, latency, throughput, interconnect transfer, sustained thermal/power behavior and uncertainty on authorized reference hardware with workload-only preflight; derive privacy-minimized transferable features without waiting for AI acceptance.
- Accept when: Repeatable physical measurements, uncertainty and unavailable signals recorded; verify no identifying fingerprints are exported.

### H05 — Discover non-default local AI installations (1 points; accepted)

#### H05.1 — Safe custom discovery and stale inventory recovery

- State: done; mode: code; wave: 1; prerequisites: H01.1, M01.1.
- Deliver: Support bounded native user-approved model roots, runtime paths and loopback endpoints; distinguish installed, reachable and verified; do not follow arbitrary private trees.
- Accept when: Test custom directories/ports, missing or malicious responses, symlink boundaries, remote proxies and stale cache invalidation.
- Evidence: https://github.com/BaryonOS/Autoference/pull/372 docs/progress/assessments/2026-12-17-H05.1-done-proposal.json docs/progress/assessments/2026-12-17-H05.1-gate-independent-verification.json

## M — Model advice and model management (8 points)

Ownership: native/models plus model metadata/identity and app-owned storage interfaces; coordinate file ownership with R and UI with U; no execution or scientific qualification authority.

### M01 — Local model metadata and content inspection foundation (1 points; accepted)

#### M01.1 — Local provider inventory and GGUF identity

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain bounded Ollama/LM Studio/generic metadata, GGUF inspection and approved ordered-file observation.
- Accept when: Provider and parser regression tests, bounded content hashing and explicit unknown state; no immutable activation proof.
- Evidence: https://github.com/BaryonOS/Autoference/pull/32 https://github.com/BaryonOS/Autoference/pull/38 https://github.com/BaryonOS/Autoference/pull/39 https://github.com/BaryonOS/Autoference/pull/41 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### M02 — Bounded public catalogue metadata transport (1 points; accepted)

#### M02.1 — Authorized catalogue and pinned revision metadata

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain one-use public metadata request plans, TLS verification and bounded exact revision projection.
- Accept when: Isolated TLS and metadata fixtures pass, no arbitrary URLs/redirects or personal inventory sent; no real artifact download.
- Evidence: https://github.com/BaryonOS/Autoference/pull/40 https://github.com/BaryonOS/Autoference/pull/43 https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/actions/runs/48152009499

### M03 — Verified staging and durable journal foundation (1 points; accepted)

#### M03.1 — Pinned staging and resume primitives

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain exact manifest/part digests, bounded prefix readback and app-owned SQLite generation-checked checkpoint journal.
- Accept when: Synthetic staging and journal tests for cancellation, corruption, resume, stale writer and nondestructive discard; not installed-model evidence.
- Evidence: https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/pull/45 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### M04 — Actual model transfer and durable recovery (2 points; open)

#### M04.1 — Private file ownership and journal binding

- State: done; mode: code; wave: 1; prerequisites: M03.1.
- Deliver: Acquire exclusive app-owned quarantine paths using OS-safe file semantics; bind verified prefix checkpoints to the journal and reconcile crashes without touching external assets.
- Accept when: Concurrent/resume/crash tests cover stale physical writers, symlink/reparse attacks, file locks, full disk, and fail-closed mismatched prefixes.
- Evidence: https://github.com/BaryonOS/Autoference/pull/272 https://github.com/BaryonOS/Autoference/pull/578

#### M04.2 — Pinned artifact transfer

- State: done; mode: code; wave: 2; prerequisites: M02.1, M04.1.
- Deliver: Implement approved provider download with bounded redirects to verified hosts, exact revision/digest/range, cancellation, backpressure and quota checks; separate public metadata from transfer.
- Accept when: Local TLS/range/redirect tests and approved real public small-model transfer verify integrity and resumability; no arbitrary execution or private credentials in logs.
- Evidence: https://github.com/BaryonOS/Autoference/pull/224 https://github.com/BaryonOS/Autoference/pull/581 https://github.com/BaryonOS/Autoference/actions/runs/52989761455

#### M04.3 — Atomic publication and install recovery

- State: done; mode: code; wave: 3; prerequisites: M04.2, M01.1.
- Deliver: Verify complete ordered shards, model content identity and storage; atomically publish app-owned model and recover interrupted publication.
- Accept when: Fault injection before/after rename and DB commit, corrupted parts and missing shards; an incomplete artifact is never visible as installed.
- Evidence: https://github.com/BaryonOS/Autoference/pull/580 https://github.com/BaryonOS/Autoference/pull/582

### M05 — Owned model lifecycle and reuse (1 points; open)

#### M05.1 — Reuse, import, placement and removal

- State: ready; mode: code; wave: 4; prerequisites: M04.3, H05.1.
- Deliver: Provide content-based deduplication, user-selected storage, import/reuse of existing models, ownership classification, license/provenance display and safe removal.
- Accept when: Test same content at multiple paths, external/borrowed assets, in-use models, storage migration and non-destructive rollback; never delete externally owned assets.

### M06 — Usable evidence-based model advisor (2 points; open)

#### M06.1 — Cold-start shortlist and catalogue coverage

- State: done; mode: code; wave: 1; prerequisites: M02.1, H01.1.
- Deliver: Extend bounded local/public catalogue selection and normalize task, language, modality, representation, storage, license and context; distinguish plausible, verified and incompatible.
- Accept when: Fixture and UX contract tests handle no matching evidence, ambiguous choices and unknown compatibility; hypotheses never authorize execution.
- Evidence: docs/progress/assessments/2026-12-17-M06.1-register-reconciliation.json docs/progress/assessments/2026-12-08-M06.1-protected-integration.json docs/progress/assessments/2026-12-08-M06.1-cold-start-shortlist.json https://github.com/BaryonOS/Autoference/pull/54 https://github.com/BaryonOS/Autoference/commit/43e852012086111142ce19077af146b99c81d9e3 https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/native/models/src/shortlist.rs https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/docs/architecture/essential-model-shortlist.md https://github.com/BaryonOS/Autoference/actions/runs/50131536866

#### M06.2 — Runtime and memory compatibility evidence

- State: waiting; mode: code; wave: 4; prerequisites: M06.1, H03.2, R01.1.
- Deliver: Produce trusted native candidate evidence from actual model identity, runtime capabilities and live envelope; compare installed reuse with better alternatives.
- Accept when: Negative tests reject invalid provenance, impossible memory, unsupported model/runtime and unverified renderer assertions.

#### M06.3 — Qualified recommendation and decision explanation

- State: waiting; mode: code; wave: 7; prerequisites: M06.2, O03.2, R05.1.
- Deliver: Connect existing conservative advisor to real evidence and quality rubrics; show uncertainty, resource cost and reasons for abstaining; expose compatible alternatives.
- Accept when: Actual authorized reference workload confirms model recommendation/abstention, no fabricated metrics, no automatic download or activation from metadata.

## R — Native runtime, inference and independent safety (10 points)

Ownership: Independent native supervisor, generic owned-workload enforcement, runtime adapters and inference execution. Share safety primitives with W; first Linux llama.cpp path must not block general workload research.

### R01 — Native runtime contract and verified executable lifecycle (1 points; open)

#### R01.1 — Runtime identity, flags and adapter contract

- State: done; mode: code; wave: 1; prerequisites: F02.1, H01.1, M01.1.
- Deliver: Define a minimal native adapter for a pinned, reviewed llama.cpp runtime: identity, known capability/flag projection, model handles, owned execution and typed errors.
- Accept when: Fixtures reject unknown flags, incompatible versions and external executable substitution; no process starts from inventory.
- Evidence: docs/progress/assessments/2026-12-08-R01.1-fresh-protected-scan.json https://github.com/BaryonOS/Autoference/pull/64 https://github.com/BaryonOS/Autoference/commit/13f32268b06a12cd520eb720a4e2e1ef22482520 https://github.com/BaryonOS/Autoference/blob/d1ec69080d9ef6881e1bba0ca4be854d8ba599a1/native/core/src/runtime.rs https://github.com/BaryonOS/Autoference/actions/runs/48166628934 https://github.com/BaryonOS/Autoference/actions/runs/48167997624 https://github.com/BaryonOS/Autoference/pull/89 https://github.com/BaryonOS/Autoference/actions/runs/48172280308 https://github.com/BaryonOS/Autoference/actions/runs/48172280256

#### R01.2 — Owned launch, loopback and readiness fixtures

- State: done; mode: code; wave: 2; prerequisites: R01.1.
- Deliver: Implement verified process launch, owned endpoint selection, bounded readiness and logs using fake executable/server fixtures only until guard admission exists.
- Accept when: Tests cover wrong binary, port race, malformed readiness, child ownership, timeout and cleanup; production launch remains disabled until R02.
- Evidence: docs/progress/assessments/2026-12-08-R01.2-protected-integration.json https://github.com/BaryonOS/Autoference/pull/83 https://github.com/BaryonOS/Autoference/commit/3300355041cc53964205403e33fa9605c34330c6 https://github.com/BaryonOS/Autoference/blob/55c5611de29b5b02711f31d00a07f39f2a183582/native/core/tests/runtime_launch_fixture.rs https://github.com/BaryonOS/Autoference/actions/runs/48169897523 https://github.com/BaryonOS/Autoference/actions/runs/48170469767 https://github.com/BaryonOS/Autoference/actions/runs/48170469712 https://github.com/BaryonOS/Autoference/actions/runs/48170469813 https://github.com/BaryonOS/Autoference/actions/runs/48171266065 https://github.com/BaryonOS/Autoference/actions/runs/48171266155 https://github.com/BaryonOS/Autoference/actions/runs/48171265854 https://github.com/BaryonOS/Autoference/actions/runs/48172280308 https://github.com/BaryonOS/Autoference/actions/runs/48172280256

### R02 — Independent native supervisor and enforcement (3 points; open)

#### R02.1 — Guard protocol and independent process ownership

- State: done; mode: code; wave: 1; prerequisites: F02.1, H01.1.
- Deliver: Implement domain-neutral independent native supervisor protocol: owned-process identity, immutable budget/stop token, monotonic deadlines, parent-death cleanup and bounded state; fake workloads initially. Coordinate W and retain Python guard.
- Accept when: Independent of UI/optimizer or AI model; tests cover parent crash, ownership, cancellation, deadline and termination of only owned processes.
- Evidence: docs/progress/assessments/2026-12-08-R02.1-protected-merge-evidence.json https://github.com/BaryonOS/Autoference/pull/56 https://github.com/BaryonOS/Autoference/commit/15ee015e574abef7e589d760f13c18a6f16e8570 https://github.com/BaryonOS/Autoference/blob/15ee015e574abef7e589d760f13c18a6f16e8570/native/core/src/supervision.rs https://github.com/BaryonOS/Autoference/actions/runs/48166785420 https://github.com/BaryonOS/Autoference/actions/runs/48166785712 https://github.com/BaryonOS/Autoference/actions/runs/48166785779 https://github.com/BaryonOS/Autoference/actions/runs/48167652047 https://github.com/BaryonOS/Autoference/actions/runs/48167651894 https://github.com/BaryonOS/Autoference/actions/runs/48167652035

#### R02.2 — Linux resource enforcement and fail-closed telemetry

- State: waiting; mode: code; wave: 3; prerequisites: R02.1, H03.1.
- Deliver: Implement reusable Linux owned-workload enforcement using reviewed cgroup/systemd-equivalent limits, CPU/RAM reserves and fail-closed pressure/thermal telemetry; separate accelerator telemetry. No inference process required.
- Accept when: Software fault-injection tests distinguish hard limits from monitored estimates; missing safety evidence fails closed, no root or global changes.

#### R02.3 — Safety admission and emergency stop

- State: waiting; mode: code; wave: 4; prerequisites: R02.2, H03.2.
- Deliver: Connect verified model/runtime identity and dynamic resource envelope to a fresh admission decision; expose independent cancel, pause/stop, and safe fallback.
- Accept when: Adversarial fixtures block admission on unknown/stale data, out-of-budget, revoked approval, competing owned workload or corrupted config.

#### R02.4 — Physical generic owned-workload safety acceptance

- State: waiting; mode: physical; wave: 4; prerequisites: R02.2.
- Deliver: On separately approved Linux reference hardware prove resource admission, owned-process isolation, deadlines, pressure/thermal refusal, abort and recovery using small generated non-AI workloads.
- Accept when: Source-bound physical positive/negative evidence, actual limits and owned cleanup; missing safety evidence blocks work; no inference required.

### R03 — Native inference and measurement interface (2 points; open)

#### R03.1 — Bounded streaming and cancellation

- State: done; mode: code; wave: 3; prerequisites: R01.2, R02.1.
- Deliver: Implement reviewed native inference HTTP/SSE or runtime interface, token accounting, bounded request/response, cancellation and backpressure against fake runtime.
- Accept when: Tests cover fragmentation, invalid events, long streams, disconnect, cancel and timeout; no arbitrary remote endpoints.
- Evidence: docs/progress/assessments/2026-12-08-R03.1-protected-integration.json https://github.com/BaryonOS/Autoference/pull/114 https://github.com/BaryonOS/Autoference/commit/13234fea0ca55cc8ca8ec3d02c0587a541b20882 https://github.com/BaryonOS/Autoference/blob/13234fea0ca55cc8ca8ec3d02c0587a541b20882/native/core/src/runtime/stream.rs https://github.com/BaryonOS/Autoference/blob/13234fea0ca55cc8ca8ec3d02c0587a541b20882/native/core/tests/runtime_stream_fixture.rs https://github.com/BaryonOS/Autoference/actions/runs/48179435398 https://github.com/BaryonOS/Autoference/actions/runs/48179435377 https://github.com/BaryonOS/Autoference/actions/runs/48179435356 https://github.com/BaryonOS/Autoference/actions/runs/48179435301 https://github.com/BaryonOS/Autoference/actions/runs/48179435218 https://github.com/BaryonOS/Autoference/actions/runs/48180738063 https://github.com/BaryonOS/Autoference/actions/runs/48180738115 https://github.com/BaryonOS/Autoference/actions/runs/48180738039

#### R03.2 — Guarded runtime execution and measurement

- State: waiting; mode: code; wave: 5; prerequisites: R03.1, R02.3.
- Deliver: Connect actual authorized native execution to verified runtime, supervisor and measurement events; separate readiness, prefill, generation and shutdown.
- Accept when: Software end-to-end harness verifies launch, stream, measurement, cancel and owned cleanup; physical performance not claimed.

### R04 — Session lifecycle, resource policy and recovery (1 points; open)

#### R04.1 — Single local task controller and resource scheduling

- State: in progress; mode: code; wave: 4; prerequisites: R02.1, R03.1.
- Deliver: Define shared typed job state machine for inference/benchmark ownership, conflict handling, progress, pause/resume and resource priority; avoid simultaneous unsafe workloads. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Deterministic concurrency and UI-restart tests; cancellation is idempotent and status reflects backend truth.

#### R04.2 — Crash, suspend and restart recovery

- State: waiting; mode: code; wave: 5; prerequisites: R04.1, R02.3.
- Deliver: Persist minimum owned-job recovery state; reconcile stale workers, suspend/resume, power loss, occupied ports and abrupt termination without killing other processes. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Fault injection and owned-process cleanup tests; no automatic unsafe restart; previous qualified configuration remains available.

### R05 — Physical reference runtime and safety proof (2 points; open)

#### R05.1 — Authorized Linux reference hardware acceptance

- State: waiting; mode: physical; wave: 6; prerequisites: R02.3, R03.2, R04.2, M01.1, R02.4.
- Deliver: Run native model inference using a verified existing GGUF and runtime on explicitly approved physical Linux hardware; exercise reserve, abort, CPU and supported GPU paths, allocation telemetry and cleanup.
- Accept when: Capture reproducible source/runtime/model identities, exact hardware profile, measurements, negative tests and actual no-Python execution; GPU support only for tested backends.

#### R05.2 — Independent physical safety review

- State: waiting; mode: review; wave: 7; prerequisites: R05.1.
- Deliver: Review resource admission, watchdog failures, unavailable sensors, interference, long-run stability and limitations; resolve critical findings.
- Accept when: Independent scoped review and repeated authorized failures/cleanup; publish residual risks and supported configuration boundaries.

### R06 — Additional runtime integrations (1 points; open)

#### R06.1 — External runtime ownership and adapter boundaries

- State: done; mode: code; wave: 2; prerequisites: R01.1, H05.1.
- Deliver: Define capabilities and explicit user-controlled integrations for Ollama/LM Studio and generic local API; distinguish provider-reported metadata, actual locality and control authority.
- Accept when: Tests refuse remote/proxied or unsupported execution, unknown options and changes to external processes.
- Evidence: https://github.com/BaryonOS/Autoference/pull/89 https://github.com/BaryonOS/Autoference/pull/311 https://github.com/BaryonOS/Autoference/pull/372 https://github.com/BaryonOS/Autoference/pull/376 native/core/src/runtime/external.rs essential/src-tauri/src/selected_service.rs https://github.com/BaryonOS/Autoference/actions/runs/52938378344

#### R06.2 — Validated additional adapters

- State: waiting; mode: physical; wave: 8; prerequisites: R06.1, R03.2, R05.2.
- Deliver: Add only reviewed native runtime adapters with supported configuration mapping, lifecycle and local execution proof; separate support levels for metadata, chat and optimization.
- Accept when: Contract/negative tests plus authorized physical reference evidence for each claimed inference/optimization adapter; unverified adapters abstain.

## O — Shared scientific optimization and inference validation (12 points)

Ownership: Portable search, objective/qualification and incumbent persistence primitives shared with W; native inference-specific measurement/adapters and comparative studies. Preserve independent Python research engine and v6 provenance.

### O01 — Existing independent research engine baseline (1 points; accepted)

#### O01.1 — Preserved Python scientific baseline

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain imported provenance, optional Optuna and fallback, guarded benchmark, persistent sessions and regression suite.
- Accept when: Existing software and research verification passes on reference main; physical performance and general quality are not accepted.
- Evidence: https://github.com/BaryonOS/Autoference/actions/runs/48154113517 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/optimizer.py https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/docs/architecture/persistent-research-v019.md

### O02 — Native historical evidence learning (1 points; accepted)

#### O02.1 — Reconcile native historical learning PR

- State: done; mode: code; wave: 1; prerequisites: F02.1, O01.1.
- Deliver: Continue the existing owner and PR #46; verify historical source lineage, effective-config deduplication, held-out evaluation, abstention and bounded local presentation.
- Accept when: Current-head checks and protected merge; historical proposals are untested hypotheses, not current-device admission or empirical collective learning.
- Evidence: https://github.com/BaryonOS/Autoference/pull/46 https://github.com/BaryonOS/Autoference/actions/runs/48155258236 https://github.com/BaryonOS/Autoference/actions/runs/48155309115 https://github.com/BaryonOS/Autoference/blob/d7930c4cc24e3797e2325610e289c3985bf646cd/docs/development/essential-local-learning.md

#### O02.2 — Native compatible evidence lookup and reuse

- State: done; mode: code; wave: 2; prerequisites: O02.1, R01.1.
- Deliver: Bind explicit authorized compatible resume/reuse to current measurement identity, read-only verified source evidence and reproducible local hypothesis selection.
- Accept when: Cross-language and malformed-record tests; preserve old evidence and reject stale/unknown/fixture/predecessor data; no implicit reuse or execution.
- Evidence: https://github.com/BaryonOS/Autoference/pull/377 https://github.com/BaryonOS/Autoference/pull/371 docs/progress/assessments/2026-12-17-O02.2-done-proposal.json docs/progress/assessments/2026-12-17-O02.2-gaps-closed.json docs/progress/assessments/2026-12-17-O02.2-gate-independent-verification.json

### O03 — Native scientific measurement and quality protocols (2 points; open)

#### O03.1 — Native benchmark protocol and measurement parity

- State: in progress; mode: code; wave: 4; prerequisites: F02.1, R03.1.
- Deliver: Implement deterministic generated cold/warm workloads, repetition, real token occupancy, timing, resource evidence and manifest semantics; retain v6 fixed context/KV protocol.
- Accept when: Python-generated vectors and fake runtime tests verify phase/metric identity, missing counters, timeout and invalid observations.

#### O03.2 — Quality and numerical non-inferiority protocol

- State: done; mode: code; wave: 1; prerequisites: F02.1, O01.1.
- Deliver: Retain seven smoke checks; define separate versioned task/language/modality, numerical/reference comparison and tolerances with repeatability and held-out examples; separate alternative contexts/quantizations.
- Accept when: Golden positive/negative vectors and preregistered evaluation rules; no claim that smoke checks establish general equivalence.
- Evidence: https://github.com/BaryonOS/Autoference/pull/60 https://github.com/BaryonOS/Autoference/pull/380 https://github.com/BaryonOS/Autoference/actions/runs/52938378344 https://github.com/BaryonOS/Autoference/actions/runs/52938378406 native/contracts/src/reference_quality.rs reference_quality.py tests/test_reference_quality_plan.py research/protocols/reference-quality-v1.md docs/progress/assessments/2026-12-17-O03.2-margin-edge-vectors.json

#### O03.3 — Reference, occupancy and objective validation

- State: waiting; mode: physical; wave: 7; prerequisites: O03.1, O03.2, R05.1.
- Deliver: On approved hardware validate reference, realistic short/long occupancy, TTFT, prefill, generation, stability and quality bounds; energy only when measured.
- Accept when: Reproducible physical evidence, exact model/runtime/workload, independent repeats and explicit limitations; retain separate comparability domains.

### O04 — Adaptive native experiment engine (2 points; open)

#### O04.1 — Native search and protected exploration

- State: waiting; mode: code; wave: 5; prerequisites: F02.1, O02.2, O03.1, O07.1.
- Deliver: Implement bounded conditional candidate domain, canonical attempt deduplication including negative/aborted states, conservative kernel baseline and protected novelty/random exploration; port behavior selectively rather than reimplement every algorithm. Specialize shared O07.1 primitives rather than build a second generic optimizer.
- Accept when: Synthetic domain tests verify inactive flags, no duplicates, interactions, unknown parameter refusal, seed repeatability and exploration budget.

#### O04.2 — Budget-aware multi-fidelity scheduling

- State: waiting; mode: code; wave: 6; prerequisites: O04.1, R04.1.
- Deliver: Implement cost-aware candidate selection, short-screen versus full validation, fixed deadlines, minimum reserve, stopping criteria and user-configurable performance/energy/responsiveness objectives under distinct protocols.
- Accept when: Deterministic simulations show no budget overrun, correct promotion to longer workloads and no removal of independent exploration.

#### O04.3 — Guarded native optimization session

- State: waiting; mode: code; wave: 7; prerequisites: O04.2, R03.2, O03.2.
- Deliver: Connect search, supervisor, reference/qualification, transactional experiment records and progress; preserve original Python paths and native no-Python requirement.
- Accept when: Software integration tests for unsafe/missing evidence, crash, cancellation, exhausted search, compatible resume and negative results; no unqualified activation.

### O05 — Durable best-known profiles and activation (3 points; open)

#### O05.1 — Native source lineage and profile store

- State: waiting; mode: code; wave: 4; prerequisites: O02.2, O03.2, O07.2.
- Deliver: Implement native verified candidate/reference lineage, transactional qualification and best-known profile indexing using shared scientific schema; store independent objective scopes and negative results. Reuse shared domain-qualified incumbent/evidence transactions; preserve v6 records unchanged.
- Accept when: Cross-language parity, tampered evidence, conflict, interrupted transaction, version migration and incumbent protection tests.

#### O05.2 — Reversible local activation and rollback

- State: waiting; mode: code; wave: 6; prerequisites: O05.1, R02.3, R04.2.
- Deliver: Require current compatibility, admission and fresh guarded validation before activating profile; retain incumbent and previous qualified settings; quarantine invalidated evidence. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Fault-injection and concurrency tests prove worse/unknown candidate cannot replace incumbent; fallback only to still-eligible profile.

#### O05.3 — Physical end-to-end local optimization

- State: waiting; mode: physical; wave: 8; prerequisites: O04.3, O05.2, O03.3, R05.2.
- Deliver: Run native optimizer on approved reference hardware, persist observations, activate only qualified profile, restart and verify recovery.
- Accept when: Actual measured reference and candidate outcomes including negative findings, verified quality/guard, durable best-known profile and rollback; report no improvement if evidence does not establish one.

### O06 — Scientific comparison and reproducible evidence (1 points; open)

#### O06.1 — Matched-budget comparative study

- State: waiting; mode: physical; wave: 9; prerequisites: O05.3.
- Deliver: Compare native optimizer against manual, random, one-factor and current research baseline at paired seeds and matched elapsed/compute budgets; assess fidelity rank transfer, search cost, quality and energy.
- Accept when: Preregistered or prospectively dated protocol, independent runs and uncertainty; retain all eligible attempts and negative outcomes, no guaranteed speedup claim.

#### O06.2 — Reproducible corpus, export and independent replication

- State: waiting; mode: review; wave: 10; prerequisites: O06.1, C02.1.
- Deliver: Validate minimized scientific dataset export, versioned provenance, reproducible figures and independent reference replay/replication; review alternative TPE/BOHB/SMAC/trees only when justified.
- Accept when: Rights-cleared export and independent scoped review with limitations; no synthetic/predecessor evidence admitted, no unsupported performance claims.

### O07 — Domain-neutral scientific search and incumbent mechanisms (2 points; open)

#### O07.1 — Reusable candidate selection and constrained objectives

- State: done; mode: code; wave: 1; prerequisites: F02.1, O01.1.
- Deliver: Implement shared bounded candidate-selection, active-parameter projection, protected exploration, cost/uncertainty and multi-objective/Pareto primitives independent of AI model, KV cache, runtime or Tauri; use typed domain constraints and retain Python baseline.
- Accept when: Inference and non-AI fixture tests verify incomparable metrics, unknown bounds, conditional settings, reproducible seeds and separate objectives; no domain-specific authority or duplicate optimizer.
- Evidence: docs/progress/assessments/2026-12-10-O07.1-task-acceptance-reconciliation.json docs/progress/assessments/2026-12-08-O07.1-protected-integration.json https://github.com/BaryonOS/Autoference/pull/55 https://github.com/BaryonOS/Autoference/commit/c6bf00e46da51c9a7b7d46c420237d7260504513 https://github.com/BaryonOS/Autoference/actions/runs/48174940915 https://github.com/BaryonOS/Autoference/actions/runs/48174941131 https://github.com/BaryonOS/Autoference/actions/runs/48174941277 https://github.com/BaryonOS/Autoference/actions/runs/48176156342 https://github.com/BaryonOS/Autoference/actions/runs/48176156277 https://github.com/BaryonOS/Autoference/actions/runs/48176156321 https://github.com/BaryonOS/Autoference/blob/9217c912be2034af97353b523a8a4a5c1d09d7f7/native/core/src/research_selection.rs

#### O07.2 — General qualified evidence and incumbent contract

- State: waiting; mode: code; wave: 3; prerequisites: F02.1, W04.1.
- Deliver: Extend shared scientific store to versioned domain/workload/policy/metric scopes and transactional qualified incumbents, negative results, provenance, invalidation and recovery. Preserve v6; share storage with W.
- Accept when: Migration/rollback, cross-domain collision, negative evidence, worse-candidate and concurrent promotion tests; model-less observations are valid only in declared non-AI protocols.

#### O07.3 — Interaction-aware experimental selection

- State: waiting; mode: code; wave: 3; prerequisites: O07.1, W07.1.
- Deliver: Support domain applicability filters, isolated controls, randomized or blocked factorial/fractional designs, interaction coverage, adaptive follow-up, cost-aware selection and justified replication. Avoid unrelated benchmarks.
- Accept when: Reproducible simulation validates coverage, confounder handling, separate exploration/replication identities and retained negative outcomes; no causal claims from correlations or selected winners.

## C — Collective infrastructure and machine learning (14 points)

Ownership: Existing collective infrastructure, empirical data contracts, component/parameter effects and interaction knowledge, training/evaluation/publication and operational coordination; no duplicate backend or unauthorized live activation.

### C01 — Closed synthetic collective learning foundation (1 points; accepted)

#### C01.1 — Fixture-only end-to-end cycle

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain ingestion/lease/outbox, training/evaluation, signed R2-compatible artifacts, promotion/rollback, local workerd and Rust wire checks.
- Accept when: Closed fixture integration and local workerd verification passed; live Worker remains deny-all; no empirical input or production model.
- Evidence: https://github.com/BaryonOS/Autoference/pull/33 https://github.com/BaryonOS/Autoference/actions/runs/48145651508 https://github.com/BaryonOS/Autoference/actions/runs/48145651130 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/docs/architecture/collective-closed-loop.md

### C02 — Empirical wire schema and scientific admission (2 points; open)

#### C02.1 — Domain-neutral empirical envelope and inference extension

- State: in progress; mode: code; wave: 1; prerequisites: F02.1, C01.1.
- Deliver: Define a versioned minimized common experiment envelope for hardware/software components, domain, generator/workload, effective parameters, policy, protocol/objective, outcome, attempts and provenance. Preserve existing inference v1 schema as an explicit domain extension (model/context/KV required there, never invented for non-AI). Coordinate F/W/O, content-based exploration keys and separate replication identities.
- Accept when: Cross-language vectors include model-less workloads, inference and policy transition examples; reject domain confusion, fixture/predecessor records, prohibited identifiers and invalid outcomes; preserve existing v1 interpretation.

#### C02.2 — Server-side eligibility and abuse resistance

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, S01.1.
- Deliver: Validate empirical lineage/compatibility, receipt idempotence, plausibility, contribution rate/budget and quarantine; design poisoning and rare-profile safeguards without claiming cryptographic device attestation.
- Accept when: Adversarial tests reject malformed/replayed/impossible/out-of-scope records, preserve negative evidence and cannot promote unqualified results.

#### C02.3 — General domain and transition wire conformance

- State: waiting; mode: code; wave: 3; prerequisites: C02.1, W04.1, S01.1.
- Deliver: Integrate versioned domain/workload/metric and adaptive-policy transition definitions into common empirical wire; distinguish steady-state measurements, generated transitions, observed associations and controlled effect evidence.
- Accept when: Schema and parity tests cover non-AI workloads, malformed transition graphs, incompatible domains, inactive fields and missing provenance without forcing model fields or weakening AI qualification.

### C03 — Durable hosted coordination and storage (2 points; open)

#### C03.1 — Production-role storage and transaction design

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, C01.1.
- Deliver: Implement separate reviewed D1 schema/migrations, R2 immutable evidence/artefact naming, queue/outbox, leases/expiry and exact-cell deduplication; retain fixture/live separation.
- Accept when: Emulated actual runtime API tests for concurrency, retries, duplicate receipts, crash, lease expiry, quota and invalidation; deny-all production remains.

#### C03.2 — Complementary experiment allocation

- State: waiting; mode: code; wave: 3; prerequisites: C03.1, C02.2.
- Deliver: Select compatible unexplored cells by expected information value and cost; avoid redundant physical tests, support justified validation and bounded retry.
- Accept when: Simulated parallel clients prove no concurrent duplicate exploration, recovery from lost lease, negative-result retention and safe offline reconciliation.

### C04 — Empirical learning and independent model evaluation (3 points; open)

#### C04.1 — Scalable component-level feature and training pipeline

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, C01.1.
- Deliver: Define hierarchical CPU/GPU/memory/runtime/model interactions, robust outcome features and immutable training snapshots; implement bounded baseline and cold-start abstention. Use versioned domain-specific targets, component/parameter interactions, applicability, feasibility, cost and negative outcomes. Retain rare/older hardware and abstention; coordinate C07.
- Accept when: Synthetic and reviewed offline tests cover sparse, unseen, imbalanced and malformed strata; no synthetic model labeled empirical. Tests distinguish target semantics; failed work is not zero throughput; no fixture/predecessor data mislabeled empirical.

#### C04.2 — Independent holdout, uncertainty and model comparison

- State: waiting; mode: code; wave: 3; prerequisites: C04.1, C02.2.
- Deliver: Use grouped disjoint train/calibration/evaluation, drift and negative-transfer checks; compare kernel baseline, appropriate alternatives and discovery cost; freeze evaluation cohorts. Hold out complete hardware families, software/runtime/driver/firmware, workload and temporal strata. Evaluate exact match versus conditional component predictors, rare hardware coverage, negative transfer, feasibility, cost and predictive utility; never equate sample count with independent devices.
- Accept when: Tests prevent leakage and overfitting, require fallback-inclusive metrics and calibrated abstention; reject poorer or unverifiable candidates.

#### C04.3 — Durable retraining orchestration

- State: waiting; mode: code; wave: 4; prerequisites: C04.2, C03.1.
- Deliver: Trigger bounded training on eligible dataset changes, with immutable snapshots, separate executor/evaluator roles, retry/backoff, pause, budgets and recovery. Use immutable dataset digests and automatic bounded event/schedule-based retraining with independent evaluation/promotion and durable model history; choose actual compute host only after applicable service terms, quotas and cost review.
- Accept when: Offline end-to-end orchestration across process restart; no recurring production compute before verified terms, limits and approval.

#### C04.4 — Cross-domain conditional prediction and effect integration

- State: waiting; mode: code; wave: 6; prerequisites: C04.1, C07.2, C02.3, O07.3.
- Deliver: Integrate conditional component and parameter-interaction features with versioned workload and policy observations. Learn separate feasibility, performance, cost and uncertainty; exact profile, nearest capability and component-level predictors without pooling incompatible metrics.
- Accept when: Held-out software fixtures and approved evidence evaluation show applicability, unseen-combination prediction/abstention, rare-hardware inclusion and separation of measured association from independently supported causal effect.

### C05 — Authenticated recommendation and model publication (2 points; open)

#### C05.1 — Production-format artifact signing and trust

- State: waiting; mode: code; wave: 4; prerequisites: C04.2, S01.1.
- Deliver: Implement versioned declarative model/profile artifacts, signatures and key rotation/revocation, immutable manifests and independent release authorization.
- Accept when: Tamper, wrong-key, replay, stale-version and incompatible-artifact tests; signatures do not confer execution authority.

#### C05.2 — Atomic promotion, invalidation and rollback

- State: waiting; mode: code; wave: 5; prerequisites: C05.1, C04.3.
- Deliver: Integrate evaluation gate, transactional active pointer, earlier eligible model fallback, evidence invalidation and exact qualified profile lookup. Distinguish experimental, evaluated/validated and production artifacts; promotion requires predeclared improved or non-inferior predictive usefulness, preserved safety and acceptable operational overhead, not merely completed training.
- Accept when: Failure/concurrency tests preserve incumbent on worse or incomplete training; stale/invalid snapshots never knowingly returned.

#### C05.3 — General-domain evaluated artifact publication

- State: waiting; mode: code; wave: 7; prerequisites: C05.2, C04.4.
- Deliver: Extend existing training/evaluation and signed publication to compatible non-AI and policy artifacts with domain-scoped model states, independent promotion rules, provenance and rollback.
- Accept when: Fixture lifecycle proves no incompatible or inferior artifact promotion, exact scope and revocation; no real empirical/production claim.

### C06 — Authorized real collective service and ongoing training (2 points; open)

#### C06.1 — Verified cloud and compute operating boundary

- State: waiting; mode: review; wave: 11; prerequisites: C03.2, C05.2, S03.2, S04.1.
- Deliver: Verify actual Cloudflare resources, isolation, migration, access/logging/retention, request and spend controls and eligible compute-host terms; choose bounded automatic retraining path.
- Accept when: Document live settings and costs, least-privilege review, synthetic canary and kill switches; no participant collection or paid upgrade without approval.

#### C06.2 — Approved empirical pilot and production training

- State: waiting; mode: activation; wave: 12; prerequisites: C06.1, L02.2, L03.2, O05.3.
- Deliver: After separate explicit approval, activate controlled eligible ingestion, bounded real training and independent publication; demonstrate durable receipts and real model version changes.
- Accept when: Live approved pilot evidence distinguishes real from fixture data, verifies automatic eligible trigger, independent evaluation, signed publish/rollback and outage handling.

#### C06.3 — Operational reliability and scale

- State: waiting; mode: review; wave: 13; prerequisites: C06.2.
- Deliver: Monitor aggregate service health, backpressure, storage/compute quotas, abuse and drift; perform controlled incident, backup/restore and key rotation exercise.
- Accept when: Reviewed operational evidence and runbook, no identifying analytics, no unbounded production runner use; verify training stays disabled on policy failure.

#### C06.4 — Separately approved multi-domain empirical operation

- State: waiting; mode: activation; wave: 12; prerequisites: C06.1, C05.3, C07.3, L02.3, L04.3, W06.4, W07.3, S03.3.
- Deliver: After explicit additional purpose/domain approval, integrate qualified generated workload and adaptive-policy observations into the same actual contribution, training, independent evaluation and production artifact lifecycle; avoid a second backend.
- Accept when: Authorized live evidence includes genuine non-AI and transition observations, correct eligibility, automatic bounded retraining, signed version/promotion/rollback and no widened collection without authorization.

#### C06.5 — Collective cross-domain discovery and generalization evidence

- State: waiting; mode: physical; wave: 13; prerequisites: C06.4, W07.3, L04.3.
- Deliver: Evaluate cumulative general-domain knowledge against local-only, exact-profile and component-aware policies on unseen supported hardware/software/workload/temporal strata including older/rare hardware. Matched budgets and qualified targets; account for distributed and local overhead.
- Accept when: Independently reviewed prospective evaluation with predefined useful improvement or non-inferiority/abstention margins, all negative findings and actual cost; keep benefit claims/criterion open when the prespecified gate is not met.

### C07 — Persistent general component and interaction knowledge (2 points; open)

#### C07.1 — General scientific knowledge-store model

- State: waiting; mode: code; wave: 4; prerequisites: C02.3, C03.1.
- Deliver: Extend existing scientific contracts to normalized component capabilities/topology, software classes, workload/parameter definitions, exact experiment identities, negative findings, qualified per-objective profiles, policy/transition observations, model and evidence versions. No persistent IDs or raw user traces.
- Accept when: Migration and transaction fixtures prove domain isolation, cumulative unique-cell history, justified replication, reversible invalidation and retention of best-qualified profiles.

#### C07.2 — Conditional effects, interactions and bottlenecks

- State: waiting; mode: code; wave: 5; prerequisites: C07.1, W07.1, O07.1.
- Deliver: Represent applicability, effect direction/magnitude/units/uncertainty, conditions, bottlenecks, component×component and parameter×parameter/component interactions, workload-dependent reversals and evidence grade (observation, association, controlled effect, hypothesis). Link claims to versioned evidence; no causal labels without suitable controlled design.
- Accept when: Fixtures query effects by component, workload and software context, retain conflicting/negative findings and distinguish conditional association from supported causal estimate. Missing/rare evidence abstains rather than excluding hardware.

#### C07.3 — Portable component knowledge lookup and provenance

- State: waiting; mode: code; wave: 6; prerequisites: C07.2, C05.1.
- Deliver: Expose bounded versioned declarative exact and transferable component/policy knowledge queries via existing contracts; compatibility, uncertainty, scope, provenance, freshness and invalidation, no executable recommendations.
- Accept when: Conformance tests cover unseen combinations, expired/withdrawn/revoked evidence, unknown capability, offline snapshots and preserved qualified incumbent; no automatic execution.

## L — Collective application integration (6 points)

Ownership: Native Rust application-side collective client; shared versioned contracts only; no Cloudflare/hosted backend duplication; UI via U, consent policy via S.

### L01 — Verified local collective knowledge client (2 points; open)

#### L01.1 — Native verified fixture client and trust boundary

- State: done; mode: code; wave: 1; prerequisites: C01.1, F02.1.
- Deliver: Extend the existing structural Rust fixture parser into a bounded native client with independent signed-bundle verification, expiry, trust, refusal and local-only fixture transport; use the existing hosted fixture wire rather than duplicate backend code.
- Accept when: Actual generated Workerd fixture wire and positive/negative vectors verify signatures, wrong keys, stale bundles and unknown executable fields; no production evidence or authority.
- Evidence: https://github.com/BaryonOS/Autoference/pull/106 https://github.com/BaryonOS/Autoference/pull/126 https://github.com/BaryonOS/Autoference/pull/142 https://github.com/BaryonOS/Autoference/pull/184 https://github.com/BaryonOS/Autoference/actions/runs/52884410101 https://github.com/BaryonOS/Autoference/actions/runs/52938378344

#### L01.2 — Local cache, exact lookup and cold-start fallback

- State: in progress; mode: code; wave: 3; prerequisites: L01.1, O02.2.
- Deliver: Cache eligible signed profiles/predictions with bounded storage, freshness and invalidation; distinguish exact matches from uncertain transferable advice; retain local fallback.
- Accept when: Offline/restart/drift tests refuse incompatible or withdrawn evidence; cached advice cannot bypass native guard or quality.

#### L01.3 — Production-format wire and artifact integration

- State: waiting; mode: code; wave: 5; prerequisites: L01.1, C02.1, C05.1.
- Deliver: Adapt the verified native client to the reviewed empirical-format schema, production trust and key rotation/revocation contracts; preserve fixture/live separation.
- Accept when: Cross-language production-format fixture vectors reject stale, incompatible, invalidly signed or executable content; no live transmission before approval.

### L02 — Contribution preparation, synchronization and deduplication (1 points; open)

#### L02.1 — Native scientific contribution projection and preview

- State: waiting; mode: code; wave: 5; prerequisites: C02.1, O03.1, S01.2.
- Deliver: Project only eligible Autoference-executed observations into reviewed schema; local preview shows exactly transmitted fields; reject prohibited identifiers/content. Once properly authorized, submissions of eligible results are automatic within versioned scope, not per-experiment manual approval; local compute authorization is independent.
- Accept when: Golden vectors, malicious records and rare-combination policy tests; no transmission in fixture mode.

#### L02.2 — Durable outbox, claim and receipt protocol

- State: waiting; mode: code; wave: 6; prerequisites: L02.1, C03.2, L01.3.
- Deliver: Implement bounded local outbox and temporary experiment claim, idempotent retry/receipt, expiry/offline reconciliation and privacy-aware error handling.
- Accept when: Fixture integration proves duplicate suppression, crash/retry, receipt mismatch and withdrawal cancellation; no permanent device ID.

#### L02.3 — General generated-workload contribution projection

- State: waiting; mode: code; wave: 6; prerequisites: L02.1, C02.3, W04.3, S01.2, S01.3.
- Deliver: Extend same native projection/outbox to approved generated non-AI and transition evidence, without assuming model fields, device IDs or actual user activity. Auto-contribution stays bounded by approved scope and withdrawal.
- Accept when: Cross-language end-to-end fixtures verify minimized general-domain records, novelty versus replication, negative outcomes, receipt deduplication and refusal of actual user activity or unapproved domains.

### L03 — Participation lifecycle and local controls (1 points; open)

#### L03.1 — Versioned participation and withdrawal UX contract

- State: done; mode: code; wave: 2; prerequisites: S01.1.
- Deliver: Implement offline native authorization/terms state, explicit preview, version changes, withdrawal and local asset preservation; no permanent nonparticipating official mode and no current enforcement.
- Accept when: State transition tests for decline, revoke, expiry, outage, in-flight request and preserved incumbent; no actual upload before approval.
- Evidence: https://github.com/BaryonOS/Autoference/pull/74 https://github.com/BaryonOS/Autoference/pull/116 https://github.com/BaryonOS/Autoference/pull/136 https://github.com/BaryonOS/Autoference/commit/12b7ee792da595710b0d462e161a39d43965e53d https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/native/core/src/participation.rs https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/native/storage/src/participation.rs https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/native/storage/tests/participation_preserves_incumbent.rs https://github.com/BaryonOS/Autoference/actions/runs/48179362656 https://github.com/BaryonOS/Autoference/actions/runs/48179362337 https://github.com/BaryonOS/Autoference/actions/runs/48179362368 https://github.com/BaryonOS/Autoference/actions/runs/48183727712 https://github.com/BaryonOS/Autoference/actions/runs/48183727624 https://github.com/BaryonOS/Autoference/actions/runs/48183727755

#### L03.2 — Reviewed authorization and transport boundary

- State: waiting; mode: code; wave: 11; prerequisites: L03.1, L02.1, S03.2, C05.1.
- Deliver: Bind real client authorization to reviewed terms and transport policy, separate public metadata requests from research, verify server identity and revoke pending data safely.
- Accept when: Synthetic end-to-end refusal before approval and after withdrawal, including a withdrawal during a send; automatic, per-contribution and no transmission keep the same local functions; results can be inspected, exported and deleted locally; real endpoint configuration stays disabled until explicit pilot authorization.

### L04 — Integrated collective-guided local optimization (2 points; open)

#### L04.1 — Native optimization consumes declarative knowledge

- State: waiting; mode: code; wave: 8; prerequisites: L01.2, L01.3, L02.2, O04.3, O05.2.
- Deliver: Integrate compatible exact profiles, uncertain predictions and complementary proposals with protected local search; no remote execution or unsafe automatic promotion.
- Accept when: Closed loop fixture tests verify local guard, qualification, budget, independent exploration, stale/offline behavior and incumbent preservation.

#### L04.2 — Approved cross-system empirical benefit study

- State: waiting; mode: physical; wave: 13; prerequisites: L04.1, C06.2, O06.1, L03.2.
- Deliver: On independently authorized compatible reference systems compare collective-guided and local cold start under matched budgets and fixed quality/safety target.
- Accept when: Traceable empirical contributions, predeclared useful improvement in qualified discovery cost or attainment on at least one held-out supported class at matched budgets, and independent reproducible evaluation. Report all null/negative findings; if the predefined benefit is not demonstrated, retain the criterion open and review scope rather than claim success.

#### L04.3 — General research consumes collective knowledge

- State: waiting; mode: code; wave: 7; prerequisites: L01.3, L02.3, C07.2, W04.3, O07.3.
- Deliver: Connect existing native collective cache/claim/receipt mechanism to domain-neutral workload planner, exact compatible profile and conditional predictions; schedule only relevant generated tests within independently authorized resource/time limits.
- Accept when: Closed fixture integration shows cumulative domain knowledge, unique cell coverage, offline fallback, protected exploration and qualified incumbent preservation; no server-issued execution or actual user-behavior input.

## U — Orbitaal, onboarding and user experience (5 points)

Ownership: essential/frontend and presentation-only Tauri interfaces in coordination with native owners; shared Orbitaal tokens; no scientific policy in TypeScript.

### U01 — Bilingual native presentation foundation (1 points; accepted)

#### U01.1 — Orbitaal shell and local status

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain lightweight bilingual shell, device/preferences/knowledge views, keyboard and reduced-motion baseline.
- Accept when: Real Linux WebView IPC and locked TypeScript compile; no completed onboarding/accessibility claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/pull/38 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### U02 — User-first onboarding and model manager (1 points; open)

#### U02.1 — Guided goal and device onboarding

- State: done; mode: code; wave: 1; prerequisites: U01.1, H01.1.
- Deliver: Design native user task flow, save language/preferences, show detected/unknown states and next actionable step; prioritize plain language and safe defaults. Explain immediate local AI utility, transparent reciprocal research, general hardware/software research purpose and BaryonOS as eventual consumer without presenting future benefits as measured.
- Accept when: Keyboard/screen-reader semantic tests and screenshot checks across sizes; no automatic permission or execution from preferences.
- Evidence: https://github.com/BaryonOS/Autoference/pull/62 https://github.com/BaryonOS/Autoference/pull/99 https://github.com/BaryonOS/Autoference/actions/runs/48168681877 https://github.com/BaryonOS/Autoference/actions/runs/48182456847 https://github.com/BaryonOS/Autoference/actions/runs/48177787243 https://github.com/BaryonOS/Autoference/actions/runs/48177787320 https://github.com/BaryonOS/Autoference/actions/runs/48177787193 docs/development/track-u-handover.md tools/essential_native_onboarding_probe.py docs/progress/assessments/2026-12-08-U02.1-native-webview-onboarding.json

#### U02.2 — Model choice, transfer and recovery UI

- State: ready; mode: code; wave: 4; prerequisites: U02.1, M04.3, M06.1.
- Deliver: Connect verified model inventory, shortlist, explicit transfer preview, progress/cancel/resume, storage/location and error recovery; distinguish external from owned models.
- Accept when: End-to-end fixture UI tests for unavailable evidence, insufficient space, failed/resumed transfer, safe deletion and no misleading recommendation.

#### U02.3 — Verified recommendation onboarding integration

- State: waiting; mode: code; wave: 8; prerequisites: U02.2, M06.3.
- Deliver: Present verified and provisional candidates, explain tradeoffs and allow explicit model selection; connect local readiness without starting inference silently.
- Accept when: Native app task test from clean preferences through selected verified model, with actionable refusal and accurate provenance.

### U03 — Local AI and external application use (1 points; open)

#### U03.1 — Local chat and runtime status

- State: waiting; mode: code; wave: 5; prerequisites: U01.1, R03.1, R04.1.
- Deliver: Build minimal text chat UI with bounded streaming, cancellation, model/session selection, context/resource state and clear local execution status; no prompt contribution.
- Accept when: Fake backend tests for incremental tokens, cancel, errors, safe text rendering, no logging/sync of conversation content.

#### U03.2 — Native chat integration and optional local API

- State: waiting; mode: code; wave: 6; prerequisites: U03.1, R03.2, R04.2.
- Deliver: Connect guarded runtime; define explicitly enabled authenticated loopback API for other apps with request limits, locality and access controls; no default listener.
- Accept when: Native task and negative API tests, revoked token, remote binding refusal and controlled shutdown; physical chat supported only after R05.

### U04 — Optimization, participation and accessible support (2 points; open)

#### U04.1 — Optimization and research controls

- State: waiting; mode: code; wave: 7; prerequisites: U01.1, O04.2, L03.1.
- Deliver: Provide budget, pause/cancel, active versus experimental profile, uncertainty, reasons for refusal and exact contribution preview/withdrawal; keep advanced research detail optional. Distinguish private user AI activity from generated research tasks; expose authorized compute/energy/time budgets and cumulative contribution/eligibility status without tracking personal use. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Fixture task tests verify no activation from UI status, honest progress, persistent user preferences and clear error recovery.

#### U04.2 — End-to-end accessibility, usability and diagnostics

- State: waiting; mode: review; wave: 9; prerequisites: U04.1, U02.3, U03.2, O05.3, L04.1.
- Deliver: Unify Orbitaal tokens, remove duplicate manual IPC mapping where justified, test keyboard, screen reader, contrast, responsive layout and redacted diagnostic export; independent representative user task review.
- Accept when: Document native screenshots/task tests and human usability findings; a nontechnical user can install, choose, use and stop local AI; repair blockers.

#### U04.3 — General research participation and control UI

- State: waiting; mode: code; wave: 8; prerequisites: U04.1, W04.3, L04.3.
- Deliver: Present generated domains, approved resource/time limits, meaningful coverage, active versus experimental policy, contribution eligibility/withdrawal and fallback. Keep ordinary users free from technical parameters; distinguish research from private local AI. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Native task and accessibility tests show clear authorization, stop/withdrawal, no invented progress, no personal usage recording and appropriate no-novel-work behavior.

## S — Security, privacy and governance (7 points)

Ownership: Threat model, data minimization, security checks and documented legal/ethical/rights decisions; code implementation may proceed offline; no unilateral production authorization.

### S01 — Threat model and privacy-by-design controls (2 points; open)

#### S01.1 — Threat and data-purpose inventory

- State: done; mode: code; wave: 1; prerequisites: F02.1, C01.1.
- Deliver: Review native IPC/runtime/file ownership, update chain, external services, abuse/poisoning, rare hardware fingerprinting and data flows; specify prohibited fields and trust boundaries.
- Accept when: Source-linked threat model, minimization matrix, residual risks and owners; no device ID, user behavior, prompts or raw private paths.
- Evidence: https://github.com/BaryonOS/Autoference/pull/61 https://github.com/BaryonOS/Autoference/commit/292d9323d0ea5fc4c71fef1196e90fc3576fbe5e https://github.com/BaryonOS/Autoference/blob/292d9323d0ea5fc4c71fef1196e90fc3576fbe5e/docs/architecture/security-threat-and-data-inventory.md https://github.com/BaryonOS/Autoference/actions/runs/48165341766 https://github.com/BaryonOS/Autoference/actions/runs/48165341925 https://github.com/BaryonOS/Autoference/actions/runs/48165341884 https://github.com/BaryonOS/Autoference/actions/runs/48166211733 https://github.com/BaryonOS/Autoference/actions/runs/48166211736 https://github.com/BaryonOS/Autoference/actions/runs/48166211561

#### S01.2 — Privacy projection and withdrawal policy

- State: waiting; mode: code; wave: 2; prerequisites: S01.1, C02.1.
- Deliver: Define field-level allowlist, re-identification and aggregation tests, retention/deletion/withdrawal semantics, IP/log handling and local-only diagnostics.
- Accept when: Reviewed synthetic privacy tests with rare combinations, no hidden analytics, no false anonymity claims; unresolved policy explicitly blocks production.

#### S01.3 — General workload and adaptive-controller trust model

- State: done; mode: code; wave: 2; prerequisites: S01.1, W01.1.
- Deliver: Assess generated workload correctness, non-AI payload minimization, transient technical signals, policy actuation and controller overhead, OS privilege boundary, safe overrides, critical-service protection and rare-profile re-identification. Prohibit actual application history and arbitrary kernel/hardware control. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Threat model maps each domain to authorized owned resources, technical signals, blocked parameters and independent enforcement; no research use of personal traces.
- Evidence: https://github.com/BaryonOS/Autoference/pull/186 https://github.com/BaryonOS/Autoference/pull/252 docs/architecture/security-general-workload-trust-model.md docs/architecture/security-workload-review-inventory.json https://github.com/BaryonOS/Autoference/actions/runs/52938378344

### S02 — Secure development and independent technical review (2 points; open)

#### S02.1 — Language-complete static and dependency controls

- State: done; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Extend existing security checks to Rust, TypeScript and JavaScript with supported CodeQL or equivalent tooling, lock/SBOM/license and fuzzing strategy; keep existing Python/Actions checks.
- Accept when: Current CI evidence per language, dependency audit and negative test coverage; no unsupported CodeQL language assumption or invented scan result.
- Evidence: https://github.com/BaryonOS/Autoference/pull/66 https://github.com/BaryonOS/Autoference/pull/70 https://github.com/BaryonOS/Autoference/pull/94 https://github.com/BaryonOS/Autoference/commit/1839889538b8186f509bb68b6f8336192849241c https://github.com/BaryonOS/Autoference/actions/runs/48170040844 https://github.com/BaryonOS/Autoference/actions/runs/48167244199 https://github.com/BaryonOS/Autoference/actions/runs/48172948281 https://github.com/BaryonOS/Autoference/actions/runs/48172948676 https://github.com/BaryonOS/Autoference/actions/runs/48174426064 https://github.com/BaryonOS/Autoference/actions/runs/48174425947 https://github.com/BaryonOS/Autoference/actions/runs/48174426112

#### S02.2 — Independent technical security and safety audit

- State: waiting; mode: review; wave: 9; prerequisites: S02.1, R05.2, M04.3, C05.2, L04.1.
- Deliver: Review runtime/IPC isolation, parser/filesystem attacks, supply chain, hosted/client auth, abuse, secrets and rollback; scope independent human review and targeted adversarial tests.
- Accept when: Resolve critical/high findings or explicitly reviewed residual risk before release; automated review does not substitute for independent review.

#### S02.3 — Independent general research and portable controller review

- State: waiting; mode: review; wave: 8; prerequisites: S01.3, S02.1, W06.3, W03.2, L02.3.
- Deliver: Review domain-neutral runner, workload generators, transition actuator, portable snapshot consumer and general contribution boundary; least privilege, safety, correctness/security invariants, user overrides, privacy and attack recovery. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.
- Accept when: Independent scoped review, resolved release-blocking findings and documented platform-specific residual risks before live general-domain activation; no native BaryonOS acceptance implied.

### S03 — Rights-cleared participation and legal/ethical release approval (2 points; open)

#### S03.1 — Documented terms, licensing and research assessment

- State: waiting; mode: review; wave: 3; prerequisites: S01.2.
- Deliver: Document a proportionate legal, privacy, ethical and rights assessment, based on primary law and official guidance, of ADR-011/CR-001, reciprocal participation, lawful basis, withdrawal, source-available licensing and existing MIT rights; verify compute service terms. Assess transparent reciprocal utility, eligible contribution under separate informed authorization (automatic, per contribution or none), no forced quotas or redundant work, fair treatment of rare/resource-limited hardware and additional purpose scope of general workload research.
- Accept when: Record review outcomes and required changes; preserve original rights, no coercive quotas, no activation or restrictions from draft documents.

#### S03.2 — Explicit maintainer approval and policy version

- State: waiting; mode: review; wave: 10; prerequisites: S03.1, S02.2, L03.1.
- Deliver: Resolve review conditions, record reviewed versioned terms, approved purposes, roles, data/retention policy, cost boundary and permitted pilot scope; distinguish operational approval from code merge.
- Accept when: Documented assessment outcomes and explicit maintainer authorization recorded without private data; block production if unresolved; no consent inferred from repository visibility.

#### S03.3 — General-domain purpose and activation approval

- State: waiting; mode: review; wave: 11; prerequisites: S03.2, S02.3, S01.3.
- Deliver: Verify general-domain payload/purpose, participant disclosure and independent safety review and documented privacy/legal/ethical assessment; obtain explicit maintainer approval for the specific expanded pilot. Do not silently extend AI-only authorization.
- Accept when: Versioned approved scope and independent review, renewed authorization where necessary, withdrawal and local fallback verified; block operation if unresolved.

### S04 — Operational security and incident readiness (1 points; open)

#### S04.1 — Service security and release trust controls

- State: waiting; mode: code; wave: 5; prerequisites: S01.2, C05.1, S02.1.
- Deliver: Define least-privilege cloud and CI identities, signing-key rotation, secrets, logging/retention, quotas, backup/restore and incident/kill-switch procedures.
- Accept when: Staging security configuration and fail-closed tests; real cloud verification before activation; no secret values committed.

#### S04.2 — Release threat closure and incident exercise

- State: waiting; mode: review; wave: 14; prerequisites: S04.1, S03.2, C06.3, P02.2.
- Deliver: Verify approved live security posture, release/update revocation, response to poisoning and key compromise, withdrawal and recovery with independent review.
- Accept when: Recorded incident exercise and verified controls; explicit supported scope and unresolved risks, no blanket security claim.

## P — Platform support, packages and maintainable releases (4 points)

Ownership: Packaging, release builds, update chain, platform evidence matrix and maintenance; platform native safety requires R/H coordination; no store publication or paid account without approval.

### P01 — Unsigned development package baseline (1 points; accepted)

#### P01.1 — Desktop development bundle verification

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain Debian/MSI/macOS app development packages and Linux extracted-window smoke.
- Accept when: Existing package workflows passed; no signed release, Windows/macOS installation or physical runtime claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/34 https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/actions/runs/48126373692 https://github.com/BaryonOS/Autoference/actions/runs/48152008962

### P02 — Signed reference desktop release and update recovery (1 points; open)

#### P02.1 — Reproducible release and installation pipeline

- State: in progress; mode: code; wave: 1; prerequisites: P01.1.
- Deliver: Add pinned reproducible builds, SBOM, checksums, signed artifacts, least-privilege installation, update trust/rollback and package-affecting CI coverage; keep test releases distinct.
- Accept when: Software tests for corrupted/signature/replayed updates and install/uninstall preservation; no credentials or public release until approval.

#### P02.2 — Reference platform installation and maintenance acceptance

- State: waiting; mode: physical; wave: 9; prerequisites: P02.1, R05.2, O05.3, U02.3, U03.2.
- Deliver: On clean approved Linux reference environment install, start, update, rollback, recover and uninstall actual packaged app, measure settled idle overhead and real task cost.
- Accept when: Physical installed-package evidence, no Python dependency, supported runtime/device scope, redacted support/known-issues guide and approved signing workflow.

#### P02.3 — Approved official reference release and maintenance

- State: waiting; mode: activation; wave: 15; prerequisites: P02.2, L04.2, U04.2, S04.2.
- Deliver: Prepare versioned rights-cleared official application distribution, signed release artifacts, source/terms, support and security reporting, update/revocation policy and reproducible release evidence. Publish only within the reviewed supported scope after explicit maintainer approval.
- Accept when: Approved release and update trust chain independently verified, actual installable artifacts and rollback path, documented collective participation and tested operational service; no unapproved store, paid account or external publication.

### P03 — Windows, macOS and desktop architecture support (1 points; open)

#### P03.1 — Windows native safety and lifecycle adapter

- State: in progress; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Implement Windows-specific verified owned-process/Job Object-equivalent limits, telemetry, GPU backend and MSI lifecycle; coordinate shared runtime contract with R. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Fake and native software tests of ownership, permission, resource and cleanup failures; no physical support claim. Reject system-wide persistent optimizer functionality.

#### P03.2 — Windows x86-64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.1, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Windows x86-64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Test the actual MSI and supported device matrix. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient. Reject system-wide persistent optimizer functionality.

#### P03.3 — Windows ARM64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.1, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Windows ARM64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Do not infer ARM support from x86 or emulation. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient. Reject system-wide persistent optimizer functionality.

#### P03.4 — macOS native safety and lifecycle adapter

- State: ready; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Implement reviewed macOS owned-process and resource/lifecycle enforcement, unified-memory admission and packaging/update integration; document unavailable mechanisms. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Native software and negative tests distinguish limits from monitoring; no physical support claim. Reject system-wide persistent optimizer functionality.

#### P03.5 — macOS Intel acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.4, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized macOS Intel hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Verify the actual signed distribution path when separately authorized. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient. Reject system-wide persistent optimizer functionality.

#### P03.6 — macOS Apple Silicon acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.4, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized macOS Apple Silicon hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Validate unified memory and supported Metal/runtime path independently. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient. Reject system-wide persistent optimizer functionality.

#### P03.7 — Linux ARM64 adapter and package

- State: in progress; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Resolve architecture-specific runtime packaging, topology, backend and Linux resource enforcement for ARM64; reuse portable contracts rather than fork. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Target builds and software tests; explicitly refuse unsupported instructions or accelerator paths. Reject system-wide persistent optimizer functionality.

#### P03.8 — Linux ARM64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.7, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Linux ARM64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Validate actual target package and independent enforcement. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient. Reject system-wide persistent optimizer functionality.

### P04 — Mobile and ChromeOS support boundaries (1 points; open)

#### P04.1 — Android native adapter

- State: waiting; mode: code; wave: 2; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement Android native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope. Reject system-wide persistent optimizer functionality.

#### P04.2 — Android device acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.1, R03.2, O05.2.
- Deliver: On authorized Android target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation. Reject system-wide persistent optimizer functionality.

#### P04.3 — iOS and iPadOS native adapter

- State: waiting; mode: code; wave: 2; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement iOS/iPadOS native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope. Reject system-wide persistent optimizer functionality.

#### P04.4 — iPhone acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.3, R03.2, O05.2.
- Deliver: On authorized iOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation. Reject system-wide persistent optimizer functionality.

#### P04.5 — iPad acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.3, R03.2, O05.2.
- Deliver: On authorized iPadOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation. Reject system-wide persistent optimizer functionality.

#### P04.6 — ChromeOS supported route

- State: waiting; mode: code; wave: 2; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement ChromeOS Android/Linux native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope. Reject system-wide persistent optimizer functionality.

#### P04.7 — ChromeOS device acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.6, R03.2, O05.2.
- Deliver: On authorized ChromeOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope. Optimization on these platforms is limited to local AI and controlled research; no persistent third-party OS adaptive system configuration.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation. Reject system-wide persistent optimizer functionality.

## W — General research engine, generated workloads and adaptive policy (18 points)

Ownership: Domain-neutral workload/policy orchestration, generated scenarios, controller evaluation, portable BaryonOS interface and conformance harness. Reuse F/H/R/O/C/L contracts and mechanisms; no competing implementations or BaryonOS repository changes. Adaptive-policy experiments use controlled scenarios and owned workloads or explicitly supported, authorized, temporary reversible settings; only BaryonOS owns persistent system-wide adaptation.

### W01 — Autonomous generated workload core (2 points; open)

#### W01.1 — General workload registry and scenario grammar

- State: done; mode: code; wave: 1; prerequisites: F02.1, H01.1.
- Deliver: Define a domain-extensible versioned workload registry with deterministic seeds, generated inputs, phase/dependency graphs, locality, intensity, concurrency, arrival patterns, correctness checks and applicable metrics. AI is one registered domain, not the common envelope. Coordinate F/O/R/H/C without replacing existing AI implementation.
- Accept when: Fixtures show inference and model-less generated workload definitions, deterministic work rather than generated performance numbers, explicit bare-metal/VM/fixture distinction and no actual user activity.
- Evidence: docs/progress/assessments/2026-12-17-W01.1-register-reconciliation.json docs/progress/assessments/2026-12-09-W01.1-registry-acceptance-proposal.json docs/progress/assessments/2026-12-08-W01.1-protected-integration.json https://github.com/BaryonOS/Autoference/pull/65 https://github.com/BaryonOS/Autoference/pull/131 https://github.com/BaryonOS/Autoference/actions/runs/48184824821 https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/native/core/src/workload.rs https://github.com/BaryonOS/Autoference/actions/runs/50131536866

#### W01.2 — Guarded initial physical workload research

- State: waiting; mode: physical; wave: 6; prerequisites: W01.1, H04.1, R02.4, W04.2, W04.3.
- Deliver: On explicitly authorized reference hardware, run initial generated CPU/cache/memory, wakeup/IPC and responsiveness probes through the shared supervisor and common scientific store. Physical workload authorization is independent from AI inference acceptance.
- Accept when: Actual generated-workload measurements with repeatability, resource/thermal limits, valid output, interference detection, negative outcomes and restoration; no requirement to run AI or record personal activities.

### W02 — Mixed-load and adaptive policy validation (2 points; open)

#### W02.1 — Mixed workload and scheduling policies

- State: waiting; mode: code; wave: 5; prerequisites: W01.1, W04.2, O07.1, R02.1.
- Deliver: Compose simultaneous and transitioning generated workloads with independently parameterized intensities, working sets, arrivals, resource contention, idle/bursty phases and foreground/background deadlines. Controlled inputs, not observation of users. Compare isolated versus mixed contexts and prevent hidden scenario schedule leakage.
- Accept when: Deterministic software fixtures verify overlap, transitions, contention, phase timing, correctness, bounded budgets and no forced mutually exclusive modes.

#### W02.2 — Expanded domain evidence

- State: waiting; mode: physical; wave: 8; prerequisites: W02.1, W01.2, W05.4, H04.2.
- Deliver: Evaluate generated isolated and mixed scenarios, including AI with gaming/graphics (requires separately verified AI adapter), compilation with interactive office/browser work, idle-to-active and memory/thermal pressure transitions; collect valid measurements and coverage gaps. Non-AI scenarios may run first.
- Accept when: Authorized physical evidence distinguishes transient/sustained effects and native/host proxies; measures tail latency, deadline misses, throughput, fairness, energy where available, and representativeness. Unsupported combinations remain open.

### W03 — Portable predictive consumer contract (2 points; open)

#### W03.1 — Portable declarative prediction and policy contract

- State: waiting; mode: code; wave: 3; prerequisites: W01.1, C02.1, L01.1, W04.1.
- Deliver: Define compact versioned portable contract for typed hardware/component capabilities, technical workload requirements, compatible profiles, conditional predictions, uncertainty, validity and revocation. Include safe policy parameter IDs and bounded values, not commands or kernel authority; no LLM/cloud requirement.
- Accept when: Cross-language fixtures reject foreign domains, unsupported IDs, out-of-bounds values, stale snapshots, incompatible environments and arbitrary executable content; no native BaryonOS implementation.

#### W03.2 — Offline lightweight snapshot reference consumer

- State: waiting; mode: code; wave: 5; prerequisites: W03.1, C05.1.
- Deliver: Implement bounded portable Rust reference consumer for verified versioned knowledge snapshots or compact declarative predictors, with local-only applicability, uncertainty/abstention, revocation history and known-safe fallback. Return declarative decisions only; do not control third-party OS settings or services.
- Accept when: Conformance tests cover no network, unknown hardware, corrupt/expired/revoked snapshots, version drift and limited resources; measure bounded CPU/memory/time overhead.

#### W03.3 — BaryonOS-exclusive authority mapping

- State: waiting; mode: review; wave: 4; prerequisites: W03.1, W06.1.
- Deliver: Specify future BaryonOS installation/first-boot/runtime mappings for scheduler/core selection, task priorities, memory/locality/cache, GPU, storage/I/O, IPC/batching, rendering/frame pacing, services, thermal/power, local AI and supported security capabilities. Define native capabilities, local enforcement, safe bounds and independent per-domain validation. No OS implementation in Autoference.
- Accept when: Source-linked conformance and negative cases; protect security/data integrity, accessibility and essential services; host/VM evidence never certifies BaryonOS policy.

### W04 — Domain-neutral autonomous research core and experiment coverage (2 points; open)

#### W04.1 — Common experiment identity and metric contracts

- State: in progress; mode: code; wave: 2; prerequisites: W01.1, F02.1.
- Deliver: Define domain/workload-generator/scenario version, phase graph, effective seed/replicate plan, active parameters/policy, execution environment, metric/objective and qualification identities. Explicitly separate model-specific inference context from the general envelope and inactive/neutral parameters.
- Accept when: Shared vectors show stable equivalent keys, domain distinction, version changes, correct units, transition identity, no device identifier or fabricated model context.

#### W04.2 — Reusable bounded generated-workload executor

- State: waiting; mode: code; wave: 4; prerequisites: W04.1, R02.2.
- Deliver: Implement portable scenario executor and adapter boundary using independent supervisor, resource envelopes, deterministic generation, owned process/state, deadlines, cancellation, checked outputs and cleanup. No general host tuning authority.
- Accept when: Fake and bounded native software workloads verify determinism, output correctness, ownership, interruption, contamination, time/memory limits, missing telemetry and cleanup.

#### W04.3 — Domain-aware autonomous planning and cumulative research

- State: waiting; mode: code; wave: 5; prerequisites: W04.2, O07.1, O07.2.
- Deliver: Integrate common selection and scientific store with workload registry: parameter-to-domain applicability, relevant tests only, justified repeats, protected exploration, budgets, prior compatible evidence, negative outcomes and per-domain incumbent. Reuse O/R/H mechanisms.
- Accept when: Closed local fixture campaign restarts from compatible knowledge, avoids duplicate cells, retains qualified incumbent and negative evidence, skips unrelated tests, rejects unsafe candidates and respects stop/withdrawal.

### W05 — Representative generated workload families (3 points; open)

#### W05.1 — Office, browser-like and development scenarios

- State: done; mode: code; wave: 2; prerequisites: W01.1.
- Deliver: Implement deterministic generated document-layout/productivity, browser-like compute/layout/image decode and compilation/linking scenarios with checked work units, latency and resource metrics. Use owned/licensed inputs, no personal documents/history.
- Accept when: Software tests show repeatable inputs, checked outputs, bounded intensity/concurrency and no actual user applications or data; label headless proxies.
- Evidence: docs/progress/assessments/2026-12-17-W05.1-register-reconciliation.json docs/progress/assessments/2026-12-09-W05.1-productivity-acceptance-proposal.json docs/progress/assessments/2026-12-08-W05.1-protected-integration.json https://github.com/BaryonOS/Autoference/pull/131 https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/native/core/src/workload/productivity.rs https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/native/core/src/workload/identity.rs https://github.com/BaryonOS/Autoference/actions/runs/50131536866

#### W05.2 — Gaming, graphics and media scenarios

- State: done; mode: code; wave: 2; prerequisites: W01.1.
- Deliver: Implement supported generated frame-paced rendering, gaming-like simulation/asset streaming, audio deadlines and video/media encode/decode or processing primitives. Use licensed/synthetic media and explicit native/backend capabilities.
- Accept when: Deterministic scenarios and fixture tests for frame pacing, dropped deadlines, correct outputs and unsupported GPU/media paths; no games or personal media observed.
- Evidence: docs/progress/assessments/2026-12-17-W05.2-register-reconciliation.json docs/progress/assessments/2026-12-09-W05.2-media-acceptance-proposal.json docs/progress/assessments/2026-12-08-W05.2-protected-integration.json https://github.com/BaryonOS/Autoference/pull/131 https://github.com/BaryonOS/Autoference/blob/31dcc4e01dd7ff5dcef51dce143b8cfb42f9ddaf/native/core/src/workload/media.rs https://github.com/BaryonOS/Autoference/actions/runs/50131536866

#### W05.3 — Storage, networking, IPC and idle/background scenarios

- State: in progress; mode: code; wave: 2; prerequisites: W01.1.
- Deliver: Implement owned scratch-file/storage and I/O, bounded local networking/IPC/scheduling, idle/background, CPU/cache/memory and sustained power/thermal scenario primitives; reuse H probes.
- Accept when: Deterministic correctness and bounds, no real user files, public network dependency or collection of unrelated processes; cleanup and unsupported metrics tested.

#### W05.4 — Reference physical workload family coverage

- State: waiting; mode: physical; wave: 7; prerequisites: W05.1, W05.2, W05.3, W04.3, W01.2.
- Deliver: Execute supported workload families on authorized reference hardware and compare with separately designed rights-cleared reference workloads. Measure responsiveness, throughput, correctness, latency tails, energy/thermal where available; record proxy-only cases.
- Accept when: Per-family reproducible physical evidence, known coverage and missing capabilities, independent repetitions, privacy and resource safety. Unverified families remain open.

### W06 — Controlled adaptive-policy and transition research (3 points; open)

#### W06.1 — Experimental policy parameter and authority registry

- State: waiting; mode: code; wave: 3; prerequisites: W04.1, R02.1.
- Deliver: Define typed policy dimensions: detection intervals, thresholds, hysteresis, residence times, step bounds, resource reserves, scheduling hypotheses, switch/settling cost and rollback. Separate policy hypotheses from supported experimental actuators. On third-party OSs permit only owned workload controls or explicitly authorized supported temporary reversible settings; deny persistent/system-wide control, scheduler replacement, service management, firmware/privileged changes and security weakening.
- Accept when: Fixtures reject unknown/unbounded/privileged/persistent settings and verify capability checks, independent authorization, time scope and explicit restoration. Research definitions do not confer OS authority.

#### W06.2 — Adaptive-policy experiment harness

- State: waiting; mode: code; wave: 6; prerequisites: W06.1, W02.1, O07.1.
- Deliver: Compare static safe baselines, fixed policies, rules and predictive candidate policies using controlled generated workload transitions and overlapping phases. Evaluate candidate controller policies within the experimental harness only, without persistent third-party OS control or hidden future-schedule access.
- Accept when: Deterministic comparisons, policy version identity, latency/throughput/correctness/cost accounting and independent supervisor veto; no observation of actual user activity.

#### W06.3 — Independent experiment actuation and restoration

- State: waiting; mode: code; wave: 7; prerequisites: W06.2, R02.2.
- Deliver: Implement minimal bounded temporary supported experiment actuators with transaction, recovery journal, independent stop and restoration. Prefer owned-process controls; if a platform setting cannot be safely authorized, bounded and restored, do not change it. No third-party system optimizer, persistent service management or scheduler replacement.
- Accept when: Fault tests verify unauthorized/persistent/unsupported mutations refused; crash, expiry and cancellation restore supported experiment changes; protect unrelated processes, essential services, data integrity and security.

#### W06.4 — Physical adaptive-policy comparison

- State: waiting; mode: physical; wave: 9; prerequisites: W06.3, W02.2, R02.4.
- Deliver: With separate approval, compare fixed/rule/predictive experimental policies over generated workload transitions; measure detection, settling, switching cost, oscillation, fairness, deadlines, tail latency, throughput, energy, correctness and controller overhead.
- Accept when: Source-bound repeated controlled physical evidence, held-out transitions, prespecified margins, restoration and safety proof. No claims of native BaryonOS behavior or third-party OS-wide optimization.

### W07 — Component effects, interaction coverage and research validity (2 points; open)

#### W07.1 — Parameter applicability and controlled study design

- State: in progress; mode: code; wave: 2; prerequisites: W01.1, F02.1.
- Deliver: Define typed applicability map linking component, parameter, domain, workload and safety requirements; specify GR-P1 controlled factorial/blocked designs, confounders, repeats and costs. Preserve independent exploration.
- Accept when: Fixtures distinguish relevant vs irrelevant tests, isolated effects vs interactions and incompatible evidence; prospective analysis/margin rules before physical confirmation.

#### W07.2 — Conditional effects and controlled interaction analysis

- State: waiting; mode: code; wave: 6; prerequisites: W07.1, O07.3, C07.2.
- Deliver: Derive effect direction/magnitude/units/uncertainty, conditional applicability, bottlenecks, parameter/component interactions and reversals from eligible domain-scoped evidence; distinguish association, controlled effect and hypothesis.
- Accept when: Reference statistical vectors, conflicting and negative observations, missing-data and confounding cases; no causal claim unsupported by controlled evidence.

#### W07.3 — Physical general research and transfer evaluation

- State: waiting; mode: physical; wave: 10; prerequisites: W07.2, W05.4, H04.2, W06.4.
- Deliver: Conduct authorized matched-budget component and domain-selection studies, held-out workload and hardware-class comparison, including rare/older hardware where available. Use GR-P1 and independently reviewed prospective analysis.
- Accept when: Reproducible physical observations, uncertainty, practical margins, effect/interaction evidence, coverage and null/negative findings. No universal extrapolation or invented proof.

### W08 — Portable BaryonOS consumer conformance and handoff (2 points; open)

#### W08.1 — Installation/runtime lifecycle reference scenarios

- State: waiting; mode: code; wave: 6; prerequisites: W03.2, W03.3.
- Deliver: Define and exercise declarative consumer decisions in a mock/reference harness for installation/first boot, idle/interactive/mixed workloads, hardware replacement, driver/firmware/OS updates, resource pressure, user override, failed change and recovery. No third-party OS-wide actuation.
- Accept when: Fixtures verify safe initial/fallback policy, compatibility and invalidation on change, bounded decision, refusal and rollback contract; actual native BaryonOS enforcement remains separate.

#### W08.2 — Independent portable interface and overhead evidence

- State: waiting; mode: review; wave: 11; prerequisites: W08.1, W06.4, W07.3, C07.3, S02.3.
- Deliver: Validate portable snapshot/consumer semantics and performance overhead with actual reference harness measurements; publish explicit BaryonOS-native capability and per-domain acceptance handoff requirements. Separate hardware evidence from host OS-specific effects.
- Accept when: Independent conformance review, measured bounded CPU/memory/time cost, offline and unknown-hardware tests, failure/recovery cases, documented native BaryonOS proof obligations; no claim of OS implementation.
