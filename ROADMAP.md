# Research and development roadmap

[ADR-005](docs/architecture/adr-005-general-adaptive-optimization.md) clarifies the general research purpose: AI is the initial consumer domain, not the boundary. Domain-neutral scientific primitives, generated multi-domain workload research, component effects and adaptive-policy evaluation are parallel foundational obligations. The [scope audit](docs/audit/general-research-scope-20261208.md) maps these requirements to the revised execution register. See [GR-P1](research/protocols/general-adaptive-optimization-v1.md) for prospective research questions.

The fixed product acceptance rubric and chronological specialist task graph are maintained in [docs/ROADMAP.md](docs/ROADMAP.md), [docs/PROGRESS.md](docs/PROGRESS.md) and [docs/progress.json](docs/progress.json). This document retains the research direction and methodology; it does not duplicate the fixed progress score.

## Consumer application track

The native Rust/Tauri application and shared local exploration interface are developed alongside ADR-002 P0, not after it. See [native foundation](docs/architecture/essential-native-foundation.md). The local qualified-profile store, native read-only inventory, preferences, partial hardware/model metadata discovery and scientific identity/qualification contract tests are implemented. Unsigned desktop development packages have been generated and the extracted Linux package has passed a window-mapping test. Verified recommendations, full evidence-lineage parity, guarded activation/rollback, model management, native inference and production distribution remain gated. All new consumer backend functionality is Rust-first, with TypeScript/HTML/CSS presentation and no production Python requirement. See the [persistent development handover](docs/development/essential-handover.md) for verified integration state and next actions; no physical inference or cross-platform safety is implied.

This is a prioritized research plan, not a claim of implementation or delivery dates.

1. **Physical feasibility and instrumentation.** On explicitly authorized Linux hardware, verify cgroup enforcement, model identity, actual allocations, log and counter semantics, GPU placement, abort recovery and MTP. Retain negative results and refuse unsafe configurations. No performance claim until repeat measurements exist.
2. **Reproducible reference studies.** Freeze a comparable Q8_0 baseline and measured workload set. Compare the hybrid policy with manual, random and one-factor-at-a-time baselines under equal wall budgets and paired seeds. Establish effects and uncertainty across independent runs; retain all attempted trials.
3. **Interaction and screening validity.** Quantify pair coverage, factorial aliasing, workload-dependent rank reversals and the cost of model reloads. Add more occupancy levels only when safe; distinguish capacity from occupancy. Establish a separate general-quality/non-inferiority protocol.
4. **Portable execution and data.** Introduce a namespaced adapter interface without weakening supervision. Test other Linux devices before additional OS backends, then define equivalent isolation requirements for Windows/macOS. Implement sanitized schema export, reproducible figures and measurement validation.
5. **Optimization comparisons.** Evaluate BOHB, SMAC, formal QD/MAP-Elites, Sobol sampling, calibrated uncertainty, empirical bottleneck selection and transfer learning against the current approach. Compare discovery cost, not just winning score.
6. **Archival publication.** Freeze immutable versioned software and reviewed datasets, validate citation metadata, verify rights and obtain approval before registering a DOI or external archival service. Seek independent replication; publish negative findings and methodological limitations.

## Persistent local research (0.1.9 development)

See [the persistent research architecture](docs/architecture/persistent-research-v019.md). Explicit budgets, bounded adaptive selection, campaign membership and compatible reconstruction are software work; long-duration physical reliability, calibration against actual allocation telemetry, multi-fidelity rank transfer, independent replication and fully bounded accumulation/reporting remain empirical or engineering gates. No collective service is needed.

## Foundational development track: collective adaptive optimization

Closed fixture integration is implemented and tested; see the [implementation and verification ledger](docs/architecture/collective-closed-loop.md). The next independent engineering steps are review of the real scientific wire schema and provenance, production-role transport, real cloud acceptance within verified allowances, and native client integration. The independent assessments and approval boundary remain unchanged.

[ADR-002](docs/architecture/adr-002-collective-adaptive-optimization.md) makes the collective knowledge architecture a current development priority, alongside local safety and physical validation. This is not a hosted deployment or a change to initial local release gates.

