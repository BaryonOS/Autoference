# Scope reconciliation and requirements traceability — 2026-12-08

Reviewed Autoference main `84a16e7fc3a5ada14546d15ae71f579dada076e8` (including #46 historical local learning and #47 acceptance register); source inspection, existing PR/CI evidence and repository documentation only. This is a targeted architectural audit, not a line-by-line security review or physical benchmark. See [ADR-005](../architecture/adr-005-general-adaptive-optimization.md), [ADR-002](../architecture/adr-002-collective-adaptive-optimization.md), [ADR-003](../architecture/adr-003-autonomous-workload-research.md), [ADR-004](../architecture/adr-004-mandatory-reciprocal-participation.md), [CR-001](../architecture/reciprocal-research-participation.md), [AW-P1](../../research/protocols/autonomous-workload-v1.md) and [collective protocol](../../research/protocols/collective-learning-v1.md). ADR-001 is historical, not conflicting current authorization.

Status distinguishes documented requirements (D), implemented scoped software (I), partial implementation (P), missing implementation (M) and inconsistent/underspecified planning (G). D is not I; fixtures are not empirical evidence.

| Requirement | Status / current evidence | Gap and revised work packages |
|---|---|---|
| General research, AI first application, BaryonOS ultimate consumer | D: ADR-002/003; G: v1 rubric only 5 points for W | ADR-005; revised F/H/O/C/W rubric, W01/W04–W08 |
| Transparent reciprocal utility/reCAPTCHA analogy, useful product before OS | D: CR-001/ADR-004; G: overarching product explanation insufficient | ADR-005; U02.1/U04.3, S03.1; no hidden collection or rights changes |
| Automatic discovery, reuse, model recommendations, model management | P: native/core, native/models, #44/#45 | H02/H05/M04–M06/U02, R/O; no real inference/download claim |
| Domain-neutral experiment schema and independent shared research core | G/M: datasets/schemas/experiment-v1.schema.json requires model/context/KV; native/core and contracts focus on inference | W01.1/W04.1–3, C02.1/3, O07.1/2, R02.1/2; preserve v6 as extension |
| Components, topology, memory/interconnect, power/thermal | D/P: ADR-002 and native/core/src/hardware.rs aggregate inventory | H02–H04, C07.1/2; measured features and conditional applicability |
| Parameter effects, interactions, bottlenecks, reversals, causal distinction | D/M: ADR-002 §§5–6; AW-P1; local optimizer and fixture learning are not general effect store | C07.2, O07.3, W07.1–3; controlled and held-out evaluation |
| All generated workload families, mixed/idle/sustained/transition research | D/M: ADR-003 and AW-P1 list scenarios; no general executable runner | W01/W04/W05/W02; per-family proof with generated work, not simulated performance |
| Domain-aware selection, no forced irrelevant tests | D/P: ADR-003 and local optimizer | W04.3, O07.3, W07.1; cost/coverage and applicability |
| Multi-objective and adaptive policy optimization | D/M: AW-P1 §6; old W02 only broad tasks | W06.1–4, O07, W02; thresholds/hysteresis/dwell/overhead/rollback |
| Cumulative negative/novel evidence; no redundant runs, high contribution volume allowed | D/P: ADR-002/CR-001, local_knowledge.py and fixture ledger | O07.2, C03/C07.1, L02.3, W04.3; unique cells distinct from justified replication |
| Exact profile plus unseen/rare/old hardware generalization | D/P: collective questions H-11/H-16/H-19–21, fixture predictor | C04.2/4, C07, W07.3, C06.5; subgroup calibration and abstention |
| Full empirical training, independent evaluation, signed production promotion | P: fixture-only collective/cloudflare/closed and collective/learning; worker.mjs denies service | C02–C06; model states, budgets, holdout and controlled rollback |
| Application automatically integrates knowledge and eligible contribution | P: #46 local historical hypotheses; fixture parsing, not guarded optimization or live transport | O02–O05, L01–L04 including general domain, U04.3, C06.4 |
| No observation of actual user activity, no persistent device IDs | D/P: ADR-003, CR-001, bounded native discovery | S01/S02, L02, W04–W06; approved minimization and independent review |
| Native lightweight offline BaryonOS prediction and safe adaptive authority | D/M: ADR-002/003 direction; no native consumer proof | W03.1–3, W08; verified portable reference, no LLM/cloud requirement |
| Installation/boot, runtime mixed workloads, changes, user override and recovery | D/M: ADR-002/003; insufficient lifecycle-specific acceptance in v1 | W06/W08; independent authority and local rollback, explicit OS validation handoff |
| OS security, correctness, accessibility, essential services and overhead | D/M: architecture and safety policy | S01.3/S02.3, W06, W08; negative tests and independent review |
| Research hypotheses beyond inference | D: AW-P1 plus collective H-09–22; G: adaptive/causal/domain coverage hypotheses not individually traceable | New prospective GR hypotheses, W07 and C06.5 |
| Licensing, purpose-limited reciprocal participation, offline and withdrawal | D: ADR-004/CR-001; I: no live activation | S03/L03, C06; no automatic change to current MIT or separate project |
| Maintained roadmap, acceptance and evidence | I: #47 merged; G: scope weights and general core dependencies | Rubric v2 with fixed denominator, explicit new acceptance tasks; F04 |

## Cross-project boundary

Read-only review of BaryonOS at `5d2fe7a1577c469cb2ad84aae896985fa43144c2`: [architecture](https://github.com/BaryonOS/BaryonOS/blob/5d2fe7a1577c469cb2ad84aae896985fa43144c2/docs/ARCHITECTURE.md), [privacy contract](https://github.com/BaryonOS/BaryonOS/blob/5d2fe7a1577c469cb2ad84aae896985fa43144c2/docs/LOCAL-PRIVACY-CONTRACT.md) and [local AI proposal](https://github.com/BaryonOS/BaryonOS/blob/5d2fe7a1577c469cb2ad84aae896985fa43144c2/docs/implementation/LOCAL-AI-L01-PROPOSAL.md). Independent capability microkernel, isolated services and on-device AI imply a narrow authorized native controller, not a privileged cloud or AI broker. The inspected architecture does not establish an integrated Autoference adaptive engine. W03/W08 deliver the interface and portable conformance evidence; native scheduler/IPC/memory/driver/UI behavior and policy enforcement must be tested separately in BaryonOS. No changes to BaryonOS are made or authorized here.

## Remaining uncertainties

The empirical corpus, live hosting/training approvals and operation, physical generalization, causal effects, representative workload coverage, practical margins, controller overhead and native OS behavior are not established. Legal/ethical/privacy/rights/security review and separate maintainer approval remain gates. No numerical performance improvements, universal compatibility, lawful mandatory participation or cost savings are inferred. Research and software implementation can proceed in parallel; physical/activation decisions remain separate.
