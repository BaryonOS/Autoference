# Autoference — execution roadmap

Generated from [progress.json](progress.json). Do not edit this view directly. See [PROGRESS.md](PROGRESS.md) and [specialist workflow](roadmap/WORKFLOW.md). The existing [research roadmap](../ROADMAP.md), [AGENTS.md](../AGENTS.md), ADRs and Essential handover remain binding.

Fixed 100 weighted acceptance points for the intended Autoference Essential application, collective research service, supported platform targets and portable generated-workload interface. Not elapsed effort, security score or proof of universal speedup. Actual BaryonOS OS integration is a separate project; 100 points does not claim it.

## Chronological dependency waves

Wave numbers are the longest prerequisite chain, not dates, effort or an obligation to finish the entire previous wave. A task may start when its own prerequisites are merged and verified; independent work may proceed in parallel. Review, physical and activation tasks require the applicable independent evidence/authorization.

| Wave | Task IDs |
|---:|---|
| 0 | F01.1, F02.1, F03.1, H01.1, M01.1, M02.1, M03.1, O01.1, C01.1, U01.1, P01.1 |
| 1 | F04.1, F04.2, H02.1, H02.2, H05.1, M04.1, M06.1, R01.1, O02.1, O03.2, C02.1, L01.1, U02.1, S01.1, S02.1, P02.1, W01.1 |
| 2 | F04.3, H03.1, M04.2, R01.2, R02.1, R06.1, O02.2, C02.2, C03.1, C04.1, L03.1, S01.2, W03.1 |
| 3 | H03.2, H04.1, M04.3, R02.2, R03.1, O05.1, C03.2, C04.2, L01.2, S03.1, P04.1, P04.3, P04.6 |
| 4 | M05.1, M06.2, R02.3, R04.1, O03.1, C04.3, C05.1, U02.2, P03.1, P03.4, P03.7 |
| 5 | R03.2, R04.2, O04.1, C05.2, L01.3, L02.1, U03.1, S04.1 |
| 6 | R05.1, O04.2, O05.2, L02.2, U03.2 |
| 7 | H04.2, M06.3, R05.2, O03.3, O04.3, U04.1, P03.2, P03.3, P03.5, P03.6, P03.8, P04.2, P04.4, P04.5, P04.7, W02.1 |
| 8 | R06.2, O05.3, L04.1, U02.3, W01.2 |
| 9 | O06.1, U04.2, S02.2, P02.2, W02.2 |
| 10 | O06.2, S03.2 |
| 11 | C06.1, L03.2 |
| 12 | C06.2 |
| 13 | C06.3, L04.2 |
| 14 | S04.2 |
| 15 | P02.3 |

## Specialist work packages

Each task is a bounded delivery assignment. A gate earns its full points only after every task and its required evidence are independently accepted by the central integration owner. One owner per task; do not duplicate open PRs.

## F — Foundation, contracts and integration (7 points)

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

### F04 — Parallel delivery and reproducible integration (2 points; open)

#### F04.1 — Acceptance register and specialist coordination

- State: in progress; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Integrate the fixed rubric, task DAG, generated views and per-task assessments; define central acceptance ownership and preserve handover files.
- Accept when: Progress checker verifies IDs, weights, dependencies, evidence references, generated views and assessment format; no accepted points for partial work.
- Evidence: https://github.com/BaryonOS/Autoference/pull/47

#### F04.2 — Remove CI policy drift

- State: ready; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Reconcile packaging and collective path filters with automatic merge admission, including renamed files; maintain one authoritative policy or consistency tests.
- Accept when: Tests catch workflow/controller filter and required-job divergence; actual current-head and merge-group checks still enforce protection.

#### F04.3 — Repository integration and recovery workflow

- State: waiting; mode: review; wave: 2; prerequisites: F04.1, F04.2.
- Deliver: Document and test exact-head checks, queue holds, retries, conflict handling and trusted-main queue-token scope; review dual Rust lockfile and contract generation options without sacrificing portability.
- Accept when: Authorized dry run and one real protected enqueue with downstream checks; demonstrate no bypass and no duplicate controller; record remaining manual gates.

## H — Hardware and resource characterization (9 points)

Ownership: native/core hardware/discovery and platform-specific probes; provide read-only capabilities and measured resource envelopes to R, M and O; never start inference.

### H01 — Bounded desktop inventory (2 points; accepted)

#### H01.1 — CPU, RAM and GPU inventory

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain aggregate native inventory and separation of static capabilities from transient resources.
- Accept when: Bounded desktop inventory and unavailable states tested; no device identifier or admission claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/actions/runs/48154113585 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/native/core/src/hardware.rs

### H02 — Execution topology and backend mapping (2 points; open)

#### H02.1 — CPU and memory topology

- State: ready; mode: code; wave: 1; prerequisites: H01.1.
- Deliver: Add CPU ISA, physical/core/cache/NUMA/CCD or heterogeneous-core topology and supported memory information; report unknown rather than guess.
- Accept when: Fixtures for homogeneous, heterogeneous and NUMA CPUs; physical evidence distinguishes observed topology from inference; privacy projection excludes serials.

#### H02.2 — Accelerator topology and runtime capability mapping

- State: ready; mode: code; wave: 1; prerequisites: H01.1.
- Deliver: Map GPU/iGPU/NPU vendor and architecture, dedicated/unified memory, supported backends, driver/runtime versions, PCIe/link characteristics and multi-device placement constraints.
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

- State: waiting; mode: physical; wave: 7; prerequisites: H04.1, R05.1.
- Deliver: Measure bandwidth, latency, throughput and power where available on authorized reference hardware; derive minimized transferable component features.
- Accept when: Repeatable physical measurements, uncertainty and unavailable signals recorded; verify no identifying fingerprints are exported.