- **P0 — local/offline knowledge foundation:** versioned knowledge-store contracts, canonical experiment identity, transactional evidence and best-known quality-qualified profiles, local lookup and safe fallback, provenance/eligibility and privacy boundaries. Protect the incumbent throughout exploration and avoid redundant exploratory cells. Add offline regression coverage now.
- **P1 — coordination and transfer contracts:** offline claim/lease, idempotence, declarative recommendations, admission, invalidation and compatibility tests. External service or collection remains separately gated.
- **P2 — component-level prediction:** evaluate transferable hardware interactions, uncertainty, quality-qualified attainment and discovery cost; preserve independent exploration and all eligible negative evidence.
- **P3 — future BaryonOS consumer:** portable predictive knowledge interface and independently validated OS-domain policies for install-time and runtime adaptation; no changes to BaryonOS are authorized here.

## Foundational development track: autonomous workloads and adaptive policies

[ADR-003](docs/architecture/adr-003-autonomous-workload-research.md) and [AW-P1](research/protocols/autonomous-workload-v1.md) define generated, reproducible scenarios that run without human application use or behavioral data collection. Develop incrementally without blocking existing AI optimization.

- **P0 — shared contracts and runner foundation:** domain/workload/parameter and metric definitions, autonomous workload generation, privacy boundary, independently supervised resource limits and ADR-002 incumbent persistence. Rust is the proposed portable workload-core direction, not a rewrite mandate.
- **P1 — initial physical research capability:** bounded CPU/cache/memory, wakeup/IPC and mixed-load probes; deterministic workload transitions, static/adaptive comparisons, controller overhead and safe rollback. Physical execution requires separate local authorization.
- **P2 — workload and platform expansion:** supported graphics/GPU, storage, audio/video and capability-aware OS adapters, held-out scenarios, representativeness and component-transfer validation.
- **P3 — native BaryonOS:** domain-specific kernel/service/driver/UI benchmarks and validated install-time/runtime adaptation. No dependency on a completed desktop; no cross-OS performance claim without native evidence.

## Official app participation, licensing and hosted programme governance

[ADR-004](docs/architecture/adr-004-mandatory-reciprocal-participation.md) adopts the intended free-through-contribution official product with no permanent nonparticipating mode. Existing MIT rights and the current local research software remain unchanged. Before activating the new product conditions, obtain rights clearance, reviewed source-available licence and terms, and independent legal/privacy/ethical/security approval. Design the participation lifecycle and consent/authorization, withdrawal and offline resilience with synthetic fixtures; do not implement a production lock or external transmission yet.

The hosted programme remains subject to its existing governance and release gates. Its binding requirements and unresolved decisions are defined in [CR-001](docs/architecture/reciprocal-research-participation.md), with the [current participation decision](docs/architecture/adr-004-mandatory-reciprocal-participation.md), [research register](research/questions/collective-learning.md) and [prospective protocol](research/protocols/collective-learning-v1.md).

- **Governance and privacy design:** establish data-purpose inventory, minimization, re-identification threat model, rights and withdrawal, mandatory reciprocal official-app access and legal conditionality assessment, independent legal/ethical/security review and stewardship options. No data collection or access rules are approved at this stage.
- **Offline validation and collective prediction research:** design versioned contribution/provenance checks, duplicate and anomaly handling, simulation and approved evidence evaluation; compare hardware representations, transfer, global surrogates, federated alternatives and privacy–utility tradeoffs. Explicitly assess zero/sparse-history operation, hardware/participant imbalance, negative transfer, drift-aware eligibility, and calibrated uncertainty/abstention. Exclude predecessor benchmark measurements from the initial collective corpus and predictive training.
- **Participation interface and controlled service design:** offline knowledge and declarative contracts are foundational work; prototype the required future participation lifecycle offline. Only after separate authorization and review, develop operational preview/authorization controls, default-deny transmission before acceptance, automatic eligible contribution within approved scope, withdrawal, safe outage handling, account-free alternatives and governed hosted storage. No deployment is implied.
- **Separately authorized pilot and evaluation:** test privacy, withdrawal, security, validation, negative transfer, coordination and discovery efficiency against independent local baselines. Validate on previously unseen hardware/software strata; compare local-only and collective optimization at matched wall-clock and computational budgets, and at a fixed validated target. Measure actual end-to-end time, energy and experimental cost with explicit service, source-evidence and amortization boundaries. Advance only after gates and evidence, not assumed benefit; publish justified, rights-cleared results and negative findings. See H-18–H-22 in the collective register for the additional prospective tests.

No mandatory contribution frequency, access renewal, retention period, hosting provider, authentication mechanism or global learning algorithm is selected.

Open uncertainties and current evidence are tracked in [research registry](research/results/evidence.md). Priorities can change in response to evidence, not merely attractive benchmark scores.
