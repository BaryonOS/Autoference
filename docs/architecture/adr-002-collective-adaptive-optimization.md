# ADR-002: Collective adaptive optimization and best-known profiles

- **Date:** 2026-12-08
- **Status:** maintainer-directed architectural requirements; implementation and operational validation pending.
- **Scope:** Autoference development and a future, independently validated BaryonOS integration.
- **Related decisions:** [ADR-001](adr-001-reciprocal-participation.md), [CR-001](reciprocal-research-participation.md), [persistent local research](persistent-research-v019.md).

**Core principle: Learn collectively. Optimize individually.**

## Context and decision

Autoference is the first research instrument for a collective adaptive hardware optimization architecture. It must provide immediate local value: select the fastest known locally compatible inference configuration that meets the applicable quality, safety and stability requirements. Each new, valid experiment expands knowledge of hardware/software capabilities and the feasible parameter space. The longer-term objective is to learn component-level relationships and interactions that can inform a predictive hardware optimization module for BaryonOS.

The collective knowledge store is a foundational development priority **now**, not an optional feature to postpone until after the optimizer is mature. Design and implement its versioned data model, local/offline reference store, interfaces and tests alongside local optimization development. Support a future shared service through the same contracts; actual hosted deployment, external transmission and participation/access policy require the separate approvals and safeguards in CR-001. Existing local physical validation must continue without dependence on any service.

[ADR-004](adr-004-mandatory-reciprocal-participation.md) supersedes the earlier two-mode product policy: the intended future official research application is free through informed, mandatory reciprocal contribution, subject to rights clearance and legal/privacy/security/ethical approval before activation. Existing MIT rights, current local software, safe offline operation, default-deny transmission before authorization and independent local execution authority remain unchanged. No hidden collection or mandatory contribution quota is introduced.

This decision supersedes earlier *development sequencing* that treated the collective architecture solely as a deferred parallel programme. It does not authorize collection, service deployment, a change to participation rights, changes in the BaryonOS repository or relaxation of any scientific or safety gate.

## 1. Preserve the best known configuration

Maintain a durable, versioned **quality-qualified incumbent** separately from the active exploration candidate, current screening winner and prediction. A best-known profile is scoped to the comparable execution context: normalized hardware capabilities; relevant software, engine, driver and firmware versions; model identity and numerical representation; workload, context capacity and actual occupancy; benchmark/quality protocol and objective version.

- Start with the best applicable evidence, not an arbitrary new search. Prefer a compatible locally validated incumbent; consider stronger applicable collective profiles as candidates for guarded local activation. With no eligible knowledge, establish the safe reference.
- Compare candidates using the same measurement and objective definitions. Define throughput (including prefill/decode distinctions), latency, stability, resource constraints and any energy trade-offs explicitly. Retain appropriate Pareto alternatives when the optimum depends on workload or priorities.
- Promote a candidate only after required quality, safety, compatibility and stability gates pass, and an eligible comparable measurement supports improvement under the declared objective and uncertainty rules. Screening results, predictions and quality failures never displace a qualified incumbent.
- Store the previous incumbent and evidence lineage; make promotion transactional, recoverable and auditable. A failed trial, interrupted campaign, unfavorable search or restart must not erase the best eligible profile.
- Recheck current resource admission and compatibility before applying a profile. Preserve a safe fallback, revert failed activation, and revoke or quarantine an incumbent whose evidence becomes invalid or whose environment is no longer compatible. This is not a promise of monotonically increasing observed speed under changing conditions.
- Never claim a global optimum, universal speedup or general quality equivalence from limited tests. Current smoke qualification is not proof of no general quality loss. A versioned quality protocol must define what preservation means, with stronger applicable validation before stronger claims. No performance gain may justify a quality, security or stability regression.

Research explores alternatives; the user-facing result is the best eligible configuration, not the last experiment or the best unqualified screening score.

## 2. Logical collective knowledge architecture

The following are required logical responsibilities, not selected storage products or deployed services.

| Component | Responsibility |
| --- | --- |
| Hardware and Software Registry | Normalized component capabilities, architecture, topology, interconnects, memory and relevant software versions; distinguish discovered capabilities from transient admission. |
| Experiment Registry | Versioned canonical identities, coverage, attempt state, claims and completion. |
| Results Store | Eligible Autoference observations, negative outcomes, coded failures, measured uncertainty, provenance, correction lineage and quarantine state. |
| Optimal Profile Store | Best quality-qualified profiles per comparable context, objective and validation scope, with evidence links and fallback history. |
| Predictive Knowledge Store | Versioned derived features, component interactions, predictive models, applicability, uncertainty and evaluation records. |
| Coordination and Recommendation Interfaces | Typed, declarative, compatibility-scoped candidates and complementary experiment reservations; no remote execution authority. |

