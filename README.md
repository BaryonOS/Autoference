# Autoference

An open-source, hardware-agnostic research framework for autonomous AI inference optimization, experimental discovery, and reproducible performance benchmarking.

## Abstract

The performance of local inference depends on interactions between model architecture, numerical representation, memory hierarchy, execution backend, and runtime configuration. Autoference investigates whether constrained, adaptive exploration of these interactions can improve inference performance within a finite experimental budget. The project treats model quality, system stability, and data integrity as constraints rather than expendable optimization objectives. It combines empirical measurements, capability discovery, model-based candidate selection, protected exploration, and independent safety supervision. The initial implementation is InferenceAutotuner v0.1.1, imported without changing its execution logic. The pre-benchmark audit revision (0.1.2) introduces targeted admission, search-domain, reference and provenance corrections. Its current scope is Linux and a locally installed, compatible llama.cpp server. No physical inference speedup or universal hardware compatibility has yet been established by the published evidence.

## Research problem and objectives

Manual profiles, vendor recommendations, and one-factor-at-a-time benchmarks provide useful starting points, but do not necessarily reveal interactions among settings. An individually weak or adverse parameter may become beneficial in a different configuration. This is a falsifiable premise, not an observed general result. Autoference investigates adaptive configuration search, the cost of discovery, transferability, and the extent to which screening at short workloads predicts performance at longer workloads.

The project uses *organized serendipity* to describe a deliberate allocation of experimental resources to unexpected configurations, including those that existing assumptions would deprioritize. It does not denote a new established optimization algorithm. The [research questions and hypotheses](research/questions/hypotheses.md) and [methodology](research/methodology/search.md) define the initial investigation and comparison baselines.

## Reciprocal research participation

Autoference shall remain freely available and open-source, with complete local optimization, storage and validation available regardless of research participation. The long-term research programme proposes two equally free modes: Private Mode, without external research telemetry, and voluntary Community Research Mode, in which valid privacy-preserving contributions may provide reciprocal access to continuously updated hosted collective knowledge and research services. Participation must not impose artificial limitations on nonparticipants or restrict software and published dataset licence rights.

The proposed network would investigate hardware similarity, transfer, collective prediction and complementary experiment recommendations to reduce avoidable computation and improve scientific discovery. These benefits are hypotheses, not established results. Shared recommendations remain subject to local user authorization and the independent safety and quality gates; no remote execution authority is permitted. See the [authoritative participation and architecture specification](docs/architecture/reciprocal-research-participation.md), [ADR-001](docs/architecture/adr-001-reciprocal-participation.md) and [collective research questions](research/questions/collective-learning.md). No contribution or hosted service is operational; access terms, privacy, security, ethics and legal review remain unresolved. The current local release and validation are independent of this future programme.

## Architecture and implementation status

Autoference is independent of the BaryonOS operating system. The intended architecture is hardware- and engine-extensible; the implementation currently comprises flat Python modules:

| Component | Implementation |
| --- | --- |
| Orchestration and reporting | `autotune.py` |
| Linux hardware inventory and safety checks | `hardware.py` |
| GGUF inspection and memory estimates | `gguf.py` |
| Capability registry, constraints, experimental search | `catalog.py` |
| llama.cpp runtime and HTTP/SSE benchmark adapter | `adapter.py` |
| Model-based candidate selection | `optimizer.py` |
| Opt-in external configuration hypotheses | `legacy.py` |
| Independent watchdog and checked execution | `guard.py`, `exec_checked.py` |
| Transactional experiment records | `database.py` |

The software includes conditional CPU threading and affinity, GPU-layer placement, CPU-MoE, KV/offload configuration, memory-loading options, MTP where recognized, and optional Optuna multivariate TPE with a mixed numeric/categorical kernel-regression fallback. Parameter availability is inferred from local metadata and help output; unknown options are recorded but not executed. The protected search policy also includes pair-coverage, fractional-factorial candidate proposals, crossover, mutation, distance-based novelty, random exploration, and repeat verification. These are not claims of complete covering arrays, formal MAP-Elites, BOHB, or SMAC implementations. See [architecture and compatibility](docs/architecture.md).