### H05 — Discover non-default local AI installations (1 points; open)

#### H05.1 — Safe custom discovery and stale inventory recovery

- State: ready; mode: code; wave: 1; prerequisites: H01.1, M01.1.
- Deliver: Support bounded native user-approved model roots, runtime paths and loopback endpoints; distinguish installed, reachable and verified; do not follow arbitrary private trees.
- Accept when: Test custom directories/ports, missing or malicious responses, symlink boundaries, remote proxies and stale cache invalidation.

## M — Model advice and model management (10 points)

Ownership: native/models plus model metadata/identity and app-owned storage interfaces; coordinate file ownership with R and UI with U; no execution or scientific qualification authority.

### M01 — Local model metadata and content inspection foundation (2 points; accepted)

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

### M03 — Verified staging and durable journal foundation (2 points; accepted)

#### M03.1 — Pinned staging and resume primitives

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain exact manifest/part digests, bounded prefix readback and app-owned SQLite generation-checked checkpoint journal.
- Accept when: Synthetic staging and journal tests for cancellation, corruption, resume, stale writer and nondestructive discard; not installed-model evidence.
- Evidence: https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/pull/45 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### M04 — Actual model transfer and durable recovery (2 points; open)

#### M04.1 — Private file ownership and journal binding

- State: ready; mode: code; wave: 1; prerequisites: M03.1.
- Deliver: Acquire exclusive app-owned quarantine paths using OS-safe file semantics; bind verified prefix checkpoints to the journal and reconcile crashes without touching external assets.
- Accept when: Concurrent/resume/crash tests cover stale physical writers, symlink/reparse attacks, file locks, full disk, and fail-closed mismatched prefixes.

#### M04.2 — Pinned artifact transfer

- State: waiting; mode: code; wave: 2; prerequisites: M02.1, M04.1.
- Deliver: Implement approved provider download with bounded redirects to verified hosts, exact revision/digest/range, cancellation, backpressure and quota checks; separate public metadata from transfer.
- Accept when: Local TLS/range/redirect tests and approved real public small-model transfer verify integrity and resumability; no arbitrary execution or private credentials in logs.

#### M04.3 — Atomic publication and install recovery

- State: waiting; mode: code; wave: 3; prerequisites: M04.2, M01.1.
- Deliver: Verify complete ordered shards, model content identity and storage; atomically publish app-owned model and recover interrupted publication.
- Accept when: Fault injection before/after rename and DB commit, corrupted parts and missing shards; an incomplete artifact is never visible as installed.

### M05 — Owned model lifecycle and reuse (1 points; open)

#### M05.1 — Reuse, import, placement and removal

- State: waiting; mode: code; wave: 4; prerequisites: M04.3, H05.1.
- Deliver: Provide content-based deduplication, user-selected storage, import/reuse of existing models, ownership classification, license/provenance display and safe removal.
- Accept when: Test same content at multiple paths, external/borrowed assets, in-use models, storage migration and non-destructive rollback; never delete externally owned assets.

### M06 — Usable evidence-based model advisor (2 points; open)

#### M06.1 — Cold-start shortlist and catalogue coverage

- State: ready; mode: code; wave: 1; prerequisites: M02.1, H01.1.
- Deliver: Extend bounded local/public catalogue selection and normalize task, language, modality, representation, storage, license and context; distinguish plausible, verified and incompatible.
- Accept when: Fixture and UX contract tests handle no matching evidence, ambiguous choices and unknown compatibility; hypotheses never authorize execution.

#### M06.2 — Runtime and memory compatibility evidence

- State: waiting; mode: code; wave: 4; prerequisites: M06.1, H03.2, R01.1.
- Deliver: Produce trusted native candidate evidence from actual model identity, runtime capabilities and live envelope; compare installed reuse with better alternatives.
- Accept when: Negative tests reject invalid provenance, impossible memory, unsupported model/runtime and unverified renderer assertions.

#### M06.3 — Qualified recommendation and decision explanation

- State: waiting; mode: code; wave: 7; prerequisites: M06.2, O03.2, R05.1.
- Deliver: Connect existing conservative advisor to real evidence and quality rubrics; show uncertainty, resource cost and reasons for abstaining; expose compatible alternatives.
- Accept when: Actual authorized reference workload confirms model recommendation/abstention, no fabricated metrics, no automatic download or activation from metadata.

## R — Native runtime, inference and independent safety (13 points)

Ownership: Native runtime/guard/adapters and owned processes; one reference Linux llama.cpp backend first; define safe portable interfaces without assuming equivalent OS protection.

### R01 — Native runtime contract and verified executable lifecycle (2 points; open)

#### R01.1 — Runtime identity, flags and adapter contract

- State: ready; mode: code; wave: 1; prerequisites: F02.1, H01.1, M01.1.
- Deliver: Define a minimal native adapter for a pinned, reviewed llama.cpp runtime: identity, known capability/flag projection, model handles, owned execution and typed errors.
- Accept when: Fixtures reject unknown flags, incompatible versions and external executable substitution; no process starts from inventory.

#### R01.2 — Owned launch, loopback and readiness fixtures

- State: waiting; mode: code; wave: 2; prerequisites: R01.1.
- Deliver: Implement verified process launch, owned endpoint selection, bounded readiness and logs using fake executable/server fixtures only until guard admission exists.
- Accept when: Tests cover wrong binary, port race, malformed readiness, child ownership, timeout and cleanup; production launch remains disabled until R02.

### R02 — Independent native supervisor and enforcement (3 points; open)

#### R02.1 — Guard protocol and independent process ownership

