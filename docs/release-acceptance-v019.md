# Autoference v0.1.9 release-candidate acceptance

Status: prospective physical acceptance. Green software CI is not evidence that a physical benchmark was performed. The maintainer must authorize each real session and inspect its results before merging the candidate.

## Freeze the candidate

Use the exact reviewed PR #12 commit SHA supplied with the acceptance report. Clone into a new directory; do not pull, reset or modify the original working checkout. Fetch the PR head, detach at the reviewed SHA, and verify HEAD. Run the existing software suite, repository verifier and installed CLI help. The optional optimizer and presentation dependencies may be installed in an isolated virtual environment; do not download model weights or start inference as part of software verification.

## Preserve the original evidence

With no other Autoference session active, run the preparation helper from that checkout:

```sh
python tools/prepare_rc_acceptance.py --source ORIGINAL_RESULTS --destination NEW_ACCEPTANCE_DIRECTORY --copy-run HISTORICAL_RUN_ID --copy-run REVIEWED_INSTRUMENTATION_ABORT_RUN_ID
```

Replace the placeholders with actual local paths and run IDs. The destination must be new and outside the original results. The helper holds the existing single-user Autoference lock, uses the SQLite backup API (including committed WAL data), checks exact stored-value fingerprints of the existing tables, performs the real schema migration on a separate test copy, and verifies that the historical records and source schema remain unchanged. The separate results directory starts with an unmigrated copy of the complete original database and copies of the specified raw run folders, including original logs needed for narrow instrumentation review. Other raw runs remain untouched in the original directory. Never copy a live SQLite database file in isolation or overwrite the original with a migrated file. Abort on any error or partial preparation.

## Static admission and historical analysis

Use the same existing binary, model file, context capacity 524288, Q8_0 precision and hardware environment as the historical run when possible. Check the original manifest and real file availability. A changed binary, model, hardware or missing telemetry may legitimately exclude earlier observations. A static plan does not load model weights, does not certify physical safety and does not authorize inference.

```sh
python autotune.py plan-only --server EXISTING_SERVER --model EXISTING_GGUF --output NEW_ACCEPTANCE_DIRECTORY/plan --context 524288 --kv-cache q8_0 --no-dashboard
python -m memory_calibration --output-dir NEW_ACCEPTANCE_DIRECTORY/results --run-id HISTORICAL_RUN_ID
```

The calibration output is diagnostic JSON Lines: recorded static admission groups, initial device/sensor coverage, sampled cgroup peaks, watchdog peaks and verified cache/compute records. CPU-only runs do not establish GPU or MTP allocation guarantees. Do not reduce reserves to obtain admission. Share only reviewed sanitized numeric output; raw manifests and commands may contain private paths or local API credentials.

If the previously reviewed verbosity-3 abort still vetoes the exact primary configuration, use the existing explicit `--retry-instrumentation RUN_ID:EXPERIMENT_ID` option. Supply the original exact configuration as a reviewed reference only if it matches the current domain and protocol; `--reference-config FILE --primary-reference user_1` makes selection explicit. The original logs, model and binary hashes, context, precision, clean pre-measurement failure, guard cleanup and level-4 instrumentation must pass the existing check. This exception is limited to the identified record and must be explicitly supplied each authorized session; every other unsafe record continues to veto. A refusal is an acceptance finding, not grounds to delete or edit records.

## Physical gates

1. After inspection and explicit local authorization, run a first 30–45 minute session against the isolated results. A named historical resume is appropriate if the recorded environment is compatible; otherwise record the refusal and seek separate review before starting a fresh initial session. Keep `--context 524288 --kv-cache q8_0` and use the exact inspected paths and reference/retry options.
2. Allow normal budget completion or request Ctrl+C once at an experiment boundary. Verify no owned running/activating/deactivating unit remains and no unconfirmed cleanup is recorded. Preserve all committed results, including aborted and incomplete work.
3. Record the new session and campaign IDs from the SQLite membership table and manifest. Explicitly authorize a second session with `resume --resume-campaign CAMPAIGN_ID --minutes 20`, using the same results and measurement protocol. Check that the prior compatible observations are referenced, fresh preflight and reference are performed, independent exploration is accounted for, and no unsafe configuration is silently launched.
4. Inspect the elapsed authorization, per-experiment watchdog state and cleanup, actual token accounting, validation decisions and qualification diagnostics, checkpoint sequences, original record preservation, historical source IDs and stop reason. Expect a fully qualified primary and a candidate if sufficient admissible work and budget exist. An incomplete workload must be explicit, not relabelled qualified; investigate any unexplained omission of mandatory validation or protected exploration. A throughput improvement, GPU/MTP admission or full context occupancy is not required for this software development release.
5. Stop acceptance on an unsafe result, telemetry/cleanup failure, unauthorized launch, evidence corruption or inconsistent qualification. Review actual results and obtain maintainer approval before normal protected merge. Do not merge solely because synthetic tests passed.

## Integration and future research

The research backend is independent of Orbitaal. Merge order proposed: accepted PR #12 first, PR #10 foundation after refreshing against main, then PR #11 application (currently stacked on #10), retargeted to main and tested against the combined tree. Maintain headless execution and use the same CLI modes, session/campaign IDs, explicit authorization and versioned backend data; unknown presentation overhead is not transferable timing evidence. Do not merge a stale or failing combined tree.

Exact RNG restoration, durable pending hypotheses, occupancies above 8192 actual prompt tokens, further large-history scaling and empirical GPU/MTP calibration are documented future research; they do not themselves block a bounded, honestly described development release. Unverified physical acceptance and defects in safety, persistence or scientific gates do block release.
