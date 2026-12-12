# R01.2 — owned runtime launch and readiness fixtures

Status: software-only fixture slice. No production executable, model, external runtime, physical inference, network service or operating-system policy may be activated by this code.

## Identity and ownership

The fake runtime is a fixed role of the integration test executable, launched only by Rust tests. The R01.1 RuntimePin/ObservedRuntime and existing file-identity contracts check the exact opened regular-file digest against a fixture expectation, with byte budget, deadline and mutation checks before spawn. The expected fixture digest comes from the test binary itself, not a separately authenticated upstream manifest. Standard Command still reopens the known test path; this is explicitly NOT immutable verified production execution or protection from hostile same-user path replacement. No executable/model paths or arguments originate in the renderer, discovery or network. A different digest refuses before spawn.

Both R02.1 and R01.2 use the same test-only OwnedChild cleanup helper. The runtime harness receives the actual Child handle from its own spawn, never an external PID. It reaps that exact leaf on success/refusal/timeout and checks reaping; an unrelated finite idle test child must survive. No production launch API or platform descendant containment is added.

## Endpoint and bounded protocol

The fake child binds IPv4 loopback on port zero and retains the actual listener. The parent never reserves then releases a port before launch. The occupied-port fixture holds a distinct listener and exercises refusal. The private child pipe carries a fixed 38-byte AFR1 frame (magic, nonzero big-endian port, ephemeral fixture nonce). No remote host, command or PID is encoded. Only the exact local endpoint is constructed. The client receives a fixed AFP1 peer proof before sending any data (it never sends requests); mismatched proof or malformed readiness fails closed. A single monotonic deadline bounds readiness, connect and peer reads; the fake server has finite fallback. The nonce is not printed or persisted. These frames demonstrate ownership-channel and readiness semantics in an isolated software fixture, not cryptographic authentication against hostile same-user clients or a reviewed llama.cpp readiness protocol. Production needs secure token provisioning, actual authenticated local endpoint/verified executable ownership, independent supervisor and resource admission, separately bounded logs and R02 gates.

The separate stdout drain discards at most 4097 bytes and rejects counts over 4096; it returns no raw text. The private stderr reader takes one bounded frame. No prompt, user content, identifier or empirical measurements are stored. OS-level process spawn, kill/wait and file I/O can still block; these fixture tests do not establish hard production cleanup or physical guarantees. R02.1 process independence, Python guard, scientific context and qualification remain unchanged.

## Acceptance and evidence

Tests cover wrong binary, actual occupied loopback port, malformed ready frame, wrong peer proof, owned child cleanup, unrelated-child survival, readiness timeout, and log overflow. The pure frame contract rejects invalid nonce, version, truncation and zero port. Routine CI uses no model weights, real inference, external hosts, system settings or new dependencies. Local toolchain unavailable; tests are authored, not yet reported as passed. Source-bound PR/merge-group evidence is required.

R01.1 #64 and R02.1 #56 are merged. The register may lag; the fixture-only work follows the merged decentralized workflow's separately reviewed slice rule while expanded Rust CodeQL verification is reconciled. #64's earlier exact-head CI succeeded, and its merge-group native/research workflows succeeded; the newly added Rust scan completed analysis but failed SARIF upload after the temporary merge-group ref disappeared. Do not equate that failure with a code finding or claim the aggregate scan passed. Fresh main/PR scanning is required. No gate or score is changed in this implementation PR.

## R03.2 — combined guarded software lifecycle

The integration test now also checks one full lifecycle using the same fixed executable and verified fixture socket. One immutable monotonic budget covers identity readback, preflight, startup, peer proof and stream decoding. Immediately before spawn, the driver checks the synthetic H resource snapshot with the existing R CPU preflight. The driver applies the same R resource monitor while reading the bounded stream. It sends a one-byte fixture marker after peer verification, consumes prewritten SSE, and reports provider-supplied accounting. It performs no inference or performance measurement.

For U, the native status source is the process-lifetime `TaskController::snapshot()` and its `essential-local-task-status-v1` projection. The attempt label identifies a view of one local job. A trusted native caller requests cancellation for the exact typed `JobId` through `TaskController::cancel`. The request is idempotent and a started job stays active in `draining/cancel` until the owner reports verified cleanup through the backend ticket. A stale ID cannot cancel a different job. Unknown cleanup enters `recovery_required`. The supervisor owns deadline, stop and cleanup decisions. The renderer command, its permissions and any future mapping from UI labels to native job IDs require separate R/U/S review.

The tests cover refused preflight when a mandatory field is absent or stale, mid-stream telemetry loss, cancellation, a deadline while the peer remains open, unrelated-child survival, byte-stream accounting, and a fresh attempt after a failed child exits. This combines software test components in the test driver. Separate R02.1 tests retain the independent process/parent-loss checks. Production still requires verified allocation and live resource sources, immutable owned launch, platform containment and separately authorized physical tests.

Each test acquires a shared fixture slot before starting its child or budget to
avoid contention between repeated debug-executable hashes. Inspection and
recheck each use the earlier of the original deadline and their individual
identity cap. The stalled-stream test uses the same five-second overall budget
as its cancellation and telemetry peers. It checks both real monotonic expiry
and an injected observation at the original deadline after a verified chunk
and a non-completing socket peek. Each requires exactly one completed unit,
a failed terminal state, owned cleanup and survival of the unrelated child.
Neither clock observation qualifies physical runtime performance.