## Installation and use

Requirements: Linux, Python 3.10 or later, existing compatible GGUF model files and llama-server binary, and a functioning systemd user manager with cgroup v2 for actual inference experiments. No Python dependencies are required for the fallback; Optuna 4.8.0 is an optional tested integration. A checkout alone is sufficient:

```sh
git clone https://github.com/BaryonOS/Autoference.git
cd Autoference
python3 autotune.py --help
python3 autotune.py plan-only --server /path/to/llama-server --model /path/to/model.gguf
```

Inspect the generated manifest, parameter catalog and `allocation-plan.json` (bounded candidate-level allocation estimates and explicit rejection reasons) before starting a real experiment:

```sh
python3 autotune.py adaptive --server /path/to/llama-server --model /path/to/model.gguf
```

The default maximum wall budget is 45 minutes, with a same-day 21:45 Europe/Amsterdam cutoff. The context capacity is at least 524,288 tokens and never automatically reduced. Q8_0 key and value cache precision is the default reference; F16 is a separate protocol. Named references include a conservative CPU configuration and, when feasible, a statically selected GPU configuration. Repeat `--reference-config` for additional approved comparators; the first supplied reference is primary. A reference that cannot be measured or validated within the budget remains explicitly unmeasured or screen-only. Do not run as root, alter safety settings, or interrupt other inference processes. The [usage guide](docs/usage.md) explains planning, replay, resume, optional dependencies, and output handling.

## Safety and quality

The watchdog operates in a separate process; model execution requires a successful cgroup probe and verified memory/CPU limits. The runner stops or rejects candidates on missing telemetry, unsafe estimates, deadline violations, relevant resource pressure, or incompatible runtime semantics. It terminates only its own processes. GPU memory is estimated and monitored but is not hard-capped by CPU cgroups. Unknown driver, kernel, firmware, or hardware faults cannot be eliminated by application-level controls.

Within a protocol the model identity, context capacity and KV precision remain fixed. A seven-item chat smoke suite and repeated throughput measurements at actual prompt occupancies of 512, 2,048 and 8,192 tokens are required for a smoke-validated final selection. The configured 524,288-token capacity is not evidence that 524,288 tokens were processed. A passing smoke suite does not prove numerical equivalence or preservation of general model quality. [Safety and quality invariants](docs/safety-and-quality.md) govern future development.

## Research evidence and reproducibility

The initial import was checked against the delivered archive. Both original archive checksums, member hashes, test records and limitations are recorded in [provenance](research/provenance/import-verification.md). A fresh software test run passed all 32 tests with Python 3.13.5 and Optuna 4.8.0. These include synthetic GGUF and HTTP/SSE fixtures and supervised process tests, not actual GPU inference. No physical benchmark dataset, independently replicated acceleration, or statistically supported discovery is included in this repository at initialization. Pre-Autoference benchmarks are not Autoference research evidence. External configurations are read only with explicit `--legacy-root`; prior compatible Autoference observations are reused only in `resume` mode. No historical performance value seeds the default protocol.

The [experimental protocol](research/protocols/benchmark-v2.md), [evidence policy and registry](research/results/evidence.md), and [data specification](datasets/README.md) define how future results will be collected, preserved, interpreted and reproduced. A result may be preliminary, negative, or inconclusive. The [schema](datasets/schemas/experiment-v1.schema.json) is a prospective public-data format, not a claim that the current private JSONL exporter already implements it.

## Development and citation

See the [changelog](CHANGELOG.md), [roadmap](ROADMAP.md), [contribution requirements](CONTRIBUTING.md), [agent development requirements](AGENTS.md), and [security policy](SECURITY.md). The [literature record](research/literature/references.md) contains the primary references used to frame the methodology. Version-specific citation metadata are in [CITATION.cff](CITATION.cff); cite an immutable Git commit and the software version until a verified archival identifier becomes available.

The imported software and associated original artifacts retain the [MIT license](LICENSE). New scientific documentation is distributed under CC BY 4.0 as specified in [NOTICE.md](NOTICE.md); future original data may use CC0 after rights and privacy review. No external archival account, DOI or institutional affiliation is claimed.
