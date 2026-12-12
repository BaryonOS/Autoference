# Essential local learning — application integration

The desktop application can analyze one historical session. This is a local research feature with no authority to run inference.

This native Rust/Tauri slice adds an actual historical learning operation to the bilingual Orbitaal Local knowledge view. It reads the latest completed session of the existing trusted local Autoference SQLite database (default desktop engine location) only following an explicit user action and CPU/hybrid selection. It is not a fixture viewer, never starts a workload, never silently falls back to another run or creates/modifies a database, and does not send data externally.

- Require schema v1, matching recorded run ID and signature, verified recorded scientific identity, projected effective settings, physical-execution-started marker and the existing cold-screen evidence gate. Reject known synthetic markers and fixture categories; verify recorded GPU mapping and link for hybrid data. Trusted local DB provenance does not constitute cryptographic attestation against hostile database modification.
- Predict the short cold-screen combined objective, sqrt(generation rate times prefill rate), not long-context performance or general model quality. Median aggregate repeated effective configurations; assign unique configurations deterministically by content hash before fitting. Separate train, calibration and held-out evaluation; never train on held-out targets.
- Use eight-neighbor exponential kernel regression with active mixed-parameter distance, recorded-domain normalization, nearest-distance abstention and an empirical 90th-percentile residual radius. Require at least 8 training, 5 calibration and 5 evaluation configurations; compare fallback-inclusive held-out MAE with training median, require improvement, at least 50% prediction coverage and 80% observed interval coverage on accepted predictions. These provisional engineering criteria only permit historical hypotheses, not collective model qualification or a scientific coverage guarantee.
- Examine at most 128 distinct one-field numeric hypotheses from training configurations, project through the existing recorded domain, exclude attempted configurations including unsuccessful attempts, and abstain if attempt projection is incomplete. No candidate is scheduled, applied, qualified or persisted; the best existing qualified incumbent stays unchanged.
- Limit 1024 rows, 512 unique eligible cells, 1 MiB per field, 32 MiB retained input, 64 domain fields and 256 levels per field, one native request and a cooperative five-second deadline. Exceeding limits or unknown evidence does not substitute invented results or a partial dataset. Blocking OS I/O is not forcibly interrupted. UI exposes aggregates and one numeric hypothesis description; complete declarative configuration stays native. No raw metadata, prompts, device identifiers or paths leave the native boundary.

No new dependency or lockfile change; independent Python research engine unchanged. Software tests use artificial inputs only. No physical benchmark, empirical accuracy, current-environment compatibility, actual package launch or real-user dataset test is claimed by this commit.

## Checking the model before learning

On Linux, **Check GGUF and train predictor** adds a model check to the
selected CPU or hybrid analysis. The native dialog asks for approval to
hash the selected files in order and conditionally train the predictor.
Cancel is the default. Supplied per-file SHA-256 values must match before
the app opens the session database. The native worker compares the ordered
model identity with the verified metadata of the latest completed session
in the same read transaction used for analysis. A mismatch ends the request
before reading experiment rows, even if an older session matches.

The five-second analysis limit runs inside the existing five-minute limit
for the approved operation. Cancellation interrupts hashing and SQLite
work cooperatively and suppresses a late result. An in-progress fit may run
until the analysis deadline. File paths and digests stay in native memory.
The interface clears results when the scope changes or the inventory is
refreshed. A matching model alone establishes neither runtime compatibility
nor sufficient evidence for a prediction.

The ordinary **Train and evaluate local predictor** action analyzes the
latest session without opening model files. Neither action persists a
model association. Run the Linux WebView onboarding probe on a disposable
desktop to exercise cancellation and both comparison outcomes using two
generated sessions without measurements.

## Continuation and scope

The desktop predictor and explicitly selected CPU reuse share the same
bounded JSON reader. Duplicate keys at any depth, including escape-equivalent
keys, invalidate a document. The recorded origin may be absent or null in
older Autoference records. An explicit source must be `autoference`.
The existing identity, safety, execution and configuration checks still apply.

The phase and strategy must agree with the reference engine. Desktop
analysis refuses an in-scope successful row with ambiguous provenance.
An invalid negative attempt cannot establish complete direct CPU history.
An intact negative attempt still prevents a redundant proposal without
entering training. These checks do not read experiment data at startup.

This is real local app learning, not a deployed hosted empirical service or automatic current-device optimization. Next: connect to the guarded native optimizer with current measurement identity, explicit compatible resume/reuse, authoritative evidence and final quality checks; consume independently verified signed collective models and exact profiles via versioned production contracts when approved. Coordinate with C7/C8 and the separate hosted owner rather than fork their implementations. Preserve ADR-002/003/004, CR-001, scientific provenance, privacy, independent exploration, incumbent retention, safe fallback and production approval/cost gates. Never ship the generated fixture model as actual knowledge. The public repository status is independent of permission to activate research uploads or operational training.

Base 7ee68e32cfb4fcd3bc23b736deebf054cec67e40; branch essential/local-evidence-learning. Reconcile against current main and actual PR CI before protected integration.
