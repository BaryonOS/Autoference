# Installation and operation

## Requirements and startup

Use a normal, non-root Linux user with Python >= 3.10, local GGUF files, a compatible llama-server executable, required telemetry, cgroup v2 and a functioning systemd user manager. The program performs no model/software downloads and does not change drivers, firmware or system settings. Inference is blocked if the required containment cannot be demonstrated.

## Guided start (recommended)

For a fresh checkout, enter these lines in a terminal:

```sh
git clone https://github.com/BaryonOS/Autoference.git "$HOME/Autoference" &&
python3 "$HOME/Autoference/autotune.py"
```

For later starts, run `python3 "$HOME/Autoference/autotune.py"`. If you installed it in another directory, open that folder in your file manager, open its terminal and run `python3 autotune.py`. The no-argument default is now guided mode. Choose an existing executable and model by number. If discovery cannot find your file, choose P for the optional installed graphical file picker or paste/drag the complete file path; Q cancels. No dependency or model download is performed. Split GGUF files are grouped by their shard set. HF snapshot paths sharing every underlying shard file are grouped as aliases, while separate snapshots with equal size remain distinct. Tokenizer-only GGUF files are excluded.

The guide executes `plan-only` before offering inference. It blocks launch on an unsuccessful plan, active processes, unsafe telemetry or blocked primary reference. Choose 1 (default) to finish, 2 for a quick benchmark, or 3 for the adaptive benchmark. The runner independently repeats its real preflight and isolation checks. The guide does not import historical data.

## Explicit command-line modes

From the repository root, `python3 autotune.py --help` lists the options and `python3 autotune.py --list-models` inventories models. `python3 autotune.py plan-only` performs static inspection when the automatic selection is unambiguous. For automation, select an explicit mode and supply the real path values for `--server` and `--model` if needed; those options are not required in the guided setup. The first shard may be specified for split GGUF models. Use `--model-root` to add a discovery directory. Planning does not load a model, although it can probe the selected binary and inspect local files. A successful plan is not a hardware safety certification. Review the manifest, catalog and `allocation-plan.json` before inference. The latter records a bounded deterministic design (up to 4,096 unique configurations and a 15-second allocation-audit budget), including per-candidate admission, estimated bytes and concrete rejection reasons. Counts describe only that design, not all possible combinations.

For Qwen4Exp the plan records separate regular K/V, indexer, recurrent and optional draft allocations, temporary workspace, weight working set and full-file-residency scenario. See [the architecture-specific specification](architecture/qwen4exp-memory.md) and [integrated admission](architecture/memory-admission-v014.md). The plan includes capability exclusions and the minimum evaluated available-RAM requirement. Clean file-backed pages remain cgroup-accounted.

Use `--output` to select a private output directory; the default is `~/ai/autotuner-results`. `--minutes` accepts an explicitly authorized positive finite budget without a fixed 45-minute cap. Adaptive/initial/resume default to 45 minutes, quick to 10, extended to 240 and long to 1,440; `custom` requires `--minutes` or an explicit future deadline; the budget starts with the actual benchmark subprocess, including its setup and cleanup. The guided menu offers custom duration and an optional absolute stop. `--deadline HH:MM` means today in Europe/Amsterdam; an ISO 8601 date/time with UTC offset can specify a stop across midnight. An explicit stop can only shorten the duration, and past times are not rolled forward. The guide freezes the date of a clock-only choice when entered. The menu hides benchmarks when less than the existing minimum reference allowance (60 s), isolation-probe allowance (18 s) and cleanup reserve (55 s) remain, and rechecks at authorization. Read-only inspection remains available even after a cutoff. No fixed 21:45 cutoff applies in v0.1.7. The standard context is 524,288; smaller contexts are rejected. `--extra-reserve-gib` can increase the reserve. Do not initiate tests while another inference, benchmark or model download is active. The program does not terminate those processes.

## Reference, optimizer and quality

The fixed Q8_0 K/V protocol retains a conservative CPU comparator. Qwen4Exp also has a separately named low-memory CPU comparator (32/32 batch and microbatch, mmap, lazy on when supported, no repack). Auto mode selects an admitted named comparator or, if needed, a static candidate from the bounded audit. Use `--primary-reference cpu_only`, `--primary-reference cpu_low_memory` or `--primary-reference hybrid_gpu` to select explicitly. A blocked explicit choice is not silently replaced. A separately named, statically memory-feasible GPU comparator is included when a safe GPU is mapped. Its configuration is chosen without performance data. Supply `--reference-config /path/to/config.json` repeatedly for additional reviewed comparators; the first admitted user configuration has priority in auto mode. Every config must match the discovered local parameter space and canonical conditions. Identical configurations share one measurement; reference screens and final validation are distinct, and unavailable or incomplete references are reported as such. F16 can be investigated in a separate run with `--kv-cache f16`; do not merge F16 and Q8_0 rankings. The same model is retained within a run. Greedy performance sampling, raw token accounting, log evidence and seven quality smoke tests do not establish mathematical equivalence or general quality preservation.

