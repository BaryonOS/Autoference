# AW-P1: Autonomous workload and adaptive-policy research

**Status:** prospective protocol design, 2026-12-08. Not an implemented benchmark suite, preregistration of completed work, or authorization to perform physical tests. Governed by [ADR-003](../../docs/architecture/adr-003-autonomous-workload-research.md), [ADR-002](../../docs/architecture/adr-002-collective-adaptive-optimization.md), [CR-001](../../docs/architecture/reciprocal-research-participation.md) and existing independent safety requirements. The current AI benchmark protocol remains unchanged.

## 1. Objective and measurement domains

Measure how controlled settings and adaptive policies affect physical hardware and OS behavior under generated tasks, including concurrent workloads and transitions. Test whether a policy can improve validated task performance and responsiveness at a bounded resource/energy cost without reducing correctness, AI quality, security, stability or data integrity.

Keep hardware characterization, inference, system responsiveness, and adaptive-policy results distinct. A generated input measured on physical hardware is not a fabricated observation; software simulation, synthetic result fixtures and VM measurements have separate evidence classifications. Never label a proxy as a complete measurement of the user experience.

## 2. Workload primitives and scenario families

| Primitive | Generated work | Example outputs |
| --- | --- | --- |
| CPU integer, floating-point, vector and branching | Checked compute kernels with controlled working sets and dependencies | Correct work/s, elapsed time, applicable counters |
| Cache and memory | Sequential/strided/random access, dependent pointer chasing, copy and bandwidth tasks, safe allocation/free | Latency distribution, bandwidth, allocation time, correctness |
| GPU compute, graphics and transfer | Validated kernels, fixed generated geometry/textures/shaders, bounded transfers | Completion time, frame/GPU time, throughput, integrity |
| Storage | Bounded scratch files on a verified permitted filesystem; sequential/random reads/writes | IOPS, latency tails, throughput, checksum, actual bytes |
| Scheduling and IPC | Periodic timers, wakeups, message ping-pong and bounded producer/consumer queues | Release-to-run delay, round-trip latency, misses |
| Networking | Local isolated/loopback generated messages or separately authorized test network | Latency, throughput, correctness; loopback is not physical NIC evidence |
| Audio/video/UI | Synthetic periodic buffers, generated media and scenes, controlled text layout/render events | Missed deadlines, underruns, decoded correctness, frame timings |
| AI | Existing controlled local inference workload under its own protocol and model-quality gates | Prefill/decode rates, latency, context evidence, quality and stability |

Each primitive must declare units, input identity, expected outputs, execution backend, resource envelope, failure semantics and measurement scope. Use project-owned or rights-cleared generated inputs. Unsupported counters or capabilities are missing/unsupported, not zero.

| Scenario family | Compose from |
| --- | --- |
| Idle/background | Periodic timers, small bursts, bounded service-like tasks |
| Office/productivity | Synthetic document layout/render, short CPU bursts, small scratch-file I/O |
| Browser-like | Local scripted compute/layout, generated image decoding, concurrent task bursts |
| Gaming/graphics | Frame-paced rendering, simulation/physics compute, generated asset streaming, audio deadlines |
| Media | Controlled decode/encode, memory transfers and scratch I/O |
| Development | Generated source or deterministic compilation-like compute, parallel workers and linking/I/O |
| AI | Controlled inference alone, optionally with independently scheduled probes |
| Mixed | Concurrent latency-sensitive, CPU/GPU/memory/I/O and background work |
| Transition | Ordered and overlapping phases with bursts, idle periods and changing contention |

These are scenario families, not claims that a particular commercial application has been reproduced. Validate with held-out, controlled application-style workloads using generated content before making broader claims.

## 3. Scenario manifest and scheduling

A versioned manifest shall define scenario family, generator revision, backend, seed and replicate plan, phase graph, task inputs, relative release schedule, concurrency, intensity, working-set size, deadlines, expected work and output checks, measurement windows, warmup/cooldown and resource/cleanup limits. Freeze inputs and intended work before a comparison. Record actual completed work, actual phase durations, overruns and missed deadlines; do not silently discard unfinished work.

Separate fixed-work tests (time and energy to completion), fixed-time tests (correct work completed and deadline attainment), and arrival-driven tests (queueing, misses and responsiveness). Do not compare scores across modes without an explicit method. Derive safe resource envelopes from discovered capabilities and current admission, not fixed percentages assumed safe everywhere. Record material admission changes and contamination status separately from stable hardware identity.

### Illustrative transition scenario (not selected protocol thresholds)

| Relative time | Generated work |
| --- | --- |
| 0–60 s | Interactive office-like bursts; periodic responsiveness probe |
| 60–120 s | Generated graphics and audio deadline work; bounded asset I/O |
| 120–180 s | Graphics plus controlled AI or another approved compute workload |
| 180–240 s | Return to office-like work with background compute |
| 240–300 s | Idle/low-load recovery and cleanup |

The schedule is illustrative only; actual sizes and durations must be reviewed, calibrated and admitted within the user-authorized budget. Shorter tests and unsupported-domain variants are valid separate protocols. A controller sees only permitted current technical signals, not future phase labels; the runner retains ground truth for evaluation.

## 4. Parameter applicability and experiment selection

Classify settings as inference-only, shared resource/process policy, domain-specific host/OS policy, or adaptive-controller parameters. Use a typed parameter registry: scope, units, effective values, dependencies, permissions, reversible action, verification and rollback. Initial candidates are supported owned-process controls such as worker count, permitted affinity, memory strategy, task priority and resource reservations. Global or privileged changes are excluded unless separately reviewed and authorized.