- State: waiting; mode: code; wave: 2; prerequisites: R01.1, H01.1.
- Deliver: Design/implement native independent watchdog, immutable budget/stop token, ownership identity, monotonic deadlines and parent-death cleanup; fake workload first.
- Accept when: Supervisor independent of UI and optimizer, termination only of owned processes, cancellation and parent crash regression tests.

#### R02.2 — Linux resource enforcement and fail-closed telemetry

- State: waiting; mode: code; wave: 3; prerequisites: R02.1, H03.1, R01.2.
- Deliver: Implement reviewed cgroup/systemd-equivalent enforcement, limits and reserve checks; monitor GPU/thermal/pressure and refuse missing safety evidence.
- Accept when: Fault-injection tests and authorized Linux enforcement checks distinguish hard CPU/RAM limits from estimated/monitored VRAM; no root or global setting changes.

#### R02.3 — Safety admission and emergency stop

- State: waiting; mode: code; wave: 4; prerequisites: R02.2, H03.2.
- Deliver: Connect verified model/runtime identity and dynamic resource envelope to a fresh admission decision; expose independent cancel, pause/stop, and safe fallback.
- Accept when: Adversarial fixtures block admission on unknown/stale data, out-of-budget, revoked approval, competing owned workload or corrupted config.

### R03 — Native inference and measurement interface (2 points; open)

#### R03.1 — Bounded streaming and cancellation

- State: waiting; mode: code; wave: 3; prerequisites: R01.2, R02.1.
- Deliver: Implement reviewed native inference HTTP/SSE or runtime interface, token accounting, bounded request/response, cancellation and backpressure against fake runtime.
- Accept when: Tests cover fragmentation, invalid events, long streams, disconnect, cancel and timeout; no arbitrary remote endpoints.

#### R03.2 — Guarded runtime execution and measurement

- State: waiting; mode: code; wave: 5; prerequisites: R03.1, R02.3.
- Deliver: Connect actual authorized native execution to verified runtime, supervisor and measurement events; separate readiness, prefill, generation and shutdown.
- Accept when: Software end-to-end harness verifies launch, stream, measurement, cancel and owned cleanup; physical performance not claimed.

### R04 — Session lifecycle, resource policy and recovery (2 points; open)

#### R04.1 — Single local task controller and resource scheduling

- State: waiting; mode: code; wave: 4; prerequisites: R02.1, R03.1.
- Deliver: Define shared typed job state machine for inference/benchmark ownership, conflict handling, progress, pause/resume and resource priority; avoid simultaneous unsafe workloads.
- Accept when: Deterministic concurrency and UI-restart tests; cancellation is idempotent and status reflects backend truth.

#### R04.2 — Crash, suspend and restart recovery

- State: waiting; mode: code; wave: 5; prerequisites: R04.1, R02.3.
- Deliver: Persist minimum owned-job recovery state; reconcile stale workers, suspend/resume, power loss, occupied ports and abrupt termination without killing other processes.
- Accept when: Fault injection and owned-process cleanup tests; no automatic unsafe restart; previous qualified configuration remains available.

### R05 — Physical reference runtime and safety proof (2 points; open)

#### R05.1 — Authorized Linux reference hardware acceptance

- State: waiting; mode: physical; wave: 6; prerequisites: R02.3, R03.2, R04.2, M01.1.
- Deliver: Run native model inference using a verified existing GGUF and runtime on explicitly approved physical Linux hardware; exercise reserve, abort, CPU and supported GPU paths, allocation telemetry and cleanup.
- Accept when: Capture reproducible source/runtime/model identities, exact hardware profile, measurements, negative tests and actual no-Python execution; GPU support only for tested backends.

#### R05.2 — Independent physical safety review

- State: waiting; mode: review; wave: 7; prerequisites: R05.1.
- Deliver: Review resource admission, watchdog failures, unavailable sensors, interference, long-run stability and limitations; resolve critical findings.
- Accept when: Independent scoped review and repeated authorized failures/cleanup; publish residual risks and supported configuration boundaries.

### R06 — Additional runtime integrations (2 points; open)

#### R06.1 — External runtime ownership and adapter boundaries

- State: waiting; mode: code; wave: 2; prerequisites: R01.1, H05.1.
- Deliver: Define capabilities and explicit user-controlled integrations for Ollama/LM Studio and generic local API; distinguish provider-reported metadata, actual locality and control authority.
- Accept when: Tests refuse remote/proxied or unsupported execution, unknown options and changes to external processes.

#### R06.2 — Validated additional adapters

- State: waiting; mode: physical; wave: 8; prerequisites: R06.1, R03.2, R05.2.
- Deliver: Add only reviewed native runtime adapters with supported configuration mapping, lifecycle and local execution proof; separate support levels for metadata, chat and optimization.
- Accept when: Contract/negative tests plus authorized physical reference evidence for each claimed inference/optimization adapter; unverified adapters abstain.

## O — Autonomous optimization and scientific validation (15 points)

Ownership: Scientific measurement, local learning, experiment policy, qualified profiles and empirical studies; native consumer path Rust-first; maintain Python research provenance and compatibility.

### O01 — Existing independent research engine baseline (2 points; accepted)

#### O01.1 — Preserved Python scientific baseline

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain imported provenance, optional Optuna and fallback, guarded benchmark, persistent sessions and regression suite.
- Accept when: Existing software and research verification passes on reference main; physical performance and general quality are not accepted.
- Evidence: https://github.com/BaryonOS/Autoference/actions/runs/48154113517 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/optimizer.py https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/docs/architecture/persistent-research-v019.md

### O02 — Native historical evidence learning (2 points; open)

#### O02.1 — Reconcile native historical learning PR

