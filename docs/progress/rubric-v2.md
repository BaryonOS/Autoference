# Rubric v2 scope reconciliation — 2026-12-08

The v1 register merged in [#47](https://github.com/BaryonOS/Autoference/pull/47) at [84a16e7f](https://github.com/BaryonOS/Autoference/commit/84a16e7fc3a5ada14546d15ae71f579dada076e8) had 52 gates, 113 tasks and 18 accepted points. The maintainer clarified that general autonomous research is a foundational purpose of Autoference and that complete persistent system optimization is exclusive to BaryonOS. See [ADR-005](../architecture/adr-005-general-adaptive-optimization.md) and [traceability audit](../audit/general-research-scope-20261208.md).

| Track | v1 weight | v2 weight |
|---|---:|---:|
| F | 7 | 6 |
| H | 9 | 10 |
| M | 10 | 8 |
| R | 13 | 10 |
| O | 15 | 12 |
| C | 12 | 14 |
| L | 8 | 6 |
| U | 7 | 5 |
| S | 8 | 7 |
| P | 6 | 4 |
| W | 5 | 18 |
| Total | 100 | 100 |

v2 contains 59 gates, 149 tasks, 13 completed tasks and 14 accepted points. All 11 previously accepted gates retain their accepted status and evidence; F04.1 now records the merged #47 task without accepting its still-open gate. The score change from 18 to 14 is a documented change of rubric, not a loss of implemented functionality or a time/effort estimate. Preserve v1 history in Git; future routine evidence updates must not silently change weights or scope.

General W/O/H/C work starts in parallel with inference. W06 is controlled experimental policy research; W03/W08 are a portable declarative consumer contract and reference harness. Persistent third-party OS control is excluded, not postponed. Actual BaryonOS-native adaptation is a separate project acceptance obligation. No production service, licensing transition, physical run or OS change is authorized by this reweighting.