An AI-specific configuration may require only AI measurement and safety/quality gates. Shared-resource settings may require isolated AI, isolated system, and mixed scenarios selected according to expected information gain, evidence gaps, interactions, cost and uncertainty. A single execution may yield throughput, latency, energy and correctness metrics simultaneously. Keep baseline and isolated controls to separate interference from changes in the candidate itself.

Use ADR-002 canonical exploration keys, eligible knowledge lookup and deduplication; retain protected random/novelty/interaction search. Distinguish predeclared within-protocol repetitions and justified validation from redundant exploratory tests. Account for all attempted trials, screening, switching, overhead and failed work. Do not optimize the score by changing test work or lowering model quality. Compare multi-fidelity screening against final validation; it may mis-rank candidates.

## 5. Measurements and qualification

| Metric | Measurement requirement |
| --- | --- |
| Correct throughput and completion | Count only verified completed work, with actual elapsed time and task identity. |
| Responsiveness | Periodic release-to-run and completion latency; report median, p95/p99 and higher quantiles only with sufficient samples and uncertainty. |
| Rendering | Frame-time distributions and missed deadlines; separate GPU render completion from actual presentation and input-to-display timing. |
| Audio/deadlines | Report missed releases, underruns and recovery for generated periodic work. |
| Storage/IPC | Latency distributions, throughput, queueing and data-integrity checks. |
| AI | Existing inference and quality protocol, including scope and limits of qualification. |
| Energy/thermal | Supported, calibrated counters and measurement scope; joules per correct task when available, not invented watts. |
| Adaptation | Detection and settling time, policy switch count, transition overhead, oscillation, starvation and rollback/recovery. |
| Safety/stability | Admission/guard outcomes, exceptions, timeouts, memory pressure, integrity and correctness failures. |

A timer probe (for example one release every 10 ms) is a proxy for scheduling responsiveness, not proof of end-to-end UI responsiveness. Evaluate probe overhead, timestamp semantics, timer resolution, missed releases and coordinated omission; use actual deadline and presentation measurements where supported. Do not claim p99.9 from insufficient observations. Record unavailable metrics and uncertainty explicitly.

Freeze reference configuration, comparator, metric definitions, applicable quality/correctness/security constraints, meaningful effect margins, repetitions, ordering/randomization or blocking, warmup, cooldown, environmental control, censoring and analysis plan before confirmatory measurements. Record thermal/cache carryover and separate transient and sustained performance. No numeric universal performance or non-inferiority margin is adopted here. Failed/unsafe or contaminated results cannot become winners.

## 6. Adaptive controller comparisons

Compare safe static baseline, workload-specific fixed settings, a rule-based controller, and candidate learned controllers under the same generated scenarios. If an oracle using future phases is tested, label it a nondeployable upper-bound comparator. Include rapid alternation, brief foreground changes, sustained load, multiple concurrent workloads, near-admission-limit conditions (within authorized bounds), unavailable controls, delayed telemetry and policy application failures.

Assess response time, overshoot, settling, throughput/latency trade-offs, deadline misses, controller CPU/memory/energy overhead and transition cost. Investigate sampling interval, hysteresis, dwell time, safe step size and resource reserves as candidate policy parameters, not preset optimal values. Validate on held-out phase orders, intensities and mixes. Keep local independent safety gates and durable previous qualified incumbents authoritative. Test transactional application, crash recovery and restoration of owned reversible settings.

## 7. Evidence, privacy and cross-platform transfer

Store normalized hardware/software/protocol/workload/seed/parameter context, versioned metrics, scoped outcomes and scientific provenance, subject to CR-001. No personal data, observed application histories, real user traces or permanent device IDs are allowed in the research corpus. Background user activity is neither benchmark input nor training data; minimal aggregate current admission signals are for safety, and invalid or confounded observations are labeled or rejected. No raw normal-use telemetry upload.

Report platform, backend, bare-metal/VM/fixture distinction and unsupported metrics. Cross-OS findings may motivate hypotheses about hardware but cannot certify target OS policies. BaryonOS native benchmarks shall separately validate its IPC, scheduler, memory, interrupts, storage, driver and UI behavior when those subsystems exist. No requirement for a finished desktop or human-operated applications.

## 8. Proposed validation milestones

First demonstrate schema and canonical-key behavior, deterministic input generation, work correctness, bounded owned-process isolation, abort/deadline recovery, privacy allowlists and incumbent persistence in software tests. Then separately authorize small Linux physical characterization, isolated/mixed responsiveness tests and controlled policy transitions; evaluate overhead and representativeness before expanding. Later validate graphics/media and other OS adapters, transfer to held-out hardware and native BaryonOS policy behavior. No physical load test, network service, participant data collection or production deployment is authorized by this document.

## Scope clarification (ADR-005)

Permanent product boundary: Autoference on existing operating systems provides portable research, autonomous generated experiments, component-level discovery, collective contributions and direct local AI optimization, including validated AI inference profiles. Supported settings may be changed only for specifically authorized, bounded, temporary, reversible controlled experiments, with independent safety and verified restoration. Autoference must not become a general-purpose persistent third-party OS optimization controller, system-wide adaptive configuration service, scheduler replacement, OS-service manager or continuous third-party OS policy enforcer. This is a strategic and architectural exclusion, not deferred implementation. Full autonomous system configuration and continuous adaptive OS policy enforcement are exclusively native BaryonOS functionality, through its kernel, drivers, system services and capability-controlled interfaces, with independent per-domain validation. Autoference may provide portable, declarative predictive knowledge and a bounded reference consumer/harness, never native BaryonOS actuation or third-party persistent policy control.