Python's standard library suffices. Optional TPE can be installed explicitly in an isolated environment before any experiment (not by Autoference):

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'optuna==4.8.0'
.venv/bin/python autotune.py --help
```

Numeric domains for GPU layers, batches, expert cache and draft parameters have fixed hardware/context-aware bounds within the run; their coarse design levels grow through interval refinement and global sampling. Optuna uses stable integer distributions. Each candidate is still checked against current physical memory and isolation constraints. Use `--optimizer fallback` to select the kernel model. `--seed 74123` is the default. Wall-time measurements and live resource state make exact adaptive trajectories non-deterministic across runs. Optuna studies are reconstructed from comparable SQLite observations, not checkpointed sampler RNG state.

## Output, interruption and replay

`experiments.sqlite3` persists run and experiment records. Each session has a manifest, catalog, report, selection JSON, raw JSONL export, CSV summary and per-experiment logs/telemetry. Screen results are not final-quality results. `best-*-config.json` is written only when a final candidate satisfies the smoke criteria. Ctrl+C requests controlled termination; verify cleanup and machine state before resuming. Ordinary `adaptive` and `quick` runs start without historical scores or configuration seeds. `resume` explicitly opts into comparable Autoference observations within a fresh budget, not necessarily the exact old random trajectory. To opt into external, unscored configuration hypotheses, supply `--legacy-root /path/to/old/benchmarks`. No external scores enter training or rankings. Historical unsafe Autoference configurations remain subject to safety vetoes in all modes. Preserve the same output directory, model, engine, context and KV protocol.

A saved configuration can be re-evaluated through explicit guarded adaptive mode using the actual saved JSON file with `--replay-config`. Supply the same model, server, context and KV protocol. The guided menu does not offer replay.

Raw commands emitted in reports are not guarded replay commands. Do not use them to bypass resource isolation. Output contains private paths, process arguments, transient local API credentials, hardware identifiers and logs. Review and sanitize before sharing. See [data policy](../datasets/README.md).

## Software tests

```sh
python3 -m unittest discover -s tests -v
```

The tests use synthetic GGUF/HTTP fixtures and short supervised child processes. Without Optuna its specific test is skipped; the fallback remains tested. They do not download models or run a real inference workload. See [the verified test record](../research/provenance/import-verification.md).

## Instrumentation-only retry (0.1.5)

The [runtime evidence correction](architecture/runtime-evidence-v015.md) sets the reviewed runtime's fixed verbosity to 4. A prior v0.1.4 missing-evidence abort remains an unsafe record. With explicit human review, use `--retry-instrumentation RUN_ID:EXPERIMENT_ID` in guided or explicit benchmark mode, using the same output directory, model, binary, context, precision and primary configuration. Replace RUN_ID and EXPERIMENT_ID with the original local identifiers. The narrow validation refuses missing/conflicting evidence or actual safety incidents; it does not modify the historical record or bypass live preflight. The guided inspection still runs before authorization to benchmark.

## Live dashboard

The default terminal presentation is described in [Live research dashboard](live-dashboard.md). Use `--dashboard text` for plain periodic status, or `--no-dashboard` to preserve unrendered execution. Rich is optional; install the dashboard extra only if desired. Neither display mode nor missing UI evidence overrides any safety or measurement gate.

## Workload-aware final validation

See the [validation scheduling specification](architecture/validation-scheduling-v018.md). The scheduler prioritizes a fully validated primary reference and promising candidate, reports estimated/actual stage durations and preserves incomplete attempts. The original session budget and all safety/quality gates remain binding. `scheduling.jsonl` and `selection.json` explain decisions and outcomes.

### Persistent research campaigns (0.1.9)

Examples (supply existing local model and executable paths when discovery is not unambiguous):

```sh
python3 autotune.py extended --minutes 240 --no-dashboard
python3 autotune.py custom --minutes 2880 --no-dashboard
python3 autotune.py resume --resume-run RUN_ID --minutes 240 --no-dashboard
python3 autotune.py resume --resume-campaign CAMPAIGN_ID --minutes 240 --no-dashboard
```

These explicit benchmark modes authorize actual local inference when run by the operator. They are not read-only examples to execute without authorization. The current manifest and `selection.json` expose `campaign_id` and `session_id`. An ordinary new session creates a new campaign. `resume --resume-campaign` selects one compatible campaign; `--resume-run` selects one run and continues its campaign when compatible. Plain `resume` explicitly warm-starts a new campaign from verified compatible local observations. Older records remain unchanged. A new authorization, current preflight and independent watchdog always apply. `checkpoint.json` is a convenience view; the SQLite run, campaign and experiment transactions are authoritative. See [the architecture and limitations](architecture/persistent-research-v019.md).

For a pre-release candidate, use the separate [v0.1.9 release acceptance procedure](release-acceptance-v019.md) rather than upgrading an existing checkout or migrating the original results in place.
