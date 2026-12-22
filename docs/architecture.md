# Architecture and compatibility

Permanent product boundary: Autoference on existing operating systems provides portable research, autonomous generated experiments, component-level discovery, collective contributions and direct local AI optimization, including validated AI inference profiles. Supported settings may be changed only for specifically authorized, bounded, temporary, reversible controlled experiments, with independent safety and verified restoration. Autoference must not become a general-purpose persistent third-party OS optimization controller, system-wide adaptive configuration service, scheduler replacement, OS-service manager or continuous third-party OS policy enforcer. This is a strategic and architectural exclusion, not deferred implementation. Full autonomous system configuration and continuous adaptive OS policy enforcement are exclusively native BaryonOS functionality, through its kernel, drivers, system services and capability-controlled interfaces, with independent per-domain validation. Autoference may provide portable, declarative predictive knowledge and a bounded reference consumer/harness, never native BaryonOS actuation or third-party persistent policy control.

[ADR-005](architecture/adr-005-general-adaptive-optimization.md) defines the overarching general research architecture and portable BaryonOS consumer boundary. This document describes the existing inference implementation and its extensions; it is not the scope limit for the shared research engine.

## Native consumer application boundary

The initial separate Rust core, Tauri adapter and read-only local exploration contract are described in [Essential native foundation](architecture/essential-native-foundation.md). The Python engine remains the sole authority for research evidence and independent execution. No inference or hosted service is enabled by the consumer scaffold.

**Version:** 0.1.2 pre-benchmark audit revision of imported InferenceAutotuner 0.1.1. Statements about implementation refer to inspected source code; hardware validation is outstanding.

## Execution flow

The orchestrator acquires a single-user lock, establishes a monotonic and wall-clock budget, inventories Linux capabilities and the local engine, reads GGUF metadata and builds a whitelisted parameter registry before any explicitly requested legacy import. It constructs context-preserving named reference profiles and a dynamically refined numeric search space, rejects unverified or unsafe candidate combinations, and starts an independent guard for each approved experiment. `exec_checked.py` verifies the actual transient service cgroup before executing the binary. The adapter verifies loopback server behavior, timing counters, context capacity and available log evidence. The database records state transitions and raw results. Reporting separates measured screening winners from candidates that meet the final smoke-validation criteria.

## Components and boundaries

| Module | Responsibility | Important limitation |
| --- | --- | --- |
| `hardware.py` | `/proc`, sysfs, topology, sensor, GPU, PSI, process and platform inventory | Linux interfaces; missing critical telemetry blocks inference; presence is not acceleration support |
| `gguf.py` | Header/tensor parsing, shards, cryptographic model identity, per-layer allocation estimates | Unknown layouts and unbudgeted indexer cache block execution; estimates are not actual peak memory |
| `catalog.py` | Known flags, unknown flag inventory, conditional values, canonicalization, allocation constraints, search | Only whitelisted, semantically recognized options execute; no generic arbitrary command discovery |
| `adapter.py` | Local binary probes, command construction, server readiness, completion, chat quality and log evidence | A compatible local llama.cpp API and counter/log semantics are required |
| `optimizer.py` | Optuna proposals, kernel regression on comparable observations, cost/uncertainty acquisition | No calibrated statistical posterior; insufficient data yields startup behavior |
| `legacy.py` | Explicit opt-in, read-only bounded import of old configurations | Historical scores do not enter training or rankings |
| `guard.py` / `exec_checked.py` | Own transient service, cgroup verification, independent deadlines and cleanup | No hard GPU-memory limit; kernel failure can prevent cleanup |
| `database.py` | SQLite WAL, FULL synchronization, run and experiment state, abandonment recovery | Not an immutable public data archive |
| `autotune.py` | CLI, preflight, budget, reference, promotion, report, replay | Single local engine, process and GPU mapping; no cross-machine scheduler |

The root-level layout is intentional for the initial import: the guard and checked executor are launched as sibling files, and tests import the original module names. Moving these files into `src/` without updating and verifying subprocess paths could invalidate safety. A future adapter interface and namespaced package should be developed separately.

## Supported and deferred configurations

