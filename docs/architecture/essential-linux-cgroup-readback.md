# R02.2 — Linux owned-cgroup readback and fail-closed safety contract (first slice)

Status: pure software verification of bounded observations; no production resource admission, native cgroup creation, filesystem access, process control, resource mutation, physical test or OS policy enforcement.

## Hard-limit readback

The independent supervisor will eventually create and verify one newly owned, delegated, non-root Linux cgroup-v2 scope for a specifically authorized workload. The current portable verifier accepts only bounded text snapshots from a future trusted scope adapter. It requires finite exact kernel-normalized expected cpu.max bandwidth, zero cpu.max.burst, exact effective CPU placement excluding the planned reserve, memory.max, zero configured and current memory.swap, finite pids.max (at most the existing reference's 512), current usage, and required cgroup/memory/pids event counters. Missing/unlimited/changed/malformed values, duplicate fields, scope-state change, nonzero max/OOM/task faults or memory use above 96% refuse. Prelaunch expects an empty unfrozen scope; running expects populated and nonzero tasks. The chosen strict burst/scope readbacks may be unavailable on some kernels; those configurations abstain until reviewed. The planner must normalize page-rounded limits and establish the actual topology before comparison.

CPU quota is an aggregate bandwidth limit, not a proof of physical-core isolation. Effective cpuset membership does not establish that the reserved logical CPUs are complete physical cores. The kernel can transiently exceed memory.max; readback is not proof of actual isolation, descendant containment or bounded termination. No PID, cgroup path or OS identity is accepted from a renderer. The readback result is evidence, not admission or an execution capability. A future trusted native adapter must establish descriptor-bound scope identity, ownership, effective controller availability, ancestry/membership and enforcement before launch and throughout the workload, and verify cleanup. No root escalation, global settings, third-party OS-wide policy or persistent service management.

## Separate host monitoring

Reuse the existing independent Python reference's conservative RAM reserve (8 GiB or 15% of total, whichever is greater, with an additional trusted minimum; the native part keeps a quarter of the memory instead of 8 GiB below 32 GiB), CPU temperature (75 C prelaunch, 85 C running), memory PSI some/full (5%/0.5%), I/O PSI full (15%) and 64 MiB combined host swap activity bound. Round the percentage reserve upward; refuse counter reset/overflow, missing or inconsistent data, stale/future snapshots. A bounded maximum sample age of five seconds is an initial implementation ceiling, not a validated sampling interval. H03.1 owns actual aggregate acquisition and topology/telemetry provenance; this provisional narrow input type must be reconciled with that contract, not become a second sampler. CPU-temperature/pressure/swap are monitoring signals, not hard cgroup limits. Storage, power, other thermal sensors, interference, platform scope, authorization and actual independently verified guard integration remain required by later work.

Accelerator execution always abstains in this initial CPU reference. No reported VRAM, unified-memory pool or driver metadata can become a hard limit or authorize accelerator execution. Reviewed per-device mapping, separate monitored accelerator/thermal/resource evidence and physical validation remain required. Do not equate this slice or its fault-injection fixtures with actual cgroup/resource enforcement, physical safety or production readiness.

## Source and verification

The existing Python guard/hardware code remains unchanged. Kernel ABI reference: Linux kernel documentation, [Control Group v2](https://docs.kernel.org/admin-guide/cgroup-v2.html), including CPU bandwidth, cpuset effective placement, memory.max/swap/event semantics and PID controller limits. Tests exercise exact limit/scope readbacks, malformed/unlimited/missing fields, placement outside reserve, counter faults, thresholds, stale/missing telemetry, swap counter reset/overflow and accelerator refusal. No dependencies, physical workloads or live cgroup reads/writes. Exact-head CI and protected integration must be observed; no local Rust compiler.

H03.1 remains unfinished; R02.2 is a separately reviewed non-actuating contract/fixture slice allowed by the specialist workflow. It does not claim full task acceptance or bypass H's resource-envelope ownership. R02.1 #56 is merged; R03.1 #114 is independently owned by track R and is undergoing CI. R02.3/R02.4 wait for actual R02.2 integration and applicable dependencies/authorization. No score or shared register edit.

## Linux supervisor observations

The independent supervisor can use `CgroupBudget::observe_cpu_scope` to
replace disk, CPU thermal and thread observations in a timed host snapshot
before checking preflight or running resources. RAM, pressure and swap
retain their original timestamps. The caller must own the scratch directory
descriptor, obtain the other observations independently and bound the worker.
Cancellation or deadline expiry discards the result. A kernel call in flight
can outlast a cooperative deadline.

- Capacity uses available filesystem blocks on the retained directory.
  The observation excludes reserved blocks and refuses a read-only mount.
  It cannot prove permission to write, quota availability or future capacity.
- The [calling thread's affinity](https://man7.org/linux/man-pages/man2/sched_getaffinity.2.html)
  must be stable across both reads and contain every allowed and reserved
  CPU. An unrepresentable mask or missing CPU leaves the count unknown.
  Child membership, topology, physical core reservation and effective
  cgroup limits still require independent verification.
- Bounded [hwmon](https://docs.kernel.org/hwmon/sysfs-interface.html)
  reads consider only coretemp, k10temp, x86_pkg_temp and cpu_thermal.
  Use the highest reported input for the existing safety comparison.
  [AMD control readings](https://docs.kernel.org/hwmon/k10temp.html) may
  include an offset. This is a conservative signal, not a calibrated die
  temperature or evidence of complete sensor coverage. An absent CPU
  source, unstable membership, missing or broken recognized channel,
  disabled input or a reported fault or high alarm yields unknown.
  No raw attributes, affinity masks or device identifiers enter the snapshot.

The tests use temporary sensor trees, artificial masks and a disposable
directory. They establish no platform support, physical sensor validation,
admission, workload placement or execution. No new UI or automatic probe.
