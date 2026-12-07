# Optimization catalogue, capability model and coverage

The completed consolidation reported 32 optimization areas, extending an initial 25-entry inventory. The original catalogue records were not recovered. The 32 entries in [optimization-catalogue.json](optimization-catalogue.json) reconstruct these areas from the report and earlier narratives; package-local OPT-R identifiers do not claim continuity with original or runtime IDs. They contain proposed conceptual settings, not verified executable flags, expected gains or safety thresholds. The embedded `record_schema` defines individual records and requires `execution_eligible: false`. All 32 entries retain null version pins and configuration locations: no executable flags or accepted values have been verified for these records. The inventory must not be imported by the runtime, used as an allowlist, or treated as a measured result. It may inform future independently reviewed research candidates only.

## Capability-based model

Represent devices and links as a graph: compute nodes (instruction sets, supported data types, execution units), memory nodes (capacity, access model, topology), interconnects (direction, accessible paths, measured throughput/latency where available), shared-resource groups (memory channels, cache, thermal/power limits), and OS/runtime/engine adapters. Preserve exact identity/version and discovery provenance. Record nominal and measured values separately; unknown does not mean zero or unsupported. Derive conditional candidate spaces from actual capability intersections, not vendor/model lookup tables alone.

| Capability state | Meaning |
|---|---|
| PHYSICAL | Discovered physical device or feature, no software/performance claim |
| THEORETICAL | Plausible acceleration mechanism, unverified support |
| SOFTWARE_SUPPORTED | Confirmed by version-specific technical evidence for this combination |
| EXPERIMENTALLY_VALIDATED | Attributable comparable physical Autoference evidence under specified conditions |
| UNSUPPORTED | Verified incompatibility for stated version/environment |
| UNKNOWN | Insufficient or unavailable capability evidence |

Each state requires scope and evidence. Physical existence does not imply SOFTWARE_SUPPORTED; support does not imply EXPERIMENTALLY_VALIDATED. Adapter discovery must pin source repository/version/commit, parameter path and line reference where available, build flags, driver, dependencies and effective options; inspect actual execution and reject guessed values. The package does not promote any candidate to verified support or empirical validation without recovered source pins.

## Taxonomy and coverage

| Domain | Included investigation areas | Remaining limits |
|---|---|---|
| CPU topology/kernels | Threads, affinity, SMT/hybrid cores, NUMA, BLAS, ISA | Legacy CPUs, heterogeneous caches, exact instruction support and individual kernels uncharacterized |
| Accelerator and interconnect | Offload, cooperation, multi-GPU, P2P, async, backend choice | NPU/TPU/FPGA, CXL, USB4/Thunderbolt, distributed transport not established |
| Memory hierarchy/storage | mmap/load, storage-backed access, page policy, residency, KV placement | DDR generations, HBM, LPDDR, GDDR, compression and page behavior require device-specific measurements |
| Model architecture | MoE placement/cache, speculative/MTP, cache precision | Exact supported model/engine combinations and quality equivalence unknown |
| Cache and attention | Prefix, paging/eviction, attention, context interactions | Cache implementation and cold/warm semantics must be pinned; no cross-engine equivalence assumption |
| Scheduling and compilation | Batch, concurrency, graph, fusion, compiler and dataflow | OS/backend-specific graph support, internal heuristic and source-level interactions incomplete |
| Optimizer methodology | Bottleneck-conditioned policy, protected exploration, interaction tests | No measured policy superiority, calibrated proxy or cost model |

The compatibility CSV is a capability-discovery planning matrix. It explicitly distinguishes candidate paths from demonstrated support. It is not a compatibility guarantee or runtime allowlist. The repository documents a Linux/llama.cpp-centered local path at the pinned base; this is not verification of the available binary, physical allocation or any individual inventory option. Other engines, Windows/WSL2/macOS, unified memory, accelerator families and distributed settings require independent verification. Legacy architectures and niche devices are included as uncharacterized coverage, not assumed unsupported.

## Quality and safety gates

Use Q0–Q4/QX from [consolidated-validation-protocols.md](consolidated-validation-protocols.md). Classifications are proposed risks, not proven equivalence. Treat changes to weights, quantization, lossy KV precision, approximate attention, routing or pruning as a distinct, explicitly authorized potentially lossy track. A cache or backend change may preserve mathematical computation yet alter finite-precision behavior. Safety risk tags describe plausible failure modes; they are not permission to trigger them. Resource constraints, consent, supervisor and rollback are required before physical trials.

The catalogue and evidence register share EV identifiers; each record maps to at least one proposed protocol. Missing source/version pins and actual experimental costs are intentionally null or qualitative. No existing runtime parameter registry should be replaced. Map local identifiers only after independently verifying actual engine/build options, preserve unresolved catalogue provenance, and register any new executable candidate through ordinary development governance. This publication makes no runtime registry changes.