Linux CPU-only execution and conditional dedicated AMD Vulkan offload are implemented. The device mapping is based on local runtime enumeration and sysfs identification, not fixed Vulkan indices. The GPU selection excludes devices with connected displays and requires memory and thermal telemetry. Model metadata and local flags gate CPU-MoE, first-N expert placement, host buffers, KV offload, operation offload, mmap/direct allocation/direct I/O, lazy loading, expert cache and bundled MTP. Only conditions recognized by the implementation are candidates. MTP requires a detected next-token head and local draft-mtp support, and actual draft counters rather than an assumed acceptance rate. Separate external draft models, independent draft device placement, arbitrary tensor overrides, Qwen4Exp layouts outside the reviewed runtime scope, multiple GPUs, non-AMD GPU adapters, non-Linux operating systems, NPU/TPU/FPGA adapters, compiler tuning and dynamic expert prefetch are deferred.

The user may explicitly request a context larger than 524,288, within the CLI upper input bound, but only if the model, memory estimate and runtime permit it. The software does not claim trained-context extrapolation quality. Actual 128K, 400K and 524K occupancy, energy measurement and sustained reliability remain open research topics.

See the [method status matrix](../research/methodology/search.md) and [safety policy](safety-and-quality.md).

## Allocation admission and bounded planning

The revised allocation estimate retains the host duplication, recurrent, scratch and cgroup margins. It budgets dedicated GPU allocation against current free VRAM minus max(2 GiB, 15% of total VRAM), rather than a fixed 55% allocation ceiling. Unknown global tensors remain fully counted; the reviewed upstream revision may distinguish a CPU input embedding from an explicit, untied output tensor. The same reviewed revision supports a tail-only draft KV allowance for recognized Qwen hybrid architectures with complete metadata; unrecognized builds retain full-model draft-cache and additional head-weight allowances. The reported engine revision and binary hash are recorded, not independently authenticated. GPU scratch scales with microbatch and attention mode. No GTT credit is granted. See [audit protocol](../research/protocols/benchmark-v2.md) for precise limitations. Planning records a bounded candidate audit rather than an exhaustive search.

## Collective adaptive optimization boundary

[CR-001](architecture/reciprocal-research-participation.md) defines the prospective Community Research Network, privacy and consent boundaries, validator, governed research database, hardware similarity/transfer and global surrogate models, coordinator, declarative recommendation API and public exporter. [ADR-001](architecture/adr-001-reciprocal-participation.md) records the historical two-mode principle; [ADR-004](architecture/adr-004-mandatory-reciprocal-participation.md) replaced it, and [ADR-011](architecture/adr-011-reciprocal-research-programme.md) now sets the reciprocal research programme with voluntary joining and separate transmission choices. Current MIT local software, offline resilience and the independent local supervisor remain unaffected. [ADR-002](architecture/adr-002-collective-adaptive-optimization.md) requires development now of versioned knowledge-store contracts and an offline foundation: canonical experiment identities, persistent best-known quality-qualified profiles, and a path to component-level prediction. These requirements are not implemented by this documentation change. The current local optimizer, context-preserving admission, watchdog and offline functionality remain independent of hosted services; future shared candidates cannot authorize execution. A future BaryonOS predictive consumer requires separate OS-domain validation. No networking, registration, data collection, central services or benchmark-path changes are introduced by this architecture decision.

## Autonomous workload and adaptive-policy research boundary

[ADR-003](architecture/adr-003-autonomous-workload-research.md) and [AW-P1](../research/protocols/autonomous-workload-v1.md) establish the proposed autonomous workload engine, domain-specific parameter and measurement contracts, generated mixed/transition scenarios, and adaptive-controller evaluation. Generated work executes on actual admitted hardware through supported adapters; no user-behavior collection or manual application interaction is required. Distinguish actual hardware evidence from VM or software simulation, and inference optimization from independently validated OS-domain policies. The existing AI runtime and independent guard remain authoritative. No new runner or adapter is implemented by this documentation decision.

## Qwen4Exp allocation revision (0.1.3)

The [source-specific allocation specification](architecture/qwen4exp-memory.md) covers the reviewed runtime's K-only indexer, hybrid recurrent state, separate bundled MTP context and PLE mapping. Unknown layouts remain blocked. The default interactive guide is a local discovery and inspection front end; it invokes the same independent runtime safety gates and does not change benchmark objectives or historical-data policy.

## Integrated admission (0.1.4)

The [source-specific correction](architecture/memory-admission-v014.md) covers multiline capability blocks, separate host/device/staging accounting, bounded static reference selection and remaining uncertainty. No physical safety threshold is lowered.

## Persistent research sessions and campaigns (0.1.9)

[The local research architecture](architecture/persistent-research-v019.md) defines explicit multi-day budgets, bounded adaptive selection, campaign/session membership, checkpoint persistence, compatibility and the versioned backend data contract. The original measurements and independent guard remain authoritative. Reconstruction is not deterministic process or optimizer continuation.
