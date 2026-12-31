# Autoference

**BaryonOS-exclusive system optimization:** Autoference on Windows, Linux, macOS, Android and other existing operating systems performs local AI optimization and bounded reversible research experiments, not persistent system-wide adaptive configuration, scheduler replacement or OS-service management. The desktop app can look for a faster setting on Linux and on Windows x86-64. On Windows this was tried only with a trial build and a very small model on hosted test computers, not yet with a normal build on a person's own computer. On macOS the app shows the device, keeps preferences and looks for local AI that is already there. Full autonomous system optimization is a native BaryonOS feature; see ADR-005 and the scope audit below.

**Autoference is a general-purpose autonomous distributed hardware and software optimization research platform.** Local AI optimization is the first useful application; the long-term objective is empirically informed, safe and continuously adaptive native BaryonOS configuration. See [the overarching product and research decision](docs/architecture/adr-005-general-adaptive-optimization.md) and [scope audit](docs/audit/general-research-scope-20261208.md).

[![Fixed acceptance progress](docs/assets/progress.svg)](docs/PROGRESS.md)

[Execution roadmap](docs/ROADMAP.md) · [Progress and acceptance](docs/PROGRESS.md) · [Specialist delivery workflow](docs/roadmap/WORKFLOW.md) · [Project wiki](docs/wiki/index.md)

## Autoference Essential (development)

The native Rust/Tauri 2 development application includes local preferences, partial hardware and installed-model metadata discovery, read-only scientific knowledge inventory, native scientific contract tests and unsigned desktop development package verification. On Linux and on Windows x86-64 it can also compare a few settings for a local model with a `llama-server` program that the user supplies, and save or undo the faster setting. On Windows it cannot read the processor temperature, so it measures only on mains power and within short time limits. On Linux it can also run synthetic tests that the user has allowed. It does not yet provide verified model recommendations, model installation, guarded profile activation or data sharing, and no version has been released. See [native foundation and platform status](docs/architecture/essential-native-foundation.md) and the [persistent development handover](docs/development/essential-handover.md). The existing Python research installation and Orbitaal TUI remain independent.

A hardware-agnostic collaborative research project for autonomous AI inference optimization, experimental discovery and reproducible performance benchmarking. The existing research code is MIT-licensed; the intended future official application is free of monetary charge and contribution-based, with publicly inspectable source and a separately reviewed licensing transition.

## Collective research development

The [closed collective learning loop](docs/architecture/collective-closed-loop.md) exercises the entire fixture-only lifecycle through versioned ingestion, D1-compatible transactional coordination, Queue wake-ups, bounded training, separate logical evaluation, signed R2-compatible artifacts, transactional promotion and Rust recommendation parsing. The local Workerd test exercises actual runtime APIs with emulated bindings. No empirical participant uploads, live cloud data-plane processing, or production-trained model is authorized or operational.

## Abstract

The performance of local inference depends on interactions between model architecture, numerical representation, memory hierarchy, execution backend, and runtime configuration. Autoference investigates whether constrained, adaptive exploration of these interactions can improve inference performance within a finite experimental budget. The project treats model quality, system stability, and data integrity as constraints rather than expendable optimization objectives. It combines empirical measurements, capability discovery, model-based candidate selection, protected exploration, and independent safety supervision. The initial implementation is InferenceAutotuner v0.1.1, imported without changing its execution logic. The pre-benchmark audit revision (0.1.2) introduces targeted admission, search-domain, reference and provenance corrections. Revision 0.1.3 adds a guided local start and source-specific Qwen4Exp allocation accounting for the reviewed llama.cpp revision. Its current scope is Linux and a locally installed, compatible llama.cpp server. No physical inference speedup or universal hardware compatibility has yet been established by the published evidence.

## Research problem and objectives

Manual profiles, vendor recommendations, and one-factor-at-a-time benchmarks provide useful starting points, but do not necessarily reveal interactions among settings. An individually weak or adverse parameter may become beneficial in a different configuration. This is a falsifiable premise, not an observed general result. Autoference investigates adaptive configuration search, the cost of discovery, transferability, and the extent to which screening at short workloads predicts performance at longer workloads.

The project uses *organized serendipity* to describe a deliberate allocation of experimental resources to unexpected configurations, including those that existing assumptions would deprioritize. It does not denote a new established optimization algorithm. The [research questions and hypotheses](research/questions/hypotheses.md) and [methodology](research/methodology/search.md) define the initial investigation and comparison baselines.

## BaryonOS-exclusive automatic settings pilot