- State: done; mode: code; wave: 1; prerequisites: F02.1, O01.1.
- Deliver: Continue the existing owner and PR #46; verify historical source lineage, effective-config deduplication, held-out evaluation, abstention and bounded local presentation.
- Accept when: Current-head checks and protected merge; historical proposals are untested hypotheses, not current-device admission or empirical collective learning.
- Evidence: https://github.com/BaryonOS/Autoference/pull/46 https://github.com/BaryonOS/Autoference/actions/runs/48155258236 https://github.com/BaryonOS/Autoference/actions/runs/48155309115 https://github.com/BaryonOS/Autoference/blob/d7930c4cc24e3797e2325610e289c3985bf646cd/docs/development/essential-local-learning.md

#### O02.2 — Native compatible evidence lookup and reuse

- State: waiting; mode: code; wave: 2; prerequisites: O02.1, R01.1.
- Deliver: Bind explicit authorized compatible resume/reuse to current measurement identity, read-only verified source evidence and reproducible local hypothesis selection.
- Accept when: Cross-language and malformed-record tests; preserve old evidence and reject stale/unknown/fixture/predecessor data; no implicit reuse or execution.

### O03 — Native scientific measurement and quality protocols (3 points; open)

#### O03.1 — Native benchmark protocol and measurement parity

- State: waiting; mode: code; wave: 4; prerequisites: F02.1, R03.1.
- Deliver: Implement deterministic generated cold/warm workloads, repetition, real token occupancy, timing, resource evidence and manifest semantics; retain v6 fixed context/KV protocol.
- Accept when: Python-generated vectors and fake runtime tests verify phase/metric identity, missing counters, timeout and invalid observations.

#### O03.2 — Quality and numerical non-inferiority protocol

- State: ready; mode: code; wave: 1; prerequisites: F02.1, O01.1.
- Deliver: Retain seven smoke checks; define separate versioned task/language/modality, numerical/reference comparison and tolerances with repeatability and held-out examples; separate alternative contexts/quantizations.
- Accept when: Golden positive/negative vectors and preregistered evaluation rules; no claim that smoke checks establish general equivalence.

#### O03.3 — Reference, occupancy and objective validation

- State: waiting; mode: physical; wave: 7; prerequisites: O03.1, O03.2, R05.1.
- Deliver: On approved hardware validate reference, realistic short/long occupancy, TTFT, prefill, generation, stability and quality bounds; energy only when measured.
- Accept when: Reproducible physical evidence, exact model/runtime/workload, independent repeats and explicit limitations; retain separate comparability domains.

### O04 — Adaptive native experiment engine (3 points; open)

#### O04.1 — Native search and protected exploration

- State: waiting; mode: code; wave: 5; prerequisites: F02.1, O02.2, O03.1.
- Deliver: Implement bounded conditional candidate domain, canonical attempt deduplication including negative/aborted states, conservative kernel baseline and protected novelty/random exploration; port behavior selectively rather than reimplement every algorithm.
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

- State: waiting; mode: code; wave: 3; prerequisites: O02.2, O03.2.
- Deliver: Implement native verified candidate/reference lineage, transactional qualification and best-known profile indexing using shared scientific schema; store independent objective scopes and negative results.
- Accept when: Cross-language parity, tampered evidence, conflict, interrupted transaction, version migration and incumbent protection tests.

#### O05.2 — Reversible local activation and rollback

- State: waiting; mode: code; wave: 6; prerequisites: O05.1, R02.3, R04.2.
- Deliver: Require current compatibility, admission and fresh guarded validation before activating profile; retain incumbent and previous qualified settings; quarantine invalidated evidence.
- Accept when: Fault-injection and concurrency tests prove worse/unknown candidate cannot replace incumbent; fallback only to still-eligible profile.

#### O05.3 — Physical end-to-end local optimization

- State: waiting; mode: physical; wave: 8; prerequisites: O04.3, O05.2, O03.3, R05.2.
- Deliver: Run native optimizer on approved reference hardware, persist observations, activate only qualified profile, restart and verify recovery.
- Accept when: Actual measured reference and candidate outcomes including negative findings, verified quality/guard, durable best-known profile and rollback; report no improvement if evidence does not establish one.

### O06 — Scientific comparison and reproducible evidence (2 points; open)

#### O06.1 — Matched-budget comparative study

- State: waiting; mode: physical; wave: 9; prerequisites: O05.3.
- Deliver: Compare native optimizer against manual, random, one-factor and current research baseline at paired seeds and matched elapsed/compute budgets; assess fidelity rank transfer, search cost, quality and energy.
- Accept when: Preregistered or prospectively dated protocol, independent runs and uncertainty; retain all eligible attempts and negative outcomes, no guaranteed speedup claim.

#### O06.2 — Reproducible corpus, export and independent replication

- State: waiting; mode: review; wave: 10; prerequisites: O06.1, C02.1.
- Deliver: Validate minimized scientific dataset export, versioned provenance, reproducible figures and independent reference replay/replication; review alternative TPE/BOHB/SMAC/trees only when justified.
- Accept when: Rights-cleared export and independent scoped review with limitations; no synthetic/predecessor evidence admitted, no unsupported performance claims.

## C — Collective infrastructure and machine learning (12 points)

Ownership: collective/cloudflare, collective/learning, hosted contracts, training and publication; separate from application client L; no live activation before S approval.

### C01 — Closed synthetic collective learning foundation (2 points; accepted)

#### C01.1 — Fixture-only end-to-end cycle

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain ingestion/lease/outbox, training/evaluation, signed R2-compatible artifacts, promotion/rollback, local workerd and Rust wire checks.
- Accept when: Closed fixture integration and local workerd verification passed; live Worker remains deny-all; no empirical input or production model.
- Evidence: https://github.com/BaryonOS/Autoference/pull/33 https://github.com/BaryonOS/Autoference/actions/runs/48145651508 https://github.com/BaryonOS/Autoference/actions/runs/48145651130 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/docs/architecture/collective-closed-loop.md

