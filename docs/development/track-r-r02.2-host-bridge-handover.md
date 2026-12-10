# Track R — R02.2 timed host resource bridge

Base main 7beb79b97baf9007f100fccf814d5bc89291a5b3; R02.2 #120 merged, #141 descriptor continuation enqueued but unmerged, #127 corrected controller enqueued but unmerged, #150 separate software-task reconciliation pending. H03.1 #119 merged interface; #138 swap telemetry pending at base. H03.1/H03.2 full acceptance and actual owned scope enforcement remain open.

Branch track-r/r02-2-timed-host-resource-bridge; source native/core/src/supervision/linux_limits/host_resources.rs and additive reserved-count/module changes to linux_limits.rs. Reuse H per-field freshness and capacity projection, existing R CPU guard policy, full planned memory ceiling preflight, disk/CPU reserves, explicit accelerator refusal, separately timed existing swap baseline and running no-double-subtraction. No new dependency, actual telemetry reads, scope mutation, process authority, physical/production workload or full task acceptance. No shared register edit; #150 separately owns that reconciliation.

Next: exact-head CI/review, protected queue and verified integration; coordinate the merged H swap field and actual resource acquisition before production admission. Reconcile #127/#141/#150 and avoid duplicate register edits. R02.3 waits for actual R02.2/H03.2; R03.2 waits R02.3, R04.2 waits R04.1/R02.3. No self-awarded points or background watcher.

Source implementation commit: 4d34a7ee663e8d941c99fda4627e890914e6baac; append-only source assessment: docs/progress/assessments/2026-12-09-R02.2-timed-host-resource-source.json. Exact-head tests and queue admission not yet verified.

## H03.1 merged swap integration

#138 merged at c4b730d3ab1307b5c043a23516574f40f814b19c, present on reconciled main f411710026dcd5998e5678eb12554c28d7bc9e81. Consume H's actual Timed<SwapTraffic> field directly, remove temporary separate swap parameter, retain original observation timestamp and existing R counter policy. The original source assessment remains append-only. Fresh exact-head CI required; no claim of actual resource acquisition or full H03.1/R02.2 acceptance.

Updated integration source: 10ab168f434d8a956a2e33e373e242c336dc46c5; append-only assessment docs/progress/assessments/2026-12-09-R02.2-merged-h-swap-bridge.json. No current-head CI or queue admission verified yet.

## Running CPU telemetry continuation — 2026-12-10

Owner R, branch `codex/r02-2-monotone-telemetry`, base `fa9483fd19b2682c902393b720bde67347c290b1`. #155 host bridge and #181 empty-scope preparation are on main. H03.1 and actual owned enforcement remain open. No open R02.2 PR owns the host bridge. W can use this separately reviewed observational interface without waiting for inference.

Task: bind one preflight to a running CPU telemetry sequence, refuse replay or regression against the last accepted swap observation, and latch the first refusal. Preserve the preflight-based cumulative swap ceiling, H field freshness, RAM/disk/CPU reserves and accelerator abstention. Write set: `native/core/src/supervision/linux_limits/host_resources.rs`, the timed host bridge architecture note, this handover and one append-only R02.2 assessment. No H/W source, shared lock, workflow or register edits. Acceptance: locked host-resource fixtures for advancing samples, replay, counter and clock regression, absent telemetry and cumulative threshold; locked native workspace, progress checker, fresh exact-head native/software/CodeQL/package checks and protected merge. Fixture evidence cannot establish acquisition, hard cgroup limits, process identity, continuous independent timing, cleanup or physical safety.

Source `ab06cb48af0adef27888723287627377dfaec285`. Nine targeted locked host-resource tests, the locked native workspace, progress checker and whitespace check exited 0 on Linux. The workspace reports the existing R04.2 SQLite progress-handler warning; its fix is separate in #237. No physical or live-resource actuation. Next: verify current PR CI including packaging, check review, enter the protected queue when eligible and verify the resulting merge on main. H03.1, live delegation/containment, trustworthy sampling and authorized physical R02.4 stay separate.

### Protected merge

[PR #243](https://github.com/BaryonOS/Autoference/pull/243) head `efc506e7fb3e554153c377ac92d8642a29f59a18` passed native 48535108666, software 48535109525, CodeQL 48535108998 and packaging 48535108577. Queue admission at 11:40:35Z and merge at 12:01:39Z were observed. Protected group and integration commit `773e8a16f8c2be46f2422c4095c2aae50937d778`, parent `f84a85dc68313dc8dd109006ff728f3ed42afe31`, passed native 48540056781, software 48540056604 and CodeQL 48540056680. Linux job 149129514891 ran the three running-sequence regressions. The host resource source matches the verified head, group and main `9217c912be2034af97353b523a8a4a5c1d09d7f7`. W can consume `CpuReferenceSafety::begin_cpu_monitor` and treat the first observation refusal as terminal for the attempt. The actual independent supervisor still owns acquisition, monotonic deadlines, hard containment and verified cleanup. Resolve H03.1 source/topology evidence before wiring owned execution. R02.4 requires separate authorized physical evidence.