[ADR-006](docs/architecture/adr-006-baryonos-exclusive-adaptive-engine.md) defines the overarching product strategy: Autoference is a general autonomous hardware research platform, with local AI optimization as its first direct user benefit. Generated experiments and collective component-level intelligence ultimately enable BaryonOS to select and safely adapt its own settings by hardware and workload. The full persistent OS-wide settings pilot is exclusive to native BaryonOS; Autoference on existing operating systems performs bounded research and local AI optimization, not system-wide runtime management. The reCAPTCHA-inspired exchange is transparent, not hidden behavioral collection.

## Reciprocal research participation

[ADR-011](docs/architecture/adr-011-reciprocal-research-programme.md) sets the product model: the official Autoference research application is free of monetary charge and intended only for participants in the research programme. Joining is voluntary; within the programme participation is reciprocal, and there is no separate official edition without it. Joining is not consent to transmission: sending eligible, privacy-minimized scientific results needs a separate, prior authorization that can be withdrawn. Participants send automatically, per contribution or not at all, with the same functions. Ending participation keeps the configurations already obtained and all rights under the existing licence. No advertising, subscription or sale of user data is intended.

Any more restrictive licence for new components would need its own maintainer decision and a rights inventory. Existing MIT rights and current local development software remain unchanged. No mandatory access control, external contribution or hosted service is operational. The collective knowledge architecture remains a foundational development priority under [ADR-002](docs/architecture/adr-002-collective-adaptive-optimization.md).

The proposed network would investigate hardware similarity, transfer, collective prediction and complementary experiment recommendations to reduce avoidable computation and improve scientific discovery. These benefits are hypotheses, not established results. Shared recommendations remain subject to local user authorization and the independent safety and quality gates; no remote execution authority is permitted. See the [authoritative participation and architecture specification](docs/architecture/reciprocal-research-participation.md), [ADR-011](docs/architecture/adr-011-reciprocal-research-programme.md) and [collective research questions](research/questions/collective-learning.md). No contribution or hosted service is operational; access terms, privacy, security, ethics and legal review remain unresolved. Local releases and physical validation remain independent of hosted availability. The knowledge-store contracts and offline foundation are to be developed now, with durable best-known quality-qualified profiles, content-based deduplication and component-level learning. The eventual BaryonOS predictive consumer requires independently validated OS-domain evidence; no such integration is implemented.

## Autonomous workload research direction

[ADR-003](docs/architecture/adr-003-autonomous-workload-research.md) extends the shared research architecture with autonomous, reproducible, generated workloads for hardware characterization, system responsiveness, mixed loads and adaptive-policy transitions. The [prospective AW-P1 protocol](research/protocols/autonomous-workload-v1.md) defines the proposed test design. Experiments execute generated work on available hardware without requiring users to open applications or observing their actual computer use. Qualified results and best-known profiles remain domain/workload-specific. Cross-platform measurements inform hypotheses for future BaryonOS-native validation, not automatic OS settings. These extensions are requirements, not implemented functionality or measured benefits.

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

Requirements: Linux, Python 3.10 or later, existing compatible GGUF model files and llama-server binary, and a functioning systemd user manager with cgroup v2 for actual inference experiments. No Python dependencies are required for the fallback; Optuna is an optional integration pinned in `pyproject.toml`; the historical import tests below used Optuna 4.8.0. A checkout alone is sufficient:

**First installation:** copy the following two lines into a terminal. They place Autoference in your home directory and open its guided setup; no manual model or server paths are required when discovery finds them.

```sh
git clone https://github.com/BaryonOS/Autoference.git "$HOME/Autoference" &&
python3 "$HOME/Autoference/autotune.py"
```

**Already installed in that location?** Update and open the guided setup:

```sh
git -C "$HOME/Autoference" pull --ff-only &&
python3 "$HOME/Autoference/autotune.py"
```

The guide lists locally installed llama-server executables and GGUF models, including Hugging Face snapshot identities. Choose by number; when a file is not found, use the optional file picker or paste its location. The guide runs an inspection-only plan before offering a quick or adaptive benchmark. The default action after inspection is to finish without inference. Actual execution repeats the safety and isolation checks. It does not install llama.cpp, download model weights, or import old benchmark results.

For Qwen4Exp, the [allocation specification](docs/architecture/qwen4exp-memory.md) documents the supported runtime revision, cache geometry, RAM/VRAM admission, and remaining validation requirements. An unsupported revision or missing evidence blocks execution.

