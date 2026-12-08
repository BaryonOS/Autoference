# Persistent local research sessions and campaigns (0.1.9)

## Authorization and separation

The current fixed-context Q8_0 v6 benchmark remains intact. Quick defaults to 10 minutes, initial/adaptive/resume to 45, extended to 240, and long-duration to 1,440. Custom authorization is positive and finite, including offset-bearing absolute deadlines. A clock-only deadline is for the current local day and ambiguous clock-change times require an explicit offset. Every session has fresh live preflight, a fresh primary reference, both monotonic and wall-clock deadlines, and the 55-second cleanup reserve. No session is automatically extended. Expired authorization cannot load a model. Simulated clock tests are not physical reliability evidence.

The adaptive loop is not limited to 80 selection attempts. Proposal rounds have finite candidate-generation work and a separate time bound. Repeated absence of useful admissible candidates across strategies is recorded as bounded search failure, not proof of global exhaustion. Workload estimates reserve the complete primary and promising candidate validations where defensible. Measurements, failed attempts, quality-incomplete finals and qualified finals remain distinct. The optimizer fits a bounded subset of observations; original observations are not deleted.

## Local database and reconstruction

Schema version 1 adds research_campaigns and campaign_sessions to the existing SQLite runs, experiments and research_checkpoints tables. Migration is transactional and preserves the original rows. New campaign membership and run insertion are atomic. Recovery marks interrupted running transitions abandoned; it does not assert that a prior GPU allocation or process is live. A bounded integrity check is required before resume; corruption or a failed check refuses resume rather than recreating the database. Back up the database and related WAL/SHM safely with SQLite's backup facilities, not a live partial file copy. Automatic repair of corrupted scientific evidence is deliberately not attempted.

An ordinary session starts a new campaign. Explicit resume of one campaign selects member runs and the exact observation IDs previously authorized in their recorded source provenance. Resume of one run selects that run and its recorded source observations, and can continue its existing compatible campaign. The derived source set is flattened and rechecked for current compatibility on each resume; it never expands a source run to unrelated observations. An unscoped resume creates a new warm-start campaign from eligible local observations. Legacy runs are not assigned retroactive campaign membership. The campaign/session ID and source kind are stored with fresh authorization; old deadlines are not reused. Checkpoints append in SQLite, with a replaceable convenience checkpoint.json. The optimizer is reconstructed from compatible observations, not restored bit-for-bit. An interrupted or incomplete checkpoint does not invalidate already committed experiments.

## Compatibility

The original execution signature remains immutable. Measurement identity v1 hashes separately the model file identity, binary and reported engine version/build options, stable CPU information and topology, memory capacity, recorded GPU identity and PCI information, kernel/OS, fixed context capacity, cold prompt/output counts, KV precision, and protocol/evidence logging. Policy, search domain, reference selection, display and optimizer are separate research metadata. Instantaneous CPU clock is not identity. Exact identity is not proof of unchanged firmware, unrecorded driver/library revisions, or load; new reference and final validation remain mandatory. Unknown identity falls back to the full execution signature; missing/inconsistent identity does not authorize broad historical merging.

Only reviewed v0.1.7–0.1.9 v6 records with a consistent run signature, canonical locally allowed configuration, successful independent cleanup, runtime context/placement/precision evidence, actual cold 512-token occupancy, 64 generated/stream-counted tokens and consistent short metrics are eligible. No external/predecessor score enters the optimizer. Historical finals contribute their actually observed short metrics, never new qualification. Presentation mismatch permits compatible native throughput observations but excludes their duration from the current cost estimate. A fresh measurement is required for every finalist, and old unsafe configurations remain vetoed under the existing narrow instrumentation-review mechanism.

## Headless backend contract

Manifest and selection JSON include campaign_id, session_id, campaign_source_kind, measurement_identity, research_identity, resume_sources, and resume_semantics. Checkpoints and the research_progress event carry schema research-progress-v1, campaign and session IDs, checkpoint sequence, authorized/remaining seconds, per-strategy selection and execution counts, observed coverage and uncalibrated uncertainty. Unknown fields remain absent/null. These are elapsed-time and observed-coverage indicators, not overall scientific completion. UI consumers must tolerate added fields and must not infer a process is active from an old checkpoint. This backend contract does not implement a visual design or require any TUI.

## Limits

This is software-only development. The complete historical experiment and report arrays still grow with observations; optimizer fitting is bounded, but streaming final reporting and large-campaign scaling require additional work. Exact optimizer/random-state continuation, durable pending hypotheses and calibrated uncertainty are not established. Independent multi-day physical validation, GPU/MTP telemetry and memory calibration remain open. No safety margin is relaxed, no external service is required and no automatic transmission occurs.

## Protected execution opportunities and independent fidelity

The original proposal slots remain intact. A deficit in actual random or novelty launches can trigger an additional protected opportunity at most once per five selection rounds. Random proposals use a dedicated seeded RNG, independent of model-guided random draws, and remain subject to duplicate exclusion and live safety admission. Deficits are not a guarantee that an infeasible configuration will execute. Stopping diagnostics distinguish budget rejection, unsuccessful execution, and bounded proposal exhaustion; low recent gain is only a stagnation signal.

