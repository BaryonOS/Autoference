# ADR-003: Autonomous workload research and adaptive policy validation

- **Date:** 2026-12-08
- **Status:** maintainer-directed architectural requirements; implementation and empirical validation pending.
- **Scope:** Autoference research architecture and future independently validated BaryonOS adaptive optimization.
- **Related decisions:** [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-001](adr-001-reciprocal-participation.md), [CR-001](reciprocal-research-participation.md).
- **Prospective design:** [AW-P1 autonomous workload protocol](../../research/protocols/autonomous-workload-v1.md).

**Research how computers can be used, not how individuals actually use them.**

## Context and decision

AI inference is the first concrete Autoference optimization domain, not a sufficient proxy for all OS behavior. Establish a shared, domain-extensible research architecture with an autonomous workload engine that generates repeatable, representative usage scenarios and executes them on the actual available hardware. The test runner must not depend on the user opening applications, providing personal documents, performing scripted actions, or allowing observation of their normal activity.

The workload engine generates work, not simulated performance numbers. Distinguish physical execution of generated workloads (potential empirical evidence if qualified), virtualized execution (a separately scoped environment), and software fixtures or numerical simulations (not physical empirical evidence).

The knowledge-store foundation and the domain/workload contracts are current development priorities. Develop incrementally alongside the existing AI optimizer; do not replace its runtime, weaken its safety gates, delay its local validation or force every inference candidate through unrelated system tests. Rust is the proposed portable workload-core implementation language; this decision is not authorization for a wholesale rewrite of the current Python optimizer.

## 1. Architecture and trust boundaries

| Responsibility | Requirement |
| --- | --- |
| Scenario and workload registry | Versioned generators, seeds, task graphs, phases, resource envelopes, correctness checks and applicable metrics. |
| Domain and parameter registry | Typed, whitelisted, semantically known settings with units, platform scope, preconditions, supported values, dependencies, change/restore mechanism and risk classification. |
| Workload engine | Execute deterministic inputs and controlled timing/arrival patterns against actual hardware via approved adapters; support single, mixed, bursty, idle and transition scenarios. |
| Platform adapters | Report discovered capabilities separately from transient admission; expose only supported measurement and bounded setting interfaces. Unsupported capabilities are explicit, not guessed or emulated as real evidence. |
| Independent local supervisor | Own-process isolation, resource admission and hard budgets, monitoring, deadlines, safe cleanup and recovery. No remote authority or bypass. |
| Measurement and qualification | Correctness, latency distributions, throughput, contention, energy where measurable, thermal and stability evidence; separate AI quality and OS-domain validation. |
| Research optimizer | Cost-aware domain-specific selection, protected exploration, interaction coverage, compatible deduplication and explicit confirmation policy. |
| Collective knowledge and policy store | ADR-002 evidence, negative outcomes, qualified incumbents, applicability, workload-specific/Pareto profiles and versioned adaptive policy evidence. |

The intended domains are AI inference, component/hardware characterization, system throughput and responsiveness (including mixed workloads), and adaptive-policy transitions. Additional OS-native domains can register their own protocols. Use shared identities and contracts but do not pool incompatible objectives or measurements.

## 2. Autonomous synthetic user scenarios

Compose reusable CPU, cache, memory, GPU compute/render/transfer, storage, IPC, networking, audio/video, UI and existing AI workload modules. Generate only project-owned or appropriately licensed test inputs, local synthetic files, scenes and events. Use reproducible work units, checked outputs, parameterized intensities, working-set sizes, locality, concurrency, arrival patterns and bounded phase durations.

Representative scenario families include idle/background, office/productivity, browser-like execution, gaming/graphics, media processing, compilation, AI, mixed foreground/background use, and transitions between them. A headless workload is a proxy where it does not exercise the actual display or application stack. Native application-style and presentation benchmarks must validate representative claims later, with generated inputs and automation rather than personal activity.

No finite suite covers every possible use. Measure coverage of capability classes, resource bottlenecks, interactions, workload intensities and transitions; adaptively generate new cases and evaluate on frozen held-out scenarios. Validate representativeness against independently designed, rights-cleared reference workloads. See AW-P1 for the proposed test mechanics.

## 3. Experiment selection and data

Canonical exploration identity extends ADR-002 with domain, workload-generator and scenario versions, effective seed/replicate plan, workload intensity and phase graph, active policy/parameter values, metric and validation protocol, platform/backend and execution environment. Equivalent inactive parameters and equivalent scenario representations must deduplicate; material changes to the protocol, workload or policy must not falsely deduplicate.

Use a parameter-to-domain applicability map to decide which tests are informative. A pure inference parameter need not undergo unrelated system benchmarks. Shared resource and policy parameters may require isolated and mixed-load tests. Measure multiple outcomes in the same execution when valid, but retain isolated controls and separately scoped runs for causal interpretation. Do not equate every candidate with two mandatory tests.

Maintain the best eligible configuration per comparable hardware/software/workload/objective context, including separate responsiveness- and throughput-constrained profiles as appropriate. Store negative findings and costs, and retain the prior valid incumbent when an exploratory candidate or adaptive policy is worse, unsafe or unqualified. Store evidence of tested policy transitions, not only steady-state winners. Predictions never count as measured results.

## 4. Privacy by design: no user-behavior research

The research engine must not observe, collect, store, infer or transmit an individual's actual app usage, foreground window history, document contents, browser history, URLs, keystrokes, screenshots, audio recordings, personal prompts/outputs or behavioral timelines. Never require permanent device or installation identifiers. Do not use personal files, normal application history or uncontrolled user input as benchmark material.

Research records describe **generated** scenario IDs, deterministic seeds, hardware/software capability context, permitted settings, controlled execution conditions and qualified aggregate test outcomes. Separate a synthetic scenario timeline from any real-user timeline; only the former is a research input.