The default adaptive execution budget is 45 minutes (quick: 10, extended: 240, long-duration: 1,440); these are presets, not maximum durations. Explicit positive finite custom budgets can span multiple days, with no fixed daily cutoff. The guided menu supports a custom duration and an optional absolute stop. `--deadline HH:MM` (today in Europe/Amsterdam) or an ISO 8601 timestamp with UTC offset can shorten, but never extend, the selected budget. The independent watchdog and 55-second cleanup reserve remain in force. The context capacity is at least 524,288 tokens and never automatically reduced. Q8_0 key and value cache precision is the default reference; F16 is a separate protocol. Named references include a conservative CPU configuration and, when feasible, a statically selected GPU configuration. Repeat `--reference-config` for additional approved comparators; the first supplied reference is primary. A reference that cannot be measured or validated within the budget remains explicitly unmeasured or screen-only. Do not run as root, alter safety settings, or interrupt other inference processes. The [usage guide](docs/usage.md) explains planning, replay, resume, optional dependencies, and output handling.

Version 0.1.4 adds [integrated admission and capability detection](docs/architecture/memory-admission-v014.md), a named low-memory CPU comparator, independent hybrid admission and explicit reference selection via `--primary-reference`. The plan records excluded options and the minimum evaluated memory requirement when blocked.

Version 0.1.5 fixes [runtime evidence logging](docs/architecture/runtime-evidence-v015.md) for the reviewed llama.cpp revision. The original safety veto is retained; a documented narrow local retry review is available for the specific earlier instrumentation abort.

Version 0.1.6 adds an optional [live research dashboard](docs/live-dashboard.md) with Rich when locally installed, a standard-library text fallback, and `--no-dashboard` for unrendered runs. It is local-only and does not change the scientific qualification or safety rules.

## Safety and quality

The watchdog operates in a separate process; model execution requires a successful cgroup probe and verified memory/CPU limits. The runner stops or rejects candidates on missing telemetry, unsafe estimates, deadline violations, relevant resource pressure, or incompatible runtime semantics. It terminates only its own processes. GPU memory is estimated and monitored but is not hard-capped by CPU cgroups. Unknown driver, kernel, firmware, or hardware faults cannot be eliminated by application-level controls.

Within a protocol the model identity, context capacity and KV precision remain fixed. A seven-item chat smoke suite and repeated throughput measurements at actual prompt occupancies of 512, 2,048 and 8,192 tokens are required for a smoke-validated final selection. The configured 524,288-token capacity is not evidence that 524,288 tokens were processed. A passing smoke suite does not prove numerical equivalence or preservation of general model quality. [Safety and quality invariants](docs/safety-and-quality.md) govern future development.

## Research evidence and reproducibility

The initial import was checked against the delivered archive. Both original archive checksums, member hashes, test records and limitations are recorded in [provenance](research/provenance/import-verification.md). A fresh software test run passed all 32 tests with Python 3.13.5 and Optuna 4.8.0. These include synthetic GGUF and HTTP/SSE fixtures and supervised process tests, not actual GPU inference. No physical benchmark dataset, independently replicated acceleration, or statistically supported discovery is included in this repository at initialization. Pre-Autoference benchmarks are not Autoference research evidence. External configurations are read only with explicit `--legacy-root`; prior compatible Autoference observations are reused only in `resume` mode. No historical performance value seeds the default protocol.

The [experimental protocol](research/protocols/benchmark-v2.md), [evidence policy and registry](research/results/evidence.md), and [data specification](datasets/README.md) define how future results will be collected, preserved, interpreted and reproduced. A result may be preliminary, negative, or inconclusive. The [schema](datasets/schemas/experiment-v1.schema.json) is a prospective public-data format, not a claim that the current private JSONL exporter already implements it.

## Development and citation

See the [changelog](CHANGELOG.md), [roadmap](ROADMAP.md), [contribution requirements](CONTRIBUTING.md), [agent development requirements](AGENTS.md), and [security policy](SECURITY.md). The [literature record](research/literature/references.md) contains the primary references used to frame the methodology. Version-specific citation metadata are in [CITATION.cff](CITATION.cff); cite an immutable Git commit and the software version until a verified archival identifier becomes available.

The imported and currently MIT-licensed software and associated original artifacts retain the [MIT license](LICENSE). The prospective official-app licence boundary is specified in ADR-011 and [NOTICE.md](NOTICE.md); no previously granted rights are withdrawn. New scientific documentation is distributed under CC BY 4.0 as specified in [NOTICE.md](NOTICE.md); future original data may use CC0 after rights and privacy review. No external archival account, DOI or institutional affiliation is claimed.

From 0.1.8, [workload-aware final validation](docs/architecture/validation-scheduling-v018.md) reserves time for complete mandatory stages and records per-criterion qualification diagnostics.

From 0.1.9, the [persistent research-session and campaign specification](docs/architecture/persistent-research-v019.md) separates local measurement identity from research policy. Explicit resume can reconstruct eligible observations from a run or campaign, but never restores a previous process or exact optimizer trajectory. This release requires fresh physical validation.
