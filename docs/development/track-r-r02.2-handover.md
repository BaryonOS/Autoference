# Track R — R02.2 Linux readback handover

Checkpoint: 2026-12-08. Base main 1839889538b8186f509bb68b6f8336192849241c. R02.1 #56 protected integration confirmed in earlier assessments. H03.1 is still open; do not infer a complete live resource envelope. R03.1 #114 is separate R-owned stream work, pending exact-head CI/queue. Shared register reconciliation is separate; no competing edits.

Branch track-r/r02-2-cgroup-readback-policy; files native/core/src/supervision/linux_limits.rs, supervision.rs and docs/architecture/essential-linux-cgroup-readback.md. Bounded pure cgroup-v2 exact finite limit/readback verification, empty/running scope and event/counter refusal, CPU-reference aggregate host monitoring with stale/missing/invalid telemetry refusal, and explicit accelerator abstention. No new dependency or actual IO, cgroup creation/mutation, ownership proof, process launch, physical experiment, production service or third-party OS policy. Provisional H/R sample boundary, not a second sampler. Tests authored, no local cargo/rustc/gh; GitHub DNS unavailable.

Next: verify exact-head CI/review and protected queue, address genuine failures. Coordinate H03.1 actual aggregate envelope/topology before native independent scope creation, stable handle/membership and actual enforcement/cleanup; maintain Python guard and accelerator evidence distinction. R02.2 is in progress, not accepted from fixtures alone. R02.4 requires explicit authorized physical reference, R02.3 requires merged H03.2 plus R02.2. No production/physical or score claim.

Source implementation commit: ed4d32f856448d66f87e1014c83edb488142cc44; append-only source assessment: docs/progress/assessments/2026-12-08-R02.2-linux-readback-source.json. Current-head CI and actual protected admission not yet verified.

## Protected integration and descriptor continuation

PR #120 head cc48543875197365de3c7a925b3447b41a510510 all required PR checks passed; protected admission 22:42:31Z, merged 22:54:30Z as f6f4024dc214ba50c8594b564cbe13417bf23051; group native 48179729472, research 48179729363, CodeQL 48179729588 all successful. Integrated linux_limits.rs blob unchanged; six named tests in Linux job 147869182846; all three native platforms green. Append-only in-progress protected assessment. Continuation from main 13234fea0ca55cc8ca8ec3d02c0587a541b20882, branch track-r/r02-2-descriptor-cgroup-readback; real read-only acquisition from retained trusted cgroup-v2 fd, fixed openat2 field reads and existing pure comparison, ordinary temp fixtures only. No live scope or workload, ownership establishment, limit writes, root, production, physical proof or score change. H03.1 actual acquisition and verified topology plus scope ownership/membership/cleanup remain outstanding. Verify exact-head PR/merge-group and extra packaging/collective gates for existing rustix lock edge.

Descriptor readback source implementation commit: 8af0ffcc8540faaa6998434a4cc3ee6fee492909; append-only source assessment: docs/progress/assessments/2026-12-08-R02.2-descriptor-readback-source.json. Exact-head tests and actual queue admission not yet verified.

## Empty scope preparation continuation

#141 and #155 protected integration verified, all applicable PR and merge-group workflows passed. Protected evidence is separately owned by #179; do not duplicate its assessments. R04.1 remains in progress pending actual shared backend wiring. #172 owns retained leaf membership observation; reconcile its merged interface before claiming complete preparation integration. New branch track-r/r02-2-private-empty-cgroup-setup on 6a6085dac59801318250c9a41ba43b7d08834bd5: only fresh empty child under an already trusted exclusive delegated parent; fixed finite limit writes, exact readback and explicit nonrecursive rollback; no root, no parent mutation, workload or actual physical cgroup experiment. Existing rustix process feature adds effective UID refusal. H03.1/H03.2 actual evidence, delegation acquisition, membership/escape prevention, external watchdog and recovery remain required. No gate/score change.

Empty preparation source 2f926a64e418c522f445d2619ae9d4eec34957ab; append-only source assessment docs/progress/assessments/2026-12-09-R02.2-empty-delegated-scope-source.json. Failed preparation now exposes only cleanup through RecoveryScope. Seven fixture tests authored; exact-head hosted CI and protected queue pending.

## CodeQL correction

Exact head f486f635d3a6fd485ff449ceeae23e260d062e76 reported five hard-coded nonce values in software tests. Remove the caller-supplied nonce entirely, generate full 32-byte name entropy internally with rustix getrandom NONBLOCK, refuse short/zero/unavailable reads, and update fixture tests to use actual kernel randomness plus injected failure. No suppression or alert dismissal; require fresh exact-head expanded Rust CodeQL and named test logs before resolving the threads. #172 membership remains separately owned; reconcile after merge.

## Membership integration

#172 merged at 9b2429d12c1d8678a5fd9966894460addda4a2c3; integrate the retained descriptor membership reader and observe_empty_leaf into #181 without duplicating PID/descendant parsing. Before integration, exact head d0edad516277d89417d4526e93614af8bba6ceca passed native 48193048174, research 48193048170, CodeQL 48193048126 and packaging 48193048221. All five nonce findings were resolved by GitHub Advanced Security following the correction. New combined head must pass fresh CI and review. R02.2 remains in progress; no actual cgroup mutation or production/physical claim.

## Protected preparation integration

[PR #181](https://github.com/BaryonOS/Autoference/pull/181) exact head `ccbf491f98fea063e8d91f6c05a9e7c947d98b91` passed native 48194791150, software 48194791148, CodeQL 48194791191 and packaging 48194791084. Queue admission was observed at 10:56:03Z on 2026-12-09; merge at 11:11:10Z as `e3c8418667807cefa855589be0967c6a4a0af376`. The corresponding native 48286253509, software 48286253388 and CodeQL 48286253519 group workflows succeeded. Linux job 148241618744 ran all seven named empty-leaf preparation tests. The preparation source matched the PR head, group and reconciled main. The integration supplies an empty-scope preparation and rollback boundary. Next: connect verified delegation, race-free owned attachment, monitoring and cleanup only after the remaining H resource evidence and applicable authorization.
