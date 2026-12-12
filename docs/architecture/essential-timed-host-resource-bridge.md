# R02.2 — timed host-resource bridge

The portable CPU comparison now also has a Linux observation path. Topology verification, launch admission, enforcement and physical acceptance remain outstanding.

Reuse the merged H03.1 ResourceSnapshot, Timed, BasisPoints and CapacityProjection interface from #119, without duplicating hardware acquisition or reserve subtraction. The existing R02.2 CpuReferenceSafety continues to own the CPU thermal, PSI, host RAM reserve and combined host swap activity thresholds. Each RAM, pressure, thermal, swap, disk and eligible-thread observation must independently be fresh and not future-dated; H's strict freshness boundary is preserved. The oldest required safety timestamp is used when projecting into the earlier narrow R sample. Missing optional fields remain missing and fail closed; an accelerator request remains explicitly unsupported, never silently downgraded to CPU.

Before launch, compare the complete configured cgroup memory ceiling against H's capacity after the existing RAM reserve. Compare additional scratch against available storage after a minimum 2 GiB reserve (existing Python reference) and any stricter trusted reserve. Retain the reserved logical-thread count from the reviewed cgroup plan and compare the remaining allowed logical-thread capacity with the actual planned set size. Count comparison is not CPU identity, topology, whole physical-core reserve or enforceability proof. The actual verified H resource envelope and scope ownership/membership remain required.

Retain a separately timed preflight swap baseline, require a newer running swap observation, and apply the existing counter regression/overflow/activity rules. Running checks evaluate current free RAM/storage reserves and eligible CPU count without subtracting the already-started workload's entire planned allocation again. This is not a continuous watchdog, an admission token or proof that the underlying limit is enforced. Storage/accelerator thermal mapping, power, live interference and actual H03.1/H03.2 acquisition are not established by this slice. No physical workload or production execution.

H03.1 #138 merged at c4b730d3ab1307b5c043a23516574f40f814b19c. After rebasing the observation contract through an ordinary merge commit, the bridge now directly consumes ResourceSnapshot.swap_traffic (Timed<SwapTraffic>), retains H's original observed_at, and maps only the two byte counters to the existing R policy. There is no separate swap parameter, timestamp substitution or second sampler. No H-owned source or dependency changes. #141's separate retained-descriptor adapter modifies the top of linux_limits.rs; this bridge retains the existing reserved CPU count and adds its module declaration at the end. Neither branch duplicates the other's work.

Six deterministic tests exercise preflight whole-budget, storage and thread reserves, per-field stale/future refusal, missing and malformed data, running no-double-subtraction, fresh swap baseline and counter faults, and accelerator abstention. Local compiler unavailable; exact-head hosted CI required. R02.2 remains in progress; no register/score edits.

The CPU resource monitor binds one successful preflight to subsequent polls. Swap observation time must advance on each accepted poll and both cumulative counters must remain nondecreasing. Activity is still compared against the original preflight baseline. The first refusal, including missing telemetry or a regressed monotonic poll time, is terminal for that sequence. These checks cover observations supplied by the independent supervisor. Poll scheduling, enforcement, live ownership, cleanup and physical validation remain separate.

## Monitoring a retained CPU scope

On Linux, `PreparedScope::watch_cpu` verifies the empty retained leaf and
checks the entire budget against a fresh host snapshot. The observer retains
the original scope, deadline and cancellation flag. The independent owner
binds it once to an exclusively borrowed child with `for_child`. Each poll
reads the owned leaf before checking the timed host sample. The result
keeps kernel limits separate from host observations. Any refusal ends the
sequence, including a gap between polls longer than the configured maximum
sample age. A later fresh sample cannot establish safety during that gap.

Only the independent supervisor may supply the measurements and child.
It remains responsible for scheduling, stopping and reaping the child and
verifying cleanup after dropping the observer. No launch, placement or
signalling path is added. Injected failures and temporary directories cannot
establish physical containment or authorize workload execution.

## Linux observations for the independent supervisor

`PreparedScope::watch_linux_cpu` brackets the initial sample with empty
leaf readbacks. Running polls bracket each host sample with readbacks of
the same borrowed child in that leaf. The supervisor retains the scratch
directory used for the disk reserve throughout the sequence. Each poll
uses the original budget and the same cancellation flag and deadline.
Cancellation after the first readback prevents starting a new sample.
The first failed observation ends the sequence.

Both supervisor affinity reads must agree on every CPU and include all
allowed and reserved IDs. The reported thread count includes only those
two disjoint sets. Subtracting the reserve once leaves the exact allowed
count. Extra CPUs in the supervisor mask cannot increase the projected
workload capacity or replace a missing required CPU.

Only this supervisor path reads both swap counters from procfs and
converts pages to bytes using the host page size. Memory inspection and
approved pressure inspection keep their narrower field sets. The existing
CPU sensor, affinity, disk and timed host policies check the resulting
observations. The checks cannot detect a change that is fully reversed
between readbacks or interrupt a kernel read in flight. Separate deadlines,
independent shutdown and actual containment testing remain necessary.

## Connecting the CPU plan

`watch_linux_cpu_plan` consumes the retained reviewed runtime and model
handles. It checks the binary around model hashing and compares the
identity-bound estimate with the exact configuration and GGUF geometry.
The estimated peak must fit within 91% of the prepared memory ceiling.
Neither CPU thread count may exceed the allowed set or task ceiling.
The check cannot account for all helper tasks or prove CPU bandwidth.

Only then does the supervisor acquire the host baseline and verify the
entire ceiling against memory remaining after system reserves. A pre-hash
reading cannot be reused as a fresh baseline. The observation and watch
carry no launch authority. Calibration, immutable executable and model
ownership, containment and independent execution checks remain separate.