### C02 — Empirical wire schema and scientific admission (2 points; open)

#### C02.1 — Canonical real experiment and compatibility schema

- State: ready; mode: code; wave: 1; prerequisites: F02.1, C01.1.
- Deliver: Define versioned minimized experiment, component, model/runtime/workload, attempt/outcome, objective and provenance schema; distinct exploratory cells and justified replication.
- Accept when: Cross-language vectors and negative tests distinguish unknown/failed/aborted/qualified, fixture and predecessor records; no persistent device IDs or prompts.

#### C02.2 — Server-side eligibility and abuse resistance

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, S01.1.
- Deliver: Validate empirical lineage/compatibility, receipt idempotence, plausibility, contribution rate/budget and quarantine; design poisoning and rare-profile safeguards without claiming cryptographic device attestation.
- Accept when: Adversarial tests reject malformed/replayed/impossible/out-of-scope records, preserve negative evidence and cannot promote unqualified results.

### C03 — Durable hosted coordination and storage (2 points; open)

#### C03.1 — Production-role storage and transaction design

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, C01.1.
- Deliver: Implement separate reviewed D1 schema/migrations, R2 immutable evidence/artefact naming, queue/outbox, leases/expiry and exact-cell deduplication; retain fixture/live separation.
- Accept when: Emulated actual runtime API tests for concurrency, retries, duplicate receipts, crash, lease expiry, quota and invalidation; deny-all production remains.

#### C03.2 — Complementary experiment allocation

- State: waiting; mode: code; wave: 3; prerequisites: C03.1, C02.2.
- Deliver: Select compatible unexplored cells by expected information value and cost; avoid redundant physical tests, support justified validation and bounded retry.
- Accept when: Simulated parallel clients prove no concurrent duplicate exploration, recovery from lost lease, negative-result retention and safe offline reconciliation.

### C04 — Empirical learning and independent model evaluation (2 points; open)

#### C04.1 — Scalable component-level feature and training pipeline

- State: waiting; mode: code; wave: 2; prerequisites: C02.1, C01.1.
- Deliver: Define hierarchical CPU/GPU/memory/runtime/model interactions, robust outcome features and immutable training snapshots; implement bounded baseline and cold-start abstention.
- Accept when: Synthetic and reviewed offline tests cover sparse, unseen, imbalanced and malformed strata; no synthetic model labeled empirical.

#### C04.2 — Independent holdout, uncertainty and model comparison

- State: waiting; mode: code; wave: 3; prerequisites: C04.1, C02.2.
- Deliver: Use grouped disjoint train/calibration/evaluation, drift and negative-transfer checks; compare kernel baseline, appropriate alternatives and discovery cost; freeze evaluation cohorts.
- Accept when: Tests prevent leakage and overfitting, require fallback-inclusive metrics and calibrated abstention; reject poorer or unverifiable candidates.

#### C04.3 — Durable retraining orchestration

- State: waiting; mode: code; wave: 4; prerequisites: C04.2, C03.1.
- Deliver: Trigger bounded training on eligible dataset changes, with immutable snapshots, separate executor/evaluator roles, retry/backoff, pause, budgets and recovery.
- Accept when: Offline end-to-end orchestration across process restart; no recurring production compute before verified terms, limits and approval.

### C05 — Authenticated recommendation and model publication (2 points; open)

#### C05.1 — Production-format artifact signing and trust

- State: waiting; mode: code; wave: 4; prerequisites: C04.2, S01.1.
- Deliver: Implement versioned declarative model/profile artifacts, signatures and key rotation/revocation, immutable manifests and independent release authorization.
- Accept when: Tamper, wrong-key, replay, stale-version and incompatible-artifact tests; signatures do not confer execution authority.

#### C05.2 — Atomic promotion, invalidation and rollback

- State: waiting; mode: code; wave: 5; prerequisites: C05.1, C04.3.
- Deliver: Integrate evaluation gate, transactional active pointer, earlier eligible model fallback, evidence invalidation and exact qualified profile lookup.
- Accept when: Failure/concurrency tests preserve incumbent on worse or incomplete training; stale/invalid snapshots never knowingly returned.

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

## L — Collective application integration (8 points)

Ownership: Native Rust application-side collective client; shared versioned contracts only; no Cloudflare/hosted backend duplication; UI via U, consent policy via S.

### L01 — Verified local collective knowledge client (2 points; open)

#### L01.1 — Native verified fixture client and trust boundary

- State: ready; mode: code; wave: 1; prerequisites: C01.1, F02.1.
- Deliver: Extend the existing structural Rust fixture parser into a bounded native client with independent signed-bundle verification, expiry, trust, refusal and local-only fixture transport; use the existing hosted fixture wire rather than duplicate backend code.
- Accept when: Actual generated Workerd fixture wire and positive/negative vectors verify signatures, wrong keys, stale bundles and unknown executable fields; no production evidence or authority.

#### L01.2 — Local cache, exact lookup and cold-start fallback

- State: waiting; mode: code; wave: 3; prerequisites: L01.1, O02.2.
- Deliver: Cache eligible signed profiles/predictions with bounded storage, freshness and invalidation; distinguish exact matches from uncertain transferable advice; retain local fallback.
- Accept when: Offline/restart/drift tests refuse incompatible or withdrawn evidence; cached advice cannot bypass native guard or quality.

#### L01.3 — Production-format wire and artifact integration

- State: waiting; mode: code; wave: 5; prerequisites: L01.1, C02.1, C05.1.
- Deliver: Adapt the verified native client to the reviewed empirical-format schema, production trust and key rotation/revocation contracts; preserve fixture/live separation.
- Accept when: Cross-language production-format fixture vectors reject stale, incompatible, invalidly signed or executable content; no live transmission before approval.

