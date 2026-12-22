# ADR-006 — Collective hardware intelligence and BaryonOS-exclusive adaptive configuration

- **Date:** 2026-12-08.
- **Status:** project-owner-directed product and architecture requirements; proposed for protected integration. Implementation, physical evidence and production activation remain subject to separate acceptance.
- **Scope:** Autoference, Essential, collective research and the native BaryonOS consumer boundary.
- **Relationship:** supplements [ADR-002](adr-002-collective-adaptive-optimization.md), [ADR-003](adr-003-autonomous-workload-research.md), [ADR-011](adr-011-reciprocal-research-programme.md) (successor of ADR-004), [CR-001](reciprocal-research-participation.md) and [AW-P1](../../research/protocols/autonomous-workload-v1.md). Coordinate with the general research scope, traceability and acceptance work in [PR #48](https://github.com/BaryonOS/Autoference/pull/48). This decision does not establish a second roadmap or competing backend.

**Free through contribution. Learn collectively. Optimize individually.**

**Research how computers can be used, not how individuals actually use them.**

## 1. Product strategy and exclusive system capability

Autoference is not merely an AI inference tuner. It is the general-purpose, autonomous, distributed research instrument of a collective hardware intelligence programme. Its purpose is to discover how hardware and software behave under controlled settings, workloads and transitions, and to learn transferable conditional relationships between individual component properties, parameters and outcomes.

Essential provides an immediately useful, approachable application for local AI discovery, model management and optimization on supported existing operating systems. AI inference is its first direct user benefit and first research domain, not the boundary of the research engine. Users need not install BaryonOS to contribute useful evidence or benefit from collective AI profiles.

The strategic inspiration is the reciprocal utility of historical reCAPTCHA: an independently useful service simultaneously addressed a larger recognition and knowledge-generation problem. Autoference applies that principle to computational research, not human labeling or undisclosed data collection. Participants receive useful local AI optimization and contribute controlled experimental results. Unlike a hidden secondary purpose, this exchange must be explicitly disclosed. See [von Ahn et al. (2008), reCAPTCHA](https://doi.org/10.1126/science.1160379) for the historical analogy; it is not evidence that Autoference's research model will succeed.

The complete, native, OS-wide **automatic settings pilot is a BaryonOS-exclusive product capability**. It is intended to make ordinary manual technical performance configuration largely unnecessary on supported hardware. This is a deliberate permanent product boundary, not a temporary limitation or a claim that existing operating systems cannot implement any adaptive features.

| Capability | Autoference on existing operating systems | BaryonOS native consumer |
| --- | --- | --- |
| Discover hardware, capabilities, AI engines and models | Yes, within supported adapters | Yes, natively where supported |
| Local AI model management, profile retrieval and guarded inference optimization | Direct application benefit | Can consume compatible validated knowledge |
| Generated hardware, system and transition workloads | Controlled, locally authorized research | Controlled native research and validation |
| Apply supported settings during an experiment | Bounded, reversible, authorized test scope only | Native validation plus capability-mediated production policy |
| Collect evidence, learn component effects and predict candidates | Shared research and collective service | Consume verified knowledge; native validation remains distinct |
| Configure the operating system automatically at installation and first boot | Out of scope | Required long-term native capability |
| Persistent OS-wide settings controller, workload switching, service policy and scheduling coordination | Out of scope | Required long-term native capability |
| Replace or continuously override a third-party OS scheduler, services, drivers or global system configuration | Prohibited product expansion | Not applicable; implement native interfaces in BaryonOS |

Cross-platform research may investigate resource allocation, responsiveness, transitions and adaptive policies using owned test processes, isolated harnesses and explicitly approved controls. Do not confuse experimental actuation or local AI engine configuration with persistent system-wide management. Do not build an all-purpose third-party OS booster, Windows/Linux/macOS/Android settings daemon, privileged tuning service or scheduler replacement. A portable policy reference harness demonstrates contract semantics; it is not a deployable third-party OS autopilot.

The rationale is to avoid duplicating native OS subsystems, maintaining incompatible privileged control paths, and exposing users to unnecessary permission, compatibility and stability risks. BaryonOS can design capability-controlled interfaces into its own subsystems and validate changes natively.

## 2. Component-level intelligence: knowledge beyond whole-machine profiles

The unit of scientific knowledge is not an individual machine or user. A normalized hardware profile is a class of scientifically relevant component properties, topology and software compatibility context. Different physical devices can share the same profile. A previously unseen combination must be eligible for a cautious prediction based on component characteristics and interactions, without a permanent device identifier.

Model the following as versioned, independently auditable relationships rather than just a whole-system benchmark score:

| Scientific object | Required information |
| --- | --- |
| Component class and capability | CPU architecture/ISA/core and cache topology; memory controller/channels, RAM capacities and measured bandwidth/latency; GPU/VRAM, accelerators; storage and interconnects; supported power/thermal capabilities. Separate reported from measured features. |
| Parameter definition | Typed supported values, units, scope (AI engine, owned workload, host-specific test, BaryonOS-native), applicability, dependencies, effective/neutral states, change class, safety constraints and rollback. |
| Conditional component effect | Parameter/value or policy change, reference value, affected component class/property, workload and environment, direction, effect magnitude/unit, uncertainty, evidence lineage, qualification and limits of transfer. |
| Interaction | Parameter × parameter, parameter × component, component × component, or higher-order interaction with relevant workload, resource contention, topology, bottleneck and reversal context. |
| Outcome | Correct work completed, scoped quality/stability, throughput, latency distribution, deadline attainment, energy and thermal behavior where measured; missingness and negative outcomes. |
| Prediction | Applicable domain/OS/environment, candidate configuration or policy, estimated benefit/cost, uncertainty, supporting evidence, validation state, expiry/invalidation and fallback. |

A recommendation should eventually be explainable in terms of which settings are relevant to which components, under which technical conditions, and with what confidence. Controlled experiments must distinguish direct effects from indirect bottlenecks, correlations, plausible explanations and independently supported causal effects. For example, an affinity strategy may improve a cache-sensitive workload on a particular topology yet harm a mixed CPU/GPU workload. This example is hypothetical, not a measured result.

Investigate isolated changes and interactions through controlled comparisons, appropriate factorial or fractional-factorial designs, protected exploratory search, and held-out environment evaluation. Do not infer causation from a selected winner alone. Rare, old, heterogeneous and resource-limited hardware are part of the target population, with explicit uncertainty and abstention rather than unsupported exclusion or forced tests.

## 3. Autonomous generated research workloads

The common research engine must support independently generated, reproducible workload families: AI inference; office/productivity; browsing-like compute/layout; gaming/graphics/frame pacing; media and audio deadlines; compilation; CPU/cache/memory/GPU characterization; storage/I/O; IPC/scheduling; interactive responsiveness; mixed foreground/background work; idle; sustained thermal/power behavior; and changes between these scenarios.

Generate actual work on admitted hardware using controlled inputs, seeds, intensity, working-set size, arrivals, concurrency, deadlines and phase graphs. No user has to open personal apps or supply a recording of normal activity. A headless proxy is not a claim of full application or display experience. A physical measurement of generated work is empirical evidence when qualified; fabricated measurements, numerical simulations and VM evidence remain separately identified.

A parameter-to-domain applicability map directs informative experiments. Do not mechanically run two tests, or every workload, for every settings combination. Shared resource parameters can require isolated and mixed-load measurements; AI-only parameters need not undergo unrelated system benchmarks. Preserve comparable controls, justified repetitions, safe admission and negative results. Short screening and cost-aware adaptive search must not substitute for final qualification.

Test how policies respond when generated workloads change or overlap: office to game, game plus AI, interactive work plus compilation, active to idle, pressure or thermal changes. Compare safe static baselines, fixed profiles, deterministic rules and learned controllers. Evaluate detection latency, switching thresholds, dwell time, hysteresis, step sizes, reserves, transition cost, fairness, starvation, settling, rollback, tail latency, missed deadlines, throughput, energy and controller overhead. A controller must not see the hidden future schedule except in an explicitly labeled oracle comparator.

## 4. Cumulative collective knowledge and production learning

The shared knowledge store and its offline contracts are foundational development requirements, not a later optional service. Retain eligible observations and informative negative results, canonical explored cells, component effects/interactions, compatible workload-specific qualified incumbents, transition evidence and versioned predictions. Keep the best known suitable, qualified profile available throughout exploration. A slower, incompatible, unsafe, unstable or quality-regressing candidate cannot replace it. Preserve prior evidence and recovery; invalidate a profile when its evidence or compatibility fails.

Each distinct eligible explored combination is useful even if thousands come from one computer. Do not repeat equivalent exploratory cells as new discoveries or impose per-device quotas. Canonical keys use scientific context and effective parameters; temporary atomic leases and idempotent submissions reduce redundant work without persistent machine identifiers. Offline/distributed execution cannot guarantee exactly-once physical work. Required protocol repetitions and local commissioning/confirmatory checks are explicitly distinct.

The full product learning lifecycle must integrate with existing collective infrastructure, not merely train in a test environment:

1. Admit only qualified, privacy-minimized empirical observations with scientific provenance.
2. Normalize component, domain, workload and parameter features; preserve negative evidence and uncertainty.
3. Version training snapshots, fit predictors and evaluate against independent held-out hardware/software/workload/temporal strata.
4. Assess calibration, usefulness, negative transfer, unknown hardware, safety, discovery cost and operational overhead.
5. Version and authenticate artifacts; distinguish experimental, validated and production states. Promote only after applicable gates pass, retain prior good versions and support revocation/rollback.
6. Deliver compatible declarative recommendations or offline knowledge snapshots to Essential and the future BaryonOS consumer through shared versioned interfaces. Local safety, resource and quality qualification remain authoritative.
7. Feed new approved evidence back to the collective store and repeat.

Use the existing research, native, hosted and acceptance owners. The existing Cloudflare/learning lifecycle, including fixture-only integration, is not proof of authorized live participant ingestion or empirical production training. Production orchestration and real application consumption require actual end-to-end evidence, not CI success alone. No new hosting, duplicate backend, activation or third-party access is authorized by this decision.

## 5. BaryonOS native automatic settings pilot

The future BaryonOS service should choose the best known suitable policies for detected hardware, technical workload requirements and current admitted resource conditions during installation, first boot and runtime. It should safely scale supported settings and resource budgets up/down, enable/disable eligible nonessential mechanisms, and coordinate overlapping work, without requiring the user to select fixed performance modes.

Native domains include CPU core/scheduling and priorities, memory placement/caches/buffers, GPU/rendering/frame pacing, storage and I/O, IPC/batching, background services, power/thermal control and local AI. Hardware-supported security must remain subject to the Security Floor, never reduced for a benchmark score. Preserve essential services, accessibility, correctness, data integrity, user overrides and recovery.

Use a lightweight, isolated prediction/policy service, native fast-path control mechanisms, capability-mediated typed interfaces, independent enforcement, bounded changes, transactional application, stable fallback, hysteresis and rollback. Treat install/reboot-only or quiescence-required changes separately from runtime-safe changes. The controller must not become a privileged cloud, AI, shell or firmware broker. No unrestricted BIOS, voltage, timing, kernel or protection changes are authorized.

Optimize responsiveness, tail latency, smoothness, performance, efficiency and stability jointly under explicit quality and safety constraints, not maximum throughput at every instant. Maintain low overhead and safe operation when no suitable prediction exists, hardware changes, artifacts expire or the network is unavailable. The ordinary OS runtime needs neither a large language model, cloud connection nor continuous training. Use an authenticated, versioned local knowledge snapshot or lightweight predictor.

Cross-OS Autoference results are hardware-level evidence or transfer hypotheses, not proof of optimal BaryonOS policies. Native kernel, IPC, scheduler, memory, driver, rendering and service benchmarks can be developed incrementally before a completed desktop exists, with VM and bare-metal evidence distinguished. BaryonOS owns native policy application and acceptance. Autoference owns the portable scientific interface and reference harness. The BaryonOS OS does not depend on Autoference participation or contribute OS telemetry merely by consuming validated knowledge.

## 6. Participant rights, privacy and scientific boundaries

Preserve the official application model of ADR-011: no monetary charge, voluntary joining, reciprocity inside the programme without a technical access lock, and transmission only as each participant chose: automatic within the approved scope, per contribution or none. Existing MIT and other granted rights remain intact. Declining or withdrawal stops affected future participation/transmission; previously obtained profiles, user assets and independently running local AI remain protected. No account or device tracking requirement, minimum contribution quota, forced computation, advertisements or data sale.

The scientific corpus contains only approved necessary hardware/software/component/protocol/workload/parameter descriptions and qualified results with nonidentifying provenance. It must not contain actual app or browsing histories, foreground-window identities, files, personal prompts/outputs, keystrokes, screenshots, recordings, network identifiers, permanent device IDs or real behavioral timelines. Use generated scenarios, not normal user activity. A future native controller can use ephemeral technical resource/deadline/requirement signals locally without retaining or transmitting a usage history. Assess rare combinations, linkability and transport metadata; do not assume anonymity merely from removing names.

Existing independent physical-test authorization, bounded budgets, supervisor, quality gates, privacy/security/ethical/legal and licence reviews remain mandatory. No collection, access restriction, new licence, live production training, remote execution or deployment is activated by this document.

## 7. Acceptance and coordination

Reconcile this product boundary with the existing general-research audit and fixed acceptance register in PR #48 and subsequent protected integration. Keep a single authoritative task graph and existing specialist ownership. Preserve completed code, existing research protocols and evidence; do not silently reweight the progress score, award implementation credit for documentation, or rewrite the Python engine to meet the native app direction.

Required traceable acceptance includes: domain-neutral contracts with AI-specific extensions; controlled generated non-AI and mixed workloads; component/parameter applicability and conditional-effect evidence; cumulative incumbent protection and deduplication; qualified held-out transfer; verified production learning and application integration subject to activation gates; portable offline policy reference tests; and a clear BaryonOS-native handoff. Demonstrate that host adapters cannot turn research into persistent third-party OS management. Native install-time and runtime actuation, rollback, security and physical evidence belong to BaryonOS's separate acceptance, not the Autoference completion score.

The objective is a BaryonOS experience in which supported hardware and technical workloads determine safe system settings automatically and users ordinarily do not need to be system optimization experts. This is a design requirement, not a claim of universal compatibility, proven global optima or implemented adaptive behavior.
