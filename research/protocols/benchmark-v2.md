# Experimental protocol v2.0 — pre-benchmark audit revision

**Status:** prospective correction to [protocol v1.0](benchmark-v1.md). Software revision 0.1.2 uses the runtime signature `native-sse-cold512-gen64-v3-audit` plus the fixed KV precision. No physical experiment or new performance result is asserted.

## Evidence boundary

The default run starts without external benchmark configurations or historical scores. Explicit `--legacy-root` extracts approved local configurations as unscored hypotheses; every candidate requires a new Autoference measurement. No pre-Autoference benchmark is an Autoference dataset or empirical result. Explicit `resume` alone reuses comparable Autoference observations. Prior unsafe configurations remain safety exclusions even in fresh runs. Runtime records remain private until reviewed for export. The original source and archive checksums remain immutable.

## Admission

Retain the model, minimum context capacity of 524,288 tokens, chosen Q8_0 or separate F16 protocol, independent watchdog, cgroup isolation, host reserve and running telemetry limits. The admission budget for a mapped dedicated GPU is current free VRAM less max(2 GiB, 15% of total VRAM); the prior 55% allocation ceiling is not a safety-monitor threshold and is replaced by this physical-budget rule. Host peak estimates retain full weights, full-context target KV, duplication, scratch, recurrent state, extra load/repack allocations and GPU staging allowance. No swap or GTT credit is allowed.

Per-layer expert accounting remains conditional on recognized tensor names. All unknown global tensors are counted. The reviewed upstream revision identifies input placement on CPU and assigns output separately; only a recognized hybrid Qwen architecture with an explicit output weight permits removal of the input embedding from the GPU bound when MTP is not active. Tied or unknown tensors remain counted. The reviewed bundled MTP implementation constructs the draft context on the existing model, with tail-only attention cache for the recognized Qwen hybrid architectures. Under the reported reviewed revision and complete tail metadata, budget one additional F16 tail cache plus draft work and recurrent rollback allowance, without duplicating shared head weights. On unreviewed builds, retain the full-model F16 draft cache and additional head-weight allowance. Target KV still includes all metadata-described layers as a conservative bound. Draft scratch and rollback allowance increase with larger drafts; exact device allocator peaks and fork behavior remain unverified. Estimates are admission heuristics, not physical measurements or guarantees.

