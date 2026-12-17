# Track R — R02.2 owned attachment

Checkpoint 2026-12-17. Branch `codex/r02-2-owned-attachment`, based on #334 (`codex/controlled-cpu-watch-r2`), whose retained-child watch it builds on; it declares that dependency.

## What this slice adds

- `PreparedScope::attach_owned_child` moves the independent supervisor's own direct, unreaped child into the exact prepared leaf. It writes the child's PID to `cgroup.procs` beneath the retained descriptor with the existing confined `write_setting`, then rereads membership with `observe_owned_child`.
- Order: live child, then empty leaf with matching budget and verified delegation, then the same live child, then the write, then the membership readback. Every pre-write refusal leaves `cgroup.procs` untouched. An error from the write's own post-write check (cancellation, deadline) or from the membership readback can leave the child attached; the owner then keeps the gate closed, stops and reaps the child, and removes the empty scope. The only caller treats every error that way, so the error does not record whether the write happened.
- `ControlledJob::attach_linux_child` applies this to the retained child in `Starting` and reports a refusal as a cancel or fault, as the running observation does.

## Invariants

- The PID comes only from the supervisor's own `Child`, never from a caller, renderer, provider or procfs text. As the sole waiter, the supervisor's unreaped child PID cannot name a reused process.
- The child must still be gated: it may do work only after attachment returns Ok. `report_linux_running` rereads membership, so a child that was never attached cannot be reported as running.
- No signal, migration of other processes, limit change, recursive removal or root escalation.

## Evidence

Source `56337580b58912e72aa8c7030b7138e1044ced43`. On Linux, 475 locked core and storage tests passed, including fixture refusals for an exited child, an unverified delegation, cancellation and an expired deadline, each leaving `cgroup.procs` untouched. The storage test shows attachment refuses without a prepared scope.

## Not covered

- Attachment does not compose with the retained-child CPU watch in this slice: `CpuStart::retain_child` returns a poller that holds the job borrow, and dropping it faults or cancels the attempt, after which attachment returns `InvalidTransition`. The integrated order (attach and release the gate, then watch) is part of the launch wiring.

- The success path needs a delegated cgroup v2 parent. It is in the final physical batch, which requires separate owner authorization: prepare a real leaf, attach a gated child, read back exact membership, release the gate, stop and reap, remove the empty leaf.
- Still missing: the gated launcher role (the child waits for the start frame before it execs the verified runtime), the trusted acquisition of the delegated parent, and the H03.1 live resource source. R02.3 and R03.2 remain gated on R02.2 and H03.2.
