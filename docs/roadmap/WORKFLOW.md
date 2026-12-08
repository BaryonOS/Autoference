# Parallel specialist delivery

This workflow operationalizes the fixed acceptance register in [progress.json](../progress.json) and the generated [roadmap](../ROADMAP.md). It preserves [AGENTS.md](../../AGENTS.md), the existing research roadmap, the [Essential handover](../development/essential-handover.md), ADR-002/003/004, CR-001 and existing track ownership. It grants no new physical, production, licensing, spending or external-repository authority.

## Non-negotiable product boundary

Permanent product boundary: Autoference on existing operating systems provides portable research, autonomous generated experiments, component-level discovery, collective contributions and direct local AI optimization, including validated AI inference profiles. Supported settings may be changed only for specifically authorized, bounded, temporary, reversible controlled experiments, with independent safety and verified restoration. Autoference must not become a general-purpose persistent third-party OS optimization controller, system-wide adaptive configuration service, scheduler replacement, OS-service manager or continuous third-party OS policy enforcer. This is a strategic and architectural exclusion, not deferred implementation. Full autonomous system configuration and continuous adaptive OS policy enforcement are exclusively native BaryonOS functionality, through its kernel, drivers, system services and capability-controlled interfaces, with independent per-domain validation. Autoference may provide portable, declarative predictive knowledge and a bounded reference consumer/harness, never native BaryonOS actuation or third-party persistent policy control.

## Assignment and ownership

- The maintainer assigns a specific task ID (for example H02.1) to one chat or assigns one specialist track to a continuing chat. A track owner may take the next eligible task within that track only; a different chat may own an independent task within it after explicit coordination.
- Before any work, read AGENTS.md, the task and prerequisite criteria, relevant ADRs, current main, open PRs and CI, and existing handover. Reconcile old checkpoints with GitHub. If a task already has an owner/PR, coordinate instead of duplicating work.
- Prerequisites are specific task IDs, not entire preceding tracks. The dependency waves are advisory; tasks with completed dependencies may run concurrently. Interface/fixture work may be split into a separately reviewed slice if an integration dependency is not yet available; do not mark the original task done early.
- Use one small reviewable branch/PR for one task or a documented inseparable slice. Include task ID in title and record precise paths, interfaces, assumptions, tests, results and remaining blockers. Preserve current owners' PRs. Coordinate changes to shared locks, contracts, workflows and handover; do not force-push or bypass rules.
- F owns cross-track contracts and integration policy, not the specialists' implementations. H provides capability/resource evidence; M provides model inventory/ownership; R owns execution authority; O owns scientific qualification; C owns hosted service and training; L owns native client; U owns presentation; S owns independent review/policy coordination; P owns release/platform proof; W owns generated workloads, experiment-only policy studies and the portable BaryonOS interface; O owns shared scientific search and incumbent mechanisms; R owns independent generic and inference enforcement. An integration boundary does not authorize an owner to rewrite another track.
- A central PR/progress guard handles merge admission and formal acceptance only. It must not duplicate existing merge-queue automation or specialist work. The task owner remains responsible for review feedback, conflicts and CI. Continue another eligible owned slice rather than waiting on CI when possible.

## Definition of done and acceptance

1. The owner implements the exact scope, documents limitations, runs appropriate positive/negative tests and records observed results. Routine CI stays software-only; never download weights or run GPU inference there.
2. Use the actual PR head and protected merge-group evidence. A green check is not automatically functional, physical or independent review evidence. Record source commit, paths, PR and run links, target/device class, protocol and relevant limitations. No credentials, private paths, identifiers or raw personal data.
3. Put an append-only task assessment in [assessments](../progress/assessments/README.md) using a unique date/task/slug filename; do not edit the shared register for routine progress. A status proposal has no effect on score until reconciled by the central guard.
4. The central guard verifies merged source and evidence, updates task status in progress.json, marks a criterion accepted only when ALL its tasks and required evidence are satisfied, and regenerates views: python3 tools/progress.py --write; python3 tools/progress.py --check. It may reopen a criterion on regression. No partial points. A new task or scope/weight change requires a documented rubric version change, not hidden denominator inflation.
5. The central guard reconciles current PRs and stale assignments, publishes the next eligible queue and ensures existing Essential and other handover records remain current. A blocked external authorization does not block unrelated software work.

Evidence labels: source inspection; software/fixture test; target build; native runtime test; physical hardware; independent review; authorized live service. Keep labels distinct. The checker validates references/structure and generated consistency, not technical truth. The official product participation terms, operational collection/training, physical workloads, paid services and signing/store access retain their existing approval gates. A synthetic closed loop is never empirical evidence.

## Copy-ready chat assignment

Replace TRACK and TASK_ID with the desired identifiers; use the live roadmap and register rather than copying a stale task description.

> You own Autoference track TRACK, task TASK_ID in BaryonOS/Autoference. Read AGENTS.md, docs/ROADMAP.md, docs/PROGRESS.md, docs/progress.json, docs/roadmap/WORKFLOW.md and the relevant architecture and existing handover. Reconcile current main, prerequisites, open PRs and CI before coding. Continue any existing owned implementation; do not duplicate other work. Implement only the task's deliverable, satisfy every acceptance clause, preserve Rust-first, scientific, privacy, safety and ownership invariants, use minimal code and negative/regression tests, and submit a small protected PR with the task ID. Record a unique assessment with exact evidence and update your own handover. Do not award points or bypass checks. Do not implement persistent third-party OS optimization, activate production research, run unauthorized physical tests, change external repositories or claim work you did not execute. If blocked, record the exact blocker and identify the next eligible owned task; do not invent evidence.

## Result-oriented milestones (not percentages)

| Milestone | Exit outcome | Main gates |
|---|---|---|
| A0 | Reproducible foundations and coordinated delivery | F01–F04, H01, M01–M03, O01, C01, U01, P01 |
| A1 | One native, independently guarded Linux reference inference path | H02–H03, R01–R05 |
| A2 | Complete local native optimization, verified model lifecycle and usability | H05, M04–M06, O02–O05, U02–U03 |
| A3 | Offline collective client/backend loop with empirical-format contracts and review readiness | C02–C05, C07, L01–L03, L04.1/L04.3, S01–S03, S04.1 |
| A4 | Authorized collective pilot and empirical comparative study | O06, C06, L04.2, W06–W07 |
| A5 | Maintainable product release and support expansion | U04, S04, P02–P04, R06 |
| A6 | General research, generated workload experiments, component effects and portable BaryonOS consumer (parallel from foundations) | H04, O07, C07, W01–W08 |

Milestones may overlap; dependencies in the register prevail. A6 starts alongside A0/A1, not after A5; general workload execution depends on generic safety evidence, not completed inference. No persistent third-party OS optimizer is in any milestone. An experimental local build may be usable before the official collective product is authorized. No milestone grants production authorization or universal support. 100 points includes the stated target platform work, not actual BaryonOS-native integration: that is a separate cross-project follow-on requiring its own authorization and physical evidence. Further research hypotheses, DOI registration, advanced algorithms and unproven new device classes are not silently part of the denominator; document future scope decisions separately.