### L02 — Contribution preparation, synchronization and deduplication (2 points; open)

#### L02.1 — Native scientific contribution projection and preview

- State: waiting; mode: code; wave: 5; prerequisites: C02.1, O03.1, S01.2.
- Deliver: Project only eligible Autoference-executed observations into reviewed schema; local preview shows exactly transmitted fields; reject prohibited identifiers/content.
- Accept when: Golden vectors, malicious records and rare-combination policy tests; no transmission in fixture mode.

#### L02.2 — Durable outbox, claim and receipt protocol

- State: waiting; mode: code; wave: 6; prerequisites: L02.1, C03.2, L01.3.
- Deliver: Implement bounded local outbox and temporary experiment claim, idempotent retry/receipt, expiry/offline reconciliation and privacy-aware error handling.
- Accept when: Fixture integration proves duplicate suppression, crash/retry, receipt mismatch and withdrawal cancellation; no permanent device ID.

### L03 — Participation lifecycle and local controls (2 points; open)

#### L03.1 — Versioned participation and withdrawal UX contract

- State: waiting; mode: code; wave: 2; prerequisites: S01.1.
- Deliver: Implement offline native authorization/terms state, explicit preview, version changes, withdrawal and local asset preservation; no permanent nonparticipating official mode and no current enforcement.
- Accept when: State transition tests for decline, revoke, expiry, outage, in-flight request and preserved incumbent; no actual upload before approval.

#### L03.2 — Reviewed authorization and transport boundary

- State: waiting; mode: code; wave: 11; prerequisites: L03.1, L02.1, S03.2, C05.1.
- Deliver: Bind real client authorization to reviewed terms and transport policy, separate public metadata requests from research, verify server identity and revoke pending data safely.
- Accept when: Synthetic end-to-end refusal before approval and after withdrawal; real endpoint configuration stays disabled until explicit pilot authorization.

### L04 — Integrated collective-guided local optimization (2 points; open)

#### L04.1 — Native optimization consumes declarative knowledge

- State: waiting; mode: code; wave: 8; prerequisites: L01.2, L01.3, L02.2, O04.3, O05.2.
- Deliver: Integrate compatible exact profiles, uncertain predictions and complementary proposals with protected local search; no remote execution or unsafe automatic promotion.
- Accept when: Closed loop fixture tests verify local guard, qualification, budget, independent exploration, stale/offline behavior and incumbent preservation.

#### L04.2 — Approved cross-system empirical benefit study

- State: waiting; mode: physical; wave: 13; prerequisites: L04.1, C06.2, O06.1, L03.2.
- Deliver: On independently authorized compatible reference systems compare collective-guided and local cold start under matched budgets and fixed quality/safety target.
- Accept when: Traceable empirical contributions, predeclared useful improvement in qualified discovery cost or attainment on at least one held-out supported class at matched budgets, and independent reproducible evaluation. Report all null/negative findings; if the predefined benefit is not demonstrated, retain the criterion open and review scope rather than claim success.

## U — Orbitaal, onboarding and user experience (7 points)

Ownership: essential/frontend and presentation-only Tauri interfaces in coordination with native owners; shared Orbitaal tokens; no scientific policy in TypeScript.

### U01 — Bilingual native presentation foundation (1 points; accepted)

#### U01.1 — Orbitaal shell and local status

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain lightweight bilingual shell, device/preferences/knowledge views, keyboard and reduced-motion baseline.
- Accept when: Real Linux WebView IPC and locked TypeScript compile; no completed onboarding/accessibility claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/pull/38 https://github.com/BaryonOS/Autoference/actions/runs/48154113585

### U02 — User-first onboarding and model manager (2 points; open)

#### U02.1 — Guided goal and device onboarding

- State: ready; mode: code; wave: 1; prerequisites: U01.1, H01.1.
- Deliver: Design native user task flow, save language/preferences, show detected/unknown states and next actionable step; prioritize plain language and safe defaults.
- Accept when: Keyboard/screen-reader semantic tests and screenshot checks across sizes; no automatic permission or execution from preferences.

#### U02.2 — Model choice, transfer and recovery UI

- State: waiting; mode: code; wave: 4; prerequisites: U02.1, M04.3, M06.1.
- Deliver: Connect verified model inventory, shortlist, explicit transfer preview, progress/cancel/resume, storage/location and error recovery; distinguish external from owned models.
- Accept when: End-to-end fixture UI tests for unavailable evidence, insufficient space, failed/resumed transfer, safe deletion and no misleading recommendation.

#### U02.3 — Verified recommendation onboarding integration

- State: waiting; mode: code; wave: 8; prerequisites: U02.2, M06.3.
- Deliver: Present verified and provisional candidates, explain tradeoffs and allow explicit model selection; connect local readiness without starting inference silently.
- Accept when: Native app task test from clean preferences through selected verified model, with actionable refusal and accurate provenance.

### U03 — Local AI and external application use (2 points; open)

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
- Deliver: Provide budget, pause/cancel, active versus experimental profile, uncertainty, reasons for refusal and exact contribution preview/withdrawal; keep advanced research detail optional.
- Accept when: Fixture task tests verify no activation from UI status, honest progress, persistent user preferences and clear error recovery.

#### U04.2 — End-to-end accessibility, usability and diagnostics

- State: waiting; mode: review; wave: 9; prerequisites: U04.1, U02.3, U03.2, O05.3, L04.1.
- Deliver: Unify Orbitaal tokens, remove duplicate manual IPC mapping where justified, test keyboard, screen reader, contrast, responsive layout and redacted diagnostic export; independent representative user task review.
- Accept when: Document native screenshots/task tests and human usability findings; a nontechnical user can install, choose, use and stop local AI; repair blockers.

