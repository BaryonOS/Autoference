# Track R — R04.2 runtime recovery intent

Base main af8d6245a5f3b95b239a9f314998079a95eeda7f. Independently reviewable R04.2 journal fixture under WORKFLOW.md while R04.1 guard-backed native lifecycle and R02.3 actual admission remain incomplete. #188 owns managed native controller/status; #181 owns empty delegated cgroup preparation; #172 owns leaf membership; #179 owns protected evidence. Coordinate storage module with M #166; do not modify their publication journal or scientific storage. No shared register edit.

Branch track-r/r04-2-runtime-recovery-intent. New native/storage/src/runtime_journal.rs and isolated module export; own AURJ v1 local schema; private opened Connection only; strict first-use/existing distinction, committed dirty intent before side effects, generation/attempt CAS, no automatic resume or PID/path inference, explicit cleanup-confirmed transition. Seven software tests authored. No actual process or physical workload, production activation, path acquisition, incumbent mutation or transmission. Hosted exact-head CI required, including package path policy and any other applicable workflows.

Next: verify exact-head CI/review and protected integration. Reconcile R04.1/R02.3 and actual trusted native recovery identity/cleanup before wiring this into a real supervisor. Missing/corrupt journal blocks; no unsafe restart. No score or gate acceptance.

Source implementation c781e7b26215cda22a88ae012ec6d24e18b0fbcf; append-only source assessment docs/progress/assessments/2026-12-09-R04.2-runtime-intent-source.json. Cleanup ticket binds to exact open journal instance; reopened recovery must obtain a new authorized correlation ticket. Exact-head tests and queue admission not yet verified.

## Hosted compilation correction

Initial exact head d445f653c582016a8cd8ec897f7086b67f0e7c2b failed Linux/macOS Rust compilation E0596 in runtime_journal.rs: rusqlite 0.43 progress_handler requires &mut Connection. Change private bound/configure and all journal methods that install a per-operation handler to exclusive mutable access; preserve transactional/recovery semantics. Linux job 147924561057 and macOS 147924561157, run 48192763736. Fresh exact-head CI required.

Corrected head 343c037d45c068eb8da432a20be1dfe178ec275d compiled and Linux portable tests passed; macOS job 147926249002 (run 48193248805) failed all seven recovery-journal fixtures with SQLite CANTOPEN_SYMLINK (1550) because the temporary root used /var alias. Match existing model_journal test-only canonicalization of the newly created fixture directory; retain NOFOLLOW and production caller-owned path boundary. Fresh exact-head CI required.

## Journal deadline follow-up — 2026-12-10

Owner R, branch `codex/r04-2-journal-deadline`, base `fa9483fd19b2682c902393b720bde67347c290b1`. #199 integrated as `e3235e400957e94373a3ff854cc150335ef99763`, with green merge-group [native](https://github.com/BaryonOS/Autoference/actions/runs/48195877258), [software](https://github.com/BaryonOS/Autoference/actions/runs/48195877301) and [CodeQL](https://github.com/BaryonOS/Autoference/actions/runs/48195877315). R04.1 and R02.3 remain prerequisites for actual recovery wiring.

Task: refuse journal operations if SQLite rejects progress-handler installation. Every journal access must install the existing finite monotonic SQL deadline before starting its transaction. Preserve AURJ v1, the public Rust API, the busy timeout and dirty intent semantics. Write set: `native/storage/src/runtime_journal.rs`, the runtime recovery architecture note, this handover and one append-only R04.2 assessment. Acceptance: locked journal and workspace tests, deterministic SQLite interruption and dirty-state preservation regression, repository progress check and protected PR verification. SQLite progress callbacks bound VM work at instruction intervals. Filesystem I/O, power loss, actual ownership cleanup and physical restart are outside this fixture.

Source `d387e6f5a3159387c6b0a304f61a5f8fdded0494` passed eight locked runtime journal tests and the local locked native workspace (exit 0). The expired-deadline regression received SQLite OperationInterrupted, kept the dirty intent blocked, and obtained a clean generation after a subsequent explicitly confirmed cleanup. Progress check and diff whitespace check exited 0. No allocator-failure injection for SQLite's registration call, local Tauri build, physical recovery or production integration. Next: verify current PR CI and additional packaging, check review, enter the protected queue when eligible, and verify the resulting merge on main.

### Protected merge

[PR #237](https://github.com/BaryonOS/Autoference/pull/237) head `ce2652b89f28a0549ebb3b1b32beefae5e55d255` passed native 48534770137, software 48534770162, CodeQL 48534770072 and packaging 48534770090. GitHub recorded queue admission at 11:34:49Z and merge at 11:56:45Z. Protected group and integration commit `9f0ac2355f9344cd3dc2c01ebc4477c7bd8b8410`, parent `6bee60f5ab0d20142a5c5c0e90662a7454d45c4f`, passed native 48538336323, software 48538336458 and CodeQL 48538336428. Linux job 149123533985 ran the expired-deadline regression. The journal source matched the PR head, group and current main `8f85b7b6a239b296b420ee862a6536a7ba283f41`. Native recovery wiring remains dependent on R04.1 and R02.3, independently verified cleanup and actual crash/suspend/restart evidence.
