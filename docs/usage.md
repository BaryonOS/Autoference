# Installation and operation

## Requirements and startup

Use a normal, non-root Linux user with Python >= 3.10, local GGUF files, a compatible llama-server executable, required telemetry, cgroup v2 and a functioning systemd user manager. The program performs no model/software downloads and does not change drivers, firmware or system settings. Inference is blocked if the required containment cannot be demonstrated.

From the repository root:

```sh
python3 autotune.py --help
python3 autotune.py --list-models
python3 autotune.py plan-only --server /path/to/llama-server --model /path/to/model.gguf
```

The discovery defaults include `~/ai/llama.cpp/build/bin/llama-server`, fallback to a local `llama-server` on PATH, and local model search roots. For split GGUF models select the first shard. If several equally preferred Qwen4 candidates are discovered, supply `--model`; do not assume that the automatic choice matches a production model. Planning does not load a model, although it can probe the selected binary and inspect local files. A successful plan is not a hardware safety certification. Review the manifest, catalog and `allocation-plan.json` before inference. The latter records a bounded deterministic design (up to 4,096 unique configurations and a 15-second allocation-audit budget), including per-candidate admission, estimated bytes and concrete rejection reasons. Counts describe only that design, not all possible combinations. The manifest and report summarize the counts. No model is loaded.

```sh
python3 autotune.py adaptive --server /path/to/llama-server --model /path/to/model.gguf
python3 autotune.py quick --minutes 10 --cpu-only --server /path/to/llama-server --model /path/to/model.gguf
```

The second command is an example of a separate CPU-only study, not a step to execute concurrently. Use `--output` to select a private output directory; the default is `~/ai/autotuner-results`. `--minutes` accepts a positive budget no greater than 45; `--deadline HH:MM` may shorten, not extend, the local 21:45 Europe/Amsterdam cutoff. The standard context is 524,288; smaller contexts are rejected. `--extra-reserve-gib` can increase the reserve. Do not initiate tests while another inference, benchmark or model download is active. The program does not terminate those processes.

## Reference, optimizer and quality

The primary default is a conservative CPU configuration with Q8_0 K/V. A separately named, statically memory-feasible GPU comparator is included when a safe GPU is mapped. Its configuration is chosen without performance data. Supply `--reference-config /path/to/config.json` repeatedly for additional reviewed comparators; the first supplied configuration becomes primary. Every config must match the discovered local parameter space and canonical conditions. Identical configurations share one measurement; reference screens and final validation are distinct, and unavailable or incomplete references are reported as such. F16 can be investigated in a separate run with `--kv-cache f16`; do not merge F16 and Q8_0 rankings. The same model is retained within a run. Greedy performance sampling, raw token accounting, log evidence and seven quality smoke tests do not establish mathematical equivalence or general quality preservation.

Python's standard library suffices. Optional TPE can be installed explicitly in an isolated environment before any experiment (not by Autoference):

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'optuna==4.8.0'
.venv/bin/python autotune.py --help
```

Numeric domains for GPU layers, batches, expert cache and draft parameters have fixed hardware/context-aware bounds within the run; their coarse design levels grow through interval refinement and global sampling. Optuna uses stable integer distributions. Each candidate is still checked against current physical memory and isolation constraints. Use `--optimizer fallback` to select the kernel model. `--seed 74123` is the default. Wall-time measurements and live resource state make exact adaptive trajectories non-deterministic across runs. Optuna studies are reconstructed from comparable SQLite observations, not checkpointed sampler RNG state.

## Output, interruption and replay

`experiments.sqlite3` persists run and experiment records. Each session has a manifest, catalog, report, selection JSON, raw JSONL export, CSV summary and per-experiment logs/telemetry. Screen results are not final-quality results. `best-*-config.json` is written only when a final candidate satisfies the smoke criteria. Ctrl+C requests controlled termination; verify cleanup and machine state before resuming. Ordinary `adaptive` and `quick` runs start without historical scores or configuration seeds. `resume` explicitly opts into comparable Autoference observations within a fresh budget, not necessarily the exact old random trajectory. To opt into external, unscored configuration hypotheses, supply `--legacy-root /path/to/old/benchmarks`. No external scores enter training or rankings. Historical unsafe Autoference configurations remain subject to safety vetoes in all modes. Preserve the same output directory, model, engine, context and KV protocol.

A saved configuration can be re-evaluated through guarded execution:

```sh
python3 autotune.py adaptive --server /path/to/llama-server --model /path/to/model.gguf --replay-config /path/to/best-combined-config.json
```

Raw commands emitted in reports are not guarded replay commands. Do not use them to bypass resource isolation. Output contains private paths, process arguments, transient local API credentials, hardware identifiers and logs. Review and sanitize before sharing. See [data policy](../datasets/README.md).

## Software tests

```sh
python3 -m unittest discover -s tests -v
```

The tests use synthetic GGUF/HTTP fixtures and short supervised child processes. Without Optuna its specific test is skipped; the fallback remains tested. They do not download models or run a real inference workload. See [the verified test record](../research/provenance/import-verification.md).