Support the same logical contracts for local persistence and future collective coordination. Keep private raw execution logs, local identifiers and paths outside any contribution payload. Preserve existing explicit local resume semantics until a separately reviewed knowledge-reuse policy is implemented and tested. A cached local profile must remain available when a service is unavailable or participation ends.

## 3. Identity, deduplication and experimental coverage

Identify the scientific configuration, not the participant or their physical machine.

- Use versioned, deterministic keys derived from canonical normalized **experiment content**: relevant hardware/software/model/workload/protocol/objective context and effective inference parameters. Define units, ordering, defaults, neutral/inactive parameters and canonicalization before hashing (for example with SHA-256); do not hash serial numbers, MAC addresses, hostnames or other identifying attributes.
- Equivalent effective configurations must have the same exploration key. A temporary GPU admission change must not masquerade as a permanent hardware identity change. Relevant actual execution conditions and capability differences must remain distinguishable for scientific interpretation.
- Check compatible local and eligible shared evidence before selecting an exploratory experiment. Completed eligible exploration cells must not be needlessly repeated. An authenticated future coordinator may use atomic, expiring claims on experiment keys, idempotent submissions and conflict handling to avoid simultaneous duplicate work. Claim tokens must be short-lived and must not become persistent participant/device identifiers.
- Keep a distinction between an exploration cell and the evidence/attempt records that support it. An interrupted or invalid attempt is not a completed valid measurement. Do not retry unsafe attempts automatically; follow the existing review and safety policy. Offline or distributed failures preclude an absolute exactly-once physical execution guarantee; reconcile duplicates without double-counting novel coverage.
- Thousands of distinct valid experiments from one machine are thousands of useful explored configurations. Do not cap or devalue a contribution merely because it comes from the same machine. No permanent device, installation, account or cross-profile research-unit identifier is required for the primary optimization objective.
- Separate scientifically required measurement repetitions within the existing protocol, baseline establishment, commissioning/compatibility checks, explicitly justified confirmatory validation and re-evaluation after relevant drift from redundant exploratory scheduling. Preserve evidence of why any repeat is required; do not silently schedule identical exploratory cells as fresh discoveries.
- Count distinct explored cells, feasible cells and qualified improvements separately. Without device identifiers, do not claim independent physical-device counts or independent-device replication from experiment counts. Restrict conclusions where privacy-compatible evidence cannot establish independence.

## 4. Privacy, provenance and integrity

The scientific database must contain only approved, necessary hardware/software/model/workload/parameter descriptions and results, with nonidentifying scientific provenance. No permanent machine or installation IDs, personal prompts or outputs, private model paths, accounts or personal data belong in the scientific corpus. Do not derive identifying hardware fingerprints. A normalized hardware profile key is a shared description of a configuration class, not an identity for its owner.

Apply CR-001's allowlist, preview, affirmative authorization, server-side validation, rare-profile/linkability assessment, no research IP retention, withdrawal, and legal/ethical/security gates. A combination of non-directly identifying fields can still be identifying; do not assert anonymity before review. No raw runtime database or telemetry stream may be exported. Separate any future access/transport administration from research data; do not introduce a persistent identifier to coordinate work.

Admit only demonstrably Autoference-generated empirical evidence under identified protocols and revisions. Exclude predecessor benchmarks, unrelated external results and synthetic fixtures from the empirical corpus and predictive training/evaluation. Keep simulations separately labeled. Preserve meaningful failed/negative results without converting unmeasured performance to zero. Reject or quarantine invalid, stale, unverifiable or manipulated submissions; recommendations must not silently bypass independent local gates. No self-reported result alone establishes proof of execution.

## 5. Predictive learning and search policy

Use the complete eligible evidence (not only winning profiles) to improve configuration selection, feasibility prediction, interaction discovery and expected information gain per unit of cost. The system should reduce time to a better quality-qualified local profile rather than merely maximize experiment count.

1. Retrieve exact compatible profiles and their qualified incumbents.
2. Where exact evidence is absent or insufficient, propose candidates from similar hardware and component-level features, with calibrated uncertainty, applicability predicates and the option to abstain.
3. Retain a protected independent random, novelty and interaction exploration allocation; existing knowledge is not a permanent exclusion rule.
4. Prioritize complementary, informative unknown configurations and adapt to the actual authorized time and resource budget.
5. Learn and evaluate hardware-component and cross-component interactions, including CPU architecture, cache, memory/VRAM bandwidth, interconnect, GPU offload, topology and software/backend dependencies. Start with interpretable baselines and compare more complex predictors only when evidence warrants them.
6. Version training evidence and evaluation strata. Test unseen hardware/software families, sparse evidence, negative transfer, uncertainty calibration, drift and quality-qualified target attainment at matched total cost. Do not leak held-out evidence into training or equate correlation with causal effect.

