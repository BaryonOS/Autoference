# Architecture and compatibility

**Version:** imported InferenceAutotuner 0.1.1. Statements about implementation refer to inspected source code; hardware validation is outstanding.

## Execution flow

The orchestrator acquires a single-user lock, establishes a monotonic and wall-clock budget, inventories Linux capabilities and the local engine, reads GGUF metadata and builds a whitelisted parameter registry before inspecting legacy data. It constructs a context-preserving baseline and dynamic search space, rejects unverified or unsafe candidate combinations, and starts an independent guard for each approved experiment. `exec_checked.py` verifies the actual transient service cgroup before executing the binary. The adapter verifies loopback server behavior, timing counters, context capacity and available log evidence. The database records state transitions and raw results. Reporting separates measured screening winners from candidates that meet the final smoke-validation criteria.

## Components and boundaries

| Module | Responsibility | Important limitation |
| --- | --- | --- |
| `hardware.py` | `/proc`, sysfs, topology, sensor, GPU, PSI, process and platform inventory | Linux interfaces; missing critical telemetry blocks inference; presence is not acceleration support |
| `gguf.py` | Header/tensor parsing, shards, cryptographic model identity, per-layer allocation estimates | Unknown layouts and unbudgeted indexer cache block execution; estimates are not actual peak memory |
| `catalog.py` | Known flags, unknown flag inventory, conditional values, canonicalization, allocation constraints, search | Only whitelisted, semantically recognized options execute; no generic arbitrary command discovery |
| `adapter.py` | Local binary probes, command construction, server readiness, completion, chat quality and log evidence | A compatible local llama.cpp API and counter/log semantics are required |
| `optimizer.py` | Optuna proposals, kernel regression on comparable observations, cost/uncertainty acquisition | No calibrated statistical posterior; insufficient data yields startup behavior |
| `legacy.py` | Read-only bounded import of old configurations | Historical scores do not enter a new protocol ranking |
| `guard.py` / `exec_checked.py` | Own transient service, cgroup verification, independent deadlines and cleanup | No hard GPU-memory limit; kernel failure can prevent cleanup |
| `database.py` | SQLite WAL, FULL synchronization, run and experiment state, abandonment recovery | Not an immutable public data archive |
| `autotune.py` | CLI, preflight, budget, reference, promotion, report, replay | Single local engine, process and GPU mapping; no cross-machine scheduler |

The root-level layout is intentional for the initial import: the guard and checked executor are launched as sibling files, and tests import the original module names. Moving these files into `src/` without updating and verifying subprocess paths could invalidate safety. A future adapter interface and namespaced package should be developed separately.

## Supported and deferred configurations

Linux CPU-only execution and conditional dedicated AMD Vulkan offload are implemented. The device mapping is based on local runtime enumeration and sysfs identification, not fixed Vulkan indices. The GPU selection excludes devices with connected displays and requires memory and thermal telemetry. Model metadata and local flags gate CPU-MoE, first-N expert placement, host buffers, KV offload, operation offload, mmap/direct allocation/direct I/O, lazy loading, expert cache and bundled MTP. Only conditions recognized by the implementation are candidates. MTP requires a detected next-token head and local draft-mtp support, and actual draft counters rather than an assumed acceptance rate. Separate external draft models, independent draft device placement, arbitrary tensor overrides, Qwen4Exp indexer-cache estimation, multiple GPUs, non-AMD GPU adapters, non-Linux operating systems, NPU/TPU/FPGA adapters, compiler tuning and dynamic expert prefetch are deferred.

The user may explicitly request a context larger than 524,288, within the CLI upper input bound, but only if the model, memory estimate and runtime permit it. The software does not claim trained-context extrapolation quality. Actual 128K, 400K and 524K occupancy, energy measurement and sustained reliability remain open research topics.

See the [method status matrix](../research/methodology/search.md) and [safety policy](safety-and-quality.md).