## S — Security, privacy and governance (8 points)

Ownership: Threat model, data minimization, security checks and independent legal/ethical/rights decisions; code implementation may proceed offline; no unilateral production authorization.

### S01 — Threat model and privacy-by-design controls (2 points; open)

#### S01.1 — Threat and data-purpose inventory

- State: ready; mode: code; wave: 1; prerequisites: F02.1, C01.1.
- Deliver: Review native IPC/runtime/file ownership, update chain, external services, abuse/poisoning, rare hardware fingerprinting and data flows; specify prohibited fields and trust boundaries.
- Accept when: Source-linked threat model, minimization matrix, residual risks and owners; no device ID, user behavior, prompts or raw private paths.

#### S01.2 — Privacy projection and withdrawal policy

- State: waiting; mode: code; wave: 2; prerequisites: S01.1, C02.1.
- Deliver: Define field-level allowlist, re-identification and aggregation tests, retention/deletion/withdrawal semantics, IP/log handling and local-only diagnostics.
- Accept when: Reviewed synthetic privacy tests with rare combinations, no hidden analytics, no false anonymity claims; unresolved policy explicitly blocks production.

### S02 — Secure development and independent technical review (2 points; open)

#### S02.1 — Language-complete static and dependency controls

- State: ready; mode: code; wave: 1; prerequisites: F03.1.
- Deliver: Extend existing security checks to Rust, TypeScript and JavaScript with supported CodeQL or equivalent tooling, lock/SBOM/license and fuzzing strategy; keep existing Python/Actions checks.
- Accept when: Current CI evidence per language, dependency audit and negative test coverage; no unsupported CodeQL language assumption or invented scan result.

#### S02.2 — Independent technical security and safety audit

- State: waiting; mode: review; wave: 9; prerequisites: S02.1, R05.2, M04.3, C05.2, L04.1.
- Deliver: Review runtime/IPC isolation, parser/filesystem attacks, supply chain, hosted/client auth, abuse, secrets and rollback; scope independent human review and targeted adversarial tests.
- Accept when: Resolve critical/high findings or explicitly reviewed residual risk before release; automated review does not substitute for independent review.

### S03 — Rights-cleared participation and legal/ethical release approval (2 points; open)

#### S03.1 — Independent terms, licensing and research review

- State: waiting; mode: review; wave: 3; prerequisites: S01.2.
- Deliver: Obtain independent legal, privacy, ethical and rights assessment of ADR-004/CR-001, reciprocal participation, lawful basis, withdrawal, source-available licensing and existing MIT rights; verify compute service terms.
- Accept when: Record review outcomes and required changes; preserve original rights, no coercive quotas, no activation or restrictions from draft documents.

#### S03.2 — Explicit maintainer approval and policy version

- State: waiting; mode: review; wave: 10; prerequisites: S03.1, S02.2, L03.1.
- Deliver: Resolve review conditions, record reviewed versioned terms, approved purposes, roles, data/retention policy, cost boundary and permitted pilot scope; distinguish operational approval from code merge.
- Accept when: Independent approvals and explicit maintainer authorization recorded without private data; block production if unresolved; no consent inferred from repository visibility.

### S04 — Operational security and incident readiness (2 points; open)

#### S04.1 — Service security and release trust controls

- State: waiting; mode: code; wave: 5; prerequisites: S01.2, C05.1, S02.1.
- Deliver: Define least-privilege cloud and CI identities, signing-key rotation, secrets, logging/retention, quotas, backup/restore and incident/kill-switch procedures.
- Accept when: Staging security configuration and fail-closed tests; real cloud verification before activation; no secret values committed.

#### S04.2 — Release threat closure and incident exercise

- State: waiting; mode: review; wave: 14; prerequisites: S04.1, S03.2, C06.3, P02.2.
- Deliver: Verify approved live security posture, release/update revocation, response to poisoning and key compromise, withdrawal and recovery with independent review.
- Accept when: Recorded incident exercise and verified controls; explicit supported scope and unresolved risks, no blanket security claim.

## P — Platform support, packages and maintainable releases (6 points)

Ownership: Packaging, release builds, update chain, platform evidence matrix and maintenance; platform native safety requires R/H coordination; no store publication or paid account without approval.

### P01 — Unsigned development package baseline (1 points; accepted)

#### P01.1 — Desktop development bundle verification

- State: done; mode: code; wave: 0; prerequisites: none.
- Deliver: Retain Debian/MSI/macOS app development packages and Linux extracted-window smoke.
- Accept when: Existing package workflows passed; no signed release, Windows/macOS installation or physical runtime claim.
- Evidence: https://github.com/BaryonOS/Autoference/pull/34 https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/actions/runs/48126373692 https://github.com/BaryonOS/Autoference/actions/runs/48152008962

### P02 — Signed reference desktop release and update recovery (2 points; open)

#### P02.1 — Reproducible release and installation pipeline

- State: ready; mode: code; wave: 1; prerequisites: P01.1.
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

### P03 — Windows, macOS and desktop architecture support (2 points; open)

#### P03.1 — Windows native safety and lifecycle adapter

- State: waiting; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Implement Windows-specific verified owned-process/Job Object-equivalent limits, telemetry, GPU backend and MSI lifecycle; coordinate shared runtime contract with R.
- Accept when: Fake and native software tests of ownership, permission, resource and cleanup failures; no physical support claim.

#### P03.2 — Windows x86-64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.1, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Windows x86-64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Test the actual MSI and supported device matrix.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient.

#### P03.3 — Windows ARM64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.1, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Windows ARM64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Do not infer ARM support from x86 or emulation.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient.

#### P03.4 — macOS native safety and lifecycle adapter

