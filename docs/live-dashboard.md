# Live research dashboard

Autoference 0.1.6 adds a separate, local presentation layer. It does not change model weights, context, KV precision, requests, optimization rules, resource admission, watchdog thresholds or the experimental qualification gate. Version 0.1.5 remains the independent runtime-evidence correction.

## Running

From the checkout, run `python3 autotune.py` for the guided setup. `--dashboard auto` is the default: an in-place Rich display when Rich is already available and both output streams are terminals; otherwise periodic plain-text snapshots on stderr. Existing stdout output remains available in text/off modes; redirected output and CI never receive Rich control sequences. No dependency is installed automatically. `--dashboard rich` requests Rich with the same safe fallback. `--dashboard text` requests plain text. `--no-dashboard` (or `--dashboard off`) disables event state and rendering, retaining ordinary CLI messages. List-models continues to produce its original output without a dashboard.

To enable Rich deliberately, install the optional extra in an existing virtual environment, for example `python -m pip install '.[dashboard]'` from the repository. This is optional and is never part of local discovery or inference startup. The existing optimizer extra is independent.

The guided menu keeps its prompts separate from the renderer. Its inspection subprocess has an elapsed inspection clock, not a fictional inference-time percentage. The benchmark subprocess displays its own real elapsed time and remaining budget including setup and cleanup. The bar is elapsed budget, not percentage of completed research. Unknown-duration discovery/loading/verification steps are indeterminate. Model hashing shows actual bytes read per shard against its inspected file size; plan-only does not claim a model content hash.

## Observable execution

The display uses structured snapshots from the existing execution path. It distinguishes discovery, hardware, runtime capabilities, metadata, hashing, allocation planning, isolation, reference, exploration, final testing and reporting. Static audit counts refer to the bounded design, not the full search space. Reference admission counts refer to actual estimate calls, not unique trials. Optimizer candidate-check counts refer to the existing predicate invocations, including vetoed/blocked proposals; these are not completed inference experiments.

For an active experiment it shows its durable identifier, configuration, policy category and recorded proposal strategy, together with a descriptive explanation of that strategy. Model loading is explicitly indeterminate until existing readiness checks return; the runtime evidence gate is shown separately. No progress is inferred from server file size or elapsed time.

For native completion requests the dashboard observes the existing SSE token IDs. It does not count text characters, chunks, or speculative draft proposals as generated tokens. First-chunk latency is the existing measured TTFT; the live stream rate is a provisional received-token rate, not native generation throughput. Native final timing values replace the live observation only once the existing request checks pass. No request parameter, additional progress endpoint, or parallel server call is added. Prefill counts and rates are shown only when the reviewed runtime's existing task-identified log lines can be attributed unambiguously to the current request. Otherwise the display says the processed count is not observed. Cached requests keep the distinction between requested, actually evaluated and cached tokens; no rounded runtime percentage is converted to a token count.

The reviewed prefill log semantics come from ggml-org (2026), [server-context.cpp](https://github.com/ggml-org/llama.cpp/blob/aace1f59402c58ada651eb08b736b2edaac597d0/tools/server/server-context.cpp#L770-L784) and the [new-prompt task marker](https://github.com/ggml-org/llama.cpp/blob/aace1f59402c58ada651eb08b736b2edaac597d0/tools/server/server-context.cpp#L4018-L4034). The renderer requires the exact source revision and matching task/slot and prompt size. Prefill log samples can be absent, particularly for short prompts. No fabricated progress or ETA replaces them.

Experiment counts follow completed local database transactions. A successful observed result requires the existing valid supervisor termination and a successful experiment status. Reference comparisons use a measured same-session primary reference, not a static estimate. The best observed generation, prefill and combined measurements are provisional. Final smoke-validated findings use the **same qualification predicate as the research report**, including an independently reloaded qualifying reference; seven smoke checks do not establish general model quality equivalence or independent scientific replication. Incomplete tests are never promoted to validated findings.

## Safety and overhead

The independent watchdog continues to write its existing telemetry and status files. The renderer reads bounded tails of those files and the existing server log, and can display available RAM, RAM estimate from total minus available, VRAM/GTT, sensor temperatures, cumulative swap activity, PSI, cgroup memory and heartbeat age. The latest sample is timestamped; absent, stale or unverifiable data are marked as such. A displayed running state or cgroup path is not a new safety verdict. The renderer neither polls the inference server nor changes the watchdog, cgroup, kernel or model. The raw experiment records, logs, manifests, selection, CSV and reports are preserved. No telemetry leaves the machine.

The main process publishes small in-memory snapshots, throttled during hashing and SSE streaming. A single daemon renderer owns presentation I/O: at most two periodic Rich refreshes per second or one text refresh per three seconds (plus final summary). A terminal that stalls cannot make a token callback wait on rendering. Narrow Rich terminals prioritize the active phase and watchdog, and rotate remaining details; resizing is handled per frame. Text mode retains all detail. UI errors fall back or remain isolated from research execution. The renderer is stopped after report generation with a bounded join; terminal I/O is not a prerequisite for watchdog cleanup.

The presentation mode and revision are recorded in the manifest and, when enabled, the experiment signature to prevent accidental resume across instrumentation modes. The workload protocol remains v6. A local `dashboard-summary.json` records renderer frames, thread CPU time when available, failures and shutdown status. The disabled mode keeps no display state and does not render.

Run `python3 tools/measure_dashboard_overhead.py` for a reproducible **synthetic software** measurement of incremental event-publication CPU cost and renderer thread CPU time. CI exercises text fallback and optionally Rich on an in-memory simulated terminal; it does not download weights or perform inference. This is not a measurement of overhead on the user's model/hardware, nor proof of zero timing interference. For sensitive performance comparisons use the same presentation mode, or run with `--no-dashboard` throughout; physical overhead requires separate controlled paired measurements.

## Reference

ggml-org. (2026). *llama.cpp* (Commit aace1f59402c58ada651eb08b736b2edaac597d0) [Source code]. GitHub. https://github.com/ggml-org/llama.cpp/tree/aace1f59402c58ada651eb08b736b2edaac597d0

From v0.1.7 the guided menu offers a custom execution duration and optional absolute stop. An exhausted execution budget is shown separately from inspection; the existing maximum duration and independent watchdog/cleanup deadlines remain binding.
