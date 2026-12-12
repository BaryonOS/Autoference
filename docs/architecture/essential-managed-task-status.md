# R04.1 — Managed native task status

Essential registers the existing portable TaskController as one Tauri-managed process-lifetime state. Trusted native callers can take successive snapshots from the same instance. The portable Rust projection emits the bounded essential-local-task-status-v1 schema with active, paused and most recent terminal lifecycle records, backend progress units, phase, drain reason and outcome. Local job labels are lossless strings scoped to the current native process. An unavailable snapshot has its own state. The projection omits PIDs, model information and private content.

The [reviewed desktop authority boundary](security-desktop-authority-preflight.md) governs renderer access. Exposing this projection over IPC requires a separately reviewed command and target WebView evidence. The authorized native worker must use the managed instance for its guard-backed lifecycle events. Portable fixtures exercise idle and unavailable states, repeated views, cancellation, cleanup and ownership loss. The projection reports execution and control as disabled. Native worker integration, WebView reconnect, persistent recovery and physical safety require separate evidence.

## Local inspection exclusion

The native service metadata scan, historical learning and selected GGUF
inspection now reserve the same in-process controller used by workload
tickets. A permit keeps that slot occupied through a native dialog or blocking
read even if the initiating UI disappears. A conflicting request returns busy
without queueing or preemption. Recovery-required state blocks new inspections.
A fully paused workload retains its progress and can request fresh admission
only after the permit is released.

The native `controller_status_json` projection reads the jobs and inspection
flag under one lock. The optional local status field `inspection_active` is
true while held, false when free and null when unavailable. The original
`ControllerSnapshot` and job-only `status_json` retain their existing fields.
No job ID, model fact, admission decision
or guard event is manufactured. The status projection still has no renderer
command. This is process-local exclusion and leaves multi-process coordination,
crash recovery and guard-backed workload integration open.