- State: waiting; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Implement reviewed macOS owned-process and resource/lifecycle enforcement, unified-memory admission and packaging/update integration; document unavailable mechanisms.
- Accept when: Native software and negative tests distinguish limits from monitoring; no physical support claim.

#### P03.5 — macOS Intel acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.4, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized macOS Intel hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Verify the actual signed distribution path when separately authorized.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient.

#### P03.6 — macOS Apple Silicon acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.4, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized macOS Apple Silicon hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Validate unified memory and supported Metal/runtime path independently.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient.

#### P03.7 — Linux ARM64 adapter and package

- State: waiting; mode: code; wave: 4; prerequisites: R02.1, R03.1, P01.1.
- Deliver: Resolve architecture-specific runtime packaging, topology, backend and Linux resource enforcement for ARM64; reuse portable contracts rather than fork.
- Accept when: Target builds and software tests; explicitly refuse unsupported instructions or accelerator paths.

#### P03.8 — Linux ARM64 acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P03.7, R03.2, O05.2, P02.1.
- Deliver: On explicitly authorized Linux ARM64 hardware validate the installed package, native runtime and independent resource enforcement, supported accelerator path, guarded optimization/profile rollback, approved fixture client, update/uninstall, suspend/resume and crash recovery. Validate actual target package and independent enforcement.
- Accept when: Source-bound physical tests with exact platform/architecture/backend, user authorization, actual measurements and negative safety cases; unknown/unsupported configurations abstain; build alone is insufficient.

### P04 — Mobile and ChromeOS support boundaries (1 points; open)

#### P04.1 — Android native adapter

- State: waiting; mode: code; wave: 3; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement Android native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope.

#### P04.2 — Android device acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.1, R03.2, O05.2.
- Deliver: On authorized Android target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation.

#### P04.3 — iOS and iPadOS native adapter

- State: waiting; mode: code; wave: 3; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement iOS/iPadOS native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope.

#### P04.4 — iPhone acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.3, R03.2, O05.2.
- Deliver: On authorized iOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation.

#### P04.5 — iPad acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.3, R03.2, O05.2.
- Deliver: On authorized iPadOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation.

#### P04.6 — ChromeOS supported route

- State: waiting; mode: code; wave: 3; prerequisites: R01.1, R02.1, P02.1.
- Deliver: Implement ChromeOS Android/Linux native lifecycle, permission, thermal/memory/storage and supported local inference path using the portable contracts. Account for background execution and OS restrictions; no store publication or unsupported parity.
- Accept when: Target builds and native software tests verify permission denial, process/lifecycle interruptions, data isolation, resource refusal and recovery; define exact supported scope.

#### P04.7 — ChromeOS device acceptance

- State: waiting; mode: physical; wave: 7; prerequisites: P04.6, R03.2, O05.2.
- Deliver: On authorized ChromeOS target hardware verify installation, actual supported local inference/optimization, guard/lifecycle, memory/thermal limits, interruption, recovery and collective fixture/offline behavior within the reviewed scope.
- Accept when: Physical target evidence for the claimed route, clear unsupported features and independently reviewed platform safety. A deferred target requires explicit rubric scope revision, not acceptance by compilation.

## W — Generated workload research and portable BaryonOS interface (5 points)

Ownership: ADR-003 generated scenarios, workload contracts, domain-specific evaluation and portable interface; do not modify BaryonOS repository or use real application activity.

### W01 — Autonomous generated workload core (2 points; open)

#### W01.1 — Versioned workload registry and generator

- State: ready; mode: code; wave: 1; prerequisites: F02.1, H01.1.
- Deliver: Define domain/scenario identity, deterministic seeds, metrics, capability and resource contracts for generated CPU/cache/memory, wakeup/IPC and responsiveness probes.
- Accept when: Fixture tests distinguish generated physical workload from synthetic fixture; no personal application traces, prompts or behavior.

#### W01.2 — Guarded initial physical workload research

- State: waiting; mode: physical; wave: 8; prerequisites: W01.1, H04.1, R05.2, O05.2.
- Deliver: Connect initial probes to independent supervisor, transient interference detection and domain-specific qualified profile store; compare static/adaptive policies.
- Accept when: Approved physical reference measurements, matched workload budgets, overhead, reproducibility and safe rollback; no cross-domain claims.

### W02 — Mixed-load and adaptive policy validation (2 points; open)

#### W02.1 — Mixed workload and scheduling policies

- State: waiting; mode: code; wave: 7; prerequisites: W01.1, R04.1, O04.2.
- Deliver: Implement generated mixed workloads, deterministic transitions and safe policy selection under responsiveness, energy, thermal and resource limits; no user activity observation.
- Accept when: Simulation and negative tests enforce domain eligibility, bounded transitions, pause and rollback; preserve independent incumbent.

#### W02.2 — Expanded domain evidence

- State: waiting; mode: physical; wave: 9; prerequisites: W02.1, W01.2, H04.2.
- Deliver: Add reviewed supported graphics/GPU, storage and audio/video probes incrementally; evaluate component transfer, held-out scenarios and representativeness.
- Accept when: Authorized domain-specific physical evidence, actual occupancy and overhead, unsupported domains abstain; no cross-OS proof.

### W03 — Portable predictive consumer contract (1 points; open)

#### W03.1 — BaryonOS-facing declarative interface

- State: waiting; mode: code; wave: 2; prerequisites: W01.1, C02.1, L01.1.
- Deliver: Define versioned portable workload/profile/recommendation consumer contract for future BaryonOS integration, with local validation, uncertainty and revocation semantics; no OS code edits.
- Accept when: Cross-language contract fixtures reject foreign domain/unsafe policies; separate native BaryonOS integration and physical validation remain an explicit follow-on.