The reviewed source is ggml-org (2026), *llama.cpp*, commit [c0bdc415ba4e845d6d26dc952148a2be50bd4201](https://github.com/ggml-org/llama.cpp/commit/c0bdc415ba4e845d6d26dc952148a2be50bd4201): [model placement and memory construction](https://github.com/ggml-org/llama.cpp/blob/c0bdc415ba4e845d6d26dc952148a2be50bd4201/src/llama-model.cpp#L1947-L1974), [Qwen hybrid cache filtering](https://github.com/ggml-org/llama.cpp/blob/c0bdc415ba4e845d6d26dc952148a2be50bd4201/src/llama-model.cpp#L3427-L3502), [tail-only cache and bundled model context](https://github.com/ggml-org/llama.cpp/blob/c0bdc415ba4e845d6d26dc952148a2be50bd4201/src/llama-model.cpp#L3580-L3598) and [draft context initialization](https://github.com/ggml-org/llama.cpp/blob/c0bdc415ba4e845d6d26dc952148a2be50bd4201/common/speculative.cpp#L3235-L3295). A reported revision is not independent binary authentication; record the local binary checksum and verify actual allocations before claiming accuracy.

## Search and reference profiles

Numerical domains have recorded integer bounds and steps: GPU layers and first-N CPU experts use model layer count; batch and microbatch use requested context and available host capacity; expert-cache capacity derives from available physical VRAM; draft length uses a conservative engineering bound of 32 pending physical validation. Coarse design levels grow through interval subdivision, globally sampled values and neighbors of observations, including low-performing observations. Optuna uses stable integer distributions and the fallback uses normalized numeric distance. Random exploration samples the entire bounded domain without performance filtering; every candidate is still canonicalized and checked against live constraints. The protected strategy allocation is unchanged.

Before measuring, name the primary comparator and additional references: conservative CPU, static memory-feasible GPU when available, and repeatable user-approved JSON configurations. Identical configurations share measurements; the first explicit user reference becomes primary. Reference admission does not depend on observed throughput. Measure references under the same workload, model, context, KV precision and safety rules as candidates; independently validate each where budget permits. Report screen-only and final comparison separately; never fabricate a relative gain against an unmeasured or unvalidated reference. Preserve the 512/2,048/8,192 workload weights, seven quality smoke checks, repeat and token-accounting gates of protocol v1.0.

## Safety and output

A successful measurement requires normal supervisor termination after the owned stop request, confirmed cleanup, a matching fresh terminal status and watchdog exit code zero. Any unexpected guard fault excludes that measurement from training, ranking and final selection, records an unsafe attempt transactionally and terminates the search. Timeouts cannot become successful observations. All existing hard deadlines and reserves remain. The local 45-minute maximum and same-day 21:45 cutoff are unchanged.

Planning produces `allocation-plan.json` with a finite deterministic design (up to 4,096 canonical unique candidates and 15 seconds for the audit), including admissible and blocked configurations and concrete reasons. It uses no inference. Counts describe only the evaluated design, not the complete search space or measured physical allocation. The manifest and report summarize the audit. Future physical validation must compare estimated and observed peak allocations under the same runtime revision and configuration.

All publication and prospective confirmatory requirements in protocol v1.0 and the [data policy](../../datasets/README.md) remain applicable. No benchmark from this revision is claimed until actually performed and verified.

## Runtime signature revision v4 (0.1.3)

The [Qwen4Exp allocation specification](../../docs/architecture/qwen4exp-memory.md) adds an architecture-specific static admission and initialization-evidence gate, not a change to the workload or quality objectives. The new signature is `native-sse-cold512-gen64-v4-qwen4exp` with the selected precision suffix. Earlier runs are not silently reused for ranking. The guided start runs inspection before explicit local authorization of inference; it does not import predecessor data. All resource limits and the independent watchdog remain in force.

## Runtime signature revision v5 (0.1.4)

The [integrated admission correction](../../docs/architecture/memory-admission-v014.md) refines capability detection and memory components. Comparator selection is independent of historical performance and can choose a separately named admissible static configuration when the conservative CPU reference is blocked. The signature is `native-sse-cold512-gen64-v5-admission` plus fixed precision; workload, model, context, quality, safety limits and protected exploration remain unchanged.

## Runtime signature revision v6 (0.1.5)

The [instrumentation correction](../../docs/architecture/runtime-evidence-v015.md) fixes the reviewed runtime's numeric evidence log level at 4 and verifies it before measured warm-up. The signature is `native-sse-cold512-gen64-v6-evidence-log4` plus fixed precision. No allocation, workload, optimization or physical safety thresholds change. A narrowly reviewed retry of an earlier instrumentation abort preserves the original transaction and all other safety vetoes.

## Session scheduling correction (0.1.7)

The initial same-day 21:45 local cutoff described above was specific to the original experiment. From 0.1.7, the 45-minute maximum execution budget remains, with an optional earlier user-selected absolute stop and unchanged independent watchdog deadlines and 55-second cleanup reserve. The effective budget and cutoff are recorded in each manifest. The scheduling correction does not change the v6 workload/evidence protocol, physical admission thresholds, optimizer or interpretation of previous records. No physical benchmark is asserted.

## Validation scheduling revision (0.1.8)

The [workload-aware scheduling correction](../../docs/architecture/validation-scheduling-v018.md) changes the allocation of authorized time, not the v6 measurement workload or the qualification criteria. The scheduling revision participates in the resume signature. Incomplete prior experiments remain unqualified; no predecessor results are imported.

## Persistent research revision (0.1.9)

[The persistent research specification](../../docs/architecture/persistent-research-v019.md) supersedes the earlier temporary maximum duration. It does not change the v6 short measurement protocol or the independent 512/2,048/8,192 qualification weights. Local compatibility requires recorded model, binary, hardware, driver environment, workload and canonical configuration evidence, with separate policy and presentation metadata. Historical observations remain historical; an incomplete final cannot be retroactively qualified. No physical benchmark is asserted.