Extended, long, custom and resume modes can select a separately budgeted 2,048- or 8,192-token cold request for a protected candidate before its short-screen score is known. The planner uses token-accounted, compatible observations and conservative projected costs; it does not extend the request timeout or guard deadline. The selected request is rechecked against measured short-screen rates and remaining time. Record actual occupancy and any deferral separately. This does not change mandatory final qualification, and does not establish full-context performance. Higher occupancies require a separately reviewed request and cost protocol.

## Empirical memory diagnostics (no automatic recalibration)

After a finished session, run `python3 -m memory_calibration --output-dir ~/ai/autotuner-results --run-id RUN_ID` from the repository. This read-only CLI emits JSON Lines from the existing local database and experiment telemetry; it does not start inference, upload data, or modify stored estimates. Redirect output locally if desired. It compares sampled cgroup peaks with the independent watchdog record and the prospective host estimate, retaining unknowns and mismatches. Memory-stat fields overlap; their separate peaks are not summed or interpreted as simultaneous. Device-wide VRAM/GTT totals are not owned allocations. The verified runtime cache allocation logs are separate from physical resident memory. CPU-only runs cannot calibrate GPU or MTP envelopes. Admission-rejected candidates have no physical allocation evidence. The report is diagnostic only; no safety or allocation rule is relaxed. Larger occupancy and hybrid validation require separately authorized physical measurements.

## Release acceptance

See the [controlled local acceptance procedure](../release-acceptance-v019.md). The release candidate requires actual local acceptance and maintainer approval; green CI does not validate physical safety. The existing narrower 2,048/8,192-token independent fidelity remains in scope. No broader context protocol is enabled.

## Dynamic capability compatibility correction

The observed v0.1.9 acceptance failure was caused by the disappearance of
`cpu_moe=false`, `host_buffer=true`, `moe_cache=0`, and `n_cpu_moe=0` from
the CPU configuration schema when the dedicated GPU was not currently admitted.
These four fields now remain present with neutral values when declared by the
runtime/model, irrespective of GPU admission. The versioned
`inactive-gpu-fields-v1` projection may add or omit only these exactly typed
neutral fields for a CPU-only configuration with explicit disabled KV offload.
All active/unknown/malformed fields still fail validation. Original reference
JSON, experiment keys, configurations and evidence are not rewritten;
projection audits retain original and effective keys. The equivalent
representation is covered by historical unsafe vetoes and the narrow
instrumentation review still requires all original identity and log evidence.

Measurement identity v2 separates stable physical inventory, CPU topology,
model and runtime/build identity, OS/kernel and workload from transient GPU
admission and PCIe link conditions. Original v1 digests are validated using
the original algorithm. Verified legacy campaign anchors retain their original
database signature; no schema migration beyond the existing schema 1 is needed.
CPU and CPU MTP observations require verified original evidence and compatible
common identity; hybrid observations additionally require the proven same
GPU mapping and recorded matching PCIe link conditions. MTP acceptance remains
mandatory. Timing transfer additionally requires compatible presentation.
A derived optimizer view can project neutral fields without rewriting raw
records. A mismatch never authorizes execution or qualification.

A discovered GPU is not an admitted GPU. The discovery inventory and initial
admission are recorded separately from `gpu_admission_current`.
`capability-transitions.jsonl` records admission changes and the actual
temperature, activity, memory and connector telemetry used for the decision.
The stable search domain is constructed from the discovered runtime mapping,
not current availability; live candidate memory checks retain the same
reserves. During adaptive research the originally mapped GPU is re-evaluated
at experiment boundaries. Re-admission requires fresh binary hash, model
stamps, runtime capability/version, unique device mapping, telemetry and all
existing preflight safety checks. Full checks are rate limited and also
periodically refreshed; they consume authorized time. A new, ambiguous or
initially unmapped physical/runtime device requires a new session rather than
an in-place change of measurement identity or optimizer domain. This is a
deliberate conservative limitation, not permanent CPU-only mode for a known
temporarily busy GPU. No actual inference is performed by software CI.

### Continue a previously prepared acceptance directory

From the exact reviewed corrected checkout, with the existing virtual
environment and original backup/preparation/reference files intact:

```sh
python tools/continue_rc_acceptance.py \
  --acceptance EXISTING_ACCEPTANCE_DIRECTORY \
  --source ORIGINAL_RESULTS \
  --historical-run HISTORICAL_RUN_ID \
  --retry-run REVIEWED_INSTRUMENTATION_ABORT_RUN_ID
```

The helper checks the original and backup fingerprints and every existing
historical row in the acceptance database, repeats only the static inspection,
then requests a single local authorization for the 40-minute and subsequent
20-minute campaign-resume sessions. It never rewrites the original reference
or recalibrates admission, never automatically retries an unsafe result, and
does not start the second session after a failed first session. Use
`--inspect-only` for inspection without inference. New logs and summaries have
unique names. Actual scientific and physical acceptance remains subject to
inspection; passing the helper is not a hardware safety certificate.
