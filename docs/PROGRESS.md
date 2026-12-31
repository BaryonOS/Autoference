# Autoference — progress and acceptance

![Fixed acceptance progress](assets/progress.svg)

**Current score: 17/100 (17%).**

Assessment: 2026-12-31 at source commit [de46e23b](https://github.com/BaryonOS/Autoference/commit/de46e23bcf649ced829d4f4f4722295ceae60508).
Rubric v2 and all weights are unchanged. Every open task and gate was compared with the evidence on main. The score falls from 18 to 17: gate R01 is reopened. The acceptance of its task R01.2 says that production launch remains disabled until R02, but the application starts a local model on Linux since #423 and on Windows x86-64 since #456, while R02 is open. The maintainer authorised that launch within limits; the authorisation does not meet the unchanged acceptance text. The lifecycle tests of R01.2 still pass, but one clause of its acceptance is not met. Its record stays done as an explicit exception, because reopening it would invalidate the finished R03.1 and the tasks that build on it; the maintainer decides. The gate can be accepted again when R02 is accepted. Five tasks are done: H02.1, R06.1, O03.2, L01.1 and S01.3. They complete no gate and add no points. Twelve tasks with finished prerequisites are recorded as in progress. No physical, independent-review or production gate is claimed. Twelve tests that need a delegated cgroup return early in hosted CI, so their hosted pass is no evidence. Earlier reconciliations remain in the history of this file and in the append-only assessments.

Fixed 100 weighted acceptance points for Autoference as the general-purpose autonomous distributed hardware/software optimization research platform, its immediately useful native Essential AI application, collective empirical knowledge lifecycle, multi-domain workload and adaptive-policy research, and a verified portable BaryonOS consumer interface/reference harness. Actual native BaryonOS integration, OS policy enforcement and per-device OS validation belong to the separate BaryonOS project and are explicitly not claimed by 100/100 here. No elapsed-effort percentage, universal hardware guarantee or security score. Permanent system-wide configuration and runtime OS policy enforcement are BaryonOS-exclusive. Autoference on third-party operating systems performs local AI optimization and authorized, bounded, reversible controlled experiments only; it must not become a persistent third-party system optimizer, scheduler replacement or general OS-service manager.

Accepted gates receive their full fixed weight; open gates receive zero. Implementation status is separate from acceptance. Regressions may reopen a gate. The generator verifies structure, evidence references and consistency, not technical sufficiency, independent reviews or physical test results.

| Track | Accepted | Weight | Gates accepted | Tasks done |
|---|---:|---:|---:|---:|
| F — Foundation, contracts and integration | 6 | 6 | 4/4 | 6/6 |
| H — Hardware and resource characterization | 3 | 10 | 2/5 | 3/8 |
| M — Model advice and model management | 3 | 8 | 3/6 | 7/10 |
| R — Native runtime, inference and independent safety | 0 | 10 | 0/6 | 5/14 |
| O — Shared scientific optimization and inference validation | 2 | 12 | 2/7 | 5/17 |
| C — Collective infrastructure and machine learning | 1 | 14 | 1/7 | 1/21 |
| L — Collective application integration | 0 | 6 | 0/4 | 2/11 |
| U — Orbitaal, onboarding and user experience | 1 | 5 | 1/4 | 2/9 |
| S — Security, privacy and governance | 0 | 7 | 0/4 | 3/11 |
| P — Platform support, packages and maintainable releases | 1 | 4 | 1/4 | 1/19 |
| W — General research engine, generated workloads and adaptive policy | 0 | 18 | 0/8 | 3/23 |
| **Total** | **17** | **100** | **14/59** | **38/149** |

## Active and eligible next tasks

This is a derived queue, not a reservation. Reconcile live main, PRs and ownership first. Do not start a second implementation for an active task. External gates do not authorize actions.

| ID | Track | Mode | State | Task |
|---|---|---|---|---|
| H02.2 | H | code | in progress | Accelerator topology and runtime capability mapping |
| R04.1 | R | code | in progress | Single local task controller and resource scheduling |
| O03.1 | O | code | in progress | Native benchmark protocol and measurement parity |
| C02.1 | C | code | in progress | Domain-neutral empirical envelope and inference extension |
| L01.2 | L | code | in progress | Local cache, exact lookup and cold-start fallback |
| P02.1 | P | code | in progress | Reproducible release and installation pipeline |
| P03.1 | P | code | in progress | Windows native safety and lifecycle adapter |
| P03.7 | P | code | in progress | Linux ARM64 adapter and package |
| W04.1 | W | code | in progress | Common experiment identity and metric contracts |
| W05.3 | W | code | in progress | Storage, networking, IPC and idle/background scenarios |
| W07.1 | W | code | in progress | Parameter applicability and controlled study design |
| M05.1 | M | code | ready | Reuse, import, placement and removal |
| U02.2 | U | code | ready | Model choice, transfer and recovery UI |
| P03.4 | P | code | ready | macOS native safety and lifecycle adapter |

## Fixed acceptance register

| ID | Criterion | Points | State |
|---|---|---:|---|
| F01 | Portable native application foundation | 2 | accepted |
| F02 | Versioned scientific contract parity foundation | 2 | accepted |
| F03 | Protected baseline verification | 1 | accepted |
| F04 | Parallel delivery and reproducible integration | 1 | accepted |
| H01 | Bounded desktop inventory | 2 | accepted |
| H02 | Execution topology and backend mapping | 3 | open |
| H03 | Resource admission and calibration | 2 | open |
| H04 | Measured component characterization | 2 | open |
| H05 | Discover non-default local AI installations | 1 | accepted |
| M01 | Local model metadata and content inspection foundation | 1 | accepted |
| M02 | Bounded public catalogue metadata transport | 1 | accepted |
| M03 | Verified staging and durable journal foundation | 1 | accepted |
| M04 | Actual model transfer and durable recovery | 2 | open |
| M05 | Owned model lifecycle and reuse | 1 | open |
| M06 | Usable evidence-based model advisor | 2 | open |
| R01 | Native runtime contract and verified executable lifecycle | 1 | open |
| R02 | Independent native supervisor and enforcement | 3 | open |
| R03 | Native inference and measurement interface | 2 | open |
| R04 | Session lifecycle, resource policy and recovery | 1 | open |
| R05 | Physical reference runtime and safety proof | 2 | open |
| R06 | Additional runtime integrations | 1 | open |
| O01 | Existing independent research engine baseline | 1 | accepted |
| O02 | Native historical evidence learning | 1 | accepted |
| O03 | Native scientific measurement and quality protocols | 2 | open |
| O04 | Adaptive native experiment engine | 2 | open |
| O05 | Durable best-known profiles and activation | 3 | open |
| O06 | Scientific comparison and reproducible evidence | 1 | open |
| O07 | Domain-neutral scientific search and incumbent mechanisms | 2 | open |
| C01 | Closed synthetic collective learning foundation | 1 | accepted |
| C02 | Empirical wire schema and scientific admission | 2 | open |
| C03 | Durable hosted coordination and storage | 2 | open |
| C04 | Empirical learning and independent model evaluation | 3 | open |
| C05 | Authenticated recommendation and model publication | 2 | open |
| C06 | Authorized real collective service and ongoing training | 2 | open |
| C07 | Persistent general component and interaction knowledge | 2 | open |
| L01 | Verified local collective knowledge client | 2 | open |
| L02 | Contribution preparation, synchronization and deduplication | 1 | open |
| L03 | Participation lifecycle and local controls | 1 | open |
| L04 | Integrated collective-guided local optimization | 2 | open |
| U01 | Bilingual native presentation foundation | 1 | accepted |
| U02 | User-first onboarding and model manager | 1 | open |
| U03 | Local AI and external application use | 1 | open |
| U04 | Optimization, participation and accessible support | 2 | open |
| S01 | Threat model and privacy-by-design controls | 2 | open |
| S02 | Secure development and independent technical review | 2 | open |
| S03 | Rights-cleared participation and legal/ethical release approval | 2 | open |
| S04 | Operational security and incident readiness | 1 | open |
| P01 | Unsigned development package baseline | 1 | accepted |
| P02 | Signed reference desktop release and update recovery | 1 | open |
| P03 | Windows, macOS and desktop architecture support | 1 | open |
| P04 | Mobile and ChromeOS support boundaries | 1 | open |
| W01 | Autonomous generated workload core | 2 | open |
| W02 | Mixed-load and adaptive policy validation | 2 | open |
| W03 | Portable predictive consumer contract | 2 | open |
| W04 | Domain-neutral autonomous research core and experiment coverage | 2 | open |
| W05 | Representative generated workload families | 3 | open |
| W06 | Controlled adaptive-policy and transition research | 3 | open |
| W07 | Component effects, interaction coverage and research validity | 2 | open |
| W08 | Portable BaryonOS consumer conformance and handoff | 2 | open |

## Accepted foundation evidence

- F01: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- F02: https://github.com/BaryonOS/Autoference/pull/31 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- F03: https://github.com/BaryonOS/Autoference/pull/30 https://github.com/BaryonOS/Autoference/actions/runs/48153249370 https://github.com/BaryonOS/Autoference/actions/runs/48153249520 https://github.com/BaryonOS/Autoference/actions/runs/48153249603
- F04: https://github.com/BaryonOS/Autoference/pull/47 https://github.com/BaryonOS/Autoference/pull/51 https://github.com/BaryonOS/Autoference/pull/72 https://github.com/BaryonOS/Autoference/pull/86 https://github.com/BaryonOS/Autoference/actions/runs/48169525897 https://github.com/BaryonOS/Autoference/actions/runs/48172114386 https://github.com/BaryonOS/Autoference/actions/runs/48172114312 https://github.com/BaryonOS/Autoference/actions/runs/48172114621
- H01: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- H05: https://github.com/BaryonOS/Autoference/pull/372 docs/progress/assessments/2026-12-17-H05.1-gate-independent-verification.json
- M01: https://github.com/BaryonOS/Autoference/pull/32 https://github.com/BaryonOS/Autoference/pull/39 https://github.com/BaryonOS/Autoference/pull/41 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- M02: https://github.com/BaryonOS/Autoference/pull/43 https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/actions/runs/48152009499
- M03: https://github.com/BaryonOS/Autoference/pull/44 https://github.com/BaryonOS/Autoference/pull/45 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- O01: https://github.com/BaryonOS/Autoference/actions/runs/48154113517 https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/research/provenance/import-verification.md
- O02: https://github.com/BaryonOS/Autoference/pull/377 docs/progress/assessments/2026-12-17-O02.2-gate-independent-verification.json
- C01: https://github.com/BaryonOS/Autoference/pull/33 https://github.com/BaryonOS/Autoference/actions/runs/48145651508 https://github.com/BaryonOS/Autoference/actions/runs/48145651130
- U01: https://github.com/BaryonOS/Autoference/pull/25 https://github.com/BaryonOS/Autoference/pull/38 https://github.com/BaryonOS/Autoference/actions/runs/48154113585
- P01: https://github.com/BaryonOS/Autoference/pull/34 https://github.com/BaryonOS/Autoference/actions/runs/48126373692 https://github.com/BaryonOS/Autoference/actions/runs/48152008962

[Detailed task graph](ROADMAP.md) · [Machine-readable register](progress.json) · [Parallel delivery workflow](roadmap/WORKFLOW.md)