Use only minimal transient aggregate resource/thermal/admission information and owned test-process state needed for safe local execution. If unrelated activity makes a measurement incomparable or unsafe, defer, abort or mark it contaminated without identifying the user's applications or storing their activity trace. Existing narrowly necessary local hardware/safety probes must not be repurposed for behavioral profiling or exported. A future BaryonOS controller may consume ephemeral technical resource/deadline signals and trusted workload requirements locally; no actual-use history, personal content or behavioral research upload is required or authorized.

CR-001 and ADR-002 remain authoritative for field allowlists, preview, authorization, privacy/linkability assessment, no research IP retention, access separation, and review before any external transmission. Generated scenarios alone do not establish legal anonymity of all hardware/context metadata.

## 5. Adaptive policy evaluation

Optimize not just steady-state settings but how and when they change. Test controllers using generated workload transitions and combinations, without granting them access to a hidden future scenario schedule unless the evaluated policy explicitly represents an oracle comparator. Compare a static safe baseline, relevant fixed profiles, deterministic rule-based adaptation and candidate predictive policies on the same controlled tasks and budgets.

Candidate policy dimensions include detection/sampling periods, resource thresholds, hysteresis, minimum residence times, bounded step sizes, foreground/latency reserves, background priorities, transition cost and rollback triggers. Measure response time to changing demand, tail latency, deadline misses, throughput/energy, switching and measurement overhead, oscillation, fairness/starvation, recovery and correctness. Enforce safety/security/data-integrity constraints independent of performance goals.

Use fast native scheduling/control mechanisms for fast decisions and a bounded higher-level controller for policy changes. Allow simultaneous workloads rather than forcing mutually exclusive modes. Separate runtime-safe, quiescence/restart-required and prohibited/privileged settings. No changes to BIOS, voltage, RAM timings, protections, critical kernel configuration or unrelated processes are authorized by this decision. Begin with reversible owned-process settings. Test failure and rollback, including supervision if the controller crashes.

## 6. Cross-platform and BaryonOS path

[ADR-006](adr-006-baryonos-exclusive-adaptive-engine.md) clarifies the permanent product boundary: portable adapters and adaptive-policy research harnesses are for controlled experiments and local AI optimization; the complete persistent OS-wide automatic configuration and runtime settings pilot is exclusive to native BaryonOS. No third-party system-wide optimization daemon or scheduler replacement is in scope.

Use portable workload definitions and separate capability-aware adapters for Linux, Windows, macOS, Android, iOS/iPadOS and eventually BaryonOS, subject to each platform's actual APIs, permissions and isolation. No promise of full parity, arbitrary system control or mobile background execution is made. Start with the existing supported Linux environment; additional platforms require explicit capability and equivalent safety evidence.

Shared component measurements can inform hypotheses across operating systems. Host-OS scheduler, driver, compositor and power-policy results are not BaryonOS-native validation. As BaryonOS subsystems become available, develop native IPC, scheduling, memory, interrupt, driver, I/O, rendering and transition benchmarks independently of a finished desktop. Keep emulator/VM evidence separate from bare-metal evidence. The future native controller should be a bounded, isolated service with capability-controlled interfaces and independent enforcement, install-time safe defaults, runtime adaptation and offline fallback. This ADR does not modify or authorize changes to the separate BaryonOS repository.

## 7. Development and acceptance gates

- **P0:** common experiment/metric and workload/parameter contracts, privacy boundary, autonomous runner foundation, independently supervised resource admission and integration with durable ADR-002 incumbents. Keep existing AI path operational.
- **P1:** bounded CPU/cache/memory and wakeup/IPC probes; synthetic mixed workloads, deterministic transition runner, static-versus-adaptive comparisons and rollback; add reproducibility and domain-selection tests.
- **P2:** supported GPU/render, storage, audio/media and platform adapters; held-out scenario and cross-environment validation, component transfer and predictor evaluation.
- **P3:** BaryonOS-native benchmarks and independently validated install-time/runtime policy integration.

Software CI must use lightweight fixtures, virtual clocks where appropriate and bounded test workloads; no automatic heavy inference, model downloads, intrusive benchmarks or physical load campaigns. Physical experiments require explicit local authorization and preflight; external research operation is separately gated. Required regression tests include deterministic work generation, canonical scenario keys, unsupported/unsafe setting refusal, no access to real user content or behavior, contamination handling, isolation, deadline/abort cleanup, transition/rollback failures, quality and correctness gates, and incumbent retention across failed policies.

No workload engine, OS adapter, benchmark result, production database or BaryonOS integration is claimed by this documentation decision. Exact task sizes, timing thresholds, implementations, dependencies, resource envelopes and acceptable practical margins remain subject to protocol design, review and empirical validation.

## Scope clarification (ADR-005)

Permanent product boundary: Autoference on existing operating systems provides portable research, autonomous generated experiments, component-level discovery, collective contributions and direct local AI optimization, including validated AI inference profiles. Supported settings may be changed only for specifically authorized, bounded, temporary, reversible controlled experiments, with independent safety and verified restoration. Autoference must not become a general-purpose persistent third-party OS optimization controller, system-wide adaptive configuration service, scheduler replacement, OS-service manager or continuous third-party OS policy enforcer. This is a strategic and architectural exclusion, not deferred implementation. Full autonomous system configuration and continuous adaptive OS policy enforcement are exclusively native BaryonOS functionality, through its kernel, drivers, system services and capability-controlled interfaces, with independent per-domain validation. Autoference may provide portable, declarative predictive knowledge and a bounded reference consumer/harness, never native BaryonOS actuation or third-party persistent policy control.