## 6. BaryonOS integration direction

[ADR-006](adr-006-baryonos-exclusive-adaptive-engine.md) specifies the complete product strategy, component-effect knowledge, autonomous generated research and exclusive native BaryonOS automatic settings pilot. The host applications research and optimize local AI; they do not permanently manage third-party operating systems.

The eventual BaryonOS hardware adaptation module should detect capabilities during installation and select a safe, compatible initial policy; during runtime it should adapt to actual workload, memory/resource availability, thermal and power conditions, and relevant hardware or software changes. A versioned, portable prediction interface and knowledge snapshots should enable operation without a network dependency. Use bounded, reversible policy changes, trusted local enforcement, monitoring, hysteresis where needed, stable fallbacks and recovery.

Potential future OS domains include scheduling, memory allocation/locality, IPC batching, GPU and I/O scheduling, rendering responsiveness, energy policy, local AI and hardware-supported security. The objective is the best achievable combination of responsiveness, performance, efficiency, safety and stability, subject to non-negotiable security and data-integrity constraints. Do not disable protective controls to improve a benchmark.

AI inference results are evidence about the tested inference domain, not proof of optimal kernel, driver, scheduler, IPC, storage or UI policy. Each OS domain requires its own compatible measurements, objective, safety rules, applicability validation and promotion gates. The BaryonOS module remains a proposed integration, not implemented OS behavior or an authorization to change another repository.

[ADR-003](adr-003-autonomous-workload-research.md) and [AW-P1](../../research/protocols/autonomous-workload-v1.md) specify autonomous generated workload research, domain-specific measurement and transition-policy validation as the path toward this future integration. The research engine must not record actual user behavior. Real measurements of generated tasks and simulated result fixtures remain distinct.

## 7. Development and verification gates

P0 foundation: versioned knowledge-store contract, normalized context and canonical exploration identities, transactional results/incumbent persistence, idempotence, local lookup and fallback, quality/provenance eligibility, and privacy boundaries. Build and test a local/offline reference implementation now; no network dependency for existing private operation.

P1: test declarative recommendation and claim/lease contracts offline, evidence admission, expiry, duplicate and conflict recovery, negative outcomes, invalidation, compatibility and drift handling. Design the future official app's participation interface under ADR-004, with default-deny transmission before authorization. Develop and activate operational participation and the production service only under the separate CR-001 and ADR-004 review and authorization gates.

P2: evaluate component-level transfer and predictive methods on approved evidence; measure time, energy, unique coverage, quality-qualified attainment, uncertainty and negative transfer. P3: define a portable consumer contract and independently validate BaryonOS-specific policies before any integration/activation.

Required regression cases for future implementation include: poorer or failed candidate cannot replace incumbent; interrupted commit/restart preserves incumbent; incompatible/stale evidence cannot be applied; empty or unavailable store preserves safe local operation; equivalent inactive parameter sets deduplicate; changed material context does not falsely deduplicate; competing claim/replay/expiry behavior; negative outcomes preserved; disallowed identifying fields rejected; predicted candidates cannot bypass authorization or independent supervision; quality failure never promoted. Use labeled synthetic fixtures in software CI, not physical-performance claims.

No database implementation, API endpoint, service, physical benchmark, optimization improvement or BaryonOS integration is claimed by this document. Storage engine, deployment, funding, legal basis, exact access policy, prediction algorithm and general-quality thresholds remain open decisions.

## Scope clarification (ADR-005)

Permanent product boundary: Autoference on existing operating systems provides portable research, autonomous generated experiments, component-level discovery, collective contributions and direct local AI optimization, including validated AI inference profiles. Supported settings may be changed only for specifically authorized, bounded, temporary, reversible controlled experiments, with independent safety and verified restoration. Autoference must not become a general-purpose persistent third-party OS optimization controller, system-wide adaptive configuration service, scheduler replacement, OS-service manager or continuous third-party OS policy enforcer. This is a strategic and architectural exclusion, not deferred implementation. Full autonomous system configuration and continuous adaptive OS policy enforcement are exclusively native BaryonOS functionality, through its kernel, drivers, system services and capability-controlled interfaces, with independent per-domain validation. Autoference may provide portable, declarative predictive knowledge and a bounded reference consumer/harness, never native BaryonOS actuation or third-party persistent policy control.
